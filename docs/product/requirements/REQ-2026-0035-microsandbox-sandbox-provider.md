---
id: REQ-2026-0035
title: Deliver the Microsandbox Sandbox Provider
owner: SDKWork Runtime Platform
status: ready
priority: critical
source: operator
problem: Sandbox needs a Linux KVM microVM provider integrated through the official Microsandbox Rust SDK without leaking upstream configuration, identity, command, or persistence details into SDKWork contracts.
goals:
  - Deliver a bounded candidate L4 provider using the official Microsandbox SDK at the fixed 0.8.3 integration boundary.
  - Preserve provider-neutral lifecycle, fencing, workspace attachment, readiness, and command semantics.
  - Make MicroVm assurance and every descriptor capability conditional on explicit, verified runtime evidence.
non_goals:
  - Add a distinct persisted SandboxRuntimeKind or change public API, SDK, database, migration, or generated output in this slice.
  - Support macOS, Windows, WHP, WSL, nested virtualization, or non-KVM execution as production MicroVm targets.
  - Deliver network policy, port forwarding, Browser, MCP, writable workspaces, build or git claims, snapshots, restore, pause, services, cloud placement, pools, or scheduling.
  - Expose public composition, deployment profiles, a hosted service, or a commercial release in this slice.
users:
  - SDKWork Runtime Platform operators
  - Sandbox provider and composition maintainers
  - Architecture, security, supply-chain, and operations reviewers
affected_surfaces:
  - rust-components
  - composition
  - security
  - observability
  - operations
  - supply-chain
---

# REQ-2026-0035: Deliver the Microsandbox Sandbox Provider

## Readiness And Authorization Basis

This requirement is `ready` for the bounded provider slice because:

- The repository is `sdkwork-sandbox`, the application code is `sandbox`, and the candidate component is the L4 `backend-provider` crate `crates/sdkwork-sandbox-provider-microsandbox`.
- The consumed L3 surfaces are the existing `SandboxProvider` and `SandboxCommandExecutor`; composition owns registration, typed configuration, the runtime root, and workspace authorization.
- The dependency, platform, security, identity, lifecycle, command, evidence, and deferral boundaries below are explicit and testable.
- [ADR-20261127](../../architecture/decisions/ADR-20261127-microsandbox-provider-sdk-boundary.md) identifies the required architecture decision, and [REVIEW-20261127](../../engineering/reviews/REVIEW-20261127-microsandbox-provider-architecture-security.md) identifies the pending human review.
- No migration, public contract, generated SDK, or release change is required.
- The repository operator explicitly requested implementation on **2026-11-27**.

No structured human approval is recorded or inferred from that request. The ADR remains `proposed` and the architecture/security review remains `pending-human-review`. Those states do not prevent isolated provider code and unit verification, but they block broad composition, production selection, MicroVm assurance claims, deployment, and release.

## First-Slice Boundaries

- The adapter MUST use the official `microsandbox` Rust SDK with the exact requirement `=0.8.3`, `default-features = false`, and features `local,net`. It MUST use official `microsandbox-types =0.8.3` only for typed persisted-configuration decoding and validation.
- The upstream public SDK is the integration authority. The adapter MUST NOT fork the SDK, invoke an implicit shell or CLI, copy its command processor, or treat an upstream private database, log, or schema as an integration API.
- The only first-slice production target family is Linux with KVM on `x86_64` or `aarch64`. A target is unsupported until its own real-KVM evidence passes.
- The public provider kind is the opaque value `microsandbox`; this slice MUST NOT add a new persisted `SandboxRuntimeKind` variant or change public API/SDK/database shapes.

## Acceptance Criteria

### MSB-AC-01: Component And Dependency Boundary

- The candidate crate is `sdkwork-sandbox-provider-microsandbox`, depends on L3 SPI rather than L2 service or concrete composition, and exposes only provider-owned mechanism types needed by that boundary.
- Dependency inspection proves exact `=0.8.3` SDK/types resolution, disabled default features, and only the declared `local,net` SDK features.
- L2, routes, Kernel, API, SDK, and database crates contain no Microsandbox imports or provider-kind branches.

### MSB-AC-02: Explicit Context And Verified Artifacts

- Composition supplies typed configuration and an explicit `LocalContext` rooted under a composition-owned runtime root. The adapter MUST NOT discover or read ambient user configuration, scan a home directory, or access an ambient/private upstream database.
- Upstream runtime state created beneath that owned context remains provider-private. It MUST NOT be queried or reconstructed as SDKWork lifecycle or command state.
- The adapter MUST NOT automatically download `msb`, `libkrunfw`, guest images, or any other runtime component.
- Before launch, preflight MUST resolve the explicitly configured `msb` and `libkrunfw` regular files and verify each against its exact configured SHA-256. Missing files, mutable aliases, digest mismatch, or verification failure MUST fail closed.
- The official SDK's process-global runtime selection MUST resolve to the same artifacts. Production preflight therefore requires `MSB_PATH` and `MSB_LIBKRUNFW_PATH` to be present and canonicalize exactly to the configured `msb` and `libkrunfw`; it does not call the SDK's set-once global setters.
- Any `MSB_AGENTD_PATH` setting MUST be rejected rather than honored or silently ignored.

### MSB-AC-03: Restricted Persisted Configuration

- Persisted configuration is decoded and validated with official `microsandbox-types =0.8.3`; unknown, malformed, unsupported, or policy-weakening values are rejected before side effects.
- The effective configuration MUST select `SecurityProfile::Restricted`, a non-root guest user, `DeploymentProfile::MultiTenant`, and detached lifecycle semantics.
- Detached lifecycle means the sandbox is owned by durable provider reconciliation rather than by the lifetime of the caller that created it.
- Configuration, environment values, credentials, host paths, and provider-private identities MUST NOT appear in public results, errors, debug output, ordinary logs, events, or metric labels.

### MSB-AC-04: Stable Provider Identity

- Each allocation receives a deterministic, provider-scoped stable name derived only from composition-owned opaque allocation identity. Names MUST NOT cross provider or tenant ownership boundaries.
- First launch uses `connect_or_create`; it MUST NOT replace an existing sandbox. The returned upstream stable id and its mapping to the provider-scoped name are persisted before readiness. An existing binding uses expected-id lookup and explicit-context start only.
- Restart/reconnect MUST resolve the persisted mapping and prove that the upstream id still denotes the same sandbox. Missing, conflicting, or mismatched mappings fail closed and MUST NOT create a replacement implicitly.

### MSB-AC-05: Bounded Lifecycle, Fencing, And Cleanup

- Every upstream lifecycle call, health check, ping, and cleanup step has a finite configured deadline; cancellation and shutdown cannot wait indefinitely.
- Provider-private durable state atomically records the highest observed `sandbox_fencing_token` for the runtime binding. Every mutating operation rejects a lower token before side effects, and restart/crash-recovery tests prove monotonicity. An uncertain fencing write poisons the process-local fencing store; runtime-root ownership is OS-exclusive and nonblocking for the provider lifetime.
- Stop and Destroy are idempotent. Timeout escalation and cleanup are bounded; uncertain cleanup quarantines the binding and prevents new operations.
- Destroy removes provider-owned runtime state but MUST NOT delete, archive, or mutate the Agents-owned workspace.

### MSB-AC-06: Authorized Read-Only Workspace

- The adapter consumes a composition-injected, authorized workspace attachment resolver. It MUST NOT derive, concatenate, scan, or guess a host path from `sandbox_workspace_id` or another opaque identifier.
- The resolver result is bound to tenant, workspace, session, runtime binding, current fencing, and authorization revision; missing or stale authorization fails closed.
- The first slice mounts workspaces read-only with `noexec,nosuid,nodev`. A writable attachment request MUST be rejected, not downgraded silently.
- Readiness MUST prove the effective guest mount and all required mount flags. A requested or host-configured read-only path without guest readback is insufficient.

### MSB-AC-07: Fail-Closed Readiness And Selection

- `sandbox_provider_ready` is true only when all of the following hold for the same binding and current fencing: verified artifact/context preflight, sandbox running, guest ping succeeded, persisted restricted policy verified, non-root guest policy verified, authorized workspace mount verified read-only, stable name/id mapping verified, and fencing current.
- Missing KVM, unsupported architecture, digest mismatch, forbidden configuration, failed ping, absent mount evidence, stale fencing, or uncertain cleanup MUST produce Degraded/Unavailable and MUST NOT produce Running.
- `MicroVm` assurance becomes selectable only through real production preflight/health evidence on a supported Linux KVM target. Unit tests, mocks, configuration rendering, WSL, or a running process alone are not assurance.
- Descriptor capabilities remain empty unless composition supplies explicit, current, verified capability evidence for the same provider identity, target, architecture, pinned image, and runtime-artifact digests. Without that structured evidence the descriptor reports `HostUser`, so a `MicroVm` allocation requirement is rejected. The adapter MUST NOT infer capabilities from enabled Cargo features or SDK availability.

### MSB-AC-08: Provider-Neutral Bounded Commands

- Commands reuse [REQ-2026-0007](REQ-2026-0007-sandbox-command-execution-contract.md) and the existing SPI; no Microsandbox-specific public command API is added.
- Execution has no shell or command-string parsing. A provider-owned immutable registry resolves each logical executable name to an absolute guest executable path with no `PATH` or working-directory search.
- Argv is preserved element by element. Working directory is a safe logical relative path under the authorized workspace according to REQ-2026-0007.
- The final environment is built from an empty set, accepts only validated deny-by-default request entries, and adds only provider-fixed values after validation. Ambient credentials and protected names cannot be submitted or overridden.
- A finite, nonzero `Nproc` limit applies to the guest command user; missing, zero, or unbounded limits fail closed.
- The adapter consumes upstream `ExecEvent` values incrementally with independent stdout/stderr byte budgets. It MUST NOT collect an unbounded event stream or the complete output before enforcing limits.
- Timeout, cancellation, output-limit, fencing-loss, and provider failure trigger bounded descendant cleanup. Primary terminal outcome, truncation, replay flag, and cleanup status follow REQ-2026-0007.

### MSB-AC-09: Durable Command Idempotency

- Command operation identity is scoped by tenant and provider. The executor independently verifies the canonical semantic fingerprint before side effects.
- Durable same-operation/same-fingerprint replay returns the original terminal result only after current fencing, binding state, identity, and workspace authorization are revalidated. Destroy, stopped/quarantined state, stale fencing, or revoked authorization denies replay without exposing prior output. A different fingerprint returns idempotency conflict; an in-progress operation returns operation-in-progress.
- Terminal command history is bounded; completed and interrupted records may be evicted by age, while running records are never evicted. Callers MUST NOT reuse an operation id after its retention window. Abandoning an execution future durably interrupts its operation and quarantines the binding.
- First-terminal compare-and-swap preserves one authoritative outcome across timeout/cancel/output/fencing races.
- If upstream completion is uncertain, the adapter MUST reconcile or return result-unavailable for the same operation and fingerprint. It MUST NEVER blindly re-execute the command or create a new operation to hide uncertainty.

### MSB-AC-10: Deferred Surface

The first slice does not implement or claim network/port-forward/Browser/MCP capabilities, writable workspace/build/git behavior, snapshots/restore/pause/services, cloud placement, pools, scheduling, public composition, or deployment. These require separate ready requirements and evidence.

## Non-Functional Requirements

| Area | Requirement |
| --- | --- |
| Security | Restricted profile, non-root guest user, MultiTenant profile, KVM-only assurance, fail-closed preflight, read-only workspace, minimal provider-private state, and no assurance downgrade or Local/Firecracker fallback. |
| Privacy | Tenant-scoped names, state, attachments, output, and cleanup; no host/upstream identifiers or command/environment content in ordinary telemetry. |
| Performance | Every SDK call, event receive, output stream, replay record, lifecycle transition, and cleanup path has an explicit finite bound. No performance or release target is inferred from unit evidence. |
| Reliability | Durable monotonic fencing, one stable upstream identity, bounded detached lifecycle, same-operation replay, quarantine on uncertainty, and restart-safe reconciliation. |
| Supply chain | Exact SDK/types versions, lockfile evidence, configured artifact SHA-256 verification, no automatic runtime download, and dependency/artifact review for the pinned release. |
| Operations | Production preflight/health must expose safe Ready/Degraded/Unavailable reasons and cleanup/quarantine state without private paths or secrets. Operational ownership remains pending human review. |

## Trace

Specs: `SOUL.md`, `REQUIREMENTS_SPEC.md`, `ARCHITECTURE_DECISION_SPEC.md`, `DOCUMENTATION_SPEC.md`, `APPLICATION_LAYERED_ARCHITECTURE_SPEC.md`, `COMPONENT_SPEC.md`, `INTEGRATION_SPEC.md`, `CONFIG_SPEC.md`, `RUNTIME_DIRECTORY_SPEC.md`, `SECURITY_SPEC.md`, `OBSERVABILITY_SPEC.md`, `PERFORMANCE_SPEC.md`, `DEPENDENCY_MANAGEMENT_SPEC.md`, `SUPPLY_CHAIN_SECURITY_SPEC.md`, `RUST_CODE_SPEC.md`, `TEST_SPEC.md`, `ENGINEERING_WORKFLOW_SPEC.md`, `QUALITY_GATE_SPEC.md`.

Components: proposed `crates/sdkwork-sandbox-provider-microsandbox`, existing `crates/sdkwork-sandbox-provider-spi`, `crates/sdkwork-intelligence-sandbox-service`, and `crates/sdkwork-sandbox-service-host` as future composition owner.

Related requirements: [REQ-2026-0004](REQ-2026-0004-agents-workspace-attachment.md), [REQ-2026-0007](REQ-2026-0007-sandbox-command-execution-contract.md), and [REQ-2026-0008](REQ-2026-0008-firecracker-sandbox-provider.md) for the existing provider comparison.

Decision: [ADR-20261127: Microsandbox Provider SDK Boundary](../../architecture/decisions/ADR-20261127-microsandbox-provider-sdk-boundary.md).

Review: [REVIEW-20261127: Microsandbox Provider Architecture And Security](../../engineering/reviews/REVIEW-20261127-microsandbox-provider-architecture-security.md).

## Verification And Evidence Separation

### Governance Verification

```bash
node tools/check-sandbox-doc-integrity.mjs
node ../sdkwork-specs/tools/check-repository-docs-standard.mjs --root .
node tools/check-sandbox-requirement-traceability.mjs
```

### Required Code And Unit Evidence

The implementation slice MUST record exact commands and outcomes for focused Rust formatting, checking, testing, dependency/feature inspection, layering, naming, documentation, and component-contract checks. Unit/fake-boundary tests MUST cover typed-config rejection, forbidden `MSB_AGENTD_PATH`, artifact tamper/missing cases, stable-name/id conflicts, `connect_or_create` without replacement, fencing restart/stale-token cases, read-only mount policy, every readiness conjunction, bounded `ExecEvent` consumption, output limits, Nproc, terminal races, replay/conflict, uncertain-result handling, cleanup, and private-data redaction.

These tests prove adapter decisions only. They do not prove KVM isolation, actual guest policy, real mounts, upstream process behavior, or production health.

### Mandatory Real-KVM Security And Conformance Evidence

Before `MicroVm` is selectable, a real Linux KVM runner MUST verify each claimed `x86_64`/`aarch64` target with pinned, digest-matched artifacts: cold boot and reconnect; guest ping; restricted/non-root/MultiTenant policy readback; read-only `noexec,nosuid,nodev` workspace behavior and writable denial; stable-id continuity; stale fencing after provider restart; command argv/environment/Nproc behavior; incremental output budgets; timeout/cancel/descendant cleanup; uncertain completion without re-execution; destroy residue and cross-tenant isolation; denial of ambient user configuration/private database access and automatic runtime download; and fail-closed production preflight/health.

Evidence MUST identify hardware/runner, kernel/KVM, architecture, SDK and artifact versions, SHA-256 values, test commands, outcomes, and operator. Fake, mock, WSL, configuration-only, or single-architecture evidence cannot establish an untested architecture or production assurance.

## Review And Release Boundary

Human architecture, security, supply-chain, and operations review is mandatory before production selection or broad composition. Requirement acceptance additionally requires the code/unit evidence and real-KVM evidence above. This record makes no SaaS, commercial-readiness, deployment, or release claim.
