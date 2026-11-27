# E2B 能力对齐审计

Status: active

Owner: SDKWork Runtime Platform

Updated: 2026-09-23

Parent: [SDKWork Sandbox Technical Architecture](TECH_ARCHITECTURE.md)

Specs: `REQUIREMENTS_SPEC.md`, `DOCUMENTATION_SPEC.md`, `QUALITY_GATE_SPEC.md`, `TEST_SPEC.md`, `PERFORMANCE_SPEC.md`

本分片以 E2B 公开文档的**逐能力清单**为基准，对本仓实现做四级状态对照，给出缺口优先级与解锁路径。产品级 34 行概览见 [PRD-capabilities.md](../../product/prd/PRD-capabilities.md) 第 11 节；本分片是它的**字段级展开**（78 行），不复制其结论，也不替代其权属判定。运行模式、Template、Snapshot、Fork 的产品要求见 [PRD-runtime-execution-model.md](../../product/prd/PRD-runtime-execution-model.md)。

## 0. 基准快照与状态口径

### 0.1 基准

| 项 | 值 |
| --- | --- |
| 基准产品 | E2B（`https://docs.e2b.dev`） |
| 索引快照 | `https://docs.e2b.dev/llms.txt`（全站页面索引，2026-09-22 抓取） |
| 索引覆盖 | 约 260 个页面路径，含 sandbox / template / filesystem / volumes / network / secrets / iam / commands / cli / sdk-reference / code-interpreting / mcp-gateway / agents / api-reference / byoc / faq |
| 引用 SDK 版本 | JS/TS `v2.38.2`、Python `v2.37.1`、Code Interpreter JS `v2.7.0` / Python `v2.9.0`、Desktop JS `v2.3.1` / Python `v2.4.2`、CLI `v2.16.1` |
| 字段级抓取深度 | 索引全量 + 99 个文档页 + 公开 OpenAPI 文档（`openapi-public.yaml`，57 paths / 71 operations）。最初只抓 8 个子页（`sandbox`、`sandbox/persistence`、`sandbox/snapshots`、`template/quickstart`、`filesystem/read-write`、`commands`、`network/internet-access`、`sandbox/metrics`）——那是最初的抽样，不是当前深度 |
| 基准完整性 | **全量逐页取证**。78 行由 `specs/sandbox-e2b-capability-baseline.json` 承载：101 个来源（openapi 1 · 索引 1 · 文档页 99）各自记录 url、抓取时间、字节数与 sha256；逐行给出 operationId 与 schema 字段名、SDK 方法名、CLI 命令式或页面小节标题。字段名不再只按索引标题口径判定。快照时间 `2026-09-22T09:36:31Z`；重抓命令见该清单的 `recaptureCommand`。 |
| 操作面覆盖 | 71 个 operation 中 **70 个**被某条矩阵行以 operationId 引用，仅 **1 个**（`getHealth`，控制面存活探针）登记为"本审计未枚举"并给出理由。逐操作记账在该清单的 `operationCoverage`，**双向互斥**：既未引用也未登记 = 红，既引用又登记为未判定 = 也红。见第 4 节。 |

### 0.2 四级状态口径

| 标记 | 含义 |
| --- | --- |
| ✅ 完整对齐 | 本仓存在等价能力、有测试覆盖，且可被调用方端到端消费 |
| 🟡 部分 / 形态不同 | 仅有机器契约或领域服务候选实现，或只在某一分层存在、产品面缺失；必须写出差异是什么 |
| ❌ 未实现 | 本仓无对应实现 |
| ⛔ 刻意不做 | 本仓 Canon 明文不做；理由必须可取证，须引 Canon 原话 |

**本仓 ✅ 行数为 0。** 这不是口径过严，而是本仓的真实形状：所有"看起来有"的条目都是机器契约或领域服务候选，没有一个可被 Agent 端到端消费。任何一行在没有可点的实现点或测试全名之前，不得对外声明为已具备。

## 1. 结论速览

### 1.1 直接回答

**没有对齐。差距是结构性的，不是补几个函数能闭合的。**

E2B 让 Agent 执行的两条核心路径，本仓**一条都不可用**：

| 路径 | E2B 的形态 | 本仓现状 |
| --- | --- | --- |
| 快速创建 | `Sandbox.create()` 一次调用返回一个可执行命令的 Linux VM；配合 Template 的 start command，沙箱创建时进程**已在运行**，首命令零等待 | internal-api 实例注册表面已存在（`/internal/v3/api/intelligence/sandbox/sandbox_instances`，ingress-token 门禁），CLI 与编排宿主仍未激活；Local 命令执行已有真实 tokio 进程切片（有界输出、硬超时 kill、取消注册表），但 descendant containment（Job Object / cgroup v2）未实现，Terminal capability 未声明，调用方仍无处端到端触发一次命令执行 |
| 快速部署环境 | `Template.build()` 预构建镜像 + 构建缓存 + `fromTemplate()` 层复用 + tags 版本化；模板即部署单元 | `Template` 的权威承载已登记：`REQ-2026-0029`（`ready`）与 `specs/sandbox-template-authority.contract.json`（draft，`implementationAuthorized: true`，权威模型切片已于 2026-10-04 落地）；Builder、Registry、缓存后端、CLI 与构建流水线仍不存在，这是"快速部署"的全部基础设施 |

具体到三个数字：

- E2B 的能力集合共 **78 项**（本分片逐行展开），本仓 ✅ **0**、🟡 **24**、❌ **52**、⛔ **2**。
- 35 份 `REQ-*` 中 **13 份 `ready`**（5 `accepted` / 17 `draft`）——2026-09-29 起 `REQ-2026-0028` E2B API/SDK 权威随所有者结构化决策进入 `ready`，同日 `REQ-2026-0029`（Template 权威）以 `draft` 登记承载 Template 能力类、`REQ-2026-0019`（Runtime Pool）随 `REVIEW-20260730` 接受进入 `ready`，`REQ-2026-0030`（App API console face）与 `REQ-2026-0029`（Template 权威，2026-10-04 随 REVIEW-20261004）相继进入 `ready`，`REQ-2026-0031`（Snapshot/Fork 权威）于 2026-10-05 以 draft 登记承载 Snapshot 能力类，`REQ-2026-0031`（Snapshot/Fork 权威）与 `REQ-2026-0021`（Workspace Runtime Transaction）先后进入 `ready`，`REQ-2026-0032`（Template Build 权威）同日以 draft 登记并随 REVIEW-20261005 进入 `ready`，`REQ-2026-0033`（Instance Fast-Start Launch 权威）于 2026-10-06 以 draft 登记并随 REVIEW-20261006 进入 `ready`，`REQ-2026-0034`（Worker 与启动执行权威，本地车道优先）同日以 draft 登记并随 REVIEW-20261006 进入 `ready`；39 份 `ADR` 中 23 份 `proposed`（16 份 `accepted`）——`ADR-20260924`、`ADR-20260730`（Runtime Pool 与 Workspace Runtime Transaction 两份）、`ADR-20261004`（console face、Template 权威、Snapshot/Fork 权威三份）、`ADR-20261005`（Snapshot/Fork 权威、Template Build 权威两份）、`ADR-20261006`（Fast-Start Launch 权威、Worker 启动执行权威、本地车道执行适配器、执行器接线、模板解析、有界 registry 六份）相继接受；机器契约授权状态：28 份 `*.contract.json` 中 19 份显式声明 `implementationAuthorized: false`、**8 份已授权实现**——`specs/sandbox-local-provider-host-boundary.contract.json`（其人审 packet 已于 2026-09-24 由仓库所有者全部评审角色签署）、`specs/sandbox-runtime-pool.contract.json` 与 `specs/sandbox-template-authority.contract.json`（`REQ-2026-0029` 的权威模型切片——三个记录类型、fail-closed 校验、缓存语义词汇——已于 2026-10-04 带码与测试落地；Builder/Registry/缓存后端/CLI/API-SDK/部署面仍被契约 `forbidden` 块锁住）与 `specs/sandbox-workspace-runtime-transaction.contract.json`（`REQ-2026-0021` 控制面切片——11 态事务状态机、21 阶段编排序、Checkpoint 候选密封与 Agents 独占 CAS 晋升、四补偿窗口、有界注册表——已于 2026-10-05 带码与测试落地为 `crates/sdkwork-intelligence-sandbox-transaction-control`；真实 Provider 运行时、PostgreSQL 事务权威、storage/KMS、worker、API/SDK/transport 仍被契约 `x-sdkwork-no-*` 门锁住）（`REQ-2026-0019` 的控制面实现切片——provider-neutral 池状态机、fenced 幂等 claim、有界注册表——已于 2026-10-04 带码与测试落地为 `crates/sdkwork-intelligence-sandbox-pool-control`；真实 VMM runtime、PostgreSQL claim 权威、Snapshot 复用与 API/SDK/deployment 面仍被该契约的 `x-sdkwork-no-*` 门锁住）与 `specs/sandbox-snapshot-fork.contract.json`（`REQ-2026-0031` 的权威模型切片——不可变快照记录、封闭生命周期、fork 派生语义与证据门——已于 2026-10-05 带码与测试落地为 `crates/sdkwork-intelligence-sandbox-snapshot-authority`；快照引擎、存储后端、恢复流水线、CLI/API-SDK/部署面仍被契约 `forbidden` 块锁住）与 `specs/sandbox-template-build.contract.json`（`REQ-2026-0032` 的权威模型切片——终态不可变构建记录、封闭五态生命周期、结果绑定规则与执行/产物证据门——已于 2026-10-05 带码与测试落地为 `crates/sdkwork-intelligence-sandbox-build-authority`；Builder 运行时、流水线执行、产物/缓存存储、Registry、CLI/API-SDK/部署面仍被契约 `forbidden` 块锁住）与 `specs/sandbox-instance-fast-start.contract.json`（`REQ-2026-0033` 的权威模型切片——创建后不可变的启动计划、封闭四态生命周期、绑定规则与真实运行时/零等待证据门——已于 2026-10-06 带码与测试落地为 `crates/sdkwork-intelligence-sandbox-launch-authority`；启动执行运行时、Worker、CLI/API-SDK/部署面仍被契约 `forbidden` 块锁住）与 `specs/sandbox-worker.contract.json`（`REQ-2026-0034` 的权威模型切片——终态不可变执行记录、封闭六态生命周期、挣取式引用与真实执行/KVM 车道/零等待证据门——已于 2026-10-06 带码与测试落地为 `crates/sdkwork-intelligence-sandbox-worker-authority`；本地车道执行适配器、VMM、Warm 槽、CLI/API-SDK/部署面仍被契约 `forbidden` 块锁住），第 28 份 `specs/sandbox-commercial-readiness.contract.json` 是发布决定记录而非能力契约，它没有该字段、但独立声明 `runtimeImplementationAuthorizationGranted: false` 且 `releaseDecision.status: "no-go"`（缺字段在 `check-sandbox-human-review-signoff.mjs` 里按未授权处理，该处用 `value.implementationAuthorized === true` 判定）；另有两份不以 `.contract.json` 命名的机器契约：`apis/commands/sandbox-command-contract.json` 已于 2026-09-24 随 `REQ-2026-0007` 进入 `ready` 授权实现，`apis/async/sandbox-observability-catalog.json` 仍为 `false`。
- 8 份契约声明的 **127 个证据 id** 中，只有 **2 个**有 host-precondition 半产出，**125 个**仍被真实 runner 或人工评审完全阻塞。

因此本仓对用户画像的承诺（`PRD.md` 第 2 节"AI Agent 应用开发者：用少量代码获得一个可执行代码、可读写文件、可访问网络、可持久化的独立运行环境"）**当前为零兑现**。

### 1.2 本仓当前真实形状（可点证据）

| 组件 | 路径 | 规模 | 真实状态 |
| --- | --- | --- | --- |
| Provider SPI | `crates/sdkwork-sandbox-provider-spi` | 7 模块 | `SandboxProvider` trait 只有 `descriptor`/`health`/`allocate`/`start`/`stop`/`destroy`（`provider.rs:136`）；**无 `pause`/`resume`/`snapshot`** |
| Lifecycle Service | `crates/sdkwork-intelligence-sandbox-service` | 11 模块 | `SandboxSessionState` 只有 `Created/Starting/Running/Stopping/Stopped/Failed/Destroying/Destroyed`（`model.rs:28`）；**无 `Pausing/Paused/Recovering`**。2026-09-24 新增 `instance.rs` / `instance_service.rs`：实例注册表与 `SandboxInstanceState`（`instance.rs:44`）落地，会话状态机未动 |
| Memory Repository | `crates/sdkwork-intelligence-sandbox-repository-memory` | 1 模块 | 内存适配器编译在树中，但**无任何消费点**：无 crate 在 `Cargo.toml` 里依赖它，也无测试引用它。这条消费空档即 §3.2 第 1 行登记的治理阻塞 |
| PostgreSQL Repository | `crates/sdkwork-intelligence-sandbox-repository-sqlx` | candidate | 4 张表：`sandbox_session` / `sandbox_session_operation` / `sandbox_runtime_binding` / `sandbox_session_lease`；**无 template / snapshot / pool / quota / node / event 表** |
| Local Provider | `crates/sdkwork-sandbox-provider-local` | 35 行 `lib.rs` | 生产模块 `pub mod command_admission;`（`lib.rs:17`）、`pub mod command_executor;`（`lib.rs:18`）、`pub mod host_boundary;`（`lib.rs:21`）、`pub mod process_runner;`（`lib.rs:29`），测试模块 `#[cfg(test)]`（`lib.rs:20`、`lib.rs:26`） |
| Service Host | `crates/sdkwork-sandbox-service-host` | 5 行 | 只有 doc comment（`crates/sdkwork-sandbox-service-host/src/lib.rs`），**无 composition、无 wiring** |
| CLI | `crates/sdkwork-sandbox-cli` | 3 行 | `fn main() {}`（`main.rs:3`）——**零命令** |
| API Assembly | `crates/sdkwork-api-sandbox-assembly` | 6 模块 | `ROUTE_CRATE_COUNT: usize = 2`（`generated.rs:3`）+ `ApiAssemblyContribution::from_manifest`（`bootstrap.rs:103`）——2 个 route crate（internal-api 5 条 `sandboxInstances.*` 路由 + app-api console face）；2026-09-29 新增 `readiness.rs` `SandboxDrainGate`（drain 期间 `/readyz` 失败） |
| Sandbox Internal API Route Crate | `crates/sdkwork-routes-sandbox-internal-api` | 10 模块 | `INTERNAL_API_SPEC.md` 对齐：前缀 `/internal/v3/api/intelligence/sandbox/*`（`paths.rs`），`internal_route_manifest` 声明 5 条 `ingress_token` 路由（`http_route_manifest.rs`），operator-trusted 无权限码声明；handler 面租户缺验证上下文即拒绝（fail-closed，无默认租户），唯一公开路径是健康探针 |
| Sandbox Database Host | `crates/sdkwork-sandbox-database-host` | 1 模块 | `bootstrap_sandbox_database`（`lib.rs:93`）编排 init / migrate / 漂移分析，error 级漂移即失败；模块 id `sandbox`（`lib.rs:26`） |
| Command Executor | `crates/sdkwork-sandbox-provider-spi` | 7 模块 | 端口（`SandboxCommandExecutor`、规范指纹）之上已有 Local 实现（兄弟 crate `sdkwork-sandbox-provider-local` 的 `SandboxLocalCommandExecutor` admission + 有界 live 注册表 + fenced cancel，以及 `SandboxLocalTokioProcessRunner` 真实进程切片：有界流式输出、硬超时 kill+reap、kill-on-drop、provider-owned 可执行解析、空环境）；2026-09-27 起 SPI 另承载 REQ-2026-0007 的 20 场景共享 Conformance 套件（`command_conformance.rs`），Local executor 已端到端通过其可执行子集）；Windows 舷道 descendant containment 已落地（评审候选 process-wrap 9.1：挂起创建→kill-on-close Job Object 赋值→赋值后恢复，`TerminateJobObject` 树杀，三代树探针证明），已记录 `start` shell 脱离逃逸为 `detached-and-breakaway-attempt-denial` 证据义务）；Terminal capability 仍未声明（Linux cgroup v2 舷道与真实平台证据矩阵未闭环） |
| Template 权威模型 | `crates/sdkwork-intelligence-sandbox-template-authority` | 11 模块 | `REQ-2026-0029` 权威模型切片（2026-10-04 落地）：发布不可变的定义/版本记录、构建输入边界（`SandboxTemplateBuildInput`）、缓存三层语义（`cache.rs`）、制品分层与 forbidden 面（`authority.rs`）；Builder/Registry/缓存后端/CLI/API-SDK/部署仍 forbidden |
| Snapshot 权威模型 | `crates/sdkwork-intelligence-sandbox-snapshot-authority` | 8 模块 | `REQ-2026-0031` 权威模型切片（2026-10-05 落地）：创建后不可变的 `SandboxSnapshot` 记录、封闭生命周期（`state.rs`）、Fork 派生语义（来源不可变、N 派生并行、派生体全新身份，`fork.rs`）、KVM/残留/身份轮换证据门与制品分层（`gates.rs`）；引擎、存储后端、恢复流水线、CLI/API-SDK/部署仍 forbidden |
| Template Build 权威模型 | `crates/sdkwork-intelligence-sandbox-build-authority` | 7 模块 | `REQ-2026-0032` 权威模型切片（2026-10-05 落地）：终态不可变的 `SandboxTemplateBuild` 记录、封闭五态生命周期（`state.rs`）、结果绑定规则（成功绑恰好一个 `REQ-2026-0012` Tuple、失败/隔离不绑定）、执行/产物证据门与 `REQ-2026-0029`/`0019` 分层（`gates.rs`）；Builder 运行时、流水线执行、产物/缓存存储、Registry、CLI/API-SDK/部署仍 forbidden |
| Fast-Start Launch 权威模型 | `crates/sdkwork-intelligence-sandbox-launch-authority` | 7 模块 | `REQ-2026-0033` 权威模型切片（2026-10-06 落地）：创建后不可变的 `SandboxInstanceLaunchPlan` 记录、封闭四态生命周期（`state.rs`）、绑定规则（绑活跃 fenced claim、claim 过期/释放只能 expired 永不执行、全新身份证据、planned 不授权执行）、真实运行时/零等待证据门与五线分层（`gates.rs`）；启动执行运行时、Worker、CLI/API-SDK/部署仍 forbidden |
| Worker 执行权威模型 | `crates/sdkwork-intelligence-sandbox-worker-authority` | 7 模块 | `REQ-2026-0034` 权威模型切片（2026-10-06 落地）：终态不可变的 `SandboxWorkerExecution` 记录、封闭六态生命周期（`state.rs`）、挣取式引用（provisioning 挣分配引用、starting 挣启动命令执行引用、started 只能从 starting 可达）、真实执行/KVM 车道/零等待证据门与五线分层（`gates.rs`）；本地车道执行适配器、VMM、Warm 槽、CLI/API-SDK/部署仍 forbidden |
| Fork 派生实现 | — | 不存在 | `crates/` 下无 `fork` 同名 crate，Fork 无实现；语义边界已钉入 `REQ-2026-0031` 权威模型（`fork.rs`） |
| Workspace 事务控制面 | `crates/sdkwork-intelligence-sandbox-transaction-control` | 9 模块 | `REQ-2026-0021` 控制面切片（2026-10-05 落地）：11 态事务状态机、21 阶段固定编排序（类型化 N/A 证据）、Checkpoint 候选密封与 Agents 独占 CAS 晋升、四个补偿窗口与有界注册表（`registry.rs`）；真实 Provider 运行时、PostgreSQL 事务权威、storage/KMS、worker、API/SDK/transport 仍未授权 |
| Runtime Pool 控制面 | `crates/sdkwork-intelligence-sandbox-pool-control` | 11 模块 | `REQ-2026-0019` 控制面切片（2026-10-04 落地）：`SandboxPoolSlot` / `SandboxPoolClaim` 状态机、fenced 幂等 claim、有界注册表实现 8 个契约操作（`SandboxRuntimePoolPort`，`port.rs`）；真实 VMM runtime、PostgreSQL claim 权威、Snapshot 复用与 API/SDK/deployment 仍未授权（`specs/sandbox-runtime-pool.contract.json` 的 `x-sdkwork-no-*` 门） |
| SDK | `sdks/` | 目录 + README | **零生成产物**，`apis/` 无权威 OpenAPI |

本节标题里的"可点证据"是一句**断言**，不是形容：每一行都由 `tools/check-sandbox-e2b-parity-matrix.mjs` 的第 11 条规则族核验，四个口径都写死在这里。

- **路径**：`路径` 格里的反引号路径必须真的存在（末段含 `*` 时按集合展开，所以 `apis/commands/*.json` 是被当作一组文件核对的）；`真实状态` 里任何以 `crates/` `apis/` `sdks/` `specs/` `docs/` `tools/` `tests/` 开头的反引号 token 同样要存在。**声明某组件不存在的行（`规模` 为 `不存在`）必须在 `真实状态` 里点名"不存在的是什么"**——一个不得出现在 `crates/**/*.rs` 里的标识符，或一个不得匹配任何 crate 目录名的词——否则这条"没有"无法从树里重新推导出来，只能被相信。
- **规模**：两种写法可核算。`N 模块` 等于该 crate `src/` 下的 `.rs` 文件数（含 crate 根 `lib.rs`/`main.rs`）；`N 行` 等于所点文件的物理行数，口径与 `wc -l` 一致（末行有换行时不计多一行），未点名文件时取该 crate `src/` 下唯一的 `.rs`。其余取值（`不存在` / `骨架` / `candidate` / `目录 + README` 等）不含数字断言。
- **行号锚**：`file.rs:N` 里的裸文件名相对该行的 crate 的 `src/` 解析，含 `/` 的相对仓库根解析；`N` 必须在文件行数内，且**该行自己点名的东西必须真的出现在 `N` 起的几行窗口里**——一个仍然解析得通、却已指向无关代码的行号是这类腐化最安静的一半：读者跟过去，看到一段像样的声明，就信了这一行。
- **证据**：每行的 `真实状态` 至少含一个反引号物证。整节标题承诺"可点"，那么点不到任何东西的行与点得到的行在读感上没有区别，这正是本规则族存在的理由。

### 1.3 分类四态计数

| E2B 分类 | 行数 | ✅ | 🟡 | ❌ | ⛔ |
| --- | --- | --- | --- | --- | --- |
| Sandbox 生命周期 | 11 | 0 | 3 | 8 | 0 |
| 持久化（Pause / Resume） | 8 | 0 | 1 | 7 | 0 |
| Snapshot 与 Fork | 5 | 0 | 5 | 0 | 0 |
| Template | 9 | 0 | 4 | 4 | 1 |
| Filesystem | 7 | 0 | 0 | 7 | 0 |
| Volumes | 4 | 0 | 2 | 2 | 0 |
| Commands 与 Process | 5 | 0 | 1 | 4 | 0 |
| PTY | 1 | 0 | 1 | 0 | 0 |
| Code Interpreter | 3 | 0 | 0 | 3 | 0 |
| Network | 8 | 0 | 2 | 6 | 0 |
| Secrets 与 IAM | 3 | 0 | 1 | 2 | 0 |
| Metrics 与 Telemetry | 3 | 0 | 1 | 2 | 0 |
| CLI | 1 | 0 | 0 | 1 | 0 |
| SDK | 4 | 0 | 0 | 4 | 0 |
| MCP Gateway | 1 | 0 | 0 | 1 | 0 |
| 平台与部署 | 4 | 0 | 3 | 1 | 0 |
| Agent 框架集成 | 1 | 0 | 0 | 0 | 1 |
| **合计** | **78** | **0** | **24** | **52** | **2** |

## 2. 逐项对照

每行的 `基准已取证 …` 引用指向 `specs/sandbox-e2b-capability-baseline.json` 的同一行号，那里给出该行 E2B 侧取自哪个来源、抽取到哪些标识符。`基准仅索引` 是**已退役的标记**：它曾表示该行只依据 `llms.txt` 的页面标题口径判定、未逐字核对字段名。全部分类现已逐页取证，该标记不得在本分节中再出现。

`第 N 行（M 项）` 里的 `N` 只能是**本行自己的行号**，`M` 只表示一个量：**该基准行的整行抽取面**，即 `e2bFields` + `e2bFacts` + `e2bClis` 三者长度之和——与 `tools/check-sandbox-e2b-field-parity.mjs` 判定"该行有无抽取面"用的是同一个数，因此可被重算。要额外给出更窄的量（例如只数 `e2bFields`）必须写出来（`其中 M 个字段`）：同一个写法不许承载两个含义。本仓曾在此处有 **4 行**把 `e2bFields` 单独当作 `项`，与其余 23 行口径不同，而**没有任何门禁看得见**——这正是 `document-join` 规则族现在逐行核验这一对数字的理由。

### 2.1 Sandbox 生命周期

| # | E2B 能力 | 本仓对应 | 状态 | 证据 |
| --- | --- | --- | --- | --- |
| 1 | `Sandbox.create()`（template / `envs` / `metadata` / `timeoutMs` / `network` 参数） | `SandboxSessionLifecyclePort::create_sandbox_session`（`port.rs:10`）+ 4 张 PG 表 | 🟡 | 领域服务候选；无 Provider 实现、无入口。E2B 的 `metadata` 在本仓**无对应字段**。基准已取证 `specs/sandbox-e2b-capability-baseline.json` 第 1 行（25 项，其中 11 个字段，含 `GET /envs [getEnvVars]`） |
| 2 | `Sandbox.connect()`（暂停自动恢复；TTL 只延长不缩短） | 无 | ❌ | — |
| 3 | `setTimeout()` / `keepAlive`（运行中改 TTL） | 无 | ❌ | 本仓只有 **Lease** 过期时间（`repository.rs:57`），语义是生命周期控制权租约，不是沙箱 TTL，别混为一谈 |
| 4 | `getInfo()`（`templateId`/`name`/`metadata`/`startedAt`/`endAt`） | 无 | ❌ | `get_sandbox_session` 只返回领域聚合，无查询 API，无 metadata |
| 5 | `kill()` | `destroy_sandbox_session` → `Destroyed` 终态 | 🟡 | 领域候选；无入口 |
| 6 | `Sandbox.list()`（`state`/filter + paginator） | 无 | ❌ | — |
| 7 | Lifecycle events API（事件流） | `apis/async/sandbox-events.asyncapi.json` + `sandbox-event-catalog.json` 契约 | 🟡 | 仅契约，无 runtime exporter/worker |
| 8 | Lifecycle webhooks | 无 | ❌ | 基准已取证 `specs/sandbox-e2b-capability-baseline.json` 第 8 行（18 项） |
| 9 | Auto-resume on request | 无 | ❌ | 产品要求见 [PRD-runtime-execution-model.md](../../product/prd/PRD-runtime-execution-model.md) 第 9 节；无 `REQ-*`〔§3.4/1〕 |
| 10 | SSH access（WebSocket 代理） | 无 | ❌ | 基准已取证 `specs/sandbox-e2b-capability-baseline.json` 第 10 行（6 项） |
| 11 | Secured access / 访问令牌门控 | 无 | ❌ | 本仓有 `SandboxFencingToken`，对象是控制权竞争而非访问面，形态不同 |

### 2.2 持久化（Pause / Resume）

| # | E2B 能力 | 本仓对应 | 状态 | 证据 |
| --- | --- | --- | --- | --- |
| 12 | `pause()`（同时保存文件系统**与内存**） | `REQ-2026-0008`/`REQ-2026-0021` 门禁（draft） | ❌ | PRD 状态机含 `Pausing/Paused`，实现枚举**没有**；`SandboxProvider` trait 无 `pause` |
| 13 | Filesystem-only pause（`keepMemory: false`） | 无 | ❌ | — |
| 14 | `connect()` 恢复（热恢复） | 无 | ❌ | — |
| 15 | Reboot-on-resume（`resume-without-memory`） | 无 | ❌ | — |
| 16 | Paused 无限期保留、无 TTL、无自动删除 | 无 | ❌ | **形态相反**：`REQ-2026-0020` 定义的是**有界**热状态投影与终态保留窗口，不是无限期保留 |
| 17 | Auto-pause on timeout（`onTimeout: 'pause'`） | 无 | ❌ | 产品要求见 [PRD-runtime-execution-model.md](../../product/prd/PRD-runtime-execution-model.md) 第 9 节；无独立 `REQ-*`〔§3.4/1〕 |
| 18 | Pause 被拒语义（HTTP 503 `ServiceBusyError`，沙箱保持运行可重试） | `SandboxLifecycleError::LeaseUnavailable` / `LeaseLost` | 🟡 | 形态不同：本仓的拒绝对象是**生命周期控制权竞争**，不是快照拥塞；E2B 那套快照背压语义本仓无对应 |
| 19 | 暂停/恢复性能承诺（约 4 s/GiB RAM；恢复约 1 s） | 无 | ❌ | [TECH-performance-and-capacity.md](TECH-performance-and-capacity.md) 有恢复时延目标，但无参考硬件与测量 |

### 2.3 Snapshot 与 Fork

| # | E2B 能力 | 本仓对应 | 状态 | 证据 |
| --- | --- | --- | --- | --- |
| 20 | `createSnapshot()`（含内存与文件系统；原沙箱短暂暂停后继续，ID 不变） | 权威模型已落地（`REQ-2026-0031` `ready` + REVIEW-20261005 + `crates/sdkwork-intelligence-sandbox-snapshot-authority`） | 🟡 | 快照记录、生命周期封闭操作集与 KVM 证据门已钉入机器契约；仅有 Workspace Checkpoint 与 Firecracker Snapshot 的 Gate 0 候选（`REQ-2026-0021`、`REQ-2026-0008`） |
| 21 | `Sandbox.create(snapshotId)`（从快照派生沙箱） | 派生语义边界已落地（权威模型 `fork.rs`：来源不可变、派生体全新身份） | 🟡 | 产品要求见 [PRD-runtime-execution-model.md](../../product/prd/PRD-runtime-execution-model.md) 第 5 节；来源不可变、派生体全新身份与独立租户授权已入契约，实现未授权 |
| 22 | `listSnapshots()` / `deleteSnapshot()` | 生命周期封闭状态机已落地（创建/枚举/删除，删除不确定即隔离，`state.rs`） | 🟡 | `REQ-2026-0031` + `specs/sandbox-snapshot-fork.contract.json` 的 `lifecycleOperations`；实现未授权 |
| 23 | `fork`（一次调用在原地快照并派生 N 个沙箱） | Fork 派生语义已落地（`fork.rs`：来源不可变、N 派生有界、并行运行） | 🟡 | 产品要求见 [PRD-runtime-execution-model.md](../../product/prd/PRD-runtime-execution-model.md) 第 6 节；`ADR` 与实现仍无，一致性语义的机器边界已入契约 |
| 24 | Snapshot 与原沙箱并行运行、一个快照派生多个 | 并行运行与 N 派生规则已落地（`fork.rs` 常量与派生计划校验） | 🟡 | `REQ-2026-0031` + `specs/sandbox-snapshot-fork.contract.json`；实现未授权 |

### 2.4 Template

Template 是 E2B"快速创建 + 快速部署"的**唯一基础设施**：预构建镜像 + start command 常驻 + 构建缓存 + 层复用。本仓 2026-09-29 起有权威承载（`REQ-2026-0029` + 机器契约），2026-10-04 起 `ready` 且权威模型切片落地；Builder/Registry/缓存后端仍全部未授权。

| # | E2B 能力 | 本仓对应 | 状态 | 证据 |
| --- | --- | --- | --- | --- |
| 25 | 声明式 Template 定义（`Template().fromBaseImage()` / `fromTemplate()` / `copy()` / `setEnvs()` / `setStartCmd()`） | 权威模型已落地（`REQ-2026-0029` `ready` + REVIEW-20261004 + `crates/sdkwork-intelligence-sandbox-template-authority`） | 🟡 | 产品要求见 [PRD-runtime-execution-model.md](../../product/prd/PRD-runtime-execution-model.md) 第 4 节；发布不可变的定义/版本记录与 fail-closed 校验已带测试落地，Builder/构建面仍无 |
| 26 | `e2b template init` / `build` / `deploy` | 无 CLI | ❌ | `crates/sdkwork-sandbox-cli/src/main.rs:3` = `fn main() {}`。基准已取证 `specs/sandbox-e2b-capability-baseline.json` 第 26 行（38 项，其中 15 个字段：Templates REST 建 / 查 / 改 / 删 + 构建流水线与构建产物） |
| 27 | Start / Ready command（沙箱创建时长驻进程**已在运行**，首命令零等待） | 无 | ❌ | — |
| 28 | 构建缓存与层级复用（`fromTemplate()` 复用已缓存基础层） | 缓存语义权威已落地（`cache.rs`） | 🟡 | PRD 第 4 节要求 Hot/Warm/Cold + 淘汰策略；`REQ-2026-0029` 固定缓存语义边界（Hot/Warm/Cold、显式淘汰、精确 digest 层复用），实现与存储后端未授权 |
| 29 | Template tags / versioning / names | 权威模型已承载版本化命名记录（`SandboxTemplateVersion` tags/aliases） | 🟡 | 基准已取证 `specs/sandbox-e2b-capability-baseline.json` 第 29 行（35 项，其中 10 个字段：tags 端点 + `GET /templates/aliases/{alias} [getTemplatesAlias]`，alias 即版本化命名机制）；`REQ-2026-0029` 权威模型切片落地记录类型，Registry 解析面仍无 |
| 30 | Base image / 私有 registry 接入 | 无 | ❌ | 基准已取证 `specs/sandbox-e2b-capability-baseline.json` 第 30 行（30 项） |
| 31 | 构建限额（1 h / 8 vCPU / 8 GiB / 10 GiB / 20 并发） | 无 | ❌ | — |
| 32 | 以 Dockerfile 或构建脚本作为**构建输入** | 权威模型已承载（`SandboxTemplateBuildInput`，构建输入边界 fail-closed） | 🟡 | [PRD-runtime-execution-model.md](../../product/prd/PRD-runtime-execution-model.md) 第 4 节已写"构建输入允许使用 Dockerfile 或构建脚本"；`REQ-2026-0029` 承载并落地记录类型与校验，构建流水线仍无 |
| 33 | 以 Docker 作为运行时依赖或隔离边界 | 明确不做 | ⛔ | `PRD.md` 非目标原话："不把 Docker 作为运行时依赖或隔离边界；Docker 只允许作为 Template 的构建输入格式" |

### 2.5 Filesystem

| # | E2B 能力 | 本仓对应 | 状态 | 证据 |
| --- | --- | --- | --- | --- |
| 34 | `files.read()` 单文件读取 | 无 | ❌ | `REQ-2026-0007` 只有命令契约，无文件系统端口 |
| 35 | `files.write()` / `writeFiles()` 批量写入 | 无 | ❌ | — |
| 36 | `files.getInfo()` / stat / 存在性 | 无 | ❌ | — |
| 37 | 文件自定义 metadata（上传时 `X-Metadata-<key>` → xattr） | 无 | ❌ | 基准已取证 `specs/sandbox-e2b-capability-baseline.json` 第 37 行（22 项） |
| 38 | `files.watch()` / `WatchDir` 变更流 | 无 | ❌ | 基准已取证 `specs/sandbox-e2b-capability-baseline.json` 第 38 行（14 项） |
| 39 | upload / download（含目录、`X-Metadata-` 头） | 无 | ❌ | 基准已取证 `specs/sandbox-e2b-capability-baseline.json` 第 39 行（22 项） |
| 40 | `listDir` / `makeDir` / `move` / `remove` | 无 | ❌ | 基准已取证 `specs/sandbox-e2b-capability-baseline.json` 第 40 行（4 项） |

### 2.6 Volumes

| # | E2B 能力 | 本仓对应 | 状态 | 证据 |
| --- | --- | --- | --- | --- |
| 41 | Volume 创建 / 列举 / 检视 / 销毁（独立于沙箱生命周期的持久存储） | `REQ-2026-0013` Workspace Block Device（draft） | 🟡 | 形态不同：本仓的字节权威在 Drive / 批准的 Volume Authority，语义权威在 `sdkwork-agents`，Sandbox 不拥有 Volume |
| 42 | 创建沙箱时把 Volume 挂载到自定义路径 | `REQ-2026-0004` Agents Workspace Attachment（accepted） | 🟡 | 只有 Attachment 边界；无挂载参数面、无入口 |
| 43 | Volume 内读写 / 上传 / 下载 | 无 | ❌ | 基准已取证 `specs/sandbox-e2b-capability-baseline.json` 第 43 行（25 项） |
| 44 | Volume 间迁移（挂载两个 Volume + rsync） | 无 | ❌ | 基准已取证 `specs/sandbox-e2b-capability-baseline.json` 第 44 行（12 项） |

### 2.7 Commands 与 Process

| # | E2B 能力 | 本仓对应 | 状态 | 证据 |
| --- | --- | --- | --- | --- |
| 45 | `commands.run()`（`envs` / `cwd` / `user` / `timeoutMs`） | `apis/commands/sandbox-command-contract.json`（`implementationAuthorized: false`） | 🟡 | 仅契约：全仓无 `SandboxCommandExecutor`。契约的 `executionModes` 只有 `executable-argv`，`forbiddenExecutionModes` 显式禁止 `shell-string` |
| 46 | 流式 stdout/stderr（`onStdout`/`onStderr`） | 无 | ❌ | — |
| 47 | 后台进程（`background: true` + `commands.list` + `commands.kill`） | 无 | ❌ | — |
| 48 | stdin 输入 / `CloseStdin` | 无 | ❌ | 基准已取证 `specs/sandbox-e2b-capability-baseline.json` 第 48 行（3 项） |
| 49 | `SendSignal` / 进程 `Update` | 无 | ❌ | 基准已取证 `specs/sandbox-e2b-capability-baseline.json` 第 49 行（2 项） |

### 2.8 PTY

| # | E2B 能力 | 本仓对应 | 状态 | 证据 |
| --- | --- | --- | --- | --- |
| 50 | Interactive terminal（PTY） | `specs/sandbox-interactive-terminal-session.contract.json` | 🟡 | 仅契约，且 `materialization` 显式禁止物化：`ptyOrConptyAllowed: false`、`processSpawnAllowed: false`、`rustPortOrTypesAllowed: false`（`REQ-2026-0024`） |

### 2.9 Code Interpreter

| # | E2B 能力 | 本仓对应 | 状态 | 证据 |
| --- | --- | --- | --- | --- |
| 51 | `runCode()` / 代码上下文（`contexts`） | 无 | ❌ | 基准已取证 `specs/sandbox-e2b-capability-baseline.json` 第 51 行（11 项） |
| 52 | 多语言执行（python / js / ts / r / java / bash） | 无 | ❌ | 基准已取证 `specs/sandbox-e2b-capability-baseline.json` 第 52 行（23 项） |
| 53 | 图表与可视化预置库 | 无 | ❌ | 基准已取证 `specs/sandbox-e2b-capability-baseline.json` 第 53 行（21 项） |

### 2.10 Network

| # | E2B 能力 | 本仓对应 | 状态 | 证据 |
| --- | --- | --- | --- | --- |
| 54 | 出网开/关（`allowInternetAccess`，默认开启） | `REQ-2026-0014` 的 `DenyAll` 门禁（draft） | 🟡 | 契约方向**相反**：本仓默认拒绝，E2B 默认允许。仅契约，无 network runtime |
| 55 | allow / deny 列表（IP / CIDR / 域名 / 通配） | `specs/sandbox-firecracker-network-isolation.contract.json`（draft） | 🟡 | 仅契约 |
| 56 | per-host rules / header 注入（`network.rules`，public beta） | 无 | ❌ | 基准已取证 `specs/sandbox-e2b-capability-baseline.json` 第 56 行（33 项） |
| 57 | 运行中 `updateNetwork`（替换式，不合并） | 无 | ❌ | — |
| 58 | 端口暴露（public URL / `getHost`） | 无 | ❌ | 产品要求见 [PRD-sandbox-surfaces.md](../../product/prd/PRD-sandbox-surfaces.md) 第 8 节；无 `REQ-*`〔§3.4/2〕 |
| 59 | 限制公开访问（`allowPublicTraffic` / `maskRequestHost` / `httpsPorts`） | 无 | ❌ | 基准已取证 `specs/sandbox-e2b-capability-baseline.json` 第 59 行（12 项） |
| 60 | 自定义域名 | 无 | ❌ | 基准已取证 `specs/sandbox-e2b-capability-baseline.json` 第 60 行（6 项） |
| 61 | 出网代理隧道 / BYOP SOCKS5 | 无 | ❌ | 基准已取证 `specs/sandbox-e2b-capability-baseline.json` 第 61 行（31 项） |

### 2.11 Secrets 与 IAM

| # | E2B 能力 | 本仓对应 | 状态 | 证据 |
| --- | --- | --- | --- | --- |
| 62 | Secret 存储（create / update / delete / list / rotate；**无读值面**） | `REQ-2026-0025` value-free opaque grant（draft） | 🟡 | 仅契约，无 Secret Authority |
| 63 | 出网代理注入 Secret（值不进沙箱） | 无 | ❌ | 基准已取证 `specs/sandbox-e2b-capability-baseline.json` 第 63 行（10 项） |
| 64 | Workload identity（JWT-SVID 短期令牌） | 无 | ❌ | 基准已取证 `specs/sandbox-e2b-capability-baseline.json` 第 64 行（13 项） |

### 2.12 Metrics 与 Telemetry

| # | E2B 能力 | 本仓对应 | 状态 | 证据 |
| --- | --- | --- | --- | --- |
| 65 | `getMetrics()`（`cpuUsedPct` / `cpuCount` / `memUsed` / `memTotal` / `diskUsed` / `diskTotal`，5 s 采样） | `apis/async/sandbox-observability-catalog.json`（32 个指标契约） | 🟡 | 仅契约，无 runtime。[PRD-sandbox-surfaces.md](../../product/prd/PRD-sandbox-surfaces.md) 第 13 节的 13 个指标族已与本契约建立机器映射（`metrics.productFamilies`：6 控制面 / 7 运行面），命名后缀与 `catalogMetrics` 解析由 `tools/check-sandbox-requirement-traceability.mjs` 第 6 条规则族核验；运行面族尚无契约对应物，已按层登记缺口归属。基准已取证 `specs/sandbox-e2b-capability-baseline.json` 第 65 行（12 项，其中 6 个字段，含聚合端点 `GET /metrics [getMetrics]`） |
| 66 | Team 级 metrics | 无 | ❌ | 基准已取证 `specs/sandbox-e2b-capability-baseline.json` 第 66 行（3 项） |
| 67 | OTel telemetry export | 无 | ❌ | 基准已取证 `specs/sandbox-e2b-capability-baseline.json` 第 67 行（16 项） |

### 2.13 CLI

| # | E2B 能力 | 本仓对应 | 状态 | 证据 |
| --- | --- | --- | --- | --- |
| 68 | `e2b` CLI（auth / sandbox list·create·connect·fork·exec·shutdown / template init·build / snapshot / metrics） | `crates/sdkwork-sandbox-cli` | ❌ | `main.rs:3` = `fn main() {}`；零命令、零参数解析 |

### 2.14 SDK

| # | E2B 能力 | 本仓对应 | 状态 | 证据 |
| --- | --- | --- | --- | --- |
| 69 | 官方 JS/TS + Python SDK（同步/异步） | `sdks/` 目录 | ❌ | 只有 README，零生成产物；`apis/` 无权威 OpenAPI，`ROUTE_CRATE_COUNT: 0` |
| 70 | Code Interpreter SDK / Desktop SDK | 无 | ❌ | 基准已取证 `specs/sandbox-e2b-capability-baseline.json` 第 70 行（43 项） |
| 71 | 分页器与错误类型族（`ServiceBusyError` 等） | 无 | ❌ | — |
| 72 | 多语言同语义 SDK 的生成链 | `PRD.md` 目标已写 | ❌ | `PRD.md` 目标列出"Rust、TypeScript、Python 三语言同语义 SDK 消费面，由权威契约生成，不手写方言"；但 `apis/` 无权威 OpenAPI，`sdks/` 零生成产物 |

### 2.15 MCP Gateway

| # | E2B 能力 | 本仓对应 | 状态 | 证据 |
| --- | --- | --- | --- | --- |
| 73 | MCP Gateway（200+ servers / custom templates / custom servers） | 仅 Transport 级 | ❌ | [PRD-capabilities.md](../../product/prd/PRD-capabilities.md) 第 5 节只有传输级描述；无独立 `REQ-*`〔§3.4/3〕 |

### 2.16 平台与部署

| # | E2B 能力 | 本仓对应 | 状态 | 证据 |
| --- | --- | --- | --- | --- |
| 74 | BYOC（AWS / GCP，托管部署） | 无 | ❌ | `deployments/` 有 8 个 profile 配置，`sandbox.cloud-data-residency.contract.json` 为 draft，无部署产物 |
| 75 | 多区域（EU cluster） | `REQ-2026-0026` region tuple（draft） | 🟡 | 仅契约：`regionCode` / `providerRegion` / `storageRegion` / `availabilityZone` |
| 76 | 计划与限额（并发沙箱、vCPU、内存、磁盘、连续运行时长） | `REQ-2026-0015` / `0016` / `0018`（draft） | 🟡 | 仅契约，无 quota runtime。资源形态的**注册表级候选承载**已落：`SandboxInstanceProfile`（standard / memory_optimized / compute_optimized）+ vCPU/内存/磁盘信封（`service/src/instance.rs`，DB CHECK 同界）与内部实例 CRUD 面可表达 E2B 的 `cpuCount`/`memoryMB` 维度，但背后无运行时强制，quota 执行仍由 draft `REQ-*` 门禁 |
| 77 | 合规（SOC 2 Type II、静态加密、DPA） | `REQ-2026-0006` 分配元数据加密有**候选实现 + 测试** | 🟡 | 加密机制存在（`repository-sqlx/src/encryption.rs`），但平台合规证据本仓不拥有 |

### 2.17 Agent 框架集成

| # | E2B 能力 | 本仓对应 | 状态 | 证据 |
| --- | --- | --- | --- | --- |
| 78 | 第三方 Agent 框架官方适配（25+：Claude Code / Codex / CrewAI / Mastra / …） | 定位差异 | ⛔ | `PRD.md` 非目标原话："不负责 Prompt、Model、Agent 推理、对话语义、Agent Provider SDK 或 Provider 特有 Agent 行为"、"不替代 `sdkwork-kernel` 的工具编排或 MCP 协议语义"。依赖方向固定为 `sdkwork-agents -> sdkwork-kernel -> sdkwork-sandbox`，本仓不直连框架 |

## 3. 测试覆盖矩阵

### 3.1 已实现面的覆盖（本仓全部真实实现）

本表是**逐用例**的：工作区里每一个 `#[test]` / `#[tokio::test]` 都必须在表中出现且只出现一次。这不是声明而是断言——`tools/check-sandbox-e2b-parity-matrix.mjs` 的第 9 条规则族自己遍历 `crates/**/*.rs` 把测试点出来，再与本表做**双向记账**：本表引用的实现路径必须存在（带 `:line` 时该行必须在文件内）、引用的用例必须由所引测试文件声明、而工作区声明的每个测试都必须被本表认领恰好一次。

**这张表此前是不完整的，这正是第 9 条规则族的由来。** 它声称自己是"本仓全部真实实现"，实际只覆盖了 3 个 crate 的 48 个可运行用例（外加把 `…-repository-sqlx` 唯一的 `#[ignore]` 集成用例记在已覆盖侧，凑成 49），而工作区有 10 个文件、68 个用例：两个仓储 crate（`…-repository-memory` 5 个、`…-repository-sqlx` 除该 `#[ignore]` 外的 14 个，共 19 个用例）**根本没出现在表里**。也就是说整份审计里最让人安心的一张表，恰好是没有任何东西核过的一张。补齐的过程还顺手暴露了一个抽取口径缺陷：`#[tokio::test(flavor = "multi_thread", worker_threads = 4)]` 带参数，而只认 `#[tokio::test]` 的正则会**静默丢掉它**——第一版门禁数出 67 个测试，工作区实际是 68 个。这和"operationId 抽取漏了点号 ⇒ 一度报出 36 个未覆盖、真值 19"是同一类缺陷：**任何覆盖率结论，必须先对抽取规则做正反例自检再报数。**

| 实现面 | 实现点 | 测试文件 | 用例 |
| --- | --- | --- | --- |
| Provider descriptor 能力与隔离等级的 fail-closed 协商 | `crates/sdkwork-sandbox-provider-spi/src/provider.rs:12` | `crates/sdkwork-sandbox-provider-spi/src/provider.rs` | `sandbox_provider_descriptor_fails_closed_on_capability_and_assurance` |
| 隔离强度全序（安全梯子）锁定 | `crates/sdkwork-sandbox-provider-spi/src/capability.rs:14` | `crates/sdkwork-sandbox-provider-spi/src/capability.rs` | `isolation_assurance_declaration_order_is_the_security_ladder` |
| Readiness 必须要求 Workspace Attachment 且 Policy 生效 | `crates/sdkwork-sandbox-provider-spi/src/provider.rs:101` | `crates/sdkwork-sandbox-provider-spi/src/provider.rs` | `sandbox_provider_readiness_requires_workspace_attachment_and_policy_enforcement` |
| Tenant 标识拒绝 path-like 取值 | `crates/sdkwork-sandbox-provider-spi/src/identity.rs:43` | `crates/sdkwork-sandbox-provider-spi/src/identity.rs` | `rejects_path_like_tenant_identifiers`、`rejects_empty_and_over_bound_opaque_identifiers` |
| Provider Allocation 引用与密钥材料的 Debug 脱敏 | `crates/sdkwork-sandbox-provider-spi/src/identity.rs:110` | `crates/sdkwork-sandbox-provider-spi/src/identity.rs` | `sandbox_provider_reference_debug_output_is_redacted` |
| Fencing Token 拒绝 0 与有符号上溢 | `crates/sdkwork-sandbox-provider-spi/src/identity.rs:88` | `crates/sdkwork-sandbox-provider-spi/src/identity.rs` | `sandbox_fencing_token_rejects_zero_and_signed_maximum_overflow` |
| 会话状态机、恢复重放与版本上界 | `crates/sdkwork-intelligence-sandbox-service/src/model.rs` | `crates/sdkwork-intelligence-sandbox-service/src/model.rs` | `sandbox_session_state_transition_matrix_matches_the_documented_state_machine`、`sandbox_session_transition_away_from_failed_clears_last_failure`、`sandbox_session_replay_distinguishes_matching_conflicting_and_missing_operations`、`sandbox_session_version_fails_closed_at_the_persistence_maximum`、`sandbox_session_operations_to_persist_tracks_the_unpersisted_tail_and_last_entry`、`sandbox_session_crash_recovery_repersists_only_the_resolved_in_progress_entry`、`sandbox_session_retention_bound_never_blocks_the_terminal_destroy` |
| 快照校验、受保护分配引用与租约上界 | `crates/sdkwork-intelligence-sandbox-service/src/repository.rs` | `crates/sdkwork-intelligence-sandbox-service/src/repository.rs` | `sandbox_snapshot_validation_accepts_the_persisted_state_matrix`、`sandbox_snapshot_validation_rejects_invalid_cross_field_combinations`、`sandbox_snapshot_restore_rejects_invalid_state_before_decryption`、`sandbox_snapshot_rejects_versions_above_the_persistence_maximum`、`sandbox_protected_allocation_reference_enforces_storage_bounds`、`sandbox_session_lease_rejects_non_positive_expiry` |
| API Assembly drain 就绪门 | `crates/sdkwork-api-sandbox-assembly/src/readiness.rs` | `crates/sdkwork-api-sandbox-assembly/src/readiness.rs` | `sandbox_drain_gate_readiness_fails_only_after_drain_begins` |
| Lifecycle 幂等 / Lease / Fencing / Readiness 端到端行为 | `crates/sdkwork-intelligence-sandbox-service/src/service.rs` | `crates/sdkwork-intelligence-sandbox-service/src/tests.rs` | `sandbox_create_rejects_sandbox_session_id_reuse_across_operations`、`sandbox_create_recovers_when_a_concurrent_identical_create_commits_first`、`sandbox_workspace_context_is_preserved_across_provider_attachment_requests`、`sandbox_lifecycle_commands_are_idempotent_without_duplicate_provider_effects`、`sandbox_stop_provider_failure_records_failed_operation_and_keeps_binding`、`sandbox_destroy_provider_failure_records_cleanup_failure_and_keeps_binding`、`sandbox_provider_selection_fails_closed_for_capability_assurance_and_health`、`sandbox_readiness_gate_cleans_binding_and_records_failed_operation`、`sandbox_retry_start_releases_failed_binding_before_allocating_again`、`sandbox_start_persists_recoverable_binding_intent_before_provider_allocation`、`sandbox_reconciler_recovers_after_allocation_persistence_failure`、`sandbox_tenant_scope_and_invalid_transitions_are_enforced`、`sandbox_reconciler_recovers_transient_sessions_with_bounded_pagination`、`sandbox_reconciler_omits_a_cursor_when_the_final_page_is_exactly_full`、`sandbox_reconciler_rejects_invalid_page_sizes_before_repository_access`、`sandbox_reconciler_skips_an_actively_leased_session`、`sandbox_reconciler_preserves_provider_failure_when_sandbox_lease_release_fails`、`sandbox_reconciler_reloads_authoritative_session_after_acquiring_the_sandbox_lease`、`successful_sandbox_lifecycle_maps_sandbox_lease_release_failure_to_lease_lost`、`sandbox_provider_call_maps_sandbox_lease_renewal_failure_to_lease_lost`、`sandbox_persistence_maps_sandbox_lease_conflict_to_lease_lost`、`sandbox_provider_timeout_is_bounded_and_persisted_as_a_typed_failure`、`sandbox_lifecycle_service_rejects_invalid_operation_policy_and_duplicate_providers`、`sandbox_allocation_protection_metadata_rejects_unsafe_key_identity`、`sandbox_lifecycle_guard_matrix_matches_the_documented_operation_contract`、`sandbox_lifecycle_replay_reports_an_in_progress_sandbox_operation`、`sandbox_stop_fails_closed_when_a_running_sandbox_session_has_no_runtime_binding`、`sandbox_lifecycle_create_start_benchmark`、`sandbox_reconciler_degrades_an_unregistered_provider_session_instead_of_aborting_the_page`、`sandbox_reconciler_reports_an_unreadable_session_and_keeps_the_page_converging`、`sandbox_provider_selection_renews_the_lease_before_every_health_probe`、`sandbox_replaying_a_succeeded_operation_after_later_operations_returns_the_current_session`、`validate_sandbox_session_persisted_invariants_rejects_a_ledger_that_replays_to_another_state`、`sandbox_reconciler_reports_a_vanished_session_as_vanished_not_lease_unavailable`、`sandbox_reconciler_reports_a_session_vanished_before_lease_acquisition_as_vanished`、`sandbox_reconciler_fails_closed_when_the_page_list_is_unavailable`、`sandbox_reconciler_fails_closed_when_a_session_load_is_unavailable` |
| Session Repository 内存实现：tenant 隔离、CAS、租约竞争与接管 | `crates/sdkwork-intelligence-sandbox-repository-memory/src/lib.rs` | `crates/sdkwork-intelligence-sandbox-repository-memory/src/lib.rs` | `isolates_sandbox_sessions_by_tenant_and_indexes_sandbox_create_operations`、`rejects_stale_sandbox_session_compare_and_swap`、`rejects_invalid_sandbox_reconciliation_page_sizes`、`sandbox_session_insert_conflicts_are_scoped_by_tenant`、`enforces_sandbox_lease_competition_takeover_and_stale_token_rejection` |
| SQLx 编解码：状态 / 能力 / 操作族的规范化往返与未知值拒绝 | `crates/sdkwork-intelligence-sandbox-repository-sqlx/src/codec.rs` | `crates/sdkwork-intelligence-sandbox-repository-sqlx/src/codec.rs` | `sandbox_capability_codec_is_canonical_and_rejects_duplicates`、`sandbox_state_codec_round_trips_every_state_and_rejects_unknown_values`、`sandbox_operation_kind_codec_round_trips_every_kind_and_rejects_unknown_values`、`sandbox_operation_outcome_codec_round_trips_every_outcome_and_rejects_mismatches`、`sandbox_session_failure_and_isolation_assurance_codecs_reject_unknown_values`、`sandbox_runtime_kind_codec_round_trips_every_kind_and_rejects_unknown_values` |
| SQLx 加密的 Provider 恢复元数据：上下文绑定、密钥身份与材料上界 | `crates/sdkwork-intelligence-sandbox-repository-sqlx/src/encryption.rs` | `crates/sdkwork-intelligence-sandbox-repository-sqlx/src/encryption.rs` | `sandbox_allocation_reference_is_encrypted_redacted_and_context_bound`、`sandbox_allocation_restore_rejects_wrong_key_identity`、`sandbox_allocation_key_debug_output_redacts_key_material`、`sandbox_allocation_key_rejects_unsafe_key_identity_and_invalid_material_bounds` |
| SQLx 有界重加密的分页版本漂移拒绝 | `crates/sdkwork-intelligence-sandbox-repository-sqlx/src/reencryption.rs` | `crates/sdkwork-intelligence-sandbox-repository-sqlx/src/reencryption.rs` | `sandbox_reencryption_target_rejects_page_version_drift` |
| SQLx 错误映射：唯一约束、完整性与瞬时码、连接失败的分类 | `crates/sdkwork-intelligence-sandbox-repository-sqlx/src/repository.rs` | `crates/sdkwork-intelligence-sandbox-repository-sqlx/src/repository.rs` | `sandbox_sqlx_error_mapping_classifies_unique_violations_by_constraint`、`sandbox_sqlx_error_mapping_classifies_integrity_and_transient_codes`、`sandbox_sqlx_error_mapping_maps_connection_failures_to_unavailable` |
| SQLx 持久化生命周期（需外部 PostgreSQL） | `crates/sdkwork-intelligence-sandbox-repository-sqlx/tests/postgres_repository.rs` | `crates/sdkwork-intelligence-sandbox-repository-sqlx/tests/postgres_repository.rs` | `sandbox_postgres_destructive_test_requires_matching_non_echoing_database_urls`、`sandbox_postgres_repository_enforces_durable_lifecycle_contract`、`sandbox_postgres_repository_persists_lifecycle_operation_deltas` |
| Local Fake Host Boundary：类型化参数、路径逃逸、环境上界 | `crates/sdkwork-sandbox-provider-local/src/fake_host_boundary/mod.rs` | `crates/sdkwork-sandbox-provider-local/src/fake_host_boundary/tests.rs` | `sandbox_fake_host_boundary_preserves_typed_arguments_without_shell_parsing`、`sandbox_fake_host_boundary_rejects_path_escape_and_windows_path_hazards`、`sandbox_fake_host_boundary_denies_command_strings_and_ambient_credentials`、`sandbox_fake_host_boundary_enforces_argument_and_environment_bounds`、`sandbox_fake_host_boundary_enforces_environment_entry_bound` |
| Local Host Boundary 生产纯数据规则（2026-09-24 授权切片） | `crates/sdkwork-sandbox-provider-local/src/host_boundary/mod.rs` | `crates/sdkwork-sandbox-provider-local/src/host_boundary/tests.rs` | `accepts_a_well_formed_sandbox_command_request`、`rejects_an_executable_that_is_not_a_bare_name`、`rejects_an_executable_outside_the_allowlist`、`rejects_argument_overruns_and_forbidden_bytes`、`rejects_working_directory_escapes_and_windows_hazards`、`rejects_environment_entries_that_break_the_boundary`、`rejects_environment_count_overruns`、`displays_every_error_variant_without_panicking`、`accepts_the_workspace_root_token_as_a_working_directory` |
| Local Command Admission 准入门（2026-09-24 授权切片） | `crates/sdkwork-sandbox-provider-local/src/command_admission.rs` | `crates/sdkwork-sandbox-provider-local/src/command_admission_tests.rs` | `admits_a_request_whose_declared_fingerprint_matches`、`rejects_a_request_whose_declared_fingerprint_was_tampered_with`、`rejects_a_request_over_the_contract_limits_before_the_boundary`、`rejects_a_request_the_host_boundary_denies` |
| Local Command Executor 执行器（2026-09-24 授权切片） | `crates/sdkwork-sandbox-provider-local/src/command_executor.rs` | `crates/sdkwork-sandbox-provider-local/src/command_executor_tests.rs` | `admitted_commands_reach_the_runner_and_map_the_outcome`、`boundary_denials_fail_before_the_runner_is_consulted`、`runner_failures_map_to_the_typed_execution_error`、`a_zero_fencing_token_is_a_malformed_request`、`a_fenced_cancel_reaches_the_live_execution_and_a_stale_token_is_refused`、`a_same_fingerprint_live_replay_is_operation_in_progress`、`a_moved_fingerprint_under_a_live_operation_id_is_an_idempotency_conflict`、`the_same_operation_id_under_another_tenant_never_conflicts`、`the_node_output_budget_refuses_admissions_beyond_the_declared_caps`、`the_per_tenant_budget_partitions_shares_so_one_tenant_cannot_starve_another` |
| Local 真实进程执行切片（2026-09-24 授权切片） | `crates/sdkwork-sandbox-provider-local/src/process_runner.rs` | `crates/sdkwork-sandbox-provider-local/src/process_runner.rs` | `runner_executes_a_real_child_and_captures_bounded_output`、`runner_enforces_the_hard_timeout_and_reports_no_exit_code`、`runner_rejects_a_resolution_escape` |
| Command Execution 端口与规范指纹（2026-09-24 授权切片） | `crates/sdkwork-sandbox-provider-spi/src/command.rs` | `crates/sdkwork-sandbox-provider-spi/src/command.rs` | `fingerprint_is_deterministic_for_identical_requests`、`fingerprint_moves_when_any_covered_field_moves`、`limits_validation_enforces_the_contract_maxima`、`cancellation_fingerprint_is_deterministic_and_field_sensitive` |
| 沙箱实例注册表：归属隔离、名称唯一、终态守卫与 keyset cursor 分页（2026-09-24 切片） | `crates/sdkwork-intelligence-sandbox-service/src/instance_service.rs` | `crates/sdkwork-intelligence-sandbox-service/src/instance_service.rs` | `create_starts_requested_and_lists_under_its_owner`、`create_rejects_a_duplicate_name_for_the_same_owner`、`create_rejects_a_resource_shape_outside_the_selected_profile`、`update_advances_the_version_and_persists_the_change`、`update_rejects_a_transition_out_of_a_terminal_state`、`delete_refuses_a_live_instance_and_accepts_a_suspended_one`、`retrieve_hides_another_tenants_instance`、`list_rejects_an_out_of_range_page_size`、`list_pages_by_keyset_cursor_until_enumeration_ends`、`list_cursor_pages_across_same_second_fraction_boundaries_without_loss`、`cursor_rejects_a_timestamp_outside_the_stored_shape` |
| 存储时间戳语法：`Z` 形状、至多六位小数与日历语义（`2026-99-99` 类取值在边界拒绝而非落到数据库 CAST，2026-09-27 切片） | `crates/sdkwork-intelligence-sandbox-service/src/instance.rs` | `crates/sdkwork-intelligence-sandbox-service/src/instance.rs` | `second_and_fraction_shapes_within_six_digits_are_accepted`、`calendar_semantics_are_rejected_at_the_boundary`、`offset_lowercase_and_overlong_fraction_forms_are_rejected`、`the_accepted_matrix_is_the_engine_assurance_ladder`、`requesting_a_stronger_boundary_than_the_engine_provides_is_rejected`、`the_shipped_engines_are_accepted_at_their_own_boundary` |
| 实例列表 keyset 投影的微秒精度：`to_char` 六位小数锁定，同秒翻页不漏行（2026-09-27 切片） | `crates/sdkwork-intelligence-sandbox-repository-sqlx/src/instance.rs` | `crates/sdkwork-intelligence-sandbox-repository-sqlx/src/instance.rs` | `listing_projection_re_emits_every_timestamp_with_microsecond_fraction` |
| 运行时能力与隔离等级词汇表：`as_str` / `parse` 往返与未知值拒绝（2026-09-24 切片） | `crates/sdkwork-sandbox-provider-spi/src/capability.rs:22` | `crates/sdkwork-sandbox-provider-spi/src/capability.rs` | `capability_and_assurance_vocabularies_round_trip_and_reject_unknown_values`、`runtime_kind_vocabulary_round_trips_and_rejects_unknown_values`、`runtime_kinds_map_onto_their_isolation_boundary` |
| Sandbox Internal API 路由清单：ingress-token 门禁、锁定前缀与 operationId 语法（2026-09-24 切片） | `crates/sdkwork-routes-sandbox-internal-api/src/http_route_manifest.rs` | `crates/sdkwork-routes-sandbox-internal-api/src/http_route_manifest.rs` | `every_declared_route_is_ingress_token_gated`、`every_route_is_mounted_under_the_locked_internal_prefix`、`operation_ids_are_globally_unique_and_do_not_repeat_the_tag` |
| Sandbox Internal API 请求体与查询体：cursor 解码、page_size 拒绝式上界、状态词汇与 expiry 三态（2026-09-24 切片） | `crates/sdkwork-routes-sandbox-internal-api/src/payloads.rs` | `crates/sdkwork-routes-sandbox-internal-api/src/payloads.rs` | `list_query_defaults_page_size_and_absent_filters`、`list_query_rejects_an_out_of_range_page_size_instead_of_clamping`、`list_query_cursor_round_trips_and_rejects_forgeries`、`list_query_rejects_an_unknown_state_and_an_invalid_owner`、`list_query_rejects_forbidden_pagination_aliases`、`list_query_accepts_its_declared_parameters`、`update_body_distinguishes_absent_null_and_timestamp_expiry`、`create_body_rejects_unknown_capability_vocabulary_and_duplicates` |
| Command Conformance 矩阵套件：场景目录镜像与状态判别（2026-09-27 切片） | `crates/sdkwork-sandbox-provider-spi/src/command_conformance.rs` | `crates/sdkwork-sandbox-provider-spi/src/command_conformance.rs` | `scenario_catalog_mirrors_the_contract_declaration_order`、`failed_status_is_distinct_from_enforced_and_pending` |
| Local Executor 共享 Conformance 端到端：20 场景经真实进程驱动、状态钉面（2026-09-27 切片） | `crates/sdkwork-sandbox-provider-local/src/command_conformance_tests.rs` | `crates/sdkwork-sandbox-provider-local/src/command_conformance_tests.rs` | `local_executor_holds_the_shared_command_conformance_matrix` |
| Windows Job containment：三代树（cmd→cmd→ping）整树硬超时击杀、日志冻结验证（2026-09-27 切片） | `crates/sdkwork-sandbox-provider-local/src/process_runner.rs` | `crates/sdkwork-sandbox-provider-local/src/process_runner.rs` | `runner_job_kills_a_three_generation_tree_at_the_hard_timeout` |
| Firecracker Artifact 精确 Tuple 校验：Role/Digest/Release 一致与跨架构拒绝（2026-09-29 切片） | `crates/sdkwork-sandbox-provider-firecracker/src/artifact.rs` | `crates/sdkwork-sandbox-provider-firecracker/src/artifact.rs` | `complete_tuple_manifest_validates`、`missing_required_role_fails_closed`、`firecracker_jailer_release_mismatch_fails_closed`、`tuple_digest_mismatch_fails_closed`、`unsupported_and_cross_architecture_tuples_fail_closed`、`malformed_digests_fail_closed`、`supported_architecture_vocabulary_is_the_gate_contract_vocabulary` |
| Firecracker Guest Boundary 纯数据规则：裸名允许表、逻辑相对路径与默认拒绝环境（2026-09-29 切片） | `crates/sdkwork-sandbox-provider-firecracker/src/guest_boundary.rs` | `crates/sdkwork-sandbox-provider-firecracker/src/guest_boundary.rs` | `admits_an_allowlisted_bare_name_with_a_logical_directory`、`rejects_shell_strings_and_unallowlisted_executables`、`rejects_traversal_and_absolute_working_directories`、`denies_the_environment_by_default_and_protects_guest_owned_names` |
| Firecracker Fencing Store：单调拒绝、原子持久化、重启恢复与损坏 fail-closed（2026-09-29 切片） | `crates/sdkwork-sandbox-provider-firecracker/src/fencing.rs` | `crates/sdkwork-sandbox-provider-firecracker/src/fencing.rs` | `fencing_rejects_unset_and_stale_tokens_before_recording`、`file_store_survives_a_node_process_restart`、`file_store_fails_closed_on_a_corrupt_record`、`racing_writers_cannot_lose_the_higher_token` |
| Firecracker 命令执行器注册表与输出硬界（2026-09-29 切片） | `crates/sdkwork-sandbox-provider-firecracker/src/command_executor.rs` | `crates/sdkwork-sandbox-provider-firecracker/src/command_executor.rs` | `registry_refuses_a_stale_token_cancellation_against_a_newer_execution`、`output_bounds_truncate_and_flag` |
| Firecracker Preflight fail-closed：平台核心 Unavailable、策略缺位 Degraded、Manifest 核心失败（2026-09-29 切片） | `crates/sdkwork-sandbox-provider-firecracker/src/preflight.rs` | `crates/sdkwork-sandbox-provider-firecracker/src/preflight.rs` | `complete_facts_report_ready`、`a_windows_dev_host_reports_unavailable_with_every_core_reason`、`missing_policy_integrations_degrade_without_touching_the_core`、`an_invalid_manifest_is_a_core_failure` |
| Firecracker Lifecycle：MicroVm Descriptor 证据派生、先 Fencing 后副作用、Readiness 逐字段挣取、幂等 Destroy 与 Quarantine（2026-09-29 切片） | `crates/sdkwork-sandbox-provider-firecracker/src/lifecycle.rs` | `crates/sdkwork-sandbox-provider-firecracker/src/lifecycle_tests.rs` | `descriptor_is_microvm_assurance_and_claims_no_capability_without_evidence`、`descriptor_claims_exactly_the_supplied_evidence_capabilities`、`health_reports_unavailable_on_a_host_without_kvm_facts`、`start_sequence_earns_full_readiness_and_records_the_boot`、`start_refuses_to_claim_readiness_when_the_broker_cannot_verify_enforcement`、`stale_fencing_is_rejected_before_any_allocation_side_effect`、`duplicate_allocation_for_one_binding_conflicts`、`start_requires_a_prior_allocation`、`stop_upgrades_shutdown_to_termination_and_is_idempotent`、`destroy_is_idempotent_and_cleans_the_binding`、`cleanup_failure_quarantines_the_binding_until_a_later_cleanup_succeeds`、`fencing_survives_a_node_restart_through_the_durable_store`、`concurrent_start_of_one_binding_conflicts_instead_of_double_booting` |
| Firecracker Executor 共享 Conformance 端到端：20 场景经 Guest Channel 接缝驱动、状态钉面（2026-09-29 切片） | `crates/sdkwork-sandbox-provider-firecracker/src/command_conformance_tests.rs` | `crates/sdkwork-sandbox-provider-firecracker/src/command_conformance_tests.rs` | `firecracker_executor_holds_the_shared_command_conformance_matrix` |
| Runtime Pool 契约界常量与 fencing 上限（2026-10-04 控制面切片） | `crates/sdkwork-intelligence-sandbox-pool-control/src/bounds.rs` | `crates/sdkwork-intelligence-sandbox-pool-control/src/bounds.rs` | `bounds_restate_the_contract_ceilings` |
| Runtime Pool 单调 fencing token：不回绕、负值与非数字拒绝（2026-10-04 控制面切片） | `crates/sdkwork-intelligence-sandbox-pool-control/src/fencing.rs` | `crates/sdkwork-intelligence-sandbox-pool-control/src/fencing.rs` | `tokens_are_monotonic_and_never_wrap`、`negative_tokens_are_rejected`、`parse_rejects_non_numeric_text` |
| Runtime Pool 类型化 opaque id：空、超界与定位符形状拒绝（2026-10-04 控制面切片） | `crates/sdkwork-intelligence-sandbox-pool-control/src/identity.rs` | `crates/sdkwork-intelligence-sandbox-pool-control/src/identity.rs` | `ids_reject_empty_oversized_and_locator_shapes` |
| Runtime Pool 状态机：封闭转移表与未知态拒绝（2026-10-04 控制面切片） | `crates/sdkwork-intelligence-sandbox-pool-control/src/state.rs` | `crates/sdkwork-intelligence-sandbox-pool-control/src/state.rs` | `slot_state_names_round_trip_and_reject_unknowns`、`claim_state_names_round_trip_and_reject_unknowns`、`slot_transitions_are_exactly_the_contracted_closed_set`、`claim_transitions_are_exactly_the_contracted_closed_set` |
| Runtime Pool Slot 记录：类别/保障词汇往返、tenant-neutral 构造、负容量拒绝（2026-10-04 控制面切片） | `crates/sdkwork-intelligence-sandbox-pool-control/src/slot.rs` | `crates/sdkwork-intelligence-sandbox-pool-control/src/slot.rs` | `class_and_assurance_names_round_trip_and_reject_unknowns`、`fresh_slots_start_tenant_neutral_in_preparing`、`negative_capacity_revisions_are_rejected` |
| Runtime Pool Claim 请求：指纹形状与 TTL 上界（2026-10-04 控制面切片） | `crates/sdkwork-intelligence-sandbox-pool-control/src/claim.rs` | `crates/sdkwork-intelligence-sandbox-pool-control/src/claim.rs` | `fingerprints_must_be_lowercase_hex_sha256`、`claim_requests_reject_missing_or_oversized_ttl` |
| Runtime Pool 有界注册表端到端：fenced 幂等 claim、固定顺序强制、TTL 隔离、租户公平、容量界（2026-10-04 控制面切片） | `crates/sdkwork-intelligence-sandbox-pool-control/src/registry.rs` | `crates/sdkwork-intelligence-sandbox-pool-control/src/tests.rs` | `prepare_then_ready_requires_fresh_tenant_neutral_evidence`、`warm_slots_stay_behind_the_kvm_evidence_gate`、`claim_binds_one_fenced_owner_and_bumps_the_persisted_highest_token`、`claim_requires_the_confirmed_ordering_inputs`、`same_operation_same_fingerprint_replays_the_same_claim`、`same_operation_different_fingerprint_conflicts`、`stale_fencing_is_rejected_before_any_mutation`、`one_active_claim_per_slot_and_per_runtime_binding`、`claim_ttl_is_bounded_and_the_attempt_budget_closes_retries`、`release_is_idempotent_and_completion_requires_fresh_cleanup_evidence`、`quarantine_keeps_capacity_consumed_and_only_lets_the_slot_retire`、`expired_claims_are_quarantined_not_returned_to_ready`、`reconciliation_is_bounded_and_tenant_fair`、`target_reconciliation_is_bounded_and_excludes_quarantined_capacity`、`the_registry_fails_closed_at_the_candidate_bound` |
| App API Assembly manifest 双面一致性：app+composed 清单、权限清单、auth 校验（2026-10-04 console-face 切片） | `crates/sdkwork-api-sandbox-assembly/src/bootstrap.rs` | `crates/sdkwork-api-sandbox-assembly/src/bootstrap.rs` | `app_api_authority_document_locksteps_with_the_route_manifest`、`app_api_manifest_openapi_and_permission_inventories_match`、`combined_manifest_openapi_and_permission_inventories_match`、`composed_manifest_carries_both_surfaces_exactly_once`、`composed_manifest_passes_surface_auth_validation` |
| App API principal 解析：正数十进制 id（2026-10-04 console-face 切片） | `crates/sdkwork-api-sandbox-assembly/src/context.rs` | `crates/sdkwork-api-sandbox-assembly/src/context.rs` | `positive_id_keeps_only_positive_decimal_principals` |
| App API 路由清单：dual-token 门禁、锁定前缀、operationId、权限码联邦目录（2026-10-04 console-face 切片） | `crates/sdkwork-routes-sandbox-app-api/src/http_route_manifest.rs` | `crates/sdkwork-routes-sandbox-app-api/src/http_route_manifest.rs` | `every_declared_route_is_dual_token_gated_with_its_permission`、`every_route_is_mounted_under_the_locked_app_prefix`、`operation_ids_are_globally_unique_and_do_not_repeat_the_tag`、`permission_codes_match_the_federated_catalog` |
| App API 请求体：分页默认与过滤、越界拒绝、能力词汇、int64-as-string、expiry 三态（2026-10-04 console-face 切片） | `crates/sdkwork-routes-sandbox-app-api/src/payloads.rs` | `crates/sdkwork-routes-sandbox-app-api/src/payloads.rs` | `list_query_defaults_pagination_and_absent_filters`、`list_query_rejects_out_of_range_paging_instead_of_clamping`、`list_query_rejects_an_unknown_state`、`list_query_rejects_forbidden_pagination_and_scope_aliases`、`list_query_accepts_its_declared_parameters`、`update_body_distinguishes_absent_null_and_timestamp_expiry`、`create_body_rejects_unknown_capability_vocabulary_and_duplicates`、`instance_view_serializes_the_version_as_an_int64_string`、`runtime_kind_parses_every_engine_and_rejects_unknown_spellings` |
| 实例 offset 分页：owner/state 收窄、越界拒绝、精确总数窗口（2026-10-04 console-face 切片） | `crates/sdkwork-intelligence-sandbox-service/src/instance_service.rs` | `crates/sdkwork-intelligence-sandbox-service/src/instance_service.rs` | `offset_listing_narrows_to_one_owner_and_one_state`、`offset_listing_rejects_out_of_range_paging_instead_of_clamping`、`offset_listing_windows_the_scope_with_exact_totals` |
| Template 权威契约界常量（2026-10-04 权威模型切片） | `crates/sdkwork-intelligence-sandbox-template-authority/src/bounds.rs` | `crates/sdkwork-intelligence-sandbox-template-authority/src/bounds.rs` | `bounds_are_positive_and_finite` |
| Template 权威模型：发布不可变记录、fail-closed 校验、构建输入边界、缓存三层语义与制品分层（2026-10-04 权威模型切片） | `crates/sdkwork-intelligence-sandbox-template-authority/src/definition.rs` | `crates/sdkwork-intelligence-sandbox-template-authority/src/tests.rs` | `a_published_definition_is_complete_and_read_only`、`definition_validation_is_fail_closed_field_by_field`、`a_version_binds_tags_aliases_and_one_artifact_tuple`、`build_inputs_stay_build_inputs_and_reject_locators_and_key_material`、`cache_semantics_are_the_three_layer_authority`、`the_artifact_boundary_and_forbidden_surfaces_hold` |
| Workspace 事务契约界常量（2026-10-05 控制面切片） | `crates/sdkwork-intelligence-sandbox-transaction-control/src/bounds.rs` | `crates/sdkwork-intelligence-sandbox-transaction-control/src/bounds.rs` | `bounds_restate_the_contract_ceilings` |
| Workspace 事务补偿窗口：四个失败窗口的固定动作清单与阶段映射（2026-10-05 控制面切片） | `crates/sdkwork-intelligence-sandbox-transaction-control/src/compensation.rs` | `crates/sdkwork-intelligence-sandbox-transaction-control/src/compensation.rs` | `every_window_has_the_contract_action_list`、`windows_follow_the_completed_stage` |
| Workspace 事务编排序：21 阶段封闭序列与严格顺序账本（2026-10-05 控制面切片） | `crates/sdkwork-intelligence-sandbox-transaction-control/src/stage.rs` | `crates/sdkwork-intelligence-sandbox-transaction-control/src/stage.rs` | `stages_are_exactly_the_contract_order`、`the_ledger_enforces_strict_order_and_immutable_completion` |
| Workspace 事务控制面：fenced 幂等 begin、读写释放 durable 检查、Checkpoint CAS、隔离终态与有界注册表（2026-10-05 控制面切片） | `crates/sdkwork-intelligence-sandbox-transaction-control/src/registry.rs` | `crates/sdkwork-intelligence-sandbox-transaction-control/src/tests.rs` | `begin_is_fenced_idempotent_and_single_owner_per_binding`、`read_write_release_requires_durable_candidate_and_handoff`、`read_only_release_records_the_no_checkpoint_outcome`、`the_full_read_write_path_releases_and_frees_the_binding`、`checkpoint_promotion_is_a_non_destructive_agents_only_cas`、`compensation_windows_follow_the_completed_stage`、`quarantine_is_terminal_and_keeps_the_registry_consistent`、`a_ledger_never_infers_a_stage_from_a_later_one`、`a_transaction_identity_is_never_rebound_under_a_fresh_operation`、`compensation_freezes_the_ledger_until_a_terminal_outcome` |
| Snapshot 权威契约界常量（2026-10-05 权威模型切片） | `crates/sdkwork-intelligence-sandbox-snapshot-authority/src/bounds.rs` | `crates/sdkwork-intelligence-sandbox-snapshot-authority/src/bounds.rs` | `bounds_are_positive_and_finite` |
| Snapshot 权威模型：创建后不可变记录、封闭生命周期、Fork 派生语义、证据门与制品分层（2026-10-05 权威模型切片） | `crates/sdkwork-intelligence-sandbox-snapshot-authority/src/snapshot.rs` | `crates/sdkwork-intelligence-sandbox-snapshot-authority/src/tests.rs` | `a_created_snapshot_carries_every_contract_field_and_starts_creating`、`snapshot_validation_is_fail_closed`、`the_lifecycle_is_the_contracted_closed_set`、`fork_plans_are_bounded_and_require_a_derivable_source`、`fork_semantics_and_evidence_gates_hold` |
| Template Build 契约界常量（2026-10-05 权威模型切片） | `crates/sdkwork-intelligence-sandbox-build-authority/src/bounds.rs` | `crates/sdkwork-intelligence-sandbox-build-authority/src/bounds.rs` | `bounds_are_positive_and_finite` |
| Template Build 状态机：封闭五态、终态不可变与封闭转移表（2026-10-05 权威模型切片） | `crates/sdkwork-intelligence-sandbox-build-authority/src/state.rs` | `crates/sdkwork-intelligence-sandbox-build-authority/src/state.rs` | `state_names_round_trip_and_reject_unknowns`、`transitions_are_exactly_the_contracted_closed_set`、`terminal_states_are_exactly_the_contracted_three` |
| Template Build 权威模型：记录校验、结果绑定规则、证据门与制品分层（2026-10-05 权威模型切片） | `crates/sdkwork-intelligence-sandbox-build-authority/src/build.rs` | `crates/sdkwork-intelligence-sandbox-build-authority/src/tests.rs` | `records_reject_malformed_references_and_path_or_url_shapes`、`the_lifecycle_walks_requested_building_succeeded_with_one_bound_tuple`、`success_without_a_tuple_and_failure_with_one_are_both_refused`、`uncertain_outcomes_quarantine_and_bind_no_artifact`、`timestamps_may_never_move_backwards`、`the_evidence_and_layering_gates_match_the_contract` |
| Fast-Start Launch 契约界常量（2026-10-06 权威模型切片） | `crates/sdkwork-intelligence-sandbox-launch-authority/src/bounds.rs` | `crates/sdkwork-intelligence-sandbox-launch-authority/src/bounds.rs` | `bounds_are_positive_and_finite` |
| Fast-Start Launch 状态机：封闭四态、终态不可变与封闭转移表（2026-10-06 权威模型切片） | `crates/sdkwork-intelligence-sandbox-launch-authority/src/state.rs` | `crates/sdkwork-intelligence-sandbox-launch-authority/src/state.rs` | `state_names_round_trip_and_reject_unknowns`、`transitions_are_exactly_the_contracted_closed_set`、`terminal_states_are_exactly_the_contracted_three` |
| Fast-Start Launch 权威模型：记录校验、生命周期、绑定规则与五线分层（2026-10-06 权威模型切片） | `crates/sdkwork-intelligence-sandbox-launch-authority/src/launch.rs` | `crates/sdkwork-intelligence-sandbox-launch-authority/src/tests.rs` | `plans_reject_malformed_references_and_path_or_url_shapes`、`the_lifecycle_walks_planned_to_each_terminal_and_stops_there`、`timestamps_may_never_move_backwards`、`the_plan_references_never_copies_the_template_world`、`the_evidence_and_layering_gates_match_the_contract` |
| 快分配链跨 crate 组合证明：模板版本→构建绑元组→池槽就绪→fenced claim→启动计划→消费（2026-10-06） | `crates/sdkwork-intelligence-sandbox-launch-authority/tests/fast_allocation_chain_composition.rs` | `crates/sdkwork-intelligence-sandbox-launch-authority/tests/fast_allocation_chain_composition.rs` | `the_fast_allocation_chain_composes_end_to_end`、`a_claimed_slot_refuses_a_second_claim_across_the_chain` |
| Worker 执行契约界常量（2026-10-06 权威模型切片） | `crates/sdkwork-intelligence-sandbox-worker-authority/src/bounds.rs` | `crates/sdkwork-intelligence-sandbox-worker-authority/src/bounds.rs` | `bounds_are_positive_and_finite` |
| Worker 执行状态机：封闭六态、终态不可变与封闭转移表（2026-10-06 权威模型切片） | `crates/sdkwork-intelligence-sandbox-worker-authority/src/state.rs` | `crates/sdkwork-intelligence-sandbox-worker-authority/src/state.rs` | `state_names_round_trip_and_reject_unknowns`、`transitions_are_exactly_the_contracted_closed_set`、`terminal_states_are_exactly_the_contracted_three` |
| Worker 执行权威模型：记录校验、挣取式引用、生命周期与五线分层（2026-10-06 权威模型切片） | `crates/sdkwork-intelligence-sandbox-worker-authority/src/execution.rs` | `crates/sdkwork-intelligence-sandbox-worker-authority/src/tests.rs` | `records_reject_malformed_references_and_path_or_url_shapes`、`the_lifecycle_earns_references_in_order_and_reaches_started_only_through_starting`、`completions_and_references_cannot_be_claimed_out_of_order`、`uncertain_outcomes_quarantine_from_every_non_terminal_state`、`timestamps_may_never_move_backwards`、`the_evidence_and_layering_gates_match_the_contract` |
| Worker 本地车道适配器：计划消费→provisioning→starting→终态的组合引擎与无静默成败（2026-10-06 本地车道切片） | `crates/sdkwork-intelligence-sandbox-worker-local/src/lib.rs` | `crates/sdkwork-intelligence-sandbox-worker-local/src/lib.rs` | `a_successful_port_run_earns_every_reference_and_reaches_started`、`a_failed_or_uncertain_port_never_reports_started_and_also_carries_its_record`、`a_non_planned_plan_is_refused_before_any_mutation` |
| Worker 模板解析：start command 从计划版本引用经解析端口权威解析、真实进程端到端（2026-10-06 模板解析切片） | `crates/sdkwork-intelligence-sandbox-worker-local-exec/src/lib.rs` | `crates/sdkwork-intelligence-sandbox-worker-local-exec/tests/template_resolution.rs` | `the_start_command_resolves_from_the_version_and_a_real_process_reaches_started`、`an_unresolvable_version_fails_deterministically_never_started`、`a_boundary_refusal_lands_uncertain_never_started` |
| 有界模板 Registry：发布定义/版本、版本→定义→start cmd 解析、有界拒绝（2026-10-06 有界 registry 切片） | `crates/sdkwork-intelligence-sandbox-template-authority/src/registry.rs` | `crates/sdkwork-intelligence-sandbox-template-authority/src/registry.rs` | `resolution_follows_version_to_definition_to_the_published_start_command`、`unknown_versions_and_duplicate_identities_are_refused`、`a_version_without_a_published_definition_is_refused` |
| Worker registry-backed 解析器：发布版本经有界 registry 解析并真实进程执行（2026-10-06 本地车道切片） | `crates/sdkwork-intelligence-sandbox-worker-local-exec/src/lib.rs` | `crates/sdkwork-intelligence-sandbox-worker-local-exec/tests/template_resolution.rs` | `a_registry_published_version_resolves_and_a_real_process_reaches_started` |
| 快启动链全链集成：池槽→fenced claim→启动计划→适配器→registry 解析→真实进程→Started（2026-10-06 全链切片） | `crates/sdkwork-intelligence-sandbox-worker-local-exec/tests/full_chain_integration.rs` | `crates/sdkwork-intelligence-sandbox-worker-local-exec/tests/full_chain_integration.rs` | `the_full_fast_start_chain_runs_a_real_process_from_a_pooled_slot` |
| Microsandbox 配置：固定 OCI/runtime 输入、私有 root、非 root 用户与证据能力门（2026-11-27 有界 Provider 切片） | `crates/sdkwork-sandbox-provider-microsandbox/src/config.rs` | `crates/sdkwork-sandbox-provider-microsandbox/src/config.rs` | `config_defaults_to_no_verified_capabilities_and_pinned_inputs`、`config_rejects_mutable_images_root_and_ambient_executables` |
| Microsandbox Command Admission：guest 绝对路径 registry、argv/cwd/env 上界与 shell 拒绝（2026-11-27 有界 Provider 切片） | `crates/sdkwork-sandbox-provider-microsandbox/src/admission.rs` | `crates/sdkwork-sandbox-provider-microsandbox/src/admission.rs` | `resolves_registry_path_and_preserves_argv`、`rejects_shell_traversal_and_environment_override` |
| Microsandbox Command Store：持久重放/冲突、重启中断、原子状态发布与有界终态历史（2026-11-27 有界 Provider 切片） | `crates/sdkwork-sandbox-provider-microsandbox/src/command_store.rs` | `crates/sdkwork-sandbox-provider-microsandbox/src/command_store.rs` | `history_limit_evicts_oldest_terminal_including_interrupted`、`history_limit_never_evicts_running_records`、`open_recovers_limit_plus_one_all_terminal_records`、`failed_status_publication_does_not_update_memory`、`open_rejects_excess_records_when_no_terminal_can_be_removed`、`restart_preserves_crash_marker_before_evicting_oldest_terminal`、`replay_conflict_and_restart_interruption_are_distinct` |
| Microsandbox 持久化：不可变代际快照、原子发布、最新有效恢复与旧快照裁剪（2026-11-27 有界 Provider 切片） | `crates/sdkwork-sandbox-provider-microsandbox/src/persist.rs` | `crates/sdkwork-sandbox-provider-microsandbox/src/persist.rs` | `latest_valid_snapshot_survives_restart_and_old_snapshots_are_pruned`、`latest_corrupt_snapshot_falls_back_to_valid_predecessor`、`unpublished_snapshot_temporary_file_does_not_affect_latest_selection`、`failed_snapshot_publish_removes_only_its_temporary_file`、`malformed_snapshot_filename_remains_corrupt` |
| Microsandbox Fencing：重启保留最高 token 与不确定写入后永久失败关闭（2026-11-27 有界 Provider 切片） | `crates/sdkwork-sandbox-provider-microsandbox/src/state.rs` | `crates/sdkwork-sandbox-provider-microsandbox/src/state.rs` | `fencing_rejects_lower_tokens_after_restart`、`uncertain_fencing_write_poisons_all_future_observations`、`corrupt_latest_fencing_snapshot_fails_closed` |
| Microsandbox Preflight：Linux KVM 架构、artifact digest/路径、私有 root 与 ambient 覆盖拒绝（2026-11-27 有界 Provider 切片） | `crates/sdkwork-sandbox-provider-microsandbox/src/preflight.rs` | `crates/sdkwork-sandbox-provider-microsandbox/src/preflight.rs` | `every_preflight_fact_is_required`、`only_supported_kvm_architectures_pass`、`ambient_agent_override_is_always_rejected`、`ambient_runtime_path_must_resolve_to_the_pinned_artifact`、`artifact_digest_rejects_tampering_and_missing_files` |
| Microsandbox Observation：Running/guest/policy/workspace 全事实合取才就绪（2026-11-27 有界 Provider 切片） | `crates/sdkwork-sandbox-provider-microsandbox/src/gateway.rs` | `crates/sdkwork-sandbox-provider-microsandbox/src/gateway.rs` | `readiness_requires_every_observation_fact` |
| Microsandbox SDK Gateway：Restricted 策略反向核验与诊断降噪（2026-11-27 有界 Provider 切片） | `crates/sdkwork-sandbox-provider-microsandbox/src/sdk_gateway.rs` | `crates/sdkwork-sandbox-provider-microsandbox/src/sdk_gateway.rs` | `persisted_policy_rejects_every_security_weakening`、`upstream_diagnostics_are_reduced_to_coarse_classes` |
| Microsandbox Workspace：授权 resolver 路径、只读挂载与 runtime-root 双向重叠拒绝（2026-11-27 有界 Provider 切片） | `crates/sdkwork-sandbox-provider-microsandbox/src/workspace.rs` | `crates/sdkwork-sandbox-provider-microsandbox/src/workspace.rs` | `workspace_must_be_read_only_and_outside_runtime_root` |
| Microsandbox Provider 生命周期与命令端到端：稳定身份、fencing、重授权、tombstone、隔离、重放、输出/超时/取消与能力门（2026-11-27 有界 Provider 切片，fake gateway；非真实 KVM 证据） | `crates/sdkwork-sandbox-provider-microsandbox/src/lifecycle.rs` | `crates/sdkwork-sandbox-provider-microsandbox/tests/provider.rs` | `lifecycle_is_idempotent_and_cleans_up`、`stale_fencing_is_rejected_before_start`、`replaced_upstream_identity_is_never_rebound`、`workspace_is_revalidated_before_start`、`workspace_authorization_is_reresolved_before_start_and_every_command`、`commands_and_destroy_cannot_race_an_inflight_stop`、`failed_destroy_leaves_a_non_startable_tombstone`、`uncertain_start_is_queried_before_any_retry`、`fencing_is_scoped_by_tenant_and_binding`、`allocation_and_start_reject_workspace_identity_mismatch`、`command_preserves_argv_cwd_environment_and_resolves_executable`、`completed_command_replays_after_restart_and_conflict_fails_closed`、`output_overflow_truncates_and_terminates`、`command_timeout_has_no_exit_code_and_is_bounded`、`ordinary_command_failure_does_not_quarantine_binding`、`implicit_shell_and_protected_environment_are_denied`、`cancellation_is_shared_across_executor_handles`、`unverified_runtime_capabilities_are_not_claimed`、`microvm_requirement_is_rejected_without_bound_evidence`、`runtime_root_has_only_one_live_provider_owner`、`completed_replay_is_denied_after_workspace_authorization_is_revoked`、`completed_replay_is_denied_after_destroy`、`completed_replay_is_denied_after_fencing_advances`、`abandoned_execution_is_durably_interrupted_and_quarantined` |

表内共 **359 个用例**（83 行），与工作区静态清点一致；其中 `sandbox_postgres_repository_enforces_durable_lifecycle_contract` 与 `sandbox_postgres_repository_persists_lifecycle_operation_deltas` 带 `#[ignore]`，是不进默认运行的两个用例（它们声明需要 `SDKWORK_DATABASE_TEST_POSTGRES_URL` 与一个已初始化的 PostgreSQL）。因此 `cargo test --workspace` 的预期结构是 **357 passed / 0 failed / 2 ignored**，359 = 357 + 2；实际测量值以本命令生成的 `specs/sandbox-e2b-capability-baseline.json` 记录为准。2026-11-27 增量：Microsandbox Provider 的 52 个用例入表，并补记 7 个既有 runtime-kind/assurance 用例；安全复审后追加原子恢复、fencing 失败关闭、独占 runtime root、重放重授权与 abandoned execution 回归。2026-10-06 第十四笔：全链集成测试 1 用例入表（池化槽位到真实进程的端到端缝合）。2026-10-06 第十三笔：有界 registry（3 用例）与 registry-backed 解析器（1 真实进程用例）入表。2026-10-06 第十二笔：模板解析切片的 3 个用例入表（解析自版本引用+真实进程+确定性失败），执行器接线原 2 用例被替。2026-10-06 第十一笔：执行器接线切片的 2 个真实进程用例入表（真实 echo 经白名单/runner/执行器/桥/端口到达 started）。2026-10-06 第十笔：`sdkwork-intelligence-sandbox-worker-local`（`REQ-2026-0034` 本地车道适配器切片）的 3 个用例入表。2026-10-06 第九笔：`sdkwork-intelligence-sandbox-worker-authority`（`REQ-2026-0034` 权威模型切片）的 10 个用例入表。2026-10-06 第八笔：快分配链跨 crate 组合证明的 2 个用例入表（模板版本→构建绑元组→池 claim→启动计划→消费，六类型无适配器直拼）。2026-10-06 第七笔：`sdkwork-intelligence-sandbox-launch-authority`（`REQ-2026-0033` 权威模型切片）的 9 个用例入表。2026-10-05 第六笔：`sdkwork-intelligence-sandbox-build-authority`（`REQ-2026-0032` 权威模型切片）的 10 个用例入表。2026-10-05 第五笔：`sdkwork-intelligence-sandbox-transaction-control` 深度回归加固的 2 个用例入表（事务身份不复用、补偿窗口冻结账本）。2026-10-05 第四笔：`sdkwork-intelligence-sandbox-snapshot-authority`（`REQ-2026-0031` 权威模型切片）的 6 个用例入表。2026-10-04 第二笔：`sdkwork-intelligence-sandbox-template-authority`（`REQ-2026-0029` 权威模型切片）的 7 个用例入表。2026-10-05 第三笔：`sdkwork-intelligence-sandbox-transaction-control`（`REQ-2026-0021` 控制面切片）的 13 个用例入表。2026-09-29 增量：`sdkwork-sandbox-provider-firecracker`（`REQ-2026-0008` Gate 0 边界切片）的 33 个用例入表，随后并发加固补 2 个（fencing 写竞态、per-binding in-flight 并发 start）。2026-10-04 增量：`sdkwork-intelligence-sandbox-pool-control`（`REQ-2026-0019` 控制面切片）的 29 个用例入表；同树并发的 app-api console-face 切片的 21 个用例入表（assembly manifest 双面清单 5 + principal 解析 1、app-api 路由/载荷 12、offset 分页 3）。

计数（2026-10-04 实测；此前的 73/74、97/98、123/124、138/139 与 178/180 各组读数见 `specs/sandbox-e2b-capability-baseline.json` 的 `rustWorkspace.note`）：

```bash
cargo test --workspace
```

`298 passed / 2 ignored`（另 0 failed；2 ignored 均是声明需要外部 PostgreSQL 的测试）。契约测试：

```bash
node --test tests/contract/*.test.mjs
```

`722 pass / 0 fail`（其中 E2B 矩阵门禁 172 个、E2B 基准门禁 30 个）。这两个数字都不是手写的：契约数由 `tools/check-sandbox-e2b-field-parity.mjs` 打开 `tests/contract/*.test.mjs` 逐文件重算（含逐文件明细，所以"总数对了但某个文件的数错了"同样会红），Rust 读数无法静态推导，因此与产生它的命令一起落盘在 `specs/sandbox-e2b-capability-baseline.json` 的 `testInventory.rustWorkspace` 里再比对。本节此前一直写着 406 与 63，而两个真值分别是上一段的两个数——覆盖章是整份审计里唯一会执行的部分，它对不上号就是在对自己说谎。

### 3.2 覆盖空档

按"先高价值后低价值"的优先级：

| 优先级 | 空档 | 性质 | 取证 | 说明 |
| --- | --- | --- | --- | --- |
| 1 | **500 ms 热分配目标没有测量者，三份性能文档互不 join** | 缺产物 | `tools/bench-sandbox-pool-claim.mjs` 基准（待建，当前仓无此工具） | 目标（`PRD.md` 第 6 节）说的是"公开参考环境中 Pool 到 Workspace 绑定 p95 小于 500 ms"；基线（`docs/architecture/tech/TECH-performance-baseline.md`）自述**发布门禁资格：不合格**，且其第 0.2 条明确"分子（编排）已测、分母（真实沙箱启动）不存在"，测的是编排地板；容量分片（`docs/architecture/tech/TECH-performance-and-capacity.md`）声明"全部数值都是工程目标"。三份文件各说各话、无人同时读它们。500 ms 对应的 Pool 路径由 `REQ-2026-0019` 承载——该记录 2026-09-29 已随 `REVIEW-20260730` 接受进入 `ready`，原来的"无需求承载"治理阻塞已解除；现在的缺口是测量者产物本身：Pool Claim→Running 基准承载要等控制面实现切片落地才会创建，故按 `缺产物` 重新登记 |

**本表此前有一行是假的，这正是新增门禁的由来。** 原第 5 行写作「"快速创建/快速部署"的性能断言全为零测试」，性质一栏写着"既无参考硬件也无 Benchmark 套件，且该目标没有任何需求承载"——**这句有一半不成立**：`REQ-2026-0019` 承载的正是这个目标，`tools/bench-sandbox-lifecycle.mjs` 与两平台原始样本也都在树里（样本落在 gitignore 的 `target/` 下，是证据不是缓存）。一张"缺什么"的清单如果不可被目录列举推翻，它就会越写越旧。所以本节改成带性质的表，并由门禁按性质**反向核验**：`缺产物` 点名的路径必须**不存在**、`缺门禁` 点名的路径必须**存在**、`治理阻塞` 必须点名一份**记录在案且尚未 `ready`** 的需求——三者问的都是"这句话能不能被证伪"，不是措辞问题。

**六个空档已于本轮闭合并从本表移除**，各自的门禁落点：

| 已闭合空档 | 门禁落点 | 闭合方式 |
| --- | --- | --- |
| PRD 状态机 ⊋ 实现状态机（`Pausing`/`Paused`/`Recovering` 无标记） | `tools/check-sandbox-requirement-traceability.mjs` 第 5 条规则族 | PRD 第 3 节补 `目标态标记` 行；门禁双向核验：图中状态必须被实现枚举包含**或**被标记，标记集合必须恰好等于差集，目标态进了代码而标记未收缩同样转红 |
| 指标契约与指标族名不相交 + `*_latency` 命名违规 | `tools/check-sandbox-requirement-traceability.mjs` 第 6 条规则族 | PRD 第 13 节 13 个指标族按 `OBSERVABILITY_SPEC.md` 命名规则重写；`apis/async/sandbox-observability-catalog.json` 新增 `metrics.productFamilies` 机器映射（6 控制面 / 7 运行面），双向一一对应、`catalogMetrics` 必须可解析 |
| `PRD-capabilities.md` 第 11 节与 E2B 基准之间无门禁 | `tools/check-sandbox-e2b-field-parity.mjs` 第 8 条规则族（capability-matrix-join） | 基准 JSON 逐行携带 `capabilityMatrixRows`，78 行与 34 行双向记账（57 映射 / 21 登记无产品行；25 被判定 / 9 登记无基线行），审计文档自己的 34/78 标题句被解析比对 |
| §5「我们比 E2B 强的地方」的 9 行优势断言没有门禁 | `tools/check-sandbox-e2b-parity-matrix.mjs` 第 11 条规则族（形状取证扩至 §5） | 每行证据格必须含至少一个**可反证**引用（仓库路径 / Rust 文件 / `REQ-*`/`ADR-*` 记录 / 在 crates 或 database 树中出现的裸标识符）；裸 Rust 文件名拒绝（改名即孤儿）；行锚必须在界内且**该行引用的其他物证至少一项在锚点窗口内可见**（与 §1.2 同一配对法）。上线首跑抓到 5 处真缺陷：两处行锚已漂移（`identity.rs:88`→实为 :97、`model.rs:24`→实为 :276）、两个裸文件名、一行证据格只有文档链接没有可反证 token，均已按真值改写 |
| PRD 第 8 节等跨文档「无需求承载」断言只有计数、没有逐条归属 | `tools/check-sandbox-e2b-parity-matrix.mjs` 第 8 条规则族（§3.5 归属账） | 句型清单拓宽收编 `无独立 REQ-*`（普查 15→19 行、新增第 5 个文档），归属账把 19 行断言逐条判到封闭词表（口径句 / 确认无承载 / 已证伪见更正账）；门禁按文档核对归属行数与普查声明数相等、候选记录可解析、且每对（关键词，候选）词法不命中——新增需求记录一旦拥有某行关键词即转红，语义判定因此被账本化而不是散文化 |
| 已实现面没有任何消费点测试（真实 Provider 调用序列） | `REQ-2026-0003`/`0007`/`0008` 的实现授权（2026-09-24 人审签署）+ `specs/sandbox-local-provider-host-boundary.contract.json` 翻转 | 阻塞解除：三条需求进入 `ready`、两条 ADR 进入 `accepted`、Host Boundary 契约授权实现。剩余部分不再是审计空档而是交付工作本身，由 roadmap 交付顺序与 `sandbox-provider-delivery-gates.contract.json`（其余 packet 签署后翻转）接管 |

**本表此前有一行是假的，这正是新增门禁的由来。** 原第 5 行写作「"快速创建/快速部署"的性能断言全为零测试」，性质一栏写着"既无参考硬件也无 Benchmark 套件，且该目标没有任何需求承载"——**这句有一半不成立**：`REQ-2026-0019` 承载的正是这个目标，`tools/bench-sandbox-lifecycle.mjs` 与两平台原始样本也都在树里（样本落在 gitignore 的 `target/` 下，是证据不是缓存）。一张"缺什么"的清单如果不可被目录列举推翻，它就会越写越旧。所以本节改成带性质的表，并由门禁按性质**反向核验**：`缺产物` 点名的路径必须**不存在**、`缺门禁` 点名的路径必须**存在**、`治理阻塞` 必须点名一份**记录在案且尚未 `ready`** 的需求——三者问的都是"这句话能不能被证伪"，不是措辞问题。

**实现用例随授权切片增长**——2026-09-24 起授权状态开始翻转：机器契约里 `specs/sandbox-local-provider-host-boundary.contract.json`（对应 packet 已于 2026-09-24 签署）、`specs/sandbox-runtime-pool.contract.json`（`REQ-2026-0019` 控制面切片）、`specs/sandbox-template-authority.contract.json`（`REQ-2026-0029` 权威模型切片）、`specs/sandbox-workspace-runtime-transaction.contract.json`（`REQ-2026-0021` 控制面切片）、`specs/sandbox-snapshot-fork.contract.json`（`REQ-2026-0031` 权威模型切片）、`specs/sandbox-template-build.contract.json`（`REQ-2026-0032` 权威模型切片）与 `specs/sandbox-worker.contract.json`（`REQ-2026-0034` 权威模型切片）已授权实现，全部 28 份 `*.contract.json` 中 19 份显式声明 `implementationAuthorized: false`，第 28 份 `specs/sandbox-commercial-readiness.contract.json` 是发布决定记录而非能力契约，它没有该字段、但独立声明 `runtimeImplementationAuthorizationGranted: false` 且 `releaseDecision.status: "no-go"`（缺字段在 `check-sandbox-human-review-signoff.mjs` 里按未授权处理，该处用 `value.implementationAuthorized === true` 判定）；另有两份不以 `.contract.json` 命名的机器契约：`apis/commands/sandbox-command-contract.json` 已于 2026-09-24 随 `REQ-2026-0007` 进入 `ready` 授权实现，`apis/async/sandbox-observability-catalog.json` 仍为 `false`。已授权切片的实现用例（Host Boundary、Local executor、Firecracker Gate 0、Runtime Pool 控制面、Template 权威模型、Build/Launch 权威模型）逐个入 §3.1 覆盖表；未授权能力（runtime VMM、PostgreSQL claim 权威、Snapshot 复用、启动执行/Worker、API/SDK/deployment 面）仍不得写实现用例。

### 3.3 本轮新增的门禁与用例（含变异结果）

矩阵本身是一个会被反复引用的**数字**，而本仓此前没有任何东西读它。本轮补上：

| 新增物 | 内容 | 用例数 | 变异自证 |
| --- | --- | --- | --- |
| `tools/check-sandbox-e2b-parity-matrix.mjs` | 12 条规则族：词表 / 编号与形状 / 状态 / 分类对应 / 普查算术 / 引用解析与登记 / 空档与取证 / 零需求断言登记 / 实现面覆盖 / 自描述计数 / 形状取证 / 结论数字一致性 | — | 见下 |
| `tests/contract/e2b-parity-matrix-tool.contract.test.mjs` | 143 个用例，每个规则族声明的每一条反面用例都经变异验证会转红 | 143 | 143/143 pass、逐族置空 12/12、95/95 条声明用例转红 |
| `tools/check-sandbox-e2b-field-parity.mjs` | 11 条规则族：基准形状 / 逐来源 provenance / 逐行证据 / 分类对齐 / 与文档逐行 join / `基准仅索引` 棘轮 / operation 覆盖记账 / 能力矩阵 join / 登记 / 测试清单 / 自描述计数 | — | 见下 |
| `tests/contract/sandbox-e2b-field-parity-tool.contract.test.mjs` | 30 个用例，11 条规则族各有一条能变红的反面用例，另加对照组与解析器回归 | 30 | 30/30 pass |
| `tools/check-sandbox-requirement-traceability.mjs`（既有工具，本轮扩展） | 第 5 条规则族（产品状态机 join）：PRD 第 3 节图 ↔ `SandboxSessionState` 枚举，`目标态标记` 集合必须恰好等于「图有而实现没有」的差集，实现态不得脱离图；第 6 条规则族（指标族 join）：PRD 第 13 节 ↔ `metrics.productFamilies` 一一对应，`kind` 与命名后缀互锁、`catalogMetrics` 必须可解析、空映射必须登记承载缺口 | — | 反面用例见下 |
| `tests/contract/requirement-traceability-tool.contract.test.mjs` | 27 个用例（未标记目标态 / 过期目标态 / 未知目标态 / 未列出实现态 / 缺映射条目 / 多余映射条目 / kind 后缀矛盾 / 悬空 `catalogMetrics` / 无承载 note，各一条能变红） | 27 | 27/27 pass |

变异自证（2026-09-22 实测，落盘改后跑，跑完还原并核验）：

```bash
node tools/check-sandbox-e2b-parity-matrix.mjs
```

把合计行 `| **合计** | **78** | **0** | **16** | **60** | **2** |` 的第二个数字改成 `**1**`（只脏这一个点）后，门禁 **exit 1** 并给出三条各自独立的诊断：与分类行求和不符、与矩阵逐行重算不符、合计行不再是 `N` 的划分。还原后 **exit 0**，文档 SHA256 前缀 `d654a2095335acaa398f46c7b687eb2a8477266ae76c45fc553dcdd77392c7ba` 与改前逐字节一致。

**门禁自身踩到并修掉的静默漏洞**：合计行写作 `| **合计** | **78** | … |`，初版解析器用 `^\d+$` 判行，星号使其不被识别为合计行 ⇒ 全部合计断言被跳过，门禁把**重算值**当作**已核对值**打印。这正是本仓最在意的那类缺陷（"看着通过、实际什么都没查"），已改为先剥离 Markdown 强调再解析，并加"没有合计行即失败"与"计数非数字即报告而非静默丢弃"两条规则锁住。

**矩阵门禁的逐族耦合自证**：契约套件里"每个规则族有一条反面用例"只证明用例存在，不证明**是这条规则**在报。于是再逐族把该族自己的判据做最小置空（`if (x) {` → `if (false) {`，或删掉 push 点），要求"转红的恰好是本族的反面用例"。12 / 12 全部成立：**95 条**声明为本族的用例**全部**转红、**异族 0 条**、套件总数全程 143 不变、跑完 `Buffer.compare` 逐字节还原。

**自证机制自己也被查出 10 条假覆盖**：此前的收敛判据只要求"每族至少转红 1 条"（`ownFlipped.length > 0`），于是 6 个族里共 **10 条**"声明为本族"的用例**从未被任何族的置空触发过**。分两种成因。一种是把规则写成了**行循环之外的守卫**因而锚点从未被列入编辑集：`RESIDUAL GAPS` 的"格子数不对"（走 `gaps.malformed`）与"声明无空档"（走 `rows.length === 0`）两条都在行循环之外；`SHAPE EVIDENCE` 的头表校验、缺节、无组件、锚点可见性四条同理；`CENSUS ARITHMETIC` 的"计数非数字"与"无合计行"两条也是。另一种是**直接调用解析器**的单元用例：SELF-DESCRIPTION 的两条按内联字符串断言 `parseLineScopedRuleFamilies` 的返回值，任何对判据的置空都不可能让它们转红。前者把锚点补进对应族，后者从"反面用例"改列为"编辑前即为绿"的对照用例——**一条永远不会转红的用例不是覆盖证据，把它记成覆盖正是本次要拒绝的那类断言**。另有一例既不是错标也不是漏锚点，而是**同族锚点互相掩盖**：`HEADLINE NUMBERS` 里"§3.3 引文不算断言"这条的 finding 与同族"数字与来源不符"那条落在同一行，聚合置空时两者一起消失，于是该用例改为单跑一个锚点来证明。收敛判据随之收紧为 `everyDeclaredCaseProved`——每族**每一条**声明都必须转红，某条声明过期即 `exit 3`，因为"声明了一份没人核对的清单"与"清单里有一条是假的"是同一个缺陷。变异报告落盘在 `target/matrix-mutation-proof.json`（`target/` 被 gitignore，是证据不是缓存）。

**这次置空顺手抓到一个真缺陷**：把"矩阵小节数与 census 分类数必须一一对应"这条判据置空后，越界读取 `census.categories[index]` 让门禁**抛 TypeError** 而不是报告——静态门禁在畸形输入上崩溃时，读起来像工具坏了而不是文档坏了。已补一层"取不到就跳过"的兜底，再复跑，转红集合重新变成"恰好本族"。

**基准门禁的耦合自证**：把 `add(rule, message)` 这个唯一的收敛点按规则族逐个置空，要求契约套件**逐族转红**，跑完用内存字节快照还原并核验逐字节相等。10 / 10 全部转红、还原 `Buffer.compare` 相等——也就是说十条规则族都不是死代码，每一条都有用例在真读它。第 8 条（能力矩阵 join）落地时沿用了同一判据：把该族两处判据置空（`if (false && …)`）后，契约套件**恰好只有数据驱动的变异用例转红**，且首条失败信息是 `capability-matrix-join mutation #N stayed green`——该族声明的反面用例失去红色，正是因为让它们变红的是规则本身而不是夹具巧合；其余 29 个用例不受影响，套件总数 30 不变，源文件还原后 `Buffer.compare` 逐字节相等。

**基准门禁自己踩到并修掉的两个错**：

1. **自描述解析器的贪婪**。它要读"本门禁有几条规则族"，初版用 `(\w+)\s+rule famil`，于是根 `README.md` 里的 "the gate then holds seven rule families" 被读成 `holds`，门禁反过来指责文档"声明了一个无法识别的计数"——解析器把自己的贪婪算在文档头上。改成以计数词本身做锚（`seven|eight|nine|ten|…`）后两个形态都能读对。
2. **测试清单的口径**。第九条要求文档声明的用例数必须为真，但"真值"从哪来：契约数能打开 `tests/contract/*.test.mjs` 逐文件重算，Rust 读数不能——它只在构建并跑完之后存在。于是两者用两种口径：契约数**重算**，Rust 读数与产生它的命令一起**落盘**再比对，和来源 sha256 同一种诚实模型（抓取时刻的陈述，不是可离线复算的摘要）。
3. **自描述计数的"第一处即答案"**。第十条要在五个表面里读"本门禁有几条规则族"，初版取文件里的**第一处**匹配。本轮给 `tools/README.md` 与门禁视图加了矩阵门禁（七条）的段落，位置都在基准门禁段**之前**，于是同一个文件里出现了两个不同的规则族数，门禁立刻把七算到了自己头上并报"declares 7, implements 10"。这不是文档写错，是解析器把"本文件里第一个数字"当成了"本门禁的数字"：一个表面同时描述两条门禁时，计数必须**按提及本门禁的位置定界**（本版取最后一段点名本门禁的块及其后一块；矩阵门禁补齐同名规则时又发现这个取法仍有两个洞，见上文第十条规则族），而**本门禁自己的源码**不需要定界（它不会把自己的数记到别人头上），所以那一面显式 `own: true` 退出定界。这件事本身就是第十条的加强版教训：**声明与归属要一起长大**。

**第九条规则族：实现面覆盖（§3.1 从散文变成断言）。** §3.1 声称自己是"本仓全部真实实现"，但**没有任何东西读它**——它只覆盖 3 个 crate 的 48 个可运行用例（外加 1 个 `#[ignore]` 集成用例记在已覆盖侧凑成 49），而工作区有 10 个文件、68 个用例：两个仓储 crate（`…-repository-memory` 与 `…-repository-sqlx`）连同 19 个用例根本没进表。也就是说整份审计里最让人安心的一张表，恰好是唯一没人核过的一张。现在该表是逐用例的，门禁自己遍历 `crates/**/*.rs` 把测试点出来，再做**双向记账**：本表引用的实现路径必须存在（带 `:line` 时该行必须在文件内）、引用的用例必须由所引测试文件声明、而工作区声明的每个 `#[test]` / `#[tokio::test]` 必须被认领恰好一次。

写这条规则时**又踩到同一类抽取口径缺陷**：`#[tokio::test(flavor = "multi_thread", worker_threads = 4)]` 带参数，只认 `#[tokio::test]` 的正则会**静默丢掉它**，第一版数出 67 个测试而工作区是 68 个。这与"operationId 抽取漏掉点号 ⇒ 一度报出 36 个未覆盖、真值 19"完全同源。连续两次栽在同一处，说明这不是偶然失误而是一个**必须写进检查表的动作**：任何覆盖率/缺口数结论，先对抽取规则做正反例自检（本轮的正例就是那条带参数的 `#[tokio::test]`，已锁进契约测试）。68 这个数与 `cargo test --workspace` 的 `67 passed / 1 ignored` 对得上：68 = 67 + 1，唯一的 `#[ignore = "..."]`（需要外部 PostgreSQL）不进默认运行。

**第十条规则族：自描述计数。** 门禁必须能被查问"你到底实现了多少条规则族"，答案必须由代码里的 `RULE_FAMILIES` 注册表推导，而不是手打的散文。加完第九条后，`tools/README.md` 与门禁视图**两个表面仍写着"八条"**，门禁立刻转红——这条门禁低估自己的覆盖范围，恰好就是它拒绝文档做出那类断言。读这个数还要求解析器分清散文与代码围栏：一节的结尾若是它自己的 usage 围栏，文件名会出现在声明计数那句话**之后**，把围栏当成"点名本门禁的块"会让定界晚一块，门禁于是对一节写得很清楚的散文报「没有声明规则族数」；而"命名块 + 其后一块"的取法还有第二个坑——`README.md` 的矩阵段与基准段只隔一个空行，矩阵段自己没有计数时会**借走**基准段的"ten"而静默通过。修法是**由窄到宽**：先只读命名块，读不到计数器才允许并入后一块，且后一块若点名了另一条门禁（即它属于那一节）则不并入。四处散文表面（`tools/README.md`、根 `README.md`、门禁视图，以及**本文档自己**）加上门禁的头注释，现在都各自声明同一个数。

**第十条规则族补上了它自己的漏网之鱼：本文档。** 上面那句"四处散文表面"在加第十一条之前只数到三处——本文档描述本门禁时既写了总数（本节表格那行）又**逐名列出了全部规则族**，却不在被读的表面清单里。也就是说，最常被评审引用的那份描述，恰好没有被任何东西核过。补它的难点在于**本文档无法按块定界**：它把两条门禁写进同一张表，本门禁那行与基准门禁那行之间没有空行，按块取会把两个数读成同一个声明，而且永远分不清是哪一个错了。于是这一面改成**按行定界**：只有同时点名本门禁、又写出 `N 条规则族` 的行才算声明。按行还有一个必须处理的形态——本文档多处用"第 9 条规则族""第 8 条规则族"指代**某一条**而非总数，这类序数与计数只差一个 `第`；`第 9 条规则族` 靠前一个字符就能排除，但**`第 11 条规则族` 不能**：`\d+` 会从第二个 `1` 开始匹配，把"十一条"读成"一条"。修法是两个断言一起加：既排除前一个字符是 `第` 或数字（挡住 `第 11` 与数字中段），又排除前面紧邻 `第` + 空白的写法（挡住 `第 9`）。这条缺陷是**新写的散文自己触发的**——本节这段说明里就有一句"第 11 条规则族"，门禁当场上报「本文档第 77 行把总数读成了 1」。

**第十一条规则族：形状取证（§1.2 的"可点证据"从形容变成断言）。** §1.2 是整份审计里**被信得最快、被核得最少**的一段：每行给出组件、路径、规模与真实状态，状态格里还带 `provider.rs:136` 这样的行号。此前没有任何东西解析过其中一个锚点。它的腐化不会报警——`crates/sdkwork-sandbox-provider-spi` 长出一个生产实现、状态枚举长出 `Pausing`、行号因为上面插了几行而整体下移，这张表都会继续断言旧的形状，而它正是被引用来回答"本仓到底有什么"的那张表。现在四个口径全部核验：

- **路径可解析**：反引号路径必须存在，末段含 `*` 按集合展开（`apis/commands/*.json` 是被当作一组文件核对的），含 `**` 则走子树。**声明某组件不存在的行必须点名"不存在的是什么"**——一个不得出现在 `crates/**/*.rs` 里的标识符，或一个不得匹配任何 crate 目录名的词。否则这句"没有"只能被相信，不能被重新推导。
- **规模可重算**：`N 模块` 等于该 crate `src/` 下的 `.rs` 文件数；`N 行` 等于所点文件的物理行数，口径与 `wc -l` 一致（末行有换行时不计多一行）。**这条第一次跑就抓到了真缺陷**：Provider SPI 那行写着"4 模块"，而 `src/` 下是 5 个 `.rs`（`capability` / `error` / `identity` / `lib` / `provider`）；同一张表里 Lifecycle Service 的"9 模块"却是**含 crate 根**的口径。相邻两行用了两套口径，必然有一行是错的，而此前没人算得出来。
- **行号锚可归因**：`file.rs:N` 必须在文件行数内，**且该行自己点名的东西必须真的出现在 `N` 起的几行窗口里**。一个仍然解析得通、却已指向无关代码的行号是这类腐化最安静的一半：读者跟过去，看到一段像样的声明，就信了这一行。`crates/sdkwork-sandbox-provider-local` 那行的 `lib.rs:7` 指向 `#[cfg(test)] mod fake_host_boundary;` 被拆开的两行，所以窗口按空白归一化后匹配，而不是要求同行。
- **每行都有物证**：整节标题承诺"可点"，那么点不到任何东西的行与点得到的行在读感上没有区别——这正是本规则族存在的理由。首跑就抓到两行（Memory Repository、Service Host）只有判词、没有任何可打开的东西。
- **点名的否定要能被反证**：加粗否定短语（`**无 …**` / `**零…**`）里凡是点名了标识符的，那些标识符必须在**该行所锚的那个文件**里不存在。范围取"所锚文件"而不是全仓，是因为这句话说的就是"那个文件里的那个构造没有"——第 2 行断言状态枚举没有 `Pausing`/`Paused`/`Recovering`，而这一行正是 §3.2 第 1 条治理阻塞的实现侧：门禁打开前写不了它，门禁打开后它会被静默改掉，所以这条否定的真假必须每次重算。没点名标识符的否定（`零命令` / `零路由` / `零生产实现`）不靠短语自证，而由行号锚承担——`main.rs:3` 上真的只有 `fn main() {}`，才是"零命令"可被核对的原因。

同一轮还顺手把 3 行判词改精确了：Command Executor 那行原写"全仓无 `SandboxCommandExecutor`"，实际上它**被一份契约声明为 `sandbox_required_bindings` 的一项**——`crates/**/*.rs` 里确实没有实现（这一点现在被门禁核验），但"全仓无"是错的，准确的形状是"已声明、未绑定"；Template / Snapshot / Fork / Pool 那行原写"全仓无对应实现"，没有点名任何可反证的东西，现在点名 `crates/` 下四个不得出现的同名 crate。

**形状取证随后扩到了 §5**（"我们比 E2B 强的地方"）：这 9 行与 §1.2 是同一类"可点证据"句子，但方向相反——§1.2 过期会**低**估本仓，§5 过期会**高**估本仓，而高估的那张表正是被引用来回答"追赶时哪些差异必须保住"的表。门禁对 §5 施加与 §1.2 同配对的核验：每行证据格至少一个可反证引用（仓库路径 / Rust 文件 / `REQ-*`/`ADR-*` 记录 / 在 `crates/` 或 `database/` 树中出现的裸标识符，`sandbox_session_lease` 表名因此从"一个名字"变成"一棵可被改名杀死的声明"）；裸 Rust 文件名拒绝，因为它在 crate 改名时恰好幸存下来指向虚无；行锚必须在界内，且该行引用的**其他物证至少一项**在锚点起 4 行的窗口内可见——§1.2 的引文配对法原样照搬。这条上线首跑就抓到 5 处真缺陷：`identity.rs:88` 与 `model.rs:24` 两个行锚已漂移（构造真身在 :97 与 :276，两者都仍落在"行号在文件内"的旧口径里，所以此前的在界检查看不见它们）、`provider.rs:50` 与 `capability.rs:2` 两个裸文件名、以及一行证据格只有 markdown 链接没有任何可反证 token。

**第十二条规则族：结论数字（§1.1 的每一个数字都变成可比对的断言）。** §1.1 标题是「直接回答」，是整份审计里**被评审引用得最多**的一段——它说的就是"能力集到底对齐没有"。这一段里的每个数字都是**别处某个数字的副本**：下一节的普查表、需求记录、决策记录、每份机器契约上的授权字段、证据注册表。此前没有任何东西把副本与原值放在一起，而这一段还会**自我重复**：那段"23 份 `*.contract.json` 中 22 份未授权"的话在 §1.1 与 §3.2 各出现一次，一处过期就会被引用两次。现在读的是**全文档的每一处**出现（不只是第一处），且 §1.1 赖以成立的五个数字必须出现在本节——数字悄悄消失留下的是一段"读起来仍像答案、其实什么都没断言"的文字。

- **普查数字比对的是矩阵行本身**，不是 §1.3 的普查表：两个副本一起写错同一个数照样转红，拿副本比副本只能证明两个副本彼此一致。契约测试里就有这条：把 §1.3 合计行与 §1.1 同时改成 4，门禁仍报"矩阵里是 3"。
- **需求与决策数字重算自记录**：`docs/product/requirements/` 与 `docs/architecture/decisions/` 逐份读 `status`。那句 ADR 明细（"28 份 `ADR` 中 25 份 `proposed`（3 份 `accepted`）"）里的**每个数字**也核——一份记录被推进 `accepted` 不改变数量，却会让这句话从"治理阻塞"变成一句不成立的话。
- **契约面既核数量也核身份**："23 份里 22 份声明未授权"只有在**第 23 份被点名**时才有意义，所以凡是不声明该字段的契约必须被文档点名；两份不以 `.contract.json` 命名的 `apis/` 机器契约按名单逐个对上（顺序无关，按集合比）；"没有任何一份授权实现"则对**两个**被本仓门禁承认的授权字段（`implementationAuthorized`、`releaseDecision.runtimeImplementationAuthorizationGranted`，分别由 `check-sandbox-human-review-signoff.mjs` 与 `check-sandbox-commercial-readiness.mjs` 读）逐份核，而不是从计数反推。
- **证据数字比对注册表的 `acknowledged` 块**（该块由 `check-sandbox-evidence-traceability.mjs` 保证等于活契约），**不在这里重算**——再写一份"什么算作被要求的证据 id"的抽取规则，正是证据门禁存在的意义所要防止的那种漂移。
- **来源读不到就报红**：注册表存在但没有 `acknowledged` 块时，门禁报"该数字无法被反驳"，而不是当作通过。这是"查过了"与"什么都没查"的分界。

首跑即暴露一个真缺陷，而且是**新规则自己的**：`apis/` 名单初版按排序后的字面串比对，而文档按散文顺序列出（`commands/` 在前、`async/` 在后），于是两处都报假红——是规则脆，不是文档错。已改成排序集合比对，并把这条写进契约测试，正是这条"先对抽取规则做正反例自检再报数"的老教训。

### 3.4 零需求断言

本文档有十几处断言某个能力"背后没有需求"。这类句子的宾语是**需求目录**，所以它和 §3.2 一样可以被目录推翻：§3.2 第 5 行就这么写错过一次。因此本文档**只在这一节里**断言"没有需求承载"，正文每一处这类句子都必须标明依据哪一行（`〔§3.4/N〕`）。

| # | 主题 | 关键词 | 说明 |
| --- | --- | --- | --- |
| 1 | Auto-resume / Auto-pause（Idle 收敛） | `resume` `pause` `autopause` `auto-pause` | 矩阵第 9 行；产品要求见 PRD 该文件第 9 节 |
| 2 | 端口暴露（public URL / `getHost`） | `port` `public` `gethost` | 矩阵第 58 行；产品要求见 [PRD-sandbox-surfaces.md](../../product/prd/PRD-sandbox-surfaces.md) 第 8 节 |
| 3 | MCP 执行面与 Skills | `mcp` `skill` | §4 P2；本仓只有传输级描述 |
| 4 | Filesystem 执行面（Workspace 内文件读写 / 上传下载 / 目录操作） | `filesystem` | §4 P0；产品要求见 [PRD-sandbox-surfaces.md](../../product/prd/PRD-sandbox-surfaces.md) 第 2-3 节，无 `REQ-*` 承载（Local Boundary 契约只约束路径边界，不授权 Filesystem 能力面） |

这张表由 `tools/check-sandbox-e2b-parity-matrix.mjs` 的**第 8 条规则族**核验，判据三条：

1. **只能从这里断言**。正文里每处"无需求承载"的句子必须带 `〔§3.4/N〕` 引用，且**每一行至少被引用一次**——两向记账，与基准门禁对 71 个 operation 的做法一致。没有引用的引用与没有引用的行**都会转红**。
2. **关键词对着需求记录反证**。每个关键词都会去比对**每一条需求记录**的 id、文件名 slug 与 title；一旦命中，该行转红并点出是哪份记录。反证即验证：若以 `allocation` 登记"性能基准无需求承载"，门禁会因 `REQ-2026-0019-sandbox-runtime-pool-and-fast-allocation` 转红——**上一轮那个假断言正是这种形态**。
3. **口径只取 id / slug / title，不取正文**，这是刻意收窄的。实测各记录的正文提到这些词时说的都是别的事（进程 `suspended` spawn、密钥轮换的 `Pause/Resume`、流式响应的 `resume cursor`、`runtime recovery`），把它们当作"承载"会让整张表因为错误的原因变红。口径窄，所以它写在这里，而不是留给读者猜。

反过来，这条规则**不**判断"该能力是否真的没人承载"——那需要读正文语义。它把一句不可证伪的散文变成一句对着目录可反证的陈述，并让新增的同类句子无处可藏。

### 3.5 跨文档零需求断言对账

第 3.4 节登记的是**本文档**的断言。「某能力无需求承载」这个句型不是本文档独有的：逐字扫 `docs/**`（时点证据目录除外），句型一共出现在 6 个文档的 25 行上，而第 3.4 节的两向记账只覆盖本文档那 9 行。其余 5 个文档的 17 行由本节记账——其中两行已经被证伪，并在下表第二张里留了账。

**句型清单本身也是实测对象。** 2026-09-23 的归属判定轮发现：`无独立 ` + backtick + `REQ-*` + backtick + `（如 PRD.md 第 8 节 MCP 行、PRD-capabilities.md 第 11 节 Auto Pause 行、PRD-sandbox-surfaces.md 第 1 节 Port Exposure 行）是**同类断言**，却因决定词与 `REQ-*` 之间隔了一个形容词而被旧句型静默漏数——与 `#[tokio::test(...)]` 带参数被丢、operationId 含点被丢是同一类抽取口径缺陷。本轮把 `无独立` 并进句型并重算：跨文档断言从 15 行变为 **19 行**、新增第 5 个文档（其后 `REQ-2026-0028` 登记并按更正账第 2 行移出 SDK 家族断言、`REQ-2026-0029` 登记并按更正账第 3 行移出 Template 断言、`REQ-2026-0031` 登记并按更正账第 4 行移出 Fork 断言，现值 **16 行**）；本文档自己的两行（矩阵第 17、73 行）按第 3.4 节规则补了 `〔§3.4/N〕` 引用。任何覆盖率结论必须先对抽取规则做正反例自检再报数——这条纪律第三次同向验证。

下表按文档逐段计数。`断言数` 是**重算值**：门禁在该段落（同级或更浅的下一节标题之前）重新数句型出现次数，再与声明值比对——加一句、删一句、或把整节搬走，都会转红。本文档自己的断言由第 3.4 节负责，故不在本表内。

| # | 文档 | 段落 | 断言数 |
| --- | --- | --- | --- |
| 1 | `docs/product/prd/PRD.md` | `尚未拆分的能力` | 9 |
| 2 | `docs/product/prd/PRD-capabilities.md` | `11. 能力对齐矩阵 (Capability Alignment Matrix)` | 4 |
| 3 | `docs/architecture/tech/TECH_ARCHITECTURE.md` | `2. 技术选型 (Technology Choices)` | 1 |
| 4 | `docs/architecture/views/gate-zero-current-state.md` | `验证门禁` | 1 |
| 5 | `docs/product/prd/PRD-sandbox-surfaces.md` | `1. 能力面对齐范围` | 1 |

**归属账（逐条真值判定）。** 普查证明每条断言被**数到**，不证明它**为真**。下表把上表的每一行断言逐一判到需求目录上：`判定` 取封闭词表（`口径句，不指能力`——定义性句子而非能力断言；`确认无承载`——已对目录核对、无记录承载；`已证伪，见更正账`——该断言已被推翻，由更正账留探针）；`已核对候选` 点名核对时最可疑的记录，`关键词` 是该能力的代表词。门禁核验三件事：候选记录必须可解析；对每对（关键词，候选），`requirementOwnsKeyword` 必须不命中——**命中即说明候选就是承载者，该行判定为假**；每文档归属行数必须与普查声明数相等，断言增删而判定不同步即转红。词法核验只保"候选不承载"这半句；"目录中无任何记录承载"这半句是逐条人工判断，随目录增长必须复核——这正是把它登记成账而不是写成散文的原因。

| # | 文档 | 能力 | 关键词 | 判定 | 已核对候选 |
| --- | --- | --- | --- | --- | --- |
| 1 | `docs/product/prd/PRD.md` | （§8 引言口径句，不指具体能力） | — | 口径句，不指能力 | — |
| 2 | `docs/product/prd/PRD.md` | 运行模式分层（Mode 0 / Mode 1） | `mode` | 确认无承载 | `REQ-2026-0002`、`REQ-2026-0008` |
| 3 | `docs/product/prd/PRD.md` | 按需内存与写时复制根文件系统 | `memory` | 确认无承载 | `REQ-2026-0008`、`REQ-2026-0013` |
| 4 | `docs/product/prd/PRD.md` | 端口暴露 | `port` | 确认无承载 | `REQ-2026-0014`、`REQ-2026-0023` |
| 5 | `docs/product/prd/PRD.md` | 网络 `shared` 模式 | `shared` | 确认无承载 | `REQ-2026-0014` |
| 6 | `docs/product/prd/PRD.md` | Sandbox 内 Agent 运行时 | `agent` | 确认无承载 | `REQ-2026-0024` |
| 7 | `docs/product/prd/PRD.md` | MCP 执行面 | `mcp` | 确认无承载 | `REQ-2026-0023`、`REQ-2026-0024` |
| 8 | `docs/product/prd/PRD.md` | Skills | `skill` | 确认无承载 | `REQ-2026-0023` |
| 9 | `docs/product/prd/PRD.md` | Node Drain 与迁移 | `migration` | 确认无承载 | `REQ-2026-0017` |
| 10 | `docs/product/prd/PRD-capabilities.md` | （§11 引言口径句） | — | 口径句，不指能力 | — |
| 11 | `docs/product/prd/PRD-capabilities.md` | Egress Policy 行的 `shared` 模式 | `shared` | 确认无承载 | `REQ-2026-0014` |
| 12 | `docs/product/prd/PRD-capabilities.md` | Auto Pause | `pause` | 确认无承载 | `REQ-2026-0019`、`REQ-2026-0020` |
| 13 | `docs/product/prd/PRD-capabilities.md` | MCP | `mcp` | 确认无承载 | `REQ-2026-0023`、`REQ-2026-0024` |
| 14 | `docs/architecture/tech/TECH_ARCHITECTURE.md` | 边缘路由与端口暴露 | `port` | 确认无承载 | `REQ-2026-0023` |
| 15 | `docs/architecture/views/gate-zero-current-state.md` | Benchmark 套件与容量基线 | `benchmark` | 已证伪，见更正账 | `REQ-2026-0019` |
| 16 | `docs/product/prd/PRD-sandbox-surfaces.md` | Port Exposure | `port` | 确认无承载 | `REQ-2026-0023` |

第 16 行说明：gate-zero 视图那句关于「`REQ-*` 计数为零」的历史措辞是对已修正断言的**转述**（它讲的就是那条规则为何存在），断言本体已在更正账第 1 行留探针；按「已证伪断言全仓皆假」的口径，这里判到同一条更正上。第 12 行的 Auto Pause 是本轮句型拓宽后新入账的断言：`REQ-2026-0019`（池化）与 `REQ-2026-0020`（热状态保留）都不含 pause 语义，PRD-runtime-execution-model 第 9 节的产品要求仍无需求承载。

被证伪的断言必须在这里留账，且**原文必须已经消失**：`缺失探针` 是一个不得再出现在该文档里的字面串。它是这条「已修正」声明的**反证物**——与第 1.2 节要求「不存在」必须点名不存在什么，是同一条规则；承载需求必须能在需求目录里解析到记录。

| # | 文档 | 能力 | 承载需求 | 缺失探针 |
| --- | --- | --- | --- | --- |
| 1 | `docs/product/prd/PRD.md` | Benchmark 套件与容量基线 | `REQ-2026-0019` | `无参考硬件定义` |
| 2 | `docs/product/prd/PRD.md` | SDK 家族与 API 权威 | `REQ-2026-0028` | `REQ-*；无`、`apis/ 权威契约` |
| 3 | `docs/product/prd/PRD.md` | Template 与构建链 | `REQ-2026-0029` | `的分层关系未定` |
| 4 | `docs/product/prd/PRD.md` | Fork | `REQ-2026-0031` | `；一致性语义未定` |

第 1 行的来龙去脉：`PRD.md` 第 8 节曾把「Benchmark 套件与容量基线」列为无需求承载，并断言「无参考硬件定义」。该断言已被推翻——`REQ-2026-0019` 的 Goals 与 Performance 行要求「在公开参考环境和固定工作负载中证明 Pool Claim 到 Sandbox Running Ready 的 p50/p95/p99」并记录固定硬件，`tools/bench-sandbox-lifecycle.mjs` 与 [TECH-performance-baseline.md](TECH-performance-baseline.md)（两平台实测）也都在树里。该行已改写为「已有承载 + 仍缺什么」，探针保证旧措辞不会悄悄回来。

**普查表给出覆盖，归属账给出真值判定，两者都不是免检结论。** 覆盖的判据（句型清单）在本轮就被抓到漏数 4 行；真值判定的词法半句由门禁逐对复算，语义半句（"目录中确实无人承载"）随每份新增需求记录增长而必须复核——新增记录若与某行关键词冲突，门禁会在候选之外转红（第 3.4 节的目录反查对全目录生效）。

## 4. 缺口清单

每条标注改动性质：**纯增量**（新增能力，不动既有模型）或**设计级**（需要新的权属模型、共享类型变更或跨仓契约，成本差一个数量级）。

### P0 — 阻塞"能创建任何沙箱"

| 缺口 | 性质 | 说明 |
| --- | --- | --- |
| 运行入口不全（HTTP 候选面已物化；RPC、CLI、Service Host wiring 仍缺） | 设计级 | 2026-09-24 起为**部分解除**：internal-api 候选面（5 条 `sandboxInstances.*` ingress-token 路由，`ROUTE_CRATE_COUNT: 1`、assembly 与 standalone gateway 已承载）落了，实例注册表 CRUD 可走 HTTP。仍缺：RPC 面、CLI（`fn main() {}`）、Service Host wiring（service-host 5 行）——需要 `REQ-2026-0023`（internal control plane）与 `REQ-2026-0009`（service host）进入 `ready` |
| Provider 执行切片不全（真实命令执行已物化；descendant containment 未落地） | 设计级 | 2026-09-24 起为**部分解除**：`REQ-2026-0003`/`0007`/`0008` 三个 packet 经人审进入 `ready`，`specs/sandbox-local-provider-host-boundary.contract.json` 授权实现；真实 tokio 进程切片（有界输出、硬超时 kill、fenced cancel、provider-owned 可执行解析）已落。Windows suspended kill-on-close Job Object containment 已落地（2026-09-27，评审候选 process-wrap 9.1 + 三代树整树击杀探针；`start` shell 脱离逃逸已实测并登记为 `detached-and-breakaway-attempt-denial` 证据义务）。仍缺：Linux delegated cgroup v2 舷道、`requiredRealEvidence` 的 7+6+3 条真实平台证据记录，Terminal capability 因此保持不声明 |
| Template 只有权威模型，无 Builder/Registry/缓存后端 | **设计级** | E2B 快速创建与快速部署的**全部**依赖它。权威模型切片已于 2026-10-04 落地（`crates/sdkwork-intelligence-sandbox-template-authority`；`REQ-2026-0029` `ready` + REVIEW-20261004 + `specs/sandbox-template-authority.contract.json` 对权威模型翻转授权）；与 Firecracker 制品元组的分层已定（Template 引用 REQ-2026-0012 Tuple，不拥有 Evidence）。构建流水线/注册服务/缓存存储必须等各自的后续切片——在 Builder 切片落地前不得宣称 E2B Template 对齐 |
| Command 执行面部分物化；Terminal / Filesystem 执行面仍缺 | 设计级 | `REQ-2026-0007` 已 `ready` 且授权实现，executor/admission/runner 切片已落，且交付顺序的 Common Conformance 步骤已落地：SPI 承载 20 场景共享套件（四态报告：Enforced / PartiallyEnforced / Pending / Failed），Local executor 端到端通过可执行子集，14 个场景的剩余部分分别钉在平台监督切片（descendant cleanup）、durable registry 切片（terminal race / 完成后重放）与 composition 切片（cleanup quarantine / policy snapshot）上（见上）；`REQ-2026-0024`（Interactive Terminal）仍 `draft` 禁止物化；Filesystem 无 `REQ-*`〔§3.4/4〕 |

### P1 — 阻塞"创建得快"

| 缺口 | 性质 | 说明 |
| --- | --- | --- |
| Runtime Pool 运行时面仍缺：`PreparedSlot` 需真实 KVM 证据、claim 权威需 PostgreSQL（`REQ-2026-0018`）、Warm 锁独立 KVM snapshot 证据门 | 设计级 | 控制面切片已于 2026-10-04 落地（`crates/sdkwork-intelligence-sandbox-pool-control`：slot/claim 状态机、fenced 幂等 claim、有界注册表；`specs/sandbox-runtime-pool.contract.json` 对控制面翻转为已授权）。运行时面未授权前每次分配仍是冷启动，"快"尚未兑现 |
| Snapshot/Fork 权威模型已落地，引擎/存储/恢复仍缺（含 `Sandbox.create(snapshotId)`） | 设计级 | `REQ-2026-0031` `ready` + REVIEW-20261005 + 权威模型切片 `crates/sdkwork-intelligence-sandbox-snapshot-authority` 已落地（契约对权威模型翻转授权）；快照引擎、存储后端与恢复流水线必须等各自的后续切片——真实 KVM 恢复证据在引擎切片落地前不可产生 |
| 无 Pause / Resume（含 fs-only 与 reboot-on-resume） | 设计级 | Provider trait 无 `pause`/`resume`；实现状态枚举无 `Paused` |
| 无 Auto Pause / Auto Resume（Idle 收敛） | 纯增量 | 依赖可观测事实组合，而非单一定时器 |
| 无构建缓存与层复用（`fromTemplate` 等价物） | 设计级 | 需要 Template + 三级存储分层 + 对等缓存协调 |

### P2 — 阻塞"Agent 真能在里面干活"

| 缺口 | 性质 | 说明 |
| --- | --- | --- |
| 无 Network Policy / Egress / Port 暴露运行时 | 设计级 | `REQ-2026-0014` 仅契约；`shared` 模式与端口暴露归属未定 |
| 无 Secret 注入与 Workload Identity | 设计级 | `REQ-2026-0025` 仅契约；值通道与 process projection 未批准 |
| 无 Metrics / OTel / 事件 runtime | 纯增量 | 契约已有，缺 exporter/worker/migration |
| 无 SDK 家族（Rust / TS / Python 同语义） | 设计级 | `apis/` 无权威 OpenAPI；需先有 internal-api 契约 |
| 无 MCP 执行面与 Skills | 设计级 | 仅传输级描述，无 `REQ-*`〔§3.4/3〕 |

### P3 — 平台与集成

| 缺口 | 性质 | 说明 |
| --- | --- | --- |
| 无 BYOC / 多区域 / 限额执行 | 设计级 | `REQ-2026-0026` 与 `0015`/`0016`/`0018` 均为 draft |
| 无 Code Interpreter / Desktop / Browser 能力面 | 设计级 | PRD 非目标明确 Browser 与 Computer Use 不在第一阶段 |
| 无性能基准套件与参考硬件基线 | 纯增量 | 所有性能数字都是工程目标，无测量则不能写入 Release Evidence |

### 操作面覆盖记账（70 / 71）

本节此前只回答"已枚举的 78 项对齐得怎么样"，不回答"E2B 的操作面是否枚举完整"。`specs/sandbox-e2b-capability-baseline.json` 的 `operationCoverage` 现在**逐操作**记账：捕获到的 71 个 OpenAPI operation 中，**70 个被某条矩阵行以 operationId 引用**，仅 1 个例外。

这个数字是**查出来的，不是假设的**。首轮测量报出 19 个"无行判定"，其中 18 个其实是**记账错误**——它们本就属于某条行判定的能力，只是没有作为证据挂上去：

| 曾报未判定的 operation | 实际归属行 | 说明 |
| --- | --- | --- |
| Templates REST 建 / 查 / 改 / 删 + 构建流水线 + 构建产物（15 个） | **行 26**（`e2b template init` / `build` / `deploy`） | 该行判定的正是 Template 的创建与构建生命周期：`postTemplates*`、`getTemplate`、`listTemplates*`、`patchTemplate*`、`deleteTemplate`、`postTemplateBuild*`、`getTemplateBuildStatus`、`getTemplateBuildLogs`、`getTemplateFile` 是这条能力的 REST 面 |
| `getTemplatesAlias` | **行 29**（Template tags / versioning / names） | alias 就是版本化命名机制，与 tags 同属一行 |
| `getEnvVars` | **行 1**（`Sandbox.create()` / 环境变量） | 环境变量能力的读取端点 |
| `getMetrics` | **行 65**（`getMetrics()`） | 该行已判 `listSandboxesMetrics` / `getSandboxMetrics`，聚合端点同属一族 |

剩余 1 个**确实没有行判定**，已在案登记：

| 未判定的 operation | 为什么没有行覆盖它 |
| --- | --- |
| `getHealth`（`GET /health`） | 控制面存活探针。E2B 并不把它作为沙箱能力对外承诺；本仓的对应面是 Service Host readiness（`REQ-2026-0009`），不在"沙箱能力行"的范围内 |

⚠️ **另一个教训：抽取口径写窄，赤字会凭空翻倍。** 首轮还用 `[A-Za-z0-9_]+` 抽 operationId，而 `filesystem.Filesystem.Stat`、`process.Process.Start` 这类 id **含点**，被静默丢弃 ⇒ 一度报出 **36** 个未覆盖，真值 19。任何"覆盖率 / 缺口数"结论，必须**先对抽取规则做正反例自检再报数**。

`node tools/check-sandbox-e2b-field-parity.mjs` 的第七条规则要求这 71 个 operation **恰好被计入一次**：要么被某条行的 `e2bFields` 以 `[operationId]` 引用，要么在上表带非空理由登记。**两个方向都红**：既未被引用也未被登记 = 红；既被引用又登记为未判定 = 红。将来补写行引用某 operationId 时，对应的 `unjudged` 条目必须删除，否则门禁立刻转红。

### 解锁路径（唯一路径，且是人工决策）

本仓不是"有些功能没做完"，而是**治理门禁未打开**。四条硬门禁互相依赖：

1. 35 份 `REQ-*` 中 13 份 `ready`（5 `accepted` / 17 `draft`）→ 其余逐份人工评审进 `ready`（2026-09-29 起 `REQ-2026-0028`、`REQ-2026-0019` 进入 `ready`，`REQ-2026-0030` 随后进入，`REQ-2026-0029` Template 权威于 2026-10-04 随 REVIEW-20261004 进入，`REQ-2026-0021` Workspace Runtime Transaction、`REQ-2026-0031` Snapshot/Fork 权威与 `REQ-2026-0032` Template Build 权威于 2026-10-05 分别随各自的 REVIEW 接受进入，`REQ-2026-0033` Instance Fast-Start Launch 权威于 2026-10-06 随 REVIEW-20261006 进入；`REQ-2026-0034` Worker 与启动执行权威同日登记并随 REVIEW-20261006 进入 `ready`）。
2. 39 份 `ADR` 中 23 份 `proposed`（16 份 `accepted`）→ 其余需 `accepted`（`ADR-20260924`、`ADR-20260730` 两份、`ADR-20261004` 三份、`ADR-20261005` 两份、`ADR-20261006` 六份已 `accepted`）。
3. 机器契约除已授权的 Local Host Boundary、Runtime Pool 控制面与 Template 权威模型（2026-10-04 切片落地）外全部未授权（24 份 `*.contract.json` 中 20 份 `implementationAuthorized: false`，另 `specs/sandbox-commercial-readiness.contract.json` 独立声明 `runtimeImplementationAuthorizationGranted: false`）→ 需人工评审签字后翻转。
4. 8 份契约声明的 127 个证据 id 中 125 个无产出者 → 需真实 runner 与人工评审闭合。

当前签字积压（机器读数）：28 份评审记录中 20 份为 `pending-human-review`，其中 **12 份被机器契约点名门控**（`REVIEW-20260730` Runtime Pool 与 Workspace Runtime Transaction 已分别于 2026-09-29、2026-10-05 随单一所有者结构化决策接受）。完整清单与 5 步签字程序见 [human-review-signoff-backlog.md](../../engineering/human-review-signoff-backlog.md)。

`node tools/check-sandbox-commercial-readiness.mjs` 输出 `NO-GO`：6 个交付切片 blocked、5 个缺 `ready` 契约、4 个跨仓权威 blocked。这是**预期行为**，不是缺陷；任何把它读成"就差一点"的解释都是错的。

## 5. 我们比 E2B 强的地方

这一节对决策同样重要：以下能力是本仓**已有**、E2B 公开文档中**没有等价承诺**的，属于应当保留而不是在追赶中丢掉的差异。

| 本仓能力 | 证据 | 为什么保留 |
| --- | --- | --- |
| 单写者 Lease + 单调 Fencing Token 防止双重活动所有权 | `crates/sdkwork-sandbox-provider-spi/src/identity.rs:97`（`SandboxFencingToken`）、`crates/sdkwork-intelligence-sandbox-service/src/service.rs`、`sandbox_session_lease` 表 | E2B 未公开等价机制。多控制器竞争下的 Provider 副作用去重是自建平台必须自证的 |
| 稳定 `sandbox_operation_sequence` + 恢复重放校验 + 幂等 ledger | `crates/sdkwork-intelligence-sandbox-service/src/model.rs:343`（`replay_sandbox_operation`）、`REQ-2026-0020` | 恢复时先重放 Create/Start/Stop/Destroy 并校验组合，非法组合关闭失败。E2B 不对外承诺这一层 |
| Tenant-scoped 加密的 Provider 恢复元数据 + 有界密钥轮换/重加密 | `crates/sdkwork-intelligence-sandbox-repository-sqlx/src/encryption.rs`、`REQ-2026-0006` | 已有候选实现**与测试**，是本仓少数可点的实现面 |
| Provider 无关 SPI + fail-closed Capability/IsolationAssurance 协商 | `crates/sdkwork-sandbox-provider-spi/src/provider.rs:55`（`satisfies_sandbox_requirements`）、`crates/sdkwork-sandbox-provider-spi/src/capability.rs:2`（`RuntimeCapability`） | 禁止静默降级到更弱隔离；E2B 是单一 microVM 层，不存在这层协商 |
| 显式运行模式分层（Shared / Namespace / MicroVM）+ 禁止回退 | `docs/product/prd/PRD-runtime-execution-model.md` 第 2 节 | 成本分层能力；E2B 只有一种隔离强度 |
| 数据驻留与恢复 Gate（Local `device-local-persistence` / Cloud region tuple） | `REQ-2026-0022`、`REQ-2026-0026` | 企业私有化与合规场景的硬要求 |
| 工作区业务权威在 `sdkwork-agents`，Sandbox 只拥有运行投影 | `REQ-2026-0004`、`ADR-20260728-agents-workspace-and-sandbox-attachment-ownership` | `Workspace ≠ Sandbox` 不等式：销毁执行环境不连带销毁用户数据 |
| 跨仓不可变 Release Set 与多维兼容矩阵 | `REQ-2026-0027` | 四仓联合发布的可追溯性 |
| 127 个证据 id 的机器可读注册表 + 双向漂移门禁 | `specs/sandbox-real-evidence-registry.json`、`tools/check-sandbox-evidence-traceability.mjs` | 把"声称完成"与"有证据"分开，是本仓最重要的自证机制 |

在这些维度上，本仓的设计**比 E2B 更严**。问题不在设计，在于**没有一行运行时代码把它们跑起来**。

## 6. 复核方式

```bash
node tools/check-sandbox-e2b-parity-matrix.mjs
node tools/check-sandbox-e2b-field-parity.mjs
node tools/check-sandbox-requirement-traceability.mjs
node tools/check-sandbox-evidence-traceability.mjs
node tools/check-sandbox-human-review-signoff.mjs
node tools/check-sandbox-commercial-readiness.mjs
cargo test --workspace
node --test tests/contract/*.test.mjs
```

`check-sandbox-e2b-parity-matrix.mjs` 证明本文档**内部自洽**（标记词汇、行号与形状、状态格、census 分区、`REQ-*`/`ADR-*` 可解析，以及第 3.2 节每条空档的性质与取证方向）；`check-sandbox-e2b-field-parity.mjs` 证明本文档**确实读过基准**（78 行逐行的 E2B 字段级证据、来源 provenance、与本文档逐行 join、`基准仅索引` 棘轮、71 个 operation 的覆盖记账，以及本文档自己声明的用例数——契约数逐文件重算、Rust 读数与命令一起落盘后比对）。前者全绿时后者仍可能红——那正是"census 加得起来、却全压在页面标题上"的形态。反过来，后者无法保证前者：基准全绿而第 3.2 节写过一句不存在的"零需求承载"，就是本轮实际发生的事。

全局标准在 `../sdkwork-specs/` 下保持权威，本分片只引用不复制。
