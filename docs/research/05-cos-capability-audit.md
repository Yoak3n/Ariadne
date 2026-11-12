# cos 能力边界审计（为「在 cos 之上自建 deep-research 型 agent」）

- 审计对象：同级仓库 `/home/yoa/Projects/cos`（crate 全量源码 + `docs/`），以及消费侧
  `crates/ariadne-agent/`、`crates/ariadne-pipeline/src/agent/`、`src-tauri/`。
- 方法：读源码符号 + 行号取证；**未找到的项明确标注「未找到，需进一步确认」**，不推测。
- 结论口径：**已有** = 现成可直接用；**缺** = cos 提供了一半，需补参数/接线；
  **需自建** = cos 没有该机制，必须在 Ariadne 侧写新代码。

---

## 0. 结论先行：10 条判定表

| # | 能力 | 判定 | 一句话结论 |
|---|------|------|-----------|
| 1 | 主循环 turn/step | **已有**（并发/预算是缺） | turn/step 状态机 + inbox + 取消/中断齐全，可直接复用；**单步只能顺序执行工具、无 step 上限、无预算、无自动重试、无 turn-stopping** |
| 2 | 工具 | **已有（声明/执行分离）／缺（参数校验、渲染、文档、向量、沙箱）** | `Tool` trait + `ToolRegistry` 四段管线可直接注册工具；**无 JSON Schema 参数校验**；Ariadne 侧只有 fs/web/html，缺浏览器渲染、PDF/文档解析、向量检索、沙箱代码执行 |
| 3 | 多 agent / 子 agent | **需自建** | cos **无原生 subagent**（无派生 API、无结果回收）。只有 `AgentRegistry::create` + `with_initiator` 归因 + `ScopeKey` 事件路由；子 agent 必须用「独立装配 root / 独立 session」自建 |
| 4 | 上下文管理 | **已有（字符级压缩）／需自建（token 预算、跨 step 剪裁）** | cos-memory 有滚动摘要 + 尾部窗口 + digest + 双层记忆；**按字符计量、无 token 精确预算、无成本核算**；压缩发生在 `agent/request`，不是逐 step |
| 5 | 提示词 PromptSections | **已有基础／需自建 order 与动态段** | 只有 `append` / `replace` / `sections` / `render`，**无 order 字段、无条件段、无变量**；按 step 换段可自行在外部调 `replace`（Ariadne 生成线已示范） |
| 6 | 会话与恢复 | **已有（手工装配恢复）／缺（自动断点续跑）** | JSONL 事实源 + 分支（branch/open、close）+ `CreateAgentOptions.session` 续跑可用且已测；**loop 不增量落盘，崩溃丢当轮；分支游标不自动恢复** |
| 7 | LLM 接缝 | **已有大部分／缺结构化输出强制** | adapter + 后备链 + 流式 + usage 采集齐全；**无 `response_format` / `tool_choice` / JSON Schema 强制**，结构化输出只能靠提示词 + 自解析 |
| 8 | 事件与可观测 | **已有基础设施／需自建研究过程投影** | 事件总线五分发 + 会话事实源 + cos-rpc 事件投影；但**`SessionEventData::Custom` 不被 RPC 投影**，桌面端当前无任何事件流 |
| 9 | 测试与录像 | **已有（脚本化 mock）／缺录像回放** | `MockAdapter`（按调用序号出栈）+ `ScriptedChatServer`（回环 HTTP）；**无 VCR/录像回放、无夹具库**，确定性回归需自建夹具 |
| 10 | 桌面端装配点 | **需自建挂载点** | `src-tauri` 现有装配点只有 `agent_profiles`（只读目录）与 `learning_chat/check`（转调管线）；research agent 需新增画像 + 新管线线 + 新 Tauri command |

**5 个可直接复用的能力**：① turn/step 驱动器（`ariadne_agent::driver` 已移植）；② 工具注册表 + 四段执行管线；
③ 零插件 `assemble` + `AgentProfile`/`Toolbox` 组装（Ariadne 已封装为 `assemble_agent`）；
④ JSONL 会话 + 分支 + `Session::from_events_at` 续跑；⑤ LLM adapter + 后备链 + 流式 + usage。

**5 个必须自建的缺口**：① 子 agent 派生/结果回收/编排；② 结构化输出强制（JSON schema / tool-call 强制）；
③ 浏览器渲染 / PDF 文档解析 / 向量检索工具；④ 研究阶段事件投影到 UI（桌面端无流）；
⑤ token 级预算与长任务断点续跑（增量持久化）。

---

## 1. 主循环：turn/step 模型、并发、step 上限、预算/取消

### 判定：已有（turn/step + 取消完整）；**缺**并发工具调用、step 上限、预算、重试

**证据**

- 状态机与 turn 循环：`crates/cos-agent-loop/src/lib.rs:73`（`enum Phase { Idle, Running{turn,step,aborted}, Maintenance }`）、
  `:206`（`AgentCore::drive`，`while let Ok(true) = self.turn().await`）、`:226`（`turn()`，先写 `TurnStart` 再推进）、
  `:384`（`run_step()`）。
- Ariadne 侧是同一实现的移植：`crates/ariadne-agent/src/driver/core.rs:56`（`Phase`）、
  `:189`（`drive`）；`driver/turn.rs:17`（`turn`）、`:175`（`run_step`）。驱动器注册 id `ariadne-loop`
  （`crates/ariadne-agent/src/lib.rs` 的 `ARIADNE_LOOP_DRIVER_ID`，见 `profile.rs:122` 的 `crate::anchor()`）。
- **一步内不能并行调用多个工具**：`cos-agent-loop/src/lib.rs:512` 注释
  「先写日志再行动：tool/call ×N（模型序、顺序执行）」，随后 `:523` `for call in &tool_calls { ... }`
  逐个 `await`。`crates/cos-tools/src/lib.rs:7-8` 明确记录 P5 简化：
  「**顺序执行（无并发池/屏障）**、无 approval 服务（pre-execute 可 veto 代替）、无 additionalContexts」。
  Ariadne 同：`ariadne-agent/src/driver/turn.rs:303-361`。
  → 模型可以在一条 assistant 消息里产出多个 `ToolUse` 块，但执行是**严格串行**的；想并发必须自建
  （例如在工具内部 `tokio::spawn`）。
- **无 step 上限**：`AgentOptions` 只有 `provider / model / max_tokens / role`
  （`crates/cos-agent/src/types.rs:29-39`）。全仓 grep `max_steps|max_turns|step_limit|budget` **无命中**。
  `turn()` 的退出条件只有：abort、LLM 错误、`tool_calls` 为空且 `finish` 非 `ToolCalls`
  （`lib.rs:503-510`）、以及 `turn_ends.is_some() && inbox.next_step_len()==0`（`lib.rs:348`）。
  （Ariadne 的 `ariadne-loop` 移植已改为只认 `finish_reason`：`Stop` 收束、`ToolCalls` 继续、
  `Length` 报错；`None` 仅对不发 Finish 分片的适配器按工具块兜底。）
  → step 数只受模型行为与 inbox 约束，**没有硬上限**（对 research agent 意味着需要自己加护栏）。
- **无 token/时间预算**：`max_tokens` 只是「每次请求最大输出 token」透传给 provider
  （`lib.rs:420-434` 写入 `request/header` 的 `maxTokens`），不构成循环预算。
- **取消/中断语义完整**：`AbortHandle`（`lib.rs:50-70`，`AtomicBool` + `Mutex<Option<AbortCause>>`）；
  每步/每 chunk/每工具前 `check_abort`（`lib.rs:255, 286, 441, 486, 524, 571`）；
  `cancel(cause, keep_inbox)`（`lib.rs:675-690`）；`AbortCause::{User, Parent, Hook{reason}, Disposed}`
  （`crates/cos-session/src/types.rs:26-40`）；`TurnEndReason::Aborted/Blocked/Error/MaxTokens/Interrupted`
  （`types.rs:43-64`）。配对不变量由测试钉死（`crates/cos-agent-loop/tests/cancel_race.rs`）。
- **无 step 级钩子 / 无自动重试**：`cos-agent-loop/src/lib.rs:9-10` 明确写：
  「P4 边界：…`agent/request-error` 重试、`agent/turn-stopping`、持久化 resume 留待后续阶段」。
  → 想「每 N step 强制汇总」「工具失败重试」「达到预算切换策略」都要自己挂在
  `agent/pre-step`（可 `Reject`，`cos-agent/src/types.rs:98-107`）或 `agent/request` waterfall 上。

**对 research agent 的含义**：主循环可直接复用；但「长任务不能失控」必须自建：
step 计数 + 预算（在 `agent/pre-step` 里计数并 `Reject`，或自定义 driver 经 `agent_factory!` 注册）。

---

## 2. 工具：注册、声明/执行分离、结构化校验、现有工具面

### 判定：已有（注册与管线）／**缺**参数级 schema 校验、渲染、文档解析、向量检索、沙箱

**证据**

- 声明与执行**分离在同一条 trait 上**：`crates/cos-tools/src/lib.rs:80-96`
  `trait Tool { fn name(); fn description(); fn parameters() -> serde_json::Value; fn execute(ctx, run) }`。
  注册：`:146` `ToolRegistry::register(&self, tool: Arc<dyn Tool>)`，同名报错；服务名 `"tools"`（`:132-134`）。
  schema 产出：`:177-191` `schemas()` → `{type:"function", function:{name,description,parameters}}`。
- 执行管线四段（`:193-280`）：`tools/pre-execute`(waterfall，可 `Deny`，`:197-215`)
  → 单调守卫 `ToolGuard::check`（`:217-229`）→ `tools/execute`(waterfall，链尾=工具体，`:231-262`)
  → `tools/post-execute`(可替换结果，`:273-280`)。B 形态 JSON 桥 `list`（`:287-309`）。
- **没有参数 JSON Schema 校验**：模型参数解析是 `parse_arguments`
  （`cos-agent-loop/src/lib.rs:582-587`：空串→`{}`，非法 JSON→原串）。
  随后直接 `run.arguments["x"].as_str()`。全仓 grep `jsonschema` 只命中 loader 的插件配置
  `cos_plugin_validate`（`crates/cos-contract/src/lib.rs:169-192`），**与工具参数无关**。
  → 「结构化输出校验」只能在**工具体内部**做（Ariadne 正是这么做的，见下）。
- Ariadne 侧工具面：`crates/ariadne-agent/src/toolbox.rs:40-62`
  `fs()` = `read_file / write_file / list_dir / glob`，`web()` = `fetch_url / crawl`，`all()` = 6 个。
  - `read_file`：`tools/fs/read.rs`；`write_file`：`tools/fs/write.rs`；`list_dir`：`tools/fs/list.rs`；
    `glob`：`tools/fs/glob.rs`；工作区约束在 `tools/fs/paths.rs`。
  - `fetch_url`：`tools/web.rs:124-180`（响应体默认 2MiB 上限，HTML 去标签）；
    `crawl`：`tools/web.rs:183-297`（同域 BFS，`max_pages` 默认 8/上限 32，`max_depth` 默认 1/上限 3）。
  - `html::to_text` / `html::extract_links`：`tools/html.rs:6,16`（自研极简解析，**不执行 JS**）。
- **结构化输出校验的现成范式（Ariadne 侧，可照抄）**：
  `domain/card.rs:208-231`（`BAD_ARGS` / `GATE_REASON` / `GATE_SOURCE` / `GATE_DUPLICATE` 四类拒收码，
  拒收也留痕 `RejectedCard`）；`domain/verdict/tool.rs:168-180`（`validate(&verdict, &known)`
  整块拒收，并把允许名单回给模型）；
  `crates/ariadne-pipeline/src/graph/validate.rs:22` `pub fn validate(spec) -> Vec<String>`（图结构硬标准）。
  原则写在 `graph/validate.rs:5-6`：「只拒写了但写错，不拒没写」。
- **缺的东西（grep 取证，均无命中）**：
  - 浏览器渲染：Ariadne `tools/web.rs:3` 注释直接写明「**只做 HTTP 抓取与正文抽取，不执行 JS
    （无头浏览器留后续）**」；cos 全仓 grep `headless|chromium|playwright|puppeteer` 无命中。
  - PDF / 文档解析：Ariadne + cos grep `pdf|docx|epub` **无命中** → 未找到，需进一步确认是否有外部依赖计划。
  - 向量检索：cos-memory schema 有 `embedding BLOB` 列（`crates/cos-memory/src/store.rs:165`），
    但 recall 实际用字符 bigram 相似度（`store.rs:580` 注释「**无 embedding 时的词法层**」；
    `recall.rs:49-98` 全是 `bigram_similarity`）→ **无向量检索实现**。
  - 代码执行沙箱：cos 有 `plugin-bash`（`plugins/plugin-bash/src/lib.rs:3`「v1 前台执行、无后台 job、无 sandbox」；
    `crates/cos-shell/src/lib.rs:60-70` `LocalShell` 走 `cmd /C`）。Ariadne 侧**未挂任何 shell 工具**
    （`toolbox.rs` 只有 fs/web）→ 沙箱代码执行需自建。

**对 research agent 的含义**：工具注册与执行管线直接复用；新增「浏览器/PDF/向量/沙箱」四类工具
是**纯增量**（实现 `Tool` 后 `Toolbox` 加一个分类即可）；参数校验沿用 Ariadne 的工具层门槛范式。

---

## 3. 多 agent / 子 agent

### 判定：**需自建**（cos 无原生 subagent；只有 registry + 归因 + 事件 scope）

**证据**

- **没有任何派生 subagent 的 API 或工具**：全仓 grep `subagent|sub-agent|spawn_agent|delegate`
  **无命中**（唯一形似的是 `cos-agent-loop/src/lib.rs:182` 注释「以发起者因果链派生驱动器任务」，
  指 `tokio::spawn` 驱动器，不是子 agent）。
- 决策文档只把 scope 定型：`docs/decisions.md` D6「**子 agent / subagent 是主干的一部分**。
  P0 定型 `ScopeKey` / `ScopeTarget` 类型；事件按 scope 路由与父链向上流在 P1 实现」——
  **只落地了事件 scope，没有落地 agent 派生**。
- 现有可用的零件：
  - `AgentRegistry`（`crates/cos-agent/src/registry.rs:86-246`）：`create`（`:178-209`）、
    `get/list/unregister`；**同 id 拒绝**（`AgentError::AlreadyRegistered`，`types.rs:115-117`）。
  - 因果归因：`with_initiator` / `current_initiator` / `without_initiator`
    （`registry.rs:48-74`）——注意文档明确「**同进程因果归因，非授权/存活证明**」。
  - 独立会话：`CreateAgentOptions.session: Option<Session>`（`types.rs:70-75`）→ 每个子 agent 可带自己的
    session（各自 JSONL）；`session_id` 是注册表键。
  - 事件隔离/路由：`ScopeKey` + `ScopeTarget::{All,None,Key}`（`crates/cos-core/src/scope.rs:14-40`）；
    agent 自己的 scope 是 `agent:<id>`（`cos-agent-loop/src/lib.rs:122-124`）。
- **服务隔离做不到**：`Context::fork_scoped` 只换 fiber + scope tag，**服务仓库是共享的**
  （`crates/cos-core/src/context.rs:44-59`；`crates/cos-core/src/registry.rs:14-25`「服务仓库 + 事件监听器
  存储（根 Context 创建，fork 出的 Context 共享）」）。
  `provide` 插入的是同一份全局 TypeMap（`context.rs:87-98` → `registry.insert_service`，同名/同类型冲突即报错）。
  → 同一 root 下**只有一个 `ToolRegistry` 与一个 `PromptSections`**；想给子 agent 换工具面/提示词面，
  必须另起一个 root。
- Ariadne 已经把这个结论写进代码注释：`crates/ariadne-agent/src/profile.rs:1-5`
  「cos 的模型是「一个 root 一套工具；提示词段是 root 级服务」。所以**一个画像 = 一个独立装配的 root**
  （各自 `assemble`），能力互不污染。想要「同一进程多个 agent」，就装配多个 root，
  而不是在一个 root 里换工具面。」实现：`profile::assemble`（`profile.rs:116-135`），
  零插件 `cos::assemble` + `agent_driver: "ariadne-loop"`。
- 并行可行性：多个 root / 多个 `AgentRegistry::create` 各自独立 `Phase`/`Inbox`，
  可以 `tokio::spawn` 并行 + 各自 `when_idle()`；但 cos **不提供**编排器、不提供结果回收通道
  （唯一「回收」路径是读 `agent.session().events()` 或订阅事件总线上的 `agent/status`）。
- 已知约束（对自建 subagent 有直接影响）：同一 root 下 agent id 必须唯一（`registry.rs:195-197`）；
  `run_maintenance` 在非 idle 时返回 `AgentError::Busy`（`types.rs:121-123`）；
  `AgentFactory` 只有**一个活动工厂**（`registry.rs:113-122`，`set_factory` 重复即报错）。

**自建方案（三条可选，按隔离强度）**
1. **轻**：在现有 root 里为每个子任务 `AgentRegistry::create(CreateAgentOptions{ session_id, session, adapter, options })`，
   共享工具面/提示词面；用 `with_initiator` 归因。→ 无法按子 agent 换工具。
2. **中（推荐）**：每个子 agent 一个 `cos::assemble` 独立 root（复用 `ariadne_agent::profile::assemble` /
   `assemble_agent`），各自 `Toolbox` 子集与 `PromptSections`；父 agent 用一个自定义 `Tool`
   （如 `spawn_research(topic, brief)`) 创建子 root 并返回 handle。→ 隔离彻底，成本是每子 agent 一次装配。
3. **重**：`agent_factory!` 注册一个自定义 driver id（如 `deep-research-loop`），在 driver 内部直接编排子流程
   （step 预算、强制汇总、子任务调度都在 driver 里）。参考 `crates/cos-agent-loop/src/lib.rs:757`
   `cos_agent::agent_factory!("loop", build_loop)` 与 `tests/assemble_modes.rs:14` 的自定义驱动测试。

**必须自己写的部分**：subagent 工具（派生 + 等待 + 取结果）、并发上限/取消传播
（`AbortCause::Parent` 语义已有，`types.rs:31-32`，但**没有现成的「父取消自动取消子」接线**）、
结果回收（把子 agent 的 `session.events()` 摘要注入父上下文）、子 agent 预算。

---

## 4. 上下文管理（cos-memory：压缩 / digest / 双层记忆）

### 判定：已有（字符级滚动压缩 + 双层记忆 + digest）；**需自建** token 预算、成本、逐 step 剪裁

**证据**

- 内核模块：`crates/cos-memory/src/lib.rs:1-30`（events 事实源 / topics 当前状态 / relation_card 常驻 /
  resolve_topic 编号消解 / 遗忘曲线 / M3 上下文压缩）。
- 写路径：
  - `MemoryStore::apply_turn`（`crates/cos-memory/src/pipeline.rs:40` 起）：提取 → 卡 diff 先行 →
    逐事实消解/合并 → 退化批处理。
  - `MemoryStore::digest`（`pipeline.rs:156`）：统计 + 转录头 → `digest_notes` 三段注记（慢路径）。
  - `MemoryStore::compress_context`（`pipeline.rs:183`）：LLM 滚动摘要。
- 读路径：`recall.rs:49-98` `recall()`（`score = semantic × activation × recency`，阈值 0.05 诚实出口）；
  `recall.rs:101-132` `recent_feed()`（Mode B 时间检索）。
- **压缩的接线与粒度**（关键）：`plugins/plugin-memory/src/lib.rs:368-406`（`register_read_hook`
  挂在 `agent/request` waterfall）→ `:410-440` `compress_if_needed`：
  `messages.len() <= keep_tail` 直接返回；否则 `总字符数 > max_context_chars` 才压缩，
  把 `messages[..len-keep_tail]` 交给 LLM 压成摘要，**保留尾部 keep_tail 条原文**，
  摘要存 `session_state` KV（`:426-438`，键 `summary:{agent_id}`）。
  配置默认值：`max_context_chars=6000`、`keep_tail=6`、`digest_every=8`
  （`plugin-memory/src/lib.rs:38-63`）。
  M3 决策全文见 `docs/decisions.md`「上下文自动压缩（agent/request，M3）」一节
  （「**压缩失败宁可长不可丢**：不截断、不降级」）。
- **双层记忆投递**：关系卡常驻注入 system（`plugin-memory/src/lib.rs:608-624`，profile/agent_model/relationship
  三段），episodic/trivia 走 recall（按需）。
- 工具面 4 个：`remember` / `recall` / `inventory` / `demote`，注册在
  `plugin-memory/src/lib.rs:673-676`（工具实现 `:70-310`）。
- **token 用量有采集但无预算**：`TokenUsage { input_tokens, output_tokens }`
  （`crates/cos-llm/src/lib.rs:418-426`）；随 `assistant/message` 入账
  （`cos-agent-loop/src/lib.rs:496-501`，`usage` 字段）。但**没有任何地方累计/比较预算**；
  `docs/rpc.md` 明说 `usage.cost` 「**cost 未核算恒零**」。
- **文件系统当外部记忆**：cos 无专门机制；Ariadne 侧有 fs 工具（`toolbox.rs:40-47`）
  可作为「把结论落到工作区」的外部记忆（`builtin.rs:37-52` research 画像的 persona 就是这个用法）。
- **逐 step 剪裁**：没有。压缩只发生在 `agent/request`（每 step 构建请求时触发一次条件压缩），
  没有「按 step 分层保留」「工具结果逐 step 淘汰」等机制。
- 向量记忆：见第 2 节，**未实现**（`embedding BLOB` 列存在但 recall 用 bigram）。

**对 research agent 的含义**：压缩/digest 可直接复用（尤其关系卡常驻注入 + 滚动摘要）；
但「按 token 精确预算」「每步淘汰过期工具结果（如已读过的网页原文）」必须自建，
可挂在 `agent/request` waterfall 上（与 plugin-memory 同一接缝，注意监听器顺序）。

---

## 5. 提示词：PromptSections 机制与按 step 动态换段

### 判定：已有基础（append/replace）；**需自建** order/条件/变量与按 step 编排

**证据**

- 全文只有 81 行：`crates/cos-system-prompt/src/lib.rs`。API 面：
  `PromptSection { name, text }`（`:13-19`）、`PromptSections::new`（`:32`）、
  `append`（`:39-44`）、`replace(Vec<PromptSection>)`（`:47-49`）、`sections()`（`:52-54`）、
  `render(&tools)`（`:59-80`）。
- **能力边界**：
  - 顺序 = 追加顺序（`:38` 注释）；`replace` 是**整套替换**（`:46`）。
  - `render` 末尾**无条件追加**工具清单段（`:65-78`），工具段不可单独关闭/改名。
  - 文件头 `:4` 明说：「P5 简化：有序段列表 + 工具清单，**变量/条件段等高级机制留待后续阶段**」。
  - **没有** `order` 字段、没有优先级、没有条件渲染（grep `order` 在 cos-system-prompt 无命中）。
  - 没有「段版本/差异」概念——`replace` 后旧段即丢。
- **按 step 动态换段：机制上可行，靠约定不靠 API**：
  - driver **每个 step 都重新读一次** `PromptSections`：`cos-agent-loop/src/lib.rs:397-401`
    （`self.agent_ctx.get::<cos_system_prompt::PromptSections>()...render(&tools)`），
    Ariadne 同（`ariadne-agent/src/driver/turn.rs:188-192`）。
    → 在两次 step 之间调 `replace()` 即换段。
  - 更强的接缝：`agent/request` waterfall 可以直接替换整个 `LlmRequest`（含 `system`）
    （`cos-agent-loop/src/lib.rs:409-416`；`crates/cos-llm/src/lib.rs:428-439` 的 `LlmRequest`）。
  - **Ariadne 已示范「按阶段换段」**：`crates/ariadne-pipeline/src/cli/generate.rs:114`
    取活服务 `assembled.app.root.get::<PromptSections>()`，`:159-169` `apply_stage_sections`
    在循环里逐阶段 `sections.replace(...)`，order 来自 `crate::prompts::stage_order(stage)`。
- Ariadne 侧画像注入：`AgentProfile::section`（`crates/ariadne-agent/src/profile.rs:46-52`），
  `profile::create` 里整体 `replace`（`:94-96`）。
- 提示词是数据不是代码的约定：`crates/ariadne-pipeline/prompts/*.md` + `src/prompts.rs`（见 `AGENTS.md`）。

**对 research agent 的含义**：阶段化 system prompt（计划 → 检索 → 交叉验证 → 汇总）用
`replace` + `stage_order` 即可，无需改 cos；但「段级 order / 条件段」这套 DSL 需要自建
（建议放在 pipeline 层，别动 cos-system-prompt）。

---

## 6. 会话与恢复：JSONL 事实源、分支、断点续跑/重放

### 判定：已有（JSONL + 分支 + 手工续跑，已测）；**缺**增量持久化与自动断点续跑

**证据**

- JSONL 事实源：`crates/cos-session/src/jsonl.rs:10-29` `save_jsonl`（**header 一行 + 每事件一行**，
  `:27` `std::fs::write(path, text)` = **整文件覆盖式重写**）；`:34-57` `load_jsonl`（校验
  `SESSION_FORMAT_VERSION`，`types.rs:8` 版本钉 0，不兼容直接拒绝、不迁移）。
- 内存事实源与恢复：`crates/cos-session/src/session.rs:131` `append`、`:94` `events()`、
  `:99` `events_after(after)`（增量读取）、`:60-81` `from_events_at`（`next_seq = max(seq)+1`）、
  `:115-128` `last_turn()`（turn 号会话级续接）。
- 分支（branch）能力齐全：`types.rs:224-254`（`BranchOpen`/`BranchClose` 事件，
  `SessionEvent` 信封带 `branch` 字段 `:279-293`）；
  `session.rs:151-179` `open_branch(label, parent_seq)`、`:182-191` `enter_branch`、
  `:201-222` `close_branch`（折叠写摘要回流父分支）；投影纯函数在
  `crates/cos-session/src/derive.rs`：`:103` `derive_messages(events, branch)`、
  `:85` `visible_events`、`:139` `branch_tree`、`:113` `ancestry`。
  语义：支线看得到分叉点之前的祖先上下文，**看不到父分支分叉之后的新内容**（物理隔离）。
- 续跑（已验证）：`CreateAgentOptions.session` 文档写得很明确
  （`crates/cos-agent/src/types.rs:70-75`：「传进来即可从持久化日志续跑」）；
  测试 `crates/cos-agent-loop/tests/session_resume.rs:62`（换装配上下文续跑、seq 连续）、
  `:112`（分支游标 survives resume，但**要显式 `enter_branch`**，`:117-121`）、
  `:132`（续跑写进恢复的分支）、`:169`（turn 号跨实例连续）。驱动器构造时用 `session.last_turn()`
  续 turn（`cos-agent-loop/src/lib.rs:773-783`）。
- **缺：loop 不增量落盘**。落盘只在收尾：`src/lib.rs:404-418`（`finish_with` 里 `save_jsonl`
  + 立刻 `load_jsonl` 做重放校验，不一致报「会话重放不一致」）。
  即：**崩溃/断电丢整个未收尾会话**（当轮事件在内存里）。
  Ariadne 侧也是「每轮读出 → 续跑 → 写回」整文件重写
  （`crates/ariadne-pipeline/src/chat/session.rs:1-6` 文件头说明 + `load_session`/`save_session`；
  调用点 `chat/trunk/turn.rs:94-102` 载入、`:175` `assembled.finish()` 落盘）。
- **缺：自动从路径恢复**。`cos-agent-loop/src/lib.rs:9-10` 把「持久化 resume」列为未做；
  当前 resume 是**调用方手工**：读 `load_jsonl` → `Session::from_events_at` → 传 `CreateAgentOptions.session`。
  分支游标也不进 header（`jsonl.rs:11-23` 的 `SessionHeader` 只有 version/id/createdAt/cwd），
  恢复后游标回主干（`session.rs:54` 注释「重载点不猜」）。
- 崩溃孤儿 turn 有语义位但未见实现：`TurnEndReason::Interrupted`
  （`types.rs:62-63` 注释「崩溃孤儿 turn 在重载时被持久化层关闭」）——全仓 grep `Interrupted`
  只在 `types.rs` 与 rpc 的 `reason_kind`（`cos-rpc/src/lib.rs:878`）出现，**没有「重载时关闭孤儿 turn」
  的实现** → 未找到，需进一步确认是否留待后续。

**对 research agent 的含义**：长任务要能中断恢复，必须自建**增量持久化**（例如每 step 结束
`save_jsonl` 或追加式写单事件行——`save_jsonl` 是整写，追加需自己写文件句柄），
以及恢复时显式 `enter_branch` + 重放校验。现有 `Session`/`derive` 逻辑可直接复用。

---

## 7. LLM 接缝：adapter/fallback、结构化输出、流式、用量

### 判定：已有（adapter + 后备链 + 流式 + usage）；**缺**结构化输出强制与成本核算

**证据**

- 接缝 trait（对象安全）：`crates/cos-llm/src/lib.rs:528-542`
  `trait LlmAdapter { fn id(); fn input_content() -> &[InputContent] {&[Text]}; fn stream(&LlmRequest) -> LlmStream }`；
  `LlmStream = Pin<Box<dyn Stream<Item=Result<StreamChunk, LlmError>> + Send>>`（`:526`）。
  请求窄且可序列化：`LlmRequest { system, messages, tools }`（`:428-439`）。
- 注册表与工厂：`llm_factory!`（`:558-566`）、`LlmRegistry`（`:681-1017`）、
  三级默认合并 `build`（`:861-889`）、模型目录 `register_factory_with_catalog`（`:760`）、
  api style 分发 `build_with_style`（`:97-118`）、`register_api_style`（`:78-85`）。
- **后备链**：`LlmRegistry::register_chain`（`:918-943`，链内 id 未注册 fail loud）、
  `resolve` / `resolve_id`（`:946-979`）；`FallbackAdapter`（`:1041-1177`）是纯 futures unfold 状态机：
  「主 provider 在产出任何 chunk 前失败（错误/空流）→ 自动切下一个；**已产出后失败 → 原样传播不切换**」
  （`:1041-1042`）。切换判据 `LlmError::is_retryable()`（`:514-522`：Server/RateLimit/Network/Other 可切）。
- **结构化输出/错误码**：`LlmErrorCode`（`:443-463`：InvalidRequest/Auth/Quota/RateLimit/Server/Network/
  Protocol/NotFound/Other）+ `ProviderFacts{status, retry_after_ms}`（`:466-474`）+ `LlmError`（`:477-523`）。
- **流式**：`ChunkDelta::{Text, Thinking, ToolUse, Finish{reason}}`（`:370-395`），
  `FinishReason::{Stop, ToolCalls}`（`:360-368`）；`StreamChunk{delta, usage}`（`:397-415`）。
  适配器：`openai.rs` / `anthropic.rs` / `responses.rs`（feature `adapters`，`:28-44`）；
  流式失败自动非流式兜底（`docs/decisions.md`「真实 LLM 适配器（cos-llm 的 adapters feature）」）。
- **用量统计可得**：`TokenUsage{input_tokens, output_tokens}`（`:418-426`），
  随 chunk 末块携带（`:402-404`），loop 写进 `assistant/message`（`cos-agent-loop/src/lib.rs:455-457, 496-501`）；
  RPC 也暴露（`cos-rpc/src/lib.rs:856` `usage_json`）。
  但**没有跨 turn 累计、没有计价**：`docs/rpc.md` 事件一节明确「cost 未核算恒零」。
- **结构化输出（JSON Schema / tool-call 强制）：没有**。
  grep `response_format|tool_choice|json_schema|"strict"` 在 `crates/cos-llm/src`、`plugins/` **全无命中**。
  `LlmRequest` 也没有对应字段（`:428-439`）。
  → 强制结构化只能：① 提示词要求 JSON + 自己解析（cos-memory 的做法：
  `docs/decisions.md`「合并/仲裁/卡维护全部 JSON 契约（```json 围栏剥壳解析）」，
  实现 `crates/cos-memory/src/extract.rs:366-423` `parse_json_output`）；
  ② 用「工具调用」当结构化通道（Ariadne `write_card` / `submit_verdict` 即是此范式，见第 2 节）。
  ③ **一轮内只有一个工具轮**：若模型没发 tool_call，就退回自由文本 → 需要自建「拒绝落库/重试」。

**对 research agent 的含义**：LLM 接缝可直接复用（含后备链与 usage 采集）；
「结构化研究产出」建议走工具调用通道（Ariadne 已有范式）而不是指望 JSON schema 强制；
成本核算需自建（拿 `TokenUsage` 配价目表）。

---

## 8. 事件与可观测：能否把研究过程投影成结构化事件流

### 判定：已有基础设施（总线 + 事实源 + RPC 投影）；**需自建**「研究阶段/来源/进展」投影

**证据**

- 事件总线：`crates/cos-core/src/events.rs:22-33`（`DispatchKind::{Emit, Parallel, Serial, Bail, Waterfall}`），
  `Decision<P,V>`（`:47-80`）；`Context::on*`（`context.rs:106-204`）、
  `emit/parallel/serial/bail/waterfall`（`:206-248`）。事件名运行时开放（D1，`docs/decisions.md`）。
- **实际存在的事件名**（全仓 grep 取证，共 12 个）：
  `agent/status`、`agent/created`、`agent/disposed`、`agent/inbox/inserted`、`agent/error`、
  `agent/pre-step`、`agent/request`、`tools/pre-execute`、`tools/execute`、`tools/post-execute`、
  `tools/result`；会话事件名另有 `turn/start` `turn/end` `step/start` `step/end` `user/message`
  `assistant/chunk` `assistant/message` `tool/call` `tool/result` `todo/write` `branch/open`
  `branch/close` `request/header` `request/context` `custom`
  （`crates/cos-session/src/types.rs:130-275`）。
- **会话日志是唯一事实源，可被投影**：`docs/rpc.md`「事件由事件转发器从会话日志（唯一事实源）
  增量投影，实时流式输出」；实现 `crates/cos-rpc/src/lib.rs:579-739` `EventForwarder::on_event`，
  把会话事件映射为 pi 风格事件：`agent_start`/`turn_start`/`turn_end`、
  `message_start`/`message_update`（含 thinking/text/toolcall 细分）/`message_end`、
  `tool_execution_start`/`tool_execution_end`、`agent_end`/`agent_settled`
  （`docs/rpc.md` 事件表；代码 `:595-735`）。
- **关键限制：`SessionEventData::Custom` 不被投影**。
  `on_event` 的分支里没有 `Custom`，落到 `:736` 的 `_ => {}`。
  （`Custom` 只在把消息转 JSON 时出现：`cos-rpc/src/lib.rs:510` `Message::Custom`。）
  → 用 `Custom{name,data}` 记录「研究阶段/来源/进展」**不会**出现在 RPC 事件流里。
  能到达 UI 的是：turn/step 边界、assistant 文本/思考、工具调用与结果。
- 另一条可用通道：`EventPayload = Arc<dyn Any>` 是**进程内类型化**（`events.rs:20`），
  跨进程/跨 UI 需要自己序列化。B 形态插件有 `emit`（`docs/b-abi.md`）可跨 FFI，但那是 C 边界。
- Ariadne 现状：
  - CLI 侧有结构化事件流（stdout JSON Lines）：`crates/ariadne-pipeline/src/pipeline.rs:48-72`
    `PipelineEvent::{StageStart{stage}, StageEnd{stage}, Note{stage,message}}` +
    `to_line()`；输出点 `crates/ariadne-pipeline/src/cli/util.rs:6-8` `emit`，
    阶段事件在 `cli/generate.rs:119,131`。这正是「研究过程投影」的现成形状。
  - 桌面端**没有任何事件流**：`learning_chat` 是**非流式**长任务，一次返回 `ChatTurn`
    （`src-tauri/src/commands/learning_chat.rs:20-45`；`chat/trunk/turn.rs:42-82` 的 `ChatTurn`
    带 `tool_trace`/`digest`/计数），`src-tauri` 全仓 grep `rpc|Rpc` **无命中**。
  - 中间进度只能靠「阶段结束才拿到」的结果结构（`ChatTurn`）或日志。

**对 research agent 的含义**：要 UI 显示「阶段 / 来源 / 进展」，需要自建一层投影：
① 复用 `PipelineEvent` 的 JSONL 形状（CLI 已有）；② 桌面端要么改用 cos-rpc（会把 turn/step/工具流出来），
要么在 `ChatTurn` 之外新增流式 command（Tauri event/channel）+ 自定义事件结构。
③ 别指望 `SessionEventData::Custom` 自动到 UI。

---

## 9. 测试与录像：cos-test-support 能提供什么

### 判定：已有（脚本化 mock + 回环服务器）；**缺**录像回放/夹具库（需自建）

**证据**

- crate 定位：`crates/cos-test-support/src/lib.rs:1-11`
  「**仅 dev-dependencies 引用，不进正式二进制**」，内容 = `MockAdapter`/`MockReply` +
  `ScriptedChatServer`；纪律 `:10-11`「**不注册任何 `llm_factory!`/`plugin!` 条目**」。
- `MockAdapter`（`crates/cos-test-support/src/mock.rs:45-101`）：
  按**调用序号**从脚本出栈（`cursor: AtomicUsize`，`:79`），可 `reset()`（`:67-70`）、`exhausted()`（`:63`）；
  脚本耗尽 → 流内 `Err`（`:90-98`）。`MockReply` 支持文本自动切块（`:26-34`）与**脚本化错误**
  （`:37-42` `MockReply::error(code,msg)`，用于 fallback 分类测试）。
  → **确定性**：同一请求序列 → 同一输出序列；但**不记录真实请求**（不做请求回放匹配）。
- `ScriptedChatServer`（`crates/cos-test-support/src/server.rs:29-90`）：
  本地回环 HTTP `chat/completions`（**非流式**），按请求序号应答；
  `ChatReply::{Text, ToolUse{id,name,arguments}}`（`:14-26`）；
  `spawn_with_key` 可断言 `Authorization: Bearer`（`:41-62`）。
  用途（`:3-4`）：「e2e 经 `--llm-*` 把真实 cos 二进制指向本服务器——真实适配器协议 + 真实 CLI 链路，
  离线确定性测试」；调用方如 `tests/rpc_e2e.rs`、`tests/demo_e2e.rs`。
- 会话级确定性：`Session::append_at(data, time_ms)` 显式时间戳（`cos-session/src/session.rs:136-139`
  「测试确定性用」）；`finish_with` 内置**重放校验**（`src/lib.rs:413-417`）。
  agent-loop 的测试套全部用 mock：`tests/{e2e_single_turn,tool_roundtrip,cancel_race,cancel_message,
  error_path,session_resume,thinking}.rs`；memory 用脚本化 mock（`crates/cos-memory/tests/m3_digest.rs` 等）。
- **没有的东西**：全仓 grep 无 VCR/`record`/`replay`/`fixture`/golden 基础设施
  （`fixtures/` 只在 Ariadne 侧且是 `fixtures/golden`，与本问题无关）。
  → 无「真实 LLM 流量录像 → 回放」能力，无 golden 快照框架。
- Ariadne 侧测试布置：`crates/ariadne-agent/src/domain/tests/*`（含 `fixtures.rs`，
  模块内 `#[cfg(test)]`，符合 AGENTS.md）；`crates/ariadne-pipeline/src/cli/...` 有各线测试。

**对 research agent 做确定性回归的方案**
1. 用 `MockAdapter` 脚本化「模型 → 工具调用 → 结果回流 → 下一步」的固定序列
   （`tool_roundtrip.rs` 是同型范例）。
2. 用 `ScriptedChatServer` 跑真实二进制的端到端（Ariadne 的 `ariadne` CLI 或新增 research 子命令）。
3. **自建夹具**：把一次真实运行的 `session.jsonl` 存成夹具，回放时 `load_jsonl` →
   `derive_messages` 断言投影一致（这是 cos 已经提供给我们的可回放事实源，
   但「夹具库 + 断言框架」要自己写）。

---

## 10. 桌面端：现有装配点与 research agent 该挂在哪

### 判定：**需自建挂载点**（现有装配点只有只读画像目录与三条线的转调）

**证据**

- Tauri 命令注册表：`src-tauri/src/commands/mod.rs`（`generate_handler!` 全名单）。
  与 agent 相关的只有 `learning_chat` / `learning_check` / `agent_profiles`。
- 能力层唯一接入点：`src-tauri/src/commands/agent.rs:8-11` `agent_profiles()`（**只读**：
  列出画像名 + 说明 + 工具名）；实现在 `src-tauri/src/core/agent_profiles.rs:22-39`
  （经 `ariadne_pipeline::agent::toolbox(temp_dir())` 构造工具面带出名字）。
  → 桌面端**从不装配或运行 `ariadne-agent` 的画像**，只展示。
- 领域线的真正装配点：
  - 主干对话：`src-tauri/src/commands/learning_chat.rs:20-45` →
    `src-tauri/src/core/learning_chat.rs:19-38`（定 `db_path` + `chat_session_dir`）→
    `crates/ariadne-pipeline/src/chat/trunk/turn.rs:85-199`（读状态 → 载会话 → `assemble_agent` →
    `run_turn` → flush → `finish`）。
  - 统一装配：`crates/ariadne-pipeline/src/agent/mod.rs:13` re-export
    `assemble_agent / AgentSetup / AgentTools / Assembled`（实现 `agent/assemble.rs:150-197`）；
    `AgentSetup.session_path`（`assemble.rs:39-40`）、`AgentSetup.snapshot`（`:49-50`）、
    `AgentTools::{none,generation,companion,with}`（`:74-125`）。
  - 收尾：`agent/assemble.rs:137-147` `Assembled::finish()` → `cos::finish_with`。
- LLM 配置（桌面端不走环境变量）：`src-tauri/src/config/llm.rs:21-38`
  `chat_llm_settings()`（候选 `ariadne.local.toml`：cwd → `../` → app data）。
- 依赖方向允许：`src-tauri/Cargo.toml` 已依赖 `ariadne-pipeline` 与 `ariadne-agent`
  （注释「领域管线…」「agent 能力层…」）。
- 前端镜像要求：新增 IPC 结构必须在 `src/shared/types.ts` 同步（`AGENTS.md`「check:types」）。

**research agent 的挂载点建议（自上而下三层，均按现有约定）**
1. **能力层**：在 `crates/ariadne-agent/src/builtin.rs:79-100` 的 `CATALOG` 里新增画像
   （如 `research-deep`），工具面走 `Toolbox` 扩展（fs/web + 新增浏览器/PDF/向量工具）；
   角色标签进 `ToolRun.caller.role`，可被工具层门槛审计（`builtin.rs:121-132` 的 `build` 已封装）。
2. **领域/编排层**：新增一条线，照 `chat/trunk/turn.rs` 的形状（或新增 `research/` 模块），
   统一走 `crate::agent::assemble_agent(AgentSetup{...})`，**不要另抄一份装配**
   （`AGENTS.md`「装配只有一个入口」）；长任务/子 agent 编排放这一层。
3. **桌面端**：新增 `src-tauri/src/commands/<research>.rs`（薄适配，只做参数转换与调用 core）
   + `src-tauri/src/core/<research>.rs`（收 `&Path`，可单测）→ 在
   `commands/mod.rs` 的 `generate_handler!` 登记；若需要中间进度，参考 CLI 的
   `PipelineEvent`（`crates/ariadne-pipeline/src/pipeline.rs:48-72`）新增流式 channel/event
   （当前桌面端无流，见第 8 节）。

---

## 附：审计边界与未决项

- **未找到，需进一步确认**：
  1. 工具参数的 JSON Schema 校验（cos 全仓无；`jsonschema` 仅用于插件配置）。
  2. 任何原生 subagent / 派生 API / 结果回收（全仓 grep 无命中；D6 只留了 scope）。
  3. `TurnEndReason::Interrupted`（崩溃孤儿 turn 关闭）的实现（只有枚举位与 RPC 文案）。
  4. PDF / 文档解析、浏览器渲染、向量检索的实现（三处 grep 均无命中）。
  5. 成本/计价（`docs/rpc.md` 明说 `cost` 恒零）。
- 本审计只读源码，未修改任何文件；行号对应审计时刻的工作区内容。
