//! Bounded, durable command execution over the microsandbox SDK gateway.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use sdkwork_sandbox_provider_spi::{
    sandbox_command_execution_fingerprint, SandboxCommandExecutionError,
    SandboxCommandExecutionRequest, SandboxCommandExecutor, SandboxCommandOutcome, SandboxId,
    SandboxRuntimeBindingId, SandboxSessionId, SandboxWorkspaceId, TenantId,
};
use tokio::sync::mpsc;
use tokio::time::timeout;

use crate::admission::{admit_sandbox_command, SandboxCommandPolicy};
use crate::command_store::{map_begin_result, CommandKey, CommandStore};
use crate::gateway::{
    SandboxMicrosandboxExecControl, SandboxMicrosandboxExecution, SandboxMicrosandboxGatewayError,
    SandboxMicrosandboxGatewayEvent,
};
use crate::lifecycle::{
    allocation_identity_matches, binding_launch, provider_scoped_name, MicrosandboxProviderState,
};
use crate::state::{BindingOperationError, BindingRecord, BindingStatus, SandboxFencingError};
use crate::workspace::{validate_workspace_attachment, SandboxWorkspaceAttachmentResolverError};

const MAX_LIVE_COMMANDS: usize = 1_024;
const MAX_LIVE_COMMANDS_PER_TENANT: usize = 128;
const MAX_RESERVED_OUTPUT_BYTES: u64 = 1 << 30;
const MAX_RESERVED_OUTPUT_BYTES_PER_TENANT: u64 = 1 << 28;

#[derive(Default)]
struct TenantCommandBudget {
    commands: usize,
    output_bytes: u64,
}

struct LiveCommand {
    fencing_token: u64,
    output_bytes: u64,
    cancelled: Arc<AtomicBool>,
    control: Mutex<Option<Arc<dyn SandboxMicrosandboxExecControl>>>,
}

#[derive(Default)]
pub(crate) struct LiveCommandRegistry {
    state: Mutex<LiveCommandState>,
}

#[derive(Default)]
struct LiveCommandState {
    commands: HashMap<CommandKey, LiveCommand>,
    tenants: HashMap<String, TenantCommandBudget>,
    output_bytes: u64,
}

impl LiveCommandRegistry {
    fn insert(
        &self,
        key: &CommandKey,
        command: LiveCommand,
    ) -> Result<(), SandboxCommandExecutionError> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if state.commands.contains_key(key) {
            return Err(SandboxCommandExecutionError::OperationInProgress);
        }
        let tenant = state.tenants.get(&key.0);
        if state.commands.len() >= MAX_LIVE_COMMANDS
            || tenant.is_some_and(|budget| budget.commands >= MAX_LIVE_COMMANDS_PER_TENANT)
            || state.output_bytes.saturating_add(command.output_bytes) > MAX_RESERVED_OUTPUT_BYTES
            || tenant.is_some_and(|budget| {
                budget.output_bytes.saturating_add(command.output_bytes)
                    > MAX_RESERVED_OUTPUT_BYTES_PER_TENANT
            })
        {
            return Err(SandboxCommandExecutionError::PolicyDenied);
        }
        let tenant = state.tenants.entry(key.0.clone()).or_default();
        tenant.commands += 1;
        tenant.output_bytes = tenant.output_bytes.saturating_add(command.output_bytes);
        state.output_bytes = state.output_bytes.saturating_add(command.output_bytes);
        state.commands.insert(key.clone(), command);
        Ok(())
    }

    fn remove(&self, key: &CommandKey) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(removed) = state.commands.remove(key) {
            state.output_bytes = state.output_bytes.saturating_sub(removed.output_bytes);
            if let Some(budget) = state.tenants.get_mut(&key.0) {
                budget.commands = budget.commands.saturating_sub(1);
                budget.output_bytes = budget.output_bytes.saturating_sub(removed.output_bytes);
                if budget.commands == 0 {
                    state.tenants.remove(&key.0);
                }
            }
        }
    }

    fn cancellation(
        &self,
        key: &CommandKey,
        token: u64,
    ) -> Result<Option<Arc<dyn SandboxMicrosandboxExecControl>>, SandboxCommandExecutionError> {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(command) = state.commands.get(key) else {
            return Ok(None);
        };
        if command.fencing_token != token {
            return Err(SandboxCommandExecutionError::StaleFencing);
        }
        command.cancelled.store(true, Ordering::Release);
        let control = command
            .control
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        Ok(control)
    }

    fn set_control(
        &self,
        key: &CommandKey,
        control: Arc<dyn SandboxMicrosandboxExecControl>,
    ) -> Result<bool, SandboxCommandExecutionError> {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let command = state
            .commands
            .get(key)
            .ok_or(SandboxCommandExecutionError::ResultUnavailable)?;
        let cancelled = command.cancelled.load(Ordering::Acquire);
        *command
            .control
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(control);
        Ok(cancelled)
    }

    fn is_cancelled(&self, key: &CommandKey) -> bool {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .commands
            .get(key)
            .is_some_and(|command| command.cancelled.load(Ordering::Acquire))
    }
}

struct LiveCommandGuard {
    registry: Arc<LiveCommandRegistry>,
    state: Arc<MicrosandboxProviderState>,
    key: CommandKey,
    name: String,
    active: bool,
}

impl LiveCommandGuard {
    fn disarm(&mut self) {
        self.active = false;
    }
}

impl Drop for LiveCommandGuard {
    fn drop(&mut self) {
        self.registry.remove(&self.key);
        if self.active {
            if self.state.commands.interrupt(&self.key).is_err() {
                self.state.operations.mark_unavailable();
            }
            let _ = SandboxMicrosandboxCommandExecutor::quarantine_state(&self.state, &self.name);
        }
    }
}

/// Command executor sharing one provider's immutable policy and durable facts.
pub struct SandboxMicrosandboxCommandExecutor {
    state: Arc<MicrosandboxProviderState>,
    commands: Arc<CommandStore>,
    live: Arc<LiveCommandRegistry>,
}

impl SandboxMicrosandboxCommandExecutor {
    pub(crate) fn new(state: Arc<MicrosandboxProviderState>) -> Self {
        let live = Arc::clone(&state.live);
        Self {
            commands: Arc::clone(&state.commands),
            state,
            live,
        }
    }

    fn quarantine(&self, name: &str) -> Result<(), SandboxCommandExecutionError> {
        Self::quarantine_state(&self.state, name)
    }

    fn quarantine_state(
        state: &MicrosandboxProviderState,
        name: &str,
    ) -> Result<(), SandboxCommandExecutionError> {
        let record = state
            .bindings
            .get(name)
            .map_err(|_| {
                state.operations.mark_unavailable();
                SandboxCommandExecutionError::ProviderUnavailable
            })?
            .ok_or(SandboxCommandExecutionError::StaleFencing)?;
        if !matches!(
            record.status,
            BindingStatus::Running | BindingStatus::Quarantined
        ) {
            return Ok(());
        }
        state
            .bindings
            .upsert(BindingRecord {
                status: BindingStatus::Quarantined,
                ..record
            })
            .map_err(|_| {
                state.operations.mark_unavailable();
                SandboxCommandExecutionError::ProviderUnavailable
            })
    }

    fn gateway_error(error: SandboxMicrosandboxGatewayError) -> SandboxCommandExecutionError {
        match error {
            SandboxMicrosandboxGatewayError::Unavailable => {
                SandboxCommandExecutionError::ProviderUnavailable
            }
            SandboxMicrosandboxGatewayError::NotFound => {
                SandboxCommandExecutionError::ResultUnavailable
            }
            SandboxMicrosandboxGatewayError::Replaced => SandboxCommandExecutionError::StaleFencing,
            SandboxMicrosandboxGatewayError::PolicyMismatch => {
                SandboxCommandExecutionError::PolicyDenied
            }
            SandboxMicrosandboxGatewayError::Timeout => {
                SandboxCommandExecutionError::ResultUnavailable
            }
            SandboxMicrosandboxGatewayError::CleanupFailed => {
                SandboxCommandExecutionError::ResultUnavailable
            }
            SandboxMicrosandboxGatewayError::Internal => {
                SandboxCommandExecutionError::InternalFailure
            }
        }
    }

    async fn kill(
        &self,
        control: &Arc<dyn SandboxMicrosandboxExecControl>,
        cleanup: Duration,
    ) -> Result<(), SandboxCommandExecutionError> {
        timeout(cleanup, control.kill())
            .await
            .map_err(|_| SandboxCommandExecutionError::ResultUnavailable)?
            .map_err(Self::gateway_error)
    }
}

#[async_trait]
impl SandboxCommandExecutor for SandboxMicrosandboxCommandExecutor {
    async fn sandbox_execute(
        &self,
        request: &SandboxCommandExecutionRequest,
    ) -> Result<SandboxCommandOutcome, SandboxCommandExecutionError> {
        request
            .sandbox_command_limits
            .validate()
            .map_err(|_| SandboxCommandExecutionError::InvalidRequest)?;
        if request.sandbox_fencing_token == 0
            || request.sandbox_provider_id != self.state.config.provider_id()
        {
            return Err(SandboxCommandExecutionError::InvalidRequest);
        }
        let key: CommandKey = (
            request.sandbox_tenant_id.clone(),
            request.sandbox_provider_id.clone(),
            request.sandbox_command_operation_id.clone(),
        );
        let fingerprint = sandbox_command_execution_fingerprint(request);
        let name = provider_scoped_name(
            &request.sandbox_tenant_id,
            &request.sandbox_runtime_binding_id,
        );
        let _operation =
            self.state
                .operations
                .enter(&name, false)
                .map_err(|error| match error {
                    BindingOperationError::Conflict => {
                        SandboxCommandExecutionError::OperationInProgress
                    }
                    BindingOperationError::Unavailable => {
                        SandboxCommandExecutionError::ProviderUnavailable
                    }
                })?;
        if let Err(error) = self
            .state
            .fencing
            .observe(&name, request.sandbox_fencing_token)
        {
            return Err(match error {
                SandboxFencingError::Stale => SandboxCommandExecutionError::StaleFencing,
                SandboxFencingError::Store => {
                    self.state.operations.mark_unavailable();
                    SandboxCommandExecutionError::ProviderUnavailable
                }
            });
        }
        let mut record = self
            .state
            .bindings
            .get(&name)
            .map_err(|_| SandboxCommandExecutionError::ProviderUnavailable)?
            .ok_or(SandboxCommandExecutionError::StaleFencing)?;
        if record.status != BindingStatus::Running
            || record.fencing_token > request.sandbox_fencing_token
            || record.workspace_id != request.sandbox_workspace_id
            || !allocation_identity_matches(
                &record,
                &request.sandbox_tenant_id,
                &request.sandbox_runtime_binding_id,
                &request.sandbox_session_id,
                &request.sandbox_id,
            )
        {
            return Err(SandboxCommandExecutionError::StaleFencing);
        }
        if record.fencing_token < request.sandbox_fencing_token {
            record.fencing_token = request.sandbox_fencing_token;
            self.state.bindings.upsert(record.clone()).map_err(|_| {
                self.state.operations.mark_unavailable();
                SandboxCommandExecutionError::ProviderUnavailable
            })?;
        }
        let tenant = TenantId::parse(&request.sandbox_tenant_id)
            .map_err(|_| SandboxCommandExecutionError::InvalidRequest)?;
        let workspace = SandboxWorkspaceId::parse(&request.sandbox_workspace_id)
            .map_err(|_| SandboxCommandExecutionError::InvalidRequest)?;
        let session = SandboxSessionId::parse(&request.sandbox_session_id)
            .map_err(|_| SandboxCommandExecutionError::InvalidRequest)?;
        let sandbox = SandboxId::parse(&request.sandbox_id)
            .map_err(|_| SandboxCommandExecutionError::InvalidRequest)?;
        let binding = SandboxRuntimeBindingId::parse(&request.sandbox_runtime_binding_id)
            .map_err(|_| SandboxCommandExecutionError::InvalidRequest)?;
        let attachment = timeout(
            self.state.config.readiness_timeout(),
            self.state
                .workspace
                .resolve_workspace_attachment(&tenant, &workspace, &session, &sandbox, &binding),
        )
        .await
        .map_err(|_| SandboxCommandExecutionError::ProviderUnavailable)?
        .map_err(|error| match error {
            SandboxWorkspaceAttachmentResolverError::NotFound
            | SandboxWorkspaceAttachmentResolverError::Denied => {
                SandboxCommandExecutionError::PolicyDenied
            }
            SandboxWorkspaceAttachmentResolverError::Unavailable => {
                SandboxCommandExecutionError::ProviderUnavailable
            }
        })?;
        let host_workspace = timeout(
            self.state.config.readiness_timeout(),
            validate_workspace_attachment(&self.state.config, &attachment),
        )
        .await
        .map_err(|_| SandboxCommandExecutionError::ProviderUnavailable)?
        .map_err(|_| SandboxCommandExecutionError::PolicyDenied)?;
        if host_workspace != record.host_workspace || !attachment.readonly {
            return Err(SandboxCommandExecutionError::PolicyDenied);
        }
        let admitted = admit_sandbox_command(
            request,
            &SandboxCommandPolicy {
                executable_registry: record.executable_registry.clone(),
                allowed_environment: record.allowed_environment.clone(),
                guest_user: record.guest_user.clone(),
                guest_workspace: record.guest_workspace.clone(),
            },
        )?;
        let result = self
            .commands
            .begin(&key, &fingerprint)
            .map_err(|_| SandboxCommandExecutionError::ResultUnavailable)?;
        if let Some(outcome) = map_begin_result(result)? {
            return Ok(outcome);
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        let output_bytes = request
            .sandbox_command_limits
            .sandbox_stdout_byte_limit
            .saturating_add(request.sandbox_command_limits.sandbox_stderr_byte_limit);
        self.live
            .insert(
                &key,
                LiveCommand {
                    fencing_token: request.sandbox_fencing_token,
                    output_bytes,
                    cancelled: Arc::clone(&cancelled),
                    control: Mutex::new(None),
                },
            )
            .inspect_err(|_| {
                let _ = self.commands.interrupt(&key);
            })?;
        let mut _guard = LiveCommandGuard {
            registry: Arc::clone(&self.live),
            state: Arc::clone(&self.state),
            key: key.clone(),
            name: name.clone(),
            active: true,
        };
        let deadline = Instant::now()
            + Duration::from_millis(request.sandbox_command_limits.sandbox_timeout_ms);
        let SandboxMicrosandboxExecution {
            mut events,
            control,
            mut pump,
        } = match timeout(
            deadline.saturating_duration_since(Instant::now()),
            self.state.gateway.exec(
                &record.name,
                &binding_launch(&record),
                record.upstream_id.as_deref(),
                &admitted,
            ),
        )
        .await
        {
            Ok(Ok(execution)) => execution,
            Ok(Err(error)) => {
                let _ = self.commands.interrupt(&key);
                let _ = self.quarantine(&name);
                return Err(Self::gateway_error(error));
            }
            Err(_) => {
                let _ = self.commands.interrupt(&key);
                let _ = self.quarantine(&name);
                return Err(SandboxCommandExecutionError::ResultUnavailable);
            }
        };
        if self
            .live
            .set_control(&key, Arc::clone(&control))
            .inspect_err(|_| {
                let _ = self.commands.interrupt(&key);
                let _ = self.quarantine(&name);
            })?
            || cancelled.load(Ordering::Acquire)
        {
            if let Err(error) = self
                .kill(
                    &control,
                    Duration::from_millis(
                        request.sandbox_command_limits.sandbox_cleanup_timeout_ms,
                    ),
                )
                .await
            {
                let _ = self.commands.interrupt(&key);
                let _ = self.quarantine(&name);
                return Err(error);
            }
        }
        let outcome = self
            .pump_outcome(&key, &mut events, &control, request, &name, deadline)
            .await;
        let _ = timeout(
            Duration::from_millis(request.sandbox_command_limits.sandbox_cleanup_timeout_ms),
            &mut pump,
        )
        .await;
        if pump.is_finished() {
            drop(pump);
        } else {
            pump.abort();
        }
        match outcome {
            Ok(outcome) => {
                self.commands.complete(&key, &outcome).map_err(|_| {
                    let _ = self.quarantine(&name);
                    SandboxCommandExecutionError::ResultUnavailable
                })?;
                _guard.disarm();
                Ok(outcome)
            }
            Err(error) => {
                let _ = self.commands.interrupt(&key);
                if matches!(
                    error,
                    SandboxCommandExecutionError::ResultUnavailable
                        | SandboxCommandExecutionError::ProviderUnavailable
                ) {
                    let _ = self.quarantine(&name);
                }
                Err(error)
            }
        }
    }

    async fn sandbox_cancel(
        &self,
        tenant_id: &str,
        provider_id: &str,
        operation_id: &str,
        fencing_token: u64,
    ) -> Result<(), SandboxCommandExecutionError> {
        let key: CommandKey = (
            tenant_id.to_owned(),
            provider_id.to_owned(),
            operation_id.to_owned(),
        );
        let control = self.live.cancellation(&key, fencing_token)?;
        if control.is_none() {
            return Ok(());
        }
        if let Some(control) = control {
            self.kill(&control, self.state.config.cleanup_timeout())
                .await?;
        }
        Ok(())
    }
}

impl SandboxMicrosandboxCommandExecutor {
    async fn pump_outcome(
        &self,
        key: &CommandKey,
        events: &mut mpsc::Receiver<SandboxMicrosandboxGatewayEvent>,
        control: &Arc<dyn SandboxMicrosandboxExecControl>,
        request: &SandboxCommandExecutionRequest,
        name: &str,
        deadline: Instant,
    ) -> Result<SandboxCommandOutcome, SandboxCommandExecutionError> {
        let limits = request.sandbox_command_limits;
        let cleanup = Duration::from_millis(limits.sandbox_cleanup_timeout_ms);
        let mut hard_deadline = deadline + cleanup;
        let mut terminating = false;
        let mut timed_out = false;
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let mut stdout_truncated = false;
        let mut stderr_truncated = false;
        loop {
            let now = Instant::now();
            if !terminating && now >= deadline {
                terminating = true;
                timed_out = true;
                hard_deadline = deadline + cleanup;
                if let Err(error) = self.kill(control, cleanup).await {
                    let _ = self.quarantine(name);
                    return Err(error);
                }
            }
            if terminating && Instant::now() >= hard_deadline {
                let _ = self.quarantine(name);
                return Err(SandboxCommandExecutionError::ResultUnavailable);
            }
            let wait_until = if terminating { hard_deadline } else { deadline };
            let event = tokio::select! {
                event = events.recv() => event,
                _ = tokio::time::sleep_until(wait_until.into()) => continue,
            };
            let Some(event) = event else {
                let _ = self.quarantine(name);
                return Err(SandboxCommandExecutionError::ResultUnavailable);
            };
            match event {
                SandboxMicrosandboxGatewayEvent::Stdout(data) => {
                    let remaining = limits
                        .sandbox_stdout_byte_limit
                        .saturating_sub(stdout.len() as u64)
                        as usize;
                    let accepted = data.len().min(remaining);
                    stdout.extend_from_slice(&data[..accepted]);
                    if accepted < data.len() {
                        stdout_truncated = true;
                        if !terminating {
                            terminating = true;
                            hard_deadline = Instant::now() + cleanup;
                            if let Err(error) = self.kill(control, cleanup).await {
                                let _ = self.quarantine(name);
                                return Err(error);
                            }
                        }
                    }
                }
                SandboxMicrosandboxGatewayEvent::Stderr(data) => {
                    let remaining = limits
                        .sandbox_stderr_byte_limit
                        .saturating_sub(stderr.len() as u64)
                        as usize;
                    let accepted = data.len().min(remaining);
                    stderr.extend_from_slice(&data[..accepted]);
                    if accepted < data.len() {
                        stderr_truncated = true;
                        if !terminating {
                            terminating = true;
                            hard_deadline = Instant::now() + cleanup;
                            if let Err(error) = self.kill(control, cleanup).await {
                                let _ = self.quarantine(name);
                                return Err(error);
                            }
                        }
                    }
                }
                SandboxMicrosandboxGatewayEvent::Exited(code) => {
                    return Ok(SandboxCommandOutcome {
                        sandbox_exit_code: if timed_out || Instant::now() >= deadline {
                            None
                        } else {
                            Some(code)
                        },
                        sandbox_stdout: stdout,
                        sandbox_stderr: stderr,
                        sandbox_stdout_truncated: stdout_truncated,
                        sandbox_stderr_truncated: stderr_truncated,
                    });
                }
                SandboxMicrosandboxGatewayEvent::Failed(failure) => {
                    if matches!(
                        failure,
                        crate::gateway::SandboxMicrosandboxExecFailure::Unavailable
                            | crate::gateway::SandboxMicrosandboxExecFailure::Internal
                    ) {
                        let _ = self.quarantine(name);
                    }
                    return Err(match failure {
                        crate::gateway::SandboxMicrosandboxExecFailure::NotFound => {
                            SandboxCommandExecutionError::CommandNotFound
                        }
                        crate::gateway::SandboxMicrosandboxExecFailure::Denied => {
                            SandboxCommandExecutionError::PolicyDenied
                        }
                        crate::gateway::SandboxMicrosandboxExecFailure::Unavailable => {
                            SandboxCommandExecutionError::ProviderUnavailable
                        }
                        crate::gateway::SandboxMicrosandboxExecFailure::Internal => {
                            SandboxCommandExecutionError::InternalFailure
                        }
                    });
                }
            }
            if self.live.is_cancelled(key) && !terminating {
                terminating = true;
                hard_deadline = Instant::now() + cleanup;
                if let Err(error) = self.kill(control, cleanup).await {
                    let _ = self.quarantine(name);
                    return Err(error);
                }
            }
        }
    }
}
