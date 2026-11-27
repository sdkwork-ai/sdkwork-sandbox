use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

#[derive(Clone, Eq, PartialEq)]
pub struct SandboxMicrosandboxLaunch {
    pub name: String,
    pub image: String,
    pub cpus: u8,
    pub memory_mib: u32,
    pub guest_user: String,
    pub guest_workspace: String,
    pub host_workspace: PathBuf,
    pub workspace_readonly: bool,
}

#[derive(Clone, Eq, PartialEq)]
pub struct SandboxMicrosandboxObservation {
    pub upstream_id: String,
    pub running: bool,
    pub guest_ready: bool,
    pub policy_enforced: bool,
    pub workspace_attached: bool,
}

impl SandboxMicrosandboxObservation {
    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.running && self.guest_ready && self.policy_enforced && self.workspace_attached
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct SandboxMicrosandboxExec {
    pub executable: String,
    pub arguments: Vec<String>,
    pub working_directory: String,
    pub user: String,
    pub environment: BTreeMap<String, String>,
    pub timeout: Duration,
    pub max_process_count: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SandboxMicrosandboxExecFailure {
    NotFound,
    Denied,
    Unavailable,
    Internal,
}

#[derive(Clone, Eq, PartialEq)]
pub enum SandboxMicrosandboxGatewayEvent {
    Stdout(Vec<u8>),
    Stderr(Vec<u8>),
    Exited(i32),
    Failed(SandboxMicrosandboxExecFailure),
}

#[async_trait]
pub trait SandboxMicrosandboxExecControl: Send + Sync {
    async fn kill(&self) -> Result<(), SandboxMicrosandboxGatewayError>;
}

pub struct SandboxMicrosandboxExecution {
    pub events: mpsc::Receiver<SandboxMicrosandboxGatewayEvent>,
    pub control: Arc<dyn SandboxMicrosandboxExecControl>,
    pub pump: JoinHandle<()>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SandboxMicrosandboxGatewayError {
    Unavailable,
    NotFound,
    Replaced,
    PolicyMismatch,
    Timeout,
    CleanupFailed,
    Internal,
}

#[async_trait]
pub trait SandboxMicrosandboxGateway: Send + Sync {
    async fn health(&self) -> Result<(), SandboxMicrosandboxGatewayError>;

    async fn ensure_started(
        &self,
        launch: &SandboxMicrosandboxLaunch,
        expected_upstream_id: Option<&str>,
    ) -> Result<SandboxMicrosandboxObservation, SandboxMicrosandboxGatewayError>;

    async fn observe(
        &self,
        launch: &SandboxMicrosandboxLaunch,
        expected_upstream_id: Option<&str>,
    ) -> Result<SandboxMicrosandboxObservation, SandboxMicrosandboxGatewayError>;

    async fn stop(
        &self,
        name: &str,
        expected_upstream_id: Option<&str>,
        timeout: Duration,
    ) -> Result<(), SandboxMicrosandboxGatewayError>;

    async fn destroy(
        &self,
        name: &str,
        expected_upstream_id: Option<&str>,
    ) -> Result<(), SandboxMicrosandboxGatewayError>;

    async fn exec(
        &self,
        name: &str,
        launch: &SandboxMicrosandboxLaunch,
        expected_upstream_id: Option<&str>,
        request: &SandboxMicrosandboxExec,
    ) -> Result<SandboxMicrosandboxExecution, SandboxMicrosandboxGatewayError>;
}

#[cfg(test)]
mod tests {
    use super::SandboxMicrosandboxObservation;

    #[test]
    fn readiness_requires_every_observation_fact() {
        let ready = SandboxMicrosandboxObservation {
            upstream_id: "upstream".to_owned(),
            running: true,
            guest_ready: true,
            policy_enforced: true,
            workspace_attached: true,
        };
        assert!(ready.is_ready());
        for missing in 0..4 {
            let mut observation = ready.clone();
            match missing {
                0 => observation.running = false,
                1 => observation.guest_ready = false,
                2 => observation.policy_enforced = false,
                _ => observation.workspace_attached = false,
            }
            assert!(!observation.is_ready());
        }
    }
}
