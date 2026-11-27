use std::fmt;
use std::path::{Path, PathBuf};

use async_trait::async_trait;

use sdkwork_sandbox_provider_spi::{
    SandboxId, SandboxRuntimeBindingId, SandboxSessionId, SandboxWorkspaceId, TenantId,
};

use crate::MicrosandboxProviderConfig;

#[derive(Clone, Eq, PartialEq)]
pub struct SandboxWorkspaceAttachment {
    pub host_path: PathBuf,
    pub readonly: bool,
}

impl fmt::Debug for SandboxWorkspaceAttachment {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SandboxWorkspaceAttachment")
            .field("host_path", &"[REDACTED]")
            .field("readonly", &self.readonly)
            .finish()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SandboxWorkspaceAttachmentResolverError {
    NotFound,
    Denied,
    Unavailable,
}

#[async_trait]
pub trait SandboxWorkspaceAttachmentPort: Send + Sync {
    async fn resolve_workspace_attachment(
        &self,
        tenant_id: &TenantId,
        workspace_id: &SandboxWorkspaceId,
        session_id: &SandboxSessionId,
        sandbox_id: &SandboxId,
        runtime_binding_id: &SandboxRuntimeBindingId,
    ) -> Result<SandboxWorkspaceAttachment, SandboxWorkspaceAttachmentResolverError>;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SandboxWorkspaceAttachmentError {
    NotFound,
    Denied,
    Unavailable,
    InvalidPath,
    WritableWorkspaceDenied,
    RuntimeRootOverlap,
    Changed,
}

pub async fn validate_workspace_attachment(
    config: &MicrosandboxProviderConfig,
    attachment: &SandboxWorkspaceAttachment,
) -> Result<PathBuf, SandboxWorkspaceAttachmentError> {
    if !attachment.readonly {
        return Err(SandboxWorkspaceAttachmentError::WritableWorkspaceDenied);
    }
    if !attachment.host_path.is_absolute() {
        return Err(SandboxWorkspaceAttachmentError::InvalidPath);
    }
    let host_path = tokio::fs::canonicalize(&attachment.host_path)
        .await
        .map_err(|_| SandboxWorkspaceAttachmentError::InvalidPath)?;
    if !tokio::fs::metadata(&host_path)
        .await
        .map_err(|_| SandboxWorkspaceAttachmentError::InvalidPath)?
        .is_dir()
    {
        return Err(SandboxWorkspaceAttachmentError::InvalidPath);
    }
    let runtime_root = tokio::fs::canonicalize(config.runtime_root())
        .await
        .map_err(|_| SandboxWorkspaceAttachmentError::InvalidPath)?;
    if host_path.starts_with(&runtime_root) || runtime_root.starts_with(&host_path) {
        return Err(SandboxWorkspaceAttachmentError::RuntimeRootOverlap);
    }
    Ok(host_path)
}

pub async fn revalidate_workspace_attachment(
    config: &MicrosandboxProviderConfig,
    expected_host_path: &Path,
) -> Result<(), SandboxWorkspaceAttachmentError> {
    let current = tokio::fs::canonicalize(expected_host_path)
        .await
        .map_err(|_| SandboxWorkspaceAttachmentError::Changed)?;
    if current != expected_host_path {
        return Err(SandboxWorkspaceAttachmentError::Changed);
    }
    validate_workspace_attachment(
        config,
        &SandboxWorkspaceAttachment {
            host_path: expected_host_path.to_path_buf(),
            readonly: true,
        },
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::validate_workspace_attachment;
    use crate::MicrosandboxProviderConfig;

    fn config(root: &std::path::Path) -> MicrosandboxProviderConfig {
        MicrosandboxProviderConfig::builder()
            .runtime_root(root.to_path_buf())
            .image("registry.example.com/agent@sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
            .msb_path(root.join("msb"))
            .libkrunfw_path(root.join("libkrunfw.so"))
            .msb_sha256("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")
            .libkrunfw_sha256("cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc")
            .build()
            .expect("valid config")
    }

    #[tokio::test]
    async fn workspace_must_be_read_only_and_outside_runtime_root() {
        let temp = tempfile::tempdir().expect("tempdir");
        let runtime = temp.path().join("runtime");
        let workspace = temp.path().join("workspace");
        tokio::fs::create_dir_all(&runtime)
            .await
            .expect("runtime dir");
        tokio::fs::create_dir_all(&workspace)
            .await
            .expect("workspace dir");
        let config = config(&runtime);
        assert!(validate_workspace_attachment(
            &config,
            &super::SandboxWorkspaceAttachment {
                host_path: workspace.clone(),
                readonly: false,
            },
        )
        .await
        .is_err());
        assert!(validate_workspace_attachment(
            &config,
            &super::SandboxWorkspaceAttachment {
                host_path: runtime,
                readonly: true,
            },
        )
        .await
        .is_err());
        assert!(validate_workspace_attachment(
            &config,
            &super::SandboxWorkspaceAttachment {
                host_path: workspace,
                readonly: true,
            },
        )
        .await
        .is_ok());
    }
}
