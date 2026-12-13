# 类似项目的代码组织调研（Ariadne 对照）

> 调研时间 2026-10-07/08，分支 `feat/ariadne-agent`。
> 范围：5 个族、19 个仓库 + 官方文档（Cargo / Tauri / Vue / FSD）。
> 目的：回答「同类项目把代码放哪、边界怎么强制」，并对照 Ariadne 现状给出**分级**建议。
> 本文是**调研结论**，不是已经落地的约定；采纳后再改写进 [AGENTS.md](../AGENTS.md)。
>
> **落地状态（2026-10-08）**：A1、A2、A3a（只把声明收敛到根，`path → git + rev` **未切**）、
> A5 已落地并逐条注入违规验证；A4（迁移目录）与 A3 的切换待做——这两项有真实数据/构建风险，
> 见 §5 里的前置条件。
> B 级：B1、B2、B4、B5、B7 已落地；B3 只做了字段级镜像检查（生成式改造未做）、
> B6 未做——两项的原因见 §0「下次动到时做」下面的说明。

## 0. 结论先行

### 立即做（低成本、可独立回滚、证据一致）

| # | 动作 | 解决什么 | 依据 |
|---|------|----------|------|
| A1 | 删 `crates/addons`；`members` 改 `["crates/*", "src-tauri"]` | 模板遗留空壳已在制造 edition 漂移（2024 vs 2021） | matklad / Cargo 官方 Recommendation；5 个头部 workspace 无一保留空 crate |
| A2 | 加 `[workspace.package]` + `[workspace.lints]` + `rust-toolchain.toml` | Rust 侧唯一被头部仓库普遍采用的**可自动化**约束，Ariadne 全缺 | rust-analyzer / uv / zed / bevy / nushell 五家全有 |
| A3 | `cos` 依赖收敛到 `[workspace.dependencies]` 一处；切 `git + rev`，开发期联动改走根 `[patch]` | 裸 path 只有原作者这台机器能构建；两份 manifest 手写同一份 feature | Cargo Book「Multiple locations」/「`[patch]` 只在根生效」；zed 的 fork 全用 `git+rev` |
| A4 | 建 `db/migrations/NNNN_*.sql` + `user_version` 推进 + 版本化 fixture | 现在只有 `CREATE TABLE IF NOT EXISTS` + 2 条 `ADDED_COLUMNS`，新装/老装 schema 会分叉且无法检测 | AppFlowy 32 个迁移 / AFFiNE 123 个 / logseq 编号 SQL；唯一反例 SiYuan 正靠「忽略 ALTER 报错」掩盖 |
| A5 | 加固 `scripts/check-layers.mjs`；新增 Rust 侧结构断言脚本；加最小 CI | 「文档里的规则没人核对，检查会」；前端检查有 3 个静默失效点，Rust 侧完全无检查 | rig `xtask` + `dependency_graph.rs`；logseq 每库一条 CI；Ariadne 仓库当前**无 `.github/`** |

### 下次动到时做（收益确定但需要触碰代码）

| # | 动作 | 触发时机 | 状态 |
|---|------|----------|------|
| B1 | 消解 `mod.rs` 规则与装配入口的自相矛盾 | 下次改 `cli/` 或 `agent/` 时 | ✅ 已做（8 个文件抽出去，`mod.rs` 合计 1565 → 448 行） |
| B2 | `graph/` 的「零 IO」用脚本断言，DB→graph 转换放 `db/` 侧 | 下次改图谱时；暂不拆 crate | ✅ 已做（实测只有 std+serde，脚本已断言） |
| B3 | `src/shared/types.ts` 由 Rust 类型生成（ts-rs），CI 断 diff | 下次改 IPC 字段时 | ⏳ 半做：**字段名 + 字段类型**两级镜像检查已上（21 个类型配对、当天抓到 2 处漂移）；**生成式改造未做** |
| B4 | `prompts/manifest.toml`（段 id / 所属线 / order / 角色段） | 下次增删提示词段时 | ✅ 已做（+ 4 条交叉校验单测） |
| B5 | JSONL 事实源加版本 + 版本化读取 | 下次改会话/检查日志格式时 | ✅ 已做（检查日志逐条带版本；会话日志 cos 原本就有版本头） |
| B6 | LLM 请求体录制夹具 + 请求边界断言 | 下次改 `llm.rs` / 提示词结构时 | ⏳ 未做：缺注入接缝（见下） |
| B7 | `docs/adr/` 沉淀既定决策 | 随下次决策一起写 | ✅ 已做（ADR-0001~0008 + 索引） |

**B3 为什么只做了一半**：ts-rs 12 实测可装可编，但 26 个镜像类型分布在 3 个 crate
（17 个在 `ariadne-pipeline`、2 个在 `src-tauri`、7 个是前端独有或来自 cos），
且 `i64 → bigint`、`HashMap → Record`、`Option → null` 这些映射要逐字段决定语义
（改错会静默改变 IPC 契约）。所以先用**零依赖的两级镜像检查**兜住绝大多数漂移：
`scripts/check-types-mirror.mjs` 按名字配对（含 `ALIASES` 里的改名镜像），同时比对
**字段名**与**字段类型**（`String→string`、整数→`number`、`Option<T>→T | null`、
`Vec<T>→T[]`、`HashMap<String,V>→Record<string,V>`）；归一化不了的组合只提示不报错。
当前 21 个类型配对、0 条未判定。生成式改造（真正消灭手写镜像）仍留给单独一轮。

**B6 为什么没做**：`check_turn` / `chat_turn` 内部直接 `req.llm.build_adapter()` 建适配器，
没有注入点——要断言「请求体边界」得先给这两条线加一个适配器接缝（`AgentSetup` 已经收
`Arc<dyn LlmAdapter>`，但线自己的入口没开放）。这是接口改动，不属于「顺手做」。

### 明确不做

| # | 不做 | 理由 |
|---|------|------|
| C1 | 引入 FSD 七层 / Steiger / `eslint-plugin-boundaries` | Ariadne 现有四层是 FSD 规则的**子集**，无违规；仓库无 ESLint，配置+CI 成本远大于收益 |
| C2 | 按 provider / 领域子域继续拆 crate | 六家 agent 框架里 provider 一律留在 crate 内用 feature 开关；拆 crate 的门槛是**重依赖/独立发布/跨语言边界**，不是概念数量 |
| C3 | 抽 facade crate / public API barrel | 无外部消费者；FSD 自己列了 barrel 的三条反证 |
| C4 | 抄 yaak 的「单一 `rpc` 命令 + `{cmd,payload}` 信封」 | 它存在的前提是有 5 个宿主共用命令表；Ariadne 只有一个宿主，只会换来动态派发与类型丢失 |
| C5 | 前端改回「按文件种类横切」 | 那正是 yaak 247 个 `components/` 要治理的问题；想要更强边界时正确动作是**升级成 package**，不是拆平 |
| C6 | 用「行数上限」当行业惯例对外表述 | 19 个被调研仓库**无一**有行数上限约定；保留它（对 agent 有用），但应降级为提示信号 |

---

## 1. 调研范围与方法

### 1.1 选样（为什么是这五族）

| 族 | 代表仓库 | 与 Ariadne 的关系 |
|----|----------|-------------------|
| Rust agent 框架 / 运行时 | goose、rig、swiftide、AutoAgents、rmcp、graniet/llm | 同一问题域：agent 装配、工具面、provider、提示词、驱动器 |
| Tauri 桌面 AI 应用 | yaak、jan、opencode、opcode、chatbox、官方模板 | 同一技术栈：`src-tauri` + Web 前端 + 独立 Rust crate |
| 本地优先知识图谱应用 | AppFlowy、SiYuan、Logseq、AFFiNE | 同一数据形态：图谱/树 + 本地库 + 前端渲染分离 |
| 大 Rust workspace | rust-analyzer、uv、zed、bevy、nushell | 同一工程形态：多 crate、分层、测试与 lint 策略 |
| 前端 Vue/TS 分层 | FSD、bulletproof-react、Vue 官方 | Ariadne 前端四层的直接对标 |

### 1.2 取数方式与证据分级

- `web_search` 本次不可用（无 API key），改直接抓取：GitHub REST `contents`/`search`、`raw.githubusercontent.com`、`codeload` tarball、`git clone --depth 1 --filter=blob:none --no-checkout` 浅克隆。
- 本机 IP 中途触发 GitHub 限流（`core 0/60`），部分目录未取到 → 已逐条记入 §6「未验证项」。
- Ariadne 侧数据全部为**本地实测**：`cargo metadata`、`cargo test --workspace`、`vue-tsc --noEmit`、`node scripts/check-layers.mjs`、`wc -l`、`grep`、`git -C ../cos rev-parse`。
- 证据分级：**逐字原文/实测** > **文件名或目录清单级** > **推断**。本文只把第一类当结论用，第三类显式标注。

---

## 2. 五个族的结构快照

### 2.1 Rust agent 框架 / 运行时

| 仓库 | crate 数 | 切分维度 | 关键事实 |
|------|---------|----------|----------|
| goose（`aaif-goose/goose`，55k★） | 15 | 发布边界 + 运行时角色 | 契约 crate `goose-provider-types` 断环；**61 个 provider 文件全在 `goose/src/providers/`**，不拆 crate；`agents/state_machine/ops_*.rs` 一个 op 一个文件；prompt 是数据（`prompts/*.md`） |
| rig（`0xPlaygrounds/rig`，8.8k★） | 28 | 契约 core + 重依赖 companion | `rig-core` 只放契约与纯 HTTP provider，向量库/本地推理/传输各自成 crate；`providers/registry.rs` 用 `OPENAI_DIALECTS` 表驱动；**强制 sibling `tests.rs`，CI `xtask check-test-layout`**；`rig-cassette` 录制回放 |
| swiftide（789★） | 10 | 管线角色 | **20+ 集成塞进一个 `swiftide-integrations` + feature gate**；`*.prompt.md` 就地放在使用模块旁，tera 渲染 |
| AutoAgents（761★） | 11 | 能力层 + 重依赖 | 11 个 provider 全在 `autoagents-llm` 用 feature 开关，只有 qdrant/llamacpp/mistral-rs 单独成 crate；工具运行时可替换（`tool/runtime/{mod,wasm}.rs`） |
| rmcp（`modelcontextprotocol/rust-sdk`，4.0k★） | 2 | 运行时 vs 宏 | 其余按协议角色（`model/` / `handler/` / `service/` / `transport/`）切模块；`DEPENDENCY_POLICY.md` 强制 feature 化 |
| graniet/llm | 1 | — | **单 crate 装 14 个 provider**；`providers/openai_compatible.rs` 方言复用；横切用同 crate 装饰器（`resilient_llm/`、`validated_llm/`） |

**本族最重要的一条**：**没有任何一家把 provider 拆成 crate**。拆 crate 的触发条件是重依赖隔离（candle/onnx/向量库）、独立发布、或跨语言/wasm 边界。

### 2.2 Tauri 桌面 AI 应用

- **yaak**（本族范本）：`crates/`（20 个，注释 "no Tauri dependency"）／`crates-tauri/`（8 个）／`crates-cli/`／`crates-server/`。Tauri 根不在 `src-tauri/` 而在 `crates-tauri/yaak-app-client/`。全 app **只有一个 `#[tauri::command]`**（`rpc_ext::rpc`），契约在 `yaak-rpc-schema` + 365 处 `#[ts(export)]` 生成 TS。验证手段：`cargo check -p <crate>`。
- **jan**（Tauri v2 + 多 crate）：`src-tauri/src/core/<领域>/{commands,models,helpers,tests}.rs` 是本族**最规整的模板**；命令用全限定路径集中登记；独立 `utils` crate + 7 个 Tauri 插件 crate；CLI 故意不进 workspace（注释解释了 tauri-cli 无条件打包 `[[bin]]` 的坑）。
- **opencode**：`Schema → Core/Protocol → Server` 单向，Client 永不依赖 Core/Server；**37 个 package** 本身就是边界。
- **opcode**（原 claudia，**反例**）：`commands/` 按领域一文件，但 `claude.rs` 2342 行、`agents.rs` 1996 行，SQL 与业务分支直接写在 command 里；`lib.rs::run()` 是空壳而真正 builder 在 `main.rs`，另有第二入口 `web_server.rs`。
- **官方模板**：命令写在 `lib.rs`、`main.rs` 只调 `run()`、`capabilities/` 是权限目录；官方明确允许 `src-tauri/` 作为 Rust workspace 成员。

### 2.3 本地优先知识图谱应用

| 项目 | 内核 ↔ UI 边界 | 图谱/树纯逻辑 | 迁移 |
|------|----------------|---------------|------|
| AppFlowy | 同进程 FFI（`staticlib`）+ 每 crate `Flowy.toml` + codegen 出 Dart/TS | 独立 crate（`flowy-document`/`flowy-folder`） | `flowy-sqlite/migrations/`（32 个时间戳目录）+ `embed_migrations!` |
| SiYuan | **独立进程 + HTTP/WS** + `apicontract/` 生成 `index.d.ts` 与 `schema.json` | 独立包 `kernel/treenode/`（引擎参数注入） | ❌ 无迁移目录，DDL 内联 + 「列已存在会报错，忽略」 |
| Logseq | 独立库工程 + 每库一条 CI + worker 线程 | 独立库 `deps/outliner/`，UI 侧 `modules/outliner/tree.cljs` 是薄转发 | `db-sync/worker/migrations/000N_*.sql` + `.transit` 版本夹具 |
| AFFiNE | napi + workspace 包边界 | 模块内 `entities/`（`modules/<domain>/` 八件套） | `server/migrations/`（123）+ 数据回填迁移独立一层 + 快照测试 |

### 2.4 大 Rust workspace

- Cargo 官方明文推荐：**成员平铺 `crates/` 并用 glob**（`members = ["crates/*"]`，"minimizes churn"）；`[workspace.package]` / `[workspace.dependencies]` / `[workspace.lints]` 三张表做单点声明；**只写 `path` 的依赖不允许上 crates.io**。
- rust-analyzer 的 `architecture.md` 是**codemap 范本**：逐 crate 一节 + 加粗的 **Architecture Invariant** / **API Boundary**（例如「tests 不依赖任何外部资源」）；`lib/` 专门隔离「会发布且守 semver」的库。
- uv 的 `crates/README.md` 是 crate 级 codemap；`uv-types` 的存在理由逐字写着 "Shared traits for uv, **to avoid circular dependencies**"，实现在 `uv-dispatch` —— 与 Ariadne 的 `DomainView` 接缝**同构**。
- matklad：大仓库要**平铺不要嵌套**（Cargo 命名空间本身是平的）；**`ARCHITECTURE.md` 只写不常变的东西**，点名模块但**不给链接**；集成测试收敛成**单个** `tests/main.rs`。
- **行数上限**：19 个仓库与全部官方文档中**没有任何一处**规定源文件行数上限。

### 2.5 前端 Vue/TS 分层

- **Vue 官方不规定 `src/` 分层**，只规定组件/composable 命名（`useXxx`、多词组件名、SFC 文件名统一风格）。`composables/` 目录是社区约定。
- **FSD**：7 层，依赖严格向下，同层 slice 禁止互引；**app 与 shared 例外**（无 slice，segment 之间可自由引用）。官方明确「不必用满所有层」「现有架构不痛就别换」。`segments-by-purpose` 规则点名 `components`/`hooks`/`types` 是坏名字。
- **bulletproof-react**：只有 3 档阶梯 `shared → features → app`，禁止跨 feature 引用，**不鼓励 barrel**（Vite tree-shaking）。比 FSD 轻在：无 layer 概念、无 public API 强制、feature 内目录可自由裁剪。
- 两家的边界强制都靠 ESLint（`import/no-restricted-paths` / Steiger），Ariadne 靠自写零依赖脚本。

---

## 3. 跨族共识（10 条）与 Ariadne 现状

| # | 模式 | 支持项目 | Ariadne 现状 |
|---|------|----------|--------------|
| 1 | 边界靠**技术机制**（进程 / crate / worker / 包），不靠文档约定 | SiYuan、AppFlowy、logseq、AFFiNE、yaak、jan | ✅ Rust 侧靠 crate 边界；前端靠脚本 |
| 2 | 契约层单独立，且**可被两侧依赖**以断循环 | goose、rig、uv（`uv-types`）、yaak（`rpc-schema`）、SiYuan（`apicontract`） | ✅ `DomainView` 接缝已是同一手法 |
| 3 | TS 类型是**生成物**，不是手写镜像 | yaak（ts-rs）、SiYuan（Go→d.ts）、opencode（强制 codegen）、jan（OpenAPI） | ❌ `src/shared/types.ts` 手写，仅靠提醒同步 |
| 4 | 拆 crate 看**边界**（重依赖/独立发布/跨语言），不看概念数量 | 六家 agent 框架一致 | ✅ 15k 行 2 个自有 crate，属保守而非过度 |
| 5 | 前端按**功能纵切**；要更强边界时就升级成 package | bulletproof-react、FSD、chatbox、yaak | ✅ 四层纵切；升级路径 = 把 `shared/` 提升为 package |
| 6 | prompt 是数据、且顺序可审计 | goose、swiftide、Ariadne | ✅ 但缺 manifest 校验（B4） |
| 7 | 存储迁移必须显式、可重放、带版本夹具 | AppFlowy、AFFiNE、logseq | ❌ 只有 `CREATE TABLE IF NOT EXISTS` + 补列 |
| 8 | **录制回放 + 请求边界断言**是 provider 级证据金标准 | rig（cassette）、goose（mcp_replays） | ⚠️ 有 `fixtures/`，未用于 LLM 请求体 |
| 9 | 目录规则尽量写成**可执行检查**（xtask / CI / 断言脚本） | rig、logseq、bulletproof-react | ⚠️ 前端有，Rust 侧无 |
| 10 | 结构决策写进 `AGENTS.md` / ADR / codemap，且**容忍文档落后** | ra、uv、logseq（22 篇 ADR）、rig、goose | ✅ `AGENTS.md` + `docs/`；无 ADR |

---

## 4. Ariadne 现状体检（全部本地实测）

### 4.1 规模与依赖

```
workspace 成员 4：crates/addons · crates/ariadne-agent · crates/ariadne-pipeline · src-tauri(ariadne-desktop)
依赖图：ariadne-desktop → {ariadne-agent, ariadne-pipeline}
        ariadne-pipeline → {ariadne-agent, cos}
        ariadne-agent   → cos                    无环、无反向边
Rust：130 个 .rs，14,980 行    前端：src/ 四层，4 个功能纵切
测试：cargo test --workspace 126 passed（本次实测）
     vue-tsc --noEmit 0 错 · pnpm check:layers 通过
```

- 文件 >300 行：**3 个**（`driver/turn.rs` 395、`tools/web.rs` 316、`db/types.rs` 302）；>500 行：**0 个**。
- 前端超软限：`App.vue` 309、`shared/types.ts` 339、`useLearningState.ts` 305、`useGraphCanvas.ts` 304。
- 测试风格：内联 `#[cfg(test)] mod tests {}` **39 处**，文件式 `mod tests;` **6 处**，`tests*.rs` **7 个**，无顶层 `tests/`。
- 工具链：**无** `rust-toolchain.toml` / `clippy.toml` / `rustfmt.toml` / `.cargo/`；**无** `.github/`（无 CI）。
- `Cargo.toml`：`[workspace.dependencies]` 为空，**无** `[workspace.package]`、**无** `[workspace.lints]`。

### 4.2 已经做对、且有外部背书的

1. **`DomainView` 接缝**（形状在能力层、`SnapshotView` 实现在领域层）= uv 的 `uv-types` + `uv-dispatch`，也是 goose/rig 的「契约 crate 断环」。应作为范式保留。
2. **装配只有一个入口** `agent::assemble_agent` = 六家 agent 框架的共同做法（配置/注册表集中）。
3. **提示词是数据 + 显式顺序** = goose / swiftide 同档，且「段 + order」可审计性比 swiftide 的「就地存放」更好。
4. **Rust 侧依赖方向被 cargo 强制**（`crates/*` 不依赖 Tauri），比只写文档强。
5. **前端 `check:layers` 在本样本中没有对标物**（yaak/jan/opencode 都只有文档或一句 AGENTS.md）。不要因为别人不做而放弃。

### 4.3 缺口（按痛感排序）

| 缺口 | 实测证据 | 后果 |
|------|----------|------|
| 无迁移机制 | `db/mod.rs` 只有 `CREATE TABLE IF NOT EXISTS` + `ADDED_COLUMNS`（2 条）+ `ensure_columns` | 新装与老装 schema 会分叉；改列无路径 |
| 无 Rust 侧结构检查 | `scripts/` 只有 `check-layers.mjs`、`cdp.mjs` | 「`mod.rs` 只声明」「300/500 行」「依赖单向」全靠自觉 |
| 无 CI | 无 `.github/` | `cargo test` / `vue-tsc` / `check:layers` 没有自动门 |
| `mod.rs` 规则自相矛盾 | 20 个 `mod.rs` 合计 1,565 行；`cli/mod.rs` 265、`chat/trunk/mod.rs` 260、`agent/mod.rs` 239（含 `assemble_agent` —— 文档另一条又要求它是唯一装配入口） | 规则必然被违反，且违反者是文档自己要的 |
| `addons` 空壳 | `cargo new` 模板 `add(2,2)`；edition 2024（其余 2021）；无任何成员依赖它 | 制造漂移 + 「往里放东西」的错误信号 |
| ~~`cos` 裸 path 依赖~~ **已修（2026-10-09）** | 原状：两个 manifest 各写一遍 `path = "../../../cos"` | 现为根 manifest 单点 `git + rev`（cos-rs @ `53bda7a`）+ `Cargo.lock` 锁死；换机器/CI 不再要求同级目录 |
| TS 类型手写镜像 | `shared/types.ts` 339 行，37 个文件引用 | 改 Rust 忘改 TS 是必然而非偶然 |
| 无 lints / 无 toolchain | 见 4.1 | 混 edition（2021/2024）；lint 策略为零 |
| 无 ADR | 决策全在 `AGENTS.md`（已 10.5KB 且仍在长） | 决策上下文与当前约定混在一起，越读越贵 |
| 已知偏差 | `shell/{lightweight.rs,window/*}` 经 `Handle::global()` 取 `AppHandle`（2 个文件） | 已记录在案，属未偿还的旁层依赖 |

---

## 5. 建议明细

### A1 删 `crates/addons`，`members` 改 glob

- **动作**：删除目录；根 `Cargo.toml` 改 `members = ["crates/*", "src-tauri"]`（`src-tauri` 不在 `crates/` 下，不能只写 glob）。
- **证据**：matklad《Large Rust Workspaces》——平铺 + trivial 拆分意味着空壳不省未来成本；Cargo Book 明文 Recommendation 用 glob；6 个 agent 框架仓库无一保留空 crate。
- **验收**：`cargo test --workspace` 变为 **125 passed**（成员数 4 → 3，`addons` 自带的那个 `add(2,2)` 模板测试随之消失）。

### A2 workspace 级三张表 + 工具链钉死

- **动作**：`[workspace.package]`（edition / rust-version / license / authors）、`[workspace.lints]`（先只开 `unsafe_code`、`unreachable_pub`，clippy 的 `correctness`/`perf` 为 deny，避免一次引入大量告警）、成员加 `[lints] workspace = true`；加 `rust-toolchain.toml`。
- **后续（2026-12-12）**：`unreachable_pub` 改为 `allow`——它逼着 `pub` 退化成 `pub(crate)`，与「可见性只有 `pub` / 私有两种，曝光由模块树与 re-export 决定」的口径冲突；原因写在根 `Cargo.toml` 注释里。
- **证据**：ra（`unreachable_pub`）、uv（`unsafe_code` + pedantic 再逐条 allow）、nushell（`unwrap_used = "deny"`）、bevy、zed 五家全有 `[workspace.package]` + `[workspace.lints]`。
- **注意**：Cargo 目前**不支持按 crate 覆盖 workspace lints**（rust-lang/cargo#13157），示例/测试代码会一起吃到规则，起步要保守。
- **验收**：`cargo clippy --workspace` 在选定规则集下无 error。

### A3 `cos` 依赖收敛 + `git + rev` —— **已落地（2026-10-09）**

- **动作**：根 `[workspace.dependencies]` 单点声明，成员用 `cos.workspace = true`；形态从 `path` 切到 `git + rev`；开发期联动用根 `[patch."https://github.com/Yoak3n/cos-rs.git"]`（不提交）。
- **落地事实**：Rust 线快进推到 **`https://github.com/Yoak3n/cos-rs.git`** 的 `main`（`c0f6f1f..e3401a4`，随后 `53bda7a` 一次 `cargo fmt --all` 把 CI 的 fmt 门修绿——格式漂移在 e3401a4 上就已存在）；根 `Cargo.toml` 改为
  `cos = { git = "https://github.com/Yoak3n/cos-rs.git", rev = "53bda7ae27b746d6ab9ae538bce20db6e0e0d756", default-features = false, features = ["llm-adapters"] }`；
  `Cargo.lock` 里 14 个 `cos-*` package 全部来自该 git source（不再有 path source）；CI 的同级 clone 步骤已删。
- **证据**：Cargo Book——`path` 不做目录遍历、不锁内容、只写 path 的依赖不允许上 crates.io；`git` 的 commit 被 `Cargo.lock` 锁定；`[patch]`/`[profile]` **只在根 manifest 生效**（成员里写了会被静默忽略——这也会影响 cos 自己的 `[patch.crates-io]`）；zed 对全部 fork 依赖都用 `git + rev`。
- **前置（已查清）**：旧仓库 `github.com/Yoak3n/cos.git` 的 `main` 是 **TypeScript/cordis 重写**（`packages/*.ts`、pnpm，**无 Rust**），与 Rust 线**无共同祖先**——`git merge-tree` 直接 `refusing to merge unrelated histories`，`git diff` 是 252 文件 / 160 add-add / 90 delete，**不存在可合并的「两条线」**。Rust 线的家是 `cos-rs`；本次不合并、不动 cos.git，只把 Rust 线快进推到 cos-rs `main`。
- **验收**：删掉同级 `../cos` 目录后 `cargo build -p ariadne-pipeline` 仍能拉取并通过。

### A4 SQLite 迁移目录

- **动作**：
  ```
  crates/ariadne-pipeline/src/db/
  ├── migrations/0001_init.sql       # 现有 11 张表 DDL（从 db/types 抽取，docs/db-schema.sql 仍是唯一来源）
  ├── migrations/0002_add_<col>.sql  # 现有 ADDED_COLUMNS 的两条转正
  ├── migrations.rs                  # include_str! 打包 + PRAGMA user_version 推进 + 失败回滚
  └── schema.rs                      # 表/列名常量（供白名单校验用）
  fixtures/db/v001_seed.db.zip       # 数字前缀 = 版本
  ```
- **证据**：AppFlowy `flowy-sqlite/migrations/`（32 个 + `embed_migrations!` + `run_pending_migrations`）、AFFiNE（123 个 + 数据回填迁移独立一层 + 快照测试）、logseq（编号 SQL + `.transit` 版本夹具）；SiYuan 是唯一没有迁移目录的，代价是内联 `ALTER TABLE` 并「忽略列已存在报错」。
- **验收**：三条测试——① 空库 `init()` → 11 表 + `user_version`；② `v001_seed.db.zip` 打开 → 迁移 → 数据未丢；③ `init()` 连跑两次幂等。

### A5 检查与 CI

- **动作 a**：加固 `scripts/check-layers.mjs`（已随 Tauri 前端删除）（约 15 行）：import 正则同时接受单/双引号（现在只认双引号，一旦有人写单引号就静默放行）；补 `app → dev`、`dev → app/root` 两条规则；出现 `@/`、`~/` 别名就报错提示先更新脚本（现在无别名，但引入别名后检查会整体失效）。
- **动作 b**：新增 `scripts/check-rust-layers.mjs`（零依赖，几十行）：断言 `ariadne-agent` 不出现 `ariadne_pipeline`、`crates/*` 不出现 `tauri`、`graph/` 不出现 `rusqlite`/`tauri`、无 `.rs` 超过 500 行、`mod.rs` 超过阈值时告警。
- **动作 c**：`.github/workflows/ci.yml`：`cargo test --workspace` + `cargo fmt --check -p ariadne-agent -p ariadne-pipeline -p ariadne-desktop`（cos 已切 git 依赖，`--all` 不再连坐外部仓库；保留显式 `-p` 只为命令自解释）+ `cargo clippy` + `vue-tsc --noEmit` + `vite build` + `node scripts/check-rust-layers.mjs` + `pnpm check:layers`。
- **证据**：rig（`xtask check-test-layout`、`check-packaging`、`tests/core/dependency_graph.rs`）、logseq（每库一条 workflow）、bulletproof-react（ESLint zones）。
- **验收**：故意引入一条 `core → app` 的 import 与一条 `graph/` 里的 `rusqlite`，两个脚本都要报错。

### B1 `mod.rs` 规则二选一

- **数据**：20 个 `mod.rs` 1,565 行；超标 4 个（`cli/mod.rs` 265、`chat/trunk/mod.rs` 260、`agent/mod.rs` 239、`check/mod.rs` 238）。其中 `agent/mod.rs` 承载 `assemble_agent`，而同一份文档又要求它是唯一装配入口。
- **选项 a**（推荐，churn 小）：把规则精确化为「`mod.rs` 不承载**可独立测试的业务逻辑**；声明、re-export、装配与 clap 定义可以」，并把 `agent/mod.rs` 写成认可的例外。
- **选项 b**：clap 定义挪到 `cli/cli.rs`、装配挪到 `agent/assemble.rs`，让规则字面成立。
- **证据**：Rust Book 对 `mod.rs` 只是「older style, still supported」；matklad 的批评点是**同一仓库两种风格不一致**，不是 `mod.rs` 本身。真正的可操作结论是「同一仓库只用一种」。

### B2 `graph/` 的零 IO 边界

- **现状**：`graph/` 只依赖 serde（实测无 `rusqlite`/`tauri` 导入），但同 crate 内随时可以反向摸到。
- **动作（保守版，先做）**：`graph/` 只依赖 serde + std；DB 行 → 领域类型的 `impl From<DbRow>` 放在 `db/` 侧（单向 `db → graph`）；A5 的脚本加 grep 断言。
- **动作（触发条件满足后再做）**：独立 `crates/ariadne-graph`。触发条件（任一）：第二个 crate 需要图谱类型 / `graph/` 超过 8 个文件 / 需要「离线重放图 JSON」的夹具。
- **证据**：logseq `deps/outliner`、SiYuan `kernel/treenode/`、AppFlowy `flowy-document`/`flowy-folder` 都是独立包，且都**参数注入外部引擎**（`NodeHash(node, tree, luteEngine)`）；对标之下 Ariadne 的 15k 行规模还不到必须拆的点（拆 crate 门槛见 A1 依据）。

### B3 前后端类型同步

- **动作**：给 IPC DTO 加 `ts-rs`（或 typeshare）导出，生成到 `src/shared/types.generated.ts`，CI 里 `git diff --exit-code` 断漂移；`shared/types.ts` 逐步瘦成「手写补充 + re-export」。
- **证据**：yaak（`yaak-rpc-schema` + 365 处 `#[ts(export)]` + 生成文件头 "Do not edit this file manually"）、SiYuan（`apicontract` 生成 `index.d.ts` 与 `schema.json`，不支持的类型直接失败、禁止 `any` 兜底）、opencode（禁止手改 `src/generated`）、jan（`openapi.json`）。四家全部淘汰手写镜像。
- **风险**：`shared/types.ts` 337 行被 37 个文件引用，需分模块迁移，一次一个领域。

### B4 `prompts/manifest.toml`

- **动作**：每段声明 `id / 所属线 / order / 是否必选`，`src/prompts.rs` 只做加载与校验（现在顺序硬编码在 Rust 里，增删段没有检查）。
- **证据**：AppFlowy 的 `Flowy.toml` 是「声明式清单 + codegen 消费」的最近样本；goose/swiftide 的 prompt 加载也都有集中管理层。

### B5 JSONL 事实源版本头

- **动作**：会话/检查 JSONL 首行加 `{"v": N}`（或 sidecar），配 `fixtures/jsonl/v001_*.jsonl`。
- **证据**：Ariadne 有三种存储（SQLite / JSONL 事实源 / 会话目录），AppFlowy 对 `flowy-sqlite` 与 `flowy-sqlite-vec` **各配一套迁移**——多存储源各自需要版本化。

### B6 LLM 请求边界录制夹具

- **动作**：把一次真实调用的**请求体 + 响应**录进 `fixtures/`，断言**请求体**而不只是响应。
- **证据**：rig `tests/README.md` 逐字——"Recorded provider traffic is the default evidence"、"Assert on the request boundary too"、"**Never weaken a cassette to make it pass**"；goose 有 `mcp_replays/`。反例是 graniet/llm：provider 测试要真实 key，没 key 就 skip。

### B7 `docs/adr/`

- **动作**：把已经在 `AGENTS.md` 里的既定决策落成 ADR：`ariadne-desktop` 包名 vs `ariadne` 二进制、禁 `base/`、装配单入口、`prompts` 是数据、校验器分层。
- **证据**：logseq `docs/adr/` 22 篇是唯一有 ADR 的调研对象；matklad 的 ARCHITECTURE.md 实践强调「显式写出架构不变量，因为很多不变量是**某种东西的缺席**，光读代码推不出来」。

---

## 6. 来源与未验证项

### 6.1 主要一手来源

- Cargo：<https://doc.rust-lang.org/cargo/guide/project-layout.html>、<https://doc.rust-lang.org/cargo/reference/workspaces.html>、<https://doc.rust-lang.org/cargo/reference/specifying-dependencies.html>、<https://doc.rust-lang.org/cargo/reference/features.html>
- Tauri：<https://v2.tauri.app/start/project-structure/>、<https://v2.tauri.app/develop/calling-rust/>、<https://v2.tauri.app/develop/state-management/>
- Vue：<https://vuejs.org/style-guide/>、<https://vuejs.org/guide/reusability/composables.html>
- FSD：<https://feature-sliced.design/docs/reference/layers>、<https://feature-sliced.design/docs/reference/slices-segments>
- bulletproof-react：<https://raw.githubusercontent.com/alan2207/bulletproof-react/master/docs/project-structure.md>
- matklad：<https://matklad.github.io/2021/08/22/large-rust-workspaces.html>、<https://matklad.github.io/2021/02/06/ARCHITECTURE.md.html>、<https://matklad.github.io/2021/02/27/delete-cargo-integration-tests.html>
- 仓库（结构证据）：`aaif-goose/goose`、`0xPlaygrounds/rig`、`bosun-ai/swiftide`、`liquidos-ai/AutoAgents`、`modelcontextprotocol/rust-sdk`、`mountain-loop/yaak`、`janhq/jan`、`sst/opencode`、`getAsterisk/opcode`、`AppFlowy-IO/AppFlowy`、`siyuan-note/siyuan`、`logseq/logseq`、`toeverything/AFFiNE`、`rust-lang/rust-analyzer`、`astral-sh/uv`、`zed-industries/zed`、`bevyengine/bevy`、`nushell/nushell`

### 6.2 未验证项（不要把以下当结论）

1. **GitHub 限流**：本机 IP 中途 `core 0/60`，部分目录清单由 tarball/浅克隆替代；`nushell` 的 `crates/` 目录列表未取到，其 44 个成员来自根 `Cargo.toml`。
2. **goose** 的 tarball 两次下载被截断，`ui/desktop/src/` 子树与 Rust 文件数未统计；`crates/goose/src/prompts/` 只有文件名级证据，「prompt 是数据」系推断。
3. **各仓库实际采用的模块文件风格**（`mod.rs` vs `foo.rs + foo/`）未逐仓库遍历 `src/` 树，§5 B1 的判断依据是官方文档 + matklad，不是这些仓库的实测分布。
4. **yaak 的 `crates/` 是否真的不依赖 Tauri**：结论来自 `Cargo.toml` 分组注释与 `.claude-context.md` 声明，未逐个读依赖表。
5. **分层 lint 的「没有」**：基于配置文件存在性判断，未通读各仓 CI workflow 全文。
6. **chatbox / opencode 的运行时**：两端 HEAD 均为 Electron（非 Tauri），只核实了快照，未查历史迁移路径。
7. **AFFiNE `modules/` 八件套**只抽查 3 个模块（其余约 55 个未逐一验证）。
8. **行数上限**：结论是「19 个仓库与官方文档中未找到明文规定」，属**未找到**而非**被禁止**。
9. 本文的 Ariadne 数据全部为 2026-10-07/08 本地实测快照（130 文件 / 14,980 行 / 126 passed），会随后续提交漂移。
