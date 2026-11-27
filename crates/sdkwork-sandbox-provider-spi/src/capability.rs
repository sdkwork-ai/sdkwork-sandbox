#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum RuntimeCapability {
    Terminal,
    Filesystem,
    Git,
    Build,
    Browser,
    PortForward,
    McpTransport,
    Environment,
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum IsolationAssurance {
    HostUser,
    Container,
    UserSpaceKernel,
    MicroVm,
    DedicatedVm,
}

/// The **runtime engine** an instance is provisioned on.
///
/// This is deliberately orthogonal to [`IsolationAssurance`]: assurance answers
/// "how strong is the boundary", runtime kind answers "what actually runs the
/// workload". Two different engines can share one assurance tier — Docker and
/// Firecracker are both KVM/OS-level machinery on the same host, and gVisor and
/// Kata both sit between a plain container and a full VM — so collapsing them
/// into the assurance ladder would make `docker` and `qemu` indistinguishable on
/// the wire even though they are completely different products to bill, size and
/// support.
///
/// The vocabulary follows the industry isolation spectrum (weakest to
/// strongest): `sandbox` (process/namespace boundary), `docker` (shared host
/// kernel), `gvisor` (user-space kernel), `kata` and `firecracker` (microVM),
/// `qemu` (full hardware VM). Each kind declares the assurance it can satisfy so
/// a request for `micro_vm` can never be silently served by `docker`.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum SandboxRuntimeKind {
    /// Process-level sandbox on the host user: namespaces, seccomp, no engine.
    Sandbox,
    /// `runc`-style container sharing the host kernel (`docker` / `podman`).
    Docker,
    /// gVisor runsc: a user-space kernel interposing on syscalls.
    Gvisor,
    /// Kata Containers: a lightweight VM with a container API.
    Kata,
    /// Firecracker microVM: KVM, minimal device model, own guest kernel.
    Firecracker,
    /// Full machine emulation / hardware VM (QEMU, KVM with a full device model).
    Qemu,
}

impl SandboxRuntimeKind {
    /// The `lower_snake_case` vocabulary used on the wire, in the persisted
    /// column and in provider descriptors.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sandbox => "sandbox",
            Self::Docker => "docker",
            Self::Gvisor => "gvisor",
            Self::Kata => "kata",
            Self::Firecracker => "firecracker",
            Self::Qemu => "qemu",
        }
    }

    /// Parses the vocabulary emitted by [`Self::as_str`]. Unknown values return
    /// `None`; every caller decides whether that is a validation error (wire) or
    /// an unreadable row (storage).
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "sandbox" => Some(Self::Sandbox),
            "docker" => Some(Self::Docker),
            "gvisor" => Some(Self::Gvisor),
            "kata" => Some(Self::Kata),
            "firecracker" => Some(Self::Firecracker),
            "qemu" => Some(Self::Qemu),
            _ => None,
        }
    }

    /// The isolation assurance this engine provides, i.e. the strongest
    /// guarantee a tenant may rely on when this engine is selected.
    ///
    /// This is the single authority for the engine → assurance mapping used by
    /// provisioning validation, so a new engine cannot be added on the wire
    /// without deciding the boundary it provides.
    #[must_use]
    pub const fn isolation_assurance(self) -> IsolationAssurance {
        match self {
            Self::Sandbox => IsolationAssurance::HostUser,
            Self::Docker => IsolationAssurance::Container,
            Self::Gvisor => IsolationAssurance::UserSpaceKernel,
            Self::Kata | Self::Firecracker => IsolationAssurance::MicroVm,
            Self::Qemu => IsolationAssurance::DedicatedVm,
        }
    }
}

impl RuntimeCapability {
    /// The `lower_snake_case` vocabulary used on the wire, in the persisted
    /// JSONB column and in provider descriptors. One spelling, one place: a
    /// second copy of this table in a route or adapter crate is exactly how an
    /// API vocabulary and a storage vocabulary drift apart.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Terminal => "terminal",
            Self::Filesystem => "filesystem",
            Self::Git => "git",
            Self::Build => "build",
            Self::Browser => "browser",
            Self::PortForward => "port_forward",
            Self::McpTransport => "mcp_transport",
            Self::Environment => "environment",
        }
    }

    /// Parses the vocabulary emitted by [`Self::as_str`]. Unknown values return
    /// `None`; every caller decides whether that is a validation error (wire) or
    /// an unreadable row (storage).
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "terminal" => Some(Self::Terminal),
            "filesystem" => Some(Self::Filesystem),
            "git" => Some(Self::Git),
            "build" => Some(Self::Build),
            "browser" => Some(Self::Browser),
            "port_forward" => Some(Self::PortForward),
            "mcp_transport" => Some(Self::McpTransport),
            "environment" => Some(Self::Environment),
            _ => None,
        }
    }
}

impl IsolationAssurance {
    /// The `lower_snake_case` vocabulary used on the wire, in the persisted
    /// column and in provider descriptors.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::HostUser => "host_user",
            Self::Container => "container",
            Self::UserSpaceKernel => "user_space_kernel",
            Self::MicroVm => "micro_vm",
            Self::DedicatedVm => "dedicated_vm",
        }
    }

    /// Parses the vocabulary emitted by [`Self::as_str`].
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "host_user" => Some(Self::HostUser),
            "container" => Some(Self::Container),
            "user_space_kernel" => Some(Self::UserSpaceKernel),
            "micro_vm" => Some(Self::MicroVm),
            "dedicated_vm" => Some(Self::DedicatedVm),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{IsolationAssurance, RuntimeCapability, SandboxRuntimeKind};

    /// F-02 lock-in: the isolation ladder is the derived `Ord` on this enum,
    /// so the declaration order above IS the security semantics that
    /// `satisfies_sandbox_requirements` fails closed against. The negotiation
    /// test in `provider.rs` only exercises the HostUser/Container pair;
    /// every adjacent pair is locked here so an accidental reorder — which
    /// would silently re-rank isolation strength for every provider — cannot
    /// pass.
    #[test]
    fn isolation_assurance_declaration_order_is_the_security_ladder() {
        let isolation_ladder = [
            IsolationAssurance::HostUser,
            IsolationAssurance::Container,
            IsolationAssurance::UserSpaceKernel,
            IsolationAssurance::MicroVm,
            IsolationAssurance::DedicatedVm,
        ];
        for weaker_position in 0..isolation_ladder.len() {
            for stronger_position in (weaker_position + 1)..isolation_ladder.len() {
                let weaker = isolation_ladder[weaker_position];
                let stronger = isolation_ladder[stronger_position];
                assert!(
                    weaker < stronger,
                    "isolation ladder regression: {weaker:?} must order strictly below {stronger:?}"
                );
            }
        }
        for assurance in isolation_ladder {
            assert!(!(assurance < assurance));
        }
    }

    /// The wire/storage vocabulary is one table. A route crate that accepts a
    /// spelling this table does not emit, or a column value this table cannot
    /// read back, is a silent contract split — so both directions are locked
    /// here over the whole vocabulary, not over a sample.
    #[test]
    fn capability_and_assurance_vocabularies_round_trip_and_reject_unknown_values() {
        for capability in [
            RuntimeCapability::Terminal,
            RuntimeCapability::Filesystem,
            RuntimeCapability::Git,
            RuntimeCapability::Build,
            RuntimeCapability::Browser,
            RuntimeCapability::PortForward,
            RuntimeCapability::McpTransport,
            RuntimeCapability::Environment,
        ] {
            assert_eq!(
                Some(capability),
                RuntimeCapability::parse(capability.as_str()),
                "runtime capability vocabulary must round-trip through {}",
                capability.as_str()
            );
        }
        assert_eq!(None, RuntimeCapability::parse("shell"));
        assert_eq!(None, RuntimeCapability::parse("PortForward"));

        for assurance in [
            IsolationAssurance::HostUser,
            IsolationAssurance::Container,
            IsolationAssurance::UserSpaceKernel,
            IsolationAssurance::MicroVm,
            IsolationAssurance::DedicatedVm,
        ] {
            assert_eq!(
                Some(assurance),
                IsolationAssurance::parse(assurance.as_str()),
                "isolation assurance vocabulary must round-trip through {}",
                assurance.as_str()
            );
        }
        assert_eq!(None, IsolationAssurance::parse("gvisor"));
        assert_eq!(None, IsolationAssurance::parse("MicroVM"));
    }

    /// The runtime-kind vocabulary is the wire/storage authority for the
    /// `sandbox_instance.sandbox_instance_runtime_kind` column and the
    /// `sandbox_instance_runtime_kind` request field, so it is locked over the
    /// whole vocabulary in both directions.
    #[test]
    fn runtime_kind_vocabulary_round_trips_and_rejects_unknown_values() {
        for runtime_kind in [
            SandboxRuntimeKind::Sandbox,
            SandboxRuntimeKind::Docker,
            SandboxRuntimeKind::Gvisor,
            SandboxRuntimeKind::Kata,
            SandboxRuntimeKind::Firecracker,
            SandboxRuntimeKind::Qemu,
        ] {
            assert_eq!(
                Some(runtime_kind),
                SandboxRuntimeKind::parse(runtime_kind.as_str()),
                "runtime kind vocabulary must round-trip through {}",
                runtime_kind.as_str()
            );
        }
        assert_eq!(None, SandboxRuntimeKind::parse("qemu-system-x86_64"));
        assert_eq!(None, SandboxRuntimeKind::parse("Firecracker"));
        assert_eq!(None, SandboxRuntimeKind::parse(""));
    }

    /// Every engine maps onto exactly the assurance boundary it provides, and
    /// the mapping is monotonic with the isolation ladder's declaration order.
    /// A regression here would let a request for a stronger boundary be served
    /// by a weaker engine.
    #[test]
    fn runtime_kinds_map_onto_their_isolation_boundary() {
        assert_eq!(
            SandboxRuntimeKind::Sandbox.isolation_assurance(),
            IsolationAssurance::HostUser
        );
        assert_eq!(
            SandboxRuntimeKind::Docker.isolation_assurance(),
            IsolationAssurance::Container
        );
        assert_eq!(
            SandboxRuntimeKind::Gvisor.isolation_assurance(),
            IsolationAssurance::UserSpaceKernel
        );
        assert_eq!(
            SandboxRuntimeKind::Kata.isolation_assurance(),
            IsolationAssurance::MicroVm
        );
        assert_eq!(
            SandboxRuntimeKind::Firecracker.isolation_assurance(),
            IsolationAssurance::MicroVm
        );
        assert_eq!(
            SandboxRuntimeKind::Qemu.isolation_assurance(),
            IsolationAssurance::DedicatedVm
        );

        // A full-VM engine must never claim less than a microVM one, and a
        // container engine must never claim more than a user-space kernel.
        assert!(
            SandboxRuntimeKind::Docker.isolation_assurance()
                < SandboxRuntimeKind::Gvisor.isolation_assurance()
        );
        assert!(
            SandboxRuntimeKind::Firecracker.isolation_assurance()
                < SandboxRuntimeKind::Qemu.isolation_assurance()
        );
    }
}
