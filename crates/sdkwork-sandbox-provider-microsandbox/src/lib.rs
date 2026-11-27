//! Candidate microsandbox Provider adapter (`REQ-2026-0035`).
//!
//! The official SDK owns VM processes and transport. This crate owns admission,
//! fencing, durable operation facts, workspace authorization, and output bounds.

#![forbid(unsafe_code)]

mod admission;
mod command_executor;
mod command_store;
pub mod config;
pub mod gateway;
pub mod lifecycle;
mod ownership;
mod persist;
pub mod preflight;
pub mod sdk_gateway;
mod state;
pub mod workspace;

pub use command_executor::SandboxMicrosandboxCommandExecutor;

pub use config::{
    MicrosandboxIsolationEvidence, MicrosandboxIsolationEvidenceBuilder,
    MicrosandboxProviderConfig, MicrosandboxProviderConfigBuilder, MicrosandboxProviderConfigError,
};
pub use gateway::{
    SandboxMicrosandboxExec, SandboxMicrosandboxExecControl, SandboxMicrosandboxExecFailure,
    SandboxMicrosandboxExecution, SandboxMicrosandboxGateway, SandboxMicrosandboxGatewayError,
    SandboxMicrosandboxGatewayEvent, SandboxMicrosandboxLaunch, SandboxMicrosandboxObservation,
};
pub use lifecycle::MicrosandboxProvider;
pub use preflight::{SandboxMicrosandboxPreflight, SandboxMicrosandboxPreflightReport};
pub use sdk_gateway::SdkMicrosandboxGateway;
pub use workspace::{
    SandboxWorkspaceAttachment, SandboxWorkspaceAttachmentPort,
    SandboxWorkspaceAttachmentResolverError,
};
