# ADR-20261127: Microsandbox Provider SDK Boundary

Status: proposed

Requirement: [REQ-2026-0035: Microsandbox Sandbox Provider](../../product/requirements/REQ-2026-0035-microsandbox-sandbox-provider.md)

Owner: SDKWork Runtime Platform

Date: 2026-11-27

Specs: `ARCHITECTURE_DECISION_SPEC.md`, `APPLICATION_LAYERED_ARCHITECTURE_SPEC.md`, `COMPONENT_SPEC.md`, `INTEGRATION_SPEC.md`, `CONFIG_SPEC.md`, `RUNTIME_DIRECTORY_SPEC.md`, `SECURITY_SPEC.md`, `OBSERVABILITY_SPEC.md`, `PERFORMANCE_SPEC.md`, `DEPENDENCY_MANAGEMENT_SPEC.md`, `SUPPLY_CHAIN_SECURITY_SPEC.md`, `RUST_CODE_SPEC.md`, `TEST_SPEC.md`

## Context

Microsandbox provides an official Rust SDK and typed configuration surface for local KVM microVMs. Integrating it directly into L2 services, public contracts, or Kernel would expose upstream identity, configuration, command events, and private runtime state, and would force provider-specific branches.

The repository operator requested the bounded provider implementation on 2026-11-27. This ADR therefore fixes the proposed SDK and security boundary for that slice, but records no structured human approval. Architecture/security/operations review and real-KVM evidence remain mandatory before assurance or production selection.

## Decision

1. Introduce the candidate L4 `backend-provider` crate `sdkwork-sandbox-provider-microsandbox`. It implements the existing L3 `SandboxProvider` and `SandboxCommandExecutor` ports. L2 owns lifecycle orchestration and policy; the adapter owns only Microsandbox mechanism and mapping.
2. Consume official `microsandbox =0.8.3` with `default-features = false` and features `local,net`. Consume official `microsandbox-types =0.8.3` for typed persisted-configuration validation. Do not fork the SDK, duplicate its command/session model, invoke an implicit shell/CLI, or use private upstream databases/logs as an integration API.
3. Composition owns typed configuration, artifact references, authorization, and a runtime root. The adapter receives an explicit `LocalContext` beneath that root and never discovers ambient user configuration or an ambient/private upstream database. Upstream state below the owned context is provider-private, not SDKWork authority.
4. Runtime artifacts are pre-positioned, immutable release inputs. Preflight verifies the exact configured SHA-256 of `msb` and `libkrunfw` before launch. There is no automatic runtime download. `MSB_AGENTD_PATH` is rejected. Because the official SDK selects its runtime through process-global `MSB_PATH` and `MSB_LIBKRUNFW_PATH`, production preflight requires both variables to canonicalize to the same configured artifacts rather than using the SDK's set-once global setters. Enabling the SDK `net` feature does not authorize a public Network capability or runtime downloading.
5. Effective configuration fixes `SecurityProfile::Restricted`, a non-root guest user, `DeploymentProfile::MultiTenant`, and detached lifecycle. Invalid, unknown, or weaker configuration fails closed.
6. First launch is provider-scoped and stable: composition supplies opaque allocation identity, the adapter derives a stable name, and `connect_or_create` returns the upstream stable id. The name/id mapping is durable. An existing binding uses expected-id lookup and explicit-context start only; restart proves mapping continuity and never creates a replacement.
7. Workspace access crosses a composition-injected authorized attachment resolver. Opaque workspace ids are never converted into host paths by the provider. First-slice mounts are read-only with `noexec,nosuid,nodev`; writable attachment is rejected.
8. Provider-private state atomically records the maximum fencing token through fsynced temporary files, atomic publication, directory sync, and newest-valid recovery. All mutation checks fencing before side effects. A fencing write uncertainty poisons further observations. An OS-exclusive nonblocking runtime-root lock is held for the provider lifetime. Lifecycle calls, ping, command events, and cleanup are bounded; uncertain cleanup quarantines the binding. Destroy does not delete the Agents-owned workspace.
9. Readiness is conjunctive for one binding and current fencing: verified preflight, running sandbox, guest ping, persisted restricted/non-root policy, authorized read-only workspace mount, stable id mapping, and current fencing. No missing fact is treated as Ready.
10. Commands follow REQ-2026-0007: no shell; immutable provider-owned logical executable registry resolving to absolute guest paths without `PATH` search; preserved argv; safe logical cwd; empty-base, validated environment plus provider-fixed values; finite Nproc; incremental `ExecEvent` receive with stdout/stderr budgets; bounded timeout/cancel/cleanup; durable same-operation fingerprint replay/conflict; replay only after current authorization and fencing checks; bounded terminal history; durable interruption on abandoned execution; and no blind re-execution after uncertain completion.
11. The public provider kind remains the opaque value `microsandbox`. No persisted `SandboxRuntimeKind`, public API, SDK, database, migration, or generated output changes in this slice. Descriptor capabilities stay empty without explicit composition-supplied verified evidence bound to provider, target, architecture, pinned image, and runtime-artifact digests. Without that evidence the descriptor reports `HostUser` and rejects `MicroVm` requirements. `MicroVm` assurance is selectable only after real production preflight/health on a supported Linux KVM target.
12. The first production target family is Linux KVM `x86_64`/`aarch64`, with evidence per claimed architecture. macOS, Windows/WHP, WSL, non-KVM execution, network/port/Browser/MCP, writable workspace/build/git, snapshots/restore/pause/services, cloud, pools, scheduler, public composition, and deployment remain deferred.

## Security And Runtime View

```mermaid
flowchart LR
    C["L5 composition: typed config, runtime root, authorization"] --> P["L4 Microsandbox provider"]
    P --> S["official microsandbox SDK =0.8.3"]
    T["microsandbox-types =0.8.3"] --> P
    P --> A["verified msb + libkrunfw SHA-256"]
    S --> L["explicit LocalContext"]
    L --> V["Linux KVM restricted non-root MultiTenant microVM"]
    W["authorized workspace resolver"] --> P
    P --> M["read-only noexec,nosuid,nodev guest mount"]
    P --> F["durable max fencing + stable name/id"]
    P --> R["conjunctive readiness"]
    R --> H["production preflight/health"]
```

Host paths, upstream ids, private state, raw command events, and configuration stay below the provider boundary. Upper layers receive only existing opaque Sandbox identities, readiness, outcomes, and evidence-backed capabilities.

## Alternatives

### Integrate Microsandbox Directly Into L2 Or Kernel

Rejected. It would make business orchestration depend on a concrete provider SDK and duplicate upstream identity, configuration, and event semantics.

### Use The Microsandbox CLI, Shell Strings, Or Private State As The Facade

Rejected. The official Rust SDK is the supported integration surface. Shell strings lose argv safety, and private databases/logs are not stable lifecycle or command contracts.

### Accept Ambient User Configuration Or Download Missing Runtime Artifacts

Rejected. Ambient configuration breaks reproducibility and tenant isolation; downloads introduce mutable, unverified runtime inputs. Explicit typed context and exact SHA-256 verification are required.

### Replace An Existing Sandbox When Reconnecting

Rejected. Replacement can duplicate side effects and break binding identity. Stable `connect_or_create` plus durable name/id mapping preserves ownership and enables reconciliation.

### Enable Capabilities From SDK Features Or Unit Tests

Rejected. Cargo features and adapter tests do not prove guest or production behavior. Capabilities require composition-supplied evidence, and MicroVm assurance requires real KVM preflight/health.

### Reuse Firecracker As the Implementation Instead

Rejected for this requirement. Firecracker remains an independent provider with a different artifact, broker, and guest-control boundary. Microsandbox must retain its official SDK boundary without becoming a Firecracker alias or fallback.

## Consequences

Benefits: Kernel and L2 remain provider-neutral; upstream SDK/private state stay behind L4; configuration and artifact inputs are reproducible; stable identity, fencing, workspace policy, and command idempotency remain SDKWork-owned; unsupported behavior fails closed.

Costs: the adapter must maintain a version-pinned SDK boundary, typed-config compatibility checks, an authorized attachment resolver, durable reconciliation state, bounded event/cleanup logic, real Linux KVM runners for both claimed architectures, and human architecture/security/supply-chain/operations review. The first slice deliberately provides no network, writable workspace, snapshot, pool, scheduler, cloud, public composition, deployment, or SaaS claim.

## Verification

- Static and unit evidence: exact dependency/features, layer direction, typed-config rejection, artifact digest and `MSB_AGENTD_PATH` denial, stable mapping/connect-or-create, monotonic fencing, read-only mount policy, readiness conjunctions, bounded command events/cleanup, idempotency, uncertain-result handling, and redaction.
- Real-KVM evidence: pinned artifact boot, restricted/non-root/MultiTenant readback, guest ping, effective mount flags and writable denial, reconnect identity, restart fencing, command conformance, timeout/cancel/cleanup, destroy residue, cross-tenant isolation, ambient-config/private-database denial, no automatic download, and production preflight/health on each claimed architecture.
- Human review: [REVIEW-20261127](../../engineering/reviews/REVIEW-20261127-microsandbox-provider-architecture-security.md) must dispose architecture, security, supply-chain, and operations findings before assurance or production selection.

Unit evidence cannot substitute for real-KVM security/conformance evidence. This proposed ADR does not accept the requirement, approve a release, or establish commercial readiness.

## Supersedes / Superseded By

Supersedes: none.

Superseded by: none.
