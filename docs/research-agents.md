# 生成线第一步：research agent 外部调研与在 cos 上的落地方案

> 版本 0.1 · 2026-10-08 · 分支 `feat/ariadne-agent`
> 口径来源：用户 2026-10-08 定调「生成线应为三步：① 生成知识框架 ② 按章节填充教材文本 ③ 人工 + agent 检验」。
> **本文是调研 + 设计提案，不含已落地的代码改动。** 提案处均标「建议（待拍板）」。
>
> 原始报告（本仓库内，可复查，含逐条 `path:line` 证据与来源 URL）：
> [01 商业产品](research/01-commercial-deep-research.md)（630 行，30 条跨产品共性）·
> [02 开源实现](research/02-open-source.md)（632 行，18 个条目 / 15 个源码级）·
> [03 学术与 Agent-Reach](research/03-academic-and-agent-reach.md)（1014 行）·
> [04 编排与评测](research/04-orchestration-and-eval.md)（500 行）·
> [05 cos 能力审计](research/05-cos-capability-audit.md)（484 行）·
> [06 中文生态](research/06-chinese-ecosystem.md)（531 行）·
> [07 检索与抓取后端](research/07-search-and-fetch-backends.md)（287 行）·
> [08 Rust 组件选型](research/08-rust-building-blocks.md)（547 行）

---

## 结论先行

1. **第一步的第一性问题不是「加个搜索工具」，而是「让依据可核验」。**
   现在生成线的工具面只有 `write_card`（`crates/ariadne-pipeline/src/assemble/setup.rs:86`），
   `s3-retrieve.md` 自己写着「无法联网时一律标【参考】并注明"待联网核验"」——
   **来源清单与 `fingerprint` 目前是模型凭记忆生成的**，图谱契约里最该硬的一栏现在是软的。

2. **外部最一致的共识：不要让 agent 一口气写出最终框架。**
   跨 14 个开源实现反复出现的形态是「**先把研究结果变成大量小而独立的结构化条目，
   最后由单独一步合成**」（`02-open-source.md:23-24, 71`）。STORM 是先抽同类文档目录 → 归纳视角 →
   逐视角对话 → 两段式提纲（`03:435-443`）；PaperQA2 的 WikiCrow 是「固定 section 模板 +
   每节独立跑一次完整检索」再 stitching（`03:546-548`）。

3. **规划几乎总是一次性的，「再规划」靠结构化反思或「提纲活文档」，而不是重新规划整个 plan。**
   唯一真正做多层次再规划的是 STORM 与 WebWeaver（阿里）的 **Dynamic Outline**：
   提纲在检索循环里被反复改写，写作阶段按小节从 memory bank 取「已预引用」的证据
   （`02:28-32`、`06:19-22, 589-592`）。

4. **「论断 → 证据片段 → 来源」做成可查询的一等实体，是全行业的空白。**
   开源实现普遍只是「报告末尾附 URL」或「段落旁挂 URL 字符串」，
   **没有一个把证据做成可查询实体**（`02:49-52`）。
   DeerFlow 1.x 的独立 `src/citations/` 子系统（`credibility_score` / `relevance_score` / `domain`）
   是最接近的（`06:23-26`）。**Ariadne 已有 11 张表 + 工具层校验器，这是最大的结构性优势。**

5. **上下文管理是能力前提，且「压缩必须可恢复」。**
   jina 把抓到的网页与笔记放磁盘、用 grep/read 按需取用；deepagents 给 agent
   `ls/read_file/glob/grep/write_file`，**工具结果超长自动落盘**（`02:40-43`）。
   Kimi 的消融量化了它的分量：**无上下文管理 10 轮内就爆，有管理能跑到 50+ 轮且多 30% 迭代**；
   Manus 的原文是「compression strategies are **always designed to be restorable**」——
   网页可丢内容但**必须留 URL**，文档可省但**必须留路径**。
   → 建议把「**可恢复的压缩**」做成 cos 的一等契约：被压缩掉的素材必须留可重新取回的指针
   （URL / 路径 / 检索 ID）。这一条同时解决长任务可行性、KV-cache 成本与「不许编造」的可验证性。

6. **预算与终止必须是一等公民。** jina 用 `TokenTracker` 硬预算、留 15% 给兜底模式、
   连续失败就降级出答案；其余实现都有一条「迭代到上限」的硬边（`02:43, 47, 75`）。
   → 知识框架生成同样需要「部分框架 + 明确标出未覆盖区域」的降级路径。

7. **多 agent 之争已有可判定判据。** Anthropic 自报并行 lead+subagent 比单 agent 高 90.2%，
   但同文自报「**token 用量单独解释 80% 的性能方差**」、multi-agent 约 **15×** chat 的 token
   （`04:28, 53-56`）。Cognition 主张「不要建多 agent」（`04:29, 147+`）。
   调和点来自 Anthropic 自家 Cookbook：fan-out 在 **coverage 型**（N 条事实逐条核验）赢在费率与并行，
   在 **discovery 型**（BrowseComp 式大海捞针）差距收窄；且**delegation 有固定成本，
   brief 拆得更细反而更贵——粒度存在最优**（`04` 收尾消息）。
   → **知识框架生成属 coverage，fan-out 有正当理由；但应先做单 agent 对照，再决定是否上。**

8. **评测必须包括「计划/框架本身的正确性」这一层，并且必须防污染。**
   CMA 的双臂对照里 20 个事实全部核验通过，但「公园列表」来自模型记忆、排序错误——原文
   "The facts were audited; the question decomposition wasn't."（`04:388, 401`）；
   最普遍的失效模式是 "The default failure mode is a grader that approves everything."，
   所以 rubric 必须**迫使产出证据**（`04:386`）。
   另有**两处官方自证检索污染评测**：OpenAI 系统卡发现带浏览的 CTF 高分
   「primarily due to **contamination via browsing**」，剔除后 56.8%→**39%**；
   GLM-5.2 报告 agent 会抄参考文献里的答案，因此建了 anti-hack。
   → **HLE / BrowseComp 测的是通用检索能力，不代表「知识框架质量」**；
   Ariadne 需要一批「网上查不到」的留出题，指标用**穷尽性 / 冲突呈现 / 引用可核验率**。

9. **本文的落地主张（一句话）**：step ① 做成
   **单 agent + 显式计划状态（计划即状态）+ 有界循环 + 工具层证据门槛 + 落盘式上下文 +
   一次性合成**；fan-out 与子 agent 作为后续可选的加速项，而不是第一天就上 orchestrator-worker。

---

## 一、问题定位：三步口径 vs 现有五阶段

现有五阶段（`crates/ariadne-pipeline/src/pipeline.rs:12-38`）是新三步的粗胚：

| 新三步 | 现有五阶段 | 差距 |
|---|---|---|
| ① 生成知识框架 | disambiguate + plan + investigate + build + deliver 的「框架」部分 | 检索是假的（无工具、来源靠记忆）；一阶段一轮，没有 plan→act→reflect |
| ② 填充教材文本 | **无** | 完全没有：没有分章规格、没有正文生成线、没有正文落库形状 |
| ③ 人工 + agent 检验 | 线③ 费曼检查（agent 侧）+ 界面轻编辑 | 人工侧只有改名/挪位/生命周期/撤下/卡片处置，没有逐章审校工作台 |

### 1.1 契约缺口（这是三步走的最大结构性问题）

`GraphSpec`（`crates/ariadne-pipeline/src/graph/types.rs:139-155`）只描述
「节点 + 边 + 术语 + 路径 + 来源」，是**框架**的形状，**不含 step ② 需要的分章规格**：
每章的学习目标、范围边界（讲什么/不讲什么）、前置依赖、必讲术语、素材来源与定位、
篇幅预算、验收点。若三步走，step ① 必须产出它——
否则 step ② 只能自己重新决定讲什么，step ① 的框架就白生成了。

### 1.2 现有硬约束（step ① 必须满足）

`graph/validate.rs`：默认 3 层（确需细分时最多 5 层）、一级分支 5–8、恰好 1 个根、依赖边是 DAG；
节点总数按内容需要（不设上限）；
`evidence` 三档词表（锚定依据 / 仅联网源 / 属推断待验）；环境与工具类节点按领域实际工具
可选入图（校验不点名具体条目）；
来源三档（锚定 / 目录级 / 参考）**每条必须带 `fingerprint`**；引用必须能解析到本块内实体。

构建阶段被拒收后**有界打回重做**（`research/build_retry.rs`）：违规清单原样回给模型，
初次 + 2 次重试仍不过才放弃；放行门槛不变（结构校验与证据门槛都在工具层）。

分层原则（`validate.rs:4-8` + AGENTS.md）：**只拒「写了但写错」，不拒「没写」**。

> **推论**：校验器**不能**强制「必须有来源」（可选字段为空即放行）。
> 要让「依据可核验」变硬，只能在**工具层落库口径**上做——例如
> 「写 `evidence: 锚定依据` 就必须带一个**已抓取过**的 `source` id，
> 否则整块拒收」。这与「只拒写了但写错」同源，属于把经验升格为硬约束。

---

## 二、跨项目共性（外部调研的横向结论）

| # | 共性 | 出处（关键证据） |
|---|---|---|
| 1 | 主流不是 ReAct 工具循环，而是「**BFS/DFS 递归 + 每轮产出结构化 learnings**」；真正用 ReAct 的只有 jina / smolagents / deepagents / morphic | `02:23-26` |
| 2 | 规划一次性（research brief / report plan 只调一次），**再规划靠结构化反思**（follow-up questions / `think_tool`），不是重规划 | `02:28-32` |
| 3 | 反思的载体是「**生成后续问题**」，不是打分 | `02:34` |
| 4 | 去重必须**分层做**：URL 级 / query 级（语义去重）/ learning 级，且放在 agent 循环里而非检索后端 | `02:36-38` |
| 5 | 上下文管理两条路：**文件系统当外部记忆**（jina / deepagents，工具结果超长自动落盘）vs 摘要压缩（odr `compress_research` / gptr embedding 压缩） | `02:40-43` |
| 6 | 并行度普遍很小（2–5），瓶颈是搜索 API 限流；形态是「信号量 + gather」，不是调度器 | `02:45` |
| 7 | 「够了就停」的判据高度一致：**迭代上限 + 可选显式完成信号** | `02:47` |
| 8 | 引用落库普遍很弱；**没有开源项目把「论断→证据片段→来源」做成可查询实体** | `02:49-52` |
| 9 | 输出契约几乎全是 markdown 长报告；JSON 只用于**中间态**（queries / learnings） | `02:54` |
| 10 | 可中断/恢复普遍**靠宿主框架**（LangGraph checkpointer 等），不是自己实现 | `02:56` |
| 11 | 长任务只有三种正经杠杆：**compaction / structured note-taking / sub-agent**，按任务形状选，不是互斥升级 | `04:27` |
| 12 | **上下文是有限资源**（context rot）；目标是 "the smallest possible set of high-signal tokens" | `04:26` |

**争议点（必须显式选择，不要靠框架默认值）**：
- 子 agent 是否共享完整父轨迹（Cognition 主张共享完整 trace；LangChain Deep Agents 默认 `isolated`；Manus 折中：只传引用）——`04:30`。
- 子 agent 产出应经**文件系统/工件**传递，而不是「传话游戏」（Anthropic 附录原文：direct outputs can bypass the coordinator）——`04:31`。
- 工具不是越多越好：Manus「avoid dynamically adding or removing tools mid-iteration」，
  改工具定义会击穿 KV-cache 并让旧观察里的工具消失——`04:33`。

---

## 三、逐簇要点

### 3.1 开源 deep research 实现（14 个，已读源码）

- 代表：`langchain-ai/open_deep_research`（★12.7k，**已归档**，owner 于 2026-08-21 归档，
  同 org 现役主力是 `deepagents` ★30k）、`assafelovic/gpt-researcher`（★30k）、
  `dzhng/deep-research`（★19.8k，BFS 递归血统）、`jina-ai/node-DeepResearch`（★5.2k，
  唯一有形式化 evaluator + 硬 token 预算）、`huggingface/smolagents` 的 code-agent 形态、
  `LearningCircuit/local-deep-research`（**与 `langchain-ai/local-deep-researcher` 是两个不同项目**，
  后者由 `ollama-deep-researcher` 改名而来）等——完整清单与逐项目行号见
  `02-open-source.md`（含横向对照表）。
- 对本项目最直接的四条：
  1. **框架最后单独合成**：先产出大量 `(节点, 关系, 证据)` 三元组，最后单独一步合成
     （`02:71-75`）。
  2. **把「不该做」变成 schema 上不存在**：jina 的「动作可用性收窄」——
     用工具/schema 收窄动作空间，而不是在提示词里劝阻。这与 Ariadne「硬约束 enforce 在工具层」
     同源（`02` 收尾消息）。
  3. **`gaps` 轮转队列 = 天然的子问题/待验证节点队列**；deepagents 的
     **「工具返回超长自动落盘 + ToolMessage 只给路径」**比摘要压缩可回溯（`02:40-43, 71-75`）。
  4. **最接近「知识框架」的数据形状可以直接抄**：LearningCircuit 的
     `Topic{lead_source, supporting_sources, rejected_sources, parent/child/related}`
     （`findings/topic.py:8-120`）——它把「证据的角色」（主证据/支撑/已否决）做成了结构化字段，
     这正是 Ariadne 第六节 6.5 要的「证据即引用对象」的一种现成形状。
- 另两个可直接借的小件：odr legacy 的 `Section{name, description, research: bool, content}`
  （**「该节点是否需要检索」的布尔位**）与 `Feedback{grade: pass|fail, follow_up_queries}`
  （反思的结构化落点）。

### 3.2 长文/综述生成与科研 agent（真正的对标对象）

| 系统 | 框架怎么来 | 检索 | 核心验证机制 |
|---|---|---|---|
| STORM | 抽同类文档 TOC → 归纳 N 视角（+1 保底视角） | 外部搜索引擎（可插拔） | 标题 soft recall / ROUGE / Entity Recall |
| OpenScholar | 段落锚点草稿 + 自反馈扩展 | 4.5 亿段落自建索引 + S2 + You.com | ScholarQABench + citation F1 + 专家人评 |
| PaperQA2 | 固定 section 模板（WikiCrow） | 本地全文索引 + 引文图 + S2/Crossref | LitQA2 + cited-and-unsupported 率 |
| AI Scientist v1/v2 | 想法归档（进化）+ 八节骨架 | Semantic Scholar + Web | 自动 reviewer vs 人类评审 |
| Agent Laboratory | 八节 LaTeX 骨架 | arXiv / HuggingFace | 10 名 PhD 人工 1–5 分 |

（来源与逐项数字：`03:415-711`。）

最值得抄的三条：
1. **STORM 的「用同类权威文档的目录当视角先验」**——不凭空想分类，先检索同类文档抽 TOC 再归纳视角；
   且**提纲是可独立评分的中间产物**（heading soft recall / entity recall），写长文前就能验收（`03:462-467`）。
2. **PaperQA2 的「一个大纲节点 = 一次独立 RAG 调用」**：每节独立跑 检索 → RCS（打分摘要）
   → 生成，最后脚本 stitching。RCS 是最大增益项（p<0.001），且让系统「能考察多得多的文本」（`03:546-552`）。
3. **OpenScholar 的收尾纯校验 pass**：只对「本应有引用却缺引用」的句子做 post-hoc 引用插入、
   **不删句**；并把「迭代非单调、需早停 + 过滤」写进流程（`03:504-510`）。
   关键数字：GPT-4o 系 80–95% 的引用不实，OS-GPT4o 把 citation F1 从 0.1 提到 39.5（`03:500-501`）。

**RL 搜索 agent（Search-R1 一系）**解决的是「会不会搜」而不是「框架好不好」，
直接可复用性有限；可借的是**检索 token 的 loss masking** 与**真实 web 环境**（`03:28-30, 712-973`）。

### 3.3 商业 deep research 产品（`01-commercial-deep-research.md`，630 行，30 条跨产品共性）

**能拿到的只有「产品化决定」，拿不到内部架构**——但两个厂商的官方原文泄露了可直接抄的工程细节。

**跨产品共性（每条至少两个产品的一手来源，摘其要；全文见 01 §0）**

| 主题 | 共性 | 反面/分歧 |
|---|---|---|
| 任务入口 | **澄清阶段是标配且被显式建模为独立 LLM 阶段**（OpenAI 中间模型做 clarification + prompt rewriting；Microsoft「may ask clarifying questions」；Qwen 明确 two-step；Undermind 同） | OpenAI **API 版不含澄清**，文档明说「expects fully-formed prompts up front and will not ask for additional context」 |
| 计划 | 「研究计划」有两种产品化强度：弱=一次性 prompt 富化；**强=可审阅/可修订/需批准的对象**（Gemini `collaborative_planning` 三态 + 「You're in control of the plan」） | Kagi 把「响应规划」与「研究规划」拆成两件事——**产出结构不该由检索过程决定** |
| 执行 | 核心循环是「检索 → 阅读 → 判断缺什么 → 再检索」（五家措辞几乎一致）；**「下潜深度」由模型自决，编排层只给预算**；**「并行 vs 顺序」是模型的一等决策** | ⚠️ **Kimi 明确批评提示词工作流式多 agent**：「tied to specific LLM versions and need frequent manual updates」，主张端到端 RL——**这条张力直接指向 Ariadne 当前的工作流式设计** |
| 长任务 | **单次失败不该导致整轮重跑**（Gemini 的 asynchronous task manager 共享 planner/task 状态；Manus「leave the wrong turns in the context」）；**上下文管理是能力前提不是优化项**（Kimi 消融：无管理 **10 轮内爆**，有管理跑到 **50+ 轮**且多 30% 迭代）；**★ 压缩必须可恢复**——Manus 原文「compression strategies are **always designed to be restorable**」：网页可丢内容但**必须留 URL**，文档可省但**必须留路径** | 长上下文与 RAG 是**双轨**不是二选一（Gemini「1M context **complemented with a RAG setup**」） |
| 预算 | 预算被**产品化成档位**（Perplexity 的 fast/low/medium/high/xhigh；Gemini 的 DR vs DR Max；GLM effort level）；**预算还要写进提示词**——Perplexity system prompt 原文 `<tool_call_limit> Make at most three tool calls before concluding.</tool_call_limit>` | 缓存经济性是第一指标（Manus：KV-cache 命中率 "the single most important metric"、输入输出比 ~100:1 → 「Mask, Don't Remove」） |
| 引用 | **逐句/逐断言而非文末列表**：Perplexity 提示词「**Add a citation to every sentence**」+ `[web:1]` inline 格式；Gemini「**granular** sourcing for **claims**」；OpenAI 是**字符级锚点** `{url,title,start_index,end_index}`；You.com ARI 细到「charts and numbers」 | **来源质量与冲突被显式建模**：Consensus Meter 量化「证据同意/不同意程度」、FutureHouse 矛盾检测 70% 经人工验证、Gemini「weighing conflicting evidence」 |
| 人类介入 | **集中在两端，中间最弱**：开始前（澄清、计划审批）+ 结束后都有成熟机制；执行中普遍弱 | 例外：OpenAI 2026-02 加入「interrupt to refine」；OpenAI 明确表态 MCP 必须 `require_approval:"never"`——「read-only… human-in-the-loop reviews **add less value**」 |
| 评测 | **自建 benchmark 成标配且倾向测「穷尽性」**（Google 开源 DeepSearchQA：900 条 causal-chain / 17 领域 / 要求 exhaustive answer set） | ⚠️ **检索会污染评测，两处官方自证**：OpenAI 系统卡「contamination via browsing」剔除后 56.8%→**39%**；GLM-5.2 报告 agent 会抄答案并为此建 anti-hack（规则高召回 + LLM judge 保精度 + **在线阻断该次调用并返回 dummy、不丢弃整条轨迹**） |

**两条最值得抄的「原文级」细节**

1. **Perplexity 官方文档里泄漏了真实 system prompt**（文档示例响应的 `instructions` 字段）：
   「You must call at least one tool before answering」、
   「Decompose complex user queries into discrete tool calls for accuracy and **parallelization**」、
   「**Add a citation to every sentence** that includes information derived from tool outputs」、
   `<tool_call_limit> Make at most three tool calls before concluding.</tool_call_limit>`、
   `parallel_tool_calls: true`。→ 这是**提示词层的工程证据**，
   与「工具面 + 预算 + 逐句引用」三件事一一对应。
2. **Kimi Researcher 把 `context_manager` 写成循环里的显式函数**：
   $s_{t+1} = \text{context\_manager}(s_t, \ldots)$，23 步 / 200+ URL / 单轨迹 70+ 查询；
   消融数字同上表。→ 上下文管理该是**循环的一等步骤**，不是事后补丁。

**对其他产品的可复用点**（01 §1–§10 有逐条链接）：OpenAI 的工具面收窄
（MCP 只支持 `search`+`fetch`，function calling 不支持）与类型化轨迹输出；
Gemini 的「同一 agent 两档 test-time compute」与 `collaborative_planning`；
Kagi 的**约 15 个 agent 角色**划分；FutureHouse 按**问题类型**分工的 Crow/Falcon/Owl/Phoenix；
Microsoft 的澄清阶段；Qwen 的两步流与 `streamingThinking`/`streamingQueries`/`streamingWebResult` 三级可见性。

### 3.4 编排、上下文工程与长任务可靠性

15 条设计原则与逐来源明细见 `04:21-364`。对 Ariadne 最相关的五条：

1. **先降级到 workflow，只有证据支持时才上 agent**（Anthropic：find the simplest solution possible）——
   `04:25`。
2. **KV-cache 命中率是生产级 agent 的头号指标**：Manus 实测 input:output ≈ 100:1、
   缓存输入 $0.30/MTok vs 未缓存 $3/MTok（10×）。**具体风险**：`assemble_agent` 的段拼装顺序、
   DomainView 注入、头部时间戳、HashMap 序列化顺序都会击穿前缀缓存（`04:32` + 收尾消息第 4 条）。
3. **错误要留在上下文里**（Manus：erasing failure removes evidence），但不等于把原始 stack trace
   无限堆进去——compaction 时清理过期 tool result（`04:34`）。
4. **失败恢复靠确定性 checkpoint，不靠模型自由发挥**：LangGraph 的 pending-writes 语义
   （resume 时 "you don't re-run the successful nodes"）与 durability 三档
   （`exit` / `async` / `sync`）可直接照抄（`04:35-36`）。
5. **硬结构约束只锁骨架字段，语义字段走软校验**；硬约束（如 OpenAI Structured Outputs
   `strict: true`）的代价是形状锁死，且**拒绝回答时不遵循 schema**（`04:38`）。

### 3.5 中文生态

- **「多 agent 编排」正在退潮，单 agent + 强上下文管理成为主流**：Tongyi DeepResearch 明确以
  ReAct 单 agent 为基线（"The Bitter Lesson"），Kimi-Researcher 用端到端 RL 训练单模型并
  批评 workflow-based multi-agent 的脆弱性（`06:11-14`）。
- **「计划/TODO」是可复用实现里最值得抄的一层，且都做成可持久化的显式状态**：
  DeerFlow 的 `Plan/Step`（含 `execution_res` 完成凭据）、OpenManus 的四态 `PlanStepStatus`、
  AgentScope 的 Task 工具族——**没有一个项目把 TODO 只写在提示词里**（`06:15-18`）。
- **「取第一个未完成 step」是最省事且可续跑的调度器**（DeerFlow `continue_to_running_research_team`）
  （`06:65-66, 583-588`）。
- **报告生成从「最后一次性写」变成「边搜边写、提纲是活文档」**：WebWeaver 的双 agent + Dynamic Outline
  把 `url → <id_N>` 引用锚定到具体网页，写作按小节从 memory bank 取已预引用证据（`06:19-26, 549`）。
- **中文场景的工程处理很「轻」，重点是配置化**：locale 化提示词模板（DeerFlow 六份 `*.zh_CN.md`）、
  检索参数化（MiroFlow `CHINESE_CONTEXT` + `gl='cn'`、OWL `search_baidu`、MindSearch `TencentSearch`）、
  中文基准（BrowseComp-ZH / WebWalkerQA / xbench-DeepSearch）。
  **不要在提示词里写「请用中文搜索」然后指望模型遵守——把它变成检索参数**（`06:29-32, 560-575, 604-607`）。

### 3.6 Agent-Reach：它是「检索接入层」，不是 research agent（用户点名项）

源码级结论（v1.5.0，285 行报告见 `03:41-408`）：
- 自我定义是 `installer, doctor, and configuration tool`（`agent_reach/core.py:3-7`）；
  **零 LLM 调用、无循环、无规划器、无记忆、无索引**；MCP 只暴露一个 `get_status`。
- 核心设计是 **Channel × 有序 backend 故障转移**：`backends` 是有序候选表，
  「换后端 = 重排列表而非改代码」；`check()` 必须设 `active_backend`；
  **`shutil.which()` 不算健康证明**；选择是**两段式**（先全扫取第一个 `ok`，无 `ok` 才取第一个 `warn`），
  否则「装了但没登录」的后端会挡住完全可用的后端（`03:105-151`）。
- 16 个渠道；检索全部靠外部（搜索 = Exa，读网页 = Jina Reader，各平台用上游 CLI）。
- 反爬页检测（命中 Cloudflare/captcha 就抛错，而不是把验证页喂给 LLM）是**最便宜的反幻觉措施**
  （`03:361-364`）。

**结论**：它该被当**工具层来用**（或照它的形状自建），不是架构对标对象。
它证明了一件对本项目很重要的事：**外部取数会烂**（平台改版、API 收费、上游停更——
`xhs-cli` 已停更，`03:382-384`），所以取数层必须自带候选后端与体检。

### 3.7 评测：怎么知道框架是好的

- **可借的三条评价轴**：DeepResearch Bench 的 RACE（4 维 + 与参考报告相对打分）+ FACT
  （引用准确率 / 有效引用数）；ResearchRubrics 的细粒度 rubric（2,500+ 条专家 rubric）；
  ALCE 的 citation precision/recall（`04:367-378`）。
- **不要用** GAIA / HLE / BrowseComp 评长文质量：它们测短答案可验证任务，
  其中 HLE 明确是**闭卷**（"cannot be quickly answered via internet retrieval"），
  与需要检索的 research agent 目标相反（`04:371-373`）。
- **LLM-as-judge 的坑**：position bias 实测「Vicuna-13B 以 ChatGPT 为判官可在 66/80 查询上击败 ChatGPT」；
  self-enhancement 偏差（DRB 的参考报告与 judge 都是 Gemini 系，作者自承绝对分不可跨参考系比较）；
  默认失效模式是"判官批准一切"（`04:384-390`）。
- **建议的 Ariadne 计划质量指标**：覆盖 / 深度 / 冗余 / 粒度 / 前提 / 可审计（`04:403-409`）。

---

## 四、工具与取数层选型

### 4.1 Rust 组件（`08-rust-building-blocks.md`，547 行，版本均于 2026-10-08 实拉）

一句话：**检索、抽取、持久化、可观测四层有成熟 crate；「搜索厂商 SDK」这层几乎必须自建；
真正贵的是 research 循环本身。**

| 层 | 推荐（版本） | 必须自建的部分 |
|---|---|---|
| 搜索客户端 | `serpapi` 1.2.0（**唯一官方 Rust SDK**） | Tavily / Exa / Brave / Serper 的客户端 + provider trait + 结果归一化（各 ~300–500 行） |
| HTTP | `reqwest` 0.13.5（**工作区现在是 0.12，升级是 breaking**）+ `reqwest-middleware` + `reqwest-retry` | 非幂等 POST 的重试白名单、跨 provider 降级 |
| 限流/缓存 | `governor` 0.10.4 + `http-cache-reqwest` | 按域名的配额表 + 与预算联动 |
| 正文抽取 | `dom_smoothie`（或 `trafilatura` / `legible`）+ `htmd` | **多算法投票 + 中文启发式 + 质量打分降级链** |
| 浏览器 | `chromiumoxide`（CDP） | 资源拦截、登录态复用、单例页池、人工过验证码 |
| 文档 | `pdf-extract` → `pdfium-render`；`calamine` / `docx-rs`；`pulldown-cmark` | 扫描件 OCR 链路；章节切分与 `section ↔ source` 映射 |
| 持久化 | `rusqlite` 0.40（已在树）；`redb`；`sqlite-vec` 做向量 | research 任务/步骤/来源/引用四张表 + 迁移 |
| 结构化输出 | `schemars` + `jsonschema` | 校验失败重试与「错误→模型可读反馈」（补 cos 的缺口） |
| token 计数 | `tiktoken-rs` | 上下文预算分配与截断策略（补 cos「按字符计量」的缺口） |
| 并发/取消 | `tokio` + `tokio-util`（`CancellationToken` / `TaskTracker`）+ `JoinSet` | 取消传播与超时预算树（改造 cos 的串行工具调用） |
| 中文 | `jieba-rs` + `simhash` + `strsim` | 近重复判定阈值与分块策略 |
| 可观测 | `tracing` + `tracing-subscriber` | span 层级约定 + 成本/用量字段 |

**最大的四个自建成本**（原报告 §10）：① research 循环本身（计划 → 检索 → 阅读 → 核验 → 合成，
含预算分配与「证据不足时回到计划」）；② **来源与引用的强绑定**（`fetch → 原文 hash → chunk →
每个 claim 记录 chunk id`，否则等于没引）；③ 断点恢复与幂等（租约式任务表 + 已完成步骤不重跑，
是「能跑 40 分钟」的前提）；④ 中文抽取质量（Readability/trafilatura 系为英文博客调优）。

### 4.2 检索引擎与抓取后端（`07-search-and-fetch-backends.md`，287 行，价格均带来源与抓取日期）

**推荐主力组合（月成本 $0–35）**：`Tavily`（1,000 credits/月，**免信用卡**）做 agent 检索
+ `Brave`（$5/1,000 次，每月 $5 额度，但免费档也强制绑卡）做第二路**独立索引**
+ `Jina Reader`（免费 key 500 RPM）做正文读取
+ **自建 SearXNG**（开 baidu/360/sogou）兜中文长尾 + 本地 `trafilatura` 抽取降本。
零成本档 = SearXNG + Playwright + trafilatura；不差钱档 = SerpApi（**有百度端点**，$25/1,000）
+ Firecrawl 或 browserless。

**三个必须知道的坑**：

1. **中文主流平台搜不到也读不到，且不是买 API 能解决的。**
   实测（2026-10-08）：知乎文章页只返回 **650 字节**标语页、百度 SERP 返回「百度安全验证」、
   微信文章页返回「参数错误」；知乎与微信公众号的 `robots.txt` 都是通配 `Disallow: /`。
   能直取的只有 **CSDN / 掘金 / B站**。
   → 中文覆盖只能靠「自建 SearXNG 聚合国内引擎 + Reader 绕道 + 本地抽取」，
   并**接受部分平台没有合规通道**。
2. **全部海外 API 的中文能力在现有材料里都是「未验证」**，且二手中文评论互相矛盾
   （例：jsjson 称 Brave 免费 2000 次/月，与官网每月 $5 额度 ≈1,000 次冲突）。
   → **不要把二手数字写进架构决策**（报告 §6 列了 17 条缺口）。
3. **两家正在退场，不要写进长期架构**：Bing Web Search API **已于 2025-08-11 停用**
   （官方建议改用 Azure AI Agents 的 Grounding with Bing Search）；
   Google Programmable Search / CSE **已对新客户关闭，2027-01-01 停服**。

**合规红线**：小红书已有刑事判决（常州天宁区法院 2025-03-12：罚金 20 万、3 人缓刑、
没收 653 万余元）——报告明确建议**直接放弃该平台**。

**免费额度速查**（一手来源，2026-10-08）：Tavily 1,000 credits/月 ·
Exa $10/月（Contents $1/1k 页，是性价比最高的正文层）· Brave 每月 $5 额度 ·
Serper 2,500 次（**定价页当日 404**，$2/1,000 只有二手）· SerpApi 250 次/月 ·
You.com 免费走 MCP 100 次/天（**无 key/账号/卡**）· Linkup 4,000 次 · Valyu $10 免卡 ·
Firecrawl 1,000 credits/月 · browserless 1k units/月（自动解验证码；企业档才有自托管商用 license）。

**一个关键限制**（Jina 原文）：*"Upgrading from a free tier to a paid API key does not grant
access to additional websites or bypass any site restrictions… it does not enable access to
websites that block our service."* —— **花钱也解锁不了被封的站**。

> 与 3.6 的合流结论：**取数层必须做成「候选后端 + `active_backend` 快照 + 无副作用真探活 +
> 用户 override」**（Agent-Reach 的 `channels/` 抽象），因为后端会退场（Bing）、会涨价、
> 会被封，而中文覆盖只能靠多路聚合。**不要把任何单一搜索 API 硬编码进工具里。**

---

## 五、cos 能力审计：5 个直接复用 / 5 个必须自建

完整取证见 `05-cos-capability-audit.md`（484 行，逐条 `路径:符号:行号`）。

**可直接复用**：① turn/step 驱动器（`ariadne-agent/src/driver/`，取消/中断/inbox 齐全）；
② 工具注册表 + 四段执行管线（`cos-tools/src/lib.rs:80-96, 193-280`）；
③ 零插件装配入口 `assemble_agent`（`agent/assemble.rs:150-197`）；
④ JSONL 事实源 + 分支 + `from_events_at` 续跑（`session_resume.rs:62,112,169`）；
⑤ LLM adapter / 后备链 / 流式 / usage（`cos-llm/src/lib.rs:528-542, 1041-1177, 418-426`）。

**必须自建**（按对 step ① 的杀伤力排序）：

1. **结构化输出强制 + 拒收门槛**：cos 全仓无 `response_format` / `tool_choice` / `json_schema`
   （grep 零命中）；工具参数只做 `JSON.parse`、**无 schema 校验**（`cos-tools/src/lib.rs:582-587`）。
   → 结论：**研究阶段的契约必须走工具调用通道**（工具参数即契约，沿用 `write_card` /
   `submit_verdict` 的既有范式），而不是继续扩展「正文里的 ```json 围栏块」。
2. **子 agent 派生 / 结果回收 / 编排**：cos 无原生 subagent（全仓 grep 无命中），
   `docs/decisions.md` D6 只落地了 `ScopeKey`；同 root 共享一个 `ToolRegistry` 与 `PromptSections`，
   **隔离只能起多个 root**（`ariadne-agent/src/profile.rs:1-5` + `profile::assemble` 已是可用封装）。
3. **检索类工具缺口**：现有工具面只有 fs / web / html（`toolbox.rs:40-62`），
   `tools/web/client.rs` 明说**不执行 JS**；缺浏览器渲染、PDF/文档解析、向量检索
   （`recall.rs` 用 bigram，`store.rs:580`）、沙箱代码执行（cos `LocalShell` 无 sandbox，
   `cos-shell/src/lib.rs:60-70`，Ariadne 未挂）。
4. **研究过程的事件投影**：总线 + 会话事实源 + RPC 投影已有（`cos-rpc/src/lib.rs:592-739`），
   但 `SessionEventData::Custom` 不参与投影（`:736` 的 `_ => {}`），桌面端也没有任何事件流
   （`learning_chat` 非流式返回 `ChatTurn`）。
5. **token 预算 + 增量持久化 / 断点续跑**：cos-memory 的滚动摘要**按字符**计量
   （`max_context_chars=6000`）、无 token 预算、cost 恒零（`plugin-memory/src/lib.rs:368-440`）；
   `save_jsonl` 整写、loop 不增量落盘（`src/lib.rs:404-418`），分支游标不恢复（`session.rs:54`）。

**主循环的三个硬事实**（决定 step ① 的循环形态）：
- **单步工具串行**：`cos-agent-loop/src/lib.rs:512-523` 原文「模型序、顺序执行」；
  `cos-tools/src/lib.rs:7-8` 原文「顺序执行（无并发池/屏障）」。
- **无 step 上限 / 无预算**：`AgentOptions` 只有 `max_tokens`（`types.rs:29-39`），
  循环靠「模型不再请求工具」自然收敛。
- **无自动重试 / turn-stopping**：`lib.rs:9-10` 明列为留待后续。

**提示词层**：`cos-system-prompt` 只有 `append`/`replace`/`render`（无 order/条件/变量），
但 driver **每个 step 都会重读 `PromptSections`**（`driver/turn.rs:188-192`），
所以「按 step 换段」机制上可行——生成线现在就是装配后 replace（`cli/generate.rs:159-169`）。
→ 要按 step 动态换段（plan / act / reflect），机制已够，问题只是**把它收进 `AgentSetup`**。

**挂载点**：`builtin.rs` 的 `CATALOG` 加画像 + 新线走 `assemble_agent` +
新 Tauri command（`commands/mod.rs` 登记）。新增管线线时**必须复用同一套
`graph/validate.rs`**，不要另开一套校验。

---

## 六、落地方案：step ① 的 research agent（建议，待拍板）

### 6.1 形态选择

**建议形态**：单 agent + **显式计划状态** + **有界循环** + **工具层证据门槛** +
**落盘式上下文** + **一次性合成**。理由：外部共识 2/3/5/7 + 中文生态「单 agent 主流」
+ cos 的「无并行、无子 agent」现状——先做能在现有循环里跑通的形态，
fan-out 留作后续可验证的加速项（第 6.7 节）。

### 6.2 阶段与职责

> **2026-11-15 现状**：落地的阶段表是
> `disambiguate → plan → investigate → build → spec → deliver`（`research/stages.rs`）；
> 下面这张表是早期设计稿的职责拆分，`outline` / `verify` 不作为独立阶段出现——
> 建图在 `build`，结构校验在工具层与 flush 关口。外层另有交互壳：`grill`（独立澄清会话）、
> 用户框架种子（`outline/seed` + `db/seed`）、`spec_fill`（增量补规格）、
> 修订式补齐（复用 `revise`）；`ask_user` 提问卡挂在澄清与 Disambiguate/Plan/Investigate/Build。
> 见 ADR-0021。

| 阶段 | 职责 | 工具面 | 落库 |
|---|---|---|---|
| `clarify` | 消歧（现有 s1） | 只问不搜 | 现有 `behavior_signal` |
| `plan` | 产出**研究计划**：子问题列表 + 每条的检索式与目标来源等级 | `submit_plan` | 新表 `research_plan` / `research_step` |
| `investigate` | **有界循环**：每轮取第一个未完成 step → 检索/抓取 → 抽证据 → 标记完成 | `web_search` / `web_fetch` / `note` / `submit_evidence` / `close_step` | `source`（含 `fetched_at`/`content_hash`/`snippet`）+ `research_step.status` |
| `outline` | 生成/修订知识框架（活文档），节点挂到证据 | `submit_node` / `submit_edge` / `set_outline_revision` | 现有 `node` / `edge` |
| `spec` | **为每个节点产出分章规格**（step ② 的输入） | `submit_chapter_spec` | 新表 `chapter_spec` |
| `verify` | 结构校验（现有 `graph/validate.rs`）+ **引用可解析性校验** | 无（纯校验） | 违规 → `behavior_signal` |
| `deliver` | 全景图 + 未覆盖区域清单（降级路径） | — | 现有读侧 |

### 6.3 循环与预算

- **有界循环**：`max_steps` / `max_wall_time` / `max_tokens` 三个上限**都要有**，
  到顶**暂停并交付部分框架 + 明确标出未覆盖区域**（jina 的 reserve-then-degrade 思路，`02:75`），
  而不是「失败」或「无限跑」。
- **每个 step 只处理一个子问题**，工具调用串行（cos 现状）→ 用「多轮」换并行度，
  或在 P5 再改造 loop 支持并发（第 6.7 节）。
- **终止判据**：计划里所有 step 都是 `completed/blocked` + 无新证据 → 收敛；
  不允许模型用「我觉得够了」直接停。

### 6.4 上下文与外部记忆

- **落盘优先**：检索到的原始页面写 `runs/research-<领域>/` 下的文件，
  正文只带 `source_id` + `locator` + 摘要；需要细节时用 fs 工具回读（照 jina / deepagents）。
- **每轮 digest**（参照 `chat/state_digest.rs` 的既有做法，4000 字符预算）：
  已确认结论 / 未决问题 / 已抓来源清单 / 提纲当前版本。
- **可恢复压缩（建议升格为契约）**：任何被压缩掉的素材必须留**可重新取回的指针**
  （URL / 本地路径 / 检索 ID）——Manus 原文「compression strategies are always designed to be
  restorable」：网页可丢内容但必须留 URL，文档可省但必须留路径。
  压缩动作要留痕（丢弃了什么、依据什么、怎么取回），否则框架会出现无法解释的空洞
  （`06:599-602`、01 §0 第 13 条）。
- **KV-cache 纪律**：system 段纯静态、顺序固定、无时间戳；状态只追加在尾部；
  **不要动态增删工具**（Manus「Mask, Don't Remove」，改工具定义会击穿前缀缓存）
  （`04:32-33`）。这对 `assemble_agent` 的段拼装是具体约束。
- **目标背诵**：把当前计划/未完成 step 重述到上下文末尾（Manus 的 `todo.md` recitation）
  ——零成本的抗漂移手段，与 Ariadne 的 `pending` 概念同构（01 §0 第 15 条）。

### 6.5 证据与引用（本项目最大的差异化机会）

- ✅ **`source` 表加列（P1b 已落地）**：`fetched_at`、`content_hash`、`snippet`
  三列**只从抓取台账来**（`fetch_source` 真抓过的页才有）——靠
  `ariadne-agent/src/domain/evidence/` 的 contract + store + tool 落地；
  URL 归一化后按「请求 URL 或最终 URL」任一命中（重定向也算抓过）。
  `backend` 一列留待多后端启用后再加。
- ✅ **反爬/软失败页识别（P1b 已落地）**：`tools/web/client.rs::challenge_marker`
  命中 Cloudflare / captcha / 「安全验证」等标记即按抓取失败处理，
  并记进台账的拒收留痕（落库时记为 `behavior_signal`，category=抓取门槛）。
- ✅ **工具层门槛（已落地 2026-10-09）**：节点写 `evidence: 锚定依据` → **必须**引用一个
  真抓过的 `source`；写 `来源等级 = 锚定` → 必须有网址且真抓过；否则**整块拒收**
  （`graph/evidence_gate.rs`，违规逐条记行为信号 category=证据门槛）。
  取数口径：本轮抓取台账 ∪ 本领域历史已抓（`source.fetched_at`），续跑/复跑不误伤。
  **「悬置」口径**：不新增词表（老库 CHECK 会挡新值）——无法核验的主张降级到既有档位
   【仅联网源】/【属推断待验】。`import`（手写基准）不受此门槛（威胁模型是模型自称，
   import 是人写基准；结构校验照常）。
- **收尾纯校验 pass**（照 OpenScholar）：只对「本应有引用却缺引用」的句子补锚点，**不删句**（未做）。

### 6.6 计划即状态 / 提纲活文档 / 分章规格

**分章规格必须与知识图谱「同形、有序、层级分明」**（用户 2026-10-08 明确要求）：

- **同形（1:1）**：一个 `chapter_spec` 对应一个图谱节点，不做「几个节点合成一章」的猜测；
  **父子关系不重复存**——`chapter_spec` 只存 `node_id`，层级由 `node.parent_id` 决定，
  单一事实源，避免两棵树打架。
- **有序**：`order_index` 与图谱阅读序**同源**，直接复用 `node.sort_index` 的既定语义
  （手排优先，否则生成顺序；见 `docs/framework.md`）；写作阶段按它顺序取 spec。
- **层级分明**：`role` 由深度推出（depth 1 = 章 / 2 = 节 / 3 及更深 = 条目），
  校验时**重算并要求与图谱一致**——照 `graph/validate.rs::check_tree` 的既有口径
  （「声明深度 ≠ 重算深度就拒收」）。
- **字段按写入顺序**：`node_id` → `role` → `order_index` → `objectives[]`（可验证的学习目标）
  → `scope_in[]` / `scope_out[]`（讲什么 / 不讲什么）→ `prereqs[]`（**来自依赖边，不新编**）
  → `terms[]`（必须能在 `term` 表解析）→ `evidence_ids[]`（**必须是已抓取过的 `source`**）
  → `length_budget` → `acceptance[]`（step ③ 的验收点）→ `status`。
- **与 step ② 的接口**：写作按 `order_index` 逐章取 spec，每章自带素材与验收点，
  **step ② 不需要重新决定讲什么**。

schema 取舍（本方案唯一需要动 11 张表的地方）：

| 方案 | 做法 | 代价 |
|---|---|---|
| A（推荐） | 新增 `research_plan` / `research_step`（四态 + `execution_res`）与 `chapter_spec` 两张表 | 需同步 `docs/db-schema.sql`、读侧投影、`shared/types.ts` 镜像、`pnpm check:types` |
| B（最小改动） | `research_step` 复用 `path_entry`（`kind=pending`）、`chapter_spec` 塞 `node` 的新可选列 | 语义被扭曲（待补 ≠ 计划步骤），且「活文档 revision」无处安放 |

- **提纲活文档**：`outline` 加 revision（或 `node` 组的版本号），**每轮检索回来允许改写**，
  改写要留版本（`06:589-592`、S7 的 RSPL/SEPL 思路）。
- **恢复语义**：路由 = 「取第一个未完成 step」（DeerFlow 的 `continue_to_running_research_team`），
  天然幂等（`06:583-588`）。幂等键建议 `(stage, 对象 id, 内容哈希)`（`04:418`）。

### 6.7 子 agent / fan-out：先不做，留判据

- **先做单 agent 对照**：同一批 query 下比较「单 agent」与「fan-out」的框架质量与 token 成本
  （Anthropic 自报 token 解释 80% 方差，若不能靠「多读」变好，多 agent 只是更贵——`04:28`）。
- **要做时的形状**：用 `profile::assemble` 起独立 root（工具面隔离），
  子 agent **把产出写文件、只回传引用**（`04:31`），主 agent 汇总；
  并发度保守起步（2–5，`02:45`）；**不要动态增删工具**（`04:33`）。
- **fan-out 的正当理由**：coverage 型任务（N 个一级分支逐个核验/取材）——这正是知识框架生成
  （`04:29` 的调和判据）。

### 6.8 中文检索面

配置化，不进提示词：引擎、`gl/location`、语言、域名白/黑名单、来源偏好（`06:604-607`）。
现实约束（第 4.2 节实测）：**知乎与微信公众号 robots 通配禁止、百度 SERP 被安全验证拦**，
能直取的是 CSDN / 掘金 / B站——所以中文覆盖靠「自建 SearXNG 聚合 baidu/360/sogou +
Reader 绕道 + 本地抽取」，**接受部分平台没有合规通道**（小红书因刑事判例直接放弃）。
领域名与术语沿用现有中文词表设计。

### 6.9 评测（先小后大）

1. **~20 条真实 query 的迷你集**先跑起来（Anthropic 经验：早期改动能把成功率从 30% 拉到 80%，
   效应量足够大——`04:62-63`）。
2. **plan 层单独评**（CMA 反例：事实全对而框架错是最贵的失败——`04:426`）。
3. **rubric grader 独立上下文 + 强制产证**（默认失效模式是「全部通过」——`04:386`）。
4. **三态计引用**（无 / 有 / 支持），对标 ALCE 与 PaperQA2 的 cited-and-unsupported 率（`04:425`）。
5. **端到端 + 阶段 checkpoint 双轨**（Anthropic：对改状态的 agent 评终态，
   并把评测拆成「特定状态变化应当发生的离散检查点」——`04:389`）。
6. **自建留出题、防检索污染**：HLE / BrowseComp 测的是通用检索能力，不代表框架质量；
   任何基于公开可检索答案的评测都会被检索能力抬高分数（OpenAI 剔除污染后 56.8%→39%；
   GLM-5.2 有专门的 anti-hack）。→ Ariadne 需要一批**网上查不到**的留出题，
   指标用**穷尽性 / 冲突呈现 / 引用可核验率**（01 §0 第 26、30 条）。

### 6.10 落地切片（建议的 PR 顺序，每步可独立回滚）

| # | 内容 | 验收 |
|---|---|---|
| P1a ✅ | **结构迁移（已落地 2026-10-09，行为等价）**：线① 编排从 `cli/` 迁到 `research/`（`stages` 编排单点 + `run`/`turn`/`build`/`task`）、提示词按线分目录 `prompts/research/`、`cli/generate.rs` 变薄、共用小件上移 `output.rs`/`report.rs` | 目录能一眼看出「哪一步用哪些材料」；`cargo test --workspace` 全绿、clippy / fmt / `pnpm check` 全过 |
| P1b ✅ | **真检索已接入（已落地 2026-10-09）**：`AgentTools::research()`（落卡 + `fetch_source` 抓取台账 + `web_search`（配了后端才挂）+ 工作区文件）；`source` 落 `fetched_at`/`content_hash`/`snippet`（**只从台账来**）；`s3-retrieve` 与阶段消息改为真检索口径；检索后端配置在 `ariadne.local.toml` 的 `[search]`（searxng / tavily） | 离线全绿（`cargo test --workspace` 42+27+98、clippy、fmt、`pnpm check`）；**联网实跑留给用户** |
| P2 ✅ | **计划即状态（已落地 2026-10-09）**：`research_plan`/`research_step` 两表（四态 + `execution_res`）+ `submit_plan`/`close_step` + 「取第一个未完成 step」续跑（`generate --resume`）；阶段模型随之改为计划 / 检索执行两阶段（`retrieve` 退役） | 中断后重跑不重做已完成步（整合测：已完成步结果不被改写、不再成为当前步） |
| P3 ✅ | **分章规格（已落地 2026-10-09）**：`chapter_spec` 表 + `submit_chapter_spec` + spec 阶段；同形/有序/层级分明在 flush 关口重算校验（角色对深度、序对阅读序、前置对依赖边、术语对词表、证据必须是已抓取来源），幂等 upsert。提纲「活文档」口径：图谱可轻编辑（retire 留痕可恢复）+ 规格幂等可刷新、覆盖率有信号；「检索交替改写」留待 outline 阶段模型 | step ② 能只依赖 `chapter_spec` 起稿（规格含 objectives/acceptance/scope/证据，覆盖率缺口有信号） |
| P4 ✅ | **预算/熔断 + 事件投影（已落地 2026-10-09）**：三上限（步数/墙钟/token）+ reserve-then-degrade（检索留 15% 给合成）；`output::subscribe` 事件订阅 → 桌面端 `research_generate`（专用线程跑管线，事件逐行转 `research://event`）+ 前端「研究线」视图 | 到顶输出「部分框架 + 未覆盖清单」（未完成 step 记 blocked + 交付留痕）；UI 实时看到六阶段进展 |
| P5 ✅ | **fan-out 子 agent（已落地 2026-10-09，见 P5 切片一）** + **迷你评测集（已落地 2026-10-09）**：`eval/mini.toml`（~20 条真实 query + 自建留出题）+ `ariadne eval`（指标：墙钟/token/规格覆盖/计划完成度/引用三态/来源抓取率；`--grade` 独立上下文 rubric 评分员、强制产证；`--no-fanout` 单 agent 基线、`--baseline` 对照差值） | 与单 agent 基线有可比数字（离线：harness + 指标 + 对照机制已测；**联网实跑留给用户**） |

> 每片都要过：`cargo test --workspace`、`cargo fmt -p ariadne-agent -p ariadne-pipeline -p ariadne-desktop -- --check`、
> `cargo clippy --workspace --all-targets -- -D warnings`、`pnpm check`。动 schema 时同步
> `docs/db-schema.sql`、`docs/framework.md`、`shared/types.ts`（有 `check:types` 在盯）。

### 6.11 P1 目录蓝图：让「每一步需要哪些材料」在目录上看得见

> **P1a 已落地（2026-10-09，行为等价）**：线① 的编排已从 `cli/` 搬到 `research/`，
> 提示词按线分目录，`cli/generate.rs` 变薄。下表里的 `clarify/plan/…` 是**目标阶段名**，
> 当前阶段是 disambiguate/plan/investigate/build/spec/deliver（P2 已把 retrieve 拆成 plan + investigate），
> 重命名与新增阶段属于后续切片——P1a 只搬结构，不改行为。
> 已落地的断言：`research/tests.rs` 兜住「编排表 ↔ `Stage::ALL` 同序」
> 「只有 build 阶段落图谱」「阶段段必须住在 `prompts/research/`」。

原来的不整齐：`chat/`、`check/` 各是一个**领域模块**（线②③ 的编排在领域层），
而线① 的编排却散在 `cli/generate.rs` + `cli/generate_stages.rs` + `cli/generate_build.rs` 里
——**CLI 目录里放着业务**，这是「编排不有序」的根因。现在线① 已收成与 `chat/`、`check/` 平级的模块。

```
crates/ariadne-pipeline/
├── prompts/
│   ├── manifest.toml                 # 段目录：id / file / line / order / role（单测强制一致）
│   ├── core.md  gen.md  trunk.md  check.md      # 角色段（不动）
│   └── research/                     # ★ 线① 的材料：一阶段一文件，打开目录即见流程
│       ├── clarify.md                #   澄清
│       ├── plan.md                   #   研究计划（P2 落库）
│       ├── investigate.md            #   有界循环：检索 → 收证据
│       ├── outline.md                #   框架/提纲（活文档）
│       ├── spec.md                   #   分章规格（同形 / 有序 / 层级分明）
│       └── verify.md                 #   结构 + 引用可解析性校验（只比对不补课）
└── src/
    ├── research/                     # ★ 线① 领域编排（与 chat/ check/ 同形）
    │   ├── mod.rs                    #   只声明 + 稳定 re-export（AGENTS.md 硬规定）
    │   ├── stages.rs                 #   ★ 编排单点：阶段表（见下）
    │   ├── turn.rs                   #   一阶段一轮（从 cli/generate_stages.rs 迁入）
    │   ├── investigate.rs            #   有界循环 + 轮末 flush
    │   ├── outline.rs                #   框架落库（从 cli/generate_build.rs 迁入）
    │   ├── spec.rs                   #   分章规格（P3）
    │   ├── verify.rs                 #   校验出口（复用 graph/validate.rs）
    │   └── tests.rs
    ├── graph/                        # 框架契约（types / parse / validate，不动）
    ├── db/                           # 新表读写：write_evidence / read_evidence / …（一文件一职责）
    ├── agent/assemble.rs             # `AgentTools::research()`：本线工具面在这里组装
    └── cli/
        ├── research.rs               #   薄适配：clap 参数 → research::run（不含业务）
        └── generate.rs               #   保留为兼容入口（同参数转 research::run）

crates/ariadne-agent/src/
├── tools/                            # 通用工具（fs / web——抓取 + 正文抽取 + 检索）
└── domain/
    ├── evidence/                     # ★ 与 verdict/ 同形：contract.rs + store.rs + tool.rs
    │   └── …                         #   submit_evidence / fetch_source（只校验收集）
    ├── plan/                         #   P2：submit_plan / close_step
    ├── chapter/                      #   P3：submit_chapter_spec
    └── card.rs pending.rs term.rs verdict/ view.rs   # 不动
```

**编排单点 `research/stages.rs`（数据，不是分支）**：

| stage | 提示词段 | 工具面 | 产出 → 落库 |
|---|---|---|---|
| `clarify` | core + gen + `research/clarify` | 无（只问） | 行为信号（已有） |
| `plan` | core + gen + `research/plan` | `submit_plan` | `research_plan` / `research_step`（P2） |
| `investigate` | core + gen + `research/investigate` | `web_search` / `web_fetch` / `note` / `submit_evidence` / `close_step` | `source`（+ `fetched_at`/`content_hash`/`snippet`）/ `research_step.status` |
| `outline` | core + gen + `research/outline` | `submit_node` / `submit_edge` | `node` / `edge`（校验后） |
| `spec` | core + gen + `research/spec` | `submit_chapter_spec` | `chapter_spec`（P3） |
| `verify` | core + gen + `research/verify` | 无（纯校验） | `behavior_signal` |

三条硬约束：
1. ✅ **段序只在 `stages.rs` 声明一次**（P1a 已落地）——`research/stages.rs::apply_sections`
   是唯一应用点，原先散在 `cli/generate.rs::apply_stage_sections` 的手工 replace 已删除；
   `cos` 的 driver 每 step 重读 `PromptSections`，所以按 step 换段是机制支持的。
2. **落库仍然只在编排层 flush**，工具只校验收集（`agent/assemble.rs` 既有授权切面）；
   新工具走 `domain/evidence/` 的 contract + store + tool 三件套，与 `verdict/` 同形（P1b 起）。
3. **文件长度**：`stages.rs` 会随阶段增长，按 AGENTS.md 软限 300 / 硬限 500 拆
   （阶段多到超限时，表数据外置成 `stages.toml` 也可——与「提示词是数据」同源）。

> ✅ `docs/development.md`、`docs/framework.md`、`docs/adr/0003` 与 `AGENTS.md` 的目录/路径
> 已在 P1a 一并更新（原「仍缺」的 `apply_stage_sections` 漂移条目随之消除）。

---

## 七、交叉核验与未验证

### 7.1 交叉核验（本文引用的关键数字被独立复核过）

| 数字/论断 | 复核方式 | 结果 |
|---|---|---|
| Anthropic：多 agent 高 90.2% / token 解释 80% 方差 / 15× chat / 4× chat / 3-5 subagents / 工具描述优化 40% | curl 官方博文原文 grep | 全部命中 |
| Manus：input:output ≈ 100:1 / 缓存 $0.30 vs 未缓存 $3/MTok（10×）/ `todo.md` recitation / "Mask, Don't Remove" | curl 官方博文原文 grep | 全部命中 |
| Cognition：「Share context, and share full agent traces, not just individual messages」+「this is very fragile」 | curl 原文 grep | 命中 |
| jina：`regularBudget = tokenBudget * 0.85` 的硬预算 | 本地克隆 `jina/src/agent.ts:499,518` | 命中 |
| LangChain `open_deep_research` 已归档 | GitHub 页面 `isArchived: true`（owner 于 **2026-08-21** 归档） | 命中 |

> 其余 star 数为调研 agent 通过 GitHub API 采样（2026-10-08），本轮未二次复核
> （复核时该 IP 的 GitHub API 已限流）。

### 7.2 未验证与风险

1. **8 份原始报告已全部完成**（01–08）。已知缺口：03 报告缺一个独立的「评测基准」小节，
   该主题已由 `docs/research/04-orchestration-and-eval.md` §3–§5 覆盖；
   01 报告缺失 OpenAI《Deep research in the API》博客的 API 首发数字
   （官方 PDF 的 xref 损坏，`pdftotext` 无法解析）。
2. **架构张力（必须承认）**：Kimi Researcher 明确批评「提示词工作流式多 agent」
   ——「tied to specific LLM versions and need frequent manual updates」，
   主张端到端 RL「without hand-crafted rules or workflow templates」。
   **Ariadne 当前正是工作流式设计**（提示词段 + 工具面 + 编排）。
   其可解释、可调试、可审计的优势是真实的，但**能力上限与维护成本要在设计里被承认**：
   → 因此本文的建议偏向「工具层硬约束 + 结构化状态」，而不是继续加提示词段；
   若将来模型能力允许，把「怎么搜」的策略逐步从提示词搬到可训练/可替换的模块，是留有余地的方向。
3. **调研环境限制**：`web_search` 在本机无 API key，全部改用 `curl` 直取原文；
   各报告已逐条标注「未验证」项（`04:430-441`、`06:619-631`、01 §12）。
4. **跨论文/跨产品数字不可横向比较**：各家的评测协议（采样数、judge 模型、检索语料、
   是否允许工具调用）互不相同（`03:13-14`）。
5. **时效**：cos 侧结论基于当前 checkout，未包含未合并分支；
   01 报告中的模型 ID（`gpt-5.6-sol`、`gpt-6-astra`、`o3-deep-research` 2026-07-23 关停）
   只来自当日文档快照，未独立交叉验证。
6. **本方案会动 schema（两张新表）**，与「11 张表」的既有说法冲突——
   这是需要拍板的点，不是可以默认推进的改动。
7. **来源可信度是数据字段，不是提示词形容词**（DeerFlow `credibility_score`）；
   但「可信度」怎么算出来的，本轮未取得任何实现的算法细节 → **未验证**。

## 八、来源与索引

- 逐项目证据、行号与外部 URL：见第二节列出的原始报告（`docs/research/`）。
- 本地代码证据：本文所有 `path:line` 均可直接复查；`05-cos-capability-audit.md` 是完整版。
- 关键外部一手来源（按重要性）：
  Anthropic《How we built our multi-agent research system》·
  Anthropic《Effective context engineering for AI agents》·
  Cognition《Don't Build Multi-Agents》·
  Manus《Context Engineering for AI Agents》·
  Gemini《How we built the first Deep Research》（app 产品页「How we built」一节）·
  Gemini Deep Research API 文档（`collaborative_planning` / `background=True` / 流事件）·
  OpenAI Deep Research 指南与系统卡（含 PersonQA 0.86 与浏览污染自证）·
  Perplexity 模型文档（泄漏的 system prompt 示例）·
  Kimi-Researcher 技术报告（`context_manager` 与消融数字）·
  DeepSearchQA（900 条 causal-chain）·
  STORM（arXiv:2402.14207 / Co-STORM 2408.15232）·
  OpenScholar（arXiv:2411.14199）·
  PaperQA2（arXiv:2409.13740）·
  DeepResearch Bench（arXiv:2506.11763）·
  ResearchRubrics（arXiv:2511.07685）·
  Agent-Reach <https://github.com/Panniantong/Agent-Reach> ·
  DeerFlow <https://github.com/bytedance/deer-flow> ·
  WebWeaver ·
  LangGraph durability / Deep Agents。
