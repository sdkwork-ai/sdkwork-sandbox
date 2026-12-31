# sdkwork-intelligence-internal-sdk

Generator-owned three-language SDK family (TypeScript, Python, Rust) for the
SDKWork Sandbox internal-api control plane, generated from the REQ-2026-0028
authority (`apis/internal-api/intelligence/`, E2B-referenced, `ready`
2026-09-29).

- Authority + parity ledger: `../../apis/internal-api/intelligence/`
- Materializer: `../materialize-intelligence-v0-openapi-boundaries.mjs`
- Generation input: `openapi/sdkwork-intelligence-internal-api.sdkgen.yaml`
- Generator: `../../../sdkwork-sdk-generator/bin/sdkgen.js` with
  `--standard-profile sdkwork-v3 -t custom --api-prefix /internal/v3/api/intelligence/sandbox`
- Generated output: `sdkwork-intelligence-internal-sdk-{typescript,python,rust}/generated/server-openapi/`
  — never hand-edited; regenerate through the canonical command instead.

Supported language subset: TypeScript, Python, Rust (REQ-2026-0028 AUTH-04
three-language parity; narrower than the full SDK_WORKSPACE_GENERATION_SPEC
baseline and declared here per that spec's language-subset rule).

Generator mode: sdkwork-v3 custom open-api profile with the explicit internal
api-prefix (`INTERNAL_API_SPEC.md` section 5). Runtime hosts must accept
`X-API-Key` as an ingress-token alias (`INTERNAL_API_SPEC.md` section 4); the
alias acceptance in the web framework is a pending cross-repository
obligation and does not block the generated contract.

Build artifacts (`dist/`, `target/`, `node_modules/`) are ignored; generated
sources are committed.

<!-- sdkwork:sdk-docs:start -->
<!-- sdkwork-docs:hash=bc0fad1b2c57d826c322e3c4718c8b49ef1d9f13eb02c153a18148e0e7c055ae template=1 -->
## SDK Capability Reference (Generated)

> Generated from `sdk-manifest.json`, `specs/component.spec.json`, and the family OpenAPI contract by `sdkwork-specs/tools/sync-sdk-docs.mjs`. Do not edit this block by hand; run the sync command after regenerating the SDK.

### Contract

| Fact | Value |
| --- | --- |
| Title | SDKWork Intelligence Internal API SDK |
| SDK family | `sdkwork-intelligence-internal-sdk` |
| SDK owner | `sdkwork-sandbox` |
| API authority | `sdkwork-intelligence-internal-api` |
| Surface | `internal-api` |
| API prefix | `-` |
| Protocol | `http-openapi` |
| Auth | ingress-token |
| Primary client | `see generated README` |
| License | `AGPL-3.0-or-later` |

### Resource Operations

| Resource | Action | HTTP | Auth | Call path | Summary |
| --- | --- | --- | --- | --- | --- |
| `sandboxInstances` | `listSandboxInstances` | `GET /internal/v3/api/intelligence/sandbox/sandbox_instances` | ingress-token | `sandboxInstances.listSandboxInstances` | Cursor-paged instance listing (store-level keyset seek; PAGINATION_SPEC.md) |
| `sandboxInstances` | `createSandboxInstance` | `POST /internal/v3/api/intelligence/sandbox/sandbox_instances` | ingress-token | `sandboxInstances.createSandboxInstance` | Creates one sandbox instance registry record |
| `sandboxInstances` | `retrieveSandboxInstance` | `GET /internal/v3/api/intelligence/sandbox/sandbox_instances/{sandboxInstanceId}` | ingress-token | `sandboxInstances.retrieveSandboxInstance` | Retrieves one sandbox instance |
| `sandboxInstances` | `updateSandboxInstance` | `PATCH /internal/v3/api/intelligence/sandbox/sandbox_instances/{sandboxInstanceId}` | ingress-token | `sandboxInstances.updateSandboxInstance` | Updates mutable instance fields (name, expiry) |
| `sandboxInstances` | `deleteSandboxInstance` | `DELETE /internal/v3/api/intelligence/sandbox/sandbox_instances/{sandboxInstanceId}` | ingress-token | `sandboxInstances.deleteSandboxInstance` | Deletes one sandbox instance |

### Language Packages

| Language | Package | Install | Workspace | Status |
| --- | --- | --- | --- | --- |
| TypeScript | `@sdkwork/intelligence-internal-sdk` | `npm install @sdkwork/intelligence-internal-sdk` | `sdkwork-intelligence-internal-sdk-typescript` | materialized |
| Python | `sdkwork-intelligence-internal-sdk` | `pip install sdkwork-intelligence-internal-sdk` | `sdkwork-intelligence-internal-sdk-python` | materialized |
| Rust | `sdkwork-intelligence-internal-sdk` | `cargo add sdkwork-intelligence-internal-sdk` | `sdkwork-intelligence-internal-sdk-rust` | materialized |

### Dependency SDKs

No dependency SDKs declared (`sdkDependencies: []`).

### Agent And Machine Entrypoints

- [AGENTS.md](AGENTS.md) — agent integration guide
- [sdk-capabilities.json](sdk-capabilities.json) — machine-readable capability index
- [intelligence-internal-sdk-integration/SKILL.md](skills/intelligence-internal-sdk-integration/SKILL.md) — integration skill (declared in [skills/README.md](skills/README.md))
- Generated language READMEs: `sdkwork-intelligence-internal-sdk-typescript/generated/server-openapi/README.md`, `sdkwork-intelligence-internal-sdk-python/generated/server-openapi/README.md`, `sdkwork-intelligence-internal-sdk-rust/generated/server-openapi/README.md`

### Regenerate And Verify

Run from the repository root:

```bash
node ../sdkwork-specs/tools/sync-sdk-docs.mjs --repo .
node ../sdkwork-specs/tools/check-sdk-docs-standard.mjs --repo .
```

### License

`AGPL-3.0-or-later` — see repository [LICENSE](../../LICENSE).
<!-- sdkwork:sdk-docs:end -->
