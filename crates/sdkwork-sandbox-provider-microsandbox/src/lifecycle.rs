//! Provider-neutral microsandbox lifecycle over the official SDK gateway.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use sdkwork_sandbox_provider_spi::{
    SandboxProvider, SandboxProviderAllocation, SandboxProviderAllocationRef,
    SandboxProviderAllocationRequest, SandboxProviderDescriptor, SandboxProviderDestroyRequest,
    SandboxProviderError, SandboxProviderErrorKind, SandboxProviderHealth,
    SandboxProviderHealthStatus, SandboxProviderId, SandboxProviderKind, SandboxProviderOperation,
    SandboxProviderReadiness, SandboxProviderResult, SandboxProviderStartRequest,
    SandboxProviderStopRequest,
};
use sha2::{Digest, Sha256};
use tokio::time::timeout;
use uuid::Uuid;

use crate::command_executor::{LiveCommandRegistry, SandboxMicrosandboxCommandExecutor};
use crate::command_store::CommandStore;
use crate::gateway::{
    SandboxMicrosandboxGateway, SandboxMicrosandboxGatewayError, SandboxMicrosandboxLaunch,
    SandboxMicrosandboxObservation,
};
use crate::ownership::RuntimeRootLock;
use crate::persist::SandboxPersistenceError;
use crate::preflight::SandboxMicrosandboxPreflight;
use crate::state::{
    BindingOperationError, BindingOperationGuard, BindingOperationRegistry, BindingRecord,
    BindingStatus, BindingStore, FencingStore, SandboxFencingError,
};
use crate::workspace::{
    validate_workspace_attachment, SandboxWorkspaceAttachmentPort,
    SandboxWorkspaceAttachmentResolverError,
};
use crate::MicrosandboxProviderConfig;

/// Why a provider could not be constructed.
#[derive(Debug, thiserror::Error)]
pub enum MicrosandboxProviderConstructionError {
    #[error("microsandbox provider identity is invalid")]
    Identity(#[from] sdkwork_sandbox_provider_spi::SandboxIdentifierError),
    #[error("microsandbox provider-private state is unavailable")]
    State(#[from] SandboxPersistenceError),
}

pub(crate) struct MicrosandboxProviderState {
    pub config: MicrosandboxProviderConfig,
    pub gateway: Arc<dyn SandboxMicrosandboxGateway>,
    pub workspace: Arc<dyn SandboxWorkspaceAttachmentPort>,
    pub bindings: BindingStore,
    pub fencing: FencingStore,
    pub commands: Arc<CommandStore>,
    pub live: Arc<LiveCommandRegistry>,
    pub operations: Arc<BindingOperationRegistry>,
    _runtime_root_lock: RuntimeRootLock,
}

/// Microsandbox provider adapter. All upstream mutations pass through the
/// injectable official-SDK gateway and are fenced before dispatch.
pub struct MicrosandboxProvider {
    state: Arc<MicrosandboxProviderState>,
    descriptor: SandboxProviderDescriptor,
    provider_id: SandboxProviderId,
}

impl fmt::Debug for MicrosandboxProvider {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MicrosandboxProvider")
            .field("provider_id", &self.provider_id)
            .finish_non_exhaustive()
    }
}

impl MicrosandboxProvider {
    /// Constructs the provider and its command executor over one immutable
    /// configuration and one provider-private state directory.
    ///
    /// # Errors
    ///
    /// Returns an error when identity parsing or durable state initialization fails.
    pub fn new(
        config: MicrosandboxProviderConfig,
        gateway: Arc<dyn SandboxMicrosandboxGateway>,
        workspace: Arc<dyn SandboxWorkspaceAttachmentPort>,
    ) -> Result<Self, MicrosandboxProviderConstructionError> {
        let provider_id = SandboxProviderId::parse(config.provider_id())?;
        let provider_kind = SandboxProviderKind::parse("microsandbox")?;
        let descriptor = SandboxProviderDescriptor::new(
            provider_id.clone(),
            provider_kind,
            config.verified_capabilities().iter().copied(),
            config.isolation_assurance(),
        );
        create_private_directory(config.runtime_root())?;
        let runtime_root_lock = RuntimeRootLock::acquire(config.runtime_root())?;
        let state_root = config.runtime_root().join("sdkwork-state");
        create_private_directory(&state_root)?;
        let bindings = BindingStore::open(&state_root, config.max_bindings())?;
        let fencing = FencingStore::open(&state_root)?;
        let command_directory = state_root.join("commands");
        create_private_directory(&command_directory)?;
        let commands = Arc::new(CommandStore::open(
            &command_directory,
            config.command_history_limit(),
        )?);
        Ok(Self {
            state: Arc::new(MicrosandboxProviderState {
                config,
                gateway,
                workspace,
                bindings,
                fencing,
                commands,
                live: Arc::new(LiveCommandRegistry::default()),
                operations: Arc::new(BindingOperationRegistry::default()),
                _runtime_root_lock: runtime_root_lock,
            }),
            descriptor,
            provider_id,
        })
    }

    /// Returns an executor sharing this provider's immutable policy, durable
    /// operation facts, gateway, and workspace authorization port.
    #[must_use]
    pub fn command_executor(&self) -> SandboxMicrosandboxCommandExecutor {
        SandboxMicrosandboxCommandExecutor::new(Arc::clone(&self.state))
    }

    fn error(
        &self,
        operation: SandboxProviderOperation,
        kind: SandboxProviderErrorKind,
    ) -> SandboxProviderError {
        SandboxProviderError::new(self.provider_id.clone(), operation, kind)
    }

    fn fencing(
        &self,
        request: &BindingIdentity<'_>,
        operation: SandboxProviderOperation,
    ) -> Result<(), SandboxProviderError> {
        if request.token == 0 {
            return Err(self.error(operation, SandboxProviderErrorKind::Rejected));
        }
        match self.state.fencing.observe(
            &provider_scoped_name(request.tenant, request.binding),
            request.token,
        ) {
            Ok(()) => Ok(()),
            Err(SandboxFencingError::Stale) => {
                Err(self.error(operation, SandboxProviderErrorKind::Rejected))
            }
            Err(SandboxFencingError::Store) => {
                self.state.operations.mark_unavailable();
                Err(self.error(operation, SandboxProviderErrorKind::Unavailable))
            }
        }
    }

    fn enter(
        &self,
        binding: &str,
        operation: SandboxProviderOperation,
        allow_unavailable: bool,
    ) -> Result<BindingOperationGuard, SandboxProviderError> {
        self.state
            .operations
            .enter(binding, allow_unavailable)
            .map_err(|error| {
                self.error(
                    operation,
                    match error {
                        BindingOperationError::Conflict => SandboxProviderErrorKind::Conflict,
                        BindingOperationError::Unavailable => SandboxProviderErrorKind::Unavailable,
                    },
                )
            })
    }

    fn launch(&self, record: &BindingRecord) -> SandboxMicrosandboxLaunch {
        SandboxMicrosandboxLaunch {
            name: record.name.clone(),
            image: record.image.clone(),
            cpus: record.cpus,
            memory_mib: record.memory_mib,
            guest_user: record.guest_user.clone(),
            guest_workspace: record.guest_workspace.clone(),
            host_workspace: record.host_workspace.clone(),
            workspace_readonly: record.workspace_readonly,
        }
    }

    fn persist_status(
        &self,
        operation: SandboxProviderOperation,
        record: &BindingRecord,
        status: BindingStatus,
        upstream_id: Option<String>,
    ) -> Result<BindingRecord, SandboxProviderError> {
        let mut updated = record.clone();
        updated.status = status;
        if let Some(upstream_id) = upstream_id {
            updated.upstream_id = Some(upstream_id);
        }
        self.state.bindings.upsert(updated.clone()).map_err(|_| {
            self.state.operations.mark_unavailable();
            self.error(operation, SandboxProviderErrorKind::Unavailable)
        })?;
        Ok(updated)
    }

    fn gateway_kind(error: SandboxMicrosandboxGatewayError) -> SandboxProviderErrorKind {
        match error {
            SandboxMicrosandboxGatewayError::NotFound => SandboxProviderErrorKind::Conflict,
            SandboxMicrosandboxGatewayError::Replaced => SandboxProviderErrorKind::Conflict,
            SandboxMicrosandboxGatewayError::PolicyMismatch => SandboxProviderErrorKind::Rejected,
            SandboxMicrosandboxGatewayError::Timeout => SandboxProviderErrorKind::Timeout,
            SandboxMicrosandboxGatewayError::CleanupFailed
            | SandboxMicrosandboxGatewayError::Unavailable => SandboxProviderErrorKind::Unavailable,
            SandboxMicrosandboxGatewayError::Internal => SandboxProviderErrorKind::Internal,
        }
    }

    async fn observe(
        &self,
        record: &BindingRecord,
        budget: Duration,
    ) -> Result<SandboxMicrosandboxObservation, SandboxProviderError> {
        timeout(
            budget,
            self.state
                .gateway
                .observe(&self.launch(record), record.upstream_id.as_deref()),
        )
        .await
        .map_err(|_| {
            self.error(
                SandboxProviderOperation::Start,
                SandboxProviderErrorKind::Timeout,
            )
        })?
        .map_err(|error| self.error(SandboxProviderOperation::Start, Self::gateway_kind(error)))
    }

    fn readiness(observation: &SandboxMicrosandboxObservation) -> SandboxProviderReadiness {
        SandboxProviderReadiness {
            sandbox_provider_ready: observation.is_ready(),
            sandbox_policy_enforced: observation.policy_enforced,
            sandbox_workspace_attached: observation.workspace_attached,
        }
    }
}

struct BindingIdentity<'a> {
    tenant: &'a str,
    binding: &'a str,
    token: u64,
}

pub(crate) fn allocation_identity_matches(
    record: &BindingRecord,
    tenant: &str,
    binding: &str,
    session: &str,
    sandbox: &str,
) -> bool {
    record.tenant_id == tenant
        && record.runtime_binding_id == binding
        && record.session_id == session
        && record.sandbox_id == sandbox
}

fn allocation_reference(
    provider_id: &SandboxProviderId,
    value: &str,
) -> Result<SandboxProviderAllocationRef, SandboxProviderError> {
    SandboxProviderAllocationRef::new(value).map_err(|_| {
        SandboxProviderError::new(
            provider_id.clone(),
            SandboxProviderOperation::Allocate,
            SandboxProviderErrorKind::Internal,
        )
    })
}

pub(crate) fn provider_scoped_name(tenant: &str, binding: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(b"sdkwork-microsandbox-name-v1");
    for value in [tenant, binding] {
        hash.update((value.len() as u64).to_be_bytes());
        hash.update(value.as_bytes());
    }
    format!("sdkwork-{:x}", hash.finalize())
}

pub(crate) fn binding_launch(record: &BindingRecord) -> SandboxMicrosandboxLaunch {
    SandboxMicrosandboxLaunch {
        name: record.name.clone(),
        image: record.image.clone(),
        cpus: record.cpus,
        memory_mib: record.memory_mib,
        guest_user: record.guest_user.clone(),
        guest_workspace: record.guest_workspace.clone(),
        host_workspace: record.host_workspace.clone(),
        workspace_readonly: record.workspace_readonly,
    }
}

fn create_private_directory(path: &std::path::Path) -> Result<(), SandboxPersistenceError> {
    std::fs::create_dir_all(path).map_err(|_| SandboxPersistenceError::Io)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
            .map_err(|_| SandboxPersistenceError::Io)?;
    }
    Ok(())
}

#[async_trait]
impl SandboxProvider for MicrosandboxProvider {
    fn sandbox_provider_descriptor(&self) -> &SandboxProviderDescriptor {
        &self.descriptor
    }

    async fn sandbox_provider_health(&self) -> SandboxProviderResult<SandboxProviderHealth> {
        let available = !self.state.operations.is_unavailable()
            && timeout(
                self.state.config.lifecycle_timeout(),
                SandboxMicrosandboxPreflight::inspect(&self.state.config),
            )
            .await
            .ok()
            .and_then(|report| report.ok())
            .is_some_and(|report| {
                report.linux_host
                    && report.kvm_accessible
                    && report.runtime_pair_verified
                    && report.runtime_root_private
            });
        Ok(SandboxProviderHealth {
            sandbox_provider_health_status: if available {
                SandboxProviderHealthStatus::Ready
            } else {
                SandboxProviderHealthStatus::Unavailable
            },
        })
    }

    async fn allocate(
        &self,
        request: SandboxProviderAllocationRequest,
    ) -> SandboxProviderResult<SandboxProviderAllocation> {
        if !self.descriptor.satisfies_sandbox_requirements(
            &request.sandbox_required_capabilities,
            request.sandbox_minimum_assurance,
        ) {
            return Err(self.error(
                SandboxProviderOperation::Allocate,
                SandboxProviderErrorKind::Rejected,
            ));
        }
        let name = provider_scoped_name(
            request.tenant_id.as_str(),
            request.sandbox_runtime_binding_id.as_str(),
        );
        let _inflight = self.enter(&name, SandboxProviderOperation::Allocate, false)?;
        self.fencing(
            &BindingIdentity {
                tenant: request.tenant_id.as_str(),
                binding: request.sandbox_runtime_binding_id.as_str(),
                token: request.sandbox_fencing_token.value(),
            },
            SandboxProviderOperation::Allocate,
        )?;
        if let Some(existing) = self.state.bindings.get(&name).map_err(|_| {
            self.error(
                SandboxProviderOperation::Allocate,
                SandboxProviderErrorKind::Unavailable,
            )
        })? {
            if existing.status == BindingStatus::Destroyed
                || existing.workspace_id != request.sandbox_workspace_id.as_str()
                || !allocation_identity_matches(
                    &existing,
                    request.tenant_id.as_str(),
                    request.sandbox_runtime_binding_id.as_str(),
                    request.sandbox_session_id.as_str(),
                    request.sandbox_id.as_str(),
                )
            {
                return Err(self.error(
                    SandboxProviderOperation::Allocate,
                    SandboxProviderErrorKind::Conflict,
                ));
            }
            let mut updated = existing;
            updated.fencing_token = request.sandbox_fencing_token.value();
            let reference = updated.allocation_reference.clone();
            self.state.bindings.upsert(updated).map_err(|_| {
                self.state.operations.mark_unavailable();
                self.error(
                    SandboxProviderOperation::Allocate,
                    SandboxProviderErrorKind::Unavailable,
                )
            })?;
            return Ok(SandboxProviderAllocation {
                sandbox_allocation_reference: allocation_reference(&self.provider_id, &reference)?,
            });
        }
        let attachment = timeout(
            self.state.config.lifecycle_timeout(),
            self.state.workspace.resolve_workspace_attachment(
                &request.tenant_id,
                &request.sandbox_workspace_id,
                &request.sandbox_session_id,
                &request.sandbox_id,
                &request.sandbox_runtime_binding_id,
            ),
        )
        .await
        .map_err(|_| {
            self.error(
                SandboxProviderOperation::Allocate,
                SandboxProviderErrorKind::Timeout,
            )
        })?
        .map_err(|error| {
            self.error(
                SandboxProviderOperation::Allocate,
                match error {
                    SandboxWorkspaceAttachmentResolverError::NotFound => {
                        SandboxProviderErrorKind::Rejected
                    }
                    SandboxWorkspaceAttachmentResolverError::Denied => {
                        SandboxProviderErrorKind::Rejected
                    }
                    SandboxWorkspaceAttachmentResolverError::Unavailable => {
                        SandboxProviderErrorKind::Unavailable
                    }
                },
            )
        })?;
        let host_workspace = timeout(
            self.state.config.lifecycle_timeout(),
            validate_workspace_attachment(&self.state.config, &attachment),
        )
        .await
        .map_err(|_| {
            self.error(
                SandboxProviderOperation::Allocate,
                SandboxProviderErrorKind::Timeout,
            )
        })?
        .map_err(|_| {
            self.error(
                SandboxProviderOperation::Allocate,
                SandboxProviderErrorKind::Rejected,
            )
        })?;
        let record = BindingRecord {
            tenant_id: request.tenant_id.as_str().to_owned(),
            workspace_id: request.sandbox_workspace_id.as_str().to_owned(),
            session_id: request.sandbox_session_id.as_str().to_owned(),
            sandbox_id: request.sandbox_id.as_str().to_owned(),
            runtime_binding_id: request.sandbox_runtime_binding_id.as_str().to_owned(),
            allocation_reference: format!("msalloc:{}", Uuid::new_v4()),
            fencing_token: request.sandbox_fencing_token.value(),
            name,
            upstream_id: None,
            status: BindingStatus::Allocated,
            host_workspace,
            workspace_readonly: true,
            image: self.state.config.image().to_owned(),
            cpus: self.state.config.cpus(),
            memory_mib: self.state.config.memory_mib(),
            guest_user: self.state.config.guest_user().to_owned(),
            guest_workspace: self.state.config.guest_workspace().to_owned(),
            executable_registry: self.state.config.executable_registry().clone(),
            allowed_environment: self.state.config.allowed_environment().clone(),
        };
        self.state.bindings.upsert(record.clone()).map_err(|_| {
            self.state.operations.mark_unavailable();
            self.error(
                SandboxProviderOperation::Allocate,
                SandboxProviderErrorKind::Unavailable,
            )
        })?;
        Ok(SandboxProviderAllocation {
            sandbox_allocation_reference: allocation_reference(
                &self.provider_id,
                &record.allocation_reference,
            )?,
        })
    }

    async fn start(
        &self,
        request: SandboxProviderStartRequest,
    ) -> SandboxProviderResult<SandboxProviderReadiness> {
        let name = provider_scoped_name(
            request.tenant_id.as_str(),
            request.sandbox_runtime_binding_id.as_str(),
        );
        let _inflight = self.enter(&name, SandboxProviderOperation::Start, false)?;
        self.fencing(
            &BindingIdentity {
                tenant: request.tenant_id.as_str(),
                binding: request.sandbox_runtime_binding_id.as_str(),
                token: request.sandbox_fencing_token.value(),
            },
            SandboxProviderOperation::Start,
        )?;
        let mut record = self
            .state
            .bindings
            .get(&name)
            .map_err(|_| {
                self.error(
                    SandboxProviderOperation::Start,
                    SandboxProviderErrorKind::Unavailable,
                )
            })?
            .ok_or_else(|| {
                self.error(
                    SandboxProviderOperation::Start,
                    SandboxProviderErrorKind::Conflict,
                )
            })?;
        if record.workspace_id != request.sandbox_workspace_id.as_str()
            || !allocation_identity_matches(
                &record,
                request.tenant_id.as_str(),
                request.sandbox_runtime_binding_id.as_str(),
                request.sandbox_session_id.as_str(),
                request.sandbox_id.as_str(),
            )
            || record.allocation_reference
                != request.sandbox_allocation_reference.expose_to_provider()
        {
            return Err(self.error(
                SandboxProviderOperation::Start,
                SandboxProviderErrorKind::Rejected,
            ));
        }
        if record.status == BindingStatus::Destroyed {
            return Err(self.error(
                SandboxProviderOperation::Start,
                SandboxProviderErrorKind::Conflict,
            ));
        }
        record.fencing_token = request.sandbox_fencing_token.value();
        self.state.bindings.upsert(record.clone()).map_err(|_| {
            self.state.operations.mark_unavailable();
            self.error(
                SandboxProviderOperation::Start,
                SandboxProviderErrorKind::Unavailable,
            )
        })?;
        let attachment = timeout(
            self.state.config.readiness_timeout(),
            self.state.workspace.resolve_workspace_attachment(
                &request.tenant_id,
                &request.sandbox_workspace_id,
                &request.sandbox_session_id,
                &request.sandbox_id,
                &request.sandbox_runtime_binding_id,
            ),
        )
        .await
        .map_err(|_| {
            self.error(
                SandboxProviderOperation::Start,
                SandboxProviderErrorKind::Timeout,
            )
        })?
        .map_err(|error| {
            self.error(
                SandboxProviderOperation::Start,
                match error {
                    SandboxWorkspaceAttachmentResolverError::NotFound
                    | SandboxWorkspaceAttachmentResolverError::Denied => {
                        SandboxProviderErrorKind::Rejected
                    }
                    SandboxWorkspaceAttachmentResolverError::Unavailable => {
                        SandboxProviderErrorKind::Unavailable
                    }
                },
            )
        })?;
        let host_workspace = timeout(
            self.state.config.readiness_timeout(),
            validate_workspace_attachment(&self.state.config, &attachment),
        )
        .await
        .map_err(|_| {
            self.error(
                SandboxProviderOperation::Start,
                SandboxProviderErrorKind::Timeout,
            )
        })?
        .map_err(|_| {
            self.error(
                SandboxProviderOperation::Start,
                SandboxProviderErrorKind::Rejected,
            )
        })?;
        if host_workspace != record.host_workspace || !attachment.readonly {
            return Err(self.error(
                SandboxProviderOperation::Start,
                SandboxProviderErrorKind::Rejected,
            ));
        }
        let observation = if matches!(
            record.status,
            BindingStatus::Quarantined | BindingStatus::Running
        ) {
            self.observe(&record, self.state.config.readiness_timeout())
                .await?
        } else {
            timeout(
                self.state.config.lifecycle_timeout(),
                self.state
                    .gateway
                    .ensure_started(&self.launch(&record), record.upstream_id.as_deref()),
            )
            .await
            .map_err(|_| {
                let _ = self.persist_status(
                    SandboxProviderOperation::Start,
                    &record,
                    BindingStatus::Quarantined,
                    None,
                );
                self.error(
                    SandboxProviderOperation::Start,
                    SandboxProviderErrorKind::Timeout,
                )
            })?
            .map_err(|error| {
                if matches!(
                    error,
                    SandboxMicrosandboxGatewayError::Timeout
                        | SandboxMicrosandboxGatewayError::CleanupFailed
                        | SandboxMicrosandboxGatewayError::Unavailable
                ) {
                    let _ = self.persist_status(
                        SandboxProviderOperation::Start,
                        &record,
                        BindingStatus::Quarantined,
                        None,
                    );
                }
                self.error(SandboxProviderOperation::Start, Self::gateway_kind(error))
            })?
        };
        let readiness = Self::readiness(&observation);
        let status = if readiness.is_sandbox_running_ready() {
            BindingStatus::Running
        } else {
            BindingStatus::Quarantined
        };
        self.persist_status(
            SandboxProviderOperation::Start,
            &record,
            status,
            Some(observation.upstream_id),
        )?;
        Ok(readiness)
    }

    async fn stop(&self, request: SandboxProviderStopRequest) -> SandboxProviderResult<()> {
        let name = provider_scoped_name(
            request.tenant_id.as_str(),
            request.sandbox_runtime_binding_id.as_str(),
        );
        let _inflight = self.enter(&name, SandboxProviderOperation::Stop, true)?;
        self.fencing(
            &BindingIdentity {
                tenant: request.tenant_id.as_str(),
                binding: request.sandbox_runtime_binding_id.as_str(),
                token: request.sandbox_fencing_token.value(),
            },
            SandboxProviderOperation::Stop,
        )?;
        let record = self
            .state
            .bindings
            .get(&name)
            .map_err(|_| {
                self.error(
                    SandboxProviderOperation::Stop,
                    SandboxProviderErrorKind::Unavailable,
                )
            })?
            .ok_or_else(|| {
                self.error(
                    SandboxProviderOperation::Stop,
                    SandboxProviderErrorKind::Conflict,
                )
            })?;
        if !allocation_identity_matches(
            &record,
            request.tenant_id.as_str(),
            request.sandbox_runtime_binding_id.as_str(),
            request.sandbox_session_id.as_str(),
            request.sandbox_id.as_str(),
        ) || record.allocation_reference
            != request.sandbox_allocation_reference.expose_to_provider()
        {
            return Err(self.error(
                SandboxProviderOperation::Stop,
                SandboxProviderErrorKind::Rejected,
            ));
        }
        if record.status == BindingStatus::Stopped {
            return Ok(());
        }
        if record.status == BindingStatus::Destroyed {
            return Err(self.error(
                SandboxProviderOperation::Stop,
                SandboxProviderErrorKind::Conflict,
            ));
        }
        if record.status == BindingStatus::Quarantined {
            return Err(self.error(
                SandboxProviderOperation::Stop,
                SandboxProviderErrorKind::Conflict,
            ));
        }
        let result = timeout(
            self.state.config.shutdown_timeout(),
            self.state.gateway.stop(
                &record.name,
                record.upstream_id.as_deref(),
                self.state.config.shutdown_timeout(),
            ),
        )
        .await;
        match result {
            Ok(Ok(())) | Ok(Err(SandboxMicrosandboxGatewayError::NotFound)) => {
                self.persist_status(
                    SandboxProviderOperation::Stop,
                    &record,
                    BindingStatus::Stopped,
                    None,
                )?;
                Ok(())
            }
            Ok(Err(error)) => {
                let _ = self.persist_status(
                    SandboxProviderOperation::Stop,
                    &record,
                    BindingStatus::Quarantined,
                    None,
                );
                Err(self.error(SandboxProviderOperation::Stop, Self::gateway_kind(error)))
            }
            Err(_) => {
                let _ = self.persist_status(
                    SandboxProviderOperation::Stop,
                    &record,
                    BindingStatus::Quarantined,
                    None,
                );
                Err(self.error(
                    SandboxProviderOperation::Stop,
                    SandboxProviderErrorKind::Timeout,
                ))
            }
        }
    }

    async fn destroy(&self, request: SandboxProviderDestroyRequest) -> SandboxProviderResult<()> {
        let name = provider_scoped_name(
            request.tenant_id.as_str(),
            request.sandbox_runtime_binding_id.as_str(),
        );
        let _inflight = self.enter(&name, SandboxProviderOperation::Destroy, true)?;
        self.fencing(
            &BindingIdentity {
                tenant: request.tenant_id.as_str(),
                binding: request.sandbox_runtime_binding_id.as_str(),
                token: request.sandbox_fencing_token.value(),
            },
            SandboxProviderOperation::Destroy,
        )?;
        let Some(record) = self.state.bindings.get(&name).map_err(|_| {
            self.error(
                SandboxProviderOperation::Destroy,
                SandboxProviderErrorKind::Unavailable,
            )
        })?
        else {
            return Ok(());
        };
        if !allocation_identity_matches(
            &record,
            request.tenant_id.as_str(),
            request.sandbox_runtime_binding_id.as_str(),
            request.sandbox_session_id.as_str(),
            request.sandbox_id.as_str(),
        ) {
            return Err(self.error(
                SandboxProviderOperation::Destroy,
                SandboxProviderErrorKind::Rejected,
            ));
        }
        if request
            .sandbox_allocation_reference
            .as_ref()
            .is_some_and(|reference| reference.expose_to_provider() != record.allocation_reference)
        {
            return Err(self.error(
                SandboxProviderOperation::Destroy,
                SandboxProviderErrorKind::Rejected,
            ));
        }
        if record.status != BindingStatus::Destroyed {
            self.persist_status(
                SandboxProviderOperation::Destroy,
                &record,
                BindingStatus::Destroyed,
                None,
            )?;
        }
        let result = timeout(
            self.state.config.cleanup_timeout(),
            self.state
                .gateway
                .destroy(&record.name, record.upstream_id.as_deref()),
        )
        .await;
        match result {
            Ok(Ok(())) | Ok(Err(SandboxMicrosandboxGatewayError::NotFound)) => {
                self.state.bindings.remove(&name).map_err(|_| {
                    self.state.operations.mark_unavailable();
                    self.error(
                        SandboxProviderOperation::Destroy,
                        SandboxProviderErrorKind::Unavailable,
                    )
                })?;
                Ok(())
            }
            Ok(Err(error)) => {
                Err(self.error(SandboxProviderOperation::Destroy, Self::gateway_kind(error)))
            }
            Err(_) => Err(self.error(
                SandboxProviderOperation::Destroy,
                SandboxProviderErrorKind::Timeout,
            )),
        }
    }
}
