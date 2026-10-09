# 04 · 多 Agent 编排 / 上下文工程 / 长任务可靠性 / Deep Research 评测

> 外部调研报告（不含具体产品横评，另有 agent 负责）。
> 调研时间：2026-10-08。全部论断尽量落到原文；凡未能取得一手来源者，一律标 **未验证**。

## 0. 方法与可信度图例

- **取源方式**：本机 `web_search` 不可用（无 API key），改用 `curl` 直取原文 + OpenAlex / arXiv API 定位论文。文档站优先取 Mintlify 的 `.md` 端点（`<url>.md`），拿到的是站方原始 Markdown，不是二次转述。
- 标注约定：
  - `[实测]` ＝ 原文给出的**数字/实验结论**（仍属对方自报，未经我方复现）。
  - `[文档]` ＝ 官方文档规定的**语义/保证**（如 API 行为、状态机规则）。
  - `[主张]` ＝ 作者的观点、经验判断、营销性表述。
  - **未验证** ＝ 该点本轮没拿到一手来源。
- **环境已迁移的坑（影响"配置/实现"类结论的时效）**：
  - LangGraph 文档已从 `langchain-ai.github.io/langgraph` **整体迁移**到 `docs.langchain.com/oss/python/...`；旧 URL 只剩一个 "Redirecting..." 页面（实测抓到 14 字节）。任何引用旧站的技术细节都应重新核对。
  - Anthropic《Building effective agents》正文顶部现已加免责说明："Much of the tooling landscape described in this post has changed since December 2024"，并把读者指向 Managed Agents。**该文的"模式"部分仍成立，"工具生态"部分已过期。**
  - Claude Cookbook 已重构：`managed_agents/` 目录下的 notebook 文件名本身就是一份设计清单（见 §2.1.5）。

---

## 1. 结论先行：15 条设计原则（含争议标注）

> 标注：`⚔` ＝ 有明确对立观点；`△` ＝ 有条件成立，反例已给出。

1. **先把问题降级到"工作流"，只有证据支持时才上 agent。** Anthropic：workflows ＝ "LLMs and tools are orchestrated through predefined code paths"，agents ＝ "LLMs dynamically direct their own processes"。原则是"find the simplest solution possible, and only increasing complexity when needed"。AutoGen 文档同调："start with a single agent for simpler tasks, and transition to a multi-agent team when a single agent proves inadequate." `[主张]`
2. **上下文是有限资源，不是垃圾桶。** "context rot"：token 越多，召回越差；attention budget 有限；n 个 token 有 n² 对关系。目标是 "the smallest possible set of high-signal tokens"。`[主张]` + 引用 needle-in-a-haystack 类研究。
3. **长任务只有三种正经杠杆：compaction、structured note-taking、sub-agent。** 三者按任务形状选，**不是**互斥升级关系。`[主张]`
4. **多 agent 的收益主要来自"多花 token"，而非架构魔法。** Anthropic 自报 BrowseComp 上 token 用量单独解释 80% 的性能方差，三个因素合计 95%。**这意味着如果你的任务不能靠"多读"变好，多 agent 大概率只是更贵。** `[实测/自报]`
5. ⚔ **并行子 agent 是否该用，业界结论互相矛盾。** Anthropic：并行 lead+subagent 在内部 research eval 上比单 agent Opus 4 高 90.2%。Cognition：「Don't Build Multi-Agents」，主张"默认应排除任何不满足「共享完整轨迹」与「行动不携带隐式决策」的架构"，并称 2025 年"running multiple agents in collaboration only results in fragile systems"。**调和点（重要）**：Anthropic 自己的 Cookbook 给出了适用边界——协作式 fan-out 在 **coverage（覆盖面/逐条核验）** 类问题上赢在费率与并行，但在 **discovery（大海捞针）** 类问题（如 BrowseComp 风格）"reward a frontier model's search intuition more, and the gap narrows"。**先判断任务属于 coverage 还是 discovery，再决定要不要 fan-out。**
6. ⚔ **"要不要把完整历史喂给子 agent"是两个阵营的分水岭。** Cognition Principle 1："Share context, and share full agent traces, not just individual messages"。而主流框架默认相反：LangChain Deep Agents 默认 `mode: "isolated"`（子 agent 只看任务描述），`mode: "fork"` 才继承父对话与系统提示。Manus 则站在中间：文件系统当外部记忆，只把**引用**传回。**没有普适答案，但"默认 isolated 还是默认 fork"是一个必须显式做的产品决策，不能靠框架默认值。**
7. **子 agent 的产出应经文件系统/工件传递，而不是"传话游戏"。** Anthropic 附录明确："Direct subagent outputs can bypass the main coordinator"，子 agent 写外部系统后只回传轻量引用，"This prevents information loss during multi-stage processing and reduces token overhead"。`[主张]`
8. **KV-cache 命中率是生产级 agent 的头号指标。** Manus：input:output ≈ **100:1**；Claude Sonnet 缓存输入 **$0.30/MTok** vs 未缓存 **$3/MTok**（10×）。推论：前缀稳定、上下文只追加、序列化确定性、少在 system prompt 开头塞时间戳。`[实测/自报]`
9. **工具不是越多越好，动态增删工具通常有害。** Manus："avoid dynamically adding or removing tools mid-iteration"，改用 logit masking（"Mask, Don't Remove"），因为工具定义在上下文前部，改动会击穿 KV-cache，且旧观察里引用的工具消失会导致 "schema violations or hallucinated actions"。Anthropic 同调："More tools don't always lead to better outcomes." `[主张 + 机制解释]`
10. **错误要留在上下文里。** Manus："leave the wrong turns in the context"；"Erasing failure removes evidence"；并称"we believe **error recovery is one of the clearest indicators of true agentic behavior**"。Anthropic 也说让 agent 知道工具在失败、"letting it adapt works surprisingly well"。**注意反例**：这不等于把原始 stack trace 无限堆进上下文，Anthropic 的 compaction 明确建议清理旧 tool result。`[主张]`
11. **失败恢复必须靠确定性 checkpoints，不能靠模型自由发挥。** Anthropic："we built systems that can resume from where the agent was when the errors occurred"，并把"模型自适应的错误处理"与"retry logic / regular checkpoints 这类确定性保护"组合使用。LangGraph 把这件事讲得最细：super-step checkpoint + node 级 task writes（pending writes），使同一 super-step 内失败时**已成功节点不重跑**。`[主张 + 文档]`
12. **`[文档]` "durability" 是显式可调的取舍，不是布尔值。** LangGraph 三档：`exit`（只在退出/中断时落盘，**崩溃不可恢复中间态**）、`async`（异步落盘，**崩溃窗口内可能丢 checkpoint**）、`sync`（下一步开始前同步落盘，最稳但更慢）。
13. **写入侧要幂等，重试要带 backoff+jitter，且只在栈的一层重试。** AWS："a five-deep stack of service calls... three retries at each layer... load on the database will increase **243x**"；"our best practice is to retry at a single point in the stack"；有副作用的调用"aren't safe to retry unless they provide idempotency"。Temporal 默认策略：指数退避系数 2.0、初始 1s、上限 100s、最大尝试次数 **0 ＝ 无限**、默认无非重试错误。`[文档/实测]`
14. **结构约束分"硬保证"和"软引导"两层，别混。** 硬：OpenAI Structured Outputs `strict: true` "guarantees the model will always generate responses that adhere to your supplied JSON Schema"；XGrammar 称 "**100% structural correctness**" 且 JSON 生成为 "near-zero overhead"。软：prompt 里写契约 + 事后校验 + 失败重喂（Instructor："Failed validations are automatically retried with the error message"）。**硬约束的代价**：形状被锁死，且拒绝回答（refusal）会**不遵循** schema。`[文档]`
15. **评测必须"结果 + 过程"并重，且 rubric 的措辞决定它是否真的在检查。** Anthropic 用 LLM judge 打 5 个维度；DeepResearch Bench 用 RACE（4 维动态加权 + 参考报告相对打分）；ResearchRubrics 用逐条 rubric。Anthropic Cookbook 的 grader 指南点破最普遍的失效模式："The default failure mode is a grader that approves everything." `[主张/文档]`

---

## 2. 逐来源明细

### 2.1 Anthropic

#### 2.1.1 How we built our multi-agent research system（2025-06-13）
来源：<https://www.anthropic.com/engineering/multi-agent-research-system>

架构：orchestrator-worker。lead agent 先规划并把 plan 写进 Memory（"since if the context window exceeds 200,000 tokens it will be truncated and it is important to retain the plan"），再并行 spawn 子 agent，最后交给 CitationAgent 做引用定位。

关键数字（全部为 Anthropic 自报 `[实测]`）：
- 内部 research eval：Opus 4 lead + Sonnet 4 subagents 比单 agent Opus 4 **高 90.2%**。
- BrowseComp 分析："three factors explained **95%** of the performance variance"，其中 "**token usage by itself explains 80%**"，另两个是 tool call 数与模型选择。
- 成本：agents 约 **4×** 于 chat，multi-agent 架构约 **15×** 于 chat。
- 并行化："lead agent spins up **3-5 subagents in parallel**"；"subagents use **3+ tools in parallel**"；"cut research time by **up to 90%** for complex queries"。
- 工作量分档（写进 prompt 的 scaling rules）：简单事实查证 1 agent / 3-10 tool calls；直接对比 2-4 subagents / 各 10-15 calls；复杂研究 >10 subagents。
- 工具描述自优化：tool-testing agent 改写 MCP 工具描述后，"**40% decrease in task completion time**"。

Prompt 工程要点（`[主张]`）："Teach the orchestrator how to delegate"（子 agent 需要 objective / output format / tools & sources / clear task boundaries，否则 "agents duplicate work, leave gaps"）；"Start wide, then narrow down"；"Guide the thinking process"（extended thinking 当可控 scratchpad）。

评测方法（重要，`[主张]`）：
- "Start evaluating immediately with small samples"：从 **约 20 条** query 起步，理由是早期 prompt 改动能把成功率从 30% 拉到 80%，效应量足够大。
- LLM judge 的 rubric 五维：factual accuracy / citation accuracy / completeness / source quality / tool efficiency。
- 反直觉结论："we experimented with multiple judges to evaluate each component, but found that a **single LLM call with a single prompt outputting scores from 0.0-1.0 and a pass-fail grade** was the most consistent and aligned with human judgements."
- 人评不可省：人发现了 agent "consistently chose SEO-optimized content farms over authoritative but less highly-ranked sources like academic PDFs or personal blogs"。

生产可靠性（`[主张]`）：错误会复利，必须能 resume；需要 full production tracing（且刻意**不**监控对话内容）；用 rainbow deployment 避免打断在跑的 agent；当前**同步**执行子 agent 造成瓶颈（lead 不能 steer、子 agent 之间不能协调）。

附录两条对 Ariadne 特别相关：
- "End-state evaluation of agents that mutate state over many turns"：对会改状态的多轮 agent，评**终态**而非逐轮，"break evaluation into discrete checkpoints where specific state changes should have occurred"。
- 子 agent 直接落文件系统，只回传引用（§1 第 7 条）。

**对 Ariadne 的可操作结论**
1. Ariadne 的"知识框架生成"若属于 coverage 类（把 N 个知识点逐个挂到框架、每条都要可追溯），fan-out 有正当理由；但应像 CMA 那样**先做一次匹配严谨度的单 agent 对照**再决定，否则无法区分"多 agent 有效"和"多 agent 只是多花钱"。
2. 把"工作量分档"落成**数据**（`prompts/*.md` 已有先例），并让 `assemble_agent` 依据任务复杂度选择工具面/子任务数；不要写死在 Rust 分支里，否则违反"提示词是数据"。
3. 评测不要一上来就建大集。按 Anthropic 的做法先固定 ~20 条真实 query 的迷你集，用来捕捉"这次改动是变好还是变坏"。

#### 2.1.2 Building effective agents（含时效免责声明）
来源：<https://www.anthropic.com/engineering/building-effective-agents>

- 核心模式清单：augmented LLM → prompt chaining → routing → parallelization（**sectioning** 与 **voting** 两种变体）→ orchestrator-workers → evaluator-optimizer → autonomous agent。`[主张]`
- 区分标准：orchestrator-workers 与 parallelization 拓扑相似，差别在"subtasks aren't pre-defined, but determined by the orchestrator based on the specific input"。
- evaluator-optimizer 的适用条件写得很具体："clear evaluation criteria" + "iterative refinement provides measurable value"。
- 三条落地原则："Maintain simplicity in your agent's design"；"Prioritize transparency by explicitly showing the agent's planning steps"；"Carefully craft your agent-computer interface (ACI) through thorough tool documentation and testing"。
- 对框架的警告："they often create extra layers of abstraction that can obscure the underlying prompts and responses, making them harder to debug"，并建议"start by using LLM APIs directly"。

**对 Ariadne 的可操作结论**
1. Ariadne 的 s1–s5 阶段管线本质是 **prompt chaining + gate**，而非自主 agent。Anthropic 明确说 chaining 的收益来自"making each LLM call an easier task"——因此**每个阶段的输入应该被上游收敛成"更容易的任务"**（这正是"提示词段"该负责的事），而不是把全量上下文一路带下去。
2. "Gate"应在**校验器层**做，而不是靠模型自查；这与 Ariadne 已有的 `graph/validate.rs` 整块拒收一致。

#### 2.1.3 Effective context engineering for AI agents
来源：<https://www.anthropic.com/engineering/effective-context-engineering-for-ai-agents>

- 定义："Context engineering refers to the set of strategies for curating and maintaining the optimal set of tokens (information) during LLM inference, including all the other information that may land there outside of the prompts."
- context rot 的机制解释：transformer 的 n² pairwise attention + 训练分布偏短序列 + 位置编码插值退化 ⇒ "a performance gradient rather than a hard cliff"。`[主张，引用了外部 needle-in-a-haystack 研究]`
- 系统提示要落在"right altitude"：一端是 "hardcoding complex, brittle logic"，另一端是 "vague, high-level guidance that fails to give the LLM concrete signals"。
- Just-in-time 检索：agent 只保留轻量引用（file paths / stored queries / web links），运行时用工具按需加载；Claude Code 用 `head`/`tail` 分析大文件而不整体入上下文。**代价被明说**："runtime exploration is slower than retrieving pre-computed data"，且需要"opinionated and thoughtful engineering"否则"an agent can waste context by misusing tools, chasing dead-ends"。
- 三种长时程技术中，**sub-agent 的返回量有明确数字**：子 agent 可能烧掉 "tens of thousands of tokens or more, but returns only a condensed, distilled summary of its work (often **1,000-2,000 tokens**)"。
- Compaction 的实操建议：先从**最大化 recall** 调 prompt，再迭代精度；"one of the safest lightest touch forms of compaction is tool result clearing"。
- Claude Code 的 compaction 保留什么："preserves architectural decisions, unresolved bugs, and implementation details while discarding redundant tool outputs or messages. The agent can then continue with this compressed context plus the **five most recently accessed files**."

**对 Ariadne 的可操作结论**
1. 子 agent / 阶段间返回应有**硬性 token 预算**（对标 1,000–2,000 tokens 的"蒸馏摘要"量级），并把它做成可测指标；否则 fan-out 的收益会被"回传垃圾"吃掉。
2. `DomainView` 这条接缝天然适合 JIT 上下文：让工具按需拉取领域状态，而不是把 11 张表的状态预拼进 system prompt。Anthropic 的 progressive disclosure 论证支持这个方向。

#### 2.1.4 Writing effective tools for agents（2025）
来源：<https://www.anthropic.com/engineering/writing-tools-for-agents>

- 工具返回格式要有 `ResponseFormat` 之类的开关：示例里详细响应 **206 tokens** vs 简洁响应 **72 tokens**，"we use **~⅓ of the tokens** with 'concise' tool responses"。`[实测/示例]`
- "For Claude Code, we restrict tool responses to **25,000 tokens** by default." `[文档]`
- 错误响应要可操作："prompt-engineer your error responses to clearly communicate specific and actionable improvements, rather than opaque error codes or tracebacks"。（原文同时给了"unhelpful error"与"helpful error"的对照示例。）
- 去 ID 化："merely resolving arbitrary alphanumeric UUIDs to more semantically meaningful and interpretable language (or even a 0-indexed ID scheme) **significantly improves Claude's precision in retrieval tasks by reducing hallucinations**." `[主张，方向明确但无数字]`
- 命名空间前缀 vs 后缀"have non-trivial effects on our tool-use evaluations. Effects vary by LLM"——**即：这个决策必须靠自己的评测定，不能抄。**
- 工具描述的重要性有硬案例：精修工具描述后 "Claude Sonnet 3.5 achieved state-of-the-art performance on the SWE-bench Verified evaluation"。
- 评测方法：用 held-out 测试集防过拟合；采集总运行时、tool call 总数、总 token、tool errors；"Lots of redundant tool calls might suggest some rightsizing of pagination or token limit parameters"。反面提醒："LLMs don't always say what they mean"（不要把模型的 CoT 自述当作失败原因的可靠证据）。

**对 Ariadne 的可操作结论**
1. Ariadne 的 `view_tree` / 领域工具应有 `concise|detailed` 之类的返回形状开关——这既省 token，也直接对应"UUID 与非语义 ID 诱发幻觉"的结论（把内部主键换成人类可读名）。
2. 把"tool errors / redundant calls / token 数"作为每阶段的**默认采集指标**（`report` / `inspect` 子命令已有落点），而不是出问题才查。

#### 2.1.5 Claude Cookbook（现在的 `managed_agents/` 系列）
来源：<https://github.com/anthropics/claude-cookbooks/blob/main/managed_agents/README.md>

⚠️ 注意：Anthropic 那篇多 agent 博文说"See the open-source prompts in our Cookbook"，但**本轮在 `anthropics/claude-cookbooks` 中没有定位到该 research 系统的原始 prompt**（未验证其是否仍公开）。下面是确实取到的内容。

- `CMA_plan_big_execute_small.ipynb`（coordinator 经济性）：`[实测/自报]`
  - 结构：coordinator **自己没有任何工具**，只有 `multiagent` roster；worker 被限定为 `web_search` + `web_fetch`，各自在**独立 session 线程**里读网页。
  - "On the authors' runs **84-98% of the team's input tokens billed at the worker rate**."
  - 关键方法论：必须跑一个"**rigor-matched solo-frontier control**"——"Left to its own judgment, a frontier model is economical — it reads a single source per fact and comes in cheap, but that's a lower-rigor product, not the same work at a different price."
  - **反例（极有价值）**：作为成本优化的 delegation 有"floor cost"，"Splitting the same work into more, narrower briefs **raised our bill** instead of lowering it — **brief granularity has an optimum**"。
  - **另一个反例（评测的真陷阱）**：两臂都把 20 个事实核验过了，但"both built their list of parks from **model memory**"，把 Kings Canyon 放在第 10（实际第 12），"The facts were audited; **the question decomposition wasn't**."
  - 适用边界：coverage 问题（20 facts × 权威来源）最受益；"Discovery questions — find one answer hiding in a big search space, in the style of benchmarks like BrowseComp — reward a frontier model's search intuition more, and the gap narrows."
  - session 级有强制 `budget`（示例 $10），超限会 pause 而不是继续烧钱。
- `CMA_verify_with_outcome_grader.ipynb`：`[文档/主张]`
  - grader 在**独立 context window**，看不到 writer 的推理；"The grader has no choice but to do those checks."
  - "**The default failure mode is a grader that approves everything.**" 差 rubric 例："check that the brief covers demand charges" → grader 扫一眼就能写"确认存在"。好 rubric 例："open the brief, find the demand-charges section, and confirm it states a \$/kW figure or a % of operating cost" → **强制产生证据**。
  - `max_iterations` 默认 **3**、上限 **20**；若每次都在 cap 处发现同类问题 ⇒ "the writer can't act on the feedback and you're paying for iterations that don't converge"。
  - "Why not just put the rubric in the system prompt?" —— "a writer that knows the criteria **is still grading its own work**."
- 其他 notebook 本身就是工程清单：`CMA_gate_human_in_the_loop`（含 **parallel-tool-call dedupe**）、`CMA_operate_in_production`（`session.budget_reached` webhook 做成本监督）、`CMA_prompt_versioning_and_rollback`（prompt 版本化 + 按 session pin 版本回滚）、`CMA_cap_session_spend`（`budget` 字段 + `budget_reached`）。

**对 Ariadne 的可操作结论**
1. **Ariadne 已有"只拒写了但写错、不拒没写"的校验器分层，方向正确，但要补一层"分级 rubric grader"**：让 grader 在干净上下文里对**成品**（图谱/卡片正文）逐条核验，并强制每条结论给出证据位置。否则默认行为就是"全部通过"。
2. 给长管线的每个阶段加**会话级预算与取消**（corresponds to `budget` / `budget_reached`），到顶暂停而非失败——这与 Manus 的"错误留在上下文"（让下一次能看见为什么停）一致。
3. 明确记录"问题分解未被审计"这一风险：Ariadne 的**选题/拆解阶段**（s1）应独立于"事实核验阶段"被评测，否则会重复 CMA 的 Kings Canyon 错误——所有事实都对，框架本身是错的。

### 2.2 Cognition：Don't Build Multi-Agents（对立面，必须讲清）
来源：<https://cognition.ai/blog/dont-build-multi-agents>

作者 Walden Yan（Devin 团队）。原文两条原则（逐字）：
- **Principle 1**："Share context, and share full agent traces, not just individual messages."
- **Principle 2**："Actions carry implicit decisions, and conflicting decisions carry bad results."
- 强度："I would argue that Principles 1 & 2 are so critical, and so rarely worth violating, that you should **by default rule out any agent architectures that don't abide by them**."
- 点名批评："libraries such as openai/swarm by OpenAI and microsoft/autogen by Microsoft **actively push concepts which I believe to be the wrong way of building agents**."
- 现状判断："it is evident that in 2025, running multiple agents in collaboration **only results in fragile systems**. The decision-making ends up being too dispersed and context isn't able to be shared thoroughly enough."

论证方式（Flappy Bird 思想实验）：把"做个 Flappy Bird 克隆"拆成两个子任务并行做，即使把原始任务原文抄给两个子 agent，二者仍会做出"视觉风格完全不一致"的鸟和背景——因为"**The actions subagent 1 took and the actions subagent 2 took were based on conflicting assumptions not prescribed upfront.**"

给出的替代方案：
1. **单线程线性 agent**（默认推荐）：上下文连续。
2. 长任务再加一个**专用的压缩模型**："a new LLM model whose key purpose is to compress a history of actions & conversation into key details, events, and decisions. This is hard to get right... Depending on the domain, you might even consider fine-tuning a smaller model (this is in fact something we've done at Cognition)."

他自己的论据里也有对 Claude Code 的**观察性**支持："As of June 2025, Claude Code is an example of an agent that spawns subtasks. However, **it never does work in parallel with the subtask agent, and the subtask agent is usually only tasked with answering a question, not writing any code.**"（并归因：子 agent 缺上下文，只够回答明确定义的问题。）

**与 Anthropic 的对立点，逐条摆明：**

| 议题 | Anthropic（Research） | Cognition |
|---|---|---|
| 并行子 agent | 核心增益来源，3-5 并行，时间 -90% | 默认应排除；冲突的隐式决策会毁掉一致性 |
| 上下文共享 | 子 agent 各有独立 context window，只回传蒸馏摘要（压缩即收益） | 必须共享**完整轨迹**；只传消息不够 |
| 收益归因 | token 用量解释 80% 方差 | 分散决策 + 上下文传递不畅 → 脆弱 |
| 长任务解法 | compaction / note-taking / sub-agent 三选 | 单线程 + 训练一个压缩模型 |
| 适用域自限 | 承认"some domains that require all agents to share the same context... are not a good fit" | 几乎所有域都该单线程 |

**不站队，但给出可判定的判据（本报告的调和）：**
- 两者在**可并行性**上其实接近：Anthropic 自己说 coding 类任务"involve fewer truly parallelizable tasks than research"，也说多 agent 只适合"heavy parallelization, information that exceeds single context windows"。
- 分歧的真正变量是**子任务之间是否存在未在提示中规定的隐式决策耦合**。Research（各查各的事实，最后汇总）耦合低；写代码/写文档（风格、命名、接口约定）耦合高。
- **中间路线已被工业界实现**：LangChain Deep Agents 默认 `isolated`、可切 `fork`；Manus 用文件系统当共享外部记忆，只传引用。这两者都是"降低传递量但不丢失关键决策"的工程折中。
- 反面证据（对 Cognition 不利）来自 Anthropic 的自报 90.2% 与 CMA 的 84-98% worker-rate 数据；但**这两者都不是在"隐式决策耦合高"的任务上测的**，因此并不直接否证 Cognition。

**对 Ariadne 的可操作结论**
1. Ariadne 的 s1–s5 是**线性阶段管线**——按 Cognition 的标准，它本来就该走"单线程连续上下文"，不应该为了并行而并行。真正的收益点在于**阶段内的 coverage 型 fan-out**（如并行核验 N 个知识点），而不是把"框架设计"这类高隐式耦合的决策拆开。
2. 如果将来要并行子任务，必须显式回答：**子任务的产出会被下游按什么契约消费？**（Ariadne 已有图谱契约 `graph/parse.rs` + `validate.rs`——把隐式决策**强制写成契约**，正是对 Principle 2 的工程化解法，比"共享完整轨迹"更省上下文。）
3. 类 Claude Code 模式（子 agent 只回答问题、不写产物）在 Ariadne 里对应"**只读探测型子任务**"（如"这个术语在该领域通常是什么含义"），这类值得优先尝试。

### 2.3 Manus：Context Engineering for AI Agents
来源：<https://manus.im/blog/Context-Engineering-for-AI-Agents-Lessons-from-Building-Manus>（2025-07-18，Yichao "Peak" Ji）

- 团队立场：赌 context engineering 而非训练端到端 agentic 模型，理由是"ship improvements in hours instead of weeks"。代价诚实写出："we've **rebuilt our agent framework four times**"，自称这套手工搜索叫 "Stochastic Graduate Descent"。`[主张]`
- **KV-cache**：
  - "the average **input-to-output token ratio is around 100:1**"
  - "with Claude Sonnet, for instance, cached input tokens cost **0.30 USD/MTok**, while uncached ones cost **3 USD/MTok** — a **10x** difference"
  - 三条做法：keep prompt prefix stable（"even a single-token difference can invalidate the cache from that token onward"；**别在 system prompt 开头放精确到秒的时间戳**）；make context append-only + 确定性序列化（"Many programming languages and libraries don't guarantee stable key ordering when serializing JSON objects, which can silently break the cache"）；必要时显式标 cache breakpoints。
- **Mask, Don't Remove**：动态增删工具的代价 (1) 工具定义在上下文前部，改动击穿 cache；(2) 上下文里旧观察引用了已不存在的工具 ⇒ "Without constrained decoding, this often leads to **schema violations or hallucinated actions**"。解法是 logit masking + response prefill（auto / required / specified 三种 function-calling 模式），并**故意让同类工具共享前缀**（`browser_`、`shell_`）以便按状态机约束。
- **File system as context**："we treat the file system as the ultimate context in Manus: unlimited in size, persistent by nature, and directly operable by the agent itself"，并强调"an agent, by nature, must predict the next action based on all prior state — and you **can't reliably predict which observation might become critical ten steps later**. From a logical standpoint, any irreversible compression carries risk." 压缩原则："**always designed to be restorable**"（网页可丢，URL 必须留）。
- **Recitation / attention 操控**：Manus 会自己写 `todo.md` 并逐步更新。"A typical task in Manus requires around **50 tool calls** on average." 重写 todo ＝ 把全局计划"recite into the end of the context"，避开 lost-in-the-middle。`[实测/主张]`
- **Keep the wrong stuff in**：见 §1 第 10 条。并批评学术基准"often focus on task success under ideal conditions"，认为错误恢复被严重低估。
- **Don't get few-shot**：上下文里大量雷同的 action-observation 对会让模型"照抄节奏"。例子：让 Manus 审 20 份简历，"the agent often falls into a rhythm—repeating similar actions simply because that's what it sees in the context"。解法是**引入受控的多样性**（不同序列化模板、改写、顺序/格式微扰）。
- 结尾免责："None of what we've shared here is universal truth — but these are the patterns that worked for us."

**对 Ariadne 的可操作结论**
1. **Ariadne 有天然的 KV-cache 风险**：`assemble_agent` 拼装提示词段、`DomainView` 注入领域状态、以及可能的头部时间戳/随机序列化，都会击穿前缀缓存。应做一条硬约定：**system 段拼装顺序固定、内容纯静态；一切可变状态只能追加在尾部**，并把 JSON 序列化（若用 `serde_json`，注意 `HashMap` 迭代序）固定为有序。
2. **`todo.md` 式 recitation 与 Ariadne 的 `pending` 概念同构**：把"本轮要处理的知识项"在**每轮迭代末尾重述**（而不是只在开头写一次），是低成本、可立即验证的改进——尤其对"写进 system 段会被系统性无视"的既有观察，这是一条正交的解法。
3. **不要用 few-shot 堆同类示例**：Ariadne 的 `prompts/*.md` 里若出现大量几乎相同的"卡片样例"，会诱发惰性复制。改为少量、多样化、带边界差异的示例；并在批次任务（如连续处理多张卡）中引入格式微扰。

### 2.4 LangChain / LangGraph / Deep Agents
主要来源（均为 Mintlify `.md` 原文）：
- <https://docs.langchain.com/oss/python/langgraph/persistence.md>
- <https://docs.langchain.com/oss/python/langgraph/checkpointers.md>
- <https://docs.langchain.com/oss/python/langgraph/interrupts.md>
- <https://docs.langchain.com/oss/python/langgraph/backward-compatibility.md>
- <https://docs.langchain.com/oss/python/deepagents/context-engineering.md>
- <https://docs.langchain.com/oss/python/deepagents/subagents.md>
- <https://docs.langchain.com/oss/python/langchain/multi-agent/index.md>
- <https://blog.langchain.com/deep-agents/>

持久化与断点恢复（`[文档]`，本报告最"可照抄"的一节）：
- 两种机制分工明确：**checkpointer** ＝ 单 thread 内 graph state 快照（短期/线程内）；**store** ＝ 跨 thread 的应用自定义 KV（长期记忆）。
- 粒度：**super-step** 边界打 checkpoint（"A super-step is a single 'tick' of the graph where all nodes scheduled for that step execute (potentially in parallel)"）；此外**每个 node 完成时**单独把写出落到 `checkpoint_writes`。
- **pending writes 的精确语义**："When a graph node fails mid-execution at a given super-step, LangGraph stores pending checkpoint writes from any other nodes that completed successfully at that super-step. When you resume graph execution from that super-step you **don't re-run the successful nodes**."（这正是 at-least-once 与"不重跑已成功节点"之间的工程折中。）
- `thread_id` 是主键；`checkpoint_ns`（`"node_name:uuid"`，嵌套用 `|` 连接）标识子图归属。**子图状态不会立即对父图可见**："each subgraph manages its own checkpoint namespace"，文档建议用 shared Store 或让子图写父 checkpoint。
- **durability 三档**（见 §1 第 12 条），原文措辞：
  - `"exit"`：只在退出/出错/HITL 中断时落盘，"**intermediate state is not saved, so you cannot recover from system failures (like process crashes) mid-execution**"。
  - `"async"`："there is a small risk that LangGraph does not write checkpoints if the process crashes during execution"。
  - `"sync"`：每步开始前同步落盘。默认值文档在此页未给出（未验证）。
- 存储优化（beta）：`DeltaChannel` 只存增量以降低 checkpoint 体积；`MemorySaver`/`InMemorySaver` **重启即丢**；checkpoint 会无界增长，文档建议定期 prune；`PostgresSaver` 的 `thread_id` 需 **< 255 字符**。
- 中断（`[文档]`）：`interrupt()` 可放在节点任意位置且**可条件化**（区别于 static breakpoints）；"When an interrupt is triggered, LangGraph saves the graph state using its persistence layer and **waits indefinitely** until you resume"；恢复用 `Command(resume=...)`，其值成为 `interrupt()` 的返回值；payload 必须 JSON 可序列化。
- **向后兼容（对 Ariadne 极相关，`[文档]`）**：LangGraph 把最新代码**立即应用于所有 thread**（含从 checkpoint 恢复的），所以升级要自己推理兼容性。三类断裂：
  1. **technical**：在 thread 暂停于某节点时**重命名/删除该节点** ⇒ 恢复失败（"a missing node has nowhere to resume from"）；重命名/删除 State key、把 Optional 字段改成必填、新增无默认值的必填字段 ⇒ 旧 checkpoint 校验不过。
  2. **business**：老 run 理应继续走老业务逻辑，但代码已变。
  3. **non-determinism**：仅 Functional API。
  - 推荐做法：新 State 字段一律 `NotRequired` / `Optional[...] = None`，"so old checkpoints still validate"。**边拓扑本身不进 checkpoint**，因此增删改边对在途 thread 是安全的；唯一会破坏中断 thread 的拓扑改动是重命名/删除节点。

Deep Agents（`[文档]`）：
- 上下文分类很清晰：input context（启动即入 system prompt）/ runtime context（invoke 时传入，**会传播给子 agent**）/ context compression（自动）/ context isolation with subagents / long-term memory（虚拟文件系统）。
- **offloading 阈值有明确数字**：tool call 输入或结果超过 **20,000 tokens** 时落盘并换成文件引用（结果只留前 10 行预览）；当上下文越过模型窗口的 **85%** 时，开始截断较早的 tool call 输入并替换为磁盘指针；再不行才做 summarization。
- **subagent 的定位就是 context quarantine**："Subagents isolate this detailed work—the main agent receives only the final result, not the dozens of tool calls that produced it." 适用/不适用被明确列出：✅ 会污染主上下文的多步任务，❌ "When you need to maintain intermediate context"。
- **`mode: "isolated"`（默认）vs `mode: "fork"`**：isolated 时子 agent 只看你给的任务描述、"has no memory of the conversation that led up to the delegation"；fork 时"inherits the parent's full conversation history and exact system prompt"。**这等于把 §1 第 6 条的争议做成了一个配置项。**
- 同步子 agent 会让 supervisor 阻塞；需要"mid-flight steering and cancellation"时要用 async subagents（另有专页）。
- Skills 走 progressive disclosure（启动只读 frontmatter，相关才载全文）；memory（`AGENTS.md`）则**永远注入**，文档警告"Keep memory minimal to avoid context overload"。

**对 Ariadne 的可操作结论**
1. **Ariadne 的"11 张表 + 分阶段落库"应显式区分 checkpoint 语义与 store 语义**：阶段内的中间态（跑了一半的图）走"checkpoint"（可恢复、可丢弃），跨会话/跨任务的领域知识走"store"（长期、唯一真源）。当前若两者混在一张表里，会导致"恢复"和"记忆"互相污染。
2. **落地 pending-writes 的等价物**：把"某阶段内哪些子步骤已成功"写成可提交的细粒度行，使重跑时**不重跑已成功的部分**。这是 Ariadne 长任务可靠性里性价比最高的一条。
3. **Ariadne 的校验器分层原则（"只拒写了但写错，不拒没写"）在 LangGraph 的兼容性规则里有独立佐证**：新字段必须 Optional/NotRequired 才能让旧数据通过校验。**把这条从"经验"升级为"硬约束并写进 ADR"**——它是避免新契约卡死已跑通管线的关键，且已被外部工程实践验证。

### 2.5 OpenAI Agents SDK / Swarm
来源：<https://openai.github.io/openai-agents-python/multi_agent/>、<https://openai.github.io/openai-agents-python/handoffs/>、<https://raw.githubusercontent.com/openai/swarm/main/README.md>

- **Swarm 已废弃**：README 顶部即写 "Swarm (experimental, educational)"，"Swarm is now replaced by the OpenAI Agents SDK, which is a production-ready evolution of Swarm." `[文档]` ⇒ **任何以 Swarm 为架构依据的论证都已过时**（Cognition 那篇点名的 openai/swarm 正属此列）。
- 编排的**两分法**（原文）："Allowing the LLM to make decisions"（用模型规划、推理、决定步骤）vs "**Orchestrating via code**: determining the flow of agents via your code"，且"You can mix and match these patterns"。
- 官方给出的取舍（原文表）：
  - **Agents as tools**：manager 保留对话控制权，通过 `Agent.as_tool()` 调专家。"Best when: You want one agent to own the final answer, combine outputs from multiple specialists, or enforce shared SDK guardrails in one place."
  - **Handoffs**：分诊 agent 把对话交给专家，专家**成为当前 turn 的活动 agent**。"Best when: You want the specialist to respond directly, keep prompts focused, or have the handoff switch the active instructions without requiring the manager to narrate the result."
  - 选择规则（原文）："Use agents as tools when a specialist should help with a bounded subtask but should not take over the user-facing conversation. Use handoffs when routing itself is part of the workflow and you want the chosen specialist to own the remainder of the current turn."
- Handoff 的机制细节（`[文档]`）：handoff 对 LLM 表现为一个工具，默认名 `transfer_to_<agent_name>`；`input_type` 定义 handoff 工具调用的参数 schema，**SDK 在本地校验返回 JSON** 再传给 `on_handoff`；`is_enabled` 在模型返回参数**之前**求值，因此**不能用它做基于参数的授权**（"If authorization depends on the parsed fields, perform the check at the start of `on_handoff`... If authorization fails, raise instead of returning"）；`input_filter` / `RunConfig.nest_handoff_history` 控制接收方能看到多少历史。**一个 handoff 只能去一个目的地**，多目的地要注册多个。
- 官方对 LLM 编排的成功要素（`[主张]`）：invest in good prompts；monitor & iterate；allow the agent to introspect and improve（"run it in a loop, and let it critique itself; or, provide error messages and let it improve"）；have specialized agents；"**Invest in evals**"。
- code 编排的三种常见形态：structured outputs 做分类再路由；chaining（research → outline → draft → critique → improve）；while-loop + evaluator agent 直到通过。

**对 Ariadne 的可操作结论**
1. **Ariadne 属于 "orchestrating via code"**（固定的 s1–s5），这正是 OpenAI 文档所说"more deterministic and predictable, in terms of speed, cost and performance"的一侧——**不要为了"agent 感"把阶段顺序交给模型决定**。
2. **"agents as tools" 比 "handoff" 更贴合 Ariadne**：因为 Ariadne 需要"一个 owner 产出最终知识框架"。若引入子能力（如"术语检索""引用核验"），应做成**受控子工具/子任务并回传结果**，而不是把控制权交出去。这也同时满足 Cognition 的 Principle 2（不产生无人协调的隐式决策）。

### 2.6 AutoGen / AG2 / CrewAI / MetaGPT

**AutoGen（Microsoft，AgentChat）** 来源：<https://microsoft.github.io/autogen/stable/user-guide/agentchat-user-guide/tutorial/teams.html>、<https://microsoft.github.io/autogen/stable/user-guide/agentchat-user-guide/swarm.html>
- 四个 team preset（原文）：`RoundRobinGroupChat`、`SelectorGroupChat`、`MagenticOneGroupChat`、`Swarm`。
- **RoundRobin 的上下文模型**（原文）："all agents **share the same context** and take turns responding in a round-robin fashion. Each agent, during its turn, **broadcasts its response to all other agents**, ensuring that the entire team maintains a consistent context." `[文档]` ⇒ 这是**与 Cognition 建议最正面冲突的默认行为**（广播式共享 = 上下文膨胀最快的一档）。
- 终止条件是显式的一等概念：`TextMentionTermination("APPROVE")`，团队"runs the agents until the termination condition was met"，返回含全部消息的 `TaskResult`。
- **Swarm team 的语义**：`HandoffMessage` 信号；"When an agent generates a HandoffMessage, the receiving agent takes over the task **with the same message context**"；文档自称是 high-level API，需要更细控制时应改用 Core API 自己实现。
- 官方自己劝退："start with a single agent for simpler tasks, and transition to a multi-agent team when a single agent proves inadequate."

**AG2** 来源：<https://docs.ag2.ai/latest/>、<https://api.github.com/repos/ag2ai/ag2>
- 该仓库自述（原文）："**AG2 (formerly AutoGen): The Open-Source AgentOS**"；repo `ag2ai/ag2`，`created_at` 2024-11-11，stars 4984。首页文案：`The Open-Source AgentOS`、"Built-in conversation patterns"、"Seamless Human-AI collaboration"。
- **未验证**：AG2 的 orchestration / teams 具体页面本轮返回 404（我探测的 URL 已失效），其与 Microsoft AutoGen 的**具体差异清单没有取到一手来源**。任何"AG2 相比 AutoGen 改了什么"的具体说法，本轮不予确认。

**CrewAI** 来源：<https://docs.crewai.com/concepts/crews>、<https://docs.crewai.com/concepts/flows>
- Crew（角色团队）：`process` 默认 **sequential**；`hierarchical` 时由 manager agent 协调并**校验结果**（"A manager agent coordinates the crew, delegating tasks and validating outcomes before proceeding. Note: A manager_llm or manager_agent is required"）。任务间用 `context` 参数显式传递依赖（示例 `"context": ["research"]`）。`memory` 支持 short-term / long-term / entity 三档。
- Flow（事件驱动）："structured, event-driven workflows"；用 `@start()` / `@listen(...)` 装饰器；每个 Flow 实例自动获得唯一 UUID 的 state；"State can also store additional data... that persists throughout the flow's execution"。
- 回放：Crew 支持"replay from your latest kickoff tasks, **still retaining context from previously executed tasks**"；高并发建议用 `akickoff()` / `akickoff_for_each()`。
- `[文档]` 层面 Crew（自主）与 Flow（确定性）是**两套不同抽象**，官方建议按是否需要确定性来选择——这与 OpenAI 的"LLM 编排 vs 代码编排"是同一个二分。

**MetaGPT** 来源：<https://arxiv.org/abs/2308.00352>
- 摘要原文（`[主张]`）："MetaGPT encodes **Standardized Operating Procedures (SOPs)** into prompt sequences for more streamlined workflows, thus allowing agents with human-like domain expertise to **verify intermediate results** and reduce errors." 以及 "utilizes an **assembly line paradigm** to assign diverse roles to various agents"。
- 问题陈述很直白："Solutions to more complex tasks, however, are complicated through **logic inconsistencies due to cascading hallucinations caused by naively chaining LLMs**."
- 结论：在协作软件工程基准上"generates more coherent solutions than previous chat-based multi-agent systems"（`[主张]`，非具体数字）。

**对 Ariadne 的可操作结论**
1. **AutoGen 的 RoundRobin 广播式共享上下文是反面教材**：Ariadne 若在阶段间使用"全量消息广播"，会同时踩 KV-cache（§2.3）与上下文污染（§2.1.3）。应采用 CrewAI/OpenAI 那种**显式 `context` 依赖声明**——Ariadne 的每阶段"输入 = 显式声明的上游产物"比"上游全部输出"更可取。
2. **MetaGPT 的 SOP + 中间结果校验，正是 Ariadne "提示词是数据 + 工具层校验器"路线的学术版**。差别在于 MetaGPT 把 SOP 编码进 prompt（软约束），Ariadne 把硬约束放在校验器（硬约束）——**Ariadne 的分层更可靠**，可以把这个对比写进 ADR 作为设计依据。
3. **终止/停止条件必须是一等公民**：AutoGen 用 termination condition、CrewAI 用 task 完成、Ariadne 用阶段边界。在自主性提升前，先保证"最多 N 轮/最多 N 次工具调用"是可配置且可观测的。

### 2.7 长任务可靠性：checkpoint / resume / 预算 / 幂等 / 重试

**Temporal** 来源：<https://docs.temporal.io/encyclopedia/retry-policies>、<https://docs.temporal.io/workflow-execution/event>、<https://docs.temporal.io/workflow-execution/continue-as-new>
- 默认 Retry Policy（`[文档]`，数字逐字）："exponential backoff with a **2.0 backoff coefficient**, starting with a **1-second initial interval** and capping at a **maximum interval of 100 seconds**. By default, the **maximum attempt of retries are set to zero which is evaluated as unlimited** and **non-retryable errors default to none**."
- 职责划分（极重要的架构约束）："**Workflow code must be deterministic to support replay**, and failure-prone or non-deterministic operations (**API calls, LLM invocations, etc.**) should be placed in **Activities**, which have built-in retry support."
- Activity 默认自动重试；Workflow 默认**不**重试。Workflow Task Execution 不受 Retry Policy 管辖，它以指数退避重试、"with an exponential backoff and a max interval of 10 minutes"，受 Workflow Execution Timeout（默认无限）约束。
- **Event History 硬上限**（`[文档]`）：超过 **10,240** events 开始告警；超过 **51,200 events**、或 **>2000 Updates**、或 **>10000 Signals** 时 Workflow Execution **被终止**。规避手段是 **Continue-As-New**："allows you to checkpoint your Workflow's state and start a fresh Workflow"，可重复执行 ⇒ "your Workflow can run forever"。

**AWS Builders' Library：Timeouts, retries, and backoff with jitter** 来源：<https://aws.amazon.com/builders-library/timeouts-retries-and-backoff-with-jitter/>
- **重试放大**（`[实测/主张]`）："Consider a system where the customer's call causes a **five-deep stack** of service calls... and **three retries at each layer**. ... If each layer retries independently, the load on the database will increase **243x**, making it unlikely to ever recover." ⇒ "for low-cost control-plane and data-plane operations, our best practice is to **retry at a single point in the stack**."
- **幂等性**："APIs with side effects aren't safe to retry unless they provide idempotency. This guarantees that the side effects happen only once no matter how often you retry. **Read-only APIs are typically idempotent, while resource creation APIs may not be.**"
- **jitter**："If all the failed calls back off to the same time, they cause contention or overload again"；并给出一条反直觉的调试建议——**周期性任务的 jitter 应按 host 确定性生成**（同一 host 每次相同），这样"if there is a service being overloaded, or a race condition, it happens the same way in a pattern"，便于定位；纯随机反而让问题变成随机、难以排查。
- **token bucket** 优于 circuit breaker（作者观点）："circuit breakers introduce modal behavior into systems that can be difficult to test, and can introduce significant addition time to recovery. We have found that we can mitigate this risk by limiting retries locally using a **token bucket**."
- 何时该放弃重试："We avoid this amplification by **retrying only when we observe that the dependency is healthy**. We stop retrying when the retries are not helping to improve availability."

**LangGraph durability / pending writes**：见 §2.4（不重复）。

**对 Ariadne 的可操作结论**
1. **把"LLM 调用"当作 Temporal 意义上的 Activity，而不是 Workflow 步骤**：即"每次模型调用/工具调用"必须是一个**可独立重试、有自己超时、幂等可重放**的单元；阶段编排（s1–s5）是确定性的"工作流"。当前若在阶段函数内部直接串多次 LLM 调用且中途崩溃就整段重来，应改为**阶段内细粒度落盘**。
2. **重试必须只在一层发生，且要带 jitter + 上限**：Ariadne 既有 Rust 侧、也可能有 cos 框架侧的重试。AWS 的 243x 论证说明**双层重试会乘法放大**。建议：重试只在领域层（`ariadne-pipeline`）一处，工具层不做隐式重试，并给每类错误标"可重试/不可重试"。
3. **幂等键要落在"知识项"上，而不是"调用"上**：写卡片/图谱块这类有副作用的操作，应以 `(session/stage, 领域对象 id, 内容哈希)` 作为去重键，使"重跑同一阶段"不产生重复行。这与 Temporal 的 WorkflowID / AWS 的 client token 是同一手法。

### 2.8 结构化输出与 schema 约束（JSON mode / 函数调用 / 校验器分层）

来源：
- <https://cookbook.openai.com/examples/structured_outputs_intro>（经 GitHub raw 取得 notebook 原文：`openai/openai-cookbook`）
- <https://github.com/dottxt-ai/outlines>（README）
- <https://github.com/guidance-ai/guidance>（README）
- <https://github.com/mlc-ai/xgrammar>（README）+ 技术报告 <https://arxiv.org/abs/2411.15100>
- <https://github.com/jxnl/instructor>（README）
- <https://www.anthropic.com/engineering/writing-tools-for-agents>（见 §2.1.4）

**硬保证层**
- OpenAI Structured Outputs（`[文档]`，notebook 原文）："Structured Outputs is a new capability... that **guarantees the model will always generate responses that adhere to your supplied JSON Schema**"，通过 `strict: true` 开启。**与 JSON mode 的关键差别被写死**："Unlike JSON mode, Structured Outputs **constrains the shape of the JSON, not only its validity**." 旧行为仅是"specify that the model should return a valid JSON"。
  - **代价与例外**：refusal 路径不遵循 schema——"the model may occasionally refuse to fulfill the request for safety reasons. Since a refusal does not follow the schema you have supplied..."。⇒ **调用方必须处理"合法拒绝"这一非 schema 响应**。
- Outlines（`[文档/主张]`）："**Outlines guarantees structured outputs during generation** — directly from any LLM"，并明确反对"先自由生成再解析"："Most solutions attempt to fix bad outputs after generation using parsing, regex, or fragile code that breaks easily."
- Guidance（`[文档/主张]`）：可用 **regex 与 CFG** 约束生成，并且能"interleave control (conditionals, loops, tool use) and generation"，"It can ensure that the output conforms to **any context free grammar** (so long as the backend LLM has full support for Guidance)"。**注意这个附加条件**：保证强度取决于后端是否原生支持。
- XGrammar（`[文档/主张]`）："It leverages constrained decoding to ensure **100% structural correctness** of the output"；支持 JSON / regex / 自定义 CFG；性能上"It has achieved **near-zero overhead** in JSON generation"。（XGrammar-2 于 2026-05 发布。）
- **硬约束的反面**：Manus 的观察（§2.3）是**不使用约束解码会直接导致 schema 违规或幻觉动作**——即约束不是"锦上添花"，在某些 agent 循环里是防错前提。

**软校验层（写错才拒 / 没写放行）**
- Instructor（`[文档]`）："Failed validations are **automatically retried with the error message**"；对 raw JSON mode 的对比是"provides automatic validation, retries, streaming, and nested object support. No manual schema writing."
- 这与 Ariadne 既有的分层原则同构：**语法 → schema → 语义**三级，且只在"写了但写错"时拒收。

**关于"约束解码是否损害推理"**：本轮**未取得一手来源**。XGrammar / Outlines / Guidance 都只讲结构与开销，没有讲对推理质量的影响；因此本报告**不对该命题表态**（未验证）。

**对 Ariadne 的可操作结论**
1. **Ariadne 目前是"prompt 内嵌 JSON 契约 + 事后校验"，属于软保证**。若要提升，首选不是在 prompt 里写得更多，而是**在可能时启用原生结构化输出/约束解码**（取决于 cos 框架接的 provider 能力）。**但**：硬约束会同时锁死"可选字段为空"的表达空间——这与 Ariadne 的"没写要放行"原则冲突。**结论：硬约束只用于**必须存在的**骨架字段（如块的 type、卡片必填键），可选语义字段仍走软校验。**
2. **必须显式处理"模型合法拒绝"**：不可把"返回不符合 schema"一律当成 bug 重试——OpenAI 明确有 refusal 通道。Ariadne 的错误分支应区分 `拒答 / schema 违规 / 语义违规`，分别走不同策略（拒答 ⇒ 记录并跳过；schema 违规 ⇒ 重喂错误；语义违规 ⇒ 整块拒收）。
3. **校验错误信息就是下一次的 prompt**（Instructor 的做法）：`graph/validate.rs` 抛出的信息应写成"可操作的修正指引"（对标 Anthropic 的 helpful error 示例），而不是仅回显字段名。

### 2.9 幻觉与引用：attribution / citation verification / claim-level grounding / self-consistency

来源（均为 arXiv 摘要页，逐字取用）：
- FActScore：<https://arxiv.org/abs/2305.14251>
- ALCE：<https://arxiv.org/abs/2305.14627>
- AttrScore：<https://arxiv.org/abs/2305.06311>
- Self-Consistency：<https://arxiv.org/abs/2203.11171>

- **FActScore（claim/atomic-fact 级）** `[实测]`：把长文拆成 atomic facts，算"被可靠知识源支持的百分比"。动机："generations often contain a mixture of supported and unsupported pieces of information, **making binary judgments of quality inadequate**"。结果："ChatGPT only achieves **58%**"。自动化估计器"with **less than a 2% error rate**"。成本对照：用自动指标评 6,500 条生成，"would have cost **$26K** if evaluated by humans"。
- **ALCE（引用质量三维）** `[实测]`：三个维度 "**fluency, correctness, and citation quality**"，并声称与人工判断强相关。关键负面结论："on the ELI5 dataset, even the best models **lack complete citation support 50% of the time**"。同时指出评测的可复现性问题：existing work "mainly relies on commercial search engines and human evaluation, making it challenging to reproduce and compare"。
- **AttrScore（attribution 判定）** `[主张/实测]`：定义 attribution error 的类型学，比较两条路线——prompt LLM vs 微调小模型（训练数据从 QA / fact-checking / NLI / summarization 改造）；自建 12 领域测试集（来源 New Bing）。结论措辞谨慎："highlight both promising signals and challenges"（**未给单一主指标数字**）。
- **Self-Consistency（一致性）** `[实测]`：采样多条推理链后对答案做边缘化投票，取代 greedy decoding。提升幅度：GSM8K **+17.9%**、SVAMP **+11.0%**、AQuA **+12.2%**、StrategyQA **+6.4%**、ARC-challenge **+3.9%**。前提假设写明："a complex reasoning problem typically admits multiple different ways of thinking leading to its **unique correct answer**"——**开放式写作类任务不满足该前提**，不能直接照搬。
- Anthropic 侧的对应做法：CitationAgent 专门"identify specific locations for citations"，并声称"This ensures all claims are properly attributed to their sources"（`[主张]`）；LLM judge 的 rubric 含 citation accuracy（"do the cited sources match the claims?"）。

**对 Ariadne 的可操作结论**
1. **把"引用核验"做成独立于生成阶段的 claim 级检查**（对标 §2.1.5 的 grader + FActScore 的 atomic fact 拆解）。Ariadne 的"卡片正文 + 来源"结构天然适配：**逐条原子声明 → 判定是否有来源支持 → 汇总支持率**，而不是只判"整张卡对不对"。理由：FActScore 的核心论证正是"二值判断不足"。
2. **不要直接依赖 self-consistency 于开放式内容生成**：其成立前提是"唯一正确答案"。它在 Ariadne 的**抽取/判定型**子任务（如"这句术语属于哪个类别"）上可用，在**写作型**子任务（框架描述、综述）上应改用 rubric grader，否则一致性高只意味着"稳定地重复同一个错"。
3. **对"引用存在但支持度不足"要有独立指标**：ALCE 的 50% 数字说明"有引用"离"引用成立"很远。Ariadne 应至少区分 `无引用 / 引用存在 / 引用支持该声明` 三态并分别计数。

---

## 3. 评测基准对照表

| 基准 | 评什么 | 形式与规模 | 评分方式 | 关键数字（原文） | 已知偏差 / 适用边界 |
|---|---|---|---|---|---|
| **DeepResearch Bench** <https://arxiv.org/abs/2506.11763> | Deep Research 的**报告质量 + 检索/引用能力** | 100 个 PhD 级任务，22 个领域；提交物为长报告 | **RACE**：4 维（Comprehensiveness / Insight-Depth / Instruction-Following / Readability），**动态生成任务相关 criteria 与权重**，且**与一份高质量参考报告做相对打分**；**FACT**：Citation Accuracy (C.Acc.) + Average Effective Citations (E.Cit.) | 4 维正交解耦；Gemini-2.5-Pro DR 平均 **111.21** 条有效引用；judge 用 Gemini-2.5-Pro Preview，**约 \$0.13/query**；人评 50 任务 × 4 agent = **600** 份报告，每份 PhD 级评审 **30–60 分钟** | ⚠️ **参考报告取自 Gemini-2.5-Pro Deep Research 的输出**，judge 亦为 Gemini 系 ⇒ 存在 self-preference / 参考系偏置风险；作者自承人评样本"modest"、领域选择可能引入团队自身偏见；**绝对分不可跨参考系比较**，作者建议"focus on the rankings and proportional differences" |
| **ResearchRubrics** <https://arxiv.org/abs/2511.07685> | 对**开放式 DR 查询**的 rubric 依从度 | **2,500+ 条专家撰写 rubric**，配 domain-diverse prompts；投入 **2,800+ 小时**人工 | 逐条 rubric 依从（human 与 model-based 两套协议）；另提出复杂度框架 3 轴：**conceptual breadth / logical nesting / exploration** | 连领跑 agent（Gemini DR、OpenAI DR）**平均 compliance < 68%**；主要失因："missed implicit context and inadequate reasoning about retrieved information" | rubric 依从 ≠ 答案正确；复杂度三轴可作为**任务选取**的工具；失因分析（隐式上下文、检索推理）对系统设计有直接指向 |
| **BrowseComp** <https://arxiv.org/abs/2504.12516> | 浏览 agent 找"难找且纠缠"的信息 | **1,266** 题；答案短、易判 | 对参考答案判正误 | 作者自评与编程竞赛类比："an incomplete but useful benchmark" | 明确"sidesteps challenges of a true user query distribution, like **generating long answers or resolving ambiguity**" ⇒ **不适合**评报告写作能力；适合评 discovery 型能力 |
| **GAIA** <https://arxiv.org/abs/2311.12983> | 通用助手：推理 + 多模态 + 浏览 + 工具 | **466** 题，答案唯一；**300 题答案保留**用于排行榜 | 精确答案比对 | 人类 **92%** vs GPT-4 + plugins **15%** | 概念上对人类简单 ⇒ 与"专业难度"基准正交；答案保留意味着**不能本地全量复现** |
| **HLE (Humanity's Last Exam)** <https://arxiv.org/abs/2501.14249> | 前沿闭卷学术知识 | **2,500** 题，多学科，多选 + 短答 | 自动判分（有唯一解） | 动机：LLM 在 MMLU 上已 **>90%**；题目"**cannot be quickly answered via internet retrieval**" | **闭卷** ⇒ 与需要检索的 research agent 目标相反，**不要用它评 Ariadne**；适合评"内部知识/推理"底线 |
| **FActScore** <https://arxiv.org/abs/2305.14251> | 长文的**事实精度** | 拆 atomic facts，算支持比例 | 用可靠知识源逐条判支持 | ChatGPT 仅 **58%**；自动估计器误差 **< 2%**；6,500 条生成人工评需 **\$26K** | 依赖"可靠知识源"的可得性与口径；适合传记类事实密集文本 |
| **ALCE** <https://arxiv.org/abs/2305.14627> | **带引用生成**的可复现评测 | 多问题集 + 检索语料，需端到端系统 | fluency / correctness / **citation quality** 三维自动指标（自称与人工强相关） | ELI5 上最好的模型**有 50% 的时候引用支持不完整** | 强调可复现（反对依赖商业搜索+人工）；citation quality 需引用粒度标注 |
| **AttrScore** <https://arxiv.org/abs/2305.06311> | 单条声明的 **attribution 判定** | 12 领域自建测试集（New Bing）+ 模拟样本 | prompt LLM vs 微调小模型 | 原文未给单一主指标（"promising signals and challenges"） | 定义了 attribution error 类型学 —— 可直接拿来做 Ariadne 的错误分类 |
| **MT-Bench / Chatbot Arena** <https://arxiv.org/abs/2306.05685> | LLM-as-judge 的**可用性与偏差** | 多轮题集 + 众包对战 | 与人类偏好的一致率 | GPT-4 判官与人类偏好一致性 **>80%**，"the same level of agreement between humans" | 原文自列偏差：**position, verbosity, self-enhancement biases**，以及"limited reasoning ability" |
| **HotpotQA** <https://arxiv.org/abs/1809.09600> | 多跳 QA | **113k** Wikipedia QA | 答案 + **sentence-level supporting facts** 监督 | 提供 supporting facts 使"explainable predictions"成为可能 | 给定金标支撑句 ⇒ 与"开放网络下自行找证据"差距大；作为**证据定位**子任务评测仍有价值 |

---

## 4. 评测方法与已知偏差（LLM-as-judge 的坑）

1. **顺序（position）偏差 —— 可被利用到荒谬程度。** <https://arxiv.org/abs/2305.17926>（`[实测]`）："the quality ranking of candidate responses can be easily hacked by simply altering their order of appearance"，具体到"**Vicuna-13B could beat ChatGPT on 66 over 80 tested queries with ChatGPT as an evaluator**"。缓解：Multiple Evidence Calibration（先产证据再打分）、**Balanced Position Calibration**（多顺序聚合）、Human-in-the-Loop Calibration（用"balanced position diversity entropy"判断哪题需要人）。
2. **verbosity / self-enhancement 偏差**：MT-Bench 原文自认（`[实测/主张]`）。⇒ 若 judge 与被评模型同族（如 Gemini 判 Gemini，见 DRB 的参考报告来源），self-enhancement 风险必须显式声明。
3. **"判官批准一切"是默认失效模式**：Anthropic Cookbook 原文 "**The default failure mode is a grader that approves everything.**" 对策是 rubric 必须**迫使产出证据**（"confirm it states a \$/kW figure"），而不是"确认提到了 X"。
4. **作者自己的 rubric ≠ 客观标准**：DRB 参考报告来自 Gemini-2.5-Pro DR；ResearchRubrics 由专家团队撰写（其自身也有复杂度框架）。两家都主动在 limitation 里承认了这一点——这是好实践，但也提示**跨基准分数不可直接比较**。
5. **判分对象可能漏掉"问题分解"这一层**：CMA 的 Kings Canyon 反例是**最强的证据**——20 个事实全被核验，但"公园列表"本身来自模型记忆，于是核验全对、结论仍错。**⇒ 评测必须至少有一层针对"问题/框架本身的正确性"，而不只是"给定框架下的执行正确性"。**
6. **过程评测 vs `[主张]` 结尾评测**：Anthropic 建议对改状态的 agent 做 **end-state evaluation**，并"break evaluation into discrete checkpoints where specific state changes should have occurred"；同时承认 "we usually can't just check if agents followed the 'correct' steps"。⇒ **对 Ariadne：既要有终态（框架/图谱是否成立）评测，也要有阶段级 checkpoint 断言。**
7. **人工评测不可自动化替代**：Anthropic 的人是靠人发现了"SEO 内容农场压过学术 PDF"；DRB 的人评成本是每份报告 30–60 分钟。⇒ 人评应集中投在**尺度校准**与**发现新型失效**上，而不是逐条打分。

---

## 5. 「研究计划质量」怎么评

本轮取到的一手材料对这个问题给出了**四种互补的抓手**：

1. **复杂度分轴（用于选任务，不用于打分）** —— ResearchRubrics 的三轴 `[主张]`：**conceptual breadth**（概念跨度）、**logical nesting**（逻辑嵌套深度）、**exploration**（探索性）。用途：确保评测集在这些轴上分布合理，而不是只在"宽而浅"上刷分。
2. **计划/报告的四维质量** —— DRB 的 RACE `[实测]`：**Comprehensiveness**（是否覆盖全部 requested aspects）、**Insight/Depth**、**Instruction-Following/Relevance**、**Readability**。关键方法学：**不做绝对打分，而是与一份高质量参考报告逐 criterion 相对打分**；理由是"scoring reports in isolation often yields insufficiently discriminative results; **models tend to assign uniformly high scores**, thereby masking genuine quality variations"。**动态权重**（同一维度在不同任务上权重不同）也是为对抗"一律高分"。
3. **覆盖率与冗余的工程化度量** —— Anthropic `[主张]`：把 effort 与复杂度挂钩（1 agent/3-10 calls ↔ 2-4 subagents/10-15 calls ↔ >10 subagents），并明确指出拆解不当的两种病症：**"agents duplicate work, leave gaps"**。⇒ "冗余度"在这个框架里被表达为**重复的子任务/重复检索**；"覆盖率"被表达为**子任务是否覆盖了 requested aspects**。CMA 的 notebook 进一步把它做成可计量的东西：N 个 fact × 每个都必须有权威来源核验，并统计**有效引用数**（E.Cit.）与**引用准确率**（C.Acc.）。
4. **计划本身的正确性（最容易漏的一层）** —— CMA 的 Kings Canyon 反例 `[实测/反例]`：**"The facts were audited; the question decomposition wasn't."** 因此"研究计划质量"至少要有：分解是否基于证据（而非模型记忆）、分解的粒度是否落在最优区间（"**brief granularity has an optimum**"，更细分反而涨钱）、以及**前提（premise）是否被单独核验**。

**建议的 Ariadne 计划质量指标（由上四条映射而来，供后续落地）**：
- **覆盖**：请求的每个方面是否有对应阶段产物（rubric 逐条依从，对标 ResearchRubrics）。
- **深度**：每个方面的最低证据门槛（≥N 个独立来源 / 引用支持率）。
- **冗余**：重复子任务比例、重复检索比例（对标 Anthropic 的 "duplicate work"）。
- **粒度**：任务分解数与成本/质量曲线的拐点（对标 CMA 的 granularity optimum）。
- **前提**：计划所依赖的事实性前提是否**独立核验**（对标 CMA 的 Kings Canyon）。
- **可审计**：每条 rubric 判定必须引用到具体证据位置（对标 CMA 的"强制产证"原则）。

---

## 6. 跨来源汇总：对 Ariadne 的 12 条最高优先级动作

1. **显式区分"checkpoint 语义"与"store 语义"**（§2.4）：阶段中间态可恢复/可丢弃；领域知识长期真源。当前若混表，先拆。
2. **落地 pending-writes 等价物**（§2.4）：细粒度记录"哪些子步骤已完成"，重跑不重做（§2.4 原文：resume 时 "you don't re-run the successful nodes"）。
3. **把"重试只在一层、带 jitter、有上限、可重试分类"写成硬规范**（§2.7）：AWS 的 243x 与 Temporal 的默认值是可引用的依据。
4. **幂等键落在领域对象上**（§2.7）：`(stage, 对象 id, 内容哈希)` 去重，保证重跑不产生重复行。
5. **阶段产出加 token 预算 + 蒸馏摘要**（§2.1.3）：对标子 agent 回传 1,000–2,000 tokens 的量级。
6. **KV-cache 纪律**（§2.3）：system 段纯静态、顺序固定、无时间戳；状态只追加在尾部；JSON 序列化确定性。
7. **终止/预算是一等公民**（§2.1.5、§2.6）：会话级 `budget` + 到顶**暂停**而非失败；每阶段有最大轮次/工具调用数。
8. **新增 schema 字段一律可选，旧数据必须仍能通过校验**（§2.4，LangGraph 兼容性规则）：把 Ariadne 既有的"只拒写了但写错"从经验升格为 ADR 硬约束。
9. **硬结构约束只锁骨架字段，语义字段走软校验**（§2.8）：避免硬约束与"没写要放行"冲突；同时处理 refusal 通道。
10. **错误信息写成可操作的修正指引**（§2.1.4、§2.8），并让失败留在上下文（§2.3）——但按 compaction 规则清理过期的原始 tool result。
11. **建 rubric grader（独立上下文）+ claim 级引用核验**（§2.1.5、§2.9）：默认失效模式是"全部通过"，必须强制产证；至少三态计引用（无/有/支持）。
12. **评测包含"计划层"**（§5）：事实全对而框架错是最贵的失败（CMA 反例），因此 s1 拆解质量必须独立于 s2–s5 执行质量被单独评测。

---

## 7. 未验证 / 缺口清单（诚实交代）

1. **Anthropic research 系统的开源 prompt**：博文称在 Cookbook 中，但本轮在 `anthropics/claude-cookbooks` 未定位到（该仓库现以 Managed Agents notebook 为主）。**未验证是否仍公开**。
2. **AG2 与 Microsoft AutoGen 的具体差异清单**：`docs.ag2.ai` 我探测的 orchestration/teams 路径全部 404；仅确认仓库自述 "AG2 (formerly AutoGen)"、创建于 2024-11-11、4,984 stars。**具体行为差异未验证。**
3. **JSONFormer** 摘要未取到（arXiv 页面结构变化，`blockquote.abstract` 未命中）；因此约束解码一节的结论只建立在 OpenAI / Outlines / Guidance / XGrammar 之上。**未验证**。
4. **"约束解码损害推理能力"** 未取得任何一手来源；本报告**不对该命题表态**。
5. **LangGraph durability 的默认档位**：文档该页未明确写出默认值。**未验证。**
6. **Deep Agents 的 fault-tolerance / human-in-the-loop 页面已下载但本轮未逐句核对**，仅使用了 overview / subagents / context-engineering 三页，以及 README 中转述的 notebook 主题。相应细节点到为止。
7. **CrewAI 的"replay retaining context"** 是文档中关于 CLI 的一句描述，我未取得其实现细节（是否持久化到磁盘、粒度如何）。**实现层面未验证。**
8. **MetaGPT 的"more coherent solutions"** 无具体数字，仅为论文自述结论。
9. **本机 `web_search` 不可用**（DEEPSEEK_API_KEY 缺失），论文定位改走 OpenAlex / arXiv API；若某篇关键工作在 OpenAlex 中索引延迟，可能被漏掉。

---

## 8. 参考来源一览

**Anthropic**
- How we built our multi-agent research system — <https://www.anthropic.com/engineering/multi-agent-research-system>
- Building effective agents — <https://www.anthropic.com/engineering/building-effective-agents>
- Effective context engineering for AI agents — <https://www.anthropic.com/engineering/effective-context-engineering-for-ai-agents>
- Writing effective tools for agents — <https://www.anthropic.com/engineering/writing-tools-for-agents>
- Claude Cookbook, Managed Agents — <https://github.com/anthropics/claude-cookbooks/blob/main/managed_agents/README.md>
  - `CMA_plan_big_execute_small.ipynb`、`CMA_verify_with_outcome_grader.ipynb`、`CMA_gate_human_in_the_loop.ipynb`、`CMA_cap_session_spend.ipynb`、`CMA_operate_in_production.ipynb`、`CMA_prompt_versioning_and_rollback.ipynb`

**Cognition / Manus**
- Don't Build Multi-Agents — <https://cognition.ai/blog/dont-build-multi-agents>
- Context Engineering for AI Agents: Lessons from Building Manus — <https://manus.im/blog/Context-Engineering-for-AI-Agents-Lessons-from-Building-Manus>

**LangChain / LangGraph / OpenAI**
- Persistence — <https://docs.langchain.com/oss/python/langgraph/persistence.md>
- Checkpointers — <https://docs.langchain.com/oss/python/langgraph/checkpointers.md>
- Interrupts — <https://docs.langchain.com/oss/python/langgraph/interrupts.md>
- Backward compatibility — <https://docs.langchain.com/oss/python/langgraph/backward-compatibility.md>
- Deep Agents: Context engineering — <https://docs.langchain.com/oss/python/deepagents/context-engineering.md>
- Deep Agents: Subagents — <https://docs.langchain.com/oss/python/deepagents/subagents.md>
- LangChain multi-agent overview — <https://docs.langchain.com/oss/python/langchain/multi-agent/index.md>
- OpenAI Agents SDK: Agent orchestration — <https://openai.github.io/openai-agents-python/multi_agent/>
- OpenAI Agents SDK: Handoffs — <https://openai.github.io/openai-agents-python/handoffs/>
- openai/swarm README（已废弃）— <https://github.com/openai/swarm>

**其他框架**
- AutoGen teams — <https://microsoft.github.io/autogen/stable/user-guide/agentchat-user-guide/tutorial/teams.html>
- AutoGen Swarm — <https://microsoft.github.io/autogen/stable/user-guide/agentchat-user-guide/swarm.html>
- AG2 — <https://docs.ag2.ai/latest/> ｜ repo <https://github.com/ag2ai/ag2>
- CrewAI Crews — <https://docs.crewai.com/concepts/crews> ｜ Flows — <https://docs.crewai.com/concepts/flows>
- MetaGPT — <https://arxiv.org/abs/2308.00352>

**可靠性与结构化输出**
- Temporal Retry Policy — <https://docs.temporal.io/encyclopedia/retry-policies>
- Temporal Event History — <https://docs.temporal.io/workflow-execution/event>
- Temporal Continue-As-New — <https://docs.temporal.io/workflow-execution/continue-as-new>
- AWS: Timeouts, retries, and backoff with jitter — <https://aws.amazon.com/builders-library/timeouts-retries-and-backoff-with-jitter/>
- OpenAI Structured Outputs cookbook — <https://cookbook.openai.com/examples/structured_outputs_intro>
- Outlines — <https://github.com/dottxt-ai/outlines>
- Guidance — <https://github.com/guidance-ai/guidance>
- XGrammar — <https://github.com/mlc-ai/xgrammar> ｜ <https://arxiv.org/abs/2411.15100>
- Instructor — <https://github.com/jxnl/instructor>

**评测 / 幻觉与引用**
- DeepResearch Bench — <https://arxiv.org/abs/2506.11763>
- ResearchRubrics — <https://arxiv.org/abs/2511.07685>
- BrowseComp — <https://arxiv.org/abs/2504.12516>
- GAIA — <https://arxiv.org/abs/2311.12983>
- HLE — <https://arxiv.org/abs/2501.14249>
- FActScore — <https://arxiv.org/abs/2305.14251>
- ALCE — <https://arxiv.org/abs/2305.14627>
- AttrScore — <https://arxiv.org/abs/2305.06311>
- Self-Consistency — <https://arxiv.org/abs/2203.11171>
- MT-Bench / Judging LLM-as-a-Judge — <https://arxiv.org/abs/2306.05685>
- Large Language Models are not Fair Evaluators — <https://arxiv.org/abs/2305.17926>
- HotpotQA — <https://arxiv.org/abs/1809.09600>
