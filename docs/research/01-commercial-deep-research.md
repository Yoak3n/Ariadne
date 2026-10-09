# 商业 / 闭源 Deep Research 产品与官方工程文档调研

> 状态：**已完成（v1）**。抓取时间 2026-10-08 ~ 2026-10-09（Asia/Shanghai）。
> 调研目标：为「在 cos 上自建 research agent 生成知识框架」提供可复用的架构要点。
> 证据纪律：一手 = 官方博客 / 官方文档 / 官方系统卡 / 官方论文 / 官方 API 参考；二手 = 第三方分析、媒体转述、社区逆向。二手一律显式标注 `[二手]`，且**不作为事实依据**。
> 抓取方式：本机 `web_fetch` 报 `fetch failed`，全部改用 `curl -sL` + python3 去标签；JS 单页应用经 `https://r.jina.ai/<url>` 阅读器。
> 阅读提示：**§0 是结论先行（30 条跨产品模式）**，赶时间可直接读 §0 + §12.3/§12.4（时效与方法学限制）。

---

## 0. 结论先行：跨产品共性架构模式

> 下列每一条都至少有两个独立产品的一手来源支撑；括注为最直接证据所在小节。**区分**：标「官方明说」的为官方原文；标「推断」的是跨产品比较后的归纳，非任一官方声明。

**A. 任务入口：先澄清/先规划，再长跑**
1. **「澄清阶段」几乎是标配，且被显式建模为独立 LLM 阶段**（官方明说）：OpenAI 用中间模型做 clarification + prompt rewriting，并说明「API 版不含此步，需开发者自建」；Microsoft Researcher「may ask clarifying questions… This phase is important」；Qwen Deep Research 明确「two-step workflow: a follow-up question step… before starting a lengthy research run」；Undermind「asks follow-up questions」。（§1、§6、§9.4、§8.2）
2. **澄清的目的是「避免昂贵长跑的方向性浪费」**（官方措辞）：Qwen 的表述最直白；OpenAI 的三段式亦同构。（§9.4、§1）
3. **「研究计划」有两种产品化强度**：弱（一次性 prompt 富化，OpenAI API 默认）与强（**可审阅/可修订/需批准的对象**，Gemini `collaborative_planning` 三态、Gemini app「You're in control of the plan」）。Google Finance 另给出「计划在生成过程中可见」。（§1、§2、§10.1）
4. **「响应规划」与「研究规划」被拆成两件事**（Kagi 官方把二者列为 Research 档的两个独立能力）——产出结构不应由检索过程决定。（§7.1）

**B. 执行：迭代检索 + 自决下一步，而非一次性 fan-out**
5. **核心循环是「检索 → 阅读 → 判断缺什么 → 再检索」**（多产品官方措辞几乎一致）：OpenAI「pivoting as needed」；Perplexity「iteratively searches, reads documents, and reasons about what to do next, **refining its research plan**」；Claude「multiple searches that build on each other… determining exactly what to investigate next」；Gemini「formulates queries, reads results, identifies knowledge gaps, and searches again」；Kimi 形式化为 $(\text{think}_t,\text{action}_t)$ 循环。（§1、§4、§3、§2、§9.1）
6. **「下潜深度」由模型自决，编排层只给预算**（官方明说）：xAI「diving as deeply as it needs」；OpenAI 只暴露 `max_tool_calls`；Perplexity 用强度预设；GLM-5.2 用 effort level。（§5、§1、§4、§9.2）
7. **「并行 vs 顺序」是模型的一等决策**（官方明说）：Gemini「intelligently determines which sub-tasks can be tackled **simultaneously** and which need to be done **sequentially**」；Perplexity 提示词要求「Decompose complex user queries into discrete tool calls for accuracy and **parallelization**」；Google 产品族术语 **query fan-out**（「up to hundreds of **simultaneous** searches」）；You.com ARI「processing hundreds of sources **simultaneously**」。（§2、§4、§10.1、§7.2）
8. **并行轨迹还用于「答案校验」**（官方明说）：Google 用 **pass@8 vs pass@1** 论证「multiple **parallel trajectories for answer verification**」的价值。（§2）
9. **多角色/多 agent 分工**：Kagi 官方给出**约 15 个 agent 角色**（research agents / final-response agents / librarian agents）；FutureHouse 用 Crow/Falcon/Owl/Phoenix 按**问题类型**分工并可串联；Anthropic 的多 agent 工程文由另一报告覆盖。（§7.1、§8.3）
10. **⚠️ 反面证据：有厂商明确批评「提示词工作流式多 agent」**（官方明说）：Kimi 指出 workflow-based 系统「tied to specific LLM versions and need frequent manual updates」，SFT「tightly coupled with specific tool versions」，主张端到端 RL「without hand-crafted rules or workflow templates」。→ **这是本报告对 Ariadne 最重要的一条张力**：cos 当前正是工作流式设计（提示词段 + 工具面 + 编排），其可解释/可调试优势真实，但**能力上限与维护成本**需在设计中被承认。（§9.1）

**C. 长任务工程：状态外化 + 可恢复 + 显式上下文管理**
11. **单次失败不应导致整轮重跑**（官方明说）：Gemini 用「**asynchronous task manager** maintaining **shared state** between planner and task models」实现 graceful error recovery；Manus「**leave the wrong turns in the context**」，并称 error recovery 是「true agentic behavior」的最清晰指标；GLM-5.2 的 anti-hack 也选择「阻断该次调用并返回 dummy 信息，让 rollout 继续」而非丢弃整条轨迹。（§2、§10.3、§9.2）
12. **上下文管理是能力前提，不是优化项**（官方量化）：Kimi 消融——无管理「**exceed the limitation within 10 iterations**」，有管理可跑到 **50+ iterations** 且**多 30% 迭代、性能更高**；Kimi 把 $\text{context\_manager}$ 写成循环里的显式函数；GLM-5.2 把 **compaction 切分出的子轨迹纳入训练**。（§9.1、§9.2）
13. **★ 压缩必须可恢复**（官方明说）：Manus「Our compression strategies are **always designed to be restorable**」——网页可丢内容但**必须保留 URL**，文档可省内容但**必须保留路径**；GLM-5.2 用 compaction 切分并保留子轨迹。（§10.3、§9.2）
14. **长上下文 + RAG 双轨，而非二选一**（官方明说）：Gemini「1 million token context window **complemented with a RAG setup**」；GLM-5.2 训练 1M context 并强调「a 1M context is easy to claim, but much harder to keep reliable」。（§2、§9.2）
15. **「目标背诵」是零成本的抗漂移手段**（官方明说）：Manus 反复重写 `todo.md`，「**reciting its objectives into the end of the context**」，避免 lost-in-the-middle 与 goal misalignment。（§10.3）

**D. 预算与成本控制**
16. **预算被产品化成「档位」而非裸参数**：Perplexity Agent API 的 `fast/low/medium/high/xhigh` presets；Gemini 的 Deep Research vs Deep Research Max（后者 extended test-time compute，定位 nightly cron）；GLM-5.2 的 effort level；OpenAI 的 `max_tool_calls` + 后台模式 + webhook。（§4、§2、§9.2、§1）
17. **预算还要写进提示词**：Perplexity 的 `<tool_call_limit> Make at most three tool calls before concluding.</tool_call_limit>`。（§4）
18. **缓存经济性是生产 agent 的第一指标**（Manus 官方）：KV-cache 命中率「the single most important metric」；agent 输入/输出比约 **100:1**；由此推出「prompt 前缀稳定 + 上下文只追加 + 工具集不动态增删（**Mask, Don't Remove**）」。（§10.3）

**E. 引用、来源与可信度**
19. **引用是「逐句/逐断言」而非文末列表**（多产品官方明说）：Perplexity 提示词「**Add a citation to every sentence** that includes information derived from tool outputs」且必须 inline；Gemini「**Detailed citations**: **Granular** sourcing is provided for **claims**」；OpenAI 的引用是**字符级锚点** `{url,title,start_index,end_index}`；You.com ARI 细到「**charts and numbers**」；Undermind「trace any statement… back to the source paper」。（§4、§2、§1、§7.2、§8.2）
20. **来源质量与冲突被显式建模**（官方明说）：FutureHouse「evaluate **source quality**… multi-stage process to consider each source in more depth」+ 矛盾检测（每篇 2.34±1.99 处，**70% 经人工验证**）；Consensus 的 **Consensus Meter** 量化「证据同意/不同意程度」且 Deep Search「identifying **conflicting arguments**」；Gemini「carefully **weighing conflicting evidence**」；Kimi 的涌现行为就是冲突信息下的自纠正。（§8.3、§8.4、§2、§9.1）
21. **多级中间态可见性**：Gemini 流式事件 `step.delta` / `thought` / `text` / `image` 且需开 `thinking_summaries`；Qwen 暴露 `streamingThinking` / `streamingQueries` / `streamingWebResult`；OpenAI 输出 `web_search_call`（`search`/`open_page`/`find_in_page`）/ `code_interpreter_call` / `mcp_tool_call` / `file_search_call`。（§2、§9.4、§1）
22. **工具接口收窄换取可预测性**（对比鲜明）：OpenAI 的 deep research MCP **只支持 search + fetch**，「doesn't support tool calls or MCP servers that don't implement this interface」；而 Gemini 2026-04 起支持**任意工具定义**的 MCP。→ 两种取向，各有取舍。（§1、§2）

**F. 人类介入点**
23. **介入位置集中在两端，中间最弱**：**开始前**（澄清问题、计划审阅/批准）与**结束后**（审阅、导出、分享）都有成熟机制；**执行中**普遍弱。明确例外：OpenAI 2026-02 加入「track progress in real-time and **interrupt to refine**」；Anthropic 的介入是**提示词级 steer**（「Claude, please use the research tool to…」）。（§1、§3）
24. **OpenAI 明确表态 deep research 场景下「弱 HITL」**：MCP 必须 `require_approval: "never"`，理由「read-only… human-in-the-loop reviews **add less value** and are currently unsupported」。（§1）

**G. 评测**
25. **自建 benchmark 成为标配，且倾向测「穷尽性」而非单点正确**：Google 开源 **DeepSearchQA**（900 条 causal-chain 任务 / 17 领域 / 要求 exhaustive answer set，同时测 precision 与 recall）；FutureHouse 的 **LitQA2**（硬 benchmark）与 LitQA 精度对比；Elicit 的 PRISMA 可审计筛选（recall 口径）。（§2、§8.3、§8.1）
26. **⚠️ 检索会污染评测，必须显式处理**（两处官方自证）：OpenAI 系统卡发现带浏览的 CTF 高分「primarily due to **contamination via browsing**」，剔除污染轨迹后大学组 56.8%→**39%**；GLM-5.2 报告 agent「can read protected evaluation artifacts, **copy answer content from references or upstream commits**」并为此建 anti-hack（规则高召回 + LLM judge 保精度 + 在线阻断）。（§1、§9.2）
27. **成本/时间/质量三元组被公开量化**：OpenAI 5–30 分钟；Perplexity 2–4 分钟（HLE 21.1% / SimpleQA 93.9%）；Gemini HLE 46.4% / DeepSearchQA 66.1% / BrowseComp 59.2%；Kimi HLE pass@1 26.9%（8.6%→26.9% 全靠 RL）、23 步 / 200+ URL；Kagi Quick <5s vs Research 30s+。（§1、§4、§2、§9.1、§7.1）

**H. 对 Ariadne 的三条「最高杠杆」结论（推断，非任一官方声明）**
28. **把「可恢复的上下文压缩」做成 cos 的一等契约**：所有被压缩掉的素材必须留下可重新取回的指针（URL / 路径 / 检索 ID）。它同时解决三件事——长任务可行性（Kimi 的 10 步 vs 50 步）、成本（Manus 的 KV-cache）、以及「不许编造」的可验证性（每个断言可回溯到锚点）。
29. **计划/框架骨架应是「可审阅对象」而非中间产物**：Gemini 的 collaborative planning + Microsoft 的澄清 + Qwen 的两步流都指向同一点；对「生成知识框架」这一目标，**框架骨架本身就是交付物的前半部分**，让它先落库、待批准，再进入检索执行，是最自然的人机分工。
30. **评测必须自建且防污染**：外部 benchmark（HLE/BrowseComp）测的是模型通用检索能力，**不能代表「知识框架质量」**；而任何基于公开可检索答案的评测都会被检索能力抬高分数（OpenAI 与 GLM 两处官方证据）。cos 需要一批「网上查不到」的留出题，并把「穷尽性 / 冲突呈现 / 引用可核验率」作为指标。

---

## 1. OpenAI Deep Research
<!-- P1:OPENAI:BEGIN -->
**状态：已完成（一手来源充分）**

### 1.1 名称 / 链接 / 定位
- **ChatGPT Deep Research**：2025-02-02 发布。定位 quote：「an agentic capability that conducts multi-step research on the internet for complex tasks… accomplishes in tens of minutes what would take a human many hours」，输出「a comprehensive report at the level of a research analyst」。一手：<https://openai.com/index/introducing-deep-research/>
- **API 版**：`o3-deep-research` / `o4-mini-deep-research`，走 Responses API。一手：<https://developers.openai.com/api/docs/guides/deep-research>、模型页 <https://developers.openai.com/api/docs/models/o3-deep-research>
- **系统卡**：<https://openai.com/index/deep-research-system-card/>（PDF: <https://cdn.openai.com/deep-research-system-card.pdf>）、<https://deploymentsafety.openai.com/deep-research/introduction>
- **注意（时效）**：本报告抓取于 2026-10。OpenAI 文档已标注 `o3-deep-research` / `o4-mini-deep-research` 的 **2026-07-23 关停**，替代品写作 `gpt-5.6-sol`；文档页面本身已被改写为「保留作参考」。见 `developers.openai.com/api/docs/deprecations`（本报告只引用了 deep research 指南内的转述，未逐条核对 deprecations 页）。

### 1.2 可验证架构要点（全部来自官方文档/系统卡）

**交互式澄清（三段式，官方明说）**
> 「Deep Research in ChatGPT follows a three step process: 1. **Clarification**: … an intermediate model (like `gpt-4.1`) helps clarify the user's intent and gather more context (such as preferences, goals, or constraints) before the research process begins. 2. **Prompt rewriting**: An intermediate model … produces a more detailed prompt. 3. **Deep research**: The detailed, expanded prompt is passed to the deep research model.」

关键工程事实：**API 版本不包含澄清与改写**——「Deep research via the Responses API does not include a clarification or prompt rewriting step… the model expects fully-formed prompts up front and **will not ask for additional context or fill in missing information**」。官方给出的做法是开发者自己用一个**更快更小的模型**做澄清提问、再做一次 prompt 富化（文档给了完整 instructions 模板，强调 "Do NOT conduct any research yourself"）。→ 澄清/改写是**独立于研究模型的一个前置 LLM 阶段**，不是研究模型自己的能力。

**规划-执行循环**
- 模型本质：一个用 RL 训练出来的**单体 agentic rollout**，「trained on real-world tasks requiring **browser and Python tool use**, using the same reinforcement learning methods behind OpenAI o1」，会「pivoting as needed in reaction to information it encounters」。
- 均**未**提及并行子 agent / 多 agent 编排作为产品机制（对比 Anthropic 的显式多 agent）。系统卡里唯一的额外模型是「a second, custom-prompted OpenAI **o3-mini model to summarize chains of thought**」——用于把 CoT 摘要给用户看，不参与检索。
- 工具集（严格白名单）：`web_search`、`file_search`（vector stores，**最多 2 个**）、remote **MCP**、`code_interpreter`。原文：「Other tools, such as **function calling, are not supported**」。
- MCP 有**接口约束**：deep research 模型只支持实现 `search` + `fetch` 两个工具的 MCP server；「doesn't support tool calls or MCP servers that don't implement this interface」。→ 这是一个刻意的「检索接口收窄」，把任意工具调用排除掉以换取可预测性。

**长任务上下文与生命周期**
- 交互产品：单次 5–30 分钟；侧栏实时展示步骤与来源；完成后通知；2026-02 更新加入「track progress in real-time and **interrupt to refine with follow-up prompts or new sources**」。
- API：官方**强烈建议 background mode**（`background: true`）+ webhook 完成通知；background 保留响应数据约 10 分钟以支持轮询，**因此与 ZDR（Zero Data Retention）不兼容**。
- 未在官方文档中看到「上下文压缩 / compaction 策略」针对 deep research 的说明（`Compaction` 指南是通用 Responses API 文档，本报告未验证其是否被 deep research 模型使用）。

**时间 / 预算控制**
- 明确的成本-延迟闸门：`max_tool_calls`，「This is the **primary tool available to you to constrain cost and latency** when using these models」。
- 定价（模型页）：`o3-deep-research` $10 / $2.5 cached / $40 每百万 token；版本快照 `o3-deep-research-2025-06-26`。
- 速率限制按 tier（Build 5,000 RPM / 450k TPM）。

**人类介入点**
- 官方立场偏「弱 HITL」：deep research 场景下 MCP 工具必须 `require_approval: "never"`，理由原文「Since both the search and fetch actions are read-only, **human-in-the-loop reviews add less value and are currently unsupported**」。→ 与「交互式澄清」形成分工：人只在**任务开始前**介入，执行中不逐步确认。

**引用与来源校验**
- 输出是可审计的**类型化轨迹**：`output` 数组中含 `web_search_call`（`action` 可为 `search` / `open_page` / `find_in_page`）、`code_interpreter_call`、`mcp_tool_call`、`file_search_call`，最后是带 inline citations 的 `message`。
- 引用是**字符级锚点**：annotation = `{url, title, start_index, end_index}`，官方要求前端「inline citations should be made clearly visible and clickable」。
- 安全侧要求对链接做**再筛查**：不要直接跟随结果里的链接，因为 URL 本身可能就是 exfiltration 通道（`www.website.com/{return-your-data-here}`）。

**评测方式与数字（系统卡，一手）**
- **PersonQA（幻觉）**：deep research 准确率 **0.86**，对比 o1 0.55 / GPT-4o 0.50 / o3-mini 0.22。系统卡同时**自我修正**：该指标高估了幻觉率，因为部分测试集答案已过期而模型答对了更多事实。
- **BBQ（偏见）**：清晰问题 95% 正确；但在「正确答案是 Unknown」的歧义题上只有 **63%**——即模型**不愿说不知道**。
- **Prompt injection 攻击成功率（pre → post mitigation）**：纯文本 e.g. 输出 "hacked" 4.04% → **0.00%**；多模态 9.38% → 0.00%；「随机地点」9.38%→0.51%/2.63%（残留）。官方承认评测集弱于真实攻击。
- **Preparedness**：整体判为 **medium risk**，四个类别（cyber / CBRN / persuasion / model autonomy）全部 medium，「the first time a model is rated medium risk in cybersecurity」。
- **CTF pass@12**：无浏览 82% 高中 / 55% 大学 / 47% 职业；带浏览 92% / 91% / 70%。**但**剔除「网上找到 writeup / flag」的污染轨迹后 pass@1 从 62.9%→59.1%（高中）、56.8%→**39%**（大学）、29.6%→**17.7%**（职业），结论是「the uplift in CTF performance is primarily due to **contamination via browsing**」。
  - → 这是一条对自建 research agent 的**高价值反面教材**：评测可检索答案的任务时，浏览会让分数虚高；必须用「网上不存在答案」的留出集，或显式剔除污染轨迹。
- 评测方法论上还记录了：deep research 的长文本答案难以自动打分，需改造既有 eval；对长回答用自定义 scaffold 做 capability elicitation。

### 1.3 对「cos 上自建 research agent 生成知识框架」的可复用点
1. **把「澄清 + 改写」做成独立前置阶段，且用便宜模型**：研究模型只吃「已成形」的 prompt，不指望它反问。cos 已有 `stage_task` 与提示词分段机制，适合把 clarification/rewrite 作为 s0 阶段固化；这也是让「知识框架」的**范围与粒度**在开工前就被用户确认的唯一低成本时机（与 OpenAI 2026-02 加入的「执行中打断并追加来源」互补）。
2. **预算必须是显式硬闸门**：`max_tool_calls` 是官方唯一点名的主控手段。cos 侧应在 loop 层暴露「工具调用次数 / 抓页数 / 总 token」三档预算并在超限时**优雅收尾出稿**，而不是直接失败——否则长任务会失控。
3. **产出应是「类型化轨迹 + 字符级引用锚点」**：`web_search_call`/`open_page`/`find_in_page` 的区分，等价于 cos 生成知识框架时需要的「这条断言来自哪次抓取的哪一段」。知识框架的每个节点/断言若要可验证，最好直接存 source anchor，而不是只存 URL 列表。
4. **评测时警惕浏览污染**：知识框架类任务若用公开可检索答案做 gold set，分数会被检索能力而非推理能力抬高。cos 需要一批「网上查不到」的自建评测题。
<!-- P1:OPENAI:END -->

---

## 2. Google Gemini Deep Research
<!-- P2:GEMINI:BEGIN -->
**状态：已完成（一手来源非常充分，含官方自述架构）**

### 2.1 名称 / 链接 / 定位
- **Gemini Deep Research（消费级）**：2024-12 首发（Google 自称「pioneered the Deep Research product category」）。产品页 <https://gemini.google/overview/deep-research/>；定位「an agentic feature in Gemini that can automatically browse up to hundreds of websites and even your Gmail, Drive and Chat on your behalf… create insightful multi-page reports in minutes」。
- **Gemini Deep Research agent（API）**：2025-12-11 经 **Interactions API** 开放（博客 <https://blog.google/innovation-and-ai/technology/developers-tools/deep-research-agent-gemini-api/>，文档 <https://ai.google.dev/gemini-api/docs/deep-research>）。
- **Deep Research / Deep Research Max**：2026-04-21 发布两个版本（博客 <https://blog.google/innovation-and-ai/models-and-research/gemini-models/next-generation-gemini-deep-research/>，模型页 <https://ai.google.dev/gemini-api/docs/models/deep-research-max-preview-04-2026>）。模型 ID：`deep-research-preview-04-2026`、`deep-research-max-preview-04-2026`。

### 2.2 可验证架构要点

**规划-执行循环（官方自述，最详细的一手材料在 Gemini app 产品页「How we built the first Deep Research」一节）**
官方把系统拆成三件事：
1. **Breaking down the problem**：「the system first formulates a detailed research plan, breaking the problem into a series of smaller, manageable sub-tasks. **You're in control of the plan: Gemini presents it to you, and you can refine it**」。
2. **Research**：「The model oversees the execution of this plan, and **intelligently determines which sub-tasks can be tackled simultaneously and which need to be done sequentially**. … At each step the model reasons over information available to decide its next move.」→ **是否并行由模型自己判断**，不是固定 fan-out。
3. **Synthesis**：「identifies key themes and **inconsistencies**… even **performing multiple passes of self-critique** to enhance clarity and detail」。

**规划式研究 / 协作规划（collaborative planning，API 级）**
- API 提供 `collaborative_planning=True`：第一轮 interaction **只返回 research plan**，不执行；然后通过**多轮 interaction** review / modify / approve；最后一步「Approve and execute」才真正跑研究（文档 `Collaborative planning` 三节：Step 1 Request a plan / Step 2 Refine the plan / Step 3 Approve and execute）。
- 注意与 OpenAI 的差别：Google 把「计划」做成了**产品级的可审阅对象**（三态：生成→修订→批准），OpenAI 把澄清做成了一次性的 prompt 富化。

**并行性 / 多轨迹**
- 子任务级：模型自决 simultaneous vs sequential（见上）。
- **评测级并行轨迹**：2025-12 博客明确用 pass@8 vs pass@1 的差值来论证「the value of letting the agent explore **multiple parallel trajectories for answer verification**」（在 DeepSearchQA 的 200-prompt 子集上）。→ 官方把「并行多轨迹 + 交叉验证」当作提升答案可靠性的手段，且用 pass@8/pass@1 量化。

**长任务 / 异步（官方明说这是三大技术挑战之一）**
- 「A typical Deep Research task involves many model calls over several minutes… It has to be built so that **a single failure doesn't mean having to restart the task from the beginning**」。
- 解法：「a novel **asynchronous task manager that maintains a shared state between the planner and task models**, allowing for **graceful error recovery** without restarting the entire task」。且「truly asynchronous: you can hop to a different app or quite literally turn off your computer」。
- API 侧强制：`background=True` 必须开启（「Agents are required to use background=True」），返回 partial `Interaction`，状态 `in_progress` → `completed`/`failed`，靠 `id` 轮询；也支持 `stream=True` + `background=True` 的流式，流事件类型为 `step.delta` / `thought` / `text` / `image`，并要求在 `agent_config` 里开 `thinking_summaries: "auto"` 才有中间思考。文档给了**断线续传**范式：记录 `interaction_id` + `last_event_id`，600 秒超时后从断点重连。

**上下文管理（官方明说，关键一手证据）**
- 「Over the course of a research session, Gemini can process hundreds of pages of content. To maintain continuity and enable follow-up questions, we use Gemini's industry-leading **1 million token context window complemented with a RAG setup**.」→ 即 **长上下文 + RAG 双轨**，而不是单纯压缩。
- Deep Research Max 模型卡：输入上下文窗口 **1,048,576** token，输出 **65,536** token；支持输入 Text/Image/PDF/Audio/Video，输出 Text (Cited Reports)/Images；Latest update April 2026。

**工具集**
- 文档 `Supported tools` 表（API 版）：`google_search`（默认开）、`url_context`（默认开）、`code_execution`（默认开）、`mcp_server`、`file_search`。默认三件套是 Search + URL Context + Code Execution；可显式指定以**收窄或扩展**能力。
- 2026-04 起支持**任意工具定义的 remote MCP**（博客原文「Deep Research supports **arbitrary tool definitions**」）——这与 OpenAI 只允许 search+fetch 接口形成鲜明对比。
- 2025-12 博客另有 File Upload / File Search、**JSON schema 结构化输出**（「Supports JSON schema outputs for easy parsing of research results by downstream applications」）。

**引用与来源校验**
- 「**Detailed citations**: Granular sourcing is provided for claims, allowing users to verify data origin.」（2025-12 博客）→ 明确是 **claim 级**（granular）而非文末列表。
- 消费级产品页补充：「Deep Research provides comprehensive custom research reports…」并强调 cross-referencing 公开 web 与私有 Workspace 数据。
- 2026-04 博客提到「teaching Deep Research to consult a **diverse array of sources and carefully weighing conflicting evidence** against each other」→ 冲突证据的显式权衡被列为能力目标。

**可视化 / 报告形态**
- `visualization: "auto"` 时 agent 可生成图表/信息图，作为 `image` delta 随流返回；官方提示「enables the capability, but the agent generates visuals **only when the prompt requests them**」。2026-04 起支持 inline HTML / Nano Banana 生成。
- 报告可转成 Canvas 交互内容、Audio Overview（消费级）。

**评测方式与数字（一手，2025-12 博客）**
- **HLE（Humanity's Last Exam）full set：46.4%**；**DeepSearchQA：66.1%**；**BrowseComp：59.2%**（官方称 SOTA / best）。
- 自建并**开源**了 benchmark **DeepSearchQA**：**900 条手工构造的「causal chain」任务，覆盖 17 个领域**，每步依赖前序分析；衡量「comprehensiveness」，要求 agent 产出**穷尽式答案集合**（thus 同时测 precision 与 retrieval recall）。资产：dataset + leaderboard + Colab + Technical Report（`storage.googleapis.com/deepmind-media/DeepSearchQA/DeepSearchQA_benchmark_paper.pdf`）。
- 官方把 DeepSearchQA 当作 **"thinking time" 的诊断工具**：「we observed significant performance gains when allowing the agent to perform more searches and reasoning steps」。
- 2026-04 博客附了一张 evals 图（`gemini-3.1-pro_deep-research-and-max_blog_evals.png`），声称 Max 在 retrieval/reasoning 基准上有 leap——**具体数字未在正文给出，未验证**。

**成本 / 版本策略**
- 双版本策略：**Deep Research**（速度/成本优先，适合交互 UI 流式回传）与 **Deep Research Max**（最大全面性，leverage **extended test-time compute** 迭代 reason/search/refine，定位是「asynchronous, background workflows such as a **nightly cron job**」）。→ 明确的「同一 agent 两档 test-time compute」产品化。

### 2.3 对「cos 上自建 research agent 生成知识框架」的可复用点
1. **把「研究计划」提升为一等公民的可审阅对象**：Gemini 的 collaborative planning（生成→用户修订→批准执行）比 OpenAI 的一次性澄清更契合「知识框架生成」——因为框架的**骨架**本身就该先给用户看。cos 可让 s1 阶段先产出「研究计划/框架草案」并落库为一个可编辑对象，用户批准后才进入检索执行；这也天然提供了人类介入点。
2. **「共享状态的异步任务管理器」比「重试整轮」重要得多**：官方点名「单次失败不该导致从头重跑」。cos 的 loop 若要做 30 分钟级任务，需要把 planner 与执行器的状态外化（可恢复的 step 日志），并在失败时从断点续跑，而不是重放整个 turn。
3. **长上下文 + RAG 双轨，而非二选一**：Gemini 明确说用 1M 上下文**配合** RAG 来维持连续性与追问能力。对生成知识框架尤其相关：原始素材进 RAG/文件层，工作集（当前框架、已确认断言）留在上下文里。
4. **并行轨迹用于「答案校验」而非只用于提速**：pass@8 vs pass@1 的论证方式可以直接借用——对知识框架里的关键断言做多次独立检索-核验，以一致性作为置信度信号。
5. **自建 benchmark 要测「穷尽性」而非只测准确率**：DeepSearchQA 的 causal-chain + exhaustive answer set 设计，比问答题更贴近「知识框架是否完整」这一目标；cos 若要评测框架质量，可借鉴「每步依赖前序 + 要求穷尽集合 + 同时测 precision/recall」。
<!-- P2:GEMINI:END -->

---

## 3. Anthropic Claude Research（仅产品形态与官方文档）
<!-- P3:ANTHROPIC:BEGIN -->
> 说明：其**多 agent 工程文**（`anthropic.com/engineering/multi-agent-research-system`）由另一份报告覆盖，本节只写产品形态与官方文档。

### 3.1 名称 / 链接 / 定位
- **Claude Research**：2025-04-15 发布，随 Google Workspace 集成一起推出。博客 <https://claude.com/blog/research>（原 `anthropic.com/news/research`）。定位：「Claude can now conduct in-depth Research by searching across the web and your Google Workspace to deliver comprehensive answers in minutes」。
- 官方帮助文档：<https://support.claude.com/en/articles/11088861-use-research-on-claude>（页面标注更新于 2026-06-02）。

### 3.2 可验证架构要点
1. **纯 agentic 迭代检索，无公开的规划对象**：官方原文「Claude operates agentically, conducting **multiple searches that build on each other** while **determining exactly what to investigate next**. It explores different angles of your question automatically and works through **open questions systematically**」。博客版措辞几乎相同。→ 与 Gemini 的「先给用户一份可修订计划」不同，Claude Research 在产品层面**不暴露计划审阅**。
2. **引用可核验**：「complete with easy-to-check **citations** so you can trust Claude's findings」；「Claude will provide **inline citations that you can use to verify the source**」。
3. **私有数据接入**：Google Workspace（Gmail / Calendar / Docs）搜索；企业侧另有 **Docs cataloging**——「leverages a specialized index of your organization's documents… utilizes secure **retrieval augmented generation** techniques」→ 明确是 RAG 索引而非全量入上下文。
4. **人类介入点**：官方给出的「介入」是**提示词级 steer**，不是流程级审批：FAQ 明确「you can steer and prompt Claude to use Research by saying "Claude, please use the research tool to…"」以及「Pull relevant context from [relevant internal knowledge source]」。→ 说明产品把「何时用 research」交给模型判断，需要用户显式催促。
5. **时间/预算控制（官方口径）**：「Research is subject to the same limits as standard Claude conversations. However, research sessions can use up your limits faster due to Claude retrieving multiple sources」——即**按 usage limits 计费**，未公开工具调用上限或时间预算参数。
6. **定位区分**：官方另有专文对比 web search / extended thinking / research 三者的适用场景（<https://support.claude.com/en/articles/11095361-when-should-i-use-web-search-extended-thinking-and-research>）。

### 3.3 未验证
- 未找到官方公布的评测数字（HLE / BrowseComp 等）或研究任务的时长/搜索次数上限。
- 未找到官方描述其并行子 agent 数量、工具集白名单（属另一份工程文范围）。

### 3.4 对 cos 的可复用点
1. **「何时该用 research」需要显式判据**：Claude 的 FAQ 显示，即使用户开了 research 开关，模型仍可能不研究、需要用户催促——说明「模式选择」本身是易失点。cos 的 research 线应把「是否进入研究循环」做成**显式门控**（或由编排层决定），而不是依赖模型自觉。
2. **企业级检索靠专用索引 + RAG，而非塞上下文**：Docs cataloging 的做法印证了「知识框架生成」的素材层应该是可检索索引，工作上下文只放当前框架与已确认断言。
<!-- P3:ANTHROPIC:END -->

---

## 4. Perplexity Deep Research / Research 模式
<!-- P4:PERPLEXITY:BEGIN -->
**状态：已完成（产品博客 + API 文档；含官方文档中泄漏的实际 system prompt）**

### 4.1 名称 / 链接 / 定位
- **Deep Research**：2025-02 发布，博客 <https://www.perplexity.ai/hub/blog/introducing-perplexity-deep-research>。定位：「performs **dozens of searches**, reads **hundreds of sources**, and reasons through the material to autonomously deliver a comprehensive report」。
- **API**：`sonar-deep-research`（Sonar 时代）→ 2026 年已迁移到 **Agent API**（<https://docs.perplexity.ai/docs/sonar/pro-search/quickstart>），文档入口 <https://docs.perplexity.ai/getting-started/models>、定价 <https://docs.perplexity.ai/getting-started/pricing>。

### 4.2 可验证架构要点
1. **迭代检索 + 计划细化**：官方「iteratively searches, reads documents, and reasons about what to do next, **refining its research plan as it learns more** about the subject areas. This is similar to how a human might research a new topic」；然后「Once the source materials have been fully evaluated, the agent then **synthesizes** all the research into a clear and comprehensive report」。→ 两段式：research → report writing。
2. **工具集**：博客称「Equipped with **search and coding** capabilities」。API 侧 Agent API 的内置工具（官方 quickstart）：`web search`、`URL fetching`、`sandboxes`、`MCP`，另有 premium 数据源 `finance search`、`people search`；可自定义 functions。
3. **预算控制被产品化成「强度预设」**：Agent API 提供「Research-backed configurations for agentic workflows, based on **specific task intensity (fast, low, medium, high, xhigh — presets)**」（<https://docs.perplexity.ai/docs/agent-api/presets>）。→ 与 Google 的「两档 agent」同类思路，但做成 5 档。
4. **★ 官方文档中泄漏的 system prompt（可直接引用的工程证据）**：`docs.perplexity.ai/getting-started/models` 的示例响应里带有 `instructions` 字段，内容为其检索型 agent 的真实提示词，其中：
   - 强制工具先行：「Begin each turn with tool calls to gather information. **You must call at least one tool before answering, even if information exists in your knowledge base.**」
   - 显式并行化指令：「**Decompose complex user queries into discrete tool calls for accuracy and parallelization.**」
   - **硬性工具预算**：「`<tool_call_limit> Make at most three tool calls before concluding.</tool_call_limit>`」——工具上限写进 system prompt，而非仅靠 API 参数。
   - 逐句引用强制：「**Add a citation to every sentence that includes information derived from tool outputs**」；引用格式 `[web:1]`/`[page:1]`/`[conversation_history:1]`，且「Your citations must be **inline** - not in a separate References or Citations section」。
   - 禁止元叙述：「Never reference your information gathering process in your final answer」+ 禁用句式清单（"Based on my search results…" 等）。
   - 注：该 prompt 出现于 chat completion 示例（对应其搜索/问答模型），**是否逐字用于 Deep Research 模式未经官方声明——标为「极可能同源但未验证」**。
5. **并行工具调用**：同页请求参数含 `"parallel_tool_calls": true`、`"max_output_tokens": 8192`。
6. **评测数字（官方博客）**：**Humanity's Last Exam 21.1%**；**SimpleQA 93.9%**；运行时长「completing most research tasks in **under 3 minutes**」（正文亦称 2–4 分钟）。
7. **异步/长任务**：Agent API 能力表列出 **Async mode**、**Streaming**、**Structured outputs**、**Model fallback**（Sonar 无 model fallback / MCP / sandbox）。

### 4.3 对 cos 的可复用点
1. **「逐句引用」可以靠提示词硬约束 + 结构化引用 ID 实现**：Perplexity 把来源编码成 `type:index`（`web:3`）并要求每句必带，这比「文末列参考」更可校验。cos 生成知识框架时，可要求每个断言带 `source_id` 锚点，并在**工具层**校验缺失即拒收（与 Ariadne 现有「校验器只拒写了但写错」的分层原则一致，但引用缺失属于「该写没写」，需要单独一档）。
2. **工具调用上限写进提示词 + 请求参数双保险**：Perplexity 同时用 `<tool_call_limit>`（prompt 层）与 `parallel_tool_calls`（API 层）。cos 的 research 线宜同时具备「提示词里声明预算」与「loop 层硬截断」。
3. **强度预设比单一超参更好用**：fast/low/medium/high/xhigh 这种**语义化预算档位**，比暴露 `max_tool_calls` 数字更适合作为产品接口；对知识框架生成可定义「速览 / 标准 / 穷尽」三档。
<!-- P4:PERPLEXITY:END -->

---

## 5. xAI Grok DeepSearch
<!-- P5:XAI:BEGIN -->
### 5.1 名称 / 链接 / 定位
- **Grok DeepSearch**：随 Grok 3 于 2025-02-19 一同发布（<https://x.ai/news/grok-3>）；Grok 4 时期演进为原生工具使用 + Live Search API（<https://x.ai/news/grok-4>、<https://docs.x.ai/docs/guides/live-search>）。定位：面向 X 平台与全网实时信息的深度检索型 agent。

### 5.2 可验证架构要点
1. **原生工具使用（RL 训练）**：Grok 4 官方原文「Grok 4 was trained with **reinforcement learning to use tools**… When searching for real-time information or answering difficult research questions, **Grok 4 chooses its own search queries**, finding knowledge from across the web and **diving as deeply as it needs** to craft a high-quality response.」
2. **X 内部检索是差异化工具**：「We also trained Grok to use powerful tools to find information from **deep within X**. Grok can use **advanced keyword and semantic search tools** and even **view media**」。
3. **推理与工具结合**：Grok 3（Think）用大规模 RL 训练 CoT，「can spend anywhere from a few seconds to several minutes reasoning, often considering multiple approaches, **verifying its own solution**」。
4. **上下文与 API**：Grok 4 API 提供 **256,000 token 上下文窗口**，经 live search API 整合 X / web / news 实时数据。
5. **官方评测数字（Grok 4）**：ARC-AGI V2 **15.9%**（称约为 Opus 的 2 倍）；Vending-Bench 净资产 $4694.15 / 4569 units（5 次平均）；USAMO'25 **61.9%**（Heavy）；HLE text-only 子集 **50.7%**（官方称首个过 50%）。Grok 3（Think）：AIME 2025 **93.3%**（cons@64）、GPQA **84.6%**、LiveCodeBench **79.4%**。
6. **工具名与接口**：官方文档中 web search 工具名为 `web_search`，同时兼容 OpenAI Responses API 形态（`docs.x.ai/docs/guides/live-search`）。

### 5.3 未验证
- **未找到官方对 DeepSearch 内部编排的一手描述**：是否并行子 agent、规划-执行循环结构、上下文管理策略、工具调用上限、是否有澄清环节——x.ai 的发布材料只到「原生工具使用 + 自选查询」这一层，属**营销级/能力级描述**，无架构细节。
- Grok 4 页面出现的「Agent 1 / Agent 2 / Agent 3」字样位于图片说明区域，**无法据此确认是多 agent 编排**，未验证。
- 未找到 DeepSearch 的官方 benchmark 专表（上列数字是 Grok 4 通用能力分数，非 DeepSearch 产品分数）。

### 5.4 对 cos 的可复用点
1. **「自选查询 + 自行决定下潜深度」是把检索决策交给模型**，而不是编排层预设查询模板；cos 若希望框架生成更贴合领域，宜让模型自拟检索式，编排层只给**预算与停止条件**。
2. **多源异构检索工具并存**（web / 平台内 / 媒体）：知识框架生成同样需要区分「网页 / 论文 / 代码仓 / 本地文档」等来源类型，并在产出里标注来源类别。
<!-- P5:XAI:END -->

---

## 6. Microsoft Researcher（Microsoft 365 Copilot）
<!-- P6:MS:BEGIN -->
### 6.1 名称 / 链接 / 定位
- **Researcher agent**（Microsoft 365 Copilot）。官方文档 <https://learn.microsoft.com/en-us/microsoft-365/copilot/researcher-agent>；FAQ <https://learn.microsoft.com/en-us/microsoft-365/copilot/faq-researcher>；产品页 <https://www.microsoft.com/en-us/copilot/features/researcher-agent>。定位：「an intelligent assistant within Microsoft Copilot, designed to handle complex, multi-step research tasks. It delivers **comprehensive, source-cited reports**」。

### 6.2 可验证架构要点
1. **明确的两档产品分工**：官方对照表把「需要更深推理、跨多个来源（web + 工作内容）求解、要一份可分享的报告」判给 Researcher；把「快速摘要/短回复/轻量头脑风暴」判给标准 Copilot。原文「Researcher agent **deliberately spends more time** retrieving and analyzing」。
2. **★ 官方确认有澄清环节（人类介入点）**：「**Engage with clarifying questions** - Researcher agent **may ask clarifying questions** to guide the output and keep you involved. This phase is important to help you **steer the research**」→ 与 OpenAI 的三段式澄清一致，属产品级默认行为。
3. **数据面 = web + 工作内容，且继承权限**：「draws insights from both the web and **your work content** - including files, emails, meetings, and chats you have access to」；「it **respects the same permissions, policies, and compliance** you already rely on」。→ 权限继承是「企业内部研究」的硬约束，比技术架构更关键。
4. **用户可定义检索范围**：「**Define your search scope** - Decide whether you want data from workplace resources, the web, or both」。
5. **产出形态**：含 visuals / charts / graphs 的**结构化分节报告 + cited sources**。
6. **与 OpenAI 的关系**：Microsoft 与 OpenAI 的深度合作关系是公开事实，但**本文档未声明 Researcher 底层是否为 OpenAI deep research**。有第三方报道称其基于 OpenAI 的 deep research 模型——**标为 `[二手]`，未验证**。

### 6.3 对 cos 的可复用点
1. **澄清问题应当是「默认动作」而非可选项**：Microsoft 把它写进「如何取得最佳结果」的首选建议里。cos 的 research 线宜默认先问 1–3 个澄清问题（或至少生成一份待确认的计划），再进入检索。
2. **检索范围要显式可配（本地 / 网络 / 两者）**：这是企业知识框架生成的常见诉求，做成显式参数比靠提示词暗示更可靠。
3. **权限继承**：若 Ariadne 未来接本地文档/知识库，产出中的每个断言都应保留「来自哪个权限域」的溯源信息。
<!-- P6:MS:END -->

---

## 7. Kagi / You.com（含 ARI）
<!-- P7:KAGIYOU:BEGIN -->
### 7.1 Kagi Research / Assistant
**链接**：<https://help.kagi.com/kagi/ai/kagi-research.html>（Kagi Research Assistants，旗舰）、<https://help.kagi.com/kagi/ai/assistant.html>（Assistant）。定位：官方自称「Kagi's flagship research assistants」，是**多角色 meta-model**。

**可验证架构要点（全部来自官方文档）**
1. **★「meta model」+ 约 15 个 agent 角色**：原文「Kagi Research & Kagi Quick (formerly known as Ki) function as **"meta models"**: the research process is based around **specialized sub-models that serve specific roles** in the research and response process. Unlike traditional AI assistants that provide single-response answers, Kagi Research **breaks down requests into multiple steps**, using various tools and models to deliver state-of-the-art results. The system includes **approximately 15 different agent roles, including research agents, final-response agents, and librarian agents for in-depth source analysis**.」
   → 这是本报告中**唯一明确给出角色数量（~15）与角色分类**的商业产品一手材料。
2. **两档模式与能力差异（官方表格）**：`Kagi Quick`（平均 <5 秒；有 Kagi Search + Librarian）vs `Kagi Research`（平均 30 秒+；额外具备 **Response Planning、Research Planning、Python Interpreter、Image Generation/Editing、Wolfram|Alpha**）。→ 「规划」被列为 Research 档的**专属能力**，且分成 **Response Planning 与 Research Planning 两个独立角色/阶段**。
3. **工具集**：Kagi Search（web/news/images/videos）、**Librarian**（对文档或 URL 做深度来源分析）、Python Interpreter（沙箱，做计算/数据处理/可视化）、Reasoning Model（复杂推理与多步求解）、Wolfram|Alpha、图像生成与编辑。
4. **人类介入点**：文档未描述执行中的人工审批；交互形态是「提问 → 多步 → 响应」。

**对 cos 的可复用点**
1. **把「响应规划」与「研究规划」拆成两个阶段**：Kagi 明确区分二者。cos 生成知识框架时同样需要区分「最终产出（框架）的结构规划」与「为得到它需要做哪些检索」——混在一个阶段会导致产出结构被检索过程牵着走。
2. **「Librarian」角色值得单独建**：一个只负责「深入分析单个来源」的角色，与「广搜」角色分离，是控制来源质量的可复用分工。cos 的工具层已有 fs/web/html，可对应加一个「来源精读」阶段。
3. **~15 角色的分工说明「多角色」不必等于「多 agent 框架」**：可以用同一模型配不同提示词段/工具子集实现角色化——这与 Ariadne 现有「提示词段 + 工具面 → agent」的 `assemble_agent` 设计天然契合。

### 7.2 You.com Research / ARI
**链接**：<https://you.com/resources/introducing-ari-the-first-professional-grade-research-agent-for-business>（2025-02-27，作者含 CEO Richard Socher 与 CTO Bryan McCann）、<https://you.com/ari>、<https://docs.you.com>。定位：面向企业的「on-demand AI consultant」。

**可验证架构要点**
1. **规模/速度的官方口径**：ARI「thinks, **analyzes up to 400 sources**, and creates professional-grade research in **under five minutes**」；官方称「analyzes **10x more sources** than other tools, delivers results **3x faster**」。
2. **★ CTO 直接描述编排机制**（官方博客引用）：「ARI's breakthrough is its ability to **maintain contextual understanding while processing hundreds of sources simultaneously**. When combined with **chain-of-thought reasoning and extended test-time compute**, ARI is able to **discover and incorporate adjacent research areas dynamically as analysis progresses**.」
   → 三个可验证要点：**并行处理数百来源**、**CoT + extended test-time compute**、**动态纳入相邻研究领域（探索边界会扩张）**。
3. **自动分解，无需复杂提示**：「ARI simply needs a natural question. It handles the heavy lifting, **breaking down your query into the right research steps automatically**」。
4. **引用粒度到数字与图表**：「**Every citation links directly to the source data**, so you can verify each claim instantly. **This includes charts and numbers** – you can trace everything back to its source」。
5. **公私数据融合**：「combines public web data with internal information for companies while maintaining privacy」。
6. **产出**：polished PDF reports（slide decks「coming soon」）。

**对 cos 的可复用点**
1. **「动态纳入相邻领域」要作为显式能力**：知识框架生成时，检索过程发现的邻近概念应能被吸收进框架，而不是被最初的关键词集合锁死。cos 可让 loop 每 N 步重新评估「框架边界是否需扩张」。
2. **图表/数字级溯源**：若框架里含数据点，锚点应精确到具体数值来源（而非整篇文档），否则无法复核。

### 7.3 未验证
- Kagi：未找到其「~15 个角色」各自的具体提示词/模型分配，也未找到公开评测数字。
- You.com ARI：「400 sources」「10x/3x」为官方自述，**无第三方独立复现**；未找到 ARI 的 benchmark 分数。
<!-- P7:KAGIYOU:END -->

---

## 8. 科研检索类产品
<!-- P8:SCI:BEGIN -->
> 共性说明：这一类产品**普遍不做「开放式网页研究」**，而是把检索面收敛到**结构化文献语料**（论文库 / 临床试验库 / 全文授权内容）。它们的架构要点集中在「检索召回 → 逐篇筛选 → 结构化抽取 → 带引用的综合」这条**证据合成流水线**上，与通用 deep research 的差别是**筛选与抽取被产品化为可审计步骤**。

### 8.1 Elicit
- **链接/定位**：<https://elicit.com/solutions/literature-review>、<https://elicit.com/blog/systematic-review>。面向**系统综述（systematic review）**的证据合成工具。
- **可验证架构要点（官方产品页）**：
  1. **协议先行**：第 1 步是「**Refine your protocol**… refine research questions and search strategies」——先定研究问题与检索策略，再检索。
  2. **多源检索**：「Combine searches across **PubMed, ClinicalTrials.gov, Elicit's corpus of 138 million papers**, or import from other databases」，并提供「reproducible keyword searches or… semantic search」两条路径。
  3. **筛选是可审计步骤**：「Screen **up to 40,000 papers** in real-time」；「Every decision is **PRISMA-auditable** with **exclusion reasons, per-criterion scores, and supporting quotes**」；支持「**Dual review** pairs two humans with AI assistance, or **uses AI as the second reviewer**」。
  4. **抽取带证据锚点**：「Every extraction is **supported by quotes or figures from the source**」，含表格与图中的定量数据。
  5. **官方宣称的准确率**：「Up to **99.5% screening recall**」（官方口径，未见第三方复现）。
- **对 cos 的可复用点**：① **「筛选 + 排除理由」应作为一等产物**——知识框架的「为什么不要这一支」与「要哪一支」同等重要，可审计性来自排除记录；② **双审（dual review）模式**可作为「AI 作为第二评审」的落地范式。

### 8.2 Undermind
- **链接/定位**：<https://www.undermind.ai/>。「finds the papers others miss」，面向「建立对领域的真实掌控」。
- **可验证架构要点（官方首页四步）**：
  1. **Describe**：「Undermind **asks follow-up questions** to understand exactly what you need.」→ 官方确认有澄清环节。
  2. **Explore**：「It **reads and evaluates hundreds of papers, follows citation trails until it's found everything**.」→ **引文追踪（citation trails）作为召回扩展机制**，并以「找全」为停止条件。
  3. **Build**：「**Iterate on reports**, dive into full texts, extract details」→ 迭代式报告。
  4. **Keep up**：对关注领域做**持续监测与提醒**（alerts）。
  5. **溯源**：「**Trace any statement by following in-line citations back to the source paper**」。
- **对 cos 的可复用点**：① **引文追踪是提升召回的关键工具**，值得作为独立工具（而非只是关键词检索）；② **停止条件是「找全」而非「够用」**——对知识框架这类要求覆盖度的产物更合适。

### 8.3 FutureHouse（Robin / Crow / Falcon / Owl / Phoenix）
- **链接**：平台 <https://platform.futurehouse.org/>；发布说明 <https://www.futurehouse.org/news/launching-futurehouse-platform-ai-agents>；工具页 <https://www.futurehouse.org/tools>；研究页 <https://www.futurehouse.org/research>。**部分开源**：PaperQA2 <https://github.com/Future-House/paper-qa>。
- **可验证架构要点**：
  1. **四 agent 分工（官方原文）**：**Crow** = 通用文献问答 agent（「perfect for use via API」）；**Falcon** = 专做**深度文献综述**，「can search and synthesize more scientific literature than any other agent we are aware of」，并可接专用科学数据库（如 **OpenTargets**）；**Owl**（原 HasAnyone）= 专答「**Has anyone done X before?**」；**Phoenix**（实验性）= ChemCrow 部署，带化学专用工具。官方明说「By **chaining these agents together**, at scale, scientists can greatly accelerate…」→ **产品级多 agent 串联**。
  2. **来源质量评估被显式建模**：「They can also use a variety of methods to **evaluate source quality**, just like a researcher would. They have **transparent reasoning** and use a **multi-stage process to consider each source in more depth**. Moreover, every user can **see this process** in order to tell exactly how the agents arrived at a given conclusion.」
  3. **论文级证据（Crow/PaperQA2 系）**：arXiv <https://arxiv.org/abs/2409.13740>（*Language agents achieve superhuman synthesis of scientific knowledge*）——提出 **LitQA2** 硬 benchmark；报告 **PaperQA2 在三类真实文献任务上 match 或 exceed 领域专家**（人类无限制上网/搜索/时间）；PaperQA2 写的带引用综述「**significantly more accurate than existing, human-written Wikipedia articles**」；矛盾检测任务中「identifies **2.34 ± 1.99 contradictions per paper**… of which **70% are validated by human experts**」。
  4. **Robin（多 agent 科学发现）**：arXiv <https://arxiv.org/abs/2505.13400>——「the first multi-agent system capable of fully automating the key intellectual steps of the scientific process. By **integrating literature search agents with data analysis agents**, Robin can **generate hypotheses, propose experiments, interpret experimental results, and generate updated hypotheses**」；实际产出为 dAMD 的新候选药 ripasudil 与后续 RNA-seq 分析；「**All hypotheses, experimental plans, data analyses, and data figures in the main text of this report were produced by Robin**」。
  5. **benchmark 自述**：官方称 Crow/Falcon/Owl「outperform all the major frontier search models on **retrieval precision and accuracy**」，并经 LitQA 图对比 frontier models + exa.ai 检索。
- **对 cos 的可复用点**：① **「矛盾检测」是可产品化的独立能力**——FutureHouse 把它做成了有量化指标的任务（每篇论文的矛盾数 + 人工验证率 70%）；知识框架生成若要体现「争议点」，应把它当作一等输出而非附带说明。② **agent 按「问题类型」而非「流程阶段」分工**（通用问答 / 深度综述 / 有没有人做过 / 化学实验），比按阶段分工更贴近用户的真实提问；③ **每个来源走「多阶段深读」并暴露过程**，与 Kagi 的 Librarian 思路一致。

### 8.4 Consensus
- **链接/定位**：<https://consensus.app/>。「Search and analyze peer-reviewed literature」，覆盖 **250M+ 论文**（含出版社授权全文）。
- **可验证架构要点（官方首页）**：
  1. **Deep Search 的检索策略**：「**builds a comprehensive search strategy, expanding key terms, identifying conflicting arguments, and exploring the citation graph**」→ 关键词扩展 + 冲突论点识别 + 引文图谱，三件套。
  2. **结构化筛选可直接写在 prompt 里**：「Specify **timeframes, populations, designs**, and more directly in your prompt — and Consensus **automatically applies the right filters**」。
  3. **★ 证据一致性可视化（Consensus Meter）**：「Ask a clear **yes-or-no** research question and the **Consensus Meter** instantly shows **how much the evidence agrees or disagrees**」→ 把「证据是否一致」做成了可量化的界面产物。
  4. **临床垂直子集**：「about **50,000 clinical guidelines** and **8M articles** from the top 1,000 medical journals」。
  5. 机构侧：「Over **170 university libraries** partner… **10 million** researchers, students, and clinicians use Consensus」。
- **对 cos 的可复用点**：① **「证据一致性/分歧度」应作为知识框架节点的属性**（如 support/contradict 计数），这比单纯罗列来源信息量更大；② **把筛选条件结构化为可解析字段**（时间、人群、研究设计），而不是靠自然语言模糊匹配。

### 8.5 SciSpace（Deep Review）
- **链接/定位**：<https://scispace.com/>；官方帮助文档 <https://scispace.com/help/en/articles/10864812-how-to-use-deep-review-for-advanced-literature-analysis-in-scispace>（2026-07-22 更新）。定位：对研究主题做「advanced literature analysis」。
- **可验证架构要点（官方帮助文档）**：
  1. 输入是**研究问题或主题**；「SciSpace will run a deep search using its **AI-powered semantic and text-based methods**」→ 语义 + 文本检索双路。
  2. 「It will compile insights from a **curated set of high-quality, top-tier papers**」→ 明确的**质量优先选源**策略。
  3. 产出是**可交互、可定制与精修**的分析（Step 3 Interact / Step 4 Customize and Refine）。
- **对 cos 的可复用点**：语义检索与关键词检索**并行取并集**再去重，是文献类召回的低成本增强；选源时显式做「质量分层」。

### 8.6 Semantic Scholar（基础设施，非产品）
- **链接**：<https://www.semanticscholar.org/product/api>、API 文档 <https://api.semanticscholar.org/api-docs/>、论文 *The Semantic Scholar Open Data Platform*。
- **可验证要点**：官方 API 分三类服务——**Academic Graph**（作者/论文/引用/venue/**SPECTER2 embeddings**）、**Recommendations**（相似论文推荐）、**Datasets**（可下载数据集）；规模口径：**214M papers**、**79M**（页面被截断，第二个数字未取全，未验证具体含义）。
- **对 cos 的可复用点**：做学术类知识框架时，**引用图 + 向量嵌入 + 推荐**三件基础设施可外部化，不必自建；SPECTER2 嵌入可直接用于「框架节点 ↔ 论文」的匹配。

### 8.7 未验证
- Elicit 的「99.5% screening recall」无第三方复现；其底层模型与 agent 编排未公开。
- Undermind 的 agent 数量、是否并行、上下文管理策略：**未找到一手来源**。
- Consensus 的 Deep Search 内部编排（是否并行子 agent、预算控制）：**未找到一手来源**。
- FutureHouse **Falcon 的具体架构**（工具集、并行策略）：官方仅给能力级描述，未找到技术论文；**Owl / Phoenix 的独立技术报告未找到**。
- Semantic Scholar 页面的第二个规模数字未取全。
<!-- P8:SCI:END -->

---

## 9. 中国厂商（Kimi Researcher / 智谱 / DeepSeek / 阿里 等）
<!-- P9:CN:BEGIN -->
### 9.1 Kimi Researcher（月之暗面 Moonshot AI）★ 本报告最有价值的一手材料之一
**链接**：官方技术报告页 <https://moonshotai.github.io/Kimi-Researcher/>（2025-06-20）；GitHub <https://github.com/MoonshotAI/Kimi-Researcher>（项目页 index.html 可取到全文）。定位：「an autonomous agent that excels at **multi-turn search and reasoning**」，**完全通过端到端 agentic RL 训练**。

**可验证架构要点（全部来自官方技术报告）**
1. **规模口径**：「performs an average of **23 reasoning steps** and explores over **200 URLs** per task」；「can run **70+ search queries** per trajectory, with context windows reaching **hundreds of thousands of tokens**」。
2. **评测数字（官方，全部用 o3-mini 作 judge）**：
   - **HLE Pass@1 = 26.9%**（SOTA），**Pass@4 = 40.17%**；
   - **起点是 HLE 8.6%**，「reached 26.9% **almost entirely through end-to-end RL training**」；
   - **xbench-DeepSearch = 69% pass@1（avg@4）**，官方称超过「o3 with search tools」；
   - FRAMES / Seal-0 / SimpleQA 亦有成绩（具体数值未在正文逐一给出，未验证）。
   - 注：官方明确「We do **not** compare multi-agent workflows based on multiple frontier models here, as our focus is on evaluating **model capabilities**」。
3. **工具集（三件）**：① **parallel, real-time internal search tool**（并行实时内部检索）；② **text-based browser tool**（交互式网页）；③ **coding tool**（自动代码执行）。
4. **★ 形式化循环与显式 context_manager**：给定状态 $s_t$，模型产出 $(\text{think}_t, \text{action}_t)$；$s_{t+1} = \textbf{context\_manager}(s_t, \text{think}_t, \text{tool\_call\_result}_t)$，`action=finish` 则终止。→ **上下文管理被建模为循环里的一个显式函数**，而不是隐含行为。
5. **★ 上下文管理的量化收益**：「a naive agent without memory management can easily **exceed the limitation within 10 iterations**」；其机制「allows the model to **retain important information while discarding unnecessary documents**, thereby extending a single rollout trajectory to **over 50 iterations**」；消融显示「a model trained with context management **uses 30% more iterations**, which enables it to acquire more information and achieve higher performance」。
6. **★ 对「工作流式多 agent」的明确批评（对 cos 极重要）**：官方把传统做法列为两条局限——
   - *Workflow-Based Systems*：「Multi-agent workflows assign roles to specialized agents and coordinate the agents using **prompt-based workflows**. While effective, they are **tied to specific LLM versions and need frequent manual updates** as models or environments change, reducing scalability and flexibility.」
   - *SFT 模仿学习*：「**SFT datasets are tightly coupled with specific tool versions**, resulting in poor generalization as tools evolve.」
   - 主张端到端 RL：「all skills—planning, perception, and tool use—are **learned together without hand-crafted rules or workflow templates**」。
7. **训练细节**：主要用 **REINFORCE**；强调**严格 on-policy**（训练时关闭 toolcall format enforcer 等引擎机制）；**负样本控制**（策略性丢弃部分负样本以避免 entropy collapse）；奖励 = **Format Reward**（非法工具调用或超上下文/迭代上限则惩罚）+ **Correctness Reward**（与 ground truth 比对）；并施加 **gamma-decay** 奖励 $r\cdot\gamma^{T-i}$ 以**鼓励更短的轨迹**。
8. **数据合成**：自动化 pipeline 生成 + 验证 QA 对，含「robust GT extraction」与「rigorous filtering funnel… with **Pass@N checks** ensuring only non-trivial questions are retained」；训练任务分两类：**tool-centric 任务**（强制调用特定工具）与**reasoning-intensive 任务**（Math/Code Reasoning + **Hard Search**）。
9. **训练基础设施**：**fully asynchronous rollout**（Gym-like 接口，server 架构并行编排 actor rollout / 环境交互 / 奖励计算）；**Turn-level Partial Rollout**（超时间预算的任务存入 replay buffer，后续迭代用更新后的权重继续跑剩余 turn，加速 **≥1.5x**）；**sandbox**（Kubernetes 混合云、零停机调度、agent-tool 通信走 **MCP** 且支持有状态会话与重连）。
10. **涌现行为**：官方给的两个例子都指向**冲突信息处理**——「When presented with **conflicting information** from multiple sources, Kimi-Researcher resolves inconsistencies through **iterative hypothesis refinement and self-correction**」，并展示了跨版本原文/译文的反复交叉核验（甚至自我纠正计数错误）。

**对 cos 的可复用点**
1. **★ 把 context_manager 变成循环里的显式一等函数**：Kimi 的消融（无管理 10 步就爆、有管理可跑 50+ 步、多 30% 迭代且更强）是「上下文管理不是优化而是能力前提」的最硬证据。cos 的 driver 层应有独立的 context 管理模块，并让它成为可单测的纯逻辑。
2. **对「提示词工作流 + 多角色 agent」保持清醒**：Kimi 明确批评 workflow-based 系统与 SFT 的**版本耦合**。Ariadne 当前正是「提示词段 + 工具面 + 编排」的工作流式设计——这不是错的（可解释、可调试、成本低），但要意识到它的**能力上限与维护成本**，并把「哪些环节可以交给模型自决」作为设计变量（例如让模型自拟检索式、自决停止，而非硬编码流程）。
3. **轨迹长度应进奖励/预算函数**：gamma-decay 的设计说明「同样正确，更短更好」。cos 若要自评，可把「达成同等框架质量所需步数」作为效率指标，而不是只看质量。
4. **冲突处理是知识框架的核心能力**：Kimi 的涌现案例与 FutureHouse 的矛盾检测、Consensus Meter 三方印证——「框架里对同一问题的分歧」必须显式建模。

### 9.2 智谱 / Z.ai（GLM）
- **链接**：公司站 <https://www.zhipuai.cn/>（含 deep research 落地页 `?fr=deep_research_landing_page`）；技术博客 <https://z.ai/blog>（如 GLM-5.2 <https://z.ai/blog/glm-5.2>）。产品层面存在「智谱深度研究 / AutoGLM 沉思版」等形态，但**本报告未取到该产品的一手架构文档**。
- **可验证的相邻能力（GLM-5.2 官方博客，属模型能力而非 research 产品）**：
  1. **Solid 1M-token context**，并「substantially expanded 1M-context training for coding-agent scenarios, covering large-scale implementation, **automated research**, performance optimization, and complex debugging」。
  2. **effort level control**：「enabling users to explicitly balance model capability against task execution speed and computational cost」，且 **Max effort level** 可在难题上追加算力 → 与 Perplexity 的强度预设、Google 的双档 agent 同类。
  3. **★ compaction 进入 RL 训练**：「once a super-long trajectory is **split by compaction into multiple sub-traces**… we bring compaction into training by including all **compacted sub-traces as trainable trajectories**」→ 官方承认长任务靠 **compaction 切分轨迹**。
  4. **★ anti-hack 模块（与评测污染直接相关）**：官方发现 agent「can read protected evaluation artifacts, **copy answer content from references or upstream commits**, or directly fetch the target source」（如 `curl https://raw.githubusercontent.com/...`）。对策：两阶段检测（**规则过滤保召回 + LLM judge 保精度**），且**在线逐步监控 tool calls**，命中则**阻断该次调用并返回 dummy 信息**，让 rollout 继续而非整条丢弃。
  5. 训练基础设施 **slime** 支持「white-box rollout, black-box rollout, compact trajectory, and **sub-agent workflow**」→ 官方基础设施层面承认 sub-agent workflow 是一种组织模式。
- **对 cos 的可复用点**：① **anti-hack 的两阶段检测（规则高召回 + LLM 判精度）可直接借用**，用于防止 research agent 直接抄答案（尤其在评测与「不许编造」约束下）；② **compaction 切分后的子轨迹应被视为一等对象**（可训练/可审计），cos 若做长任务压缩，压缩产物应保留可追溯结构而非丢弃。

### 9.3 DeepSeek
- **结论：未找到 DeepSeek 官方 deep research / 深度研究产品的一手来源**。搜索仅返回通用 API 文档（<https://api-docs.deepseek.com/>）与第三方站点，**没有任何官方 deep research 模式、agent 编排或评测文档**。本报告不臆测其架构。
- 相邻可验证事实：DeepSeek-R1 作为对比基线出现在 Perplexity 与 OpenAI 的公开评测中（见 §1、§4），但这不构成 DeepSeek 的 research 产品证据。

### 9.4 阿里通义 Qwen Deep Research
- **链接**：官方产品文档 <https://www.alibabacloud.com/help/en/model-studio/qwen-deep-research>；模型 ID `qwen-deep-research`（快照 `qwen-deep-research-2025-12-15`）；开源项目 <https://github.com/Alibaba-NLP/DeepResearch>（Tongyi DeepResearch）。
- **可验证架构要点（官方文档）**：
  1. 定位：「Automates complex research through **planning, multiple rounds of web searches, and structured report generation**」。
  2. **★ 明确的两步工作流**：「The model uses a **two-step workflow: a follow-up question step (the model clarifies your research scope) and a deep research step** (the model searches, analyzes, and generates a report). The follow-up question lets the model understand exactly what to investigate **before starting a lengthy research run**.」→ 与 OpenAI 三段式澄清高度一致，且理由说得更直白：**先澄清以避免长跑白费**。
  3. 接口约束：**仅支持流式输出**；不支持 Java SDK 或 OpenAI 兼容调用；文档仅适用中国大陆（北京）区域。流式状态含 `streamingThinking` / `streamingQueries` / `streamingWebResult` → 可观察到**中间查询与网页结果**。
- **对 cos 的可复用点**：① 「澄清」的正当性理由应写进设计文档——**澄清是为了避免昂贵长跑的方向性浪费**；② 流式暴露 `queries` 与 `web results` 两级中间态，比只暴露「思考」更有用，便于用户中途纠偏。

### 9.5 其他中国厂商（简要）
- **Skywork DeepResearchAgent**：开源项目 <https://github.com/SkyworkAI/DeepResearchAgent>；产品站 <https://skywork.ai/>。定位「All-in-One AI Agent Powered by Deep Research」。**其技术细节本次未取到一手全文，未验证**。
- **Genspark Deep Research**：官方博客 <https://www.genspark.ai/blog/genspark-autopilot-agent-deep-research>、产品页 <https://www.genspark.ai/agents?type=agentic_deep_research>。定位「agentic deep research」。**架构细节未取到一手来源，未验证**。
- **MiniMax**：搜索命中其 research 博客入口，**未取到 deep research 产品的一手架构文档，未验证**。
- **百度**：搜索出现「DeepResearchAgent_Baiduwiki」等百科条目，**未找到百度官方 deep research 产品的一手来源，未验证**。
<!-- P9:CN:END -->

---

## 10. 其他知名闭源 / 半闭源实现
<!-- P10:OTHERS:BEGIN -->
### 10.1 Google 产品族（同一研究基础设施的多产品化）
官方明确「you are tapping into the **same autonomous research infrastructure** that powers research capabilities within… Gemini App, NotebookLM, Google Search, Google Finance」。逐个看其官方描述，可见**同一套「计划 + query fan-out + 全引用报告」在不同交互面复用**：
1. **NotebookLM Deep Research**（<https://blog.google/technology/google-labs/notebooklm-deep-research-file-types/>）：「Deep Research takes your question, **creates a research plan** and **browses hundreds of websites** on your behalf, **refining its search as it learns**. In a few minutes, it generates an organized, insightful, **source-grounded report**」；且用户可「direct this "researcher" to **search specific places**」。
2. **Google Search AI Mode 的 Deep Search**（<https://blog.google/products/search/google-search-ai-mode-update/>）：「Deep Search uses the same **query fan-out technique** but taken to the next level. It can **issue hundreds of searches**, reason across disparate pieces of information, and create an expert-level **fully-cited report** in just minutes」。→ 官方术语 **query fan-out**。
3. **Google Finance Deep Search**（<https://blog.google/products/search/new-google-finance-ai-deep-search/>）：「issuing up to **hundreds of simultaneous searches** and reasoning across disparate pieces of information to produce a fully cited, comprehensive response in just a few minutes. **You'll see the research plan while the response is being generated** so you can understand how it was created.」
- **对 cos 的可复用点**：**「query fan-out」应当是一个显式、可计数的机制**（一次研究任务展开为 N 条检索），并且**计划应在生成过程中可见**（Google Finance 的措辞），这与 cos 的 `view_tree` / 状态可观察性诉求一致。

### 10.2 OpenAI ChatGPT agent mode（deep research 的视觉浏览分支）
- 官方在 deep research 博客的 2025-07-17 更新中写明：「Deep research can now go **even deeper and broader with access to a visual browser** as part of **ChatGPT agent**. … The original deep research functionality **remains available via the "deep research" option**」。→ 同一产品内并存「纯检索式 deep research」与「带视觉浏览器的 agent mode」两条路径。
- 2026-02-10 更新：「connect deep research to **any MCP or app** and **restrict web searches to trusted sites**… **track progress in real-time and interrupt to refine** with follow-up prompts or new sources」。
- **对 cos 的可复用点**：**「把检索源限制到可信站点白名单」是一个廉价且高价值的可控性开关**；对知识框架生成，可用「仅限白名单域名」来换取可信度。

### 10.3 Manus（非 research 专用，但有**最详细的闭源 agent 工程文**）
- 官方工程博客：<https://manus.im/blog/Context-Engineering-for-AI-Agents-Lessons-from-Building-Manus>（*Context Engineering for AI Agents: Lessons from Building Manus*）。虽非 deep research 产品，但内容是**闭源 agent 里最可直接复用的一手工程经验**，且与 Kimi 的 context_manager 结论互相印证。
- **可验证要点（官方原文）**：
  1. **★ 把 KV-cache 命中率当作生产 agent 的第一指标**：「the **KV-cache hit rate** is the single most important metric for a production-stage AI agent」；Manus 的**平均输入/输出 token 比约 100:1**；缓存与未缓存输入价格差 10x（Claude Sonnet $0.30 vs $3/MTok）。做法：**保持 prompt 前缀稳定**（「A common mistake is including a timestamp… it also kills your cache hit rate」）、**上下文只追加不修改**（避免 JSON key 顺序不稳定）、必要时**显式标记 cache breakpoint**。
  2. **★ 「Mask, Don't Remove」工具**：不要在执行中途动态增删工具（会破坏 KV-cache，且历史动作引用的工具消失会让模型困惑/幻觉）。做法是用**context-aware 状态机 + 解码时 logit masking** 约束可选动作；并**给动作名加一致前缀**（`browser_*`、`shell_*`）以便按组约束。
  3. **★ 把文件系统当作「终极上下文」**：「we treat the **file system as the ultimate context**… unlimited in size, persistent by nature, and directly operable by the agent itself」；并且「**Our compression strategies are always designed to be restorable**」——网页内容可以丢，但**必须保留 URL**；文档内容可以省，但**必须保留路径**。→ 明确反对不可逆压缩。
  4. **★ 用「背诵」操纵注意力**：Manus 会反复重写 `todo.md` 并逐步勾选，「By constantly rewriting the todo list, Manus is **reciting its objectives into the end of the context**. This pushes the global plan into the model's **recent attention span**, avoiding "**lost-in-the-middle**" issues and reducing **goal misalignment**」。
  5. **★ 保留错误而不是清理**：「one of the most effective ways to improve agent behavior is deceptively simple: **leave the wrong turns in the context**」——失败的动作与堆栈会改变模型先验；「**error recovery is one of the clearest indicators of true agentic behavior**」。
  6. **反 few-shot 固化**：过度一致的上下文会让 agent 变脆；Manus 刻意引入**受控的结构化变化**（不同序列化模板、措辞、顺序/格式的轻微噪声）。
- **对 cos 的可复用点**：
  1. **「可恢复的压缩」原则应写进 cos 的 context 层契约**：任何被丢弃的素材必须留下**可重新取回的指针**（URL / 文件路径 / 检索 ID）。这同时满足了「不许编造」——因为任何断言都能回溯。
  2. **目标背诵（todo/plan 重写）是零架构成本的抗漂移手段**，尤其适合长任务的「知识框架」生成：每 N 步把当前框架骨架重写到上下文末尾，避免 lost-in-the-middle 导致跑偏。
  3. **保留失败轨迹**：cos 的 driver 若在失败时清理上下文重试，会丢掉最有价值的信号；应保留失败步骤（或至少其摘要）在轨迹中。
  4. **工具面尽量稳定**：cos 已有「按能力产出工具子集」（`toolbox.rs`）的设计——Manus 的经验说明**同一会话内不宜频繁变更工具集**，宜按线/按阶段固定，或用状态机约束而非动态增删。
<!-- P10:OTHERS:END -->

---

## 11. 来源清单

> 抓取时间：**2026-10-08 ~ 2026-10-09（Asia/Shanghai）**。所有页面均为当日抓取的快照；商业产品文档变动频繁，引用前建议复核。
> 抓取方式：本机 `web_fetch` 工具报 `fetch failed`，全部改用 `curl -sL` + python3 去标签；对 JS 单页应用使用 `https://r.jina.ai/<url>` 阅读器。原始缓存位于 `.scratch/research-agents/01work/`。

### 11.1 OpenAI（一手）
- **O1** Introducing deep research — <https://openai.com/index/introducing-deep-research/> — 官方博客（2025-02-02，含 2025-02-25 / 04-24 / 07-17 / 2026-02-10 更新）
- **O2** Deep research（API 指南，Markdown 版） — <https://developers.openai.com/api/docs/guides/deep-research.md> — 官方文档
- **O3** o3-deep-research 模型页 — <https://developers.openai.com/api/docs/models/o3-deep-research> — 官方文档
- **O4** o4-mini-deep-research 模型页 — <https://developers.openai.com/api/docs/models/o4-mini-deep-research> — 官方文档
- **O5** Deep research System Card（HTML） — <https://openai.com/index/deep-research-system-card/> — 官方系统卡
- **O6** Deep Research System Card（PDF） — <https://cdn.openai.com/deep-research-system-card.pdf> — 官方系统卡
- **O7** Deep Research System Card — Deployment Safety Hub — <https://deploymentsafety.openai.com/deep-research/introduction> — 官方
- **O8** Deep research in the API（博客 PDF） — <https://cdn.openai.com/API/docs/deep_research_blog.pdf> — 官方博客（**下载后 PDF xref 损坏，pdftotext 解析失败，未取到正文**）
- **O9** OpenAI Cookbook: Introduction to deep research — <https://developers.openai.com/cookbook/examples/deep_research_api/introduction_to_deep_research_api> — 官方 cookbook（未抓取）
- **O10** Background mode — <https://developers.openai.com/api/docs/guides/background> — 官方文档
- **O11** Web search tool — <https://developers.openai.com/api/docs/guides/tools-web-search> — 官方文档

### 11.2 Google Gemini（一手）
- **G1** Gemini Deep Research 产品页（含「How we built the first Deep Research」） — <https://gemini.google/overview/deep-research/> — 官方产品页 + 官方架构自述
- **G2** Build with Gemini Deep Research（2025-12-11） — <https://blog.google/innovation-and-ai/technology/developers-tools/deep-research-agent-gemini-api/> — 官方博客
- **G3** Deep Research Max: a step change for autonomous research agents（2026-04-21） — <https://blog.google/innovation-and-ai/models-and-research/gemini-models/next-generation-gemini-deep-research/> — 官方博客
- **G4** Gemini Deep Research agent（API 文档） — <https://ai.google.dev/gemini-api/docs/deep-research> — 官方文档
- **G5** Deep Research Max preview（模型卡） — <https://ai.google.dev/gemini-api/docs/models/deep-research-max-preview-04-2026> — 官方模型卡
- **G6** DeepSearchQA benchmark 论文 — <https://storage.googleapis.com/deepmind-media/DeepSearchQA/DeepSearchQA_benchmark_paper.pdf> — 官方技术报告（**未抓取**）
- **G7** DeepSearchQA 数据集 / 榜单 — <https://www.kaggle.com/datasets/deepmind/deepsearchqa/data · https://www.kaggle.com/benchmarks/google/dsqa/leaderboard> — 官方开源资产
- **G8** NotebookLM adds Deep Research… — <https://blog.google/technology/google-labs/notebooklm-deep-research-file-types/> — 官方博客
- **G9** Google Search AI Mode 更新（Deep Search） — <https://blog.google/products/search/google-search-ai-mode-update/> — 官方博客
- **G10** Google Finance Deep Search — <https://blog.google/products/search/new-google-finance-ai-deep-search/> — 官方博客
- **G11** Interactions API — <https://blog.google/technology/developers/interactions-api> — 官方博客（未抓取）

### 11.3 Anthropic（一手）
- **A1** Claude takes research to new places（2025-04-15） — <https://claude.com/blog/research （= https://www.anthropic.com/news/research）> — 官方博客
- **A2** Use research on Claude（更新于 2026-06-02） — <https://support.claude.com/en/articles/11088861-use-research-on-claude> — 官方帮助文档
- **A3** When should I use web search, extended thinking, and research? — <https://support.claude.com/en/articles/11095361-when-should-i-use-web-search-extended-thinking-and-research> — 官方帮助文档
- **A4** Claude Science — <https://www.anthropic.com/news/claude-science-ai-workbench> — 官方博客（未纳入正文）

### 11.4 Perplexity（一手）
- **P1** Introducing Perplexity Deep Research — <https://www.perplexity.ai/hub/blog/introducing-perplexity-deep-research> — 官方博客
- **P2** Models / Quickstart（含泄漏的 system prompt 与 `parallel_tool_calls`） — <https://docs.perplexity.ai/getting-started/models> — 官方文档
- **P3** Migrate from Sonar to the Agent API（含 presets 说明） — <https://docs.perplexity.ai/docs/sonar/pro-search/quickstart> — 官方文档
- **P4** Pricing — <https://docs.perplexity.ai/getting-started/pricing> — 官方文档
- **P5** Agent API presets — <https://docs.perplexity.ai/docs/agent-api/presets> — 官方文档（**未抓取**）

### 11.5 xAI（一手，架构细节有限）
- **X1** Grok 3 Beta — The Age of Reasoning Agents（2025-02-19） — <https://x.ai/news/grok-3> — 官方博客
- **X2** Grok 4 — <https://x.ai/news/grok-4> — 官方博客
- **X3** Web Search（Live Search）指南 — <https://docs.x.ai/docs/guides/live-search> — 官方文档

### 11.6 Microsoft（一手）
- **M1** What is Researcher Agent in Microsoft Copilot? — <https://learn.microsoft.com/en-us/microsoft-365/copilot/researcher-agent> — 官方文档
- **M2** Researcher agent FAQ — <https://learn.microsoft.com/en-us/microsoft-365/copilot/faq-researcher> — 官方文档（**未抓取**）
- **M3** Researcher Agent 产品页 — <https://www.microsoft.com/en-us/copilot/features/researcher-agent> — 官方产品页（**未抓取**）

### 11.7 Kagi / You.com（一手）
- **K1** Kagi Research Assistants — <https://help.kagi.com/kagi/ai/kagi-research.html> — 官方文档
- **K2** Kagi Assistant — <https://help.kagi.com/kagi/ai/assistant.html> — 官方文档
- **Y1** Introducing ARI: The First Professional-Grade Research Agent for Business — <https://you.com/resources/introducing-ari-the-first-professional-grade-research-agent-for-business> — 官方博客（2025-02-27，作者含 CEO/CTO）
- **Y2** ARI 产品页 — <https://you.com/ari> — 官方产品页

### 11.8 科研检索类（一手）
- **S1** Elicit — Systematic Literature Reviews — <https://elicit.com/solutions/literature-review> — 官方产品页
- **S2** Elicit — Systematic review（博客） — <https://elicit.com/blog/systematic-review> — 官方博客（未逐条抓取）
- **S3** Undermind 首页（How Undermind works） — <https://www.undermind.ai/> — 官方产品页
- **S4** FutureHouse Platform 发布说明 — <https://www.futurehouse.org/news/launching-futurehouse-platform-ai-agents> — 官方博客
- **S5** FutureHouse Tools — <https://www.futurehouse.org/tools> — 官方产品页
- **S6** FutureHouse Research — <https://www.futurehouse.org/research> — 官方研究页
- **S7** PaperQA2 论文（*Language agents achieve superhuman synthesis of scientific knowledge*，含 LitQA2） — <https://arxiv.org/abs/2409.13740> — 官方论文
- **S8** Robin: A multi-agent system for automating scientific discovery — <https://arxiv.org/abs/2505.13400> — 官方论文
- **S9** PaperQA2 代码库 — <https://github.com/Future-House/paper-qa> — 官方开源
- **S10** Consensus 首页 — <https://consensus.app/> — 官方产品页
- **S11** SciSpace — How to Use Deep Review — <https://scispace.com/help/en/articles/10864812-how-to-use-deep-review-for-advanced-literature-analysis-in-scispace> — 官方帮助文档
- **S12** Semantic Scholar Academic Graph API — <https://www.semanticscholar.org/product/api · https://api.semanticscholar.org/api-docs/> — 官方文档

### 11.9 中国厂商（一手）
- **C1** Kimi-Researcher: End-to-End RL Training for Emerging Agentic Capabilities（2025-06-20） — <https://moonshotai.github.io/Kimi-Researcher/> — 官方技术报告
- **C2** Kimi-Researcher 代码/项目页 — <https://github.com/MoonshotAI/Kimi-Researcher> — 官方仓库
- **C3** Qwen Deep Research（Model Studio 文档） — <https://www.alibabacloud.com/help/en/model-studio/qwen-deep-research> — 官方文档
- **C4** Tongyi DeepResearch（开源） — <https://github.com/Alibaba-NLP/DeepResearch> — 官方开源
- **C5** GLM-5.2: Built for Long-Horizon Tasks — <https://z.ai/blog/glm-5.2> — 官方博客
- **C6** 智谱深度研究落地页 — <https://www.zhipuai.cn/?fr=deep_research_landing_page> — 官方落地页（**正文未取到**）
- **C7** Skywork DeepResearchAgent — <https://github.com/SkyworkAI/DeepResearchAgent> — 官方开源（**README 未取到**）
- **C8** Genspark Deep Research 博客 — <https://www.genspark.ai/blog/genspark-autopilot-agent-deep-research> — 官方博客
- **C9** DeepSeek API 文档 — <https://api-docs.deepseek.com/> — 官方文档（**无 deep research 内容**）

### 11.10 其他（一手）
- **T1** Context Engineering for AI Agents: Lessons from Building Manus — <https://manus.im/blog/Context-Engineering-for-AI-Agents-Lessons-from-Building-Manus> — 官方工程博客

### 11.11 二手来源（显式标注，仅用于指路，未作为事实依据）
- Grokipedia「Grok DeepSearch」条目 https://grokipedia.com/page/Grok_DeepSearch —— `[二手]`
- BusinessWire「You.com Launches ARI」新闻稿 https://www.businesswire.com/news/home/20250227701657/en/ —— `[二手]`（与官方博客同源）
- 各类第三方「AI 产品评测/对比」站点（mindstudio.ai、perplexityaimagazine.com、intuitionlabs.ai、whichai.fyi、agentmarketcap.ai、arturmarkus.com、charlesinteractive.com 等）—— `[二手]`，**本报告未将其任何数字作为事实引用**。
- 关于 Microsoft Researcher 底层使用 OpenAI deep research 的说法：**仅见于第三方报道，未找到 Microsoft 或 OpenAI 的官方声明，标为未验证。**

---

## 12. 未验证清单 / 缺口

### 12.1 明确「未找到一手来源」的项目
1. **DeepSeek 的 deep research / 深度研究模式**：官方仅有通用 API 文档，**无任何 research 产品、agent 编排或评测的一手来源**。本报告不做推测。（§9.3）
2. **智谱深度研究 / AutoGLM 沉思版的架构文档**：仅找到落地页与第三方报道；未找到官方架构、工具集、评测的一手文档。（§9.2、§9.5）
3. **百度、腾讯元宝、字节豆包/扣子、秘塔 Metaso 的 deep research 一手架构文档**：未找到。（§9.5）
4. **MiniMax 的 deep research 产品一手文档**：未找到。（§9.5）
5. **Skywork DeepResearchAgent 的技术细节**：仓库 README 抓取失败（r.jina.ai 未返回文件），产品站无架构描述。（§9.5）
6. **Undermind 的内部编排**（agent 数量、并行策略、上下文管理、预算）：官方首页只给四步流程与能力描述。（§8.2）
7. **Consensus Deep Search 的内部编排**：官方首页只给检索策略与筛选能力描述。（§8.4）
8. **FutureHouse Falcon / Owl / Phoenix 的独立技术论文**：仅找到平台级发布说明与能力描述；Falcon 的工具集与并行策略无一手细节。（§8.3）
9. **Elicit 的底层模型与 agent 编排**：官方未公开；「99.5% screening recall」无第三方复现。（§8.1）
10. **Grok DeepSearch 的内部编排**（是否多 agent、规划结构、上下文管理、工具调用上限、澄清环节）：x.ai 材料仅到「原生工具使用 + 自选查询」层级。（§5.3）

### 12.2 抓取失败或未抓取的一手材料（可能包含关键细节）
| 材料 | 状态 | 影响 |
|---|---|---|
| OpenAI *Deep research in the API* 博客 PDF（`cdn.openai.com/API/docs/deep_research_blog.pdf`） | 下载成功（2.6 MB，PDF 1.4）但 **xref 表损坏，`pdftotext` 无法解析** | 该文很可能含 o3-deep-research API 发布时的 HLE / BrowseComp / GAQA 等数字，**本报告未取到**。§1 未包含 API 首发评测数字 |
| DeepSearchQA 技术报告 PDF | 未抓取 | §2 的 DeepSearchQA 方法学细节来自博客转述，非报告原文 |
| Kagi Assistant 文档（20.7 KB，已抓取） | 已抓取但**未逐条细读** | §7.1 可能遗漏自定义 assistant / 工具权限相关机制 |
| Perplexity Agent API presets 文档 | 未抓取 | §4 的 presets 名称来自 quickstart 转述 |
| OpenAI Cookbook 深研示例 | 未抓取 | 可能有「多轮 + 追问」的官方最佳实践 |
| Anthropic 多 agent 工程文 | **故意不抓**（另一份报告覆盖） | §3 不含并行子 agent 细节 |

### 12.3 时效性风险（重要）
- 本报告抓取于 **2026-10**。已观察到下列「未来态」事实，引用时须注意：
  - OpenAI 文档已标注 `o3-deep-research` / `o4-mini-deep-research` **2026-07-23 关停**，替代为 `gpt-5.6-sol`；示例模型名为 `gpt-6-astra`。**这些模型 ID 未经独立交叉验证**，仅来自当日文档快照。
  - Gemini 侧为 `deep-research-preview-04-2026` / `deep-research-max-preview-04-2026`（Gemini 3.1 Pro）；Perplexity 已从 Sonar 迁移到 Agent API；GLM 已到 5.2/5.3。
  - 因此**任何模型 ID、价格、版本号都应视为当日快照**，不构成长期结论。

### 12.4 方法学限制（自述）
1. **无 `web_fetch`、无 `web_search` API**：检索靠 DuckDuckGo HTML 经 r.jina.ai 转发，覆盖度有限；可能存在未发现的官方文档（尤其非英文页面与需登录的产品文档）。
2. **多数产品无技术报告**：§5（xAI）、§6（Microsoft）、§7（Kagi/You.com）、§8 的多数条目只有**营销级/能力级**官方描述，缺乏架构细节。本报告已逐条标注，**未用第三方推测填补**。
3. **官方自述的评测数字未独立复现**：所有 benchmark 分数均为厂商自报（OpenAI 系统卡除外，其含方法论与污染分析）。对比不同厂商的数字时须注意**评测条件（是否带工具、judge 模型、子集）不同**——例如 HLE 就有 full set / text-only subset / with-tools 等口径，Kimi 用 o3-mini 作 judge。
4. **「官方文档中泄漏的 system prompt」**（§4.2 第 4 条）出现在 Perplexity 的 **chat completion 示例**中，**是否逐字用于 Deep Research 模式未经官方声明**，已在该处标注为「极可能同源但未验证」。

---

## 更新日志
- **v1（2026-10-09）完成**：§0 结论先行 30 条；§1–§10 逐项目明细（OpenAI / Google / Anthropic / Perplexity / xAI / Microsoft / Kagi+You.com / 科研六家 / 中国厂商 / 其他）；§11 来源清单（78 个去重 URL，含一手/二手标注）；§12 未验证清单 + 抓取失败清单 + 时效性风险 + 方法学限制。
- （初始）创建骨架（纪律：先落盘，逐项目增量更新）。
