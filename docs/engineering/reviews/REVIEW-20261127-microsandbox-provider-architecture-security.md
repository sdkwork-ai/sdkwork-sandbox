# REVIEW-20261127: Microsandbox Provider Architecture And Security

Status: pending-human-review

Requirement: [REQ-2026-0035: Microsandbox Sandbox Provider](../../product/requirements/REQ-2026-0035-microsandbox-sandbox-provider.md)

Decision: [ADR-20261127: Microsandbox Provider SDK Boundary](../../architecture/decisions/ADR-20261127-microsandbox-provider-sdk-boundary.md)

Owner: SDKWork Runtime Platform

Date: 2026-11-27

Risk: critical - new provider boundary, KVM isolation claim, tenant/workspace authorization, upstream SDK/private state, artifact integrity, command execution, and production operations.

## Scope And Inputs

Review the candidate L4 crate `sdkwork-sandbox-provider-microsandbox`, exact official SDK/types boundary (`=0.8.3`), explicit `LocalContext`, verified `msb`/`libkrunfw`, restricted non-root MultiTenant policy, stable identity, read-only workspace attachment, durable fencing, bounded lifecycle/commands, capability evidence, and first-slice exclusions.

Governing inputs are REQ-2026-0035, ADR-20261127, [REQ-2026-0004](../../product/requirements/REQ-2026-0004-agents-workspace-attachment.md), [REQ-2026-0007](../../product/requirements/REQ-2026-0007-sandbox-command-execution-contract.md), `APPLICATION_LAYERED_ARCHITECTURE_SPEC.md`, `COMPONENT_SPEC.md`, `INTEGRATION_SPEC.md`, `CONFIG_SPEC.md`, `RUNTIME_DIRECTORY_SPEC.md`, `SECURITY_SPEC.md`, `OBSERVABILITY_SPEC.md`, `PERFORMANCE_SPEC.md`, `DEPENDENCY_MANAGEMENT_SPEC.md`, `SUPPLY_CHAIN_SECURITY_SPEC.md`, `CODE_REVIEW_SPEC.md`, `QUALITY_GATE_SPEC.md`, and `TEST_SPEC.md`.

The repository operator requested implementation on 2026-11-27. That request authorizes the bounded implementation intake; it is not a structured architecture, security, supply-chain, or operations approval. This packet records no reviewer approval and no real-KVM result.

## Decision Matrix

| ID | Proposed decision | Required evidence | Status |
| --- | --- | --- | --- |
| MSB-01 | L4 adapter consumes exact official `microsandbox =0.8.3` (`default-features=false`, `local,net`) and `microsandbox-types =0.8.3`; no private upstream DB/log integration API. | Lockfile/feature tree, public-SDK-only import review, dependency and layer checks. | Pending |
| MSB-02 | Composition owns typed config/runtime root and explicit `LocalContext`; no ambient user config/private DB; no automatic download; exact `msb`/`libkrunfw` SHA-256; reject `MSB_AGENTD_PATH`. | Tamper/missing/forbidden-config tests and real preflight evidence with artifact identities. | Pending |
| MSB-03 | Persisted policy is Restricted, non-root guest user, MultiTenant, detached lifecycle. | Typed decode/negative tests plus real guest policy readback. | Pending |
| MSB-04 | Provider-scoped stable name and upstream stable id are durable. First creation uses `connect_or_create`; an existing binding uses expected-id lookup and explicit-context start only, never create or replace. | Durable mapping, conflict/restart/reconnect tests and real identity continuity. | Pending |
| MSB-05 | Only evidenced Linux KVM `x86_64`/`aarch64` targets may claim MicroVm; readiness is fully conjunctive. | Real runner matrix and production preflight/health; no mock/WSL substitution. | Pending |
| MSB-06 | Authorized resolver supplies workspace attachment; never derive host path from opaque id; first slice is read-only `noexec,nosuid,nodev` and rejects writable requests. | Authorization/fencing tests, resolver ownership review, real mount readback and writable denial. | Pending |
| MSB-07 | Durable max fencing precedes side effects; lifecycle and cleanup are bounded; uncertainty quarantines; Destroy preserves Agents workspace. | Crash/restart/stale-token/race/cleanup tests and real residue evidence. | Pending |
| MSB-08 | Commands reuse REQ-2026-0007/SPI: no shell/PATH, argv preservation, safe logical cwd, validated empty-base env, provider-fixed values, Nproc, incremental `ExecEvent`, output budgets, bounded cancel/cleanup. | Common command conformance plus real guest execution/output/process-limit evidence. | Pending |
| MSB-09 | Durable same-operation fingerprint replay/conflict and first-terminal CAS; uncertain operations are never blindly re-executed. | Persistence race/recovery tests and real interrupted-upstream-call scenarios. | Pending |
| MSB-10 | Descriptor capabilities remain empty without structured evidence bound to provider, target, architecture, pinned image, and runtime-artifact digests; without it the descriptor reports `HostUser` and rejects `MicroVm` requirements. | Descriptor/composition negative tests and health evidence. | Pending |
| MSB-11 | Kind is opaque `microsandbox`; no new persisted runtime kind, public API/SDK/database/migration/generated change. | Diff and contract/manifest checks. | Pending |
| MSB-12 | Network/port/Browser/MCP, writable workspace/build/git, snapshot/restore/pause/services, cloud/pools/scheduler, public composition/deployment and SaaS/release remain deferred. | Descriptor and scope review; separate ready requirements for any expansion. | Pending |

## Evidence Separation

### Code And Unit Evidence - Required, Not A Security Conclusion

The implementation review MUST attach exact command output for:

- Focused Rust format/check/test/clippy, dependency/feature inspection, naming/layering/component-contract checks, and documentation integrity.
- Typed-config rejection, artifact digest/tamper/missing-file cases, `MSB_AGENTD_PATH` rejection, and no ambient config/private-database access.
- Stable name/id mapping, `connect_or_create` without replace, restart reconciliation, monotonic fencing, stale-token rejection, and one active binding.
- Workspace resolver authorization, opaque-id non-derivation, read-only policy, writable denial, and every readiness precondition.
- No-shell/PATH-free command resolution, argv/cwd/env validation, Nproc, incremental stdout/stderr budgets, timeout/cancel/cleanup, replay/conflict, first-terminal races, uncertain completion, and redaction.

These tests may use fake SDK/host boundaries. They prove mapping and fail-closed decisions, not KVM isolation, actual guest configuration, real mounts, real descendant cleanup, or production health.

### Mandatory Real-KVM Security And Conformance Evidence

Before MicroVm selection, evidence MUST come from real Linux KVM runners and identify each claimed architecture, host/kernel/KVM, pinned SDK and artifact versions, exact SHA-256 values, commands, and outcomes. It MUST prove:

- Digest-matched cold boot, detached lifecycle, reconnect by stable id, guest ping, and restricted/non-root/MultiTenant policy readback.
- Authorized workspace mount is effective read-only with `noexec,nosuid,nodev`; writable attachment and path derivation/escape attempts fail.
- Provider restart preserves maximum fencing; stale lifecycle/command operations have no side effects; uncertain upstream completion is reconciled without command re-execution.
- Command argv/environment/Nproc behavior, incremental output hard limits, timeout/cancel, descendant cleanup, destroy idempotence, residue quarantine, and cross-tenant isolation.
- No ambient user configuration/private database access, no automatic runtime download, no unintended network/port capability, and fail-closed production preflight/health.

A passing unit suite, fake SDK, configuration rendering, WSL, process-only smoke test, or one untested architecture is not KVM security/conformance evidence.

### Operations And Supply-Chain Evidence

Production selection also requires named owners for artifact digest approval/rotation, vulnerability response, runtime-root permissions, KVM runner capacity, cleanup/quarantine, health interpretation, and incident recovery. Safe runbooks and monitoring must distinguish Ready, Degraded, Unavailable, and uncertain cleanup without exposing private paths, ids, environment values, or output.

## Blocking Evidence For Assurance, Production, And Release

1. ADR-20261127 is proposed and all human reviewer outcomes below are pending; no structured approval is recorded.
2. Real Linux KVM `x86_64` and `aarch64` runner ownership and results are not attached. The current Windows development environment is not KVM evidence.
3. Trusted configured `msb`/`libkrunfw` identities, SHA-256 values, compatibility, provenance, and revocation/rotation ownership are not attached; this packet deliberately invents no digest.
4. The production authorized workspace resolver, its authorization/fencing evidence, and effective guest mount readback are not attached.
5. Pinned upstream SDK/types security review and real private-state/ambient-config/download denial evidence are not attached.
6. Production preflight/health, cleanup/quarantine operations, monitoring, and incident ownership are not attached.

These are blockers to assurance, broad composition, production, and release. They are not permission to broaden the bounded code/unit slice authorized by the operator request.

## Human Outcome

Allowed outcome: `Approved`, `Changes requested`, or `Rejected`. `Approved with follow-up` MUST NOT defer KVM isolation, workspace authorization, artifact integrity, fencing, bounded execution/cleanup, uncertain-operation handling, or real production health evidence.

| Reviewer role | Reviewer | Outcome | Date | Decision IDs / findings |
| --- | --- | --- | --- | --- |
| Architecture owner | Pending assignment | Pending | - | MSB-01, MSB-04, MSB-10, MSB-11 |
| Security owner | Pending assignment | Pending | - | MSB-02..MSB-09 |
| Platform/KVM operations owner | Pending assignment | Pending | - | MSB-02, MSB-05..MSB-07, MSB-10 |
| Supply-chain owner | Pending assignment | Pending | - | MSB-01, MSB-02 |
| Workspace/data owner | Pending assignment | Pending | - | MSB-06, MSB-07 |
| Command/runtime owner | Pending assignment | Pending | - | MSB-08, MSB-09 |

## Implementation And Exit Gates

- The operator's 2026-11-27 request permits isolated provider code/unit work under REQ-2026-0035 `ready`; it does not change this review to accepted or the ADR to accepted.
- Broad composition and production selection require recorded human outcomes, resolution of blocking evidence, and an accepted ADR.
- Requirement acceptance requires both code/unit evidence and real-KVM security/conformance evidence for every claimed target.
- No outcome in this packet authorizes SaaS, commercial readiness, deployment, or release. Those claims remain explicitly out of scope.
