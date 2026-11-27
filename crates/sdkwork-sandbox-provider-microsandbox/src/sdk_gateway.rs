use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use microsandbox::sandbox::{DestroyOptions, SandboxStatus};
use microsandbox::{ExecEvent, LocalContext, MicrosandboxError, Sandbox};
use microsandbox_types::{
    DeploymentProfile, HostPermissions, PullPolicy, RootfsSource, SecurityProfile,
    StatVirtualization, VolumeMount,
};
use tokio::sync::mpsc;

use crate::gateway::{
    SandboxMicrosandboxExec, SandboxMicrosandboxExecControl, SandboxMicrosandboxExecFailure,
    SandboxMicrosandboxExecution, SandboxMicrosandboxGateway, SandboxMicrosandboxGatewayError,
    SandboxMicrosandboxGatewayEvent, SandboxMicrosandboxLaunch, SandboxMicrosandboxObservation,
};
use crate::preflight::SandboxMicrosandboxPreflight;
use crate::MicrosandboxProviderConfig;

const EVENT_CHANNEL_CAPACITY: usize = 64;

/// Official microsandbox SDK adapter bound to one provider-private local context.
pub struct SdkMicrosandboxGateway {
    context: Arc<dyn microsandbox::Context>,
    config: MicrosandboxProviderConfig,
}

impl SdkMicrosandboxGateway {
    /// Construct an explicit local context. Ambient runtime executables must already
    /// match the digest-pinned provider configuration and pass preflight.
    ///
    /// # Errors
    ///
    /// Returns a redacted gateway error when the private context cannot be built.
    pub fn new(
        config: MicrosandboxProviderConfig,
    ) -> Result<Self, SandboxMicrosandboxGatewayError> {
        let root = config.runtime_root().join("upstream");
        let context = LocalContext::builder()
            .home(root.join("home"))
            .config_path(root.join("missing-user-config.json"))
            .sandboxes_dir(root.join("sandboxes"))
            .volumes_dir(root.join("volumes"))
            .snapshots_dir(root.join("snapshots"))
            .cache_dir(root.join("cache"))
            .logs_dir(root.join("logs"))
            .secrets_dir(root.join("secrets"))
            .deployment_profile(DeploymentProfile::MultiTenant)
            .build()
            .map_err(map_sdk_error)?;
        Ok(Self {
            context: Arc::new(context),
            config,
        })
    }

    fn sandboxes(&self) -> microsandbox::Sandboxes {
        Sandbox::ctx(self.context.as_ref())
    }

    async fn lookup(
        &self,
        name: &str,
        expected_upstream_id: Option<&str>,
    ) -> Result<Sandbox, SandboxMicrosandboxGatewayError> {
        let sandbox = self.sandboxes().get(name).await.map_err(map_sdk_error)?;
        let identity = sandbox.id().to_string();
        if expected_upstream_id.is_some_and(|expected| expected != identity) {
            return Err(SandboxMicrosandboxGatewayError::Replaced);
        }
        Ok(sandbox)
    }

    async fn inspect(
        &self,
        sandbox: &Sandbox,
        launch: &SandboxMicrosandboxLaunch,
        expected_upstream_id: Option<&str>,
    ) -> Result<SandboxMicrosandboxObservation, SandboxMicrosandboxGatewayError> {
        let info = sandbox.info().await.map_err(map_sdk_error)?;
        let upstream_id = info.id.to_string();
        if info.name != launch.name
            || expected_upstream_id.is_some_and(|expected| expected != upstream_id)
        {
            return Err(SandboxMicrosandboxGatewayError::Replaced);
        }
        let running = info.status == SandboxStatus::Running;
        if !running {
            return Ok(SandboxMicrosandboxObservation {
                upstream_id,
                running: false,
                guest_ready: false,
                policy_enforced: false,
                workspace_attached: false,
            });
        }

        let config = sandbox.config().await.map_err(map_sdk_error)?;
        let spec = config
            .local_spec()
            .ok_or(SandboxMicrosandboxGatewayError::PolicyMismatch)?;
        let policy_enforced = validate_launch_policy(spec, launch)?;
        sandbox.ping().await.map_err(map_sdk_error)?;
        let metadata = sandbox
            .fs()
            .stat_with_follow(&launch.guest_workspace, false)
            .await
            .map_err(map_sdk_error)?;
        let workspace_attached = metadata.kind == microsandbox::sandbox::FsEntryKind::Directory
            && metadata.readonly
            && launch.workspace_readonly;
        Ok(SandboxMicrosandboxObservation {
            upstream_id,
            running,
            guest_ready: true,
            policy_enforced,
            workspace_attached,
        })
    }
}

#[async_trait]
impl SandboxMicrosandboxGateway for SdkMicrosandboxGateway {
    async fn health(&self) -> Result<(), SandboxMicrosandboxGatewayError> {
        SandboxMicrosandboxPreflight::inspect(&self.config)
            .await
            .map(|_| ())
            .map_err(|_| SandboxMicrosandboxGatewayError::Unavailable)
    }

    async fn ensure_started(
        &self,
        launch: &SandboxMicrosandboxLaunch,
        expected_upstream_id: Option<&str>,
    ) -> Result<SandboxMicrosandboxObservation, SandboxMicrosandboxGatewayError> {
        if !launch.workspace_readonly {
            return Err(SandboxMicrosandboxGatewayError::PolicyMismatch);
        }
        SandboxMicrosandboxPreflight::inspect(&self.config)
            .await
            .map_err(|_| SandboxMicrosandboxGatewayError::Unavailable)?;
        let host_workspace = launch.host_workspace.clone();
        let guest_workspace = launch.guest_workspace.clone();
        let sandbox = if let Some(expected) = expected_upstream_id {
            let sandbox = self.lookup(&launch.name, Some(expected)).await?;
            if sandbox.status().await.map_err(map_sdk_error)? == SandboxStatus::Stopped {
                let started = self
                    .sandboxes()
                    .start_detached(&launch.name)
                    .await
                    .map_err(map_sdk_error)?;
                if started.id().to_string() != expected {
                    return Err(SandboxMicrosandboxGatewayError::Replaced);
                }
            }
            sandbox
        } else {
            self.sandboxes()
                .builder(launch.name.clone())
                .image(launch.image.clone())
                .cpus(launch.cpus)
                .max_cpus(launch.cpus)
                .memory(launch.memory_mib)
                .max_memory(launch.memory_mib)
                .nested_virt(false)
                .workdir(guest_workspace.clone())
                .user(launch.guest_user.clone())
                .network(|network| network.enabled(false))
                .security(SecurityProfile::Restricted)
                .deployment_profile(DeploymentProfile::MultiTenant)
                .pull_policy(PullPolicy::Never)
                .detached(true)
                .volume(guest_workspace, move |mount| {
                    mount
                        .bind(host_workspace)
                        .readonly()
                        .noexec()
                        .nosuid()
                        .nodev()
                })
                .connect_or_create()
                .await
                .map_err(map_sdk_error)?
        };
        if expected_upstream_id.is_some_and(|expected| expected != sandbox.id().to_string()) {
            return Err(SandboxMicrosandboxGatewayError::Replaced);
        }
        self.inspect(&sandbox, launch, expected_upstream_id).await
    }

    async fn observe(
        &self,
        launch: &SandboxMicrosandboxLaunch,
        expected_upstream_id: Option<&str>,
    ) -> Result<SandboxMicrosandboxObservation, SandboxMicrosandboxGatewayError> {
        SandboxMicrosandboxPreflight::inspect(&self.config)
            .await
            .map_err(|_| SandboxMicrosandboxGatewayError::Unavailable)?;
        let sandbox = self.lookup(&launch.name, expected_upstream_id).await?;
        self.inspect(&sandbox, launch, expected_upstream_id).await
    }

    async fn stop(
        &self,
        name: &str,
        expected_upstream_id: Option<&str>,
        timeout: Duration,
    ) -> Result<(), SandboxMicrosandboxGatewayError> {
        let sandbox = self.lookup(name, expected_upstream_id).await?;
        if sandbox
            .status()
            .await
            .map_err(map_sdk_error)?
            .has_active_runtime_state()
        {
            sandbox
                .stop_with_timeout(timeout)
                .await
                .map_err(map_sdk_error)?;
        }
        Ok(())
    }

    async fn destroy(
        &self,
        name: &str,
        expected_upstream_id: Option<&str>,
    ) -> Result<(), SandboxMicrosandboxGatewayError> {
        let sandbox = self.lookup(name, expected_upstream_id).await?;
        sandbox
            .destroy_with(DestroyOptions {
                force: false,
                timeout: Duration::from_secs(30),
            })
            .await
            .map_err(map_sdk_error)
    }

    async fn exec(
        &self,
        name: &str,
        launch: &SandboxMicrosandboxLaunch,
        expected_upstream_id: Option<&str>,
        request: &SandboxMicrosandboxExec,
    ) -> Result<SandboxMicrosandboxExecution, SandboxMicrosandboxGatewayError> {
        let sandbox = self.lookup(name, expected_upstream_id).await?;
        if !self
            .inspect(&sandbox, launch, expected_upstream_id)
            .await?
            .is_ready()
        {
            return Err(SandboxMicrosandboxGatewayError::PolicyMismatch);
        }
        let executable = request.executable.clone();
        let arguments = request.arguments.clone();
        let working_directory = request.working_directory.clone();
        let user = request.user.clone();
        let environment: BTreeMap<String, String> = request.environment.clone();
        let timeout = request.timeout;
        let max_process_count = request.max_process_count;
        let mut handle = sandbox
            .exec_stream_with(executable, move |options| {
                options
                    .args(arguments)
                    .cwd(working_directory)
                    .user(user)
                    .envs(environment)
                    .timeout(timeout)
                    .stdin_null()
                    .tty(false)
                    .rlimit(
                        microsandbox::sandbox::RlimitResource::Nproc,
                        max_process_count,
                    )
            })
            .await
            .map_err(map_sdk_error)?;
        let control = Arc::new(SdkExecControl(handle.control()));
        let (sender, events) = mpsc::channel(EVENT_CHANNEL_CAPACITY);
        let pump_control = Arc::clone(&control);
        let pump = tokio::spawn(async move {
            let mut terminal = false;
            loop {
                let event = handle.recv().await;
                let Some(event) = event else {
                    if !terminal {
                        let _ = sender
                            .send(SandboxMicrosandboxGatewayEvent::Failed(
                                SandboxMicrosandboxExecFailure::Unavailable,
                            ))
                            .await;
                    }
                    break;
                };
                let converted = match event {
                    ExecEvent::Started { .. } | ExecEvent::StdinError(_) => continue,
                    ExecEvent::Stdout(data) => {
                        SandboxMicrosandboxGatewayEvent::Stdout(data.to_vec())
                    }
                    ExecEvent::Stderr(data) => {
                        SandboxMicrosandboxGatewayEvent::Stderr(data.to_vec())
                    }
                    ExecEvent::Exited { code } => SandboxMicrosandboxGatewayEvent::Exited(code),
                    ExecEvent::Failed(failure) => {
                        SandboxMicrosandboxGatewayEvent::Failed(map_exec_failure(&failure))
                    }
                };
                terminal = matches!(
                    converted,
                    SandboxMicrosandboxGatewayEvent::Exited(_)
                        | SandboxMicrosandboxGatewayEvent::Failed(_)
                );
                if sender.send(converted).await.is_err() {
                    let _ = pump_control.kill().await;
                    break;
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

struct SdkExecControl(microsandbox::ExecControl);

#[async_trait]
impl SandboxMicrosandboxExecControl for SdkExecControl {
    async fn kill(&self) -> Result<(), SandboxMicrosandboxGatewayError> {
        self.0.kill().await.map_err(map_sdk_error)
    }
}

fn map_exec_failure(
    failure: &microsandbox::protocol::exec::ExecFailed,
) -> SandboxMicrosandboxExecFailure {
    use microsandbox::protocol::exec::ExecFailureKind;
    match failure.kind {
        ExecFailureKind::NotFound => SandboxMicrosandboxExecFailure::NotFound,
        ExecFailureKind::PermissionDenied | ExecFailureKind::UserSetupFailed => {
            SandboxMicrosandboxExecFailure::Denied
        }
        ExecFailureKind::BadCwd | ExecFailureKind::BadArgs | ExecFailureKind::ResourceLimit => {
            SandboxMicrosandboxExecFailure::Denied
        }
        ExecFailureKind::NotExecutable
        | ExecFailureKind::OutOfMemory
        | ExecFailureKind::PtySetupFailed => SandboxMicrosandboxExecFailure::Unavailable,
        ExecFailureKind::Other => SandboxMicrosandboxExecFailure::Internal,
    }
}

fn validate_launch_policy(
    spec: &microsandbox_types::SandboxSpec,
    launch: &SandboxMicrosandboxLaunch,
) -> Result<bool, SandboxMicrosandboxGatewayError> {
    let RootfsSource::Oci(image) = &spec.image else {
        return Ok(false);
    };
    let authorized_mount = match spec.mounts.as_slice() {
        [VolumeMount::Bind {
            host,
            guest,
            options,
            stat_virtualization,
            host_permissions,
            follow_root_symlinks,
            quota_mib,
        }] => {
            host == &launch.host_workspace
                && guest == &launch.guest_workspace
                && options.readonly
                && options.noexec
                && options.nosuid
                && options.nodev
                && options.override_uid.is_none()
                && options.override_gid.is_none()
                && *stat_virtualization == StatVirtualization::Strict
                && *host_permissions == HostPermissions::Private
                && !*follow_root_symlinks
                && quota_mib.is_none()
        }
        _ => false,
    };
    Ok(spec.name == launch.name
        && crate::config::is_safe_guest_name(&launch.guest_user)
        && !matches!(launch.guest_user.as_str(), "root" | "0")
        && crate::config::is_normalized_absolute_guest_path(&launch.guest_workspace)
        && launch.guest_workspace != "/"
        && image.reference == launch.image
        && image.root_disk.is_none()
        && spec.resources.cpus == launch.cpus
        && spec.resources.memory_mib == launch.memory_mib
        && spec.resources.max_cpus == launch.cpus
        && spec.resources.max_memory_mib == launch.memory_mib
        && spec.resources.nested_virt == Some(false)
        && spec.runtime.workdir.as_deref() == Some(launch.guest_workspace.as_str())
        && spec.runtime.user.as_deref() == Some(launch.guest_user.as_str())
        && spec.runtime.shell.is_none()
        && spec.runtime.scripts.is_empty()
        && spec.runtime.entrypoint.is_none()
        && spec.runtime.cmd.is_none()
        && spec.runtime.hostname.is_none()
        && spec.env.is_empty()
        && spec.labels.is_empty()
        && spec.rlimits.is_empty()
        && spec.patches.is_empty()
        && spec.init.is_none()
        && spec.pull_policy == PullPolicy::Never
        && spec.security_profile == SecurityProfile::Restricted
        && spec.deployment_profile == DeploymentProfile::MultiTenant
        && !spec.network.enabled
        && spec.network.ports.is_empty()
        && spec.network.policy.is_none()
        && spec.network.dns.is_none()
        && spec.network.tls.is_none()
        && spec.network.secrets.is_none()
        && spec.network.outbound_proxy.is_none()
        && spec.vsock.is_empty()
        && !spec.lifecycle.ephemeral
        && spec.lifecycle.max_duration_secs.is_none()
        && spec.lifecycle.idle_timeout_secs.is_none()
        && authorized_mount
        && launch.workspace_readonly)
}

fn map_sdk_error(error: MicrosandboxError) -> SandboxMicrosandboxGatewayError {
    match error {
        MicrosandboxError::SandboxNotFound(_) => SandboxMicrosandboxGatewayError::NotFound,
        MicrosandboxError::SandboxReplaced { .. } => SandboxMicrosandboxGatewayError::Replaced,
        MicrosandboxError::SandboxStopTimedOut { .. }
        | MicrosandboxError::StopTimeout { .. }
        | MicrosandboxError::ExecTimeout(_) => SandboxMicrosandboxGatewayError::Timeout,
        MicrosandboxError::InvalidConfig(_)
        | MicrosandboxError::InvalidWorkdir { .. }
        | MicrosandboxError::SandboxStillRunning(_) => {
            SandboxMicrosandboxGatewayError::PolicyMismatch
        }
        MicrosandboxError::RuntimeNotInstalled(_)
        | MicrosandboxError::RuntimeIncomplete(_)
        | MicrosandboxError::LibkrunfwNotFound(_)
        | MicrosandboxError::SandboxNotRunning(_) => SandboxMicrosandboxGatewayError::Unavailable,
        MicrosandboxError::ExecFailed(_) => SandboxMicrosandboxGatewayError::Internal,
        _ => SandboxMicrosandboxGatewayError::Unavailable,
    }
}

#[cfg(test)]
mod tests {
    use super::{map_exec_failure, validate_launch_policy};
    use crate::gateway::SandboxMicrosandboxLaunch;
    use microsandbox::protocol::exec::{ExecFailed, ExecFailureKind};
    use microsandbox_types::{
        CpuPlacement, DeploymentProfile, HostPermissions, MountOptions, NetworkSpec,
        OciRootfsSource, PullPolicy, RootfsSource, SandboxResources, SandboxRuntimeOptions,
        SandboxSpec, SecurityProfile, StatVirtualization, TransparentHugePagePolicy, VolumeMount,
    };
    use std::path::PathBuf;

    fn launch() -> SandboxMicrosandboxLaunch {
        SandboxMicrosandboxLaunch {
            name: "sdkwork-test".to_owned(),
            image: "registry.example/agent@sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".to_owned(),
            cpus: 2,
            memory_mib: 512,
            guest_user: "1000".to_owned(),
            guest_workspace: "/workspace".to_owned(),
            host_workspace: PathBuf::from("host-workspace"),
            workspace_readonly: true,
        }
    }

    fn spec() -> SandboxSpec {
        let launch = launch();
        SandboxSpec {
            name: launch.name.clone(),
            image: RootfsSource::Oci(OciRootfsSource {
                reference: launch.image.clone(),
                root_disk: None,
            }),
            resources: SandboxResources {
                cpus: launch.cpus,
                memory_mib: launch.memory_mib,
                max_cpus: launch.cpus,
                max_memory_mib: launch.memory_mib,
                cpu_placement: CpuPlacement::Inherit,
                placement_profile: None,
                thp: TransparentHugePagePolicy::Madvise,
                nested_virt: Some(false),
            },
            runtime: SandboxRuntimeOptions {
                workdir: Some(launch.guest_workspace.clone()),
                user: Some(launch.guest_user.clone()),
                ..SandboxRuntimeOptions::default()
            },
            mounts: vec![VolumeMount::Bind {
                host: launch.host_workspace.clone(),
                guest: launch.guest_workspace.clone(),
                options: MountOptions {
                    readonly: true,
                    noexec: true,
                    nosuid: true,
                    nodev: true,
                    override_uid: None,
                    override_gid: None,
                },
                stat_virtualization: StatVirtualization::Strict,
                host_permissions: HostPermissions::Private,
                follow_root_symlinks: false,
                quota_mib: None,
            }],
            network: NetworkSpec {
                enabled: false,
                ..NetworkSpec::default()
            },
            pull_policy: PullPolicy::Never,
            security_profile: SecurityProfile::Restricted,
            deployment_profile: DeploymentProfile::MultiTenant,
            ..SandboxSpec::default()
        }
    }

    #[test]
    fn persisted_policy_rejects_every_security_weakening() {
        let launch = launch();
        let valid = spec();
        assert!(validate_launch_policy(&valid, &launch).expect("valid policy"));

        for flag in 0..4 {
            let mut candidate = valid.clone();
            if let VolumeMount::Bind { options, .. } = &mut candidate.mounts[0] {
                match flag {
                    0 => options.readonly = false,
                    1 => options.noexec = false,
                    2 => options.nosuid = false,
                    _ => options.nodev = false,
                }
            }
            assert!(!validate_launch_policy(&candidate, &launch).expect("candidate policy"));
        }

        let mut candidate = valid.clone();
        candidate.security_profile = SecurityProfile::Default;
        assert!(!validate_launch_policy(&candidate, &launch).expect("candidate policy"));
        candidate = valid.clone();
        candidate.network.enabled = true;
        assert!(!validate_launch_policy(&candidate, &launch).expect("candidate policy"));
        candidate = valid.clone();
        candidate.lifecycle.ephemeral = true;
        assert!(!validate_launch_policy(&candidate, &launch).expect("candidate policy"));
        candidate = valid.clone();
        candidate.name = "replacement".to_owned();
        assert!(!validate_launch_policy(&candidate, &launch).expect("candidate policy"));
        candidate = valid.clone();
        candidate.mounts.push(candidate.mounts[0].clone());
        assert!(!validate_launch_policy(&candidate, &launch).expect("candidate policy"));

        let mut root_launch = launch.clone();
        root_launch.guest_user = "root".to_owned();
        assert!(!validate_launch_policy(&valid, &root_launch).expect("root policy"));
    }

    #[test]
    fn upstream_diagnostics_are_reduced_to_coarse_classes() {
        for (kind, expected) in [
            (
                ExecFailureKind::NotFound,
                super::SandboxMicrosandboxExecFailure::NotFound,
            ),
            (
                ExecFailureKind::PermissionDenied,
                super::SandboxMicrosandboxExecFailure::Denied,
            ),
            (
                ExecFailureKind::ResourceLimit,
                super::SandboxMicrosandboxExecFailure::Denied,
            ),
            (
                ExecFailureKind::OutOfMemory,
                super::SandboxMicrosandboxExecFailure::Unavailable,
            ),
            (
                ExecFailureKind::Other,
                super::SandboxMicrosandboxExecFailure::Internal,
            ),
        ] {
            assert_eq!(
                map_exec_failure(&ExecFailed {
                    kind,
                    errno: None,
                    errno_name: None,
                    message: "private host detail".to_owned(),
                    stage: None,
                }),
                expected
            );
        }
    }
}
