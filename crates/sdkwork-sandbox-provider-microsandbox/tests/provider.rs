#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use sdkwork_sandbox_provider_microsandbox::{
    MicrosandboxIsolationEvidence, MicrosandboxProvider, MicrosandboxProviderConfig,
    SandboxMicrosandboxExec, SandboxMicrosandboxExecControl, SandboxMicrosandboxExecFailure,
    SandboxMicrosandboxExecution, SandboxMicrosandboxGateway, SandboxMicrosandboxGatewayError,
    SandboxMicrosandboxGatewayEvent, SandboxMicrosandboxLaunch, SandboxMicrosandboxObservation,
    SandboxWorkspaceAttachment, SandboxWorkspaceAttachmentPort,
    SandboxWorkspaceAttachmentResolverError,
};
use sdkwork_sandbox_provider_spi::{
    IsolationAssurance, RuntimeCapability, SandboxCommandExecutionError,
    SandboxCommandExecutionRequest, SandboxCommandExecutor, SandboxCommandLimits,
    SandboxFencingToken, SandboxId, SandboxProvider, SandboxProviderAllocationRequest,
    SandboxProviderDestroyRequest, SandboxProviderErrorKind, SandboxProviderStartRequest,
    SandboxProviderStopRequest, SandboxRuntimeBindingId, SandboxSessionId, SandboxWorkspaceId,
    TenantId,
};
use tokio::sync::{mpsc, Notify};

use std::future::Future;

fn block_on<F: Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("test runtime")
        .block_on(future)
}

fn evidence(digest: &str, image: &str) -> MicrosandboxIsolationEvidence {
    MicrosandboxIsolationEvidence::builder()
        .evidence_id("kvm-evidence-1")
        .provider_id("microsandbox")
        .target_id("linux-kvm-host-1")
        .architecture("x86_64")
        .image(image)
        .msb_sha256(digest)
        .libkrunfw_sha256(digest)
        .kvm_verified(true)
        .restricted_policy_verified(true)
        .build()
        .expect("evidence")
}

#[derive(Clone)]
enum Script {
    Event(SandboxMicrosandboxGatewayEvent),
    Delay(Duration),
}

#[derive(Default)]
struct FakeState {
    sandboxes: BTreeMap<String, SandboxMicrosandboxObservation>,
    starts: usize,
    stops: usize,
    destroys: usize,
    execs: Vec<SandboxMicrosandboxExec>,
    scripts: VecDeque<Vec<Script>>,
    start_delay: Duration,
    stop_delay: Duration,
    destroy_fails: bool,
    exec_delay: Duration,
    next_upstream_id: Option<String>,
}

struct FakeGateway {
    state: Mutex<FakeState>,
    killed: Arc<AtomicUsize>,
    dispatched: Notify,
    stop_started: Notify,
}

impl FakeGateway {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(FakeState::default()),
            killed: Arc::new(AtomicUsize::new(0)),
            dispatched: Notify::new(),
            stop_started: Notify::new(),
        })
    }

    fn count(&self, field: impl Fn(&FakeState) -> usize) -> usize {
        field(&self.state.lock().unwrap())
    }
}

#[async_trait]
impl SandboxMicrosandboxGateway for FakeGateway {
    async fn health(&self) -> Result<(), SandboxMicrosandboxGatewayError> {
        Ok(())
    }

    async fn ensure_started(
        &self,
        launch: &SandboxMicrosandboxLaunch,
        expected_upstream_id: Option<&str>,
    ) -> Result<SandboxMicrosandboxObservation, SandboxMicrosandboxGatewayError> {
        {
            let mut state = self.state.lock().unwrap();
            state.starts += 1;
        }
        let delay = self.state.lock().unwrap().start_delay;
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
        let mut state = self.state.lock().unwrap();
        let observation = SandboxMicrosandboxObservation {
            upstream_id: state
                .next_upstream_id
                .clone()
                .unwrap_or_else(|| format!("upstream-{}", launch.name)),
            running: true,
            guest_ready: true,
            policy_enforced: true,
            workspace_attached: true,
        };
        if expected_upstream_id.is_some_and(|expected| expected != observation.upstream_id) {
            return Err(SandboxMicrosandboxGatewayError::Replaced);
        }
        state
            .sandboxes
            .insert(launch.name.clone(), observation.clone());
        Ok(observation)
    }

    async fn observe(
        &self,
        launch: &SandboxMicrosandboxLaunch,
        expected_upstream_id: Option<&str>,
    ) -> Result<SandboxMicrosandboxObservation, SandboxMicrosandboxGatewayError> {
        let observation = self
            .state
            .lock()
            .unwrap()
            .sandboxes
            .get(&launch.name)
            .cloned()
            .ok_or(SandboxMicrosandboxGatewayError::NotFound)?;
        if expected_upstream_id.is_some_and(|expected| expected != observation.upstream_id) {
            return Err(SandboxMicrosandboxGatewayError::Replaced);
        }
        Ok(observation)
    }

    async fn stop(
        &self,
        name: &str,
        expected_upstream_id: Option<&str>,
        _timeout: Duration,
    ) -> Result<(), SandboxMicrosandboxGatewayError> {
        self.stop_started.notify_one();
        let delay = self.state.lock().unwrap().stop_delay;
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
        let mut state = self.state.lock().unwrap();
        let observation = state
            .sandboxes
            .get_mut(name)
            .ok_or(SandboxMicrosandboxGatewayError::NotFound)?;
        if expected_upstream_id.is_some_and(|expected| expected != observation.upstream_id) {
            return Err(SandboxMicrosandboxGatewayError::Replaced);
        }
        observation.running = false;
        state.stops += 1;
        Ok(())
    }

    async fn destroy(
        &self,
        name: &str,
        expected_upstream_id: Option<&str>,
    ) -> Result<(), SandboxMicrosandboxGatewayError> {
        let fails = self.state.lock().unwrap().destroy_fails;
        if fails {
            return Err(SandboxMicrosandboxGatewayError::Unavailable);
        }
        let mut state = self.state.lock().unwrap();
        if let Some(observation) = state.sandboxes.get(name) {
            if expected_upstream_id.is_some_and(|expected| expected != observation.upstream_id) {
                return Err(SandboxMicrosandboxGatewayError::Replaced);
            }
            state.sandboxes.remove(name);
        }
        state.destroys += 1;
        Ok(())
    }

    async fn exec(
        &self,
        name: &str,
        launch: &SandboxMicrosandboxLaunch,
        expected_upstream_id: Option<&str>,
        request: &SandboxMicrosandboxExec,
    ) -> Result<SandboxMicrosandboxExecution, SandboxMicrosandboxGatewayError> {
        let _ = (launch, expected_upstream_id);
        let delay = self.state.lock().unwrap().exec_delay;
        if !delay.is_zero() {
            tokio::time::sleep(delay).await;
        }
        let (script, identity_matches) = {
            let mut state = self.state.lock().unwrap();
            let identity_matches = state
                .sandboxes
                .get(name)
                .ok_or(SandboxMicrosandboxGatewayError::NotFound)?
                .upstream_id
                == expected_upstream_id.unwrap_or("");
            state.execs.push(request.clone());
            (
                state.scripts.pop_front().unwrap_or_else(|| {
                    vec![
                        Script::Event(SandboxMicrosandboxGatewayEvent::Stdout(b"ok".to_vec())),
                        Script::Event(SandboxMicrosandboxGatewayEvent::Exited(0)),
                    ]
                }),
                identity_matches,
            )
        };
        if !identity_matches {
            return Err(SandboxMicrosandboxGatewayError::Replaced);
        }
        self.dispatched.notify_one();
        let (sender, events) = mpsc::channel(16);
        let control = Arc::new(FakeControl {
            killed: Arc::clone(&self.killed),
            signalled: Arc::new(Notify::new()),
        });
        let pump_control = Arc::clone(&control);
        let pump = tokio::spawn(async move {
            for step in script {
                match step {
                    Script::Event(event) => {
                        if sender.send(event).await.is_err() {
                            break;
                        }
                    }
                    Script::Delay(delay) => {
                        tokio::select! {
                            _ = tokio::time::sleep(delay) => {}
                            _ = pump_control.signalled.notified() => {
                                let _ = sender.send(SandboxMicrosandboxGatewayEvent::Exited(-9)).await;
                                break;
                            }
                        }
                    }
                }
            }
        });
        Ok(SandboxMicrosandboxExecution {
            events,
            control,
            pump,
        })
    }
}

struct FakeControl {
    killed: Arc<AtomicUsize>,
    signalled: Arc<Notify>,
}

#[async_trait]
impl SandboxMicrosandboxExecControl for FakeControl {
    async fn kill(&self) -> Result<(), SandboxMicrosandboxGatewayError> {
        self.killed.fetch_add(1, Ordering::SeqCst);
        self.signalled.notify_waiters();
        Ok(())
    }
}

struct FakeWorkspace {
    path: PathBuf,
    authorized: AtomicBool,
}

impl FakeWorkspace {
    fn new(path: PathBuf) -> Arc<Self> {
        Arc::new(Self {
            path,
            authorized: AtomicBool::new(true),
        })
    }
}

#[async_trait]
impl SandboxWorkspaceAttachmentPort for FakeWorkspace {
    async fn resolve_workspace_attachment(
        &self,
        _tenant_id: &TenantId,
        _workspace_id: &SandboxWorkspaceId,
        _session_id: &SandboxSessionId,
        _sandbox_id: &SandboxId,
        _runtime_binding_id: &SandboxRuntimeBindingId,
    ) -> Result<SandboxWorkspaceAttachment, SandboxWorkspaceAttachmentResolverError> {
        if !self.authorized.load(Ordering::SeqCst) {
            return Err(SandboxWorkspaceAttachmentResolverError::Denied);
        }
        Ok(SandboxWorkspaceAttachment {
            host_path: self.path.clone(),
            readonly: true,
        })
    }
}

struct Fixture {
    directory: tempfile::TempDir,
    workspace: PathBuf,
    config: MicrosandboxProviderConfig,
    gateway: Arc<FakeGateway>,
    workspace_resolver: Arc<FakeWorkspace>,
    provider: MicrosandboxProvider,
    allocation: sdkwork_sandbox_provider_spi::SandboxProviderAllocationRef,
    start: SandboxProviderStartRequest,
    command: SandboxCommandExecutionRequest,
}

impl Fixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let workspace = directory.path().join("workspace");
        std::fs::create_dir(&workspace).unwrap();
        let root = directory.path().join("runtime");
        let digest = "00".repeat(32);
        let config = MicrosandboxProviderConfig::builder()
            .runtime_root(&root)
            .image("registry.example/test@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
            .msb_path(root.join("msb"))
            .libkrunfw_path(root.join("libkrunfw.so"))
            .msb_sha256(digest.clone())
            .libkrunfw_sha256(digest.clone())
            .isolation_evidence(evidence(
                &digest,
                "registry.example/test@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            ))
            .executable("echo", "/usr/bin/echo")
            .build()
            .unwrap();
        let gateway = FakeGateway::new();
        let workspace_resolver = FakeWorkspace::new(workspace.clone());
        let provider = MicrosandboxProvider::new(
            config.clone(),
            Arc::clone(&gateway) as Arc<dyn SandboxMicrosandboxGateway>,
            Arc::clone(&workspace_resolver) as Arc<dyn SandboxWorkspaceAttachmentPort>,
        )
        .unwrap();
        let tenant = TenantId::parse("tenant-a").unwrap();
        let binding = SandboxRuntimeBindingId::parse("binding-a").unwrap();
        let allocation_request = SandboxProviderAllocationRequest {
            tenant_id: tenant.clone(),
            sandbox_workspace_id: SandboxWorkspaceId::parse("workspace-a").unwrap(),
            sandbox_session_id: SandboxSessionId::parse("session-a").unwrap(),
            sandbox_id: SandboxId::parse("sandbox-a").unwrap(),
            sandbox_runtime_binding_id: binding,
            sandbox_fencing_token: SandboxFencingToken::new(1).unwrap(),
            sandbox_required_capabilities: BTreeSet::new(),
            sandbox_minimum_assurance: IsolationAssurance::MicroVm,
        };
        let allocation = block_on(provider.allocate(allocation_request.clone()))
            .unwrap()
            .sandbox_allocation_reference;
        let start = SandboxProviderStartRequest {
            tenant_id: allocation_request.tenant_id,
            sandbox_workspace_id: allocation_request.sandbox_workspace_id,
            sandbox_session_id: allocation_request.sandbox_session_id,
            sandbox_id: allocation_request.sandbox_id,
            sandbox_runtime_binding_id: allocation_request.sandbox_runtime_binding_id,
            sandbox_fencing_token: allocation_request.sandbox_fencing_token,
            sandbox_allocation_reference: allocation.clone(),
        };
        let command = SandboxCommandExecutionRequest {
            sandbox_tenant_id: "tenant-a".to_owned(),
            sandbox_provider_id: "microsandbox".to_owned(),
            sandbox_workspace_id: "workspace-a".to_owned(),
            sandbox_session_id: "session-a".to_owned(),
            sandbox_id: "sandbox-a".to_owned(),
            sandbox_runtime_binding_id: "binding-a".to_owned(),
            sandbox_fencing_token: 1,
            sandbox_command_operation_id: "operation-a".to_owned(),
            sandbox_executable: "echo".to_owned(),
            sandbox_arguments: vec!["first".to_owned(), "second".to_owned()],
            sandbox_working_directory: ".".to_owned(),
            sandbox_environment: BTreeMap::from([("LANG".to_owned(), "C".to_owned())]),
            sandbox_command_limits: SandboxCommandLimits {
                sandbox_timeout_ms: 1_000,
                sandbox_stdout_byte_limit: 1_024,
                sandbox_stderr_byte_limit: 1_024,
                sandbox_cleanup_timeout_ms: 500,
                sandbox_max_process_count: 16,
            },
        };
        Self {
            directory,
            workspace,
            config,
            gateway,
            workspace_resolver,
            provider,
            allocation,
            start,
            command,
        }
    }

    fn start_ready(&self) {
        let readiness = block_on(self.provider.start(self.start.clone())).unwrap();
        assert!(readiness.is_sandbox_running_ready());
    }

    fn stop_request(&self) -> SandboxProviderStopRequest {
        SandboxProviderStopRequest {
            tenant_id: self.start.tenant_id.clone(),
            sandbox_session_id: self.start.sandbox_session_id.clone(),
            sandbox_id: self.start.sandbox_id.clone(),
            sandbox_runtime_binding_id: self.start.sandbox_runtime_binding_id.clone(),
            sandbox_fencing_token: self.start.sandbox_fencing_token,
            sandbox_allocation_reference: self.allocation.clone(),
        }
    }

    fn destroy_request(&self) -> SandboxProviderDestroyRequest {
        SandboxProviderDestroyRequest {
            tenant_id: self.start.tenant_id.clone(),
            sandbox_session_id: self.start.sandbox_session_id.clone(),
            sandbox_id: self.start.sandbox_id.clone(),
            sandbox_runtime_binding_id: self.start.sandbox_runtime_binding_id.clone(),
            sandbox_fencing_token: self.start.sandbox_fencing_token,
            sandbox_allocation_reference: Some(self.allocation.clone()),
        }
    }
}

#[test]
fn microvm_requirement_is_rejected_without_bound_evidence() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path().join("runtime");
    let workspace = directory.path().join("workspace");
    std::fs::create_dir(&workspace).unwrap();
    let digest = "00".repeat(32);
    let config = MicrosandboxProviderConfig::builder()
        .runtime_root(&root)
        .image("registry.example/test@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        .msb_path(root.join("msb"))
        .libkrunfw_path(root.join("libkrunfw.so"))
        .msb_sha256(digest.clone())
        .libkrunfw_sha256(digest)
        .build()
        .unwrap();
    let provider =
        MicrosandboxProvider::new(config, FakeGateway::new(), FakeWorkspace::new(workspace))
            .unwrap();
    assert!(!provider
        .sandbox_provider_descriptor()
        .satisfies_sandbox_requirements(&BTreeSet::new(), IsolationAssurance::MicroVm));
}

#[test]
fn runtime_root_has_only_one_live_provider_owner() {
    let fixture = Fixture::new();
    let error = MicrosandboxProvider::new(
        fixture.config.clone(),
        Arc::clone(&fixture.gateway) as Arc<dyn SandboxMicrosandboxGateway>,
        FakeWorkspace::new(fixture.workspace.clone()) as Arc<dyn SandboxWorkspaceAttachmentPort>,
    )
    .unwrap_err();
    assert!(matches!(
        error,
        sdkwork_sandbox_provider_microsandbox::lifecycle::MicrosandboxProviderConstructionError::State(_)
    ));
}

#[test]
fn lifecycle_is_idempotent_and_cleans_up() {
    let fixture = Fixture::new();
    let replay = block_on(fixture.provider.allocate(SandboxProviderAllocationRequest {
        tenant_id: fixture.start.tenant_id.clone(),
        sandbox_workspace_id: fixture.start.sandbox_workspace_id.clone(),
        sandbox_session_id: fixture.start.sandbox_session_id.clone(),
        sandbox_id: fixture.start.sandbox_id.clone(),
        sandbox_runtime_binding_id: fixture.start.sandbox_runtime_binding_id.clone(),
        sandbox_fencing_token: fixture.start.sandbox_fencing_token,
        sandbox_required_capabilities: BTreeSet::new(),
        sandbox_minimum_assurance: IsolationAssurance::MicroVm,
    }))
    .unwrap();
    assert_eq!(replay.sandbox_allocation_reference, fixture.allocation);
    fixture.start_ready();
    fixture.start_ready();
    assert_eq!(fixture.gateway.count(|state| state.starts), 1);
    let stop = fixture.stop_request();
    block_on(fixture.provider.stop(stop.clone())).unwrap();
    block_on(fixture.provider.stop(stop)).unwrap();
    assert_eq!(fixture.gateway.count(|state| state.stops), 1);
    let destroy = fixture.destroy_request();
    block_on(fixture.provider.destroy(destroy.clone())).unwrap();
    block_on(fixture.provider.destroy(destroy)).unwrap();
    assert_eq!(fixture.gateway.count(|state| state.destroys), 1);
}

#[test]
fn stale_fencing_is_rejected_before_start() {
    let fixture = Fixture::new();
    let mut stale = fixture.start.clone();
    stale.sandbox_fencing_token = SandboxFencingToken::new(2).unwrap();
    block_on(fixture.provider.start(stale)).unwrap();
    let mut stale = fixture.start.clone();
    stale.sandbox_fencing_token = SandboxFencingToken::new(1).unwrap();
    let error = block_on(fixture.provider.start(stale)).unwrap_err();
    assert_eq!(
        error.sandbox_provider_error_kind(),
        SandboxProviderErrorKind::Rejected
    );
    assert_eq!(fixture.gateway.count(|state| state.starts), 1);
}

#[test]
fn replaced_upstream_identity_is_never_rebound() {
    let fixture = Fixture::new();
    fixture.gateway.state.lock().unwrap().next_upstream_id = Some("replacement".to_owned());
    fixture.start_ready();
    fixture
        .gateway
        .state
        .lock()
        .unwrap()
        .sandboxes
        .get_mut(&format!("sdkwork-{:x}", {
            use sha2::{Digest, Sha256};
            let mut hash = Sha256::new();
            hash.update(b"sdkwork-microsandbox-name-v1");
            for value in ["tenant-a", "binding-a"] {
                hash.update((value.len() as u64).to_be_bytes());
                hash.update(value.as_bytes());
            }
            hash.finalize()
        }))
        .unwrap()
        .upstream_id = "other".to_owned();
    let error = block_on(fixture.provider.start(fixture.start.clone())).unwrap_err();
    assert_eq!(
        error.sandbox_provider_error_kind(),
        SandboxProviderErrorKind::Conflict
    );
    assert_eq!(fixture.gateway.count(|state| state.starts), 1);
}

#[test]
fn workspace_is_revalidated_before_start() {
    let fixture = Fixture::new();
    let moved = fixture.directory.path().join("moved-workspace");
    std::fs::rename(&fixture.workspace, moved).unwrap();
    let error = block_on(fixture.provider.start(fixture.start.clone())).unwrap_err();
    assert_eq!(
        error.sandbox_provider_error_kind(),
        SandboxProviderErrorKind::Rejected
    );
    assert_eq!(fixture.gateway.count(|state| state.starts), 0);
}

#[test]
fn workspace_authorization_is_reresolved_before_start_and_every_command() {
    let fixture = Fixture::new();
    fixture
        .workspace_resolver
        .authorized
        .store(false, Ordering::SeqCst);
    let error = block_on(fixture.provider.start(fixture.start.clone())).unwrap_err();
    assert_eq!(
        error.sandbox_provider_error_kind(),
        SandboxProviderErrorKind::Rejected
    );
    assert_eq!(fixture.gateway.count(|state| state.starts), 0);

    fixture
        .workspace_resolver
        .authorized
        .store(true, Ordering::SeqCst);
    fixture.start_ready();
    fixture
        .workspace_resolver
        .authorized
        .store(false, Ordering::SeqCst);
    let executor = fixture.provider.command_executor();
    let error = block_on(executor.sandbox_execute(&fixture.command)).unwrap_err();
    assert_eq!(error, SandboxCommandExecutionError::PolicyDenied);
    assert!(fixture.gateway.state.lock().unwrap().execs.is_empty());
}

#[test]
fn commands_and_destroy_cannot_race_an_inflight_stop() {
    let fixture = Fixture::new();
    fixture.start_ready();
    fixture.gateway.state.lock().unwrap().stop_delay = Duration::from_millis(200);
    let stop_request = fixture.stop_request();
    let destroy_request = fixture.destroy_request();
    let command = fixture.command.clone();
    let gateway = Arc::clone(&fixture.gateway);
    let provider = Arc::new(fixture.provider);
    let observed_gateway = Arc::clone(&gateway);
    block_on(async move {
        let stop_provider = Arc::clone(&provider);
        let stop = tokio::spawn(async move { stop_provider.stop(stop_request).await });
        let entered = gateway.stop_started.notified();
        tokio::pin!(entered);
        tokio::time::timeout(Duration::from_secs(1), entered)
            .await
            .expect("stop dispatch");
        let destroy_error = provider.destroy(destroy_request).await.unwrap_err();
        assert_eq!(
            destroy_error.sandbox_provider_error_kind(),
            SandboxProviderErrorKind::Conflict
        );
        let executor = provider.command_executor();
        let command_error = executor.sandbox_execute(&command).await.unwrap_err();
        assert_eq!(
            command_error,
            SandboxCommandExecutionError::OperationInProgress
        );
        tokio::time::timeout(Duration::from_secs(2), stop)
            .await
            .expect("stop completion")
            .expect("stop task")
            .expect("stop provider");
    });
    assert_eq!(observed_gateway.count(|state| state.destroys), 0);
    assert!(observed_gateway.state.lock().unwrap().execs.is_empty());
}

#[test]
fn failed_destroy_leaves_a_non_startable_tombstone() {
    let fixture = Fixture::new();
    fixture.start_ready();
    fixture.gateway.state.lock().unwrap().destroy_fails = true;
    let destroy = fixture.destroy_request();
    let error = block_on(fixture.provider.destroy(destroy.clone())).unwrap_err();
    assert_eq!(
        error.sandbox_provider_error_kind(),
        SandboxProviderErrorKind::Unavailable
    );
    let start_error = block_on(fixture.provider.start(fixture.start.clone())).unwrap_err();
    assert_eq!(
        start_error.sandbox_provider_error_kind(),
        SandboxProviderErrorKind::Conflict
    );
    assert_eq!(fixture.gateway.count(|state| state.starts), 1);

    fixture.gateway.state.lock().unwrap().destroy_fails = false;
    block_on(fixture.provider.destroy(destroy)).unwrap();
    let start_error = block_on(fixture.provider.start(fixture.start.clone())).unwrap_err();
    assert_eq!(
        start_error.sandbox_provider_error_kind(),
        SandboxProviderErrorKind::Conflict
    );
}

#[test]
fn uncertain_start_is_queried_before_any_retry() {
    let directory = tempfile::tempdir().unwrap();
    let workspace = directory.path().join("workspace");
    std::fs::create_dir(&workspace).unwrap();
    let root = directory.path().join("runtime");
    let digest = "00".repeat(32);
    let config = MicrosandboxProviderConfig::builder()
        .runtime_root(&root)
        .image("registry.example/test@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        .msb_path(root.join("msb"))
        .libkrunfw_path(root.join("libkrunfw.so"))
        .msb_sha256(digest.clone())
        .libkrunfw_sha256(digest.clone())
        .isolation_evidence(evidence(
                &digest,
                "registry.example/test@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            ))
        .lifecycle_timeout(Duration::from_millis(200))
        .build()
        .unwrap();
    let gateway = FakeGateway::new();
    gateway.state.lock().unwrap().start_delay = Duration::from_millis(400);
    let provider = MicrosandboxProvider::new(
        config,
        Arc::clone(&gateway) as Arc<dyn SandboxMicrosandboxGateway>,
        FakeWorkspace::new(workspace) as Arc<dyn SandboxWorkspaceAttachmentPort>,
    )
    .unwrap();
    let allocation = block_on(provider.allocate(SandboxProviderAllocationRequest {
        tenant_id: TenantId::parse("tenant-a").unwrap(),
        sandbox_workspace_id: SandboxWorkspaceId::parse("workspace-a").unwrap(),
        sandbox_session_id: SandboxSessionId::parse("session-a").unwrap(),
        sandbox_id: SandboxId::parse("sandbox-a").unwrap(),
        sandbox_runtime_binding_id: SandboxRuntimeBindingId::parse("binding-a").unwrap(),
        sandbox_fencing_token: SandboxFencingToken::new(1).unwrap(),
        sandbox_required_capabilities: BTreeSet::new(),
        sandbox_minimum_assurance: IsolationAssurance::MicroVm,
    }))
    .unwrap()
    .sandbox_allocation_reference;
    let start = SandboxProviderStartRequest {
        tenant_id: TenantId::parse("tenant-a").unwrap(),
        sandbox_workspace_id: SandboxWorkspaceId::parse("workspace-a").unwrap(),
        sandbox_session_id: SandboxSessionId::parse("session-a").unwrap(),
        sandbox_id: SandboxId::parse("sandbox-a").unwrap(),
        sandbox_runtime_binding_id: SandboxRuntimeBindingId::parse("binding-a").unwrap(),
        sandbox_fencing_token: SandboxFencingToken::new(1).unwrap(),
        sandbox_allocation_reference: allocation,
    };
    assert_eq!(
        block_on(provider.start(start.clone()))
            .unwrap_err()
            .sandbox_provider_error_kind(),
        SandboxProviderErrorKind::Timeout
    );
    assert!(block_on(provider.start(start)).is_err());
    assert_eq!(gateway.count(|state| state.starts), 1);
}

#[test]
fn fencing_is_scoped_by_tenant_and_binding() {
    let fixture = Fixture::new();
    fixture.start_ready();
    let other_tenant = block_on(fixture.provider.allocate(SandboxProviderAllocationRequest {
        tenant_id: TenantId::parse("tenant-b").unwrap(),
        sandbox_workspace_id: SandboxWorkspaceId::parse("workspace-b").unwrap(),
        sandbox_session_id: SandboxSessionId::parse("session-b").unwrap(),
        sandbox_id: SandboxId::parse("sandbox-b").unwrap(),
        sandbox_runtime_binding_id: SandboxRuntimeBindingId::parse("binding-a").unwrap(),
        sandbox_fencing_token: SandboxFencingToken::new(99).unwrap(),
        sandbox_required_capabilities: BTreeSet::new(),
        sandbox_minimum_assurance: IsolationAssurance::MicroVm,
    }));
    assert!(other_tenant.is_ok());
    fixture.start_ready();
    assert_eq!(fixture.gateway.count(|state| state.starts), 1);
}

#[test]
fn allocation_and_start_reject_workspace_identity_mismatch() {
    let fixture = Fixture::new();
    let mut allocation = SandboxProviderAllocationRequest {
        tenant_id: fixture.start.tenant_id.clone(),
        sandbox_workspace_id: SandboxWorkspaceId::parse("workspace-b").unwrap(),
        sandbox_session_id: fixture.start.sandbox_session_id.clone(),
        sandbox_id: fixture.start.sandbox_id.clone(),
        sandbox_runtime_binding_id: fixture.start.sandbox_runtime_binding_id.clone(),
        sandbox_fencing_token: fixture.start.sandbox_fencing_token,
        sandbox_required_capabilities: BTreeSet::new(),
        sandbox_minimum_assurance: IsolationAssurance::MicroVm,
    };
    assert_eq!(
        block_on(fixture.provider.allocate(allocation.clone()))
            .unwrap_err()
            .sandbox_provider_error_kind(),
        SandboxProviderErrorKind::Conflict
    );
    allocation.sandbox_workspace_id = fixture.start.sandbox_workspace_id.clone();
    let mut start = fixture.start.clone();
    start.sandbox_workspace_id = SandboxWorkspaceId::parse("workspace-b").unwrap();
    assert_eq!(
        block_on(fixture.provider.start(start))
            .unwrap_err()
            .sandbox_provider_error_kind(),
        SandboxProviderErrorKind::Rejected
    );
    assert_eq!(fixture.gateway.count(|state| state.starts), 0);
}

#[test]
fn command_preserves_argv_cwd_environment_and_resolves_executable() {
    let fixture = Fixture::new();
    fixture.start_ready();
    let mut request = fixture.command.clone();
    request.sandbox_working_directory = "src/lib".to_owned();
    let outcome = block_on(
        fixture
            .provider
            .command_executor()
            .sandbox_execute(&request),
    )
    .unwrap();
    assert_eq!(outcome.sandbox_stdout, b"ok");
    let state = fixture.gateway.state.lock().unwrap();
    let dispatched = &state.execs[0];
    assert_eq!(dispatched.executable, "/usr/bin/echo");
    assert_eq!(dispatched.arguments, request.sandbox_arguments);
    assert_eq!(dispatched.working_directory, "/workspace/src/lib");
    assert_eq!(dispatched.user, "1000");
    assert_eq!(
        dispatched.environment.get("LANG").map(String::as_str),
        Some("C")
    );
    assert_eq!(
        dispatched.environment.get("PATH").map(String::as_str),
        Some("/usr/bin:/bin")
    );
    assert_eq!(
        dispatched.environment.get("HOME").map(String::as_str),
        Some("/tmp")
    );
}

#[test]
fn completed_command_replays_after_restart_and_conflict_fails_closed() {
    let fixture = Fixture::new();
    fixture.start_ready();
    let executor = fixture.provider.command_executor();
    let first = block_on(executor.sandbox_execute(&fixture.command)).unwrap();
    drop(executor);
    drop(fixture.provider);
    let provider = MicrosandboxProvider::new(
        fixture.config.clone(),
        Arc::clone(&fixture.gateway) as Arc<dyn SandboxMicrosandboxGateway>,
        FakeWorkspace::new(fixture.workspace.clone()) as Arc<dyn SandboxWorkspaceAttachmentPort>,
    )
    .unwrap();
    let replay = block_on(
        provider
            .command_executor()
            .sandbox_execute(&fixture.command),
    )
    .unwrap();
    assert_eq!(first, replay);
    assert_eq!(fixture.gateway.count(|state| state.execs.len()), 1);
    let mut conflict = fixture.command.clone();
    conflict.sandbox_arguments.push("different".to_owned());
    assert_eq!(
        block_on(provider.command_executor().sandbox_execute(&conflict)).unwrap_err(),
        SandboxCommandExecutionError::IdempotencyConflict
    );
    assert_eq!(fixture.gateway.count(|state| state.execs.len()), 1);
}

#[test]
fn completed_replay_is_denied_after_workspace_authorization_is_revoked() {
    let fixture = Fixture::new();
    fixture.start_ready();
    let executor = fixture.provider.command_executor();
    block_on(executor.sandbox_execute(&fixture.command)).unwrap();
    fixture
        .workspace_resolver
        .authorized
        .store(false, Ordering::SeqCst);
    assert_eq!(
        block_on(executor.sandbox_execute(&fixture.command)).unwrap_err(),
        SandboxCommandExecutionError::PolicyDenied
    );
    assert_eq!(fixture.gateway.count(|state| state.execs.len()), 1);
}

#[test]
fn completed_replay_is_denied_after_destroy() {
    let fixture = Fixture::new();
    fixture.start_ready();
    let executor = fixture.provider.command_executor();
    block_on(executor.sandbox_execute(&fixture.command)).unwrap();
    block_on(fixture.provider.destroy(fixture.destroy_request())).unwrap();
    assert!(matches!(
        block_on(executor.sandbox_execute(&fixture.command)),
        Err(SandboxCommandExecutionError::StaleFencing)
    ));
    assert_eq!(fixture.gateway.count(|state| state.execs.len()), 1);
}

#[test]
fn completed_replay_is_denied_after_fencing_advances() {
    let fixture = Fixture::new();
    fixture.start_ready();
    let executor = fixture.provider.command_executor();
    block_on(executor.sandbox_execute(&fixture.command)).unwrap();
    let mut advanced = fixture.start.clone();
    advanced.sandbox_fencing_token = SandboxFencingToken::new(2).unwrap();
    block_on(fixture.provider.start(advanced)).unwrap();
    assert_eq!(
        block_on(executor.sandbox_execute(&fixture.command)).unwrap_err(),
        SandboxCommandExecutionError::StaleFencing
    );
    assert_eq!(fixture.gateway.count(|state| state.execs.len()), 1);
}

#[test]
fn abandoned_execution_is_durably_interrupted_and_quarantined() {
    let fixture = Fixture::new();
    fixture.start_ready();
    fixture
        .gateway
        .state
        .lock()
        .unwrap()
        .scripts
        .push_back(vec![Script::Delay(Duration::from_millis(200))]);
    let gateway = Arc::clone(&fixture.gateway);
    {
        let provider = Arc::new(fixture.provider);
        let executor = provider.command_executor();
        let request = fixture.command.clone();
        block_on(async move {
            let task_provider = Arc::clone(&provider);
            let task = tokio::spawn(async move {
                task_provider
                    .command_executor()
                    .sandbox_execute(&request)
                    .await
            });
            let entered = gateway.dispatched.notified();
            tokio::pin!(entered);
            tokio::time::timeout(Duration::from_secs(1), entered)
                .await
                .expect("command dispatch");
            task.abort();
            assert!(task.await.is_err());
        });
        drop(executor);
        drop(provider);
    }
    let provider = MicrosandboxProvider::new(
        fixture.config.clone(),
        Arc::clone(&fixture.gateway) as Arc<dyn SandboxMicrosandboxGateway>,
        FakeWorkspace::new(fixture.workspace.clone()) as Arc<dyn SandboxWorkspaceAttachmentPort>,
    )
    .unwrap();
    block_on(provider.start(fixture.start.clone())).unwrap();
    assert_eq!(
        block_on(
            provider
                .command_executor()
                .sandbox_execute(&fixture.command)
        )
        .unwrap_err(),
        SandboxCommandExecutionError::ResultUnavailable
    );
    assert_eq!(fixture.gateway.count(|state| state.execs.len()), 1);
}

#[test]
fn output_overflow_truncates_and_terminates() {
    let fixture = Fixture::new();
    fixture.start_ready();
    fixture
        .gateway
        .state
        .lock()
        .unwrap()
        .scripts
        .push_back(vec![
            Script::Event(SandboxMicrosandboxGatewayEvent::Stdout(b"abcdef".to_vec())),
            Script::Event(SandboxMicrosandboxGatewayEvent::Exited(0)),
        ]);
    let mut request = fixture.command.clone();
    request.sandbox_command_limits.sandbox_stdout_byte_limit = 3;
    let outcome = block_on(
        fixture
            .provider
            .command_executor()
            .sandbox_execute(&request),
    )
    .unwrap();
    assert_eq!(outcome.sandbox_stdout, b"abc");
    assert!(outcome.sandbox_stdout_truncated);
    assert!(fixture.gateway.killed.load(Ordering::SeqCst) >= 1);
}

#[test]
fn command_timeout_has_no_exit_code_and_is_bounded() {
    let fixture = Fixture::new();
    fixture.start_ready();
    fixture
        .gateway
        .state
        .lock()
        .unwrap()
        .scripts
        .push_back(vec![Script::Delay(Duration::from_secs(5))]);
    let mut request = fixture.command.clone();
    request.sandbox_command_limits.sandbox_timeout_ms = 20;
    request.sandbox_command_limits.sandbox_cleanup_timeout_ms = 100;
    let started = std::time::Instant::now();
    let outcome = block_on(
        fixture
            .provider
            .command_executor()
            .sandbox_execute(&request),
    )
    .unwrap();
    assert_eq!(outcome.sandbox_exit_code, None);
    assert!(started.elapsed() < Duration::from_secs(1));
}

#[test]
fn ordinary_command_failure_does_not_quarantine_binding() {
    let fixture = Fixture::new();
    fixture.start_ready();
    fixture
        .gateway
        .state
        .lock()
        .unwrap()
        .scripts
        .push_back(vec![Script::Event(
            SandboxMicrosandboxGatewayEvent::Failed(SandboxMicrosandboxExecFailure::NotFound),
        )]);
    let executor = fixture.provider.command_executor();
    assert_eq!(
        block_on(executor.sandbox_execute(&fixture.command)).unwrap_err(),
        SandboxCommandExecutionError::CommandNotFound
    );
    let mut next = fixture.command.clone();
    next.sandbox_command_operation_id = "operation-b".to_owned();
    assert!(block_on(executor.sandbox_execute(&next)).is_ok());
}

#[test]
fn implicit_shell_and_protected_environment_are_denied() {
    let fixture = Fixture::new();
    fixture.start_ready();
    let executor = fixture.provider.command_executor();
    let mut shell = fixture.command.clone();
    shell.sandbox_executable = "sh -c id".to_owned();
    assert_eq!(
        block_on(executor.sandbox_execute(&shell)).unwrap_err(),
        SandboxCommandExecutionError::InvalidRequest
    );
    let mut environment = fixture.command.clone();
    environment.sandbox_command_operation_id = "operation-env".to_owned();
    environment
        .sandbox_environment
        .insert("AWS_SECRET_ACCESS_KEY".to_owned(), "secret".to_owned());
    assert_eq!(
        block_on(executor.sandbox_execute(&environment)).unwrap_err(),
        SandboxCommandExecutionError::PolicyDenied
    );
    assert_eq!(fixture.gateway.count(|state| state.execs.len()), 0);
}

#[test]
fn cancellation_is_shared_across_executor_handles() {
    let fixture = Fixture::new();
    fixture.start_ready();
    fixture
        .gateway
        .state
        .lock()
        .unwrap()
        .scripts
        .push_back(vec![Script::Delay(Duration::from_secs(5))]);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("test runtime");
    let executing_provider = fixture.provider.command_executor();
    let cancelling_provider = fixture.provider.command_executor();
    let request = fixture.command.clone();
    let execution =
        runtime.spawn(async move { executing_provider.sandbox_execute(&request).await });
    runtime.block_on(fixture.gateway.dispatched.notified());
    runtime
        .block_on(cancelling_provider.sandbox_cancel("tenant-a", "microsandbox", "operation-a", 1))
        .unwrap();
    let outcome = runtime.block_on(execution).unwrap().unwrap();
    assert_eq!(outcome.sandbox_exit_code, Some(-9));
    assert_eq!(fixture.gateway.killed.load(Ordering::SeqCst), 1);
}

#[test]
fn unverified_runtime_capabilities_are_not_claimed() {
    let fixture = Fixture::new();
    let error = block_on(fixture.provider.allocate(SandboxProviderAllocationRequest {
        tenant_id: fixture.start.tenant_id.clone(),
        sandbox_workspace_id: fixture.start.sandbox_workspace_id.clone(),
        sandbox_session_id: fixture.start.sandbox_session_id.clone(),
        sandbox_id: fixture.start.sandbox_id.clone(),
        sandbox_runtime_binding_id: fixture.start.sandbox_runtime_binding_id.clone(),
        sandbox_fencing_token: fixture.start.sandbox_fencing_token,
        sandbox_required_capabilities: BTreeSet::from([RuntimeCapability::Terminal]),
        sandbox_minimum_assurance: IsolationAssurance::MicroVm,
    }))
    .unwrap_err();
    assert_eq!(
        error.sandbox_provider_error_kind(),
        SandboxProviderErrorKind::Rejected
    );
    assert!(fixture
        .provider
        .sandbox_provider_descriptor()
        .sandbox_runtime_capabilities()
        .is_empty());
    let _ = fixture.directory;
}
