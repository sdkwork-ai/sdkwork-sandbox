use std::error::Error;
#[cfg(any(target_os = "linux", test))]
use std::ffi::OsStr;
#[cfg(any(target_os = "linux", test))]
use std::path::{Path, PathBuf};

#[cfg(any(target_os = "linux", test))]
use sha2::{Digest, Sha256};
#[cfg(any(target_os = "linux", test))]
use tokio::fs::File;
#[cfg(any(target_os = "linux", test))]
use tokio::io::AsyncReadExt;

use crate::MicrosandboxProviderConfig;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SandboxMicrosandboxPreflightReport {
    pub linux_host: bool,
    pub kvm_accessible: bool,
    pub runtime_pair_verified: bool,
    pub runtime_root_private: bool,
}

impl SandboxMicrosandboxPreflightReport {
    #[must_use]
    pub fn is_ready(self) -> bool {
        self.linux_host
            && self.kvm_accessible
            && self.runtime_pair_verified
            && self.runtime_root_private
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SandboxMicrosandboxPreflightError {
    UnsupportedHost,
    RuntimeRoot,
    KvmUnavailable,
    RuntimeArtifact,
    RuntimeResolution,
    AmbientAgentOverride,
    DigestMismatch,
    ArtifactTooLarge,
    Io,
}

impl std::fmt::Display for SandboxMicrosandboxPreflightError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::UnsupportedHost => "microsandbox production preflight supports Linux KVM only",
            Self::RuntimeRoot => "microsandbox runtime root could not be secured",
            Self::KvmUnavailable => "microsandbox KVM device is unavailable",
            Self::RuntimeArtifact => "microsandbox runtime artifact could not be read",
            Self::RuntimeResolution => "microsandbox runtime pair could not be resolved",
            Self::AmbientAgentOverride => "ambient microsandbox agent override is forbidden",
            Self::DigestMismatch => "microsandbox runtime artifact digest does not match",
            Self::ArtifactTooLarge => {
                "microsandbox runtime artifact exceeds the verification bound"
            }
            Self::Io => "microsandbox preflight I/O failed",
        })
    }
}

impl Error for SandboxMicrosandboxPreflightError {}

pub struct SandboxMicrosandboxPreflight;

impl SandboxMicrosandboxPreflight {
    pub async fn inspect(
        config: &MicrosandboxProviderConfig,
    ) -> Result<SandboxMicrosandboxPreflightReport, SandboxMicrosandboxPreflightError> {
        #[cfg(not(target_os = "linux"))]
        {
            let _ = config;
            Err(SandboxMicrosandboxPreflightError::UnsupportedHost)
        }
        #[cfg(target_os = "linux")]
        {
            inspect_linux(config).await
        }
    }
}

#[cfg(target_os = "linux")]
async fn inspect_linux(
    config: &MicrosandboxProviderConfig,
) -> Result<SandboxMicrosandboxPreflightReport, SandboxMicrosandboxPreflightError> {
    if !is_supported_architecture(std::env::consts::ARCH) {
        return Err(SandboxMicrosandboxPreflightError::UnsupportedHost);
    }
    use std::os::unix::fs::PermissionsExt;

    tokio::fs::create_dir_all(config.runtime_root())
        .await
        .map_err(|_| SandboxMicrosandboxPreflightError::RuntimeRoot)?;
    tokio::fs::set_permissions(
        config.runtime_root(),
        std::fs::Permissions::from_mode(0o700),
    )
    .await
    .map_err(|_| SandboxMicrosandboxPreflightError::RuntimeRoot)?;
    let runtime_root_metadata = tokio::fs::metadata(config.runtime_root())
        .await
        .map_err(|_| SandboxMicrosandboxPreflightError::RuntimeRoot)?;
    if !runtime_root_metadata.is_dir() || runtime_root_metadata.permissions().mode() & 0o077 != 0 {
        return Err(SandboxMicrosandboxPreflightError::RuntimeRoot);
    }

    let kvm_accessible = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/kvm")
        .is_ok();
    if !kvm_accessible {
        return Err(SandboxMicrosandboxPreflightError::KvmUnavailable);
    }
    validate_ambient_agent_override(std::env::var_os("MSB_AGENTD_PATH").as_deref())?;
    verify_ambient_runtime_path("MSB_PATH", config.msb_path()).await?;
    verify_ambient_runtime_path("MSB_LIBKRUNFW_PATH", config.libkrunfw_path()).await?;

    verify_digest(config.msb_path(), config.msb_sha256()).await?;
    verify_digest(config.libkrunfw_path(), config.libkrunfw_sha256()).await?;

    let mut global_config = microsandbox::config::GlobalConfig::default();
    global_config.paths.msb = Some(config.msb_path().clone());
    global_config.paths.libkrunfw = Some(config.libkrunfw_path().clone());
    let resolved = microsandbox::setup::resolve_runtime(&global_config)
        .map_err(|_| SandboxMicrosandboxPreflightError::RuntimeResolution)?;
    let msb = tokio::fs::canonicalize(&resolved.msb_path)
        .await
        .map_err(|_| SandboxMicrosandboxPreflightError::RuntimeResolution)?;
    let libkrunfw = tokio::fs::canonicalize(&resolved.libkrunfw_path)
        .await
        .map_err(|_| SandboxMicrosandboxPreflightError::RuntimeResolution)?;
    let expected_msb = tokio::fs::canonicalize(config.msb_path())
        .await
        .map_err(|_| SandboxMicrosandboxPreflightError::RuntimeResolution)?;
    let expected_libkrunfw = tokio::fs::canonicalize(config.libkrunfw_path())
        .await
        .map_err(|_| SandboxMicrosandboxPreflightError::RuntimeResolution)?;
    if msb != expected_msb || libkrunfw != expected_libkrunfw {
        return Err(SandboxMicrosandboxPreflightError::RuntimeResolution);
    }

    Ok(SandboxMicrosandboxPreflightReport {
        linux_host: true,
        kvm_accessible,
        runtime_pair_verified: true,
        runtime_root_private: true,
    })
}

#[cfg(any(target_os = "linux", test))]
fn is_supported_architecture(architecture: &str) -> bool {
    matches!(architecture, "x86_64" | "aarch64")
}

#[cfg(any(target_os = "linux", test))]
fn validate_ambient_agent_override(
    value: Option<&OsStr>,
) -> Result<(), SandboxMicrosandboxPreflightError> {
    if value.is_some() {
        Err(SandboxMicrosandboxPreflightError::AmbientAgentOverride)
    } else {
        Ok(())
    }
}

#[cfg(any(target_os = "linux", test))]
async fn verify_ambient_runtime_path(
    variable: &str,
    expected: &Path,
) -> Result<(), SandboxMicrosandboxPreflightError> {
    let ambient = std::env::var_os(variable)
        .map(PathBuf::from)
        .ok_or(SandboxMicrosandboxPreflightError::RuntimeResolution)?;
    let ambient = tokio::fs::canonicalize(ambient)
        .await
        .map_err(|_| SandboxMicrosandboxPreflightError::RuntimeResolution)?;
    let expected = tokio::fs::canonicalize(expected)
        .await
        .map_err(|_| SandboxMicrosandboxPreflightError::RuntimeResolution)?;
    if ambient != expected {
        return Err(SandboxMicrosandboxPreflightError::RuntimeResolution);
    }
    Ok(())
}

#[cfg(any(target_os = "linux", test))]
async fn verify_digest(
    path: &Path,
    expected: &[u8; 32],
) -> Result<(), SandboxMicrosandboxPreflightError> {
    let mut file = File::open(path)
        .await
        .map_err(|_| SandboxMicrosandboxPreflightError::RuntimeArtifact)?;
    let metadata = file
        .metadata()
        .await
        .map_err(|_| SandboxMicrosandboxPreflightError::RuntimeArtifact)?;
    if !metadata.is_file() || metadata.len() > 512 * 1024 * 1024 {
        return Err(SandboxMicrosandboxPreflightError::ArtifactTooLarge);
    }
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let count = file
            .read(&mut buffer)
            .await
            .map_err(|_| SandboxMicrosandboxPreflightError::Io)?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    if hasher.finalize().as_slice() != expected {
        return Err(SandboxMicrosandboxPreflightError::DigestMismatch);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        is_supported_architecture, validate_ambient_agent_override, verify_ambient_runtime_path,
        verify_digest, SandboxMicrosandboxPreflightError, SandboxMicrosandboxPreflightReport,
    };
    use sha2::{Digest, Sha256};

    #[test]
    fn every_preflight_fact_is_required() {
        let ready = SandboxMicrosandboxPreflightReport {
            linux_host: true,
            kvm_accessible: true,
            runtime_pair_verified: true,
            runtime_root_private: true,
        };
        assert!(ready.is_ready());
        for missing in 0..4 {
            let mut report = ready;
            match missing {
                0 => report.linux_host = false,
                1 => report.kvm_accessible = false,
                2 => report.runtime_pair_verified = false,
                _ => report.runtime_root_private = false,
            }
            assert!(!report.is_ready());
        }
    }

    #[test]
    fn only_supported_kvm_architectures_pass() {
        assert!(is_supported_architecture("x86_64"));
        assert!(is_supported_architecture("aarch64"));
        assert!(!is_supported_architecture("riscv64"));
    }

    #[test]
    fn ambient_agent_override_is_always_rejected() {
        assert!(validate_ambient_agent_override(None).is_ok());
        assert_eq!(
            validate_ambient_agent_override(Some(std::ffi::OsStr::new("/tmp/agentd"))),
            Err(SandboxMicrosandboxPreflightError::AmbientAgentOverride)
        );
    }

    #[tokio::test]
    async fn ambient_runtime_path_must_resolve_to_the_pinned_artifact() {
        let directory = tempfile::tempdir().expect("tempdir");
        let artifact = directory.path().join("msb");
        let other = directory.path().join("other-msb");
        tokio::fs::write(&artifact, b"pinned")
            .await
            .expect("write pinned");
        tokio::fs::write(&other, b"other")
            .await
            .expect("write other");
        let variable = "SDKWORK_TEST_MICROSANDBOX_AMBIENT_RUNTIME_PATH";
        std::env::remove_var(variable);
        assert_eq!(
            verify_ambient_runtime_path(variable, &artifact).await,
            Err(SandboxMicrosandboxPreflightError::RuntimeResolution)
        );
        std::env::set_var(variable, &artifact);
        verify_ambient_runtime_path(variable, &artifact)
            .await
            .expect("matching runtime path");
        std::env::set_var(variable, &other);
        assert_eq!(
            verify_ambient_runtime_path(variable, &artifact).await,
            Err(SandboxMicrosandboxPreflightError::RuntimeResolution)
        );
        std::env::remove_var(variable);
    }

    #[tokio::test]
    async fn artifact_digest_rejects_tampering_and_missing_files() {
        let directory = tempfile::tempdir().expect("tempdir");
        let artifact = directory.path().join("msb");
        tokio::fs::write(&artifact, b"pinned artifact")
            .await
            .expect("write artifact");
        let expected: [u8; 32] = Sha256::digest(b"pinned artifact").into();
        verify_digest(&artifact, &expected)
            .await
            .expect("matching digest");
        tokio::fs::write(&artifact, b"tampered artifact")
            .await
            .expect("tamper artifact");
        assert_eq!(
            verify_digest(&artifact, &expected).await,
            Err(SandboxMicrosandboxPreflightError::DigestMismatch)
        );
        assert_eq!(
            verify_digest(&directory.path().join("missing"), &expected).await,
            Err(SandboxMicrosandboxPreflightError::RuntimeArtifact)
        );
    }
}
