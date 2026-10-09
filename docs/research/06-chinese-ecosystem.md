# 06 · 中文生态 research agent / 深度研究调研

> 目的：为 Ariadne（自研框架 cos，知识框架生成方向）做外部调研，重点是可读源码的开源实现。
> 证据等级：**A=源码级**（仓库已下载并读过关键文件，给出仓库内路径）；**B=README/官方文档级**；
> **C=官方博客/论文**；**D=第三方报道**（不可作为内部实现依据）；**U=未验证**。全文禁止推测内部实现。

## 0. 结论先行

1. **"多 agent 编排"在中文开源实现里正在退潮，单 agent + 强上下文管理成为主流。** Tongyi DeepResearch 明确以
   ReAct 单 agent 为基线（援引 "The Bitter Lesson"）；Kimi-Researcher 用端到端 RL 训单模型，并点名批评
   workflow-based multi-agent "tied to specific LLM versions…reducing scalability"（C）。仍保留多角色的只有
   DeerFlow 1.x、MiroFlow（main + sub-agent 工具化）、youtu-agent 示例、MindSearch（图式）、OWL（角色扮演）。
2. **"计划/TODO"在所有可复用实现里都做成了「可持久化的显式状态」，没有一个只写在提示词里。**
   DeerFlow 的 `Plan/Step`（含 `execution_res`）、OpenManus 的四态 `PlanStepStatus` + `plan_id`、
   AgentScope 的 `TaskCreate/Get/List/Update` 工具族、MiroFlow 的 `max_turns`/`max_tool_calls_per_turn`。
3. **报告生成正从"最后一次性写"变成"边搜边写、提纲是活文档"。** WebWeaver（阿里）双 agent +
   **Dynamic Outline** 最贴近"知识框架生成"：提纲在检索循环里反复改写，写作阶段按小节从 memory bank 取
   **已预引用**的证据（A）。WebThinker 给模型 draft/check/edit 三个报告工具（B/C）。
4. **引用不是文本装饰，是可校验的数据结构。** DeerFlow 1.x 有独立 `src/citations/` 子系统，
   `CitationMetadata` 带 `credibility_score`/`relevance_score`/`language`/`domain`，
   `CitationFormatter` 支持 numbered/superscript/footnote/inline（A）；WebWeaver 用 `url → <id_N>` 锚定引用（A）。
5. **断点续跑靠 checkpoint，不靠提示词。** DeerFlow 1.x 用 LangGraph `MemorySaver` + 可切 Mongo/Postgres 的
   `ChatStreamManager`（A）；OpenManus / AgentScope / MiroFlow 都把自己的状态结构化序列化。
6. **中文工程处理很"轻"，且不在分词层。** 三条现实路径：①locale 化提示词模板（DeerFlow `*.zh_CN.md`）；
   ②检索侧参数化（MiroFlow `CHINESE_CONTEXT` + `gl='cn'`、OWL `search_baidu`、MindSearch `TencentSearch`）；
   ③中文基准（BrowseComp-ZH、WebWalkerQA 中文子集、xbench-DeepSearch）。**本次未在任何项目中发现以中文分词
   为核心的实现**（属"无证据"，不能据此断言不需要）。
7. **闭源产品基本拿不到架构证据。** Kimi-Researcher 有官方博客（C，信息量最大）；秘塔/知乎直答/百度橙篇/
   腾讯元宝只有产品页或第三方报道（D/U），本报告一律标注，不编造内部实现。

### 对「在 cos 上自建 research agent 生成知识框架」的 5 条建议（详见 §18）

- **S1 计划即状态**：`Plan/Step` 落库（四态 + `execution_res`），重跑只补齐第一个未完成 step。
- **S2 提纲即活文档**：outline 有 revision，检索每轮回来先"改写提纲"再继续；拒收规则放工具层校验器。
- **S3 证据即引用对象**：证据落 `{url,title,snippet,domain,language,credibility,relevance}`，正文用 id 锚点。
- **S4 上下文压缩重建而非无限追加**：IterResearch / ReSum / AgentFold 三选一，且压缩动作留痕。
- **S5 中文检索面单独配置**：引擎 + 国别 + 语言 + 来源域名白/黑名单作为配置项，不进提示词。

## 1. 字节跳动 DeerFlow（两份东西，别混）

### 1.1 DeerFlow 1.x —— 原生 Deep Research 多 agent 框架（A）

链接 <https://github.com/bytedance/deer-flow>（`main-1.x`）· Python（LangGraph + LangChain）
· 快照 `.scratch/research-agents/repos/zh-deerflow-1x`

- **多角色**（`src/graph/builder.py:53-69`）：`coordinator` → `background_investigator`（规划前先做背景检索）
  → `planner` → `human_feedback` → `research_team` → `researcher | analyst | coder` → `reporter` → END。
- **计划/TODO**（`src/prompts/planner_model.py`）：`Plan{locale, has_enough_context, thought, title, steps[]}`；
  `Step{need_search, title, description, step_type, execution_res}`，`StepType ∈ {research, analysis, processing}`。
  `execution_res` 即"该步产物"，是完成凭据——**TODO 的完成不由模型自我宣称**。
- **续跑/重规划**：`builder.py:40-47` 的 `continue_to_running_research_team` 取**第一个未完成 step** 决定下一节点；
  plan 走完则回 `planner` 重规划 → "边做边改计划"的闭环。
- **人机协作**（`src/graph/nodes.py:458` `human_feedback_node`）：LangGraph `interrupt("Please Review the Plan.")`
  挂起图执行；`[ACCEPTED]` 继续、`[EDIT_PLAN]` 带反馈回 planner；`auto_accepted_plan` 可跳过 = "计划先审后跑"。
- **断点续跑**：`build_graph_with_memory()` 用 `MemorySaver`（`builder.py:82-86`）；`src/graph/checkpoint.py`
  的 `ChatStreamManager` 支持 Mongo / PostgreSQL 持久化消息流。
- **检索工具**（`src/tools/`）：`search.py`（Tavily / InfoQuest 双后端）、`crawl.py`（Jina reader）、
  `retriever.py`（私有库）、`python_repl.py`、`tts.py`；`search_postprocessor.py` 做 `min_score_threshold`
  过滤、base64 图片剔除、单页长度截断。
- **报告与引用**（`src/citations/` 独立子系统）：`extractor.py` 从工具消息抽 `CitationMetadata`；
  `formatter.py` 的 `CitationFormatter` 支持 4 种样式；`reporter_node`（`nodes.py:877`）把 `citations`
  组装成 "Available Source References" 注入报告提示词。`models.py` 含 `credibility_score`/`relevance_score`/
  `language`/`domain`/`accessed_at`。
- **私有检索后端**（`src/rag/builder.py`）：Dify / RAGFlow / MOI / VikingDB / Milvus / Qdrant 可插拔。
- **中文处理**：`src/prompts/template.py:21-45` 按 `{name}.{locale}.md` 加载（`zh-CN` → `zh_CN`）；
  仓库确有 `planner/reporter/researcher/coordinator/analyst/coder` 六份 `.zh_CN.md`；`Plan.locale` 显式记录语言。
  未见分词器或中文来源可信度实现。
- **可复用**：①`Plan/Step.execution_res` 这种"计划即状态"天然支持幂等续跑；②"取第一个未完成 step"是最低成本的
  可续跑调度器；③引用子系统独立于报告（先收集→格式化→再注入），避免引用由模型临时编造。

### 1.2 DeerFlow 2.0 —— 已重写为 Super Agent Harness（B）

链接 <https://github.com/bytedance/deer-flow>（`main`）· Python 3.12+ / Node 22+，MIT。
官方明示 **2.0 与 v1 无共享代码**，v1 作为 Deep Research framework 留在 `main-1.x`。

- **能力面（README 明确）**：sub-agents（`subagents.max_total_per_run` 上限）、长期记忆 DeerMem、
  **Session Goals**、**Manual Context Compaction**、Skills（`SKILL.md` 包 + 渐进式加载 + `/skill-name` 单轮激活 +
  `allowed-tools` 行为域）、沙箱文件系统 `/mnt/skills/{public,custom,integrations}`、MCP、RAGFlow 私有检索、
  IM 通道（飞书/Slack/微信/企微/钉钉）、`run.delivery` 回执、`X-Trace-Id` 全链路追踪、三条可观测集成。
- **可复用**：①Skills 渐进式加载 + 明确声明 `allowed-tools` 只是行为域非安全边界，这个取舍值得照抄；
  ②**上下文压缩显式化**（Manual Compaction）比自动摘要可控；③子代理当工具必须设总量与深度上限。

## 2. 阿里 Tongyi DeepResearch 与 WebAgent 家族（A/C）

快照 `.scratch/research-agents/repos/Alibaba-NLP_DeepResearch`（含 `inference/` 与 `WebAgent/` 全部子项目）。

### 2.1 Tongyi-DeepResearch-30B-A3B（模型 + 训练）

链接 <https://github.com/Alibaba-NLP/DeepResearch> · HF `Alibaba-NLP/Tongyi-DeepResearch-30B-A3B`
· 论文 arXiv:2510.24701 · 博客 <https://tongyi-agent.github.io/blog/introducing-tongyi-deep-research/>

- 30.5B 总参 / 3.3B 激活，128K 上下文；训练范式 **Agentic CPT → Agentic SFT → Agentic RL**
  （自研 on-policy GRPO：token-level policy gradient、leave-one-out 优势估计、负样本选择性过滤）。
- **AgentFounder** 数据合成：把文档/爬取数据/知识图谱/历史轨迹重组成 **entity-anchored open-world
  knowledge memory**，再生成多风格 QA 与一阶/高阶动作合成数据。
- **两种推理范式**：Native ReAct（无 prompt engineering）与 **Heavy Mode / IterResearch** ——
  每轮用上一轮最关键的产出**重建精简工作区** + 持续演化的 central report；并行的多个 Research Agent +
  一个 Synthesis Agent 汇总（官方称 Research-Synthesis 框架）。
- 训练环境：离线 Wikipedia 模拟环境 + 统一工具沙箱（结果缓存、失败重试、备用检索 API 兜底）。
- 官方数字（C，未独立复现）：HLE 32.9、BrowseComp 43.4、**BrowseComp-ZH 46.7**、xbench-DeepSearch 75。
- **可复用**：①"每轮重建工作区 + 中央报告持续演化"是长任务的上下文解药；②并行 Research + Synthesis 适合
  "多分支 → 一个知识框架"的收敛阶段；③合成环境替代真实 API，使评估可复现。

### 2.2 推理栈 `inference/`（A）

- `react_agent.py`：`TOOL_CLASS = [FileParser(), Scholar(), Visit(), Search(), PythonInterpreter()]`；
  `<tool_response>` 包观测、`<think>` 包思考；`MAX_LLM_CALL_PER_RUN` 默认 100；超长上下文时注入"请直接给答案"兜底。
- `tool_search.py`：**Serper**（google.serper.dev）批量检索，一次多 query、每 query top-10。
- `tool_visit.py`：Jina Reader（`r.jina.ai`）+ aidata 备用，返回**面向 goal 的摘要**而非原文。
- `run_multi_react.py`：`ThreadPoolExecutor(max_workers=20)` 并行 rollout。
- **可复用**：①"visit 返回面向 goal 的摘要"是控制上下文的关键一招；②工具层自带 `params` 包装与统一
  `<tool_response>` 协议，模型只需学一种调用格式。

### 2.3 WebAgent 家族（A：各子目录源码）

| 项目 | 关键文件 | 定位（源自其 README/代码） |
|---|---|---|
| WebWalker | `WebAgent/WebWalker/src/agent.py` | 网页**遍历**基准 + ReAct；`lang: Literal['en','zh']`，`app.py:195` 传 `lang="zh"`；`rag_system.py` 内置检索式遍历 |
| WebDancer | `WebAgent/WebDancer/demos/agents/search_agent.py` | `SearchAgent(Assistant)`（继承 Qwen-Agent），ReAct 式自主信息寻求 |
| WebSailor | `WebAgent/WebSailor/` | SailorFog-QA：构知识图谱 + 信息混淆，制造高不确定性任务 |
| WebWeaver | `WebAgent/WebWeaver/` | **双 agent（planner/writer）+ Dynamic Outline + Memory-Grounded 分节合成** |
| ReSum/WebResummer | `WebAgent/WebResummer/` | 周期把对话**压缩成可重启的推理状态**；ReSum-GRPO（约 1K 样本） |
| AgentFold | `WebAgent/AgentFold/infer.py` | 每步生成 `think / compress / motivation / action` 四块，**主动管理上下文** |
| ParallelMuse | `WebAgent/ParallelMuse/` | Agentic parallel thinking + compressed reasoning aggregation |
| WebWatcher | `WebAgent/WebWatcher/` | 视觉-语言 deep research agent（68 个 py 文件） |

**WebWeaver 细节（最贴近"知识框架生成"，A）**：`react_agent_search_id.py` 的 planner 循环反复生成/改写
`<write_outline>…</write_outline>`，并把 outline 当活文档精修（代码注释要求 "ensure the citation for each
subsection"）；`save_page_info`/`save_url2id` 维护**记忆库**（url→page/summary/id）；`react_agent_outline_write.py`
的 writer **按 outline 分节写作**，`add_reference()` 把 URL 换成 `<id_N>`，写完一节后把上节原文 **mask 掉**
（"has been masked for saving the space"）。

- **可复用**：①outline 是活文档且每个子节绑定引用——直接把"知识框架"作为可迭代产物；
  ②`url → <id_N>` 锚定 + 分节写作 + 已写小节掩码，是长报告不爆上下文的现成配方；
  ③压缩范式三选一（IterResearch 重建 / ReSum 周期压缩 / AgentFold 逐步折叠）都比截断好，
  选型标准是"是否需要保留可回滚的中间结论"。

### 2.4 Qwen-Agent（A）

链接 <https://github.com/QwenLM/Qwen-Agent> · Python · 快照 `.scratch/research-agents/repos/QwenLM_Qwen-Agent`

- **多角色**：`qwen_agent/agents/` 的 `group_chat.py`（`MultiAgentHub`，`_select_agent` 选发言者、
  `_manage_messages` 管历史）、`group_chat_auto_router.py`、`router.py`、`user_agent.py`、`human_simulator.py`。
- **轮数上限**：`qwen_agent/settings.py::MAX_LLM_CALL_PER_RUN`，被 `fncall_agent/react_chat/tir_agent/
  virtual_memory_agent` 共用（`num_llm_calls_available`）。无显式 Plan/TODO 状态。
- **记忆**：`qwen_agent/memory/memory.py::Memory(Agent)`，`max_ref_token` 默认 4000 + `get_rag_files()` 走 RAG；
  `memo_assistant.py` 用 KV 存储 + `MEMORY_PROMPT` 前置进 system，并 `_truncate_dialogue_history`。
- **检索**：`tools/search_tools/{keyword,vector,hybrid,front_page,base}_search.py`（`base_search.py` 描述为中文
  "从给定文档中检索和问题相关的部分"）；`tools/web_search.py` 走 Serper；`retrieval.py`、`doc_parser.py`、
  `code_interpreter.py`、`mcp_manager.py`、`amap_weather.py`（高德，中文工具）。
- **查询改写**：`agents/keygen_strategies/`（`gen_keyword`、`gen_keyword_with_knowledge`、`split_query`、
  `split_query_then_gen_keyword…`）——把问题拆成检索关键词的策略集合。
- **可复用**：①关键词生成策略独立成模块，可替换可评测；②`max_ref_token` 这类检索预算显式化；
  ③GroupChat 的"发言者选择"与"消息管理"分离，是低耦合多角色实现。

## 3. 上海 AI Lab / MiroMind：MiroFlow + MiroThinker（A/B）

链接 <https://github.com/MiroMindAI/MiroFlow> · <https://github.com/MiroMindAI/MiroThinker> · Python（hydra 配置）
· 快照 `.scratch/research-agents/repos/MiroMindAI_MiroFlow`、`…/MiroMindAI_MiroThinker` · 数据 MiroVerse 147k

- **多角色**：`src/core/orchestrator.py::Orchestrator(main_agent_tool_manager, sub_agent_tool_managers, …)` ——
  main agent + 若干 sub-agent，**sub-agent 经 `expose_sub_agents_as_tools()`（`src/utils/tool_utils.py`）
  被"工具化"**；子代理名必须以 `agent-` 开头，否则报错。
- **配置即架构**（`config/agent_gaia-validation-text-only_mirothinker.yaml`）：`main_agent.max_turns: 50`、
  `max_tool_calls_per_turn: 10`、`keep_tool_result: -1`、`input_process.hint_generation`（跑前生成提示）、
  `output_process.final_answer_extraction`（跑后抽答案）、main/sub 可配不同 LLM 客户端。
- **工具即 MCP**：`src/tool/mcp_servers/*.py`（searching/reading/code/reasoning/vision/audio/python）+
  `config/tool/tool-searching.yaml` 等 YAML 声明；检索后端 Serper，另有 Wikipedia 工具。
- **中文处理（本次最直白的实现）**：环境变量 `CHINESE_CONTEXT`（默认 false）贯穿 `config/agent_prompts/*.py`；
  `main_agent_prompt_gaia.py:117` 注入**「中文语境处理指导」**：子任务委托用中文、**搜索关键词用中文**、
  问题分析保持中文语境、思考过程用中文。`searching_mcp_server.py` 的 `google_search` 暴露 `gl`（文档举例
  `'cn' for China`）、`location`、`tbs` —— 即"中文检索源"靠**检索参数**而非分词解决。
- **MiroThinker（B）**：提出 **interactive scaling**（模型规模、上下文之外，把"agent–环境交互深度/频次"作第三维）；
  v1.0 支持 256K 上下文、最多 **600 次**工具调用，v1.5 为 400 次；README 自报 BrowseComp-ZH 开源 SOTA
  （1.7-mini 72.3；1.7 在 BrowseComp / BrowseComp-ZH 为 74.0 / 75.3）。**均未独立复现**。
- **可复用**：①"子代理即工具"——主 agent 只看到工具 schema，层级清晰；②`CHINESE_CONTEXT` 式"一个开关切整套
  中文提示词"比散写语言指令可维护；③`hint_generation` / `final_answer_extraction` 作为可配置阶段值得引入。

## 4. ii-researcher（Intelligent Internet，A）

链接 <https://github.com/Intelligent-Internet/ii-researcher> · Python（LiteLLM）
· 快照 `.scratch/research-agents/repos/ii`（兄弟 agent 的共享快照，仅读取）

- **单 agent 循环**：`ii_researcher/reasoning/agent.py::ReasoningAgent` 做 `think → act → reflect`，
  `execute_action()` 执行工具；证据足够时调 `ReportBuilder` 出报告。
- **动作解析**：`reasoning/models/action.py::Action.from_string` 用 Python `ast` 解析 `name(kw1=v1, …)`
  （非 JSON），比自由文本更可校验。
- **检索/抓取**：`tools/web_search.py`（SerpAPI / Tavily / Jina）+ `tools/web_scraper.py`
  （Firecrawl / 无头浏览器 / BeautifulSoup / Tavily Extract / Jina，另有 PDF、YouTube 专用处理）；
  `tools/tool_history.py` 记录已用工具、`tools/registry.py` 注册表。
- **上下文压缩**：`tool_clients/compressor/` 下 `context_compressor.py`、`embedding_compressor.py`、
  `llm_compressor.py`（`extract_relevant_segments` 按段抽取）。
- **报告与引用**：`reasoning/builders/report.py::ReportBuilder`，`ReportType ∈ {BASIC, ADVANCED}`；
  advanced = 引言 + `Subtopics` 逐节生成 + `_generate_references(tool_history)`。
- **护栏**：`reasoning/config.py` 内置 `DUPLICATE_QUERY_TEMPLATE`/`DUPLICATE_URL_TEMPLATE`
  （"I have already searched for this query …"），以及 `max_search_results=4`、`max_search_queries=2`、
  `max_urls_to_visit=3`。README 称支持 **多语言**报告。
- **可复用**：①AST 解析工具调用（解析失败即拒收），与"只拒写了但写错"的校验原则契合；
  ②重复查询/URL 抑制话术 + 显式预算，是性价比最高的两个护栏；③报告分基础/进阶两档，可按场景降级。

## 5. 智谱（Zhipu / zai-org）

- **Open-AutoGLM**：<https://github.com/zai-org/Open-AutoGLM> · Python · 26.3k stars（GitHub API 快照）
  · 模型 `AutoGLM-Phone-9B` / `AutoGLM-Phone-9B-Multilingual`（前者为**中文手机应用优化**，后者面向英文）。
  定位是**手机端 GUI Agent**（ADB 控设备 + VLM 屏幕感知 + 规划执行 + 敏感操作确认 + 登录/验证码**人工接管**），
  **不是 deep research agent**（B）。
- `zai-org/AutoGLM` 原始仓库 `main`/`master` 均 404（**U**，可能已迁移）；**智谱清言 deep research 无官方
  架构材料（U）**。组织内相关（B）：`Synapse`（TS，self-hosted AI workspace，含 teammates/共享会话/**memory**/goals）、
  `CogAgent`（VLM GUI agent）。
- **可复用**：①"敏感操作需确认 + 可人工接管"的中断语义（与 DeerFlow `interrupt` 同构）；
  ②按语言分模型版本管理的做法（一份能力两个 locale 权重）。

## 6. 月之暗面 Kimi-Researcher（C；模型/代码未开源）

官方博客 <https://moonshotai.github.io/Kimi-Researcher/>（2025-06-20）· 项目页仓库
<https://github.com/MoonshotAI/Kimi-Researcher>（**语言 HTML，82 stars —— 是页面仓库不是实现**）。
结论：**未取得可读源码**；博客称"计划在未来数月开源 base 预训练模型与 RL 模型"（U）。

- 单模型端到端 RL（REINFORCE）：严格 on-policy、关闭 toolcall 格式强约束、负样本选择性丢弃、
  outcome reward = format reward + correctness reward，并用 `r·γ^(T-i)` 衰减鼓励更短轨迹。
- 工具三件套：**并行实时内部搜索**、文本浏览器、代码执行。
- **上下文管理**：明确"naive agent 10 轮就爆"，其机制可把单条 rollout 拉到 **50+ 轮**；消融显示做过
  上下文管理的模型多用 30% 轮次且成绩更高。
- 基础设施：全异步 rollout、**turn-level partial rollout**（超时任务入 replay buffer 下轮续跑）、
  统一沙箱 + MCP 维持有状态会话。
- 官方数字：平均 23 步推理、探索 200+ URL；HLE Pass@1 26.9%、Pass@4 40.17%；xbench-DeepSearch 69% pass@1（4 次平均）。
- **中文处理**：博客给出中文文言文案例（《聊斋志异·绿衣女》）的**版本冲突消解**——白话译本数出 6 句、
  原典数出 4 句，来回交叉验证后判**原典为准**。这是"中文来源可信度"的真实样例；另提到检索覆盖中英文以提升全面性。
- **可复用**：①上下文管理是能力而非优化（有消融支撑）；②长轨迹的"部分 rollout + 续跑"；
  ③结论要**显式记录来源冲突与裁决过程**，对知识框架的可信度标注很有启发。

## 7. 秘塔 AI 搜索 Metaso（闭源，D/U）

产品页 <https://metaso.cn/>（本机 curl 超时/返回 000，未取得内容 —— **U**）。
第三方报道（**D**，不可作架构依据）：OSChina <https://www.oschina.net/news/360579>（"上线『深度研究』功能"）、
AIBase <https://news.aibase.com/zh/news/19674>。**内部架构、检索栈、模型全部未验证**，本报告不猜测。
仅可确认（D）：公开报道称其"深度研究"提供可免费公开访问的额度、以"问题链"动态分解问题。
对 Ariadne：无源码可借鉴，仅作中文市场交互形态参照。

## 8. 昆仑万维 / 天工 Skywork DeepResearchAgent（A/B）

链接 <https://github.com/SkyworkAI/DeepResearchAgent> · Python（MMEngine 风格配置）
· 快照 `.scratch/research-agents/repos/SkyworkAI_DeepResearchAgent`

- 自述是 "self-evolution protocol and runtime"，把**协议与运行时解耦**：
  **RSPL（Resource Substrate Protocol Layer）**把 prompts/agents/tools/environments/memory 建模成有状态、
  有生命周期、**有版本**的注册资源；**SEPL（Self Evolution Protocol Layer）**是 propose → assess → commit
  闭环，带 lineage 与 **rollback**。
- 代码结构印证（README 布局 + `src/agent/` 实测）：`src/agent/`（`planning_agent.py`、`tool_calling_agent.py`、
  `debate_manager.py`、`operator_browser_agent.py`、领域 agent）、`src/tool/`、`src/environment/`、
  `src/memory/`（`general_memory_system.py`、`optimizer_memory_system.py`）、`src/optimizer/`、
  `src/tracer/`、`src/version/`；配置即组合（`configs/agents/*.py`）。
- 自演化循环：**Act → Observe → Optimize → Remember**；优化器含 reflection / GRPO / Reinforce++ 等。
- 中文处理：提供 `README_zh.md`；未见中文检索/分词专门机制（U）。
- **可复用**：①"资源有版本 + 可回滚"是知识框架生成的长期形态（提纲/提示词/工具都是版本化资源）；
  ②trace + version 独立成模块，每次生成可追溯"用了哪版提纲、哪版提示词"；③优化器单独分层，便于后接 Ariadne 自省线。

## 9. 知乎直答 / 百度文心·橙篇 / 腾讯元宝（闭源产品）

三项均**架构未公开**。本次只能确认"产品存在"，部分连页面正文都取不到：

| 产品 | 官方入口 | 取证情况 | 结论 |
|---|---|---|---|
| 知乎直答 | <https://zhida.zhihu.com/> | curl 200，正文仅约 500 字符（SPA 壳） | 内部实现 **U** |
| 百度文心/橙篇 | <https://cp.baidu.com/> | 纯文本仅 19 字符（JS 渲染） | 内部实现 **U** |
| 腾讯元宝 deep research | <https://yuanbao.tencent.com/> | 纯文本 36 字符（JS 渲染） | 内部实现 **U** |

腾讯的 research 能力实际放在开源侧（见 §10）：`TencentCloudADP/youtu-agent`（有 `examples/research`）
与 `Tencent/WeKnora`。**本报告不为这三家的内部架构编造任何细节。**

## 10. 腾讯开源面：youtu-agent + WeKnora（A/B）

### 10.1 youtu-agent

链接 <https://github.com/TencentCloudADP/youtu-agent> · Python（构建在 `openai-agents` 之上）· 4.6k stars
· 快照 `.scratch/research-agents/repos/TencentCloudADP_youtu-agent`

- **两种生成范式**：Workflow 模式（标准任务）与 **Meta-Agent 模式**（复杂需求，自动生成工具代码、提示词与
  YAML 配置；自报工具合成成功率 >81%）。
- **编排模式齐全**：`configs/agents/{simple,orchestra,orchestrator,workforce,router,meta,practice,swe}/`
  —— 单 agent / 乐队式 / 编排器 / 工作组 / 路由 五种骨架。
- **Deep Research 示例（`examples/research/`）是最干净的 Plan-and-Execute**：`PlannerAgent` 产出
  `WebSearchPlan`（pydantic 结构化输出，一组检索词）→ `SearchAgent` 用 asyncio **并行**执行全部搜索 →
  `WriterAgent` 汇总为 `ReportData`。README 自述"inspired by openai-agents 的 research_bot，
  是 OrchestraAgent 的轻量替代"。
- **经验学习**：`practice` 模块用 Training-Free GRPO（arXiv:2510.08191，冻结模型、约 $8）积累经验；
  另有 Agent RL 模块（与 Agent-Lightning 集成，128 GPU 规模）。Skills（2026-01 加入）与
  RAG 示例（`configs/agents/examples/rag.yaml`，**集成 RAGFlow 服务**）。
- 自报成绩：GAIA text-only validation pass@1 72.8%（DeepSeek-V3-0324）。
- **可复用**：①Planner/Search/Writer 三段 + pydantic 结构化中间产物，是"知识框架生成"的最小可用骨架
  （搜索并行、写作串行，职责边界清晰）；②"编排模式"作为可选配置骨架比硬编码一种拓扑耐用；
  ③`practice` 与主流程解耦，可后置接入。

### 10.2 WeKnora

链接 <https://github.com/Tencent/WeKnora> · Go（+ `docreader/` 文档解析、`cli/`）· MIT · v0.8.2
· 快照 `.scratch/research-agents/repos/Tencent_WeKnora`

- 三模式共用同一知识库：**RAG**（混合检索、多模态解析、**带引用的可核查答案**）、**Agent**（多步推理 +
  Skills + 沙箱 Docker/E2B/Cube + 本地浏览器 + MCP 工具 + 记忆）、**Wiki**（文档组织 + **知识图谱 + 回滚**）。
- 跨会话长期记忆保存"用户确认过的画像/偏好/事实"；检索分块**可编辑、可 diff、可回滚**；
  含 `docker/searxng/`（自托管搜索）。
- **可复用**：①"分块可编辑 + diff + 回滚"对知识框架的**可审计性**是强需求；②RAG/Agent/Wiki 共用同一知识底座，
  避免三套数据；③自托管 SearXNG 作为中文检索的可控兜底。

## 11. MiniMax（B；无开源 deep-research agent）

组织仓库列表（GitHub API 快照）<https://github.com/MiniMax-AI>。与 research 沾边的开源项：
`MiniMax-AI/minimax_search`（"MCP server that provides **web search and browse**"）、`MiniMax-MCP`、
`Mini-Agent`（"A minimal yet professional **single agent** demo project"）；模型 `MiniMax-M2`（"built for Max
coding & agentic workflows"）及 M2.1/M2.5/M2.7/M3 权重仓库。**未发现 MiniMax 开源的 deep research agent 实现**；
官方产品（MiniMax Agent）内部架构 **U**。可复用的只有 `minimax_search` 这类检索 MCP 服务，架构层面无可借鉴证据。

## 12. 其他中文 / 华人开源 agent

### 12.1 CAMEL-AI OWL（A/B）

链接 <https://github.com/camel-ai/owl> · Python（构建在 CAMEL 之上）· 快照 `.scratch/research-agents/repos/camel-ai_owl`

- **架构（A）**：`owl/utils/enhanced_role_playing.py` —— `OwlRolePlaying`（`user_role_name` /
  `assistant_role_name` 角色扮演式协作）+ `run_society()` / `arun_society()` 主循环；
  GAIA 专用 `OwlGAIARolePlaying`（`owl/utils/gaia.py`）= "角色扮演式多 agent"的典型实现。
- **中文面**：含 `owl/webapp_zh.py`（中文 Web UI）；示例把 `search_baidu` 注册为工具
  （`examples/run_qwen.py:130`、`examples/run_deepseek.py:99`、`community_usecase/stock-analysis/run.py:132`）
  —— **百度搜索是中文检索的直接证据**；README 另称接入 Bocha（博查）搜索（B）。自报 GAIA 69.09%（未独立复现）。
- **可复用**：①"assistant + user/critic 对打"是成本最低的自我纠错结构；②检索后端按语言可插拔（baidu/bocha/searxng）。

### 12.2 Eko（FellouAI，A/B）

链接 <https://github.com/FellouAI/eko> · TypeScript/JS（pnpm monorepo）· 快照 `.scratch/research-agents/repos/FellouAI_eko`

- **架构（A）**：`packages/eko-core/src/{agent/{base,eko,plan,replan,chain,a2a,browser/},memory,tools,mcp,llm,prompt,service,chat/}`
  —— `plan.ts` / `replan.ts` 独立成文件（**规划与重规划是一等概念**），`chain.ts` 表示 agent 依赖链。
- README（B）：3.0 引入 **dependency-aware parallel agent execution**；4.0 支持会话与新的 **pause/interrupt API**。
- **可复用**：①plan/replan 分文件；②agent 依赖链 → 并行执行；③pause/interrupt 作为公开 API
  （与 DeerFlow `interrupt`、AutoGLM 人工接管同族语义）。

### 12.3 AgentScope（阿里 / modelscope，A）

链接 <https://github.com/agentscope-ai/agentscope> · Python · 快照 `.scratch/research-agents/repos/agentscope-ai_agentscope`

- **结构**：`src/agentscope/{agent,rag/{_chunker,_parser,_vdb,_knowledge},skill,sop,state,tool,workspace,middleware,permission,mcp,realtime}`
- **计划/TODO 机制（重要）**：不是提示词而是**一组工具 + 显式状态** ——
  `tool/_task/{_create_task,_get_task,_list_task,_update_task,_task_tool_base}.py` →
  工具名 `TaskCreate / TaskGet / TaskList / TaskUpdate`，状态 `pending | in_progress | completed | deleted`，
  任务挂在 `state.AgentState.Task` 上。`_create_task.py` 的 description 写明 when-to-use / when-not-to-use
  门槛（≥3 步才建列表）。
- 说明：**本快照中未检索到 `PlanNotebook` 或 `plan/` 模块**（`grep -rn "PlanNotebook"` 无匹配）；
  若其他版本存在，属 **U**。
- **可复用**：①**TODO 做成工具而非提示词**，模型必须显式调用才能改状态，天然可审计；
  ②"何时**不**该建 TODO"写进工具描述，避免琐碎任务被过度规划。

### 12.4 OpenManus（FoundationAgents，A）

链接 <https://github.com/FoundationAgents/OpenManus> · Python · 快照 `.scratch/research-agents/repos/FoundationAgents_OpenManus`

- **架构（A）**：`app/flow/planning.py::PlanningFlow` + `app/tool/planning.py::PlanningTool`。
  `PlanStepStatus = {NOT_STARTED, IN_PROGRESS, COMPLETED, BLOCKED}`
  （`get_active_statuses()` = not_started+in_progress；mark 符号 `[ ][→][✓][!]`）。
  `PlanningTool.plans: dict[str, plan]` 按 `plan_id` 存多份计划，支持 create/update/list/get/set_active/
  **mark_step**；`PlanningFlow.execute()` 循环"取当前 step → `get_executor(step_type)` 选执行器 → 执行 → 更新状态"。
- **可复用**：①**`BLOCKED` 是必要状态**（多数实现只有三态，卡住时无法表达）；②`plan_id` 多计划并存 +
  `active_plan` 是长任务的实用设计；③"步骤类型 → 执行器"路由表小而清晰。

### 12.5 MindSearch（上海 AI Lab / InternLM，A）

链接 <https://github.com/InternLM/MindSearch> · Python（Lagent）· 快照 `.scratch/research-agents/repos/InternLM_MindSearch`

- **架构（A）**：`mindsearch/agent/` —— `graph.py`（`WebSearchGraph`：`nodes` + `adjacency_list`，
  `add_root_node/add_node/add_response_node`）、`mindsearch_agent.py`（`MindSearchAgent` /
  `AsyncMindSearchAgent` + `SearcherAgent` = **WebPlanner 构图 + WebSearcher 逐节点检索**）、
  `mindsearch_prompt.py`（**中文文档字符串**，规定节点/边/response 节点协议）、`streaming.py`。
- **引用**：`graph.py::_generate_references_from_graph(graph)` —— **引用直接从搜索图结构生成**
  （每个节点的检索结果偏移量被显式计算），是"图即引用源"的实现。
- **中文面**：`init_agent(lang="cn", …)` 默认中文；`search_engine ∈ {BingSearch, TencentSearch, BraveSearch}`
  （TencentSearch 走 `TENCENT_SEARCH_SECRET_ID/KEY`），`topk=6`；提供 `README_zh-CN.md`。
- **可复用**：①用图结构承载"子问题→检索→答案"，引用可回溯到节点；②`lang` 作为构造参数一次性决定整套
  提示词语言；③国内引擎（腾讯搜索）作为可插拔后端。

### 12.6 学术向：Search-R1 / WebThinker / DeepResearcher（B）

- **Search-R1**（<https://github.com/PeterGriffinJin/Search-R1>，UIUC+PKU）：RL 训练"推理 + 检索调用"；
  支持 PPO/GRPO/Reinforce、多种 LLM（Llama3/Qwen2.5）、**多种检索器**（本地稀疏、本地稠密 ANN、在线引擎；
  `search_r1/search/build_index.sh`）。**可复用**：检索器做成可替换环境接口。
- **WebThinker**（<https://github.com/RUC-NLPIR/WebThinker>，NeurIPS 2025）：①**Deep Web Explorer**
  （搜索 → 点击交互元素 → 深入遍历 → 提取）；②**Autonomous Think-Search-and-Draft**，给模型三个报告工具：
  **draft 章节 / check 当前报告 / edit 报告**。推理模型 QwQ-32B + 辅助模型 Qwen-32B-Instruct
  （辅助模型负责读网页、写作/编辑、评估）。**可复用**：把"写作"拆成 draft/check/edit 三个工具，报告成为可迭代对象。
- **DeepResearcher**（<https://github.com/GAIR-NLP/DeepResearcher>，arXiv:2504.03160）：在**真实 web 环境**
  端到端 RL（基于 veRL + Search-R1）；自报相比 prompt-engineering 基线最高 +28.9 分、相比 RAG-based RL agent
  +7.2 分；涌现行为含**制定计划、多源交叉验证、自我反思重定向、找不到答案时保持诚实**。检索后端 Serper / Azure Bing。
  **可复用**："找不到就说找不到"应作为可评测的期望行为，而非失败。

## 13. 开源中文 RAG / 检索栈：research 环节能借什么

> 它们不是 research agent，但决定"检索与引用"这一段的上限。

| 项目 | 链接 / 栈 | 架构要点（证据） | 中文处理 | 可复用 |
|---|---|---|---|---|
| **RAGFlow** | <https://github.com/infiniflow/ragflow> · Python+Go | DeepDoc 做版面分析/OCR/表格识别（**在 Go 进程内运行**）；模板化分块；混合检索；**Agentic Retrieval 有 Low/Medium/High/Ultra 思考档**；agent 模板；**grounded citations + 可追溯引用** + 分块可视化人工干预（B） | DeepDoc 对中文版面/表格友好；分块可视化便于人工校对 | ①引用可追溯到分块；②"思考档位"作成本/质量旋钮；③解析层独立于检索层 |
| **LightRAG** | <https://github.com/HKUDS/LightRAG> · Python | LLM 抽实体/关系（`lightrag/operate.py` 阶段含 `EXTRACTING_KEYWORDS/RETRIEVING_ENTITIES/RETRIEVING_RELATIONS`）；`lightrag/kg/`（milvus/memgraph/mongo/faiss…）；`rerank.py`、`query_validation.py`、`chunker/`、`parser/`（A） | **输出语言可配**：`SUMMARY_LANGUAGE`/`addon_params.language`，提示词强制"实体名/关键词/描述都用 `{language}`"，**专有名词保留原文**（A，`prompt.py`） | ①中英混合实体的"专名保留 + 描述本地化"规则；②关键词抽取与实体/关系检索分阶段，便于单测 |
| **KAG** | <https://github.com/OpenSPG/KAG> · Python+Java（OpenSPG） | 逻辑形式引导的混合推理；算子分**规划/推理/检索**三类；支持静态与迭代两种任务规划模式；KAG-Solver 重构 + 知识分层；产品侧"简单模式/深度推理"双模式 + **生成内容链接原文**（B） | 面向中文垂直领域知识库（新闻/书籍/审批/交易） | ①规划算子与检索算子分离；②生成内容必须回链原文；③静态 vs 迭代规划可二选一 |
| **FastGPT** | <https://github.com/labring/FastGPT> · TypeScript | "AI Agent 构建平台" + **Flow 可视化工作流编排**；数据处理/知识库/单点搜索测试；**Agent Skill 编排**；`Agent-loop 热更新` 列为未完成（B） | 中文原生项目 | ①research 循环拆成可视节点；②"知识库单点搜索测试"这类**可单独调试检索**的能力很实用 |
| **Dify** | <https://github.com/langgenius/dify> · TS+Python | Workflow 画布 + **RAG Pipeline**（PDF/PPT 抽取）+ **Agent（自带沙箱：跑命令/装软件/管文件）** + Marketplace/MCP/自建 API + 可观测（Opik/Langfuse/Phoenix）（B） | 中文社区体量大、模板多 | ①Agent 可作为工作流的一步；②可观测性是一等公民 |
| **QAnything** | <https://github.com/netease-youdao/QAnything> · Python（有道） | **两阶段检索**：embedding 粗排 + rerank 精排；明确论证"仅一阶段会随数据量增大退化，加 rerank 后数据越多越准"；配套 BCEmbedding（`bce-embedding-base_v1` + `bce-reranker-base_v1`）（B） | 有道出品，BCEmbedding 为中英双语优化 | ①**二阶段检索在大数据量下是必需**；②embedding/rerank 成对选型与评测 |
| **WeKnora** | 见 §10.2 · Go | RAG + Agent + Wiki 共用知识库；分块可编辑/diff/**回滚**；自托管 searxng | 腾讯中文团队 | 见 §10.2 |

## 14. 横向对比：六个关键维度

| 项目 | 多角色划分 | 计划/TODO | 上下文/记忆 | 报告与引用 | 人机协作/续跑 |
|---|---|---|---|---|---|
| DeerFlow 1.x | coordinator/planner/researcher/analyst/coder/reporter | `Plan/Step` + `execution_res`（A） | observations+resources+citations；MemorySaver/Mongo/PG | `src/citations/` 4 样式 + credibility_score（A） | `interrupt` 审批 + `[EDIT_PLAN]` |
| DeerFlow 2.0 | 主 agent + sub-agents（上限可配） | Session Goals | DeerMem + **手动上下文压缩** | 报告类 Skill | IM 通道 + run 回执 + trace |
| Tongyi DR | 单 agent（ReAct）/ Heavy 并行 Research + Synthesis | IterResearch 每轮重建工作区 + 中央报告 | 上下文管理是训练目标之一 | 报告内嵌 central report | 未公开 HITL |
| WebWeaver | planner + writer 双 agent | **outline 活文档（反复改写）** | memory bank + 已写小节掩码 | `<id_N>` 引用锚定 + 分节写作 | 未公开 HITL |
| MiroFlow | main + sub-agent（子代理即工具） | `max_turns`/`max_tool_calls_per_turn` | `keep_tool_result`；hint/answer 抽取阶段 | 由提示词/工具产出 | MCP 有状态会话 |
| ii-researcher | 单 agent（think-act-reflect） | 无显式 TODO，靠反思终止 | 三级 compressor | ReportBuilder basic/advanced + references | — |
| youtu-agent | Planner/Search/Writer；另有 orchestra/workforce/router | `WebSearchPlan`（结构化） | Agent Practice 经验库 | `ReportData`（结构化） | Skills / RL 分支 |
| OpenManus | step_type → executor 路由 | **PlanningTool + 四态 + plan_id** | `app/memory/` | 由 agent 产出 | 计划状态可读可改 |
| AgentScope | agent + 多智能体 pipeline | **TaskCreate/Get/List/Update + state.Task** | `state` + `rag` | — | 工具层权限/中间件 |
| Skywork DRA | 可组合 agent（planning/debate/…） | configs 组合 | memory system + optimizer | 由 agent 产出 | **RSPL/SEPL：版本化 + rollback** |
| MindSearch | WebPlanner（图）+ WebSearcher | 图节点（子问题） | nodes/adjacency_list | **图结构直接生成引用** | — |

## 15. 中文场景特有处理：证据汇总

| 手法 | 实现 | 等级 |
|---|---|---|
| locale 化提示词模板（`*.zh_CN.md`） | DeerFlow 1.x `src/prompts/template.py` + 6 份中文模板 | A |
| 一个开关切整套中文提示词 | MiroFlow `CHINESE_CONTEXT` → 「中文语境处理指导」（委托用中文、**搜索关键词用中文**、思考用中文） | A |
| 检索国别/引擎参数 | MiroFlow `google_search` 的 `gl='cn'`、`location`、`tbs` | A |
| 国内搜索引擎后端 | OWL `search_baidu` / Bocha；MindSearch `TencentSearch` | A |
| agent 构造参数即语言 | MindSearch `init_agent(lang="cn")` | A |
| 中文 UI | OWL `owl/webapp_zh.py` | A |
| 中文模型版本 | 智谱 `AutoGLM-Phone-9B`（中文优化）vs `-Multilingual` | B |
| 图谱产出的语言与专名策略 | LightRAG `SUMMARY_LANGUAGE`；"实体/关键词/描述用 `{language}`，专有名词保留原文" | A |
| 中文基准 | BrowseComp-ZH（Tongyi DR 46.7、MiroThinker 自报 75.3）、WebWalkerQA（`lang` 支持 zh）、xbench-DeepSearch | B/C |
| 中文来源可信度（版本冲突裁决） | Kimi-Researcher 博客《聊斋志异》原典 vs 白话译本交叉验证 | C |
| 中文文档解析 | RAGFlow DeepDoc（版面/OCR/表格）；QAnything 两阶段 + BCEmbedding 中英 | B |
| 中文分词 | **本次未在任何项目中发现以分词为核心的实现**（属"无证据"，不可反推"不需要"） | — |

## 16. 对「在 cos 上自建 research agent 生成知识框架」的建议

> 对齐 Ariadne 既有约束：提示词是数据、硬约束放工具层校验器、只拒"写了但写错"。

- **S1 计划即状态**（DeerFlow 1.x / OpenManus / AgentScope）：`Plan` 落库，步骤四态
  `not_started|in_progress|completed|blocked`；完成凭据是 `execution_res`（产物）而非模型自我宣称；
  恢复时**只跑第一个未完成步骤**——DeerFlow 的 `continue_to_running_research_team` 与 OpenManus 的
  `mark_step` 都证明"路由 = 取第一个 active step"最省事且可续跑。
- **S2 提纲即活文档**（WebWeaver + WebThinker）：知识框架 = 有 revision 的 outline 实体；检索每轮回来先允许
  "改写提纲"再决定下一步；写作按小节生成，每小节声明其依赖的证据 id，已写小节在后续上下文可掩码。
  拒收策略放工具层：小节缺引用锚点 → 整块拒收（符合"只拒写了但写错"）。
- **S3 证据即引用对象**（DeerFlow `src/citations/` + WebWeaver `<id_N>`）：证据表
  `{url, title, snippet, domain, language, credibility, relevance, accessed_at}`；正文只允许 id 锚点；
  报告仅在"锚点全部可解析"时通过校验。`credibility_score` 证明来源可信度可以是**数据字段**而非提示词形容词。
- **S4 上下文压缩重建而非无限追加**（IterResearch / ReSum / AgentFold 三选一）：推荐 IterResearch 式——
  每轮用上一轮"关键结论 + 未决问题"重建工作区，并保留中央报告文档。压缩动作必须留痕（丢弃了什么、依据什么），
  否则知识框架会出现不可解释的空洞。Kimi 消融（+30% 轮次、更高分）说明上下文管理是能力而非优化。
- **S5 中文检索面作为配置**（MiroFlow / MindSearch / OWL）：配置项 = 引擎（Serper/Bing/Baidu/Bocha/SearXNG）、
  `gl/location`、语言、域名白/黑名单、中文来源偏好。**不要在提示词里写"请用中文搜索"然后指望模型遵守**——
  把它变成检索参数。
- **S6 人机协作用中断原语**（DeerFlow `interrupt` / Eko pause-interrupt / AutoGLM 人工接管）：三处独立实现
  收敛到同一语义——**在计划确认点与敏感动作点挂起，等外部输入后从检查点继续**。对 Ariadne：计划审阅 +
  "证据不足，是否继续"两类中断点即可覆盖多数需求。
- **S7 可回滚的版本化资源**（Skywork RSPL/SEPL + WeKnora 分块回滚）：提纲、提示词段、检索配置都应有版本号
  与 lineage，生成结果能回答"用的是哪版"。这与「提示词是数据」的既有约定天然契合——文件身份之外再加 revision。

## 17. 未验证 / 未获取 清单（诚实边界）

- `zai-org/AutoGLM` 原始仓库：`main`/`master` 均 404，未取得 → **U**。
- 智谱清言 deep research：无官方架构材料 → **U**。
- 秘塔 AI 搜索：官网 curl 超时；仅有第三方报道（D 级线索）→ 内部实现 **U**。
- 知乎直答 / 百度文心·橙篇 / 腾讯元宝：页面为 JS 壳，无实质内容 → 内部实现 **U**。
- MiniMax Agent 产品：无开源实现 → **U**；Kimi-Researcher 模型与代码：官方称"计划开源" → 实现 **U**。
- AgentScope `PlanNotebook`/`plan/` 模块：当前快照 `grep` 无匹配，若历史版本存在则 **U**。
- **所有官方自报分数**（MiroThinker / OWL / youtu-agent / Skywork / Kimi / Tongyi DR）均未独立复现，标注为自报。
- 本报告未做源码级验证的部分：RAGFlow、Dify、FastGPT、KAG、QAnything（仅 README 级）；
  WebWatcher / WebSailor-V2 / WebShaper / WebLeaper 源码；ByteDance SandboxFusion 细节；
  Dify Marketplace 上的 deep research 模板。

## 18. 来源清单

**源码（本地快照，§A 级取证的物理位置）**

- `.scratch/research-agents/repos/zh-deerflow-1x` —— `src/graph/{builder,nodes,types,checkpoint}.py`、
  `src/prompts/{planner_model,template}.py`、`src/citations/{models,extractor,formatter}.py`、
  `src/rag/builder.py`、`src/tools/*`、`src/prompts/*.zh_CN.md`
- `.scratch/research-agents/repos/Alibaba-NLP_DeepResearch` —— `inference/react_agent.py`、
  `inference/tool_{search,visit}.py`、`inference/run_multi_react.py`、
  `WebAgent/WebWeaver/react_agent_{search_id,outline_write}.py`、`WebAgent/WebWalker/src/{agent,rag_system}.py`、
  `WebAgent/WebDancer/demos/agents/search_agent.py`、`WebAgent/AgentFold/infer.py`
- `.scratch/research-agents/repos/QwenLM_Qwen-Agent` —— `qwen_agent/agents/{assistant,group_chat,memo_assistant}.py`、
  `qwen_agent/memory/memory.py`、`qwen_agent/tools/search_tools/*`、`qwen_agent/agents/keygen_strategies/*`
- `.scratch/research-agents/repos/MiroMindAI_MiroFlow` —— `src/core/orchestrator.py`、`src/utils/tool_utils.py`、
  `config/agent_prompts/main_agent_prompt_gaia.py`、`config/agent_gaia-validation-text-only_mirothinker.yaml`、
  `src/tool/mcp_servers/searching_mcp_server.py`；`.scratch/research-agents/repos/MiroMindAI_MiroThinker`（README）
- `.scratch/research-agents/repos/ii`（共享快照）—— `ii_researcher/reasoning/{agent.py,models/action.py,builders/report.py}`、
  `tool_clients/compressor/*`
- `.scratch/research-agents/repos/TencentCloudADP_youtu-agent` —— `examples/research/*`、`configs/agents/*`
- `.scratch/research-agents/repos/Tencent_WeKnora` —— README、`docreader/`
- `.scratch/research-agents/repos/SkyworkAI_DeepResearchAgent` —— README、`src/{agent,memory}/*`
- `.scratch/research-agents/repos/camel-ai_owl` —— `owl/utils/enhanced_role_playing.py`、`examples/run_qwen.py`
- `.scratch/research-agents/repos/FellouAI_eko` —— `packages/eko-core/src/agent/*`
- `.scratch/research-agents/repos/agentscope-ai_agentscope` —— `src/agentscope/tool/_task/*`
- `.scratch/research-agents/repos/FoundationAgents_OpenManus` —— `app/flow/planning.py`、`app/tool/planning.py`
- `.scratch/research-agents/repos/InternLM_MindSearch` —— `mindsearch/agent/{graph,mindsearch_agent,__init__}.py`
- `.scratch/research-agents/repos/HKUDS_LightRAG` —— `lightrag/{prompt,operate}.py`、`lightrag/kg/`

**文档（`.scratch/research-agents/blogs/`、`…/readmes/`）**

- DeerFlow 2.0 README <https://raw.githubusercontent.com/bytedance/deer-flow/main/README.md>
- Tongyi DeepResearch：<https://github.com/Alibaba-NLP/DeepResearch> ·
  <https://tongyi-agent.github.io/blog/introducing-tongyi-deep-research/> · <https://arxiv.org/pdf/2510.24701>
- MiroFlow / MiroThinker README：
  <https://raw.githubusercontent.com/MiroMindAI/MiroFlow/main/README.md> ·
  <https://raw.githubusercontent.com/MiroMindAI/MiroThinker/main/README.md> · <https://arxiv.org/abs/2511.11793>
- Open-AutoGLM README <https://raw.githubusercontent.com/zai-org/Open-AutoGLM/main/README.md>
- Kimi-Researcher 博客 <https://moonshotai.github.io/Kimi-Researcher/>
- youtu-agent <https://github.com/TencentCloudADP/youtu-agent> · WeKnora <https://github.com/Tencent/WeKnora>
- OWL <https://github.com/camel-ai/owl> · Eko <https://github.com/FellouAI/eko>
- RAGFlow <https://github.com/infiniflow/ragflow> · Dify <https://github.com/langgenius/dify> ·
  FastGPT <https://github.com/labring/FastGPT> · QAnything <https://github.com/netease-youdao/QAnything> ·
  KAG <https://github.com/OpenSPG/KAG> · LightRAG <https://github.com/HKUDS/LightRAG>
- Search-R1 <https://github.com/PeterGriffinJin/Search-R1> · WebThinker <https://github.com/RUC-NLPIR/WebThinker> ·
  DeepResearcher <https://github.com/GAIR-NLP/DeepResearcher>（arXiv:2504.03160）
- 组织清单（GitHub API）：<https://github.com/zai-org> · <https://github.com/MiniMax-AI> · <https://github.com/MoonshotAI>

**第三方（D 级，仅作线索）**：秘塔"深度研究"上线 <https://www.oschina.net/news/360579> ·
<https://news.aibase.com/zh/news/19674>

*完成时间：2026-10-08（Asia/Shanghai）。取证方式：本机 `curl`（代理已配置）直取 raw README 与 codeload
仓库快照；`web_search` 因缺 `DEEPSEEK_API_KEY` 不可用，`web_fetch` 可用但按文件粒度改用 curl 以控制上下文。*
