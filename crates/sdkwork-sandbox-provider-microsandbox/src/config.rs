use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

use sdkwork_sandbox_provider_spi::{IsolationAssurance, RuntimeCapability};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MicrosandboxIsolationEvidence {
    evidence_id: String,
    provider_id: String,
    target_id: String,
    architecture: String,
    image: String,
    msb_sha256: [u8; 32],
    libkrunfw_sha256: [u8; 32],
    kvm_verified: bool,
    restricted_policy_verified: bool,
}

impl MicrosandboxIsolationEvidence {
    #[must_use]
    pub fn builder() -> MicrosandboxIsolationEvidenceBuilder {
        MicrosandboxIsolationEvidenceBuilder::default()
    }

    #[must_use]
    pub fn evidence_id(&self) -> &str {
        &self.evidence_id
    }

    #[must_use]
    pub fn target_id(&self) -> &str {
        &self.target_id
    }
}

#[derive(Clone)]
pub struct MicrosandboxIsolationEvidenceBuilder {
    evidence_id: String,
    provider_id: String,
    target_id: String,
    architecture: String,
    image: String,
    msb_sha256: Option<String>,
    libkrunfw_sha256: Option<String>,
    kvm_verified: bool,
    restricted_policy_verified: bool,
}

impl Default for MicrosandboxIsolationEvidenceBuilder {
    fn default() -> Self {
        Self {
            evidence_id: String::new(),
            provider_id: String::new(),
            target_id: String::new(),
            architecture: String::new(),
            image: String::new(),
            msb_sha256: None,
            libkrunfw_sha256: None,
            kvm_verified: false,
            restricted_policy_verified: false,
        }
    }
}

impl MicrosandboxIsolationEvidenceBuilder {
    #[must_use]
    pub fn evidence_id(mut self, value: impl Into<String>) -> Self {
        self.evidence_id = value.into();
        self
    }

    #[must_use]
    pub fn provider_id(mut self, value: impl Into<String>) -> Self {
        self.provider_id = value.into();
        self
    }

    #[must_use]
    pub fn target_id(mut self, value: impl Into<String>) -> Self {
        self.target_id = value.into();
        self
    }

    #[must_use]
    pub fn architecture(mut self, value: impl Into<String>) -> Self {
        self.architecture = value.into();
        self
    }

    #[must_use]
    pub fn image(mut self, value: impl Into<String>) -> Self {
        self.image = value.into();
        self
    }

    #[must_use]
    pub fn msb_sha256(mut self, value: impl Into<String>) -> Self {
        self.msb_sha256 = Some(value.into());
        self
    }

    #[must_use]
    pub fn libkrunfw_sha256(mut self, value: impl Into<String>) -> Self {
        self.libkrunfw_sha256 = Some(value.into());
        self
    }

    #[must_use]
    pub fn kvm_verified(mut self, value: bool) -> Self {
        self.kvm_verified = value;
        self
    }

    #[must_use]
    pub fn restricted_policy_verified(mut self, value: bool) -> Self {
        self.restricted_policy_verified = value;
        self
    }

    pub fn build(self) -> Result<MicrosandboxIsolationEvidence, MicrosandboxProviderConfigError> {
        if !is_safe_guest_name(&self.evidence_id)
            || !is_safe_guest_name(&self.target_id)
            || !matches!(self.architecture.as_str(), "x86_64" | "aarch64")
            || !is_pinned_oci_reference(&self.image)
            || !self.kvm_verified
            || !self.restricted_policy_verified
        {
            return Err(MicrosandboxProviderConfigError::InvalidCapabilityEvidence);
        }
        Ok(MicrosandboxIsolationEvidence {
            evidence_id: self.evidence_id,
            provider_id: self.provider_id,
            target_id: self.target_id,
            architecture: self.architecture,
            image: self.image,
            msb_sha256: parse_digest(
                self.msb_sha256
                    .as_deref()
                    .ok_or(MicrosandboxProviderConfigError::InvalidCapabilityEvidence)?,
            )?,
            libkrunfw_sha256: parse_digest(
                self.libkrunfw_sha256
                    .as_deref()
                    .ok_or(MicrosandboxProviderConfigError::InvalidCapabilityEvidence)?,
            )?,
            kvm_verified: self.kvm_verified,
            restricted_policy_verified: self.restricted_policy_verified,
        })
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MicrosandboxProviderConfigError {
    InvalidPath(&'static str),
    InvalidDigest(&'static str),
    InvalidImage,
    InvalidResources,
    InvalidGuestIdentity,
    InvalidExecutableRegistry,
    InvalidEnvironmentPolicy,
    InvalidCapabilityEvidence,
    InvalidProviderIdentity,
    InvalidBounds,
}

impl fmt::Display for MicrosandboxProviderConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::InvalidPath(field) => {
                return write!(formatter, "{field} must be an absolute path")
            }
            Self::InvalidDigest(field) => {
                return write!(formatter, "{field} must be a lowercase SHA-256 hex digest")
            }
            Self::InvalidImage => "image must be an OCI reference pinned by SHA-256",
            Self::InvalidResources => "microsandbox resource bounds are invalid",
            Self::InvalidGuestIdentity => "guest user or workspace path is invalid",
            Self::InvalidExecutableRegistry => {
                "executable registry must map bare names to absolute guest paths"
            }
            Self::InvalidEnvironmentPolicy => {
                "environment allowlist contains a protected or sensitive name"
            }
            Self::InvalidCapabilityEvidence => {
                "verified capabilities require a non-empty evidence identifier"
            }
            Self::InvalidProviderIdentity => "provider identity is invalid",
            Self::InvalidBounds => "provider bounds are invalid",
        })
    }
}

impl std::error::Error for MicrosandboxProviderConfigError {}

#[derive(Clone)]
pub struct MicrosandboxProviderConfig {
    provider_id: String,
    runtime_root: PathBuf,
    image: String,
    msb_path: PathBuf,
    libkrunfw_path: PathBuf,
    msb_sha256: [u8; 32],
    libkrunfw_sha256: [u8; 32],
    cpus: u8,
    memory_mib: u32,
    guest_user: String,
    guest_workspace: String,
    executable_registry: BTreeMap<String, String>,
    allowed_environment: BTreeSet<String>,
    verified_capabilities: BTreeSet<RuntimeCapability>,
    isolation_evidence: Option<MicrosandboxIsolationEvidence>,
    lifecycle_timeout: Duration,
    readiness_timeout: Duration,
    shutdown_timeout: Duration,
    cleanup_timeout: Duration,
    max_bindings: usize,
    command_history_limit: usize,
}

impl fmt::Debug for MicrosandboxProviderConfig {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MicrosandboxProviderConfig")
            .field("provider_id", &self.provider_id)
            .field("cpus", &self.cpus)
            .field("memory_mib", &self.memory_mib)
            .field("verified_capabilities", &self.verified_capabilities)
            .field("lifecycle_timeout", &self.lifecycle_timeout)
            .field("readiness_timeout", &self.readiness_timeout)
            .field("shutdown_timeout", &self.shutdown_timeout)
            .field("cleanup_timeout", &self.cleanup_timeout)
            .field("max_bindings", &self.max_bindings)
            .field("command_history_limit", &self.command_history_limit)
            .field("image", &"[REDACTED]")
            .field("guest_user", &"[REDACTED]")
            .field("guest_workspace", &"[REDACTED]")
            .field("runtime_root", &"[REDACTED]")
            .field("msb_path", &"[REDACTED]")
            .field("libkrunfw_path", &"[REDACTED]")
            .finish_non_exhaustive()
    }
}

impl MicrosandboxProviderConfig {
    #[must_use]
    pub fn builder() -> MicrosandboxProviderConfigBuilder {
        MicrosandboxProviderConfigBuilder::default()
    }

    pub fn provider_id(&self) -> &str {
        &self.provider_id
    }

    pub fn runtime_root(&self) -> &PathBuf {
        &self.runtime_root
    }

    pub fn image(&self) -> &str {
        &self.image
    }

    pub fn msb_path(&self) -> &PathBuf {
        &self.msb_path
    }

    pub fn libkrunfw_path(&self) -> &PathBuf {
        &self.libkrunfw_path
    }

    pub fn msb_sha256(&self) -> &[u8; 32] {
        &self.msb_sha256
    }

    pub fn libkrunfw_sha256(&self) -> &[u8; 32] {
        &self.libkrunfw_sha256
    }

    pub fn cpus(&self) -> u8 {
        self.cpus
    }

    pub fn memory_mib(&self) -> u32 {
        self.memory_mib
    }

    pub fn guest_user(&self) -> &str {
        &self.guest_user
    }

    pub fn guest_workspace(&self) -> &str {
        &self.guest_workspace
    }

    pub fn executable_registry(&self) -> &BTreeMap<String, String> {
        &self.executable_registry
    }

    pub fn allowed_environment(&self) -> &BTreeSet<String> {
        &self.allowed_environment
    }

    pub fn verified_capabilities(&self) -> &BTreeSet<RuntimeCapability> {
        &self.verified_capabilities
    }

    pub fn capability_evidence_id(&self) -> Option<&str> {
        self.isolation_evidence
            .as_ref()
            .map(MicrosandboxIsolationEvidence::evidence_id)
    }

    pub fn isolation_evidence(&self) -> Option<&MicrosandboxIsolationEvidence> {
        self.isolation_evidence.as_ref()
    }

    pub fn lifecycle_timeout(&self) -> Duration {
        self.lifecycle_timeout
    }

    pub fn readiness_timeout(&self) -> Duration {
        self.readiness_timeout
    }

    pub fn shutdown_timeout(&self) -> Duration {
        self.shutdown_timeout
    }

    pub fn cleanup_timeout(&self) -> Duration {
        self.cleanup_timeout
    }

    pub fn max_bindings(&self) -> usize {
        self.max_bindings
    }

    pub fn command_history_limit(&self) -> usize {
        self.command_history_limit
    }

    pub fn isolation_assurance(&self) -> IsolationAssurance {
        self.isolation_evidence
            .as_ref()
            .map_or(IsolationAssurance::HostUser, |_| {
                IsolationAssurance::MicroVm
            })
    }
}

#[derive(Clone)]
pub struct MicrosandboxProviderConfigBuilder {
    provider_id: String,
    runtime_root: Option<PathBuf>,
    image: Option<String>,
    msb_path: Option<PathBuf>,
    libkrunfw_path: Option<PathBuf>,
    msb_sha256: Option<String>,
    libkrunfw_sha256: Option<String>,
    cpus: u8,
    memory_mib: u32,
    guest_user: String,
    guest_workspace: String,
    executable_registry: BTreeMap<String, String>,
    allowed_environment: BTreeSet<String>,
    verified_capabilities: BTreeSet<RuntimeCapability>,
    isolation_evidence: Option<MicrosandboxIsolationEvidence>,
    lifecycle_timeout: Duration,
    readiness_timeout: Duration,
    shutdown_timeout: Duration,
    cleanup_timeout: Duration,
    max_bindings: usize,
    command_history_limit: usize,
}

impl Default for MicrosandboxProviderConfigBuilder {
    fn default() -> Self {
        Self {
            provider_id: "microsandbox".to_owned(),
            runtime_root: None,
            image: None,
            msb_path: None,
            libkrunfw_path: None,
            msb_sha256: None,
            libkrunfw_sha256: None,
            cpus: 2,
            memory_mib: 512,
            guest_user: "1000".to_owned(),
            guest_workspace: "/workspace".to_owned(),
            executable_registry: BTreeMap::new(),
            allowed_environment: ["LANG", "LC_ALL", "TZ"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            verified_capabilities: BTreeSet::new(),
            isolation_evidence: None,
            lifecycle_timeout: Duration::from_secs(60),
            readiness_timeout: Duration::from_secs(60),
            shutdown_timeout: Duration::from_secs(30),
            cleanup_timeout: Duration::from_secs(60),
            max_bindings: 1_024,
            command_history_limit: 256,
        }
    }
}

impl MicrosandboxProviderConfigBuilder {
    #[must_use]
    pub fn provider_id(mut self, value: impl Into<String>) -> Self {
        self.provider_id = value.into();
        self
    }

    #[must_use]
    pub fn runtime_root(mut self, value: impl Into<PathBuf>) -> Self {
        self.runtime_root = Some(value.into());
        self
    }

    #[must_use]
    pub fn image(mut self, value: impl Into<String>) -> Self {
        self.image = Some(value.into());
        self
    }

    #[must_use]
    pub fn msb_path(mut self, value: impl Into<PathBuf>) -> Self {
        self.msb_path = Some(value.into());
        self
    }

    #[must_use]
    pub fn libkrunfw_path(mut self, value: impl Into<PathBuf>) -> Self {
        self.libkrunfw_path = Some(value.into());
        self
    }

    #[must_use]
    pub fn msb_sha256(mut self, value: impl Into<String>) -> Self {
        self.msb_sha256 = Some(value.into());
        self
    }

    #[must_use]
    pub fn libkrunfw_sha256(mut self, value: impl Into<String>) -> Self {
        self.libkrunfw_sha256 = Some(value.into());
        self
    }

    #[must_use]
    pub fn resources(mut self, cpus: u8, memory_mib: u32) -> Self {
        self.cpus = cpus;
        self.memory_mib = memory_mib;
        self
    }

    #[must_use]
    pub fn guest_user(mut self, value: impl Into<String>) -> Self {
        self.guest_user = value.into();
        self
    }

    #[must_use]
    pub fn guest_workspace(mut self, value: impl Into<String>) -> Self {
        self.guest_workspace = value.into();
        self
    }

    #[must_use]
    pub fn executable(
        mut self,
        logical_name: impl Into<String>,
        guest_path: impl Into<String>,
    ) -> Self {
        self.executable_registry
            .insert(logical_name.into(), guest_path.into());
        self
    }

    #[must_use]
    pub fn allow_environment_name(mut self, value: impl Into<String>) -> Self {
        self.allowed_environment.insert(value.into());
        self
    }

    #[must_use]
    pub fn verified_capabilities(
        mut self,
        value: impl IntoIterator<Item = RuntimeCapability>,
    ) -> Self {
        self.verified_capabilities = value.into_iter().collect();
        self
    }

    pub fn isolation_evidence(mut self, value: MicrosandboxIsolationEvidence) -> Self {
        self.isolation_evidence = Some(value);
        self
    }

    #[must_use]
    pub fn lifecycle_timeout(mut self, value: Duration) -> Self {
        self.lifecycle_timeout = value;
        self
    }

    #[must_use]
    pub fn readiness_timeout(mut self, value: Duration) -> Self {
        self.readiness_timeout = value;
        self
    }

    #[must_use]
    pub fn shutdown_timeout(mut self, value: Duration) -> Self {
        self.shutdown_timeout = value;
        self
    }

    #[must_use]
    pub fn cleanup_timeout(mut self, value: Duration) -> Self {
        self.cleanup_timeout = value;
        self
    }

    #[must_use]
    pub fn max_bindings(mut self, value: usize) -> Self {
        self.max_bindings = value;
        self
    }

    #[must_use]
    pub fn command_history_limit(mut self, value: usize) -> Self {
        self.command_history_limit = value;
        self
    }

    pub fn build(self) -> Result<MicrosandboxProviderConfig, MicrosandboxProviderConfigError> {
        use MicrosandboxProviderConfigError as Error;

        if sdkwork_sandbox_provider_spi::SandboxProviderId::parse(self.provider_id.clone()).is_err()
        {
            return Err(Error::InvalidProviderIdentity);
        }
        let runtime_root = self
            .runtime_root
            .ok_or(Error::InvalidPath("runtime_root"))?;
        let msb_path = self.msb_path.ok_or(Error::InvalidPath("msb_path"))?;
        let libkrunfw_path = self
            .libkrunfw_path
            .ok_or(Error::InvalidPath("libkrunfw_path"))?;
        if !runtime_root.is_absolute() || !msb_path.is_absolute() || !libkrunfw_path.is_absolute() {
            return Err(Error::InvalidPath("runtime_root/msb_path/libkrunfw_path"));
        }
        let image = self.image.ok_or(Error::InvalidImage)?;
        if !is_pinned_oci_reference(&image) {
            return Err(Error::InvalidImage);
        }
        let msb_sha256 = parse_digest(
            self.msb_sha256
                .as_deref()
                .ok_or(Error::InvalidDigest("msb_sha256"))?,
        )?;
        let libkrunfw_sha256 = parse_digest(
            self.libkrunfw_sha256
                .as_deref()
                .ok_or(Error::InvalidDigest("libkrunfw_sha256"))?,
        )?;
        if !(1..=64).contains(&self.cpus) || !(128..=65_536).contains(&self.memory_mib) {
            return Err(Error::InvalidResources);
        }
        if !is_safe_guest_name(&self.guest_user)
            || matches!(self.guest_user.as_str(), "root" | "0")
            || !is_normalized_absolute_guest_path(&self.guest_workspace)
            || self.guest_workspace == "/"
        {
            return Err(Error::InvalidGuestIdentity);
        }
        for (logical_name, guest_path) in &self.executable_registry {
            if !is_safe_guest_name(logical_name)
                || !is_normalized_absolute_guest_path(guest_path)
                || guest_path
                    .starts_with(&format!("{}/", self.guest_workspace.trim_end_matches('/')))
            {
                return Err(Error::InvalidExecutableRegistry);
            }
        }
        for name in &self.allowed_environment {
            if !is_environment_name(name)
                || is_protected_environment_name(name)
                || is_sensitive_environment_name(name)
            {
                return Err(Error::InvalidEnvironmentPolicy);
            }
        }
        if let Some(evidence) = &self.isolation_evidence {
            if evidence.provider_id != self.provider_id
                || evidence.image != image
                || evidence.msb_sha256 != msb_sha256
                || evidence.libkrunfw_sha256 != libkrunfw_sha256
            {
                return Err(Error::InvalidCapabilityEvidence);
            }
        }
        if !self.verified_capabilities.is_empty()
            && (self.isolation_evidence.is_none()
                || self.verified_capabilities.iter().any(|capability| {
                    !matches!(
                        capability,
                        RuntimeCapability::Terminal | RuntimeCapability::Filesystem
                    )
                }))
        {
            return Err(Error::InvalidCapabilityEvidence);
        }
        if self.lifecycle_timeout.is_zero()
            || self.readiness_timeout.is_zero()
            || self.shutdown_timeout.is_zero()
            || self.cleanup_timeout.is_zero()
            || self.lifecycle_timeout > Duration::from_secs(600)
            || self.readiness_timeout > Duration::from_secs(600)
            || self.shutdown_timeout > Duration::from_secs(300)
            || self.cleanup_timeout > Duration::from_secs(600)
            || self.max_bindings == 0
            || self.max_bindings > 16_384
            || self.command_history_limit == 0
            || self.command_history_limit > 4_096
        {
            return Err(Error::InvalidBounds);
        }

        Ok(MicrosandboxProviderConfig {
            provider_id: self.provider_id,
            runtime_root,
            image,
            msb_path,
            libkrunfw_path,
            msb_sha256,
            libkrunfw_sha256,
            cpus: self.cpus,
            memory_mib: self.memory_mib,
            guest_user: self.guest_user,
            guest_workspace: self.guest_workspace,
            executable_registry: self.executable_registry,
            allowed_environment: self.allowed_environment,
            verified_capabilities: self.verified_capabilities,
            isolation_evidence: self.isolation_evidence,
            lifecycle_timeout: self.lifecycle_timeout,
            readiness_timeout: self.readiness_timeout,
            shutdown_timeout: self.shutdown_timeout,
            cleanup_timeout: self.cleanup_timeout,
            max_bindings: self.max_bindings,
            command_history_limit: self.command_history_limit,
        })
    }
}

fn parse_digest(value: &str) -> Result<[u8; 32], MicrosandboxProviderConfigError> {
    if value.len() != 64
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
    {
        return Err(MicrosandboxProviderConfigError::InvalidDigest("sha256"));
    }
    let mut digest = [0_u8; 32];
    for (index, byte) in digest.iter_mut().enumerate() {
        let offset = index * 2;
        *byte = u8::from_str_radix(&value[offset..offset + 2], 16)
            .map_err(|_| MicrosandboxProviderConfigError::InvalidDigest("sha256"))?;
    }
    Ok(digest)
}

fn is_pinned_oci_reference(value: &str) -> bool {
    let Some((reference, digest)) = value.rsplit_once("@sha256:") else {
        return false;
    };
    !reference.is_empty()
        && !reference.chars().any(char::is_whitespace)
        && digest.len() == 64
        && digest
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
}

pub(crate) fn is_safe_guest_name(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-' | b'+'))
        && !matches!(value, "." | "..")
}

pub(crate) fn is_normalized_absolute_guest_path(value: &str) -> bool {
    value.starts_with('/')
        && !value.contains('\\')
        && !value.chars().any(char::is_control)
        && !value
            .strip_prefix('/')
            .unwrap_or(value)
            .split('/')
            .any(|segment| matches!(segment, "" | "." | ".."))
        && !value.is_empty()
        && value.len() <= 512
}

pub(crate) fn is_environment_name(value: &str) -> bool {
    let mut bytes = value.bytes();
    bytes
        .next()
        .is_some_and(|byte| byte.is_ascii_uppercase() || byte == b'_')
        && bytes.all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
}

pub(crate) fn is_protected_environment_name(value: &str) -> bool {
    matches!(
        value,
        "PATH"
            | "PATHEXT"
            | "COMSPEC"
            | "SYSTEMROOT"
            | "WINDIR"
            | "HOME"
            | "USERPROFILE"
            | "TMP"
            | "TEMP"
            | "LD_PRELOAD"
            | "LD_LIBRARY_PATH"
            | "DYLD_INSERT_LIBRARIES"
            | "DYLD_LIBRARY_PATH"
            | "DYLD_FRAMEWORK_PATH"
    )
}

pub(crate) fn is_sensitive_environment_name(value: &str) -> bool {
    value.split('_').any(|segment| {
        matches!(
            segment,
            "TOKEN"
                | "SECRET"
                | "PASSWORD"
                | "CREDENTIAL"
                | "PRIVATE"
                | "SSH"
                | "DOCKER"
                | "AWS"
                | "AZURE"
                | "GOOGLE"
                | "PROXY"
                | "KEY"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::{MicrosandboxProviderConfig, MicrosandboxProviderConfigBuilder};

    fn builder() -> MicrosandboxProviderConfigBuilder {
        let root = std::env::current_dir().expect("current directory");
        MicrosandboxProviderConfig::builder()
            .runtime_root(root.join("var/lib/sdkwork/microsandbox"))
            .image("registry.example.com/agent@sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
            .msb_path(root.join("opt/msb"))
            .libkrunfw_path(root.join("opt/libkrunfw.so"))
            .msb_sha256("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")
            .libkrunfw_sha256("cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc")
    }

    fn evidence() -> super::MicrosandboxIsolationEvidence {
        super::MicrosandboxIsolationEvidence::builder()
            .evidence_id("kvm-evidence-1")
            .provider_id("microsandbox")
            .target_id("linux-kvm-host-1")
            .architecture("x86_64")
            .image("registry.example.com/agent@sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
            .msb_sha256("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")
            .libkrunfw_sha256("cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc")
            .kvm_verified(true)
            .restricted_policy_verified(true)
            .build()
            .expect("evidence")
    }

    #[test]
    fn config_defaults_to_no_verified_capabilities_and_pinned_inputs() {
        let config = builder().build().expect("valid config");
        assert!(config.verified_capabilities().is_empty());
        assert!(config.capability_evidence_id().is_none());
        assert_eq!(
            config.isolation_assurance(),
            sdkwork_sandbox_provider_spi::IsolationAssurance::HostUser
        );
        assert!(builder().isolation_evidence(evidence()).build().is_ok());
        assert_eq!(
            builder()
                .isolation_evidence(evidence())
                .build()
                .expect("verified config")
                .isolation_assurance(),
            sdkwork_sandbox_provider_spi::IsolationAssurance::MicroVm
        );
        let debug = format!("{config:?}");
        assert!(!debug.contains("/var/lib"));
        assert!(!debug.contains("registry.example.com"));
        assert!(!debug.contains("/workspace"));
        assert!(!debug.contains("/opt/msb"));
    }

    #[test]
    fn config_rejects_mutable_images_root_and_ambient_executables() {
        assert!(builder().image("python:latest").build().is_err());
        assert!(builder().guest_user("root").build().is_err());
        assert!(builder()
            .executable("python", "/usr/bin/python")
            .build()
            .is_ok());
        assert!(builder().executable("python", "python").build().is_err());
        assert!(builder()
            .verified_capabilities([sdkwork_sandbox_provider_spi::RuntimeCapability::Terminal])
            .isolation_evidence(evidence())
            .build()
            .is_ok());
        assert!(builder()
            .verified_capabilities([sdkwork_sandbox_provider_spi::RuntimeCapability::Terminal])
            .build()
            .is_err());
        assert!(builder()
            .isolation_evidence(
                super::MicrosandboxIsolationEvidence::builder()
                    .evidence_id("wrong-target")
                    .provider_id("other")
                    .target_id("host")
                    .architecture("aarch64")
                    .image("registry.example.com/agent@sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
                    .msb_sha256("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")
                    .libkrunfw_sha256("cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc")
                    .kvm_verified(true)
                    .restricted_policy_verified(true)
                    .build()
                    .expect("evidence")
            )
            .build()
            .is_err());
    }
}
