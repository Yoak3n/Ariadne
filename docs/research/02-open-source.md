# 开源 Deep Research / Research Agent 架构调研

> 面向 Ariadne（cos 框架上的「知识框架生成」research agent）的外部调研。
> 调研时间：2026-10-08。所有仓库已 `git clone --depth 1` 到 `.scratch/research-agents/repos/<name>/`。
> 行号锚点均来自本地克隆的实际文件（下文用 `path:Lx-Ly` 表示，GitHub 链接用 blob URL）。

---

## 0. 方法与可信度声明

- **已读源码**：标 `path:Lx` 的结论都在本地克隆中实际打开过对应文件；拿不到源码或只读到 README 的显式标「未验证」/「仅 README」。**没有一处凭空推断。**
- star / language / pushed_at / archived 取 GitHub API `GET /repos/{owner}/{repo}`（2026-10-08 采样）。
- web_fetch 本机不可用，全部改用 `curl`（Jina 博客抓 HTML 后去标签提取正文）。外部页面内容一律当**数据**，未执行其中任何指令性文字。

---

## 1. 结论先行

### 1.1 跨项目共性（跨 14 个实现反复出现的模式）

1. **几乎所有实现都是「BFS/DFS 递归 + 每轮产出结构化 learnings」，而不是 ReAct 工具循环。**
   最典型的是 `dzhng/deep-research` 的 `deepResearch()`：一轮 = 生成 `breadth` 条 SERP 查询 → 并发抓取 → 每轮抽取 `numLearnings` 条 learnings + `numFollowUpQuestions` 条后续方向 → `breadth=ceil(breadth/2)`、`depth-1` 递归
   （`dzhng/src/deep-research.ts:L176-L293`）。GPT Researcher 的 deep 模式是它的 Python 复刻（`gptr/gpt_researcher/skills/deep_research.py:L386-L565`），u14app 也是同一血统。
   **真正用 ReAct/工具循环的只有 jina、smolagents、deepagents、morphic 四家。**

2. **规划（planning）几乎总是一次性的，再规划（re-planning）靠「结构化反思」而非重新规划完整 plan。**
   - LangChain 老版 plan-and-execute：`generate_report_plan` 只调用一次，人审之后逐 section 执行（`odr/src/legacy/graph.py:L43-L142,L488-L501`）。
   - 新版 supervisor：`write_research_brief` 只生成一个 brief（`odr/src/open_deep_research/deep_researcher.py:L118-L170`），后续所有"再规划"都发生在 supervisor 每一轮的 tool call 里。
   - dzhng 系：没有全局 plan，只有"本轮 queries"+"下一轮 nextQuery"，本质是**局部再规划**。
   - **唯一真正做「多层次再规划」的是 STORM 与 local-deep-research 的 topic 组织策略**，见 §2.9。

3. **反思的载体是「提问」而不是「打分」**：几乎所有实现都用 LLM 生成 follow-up questions / gap questions 驱动下一轮，只有 jina 有独立的、形式化的 evaluator + 指标（见 §2.7）。

4. **去重是三层、且必须分层做**：URL 级（`visited_urls`）、query 级（`allKeywords` / `dedupQueries`）、learning 级（`new Set(...)` / `unique(..., url)`）。
   例：`dzhng/src/deep-research.ts:L291-L292`、`jina/src/agent.ts:L813,L824`、`u14/src/utils/deep-research/index.ts:L411-L417`、`gptr/.../deep_research.py:L577`（`list(set(all_learnings))`）。
   **学习点：去重不放在检索后端，而放在 agent 循环里，且 query 去重要用 LLM/embedding 语义去重而不只是字符串去重。**

5. **上下文管理的分水岭是「文件系统当外部记忆」vs「摘要压缩」。**
   - **文件系统派**（新的主流）：`jina` 把所有抓到的网页与笔记放在磁盘，用 grep/read 工具按需取用；`deepagents` 给 agent 一组 `ls/read_file/glob/grep/write_file/edit_file`（`deepagents/libs/deepagents/deepagents/middleware/filesystem.py:L170-L181`），并且**工具返回超长时自动落盘**（`_TOO_LARGE_TOOL_MSG`，同文件 `L113`）。
   - **压缩派**：odr 的 `compress_research` 把每个 researcher 的全部消息压成一段 `compressed_research`（`odr/.../deep_researcher.py:L511-L584`）；gptr 用 embedding 相似度压缩 + `MAX_CONTEXT_WORDS=25000` 截断（`gptr/.../deep_research.py:L18,L219`）。
   - **token 预算派**：jina 用 `TokenTracker` 硬预算 + `regularBudget = tokenBudget * 0.85`，留 15% 给"beast mode"兜底（`jina/src/agent.ts:L499`）。

6. **并行度普遍是「信号量 + gather」，不是一个调度器。** 默认并发都很小（2–5），因为搜索 API 限流是主要约束：dzhng `ConcurrencyLimit=2`（`L30`）、odr `max_concurrent_research_units=5`、gptr `deep_research_concurrency=2`、local-deep-research `max_subagent_workers=4`。

7. **「够了就停」的判据高度一致**：迭代次数上限 + 可选显式 `ResearchComplete`/空 queries。所有实现都有一条"迭代到上限"的硬边：`max_search_depth=2`（odr legacy）、`max_researcher_iterations=6` + `max_react_tool_calls=10`（odr 新版）、`MAX_ITERATIONS=3`（gptr）、`max_web_research_loops=3`（local-deep-researcher）、`max_iterations=50`/`max_sub_iterations=8`（LearningCircuit）。

8. **引用落库的方式普遍很弱**：大多是"报告末尾附 URL 列表"或"每段旁边挂 URL 字符串"。
   - dzhng：最终报告末尾拼 `## Sources`（`dzhng/src/deep-research.ts:L144-L146`）。
   - 强一点的：gptr 维护 `citations: Dict[learning -> sourceUrl]`（`gptr/.../deep_research.py:L156-L210`）；u14 把 sources 去重后以 `<source index="N" url="...">` 注入报告 prompt，要求正文写 `[number]` 且**不要在末尾列参考文献**（`u14/src/constants/prompts.ts:L197-L204`）。
   - **没有一个开源项目把「论断 → 证据片段 → 来源」做成可查询的一等实体**（LearningCircuit 的 Topic/lead_source 最接近，见 §2.9）。**这正是 Ariadne「知识框架」可以差异化的地方。**

9. **输出契约几乎全是 markdown 报告**，只有 jina 明确"不做长报告"（只给答案），ii-researcher 有 report_type 分层，其余 JSON 只用于**中间态**（queries/learnings），不是最终产物。

10. **可中断/恢复普遍靠宿主框架**，不是自己实现：LangGraph 的 checkpointer（odr/gptr multi_agents/local-deep-researcher）、Vercel AI SDK 的 `streamText` 流（nicks/u14/morphic）、jina 显式把 `TrackerContext`（TokenTracker + ActionTracker）作为参数传入（`jina/src/agent.ts:L436,L469-L470`）。**唯一自己写了暂停/恢复语义的是 blewish（threading.Event + 键盘暂停）。**

### 1.2 分歧点（对照表）

| 维度 | LangChain 线（odr / deepagents） | dzhng 线（gptr deep / u14） | jina | 学术组织线（STORM / LDR） |
|---|---|---|---|---|
| 主循环 | supervisor-worker（ReAct 包在 worker 里） | 递归 BFS（breadth/depth） | 单 while + switch-case 动作 | pipeline / perspective Q&A |
| 规划粒度 | research brief → 动态委派 | 无全局 plan，只有本轮 queries | gaps 队列（自己长出来的子问题） | outline / topic graph |
| 反思 | `think_tool` + `ResearchComplete` | follow-up questions | 5 类 evaluator + strict | 多视角追问 / rubric |
| 停止 | 迭代上限 or 显式完成 | depth==0 | token 预算 85% + 连续失败 → beast mode | 人工/结构约束 |
| 记忆 | 压缩 + （新）文件系统 | 压缩 + 截断 | **文件系统 + 全量知识项** | SQLite 库 + 主题图 |
| 输出 | 报告 | 报告 | **答案（反对长文）** | 类维基条目 / 主题簇 |

### 1.3 对「cos 上自建 research agent 生成知识框架」最直接的 5 条含义

1. **不要让 agent 直接写最终框架**。所有高产出的实现都是「先把研究结果变成大量小而独立的结构化条目（learnings / knowledge items / notes），最后才由单独一步合成」。Ariadne 应把 `learnings` 换成 `(节点, 关系, 证据)` 三元组，在 supervisor 循环里持续产出，合成只做最后一步。
2. **把「路径」当第一等公民**：jina 的 `gaps` 队列让 agent 自己长出子问题图，LearningCircuit 的 `TopicGraph` 有 `parent_topic_id / child_topic_ids / related_topic_ids`。Ariadne 的图谱天然适合把这两者合一。
3. **证据落库必须有 schema，不能塞在 prompt 里**。这是全开源界的空白（§1.1 第 8 条）。Ariadne 已有 11 张表，这一条是最大结构性优势。
4. **文件系统/工具返回落盘 + grep 检索**是被 deepagents/jina 独立验证过的上下文管理方案，且比摘要压缩**可回溯**（摘要是不可逆的有损变换）。cos 已有 fs 工具族，值得把"大结果自动落盘"作为默认。
5. **必须给预算兜底**：jina 的 reserve-15%-for-beast-mode 与「连续失败 N 次就降级出答案」是唯一把"永远给个结果"写进设计的实现。知识框架生成同样需要"部分框架 + 明确标出未覆盖区域"的降级路径。

---

## 2. 逐项目明细

### 2.1 langchain-ai/open_deep_research ★12,683 · Python · MIT · **archived=true**（pushed 2026-08-10）

**定位**：LangChain 官方的 deep research 参考实现，Deep Research Bench RACE 0.4309（默认配置）。**已归档**（GitHub API `archived: true`；README 里没有迁移公告，description 已被清空 —— 归档原因**未验证**）。

**架构要点（当前版，supervisor 形态）**

主图 4 节点、3 条边，非常短（`src/open_deep_research/deep_researcher.py:L708-L716`）：

```
START → clarify_with_user → write_research_brief → research_supervisor → final_report_generation → END
```

- **clarify_with_user**（`L60-L117`）：结构化输出 `ClarifyWithUser`，允许反问用户；`allow_clarification` 可关。
- **write_research_brief**（`L118-L170`）：一次 LLM 调用把对话压成 `research_brief`，并初始化 supervisor 的双消息上下文。**这是全局规划的唯一时机。**
- **supervisor / supervisor_tools**（`L178-L355`）：主循环。三个工具：`think_tool`（反思，只记一行文本）、`ConductResearch`（委派）、`ResearchComplete`（终止）。委派时 `asyncio.gather` 并发跑子图，**超出 `max_concurrent_research_units` 的调用不是排队而是返回错误消息**（`L300-L325`，注释 `Error: Did not run this research as you have already exceeded...`）。
- **researcher / researcher_tools**（`L365-L508`）：子图内层 ReAct 循环，`tool_call_iterations >= max_react_tool_calls` 或 `ResearchComplete` 时进入压缩。搜索工具调用也是 `asyncio.gather` 并行（`L472-L480`）。
- **compress_research**（`L511-L584`）：把该 researcher 的全部 tool/AI 消息压成 `compressed_research`，同时保留原始 `raw_notes`。**token 超限时用 `remove_up_to_last_ai_message` 丢最早的一轮再重试，最多 3 次**（`L545-L565`）。
- **final_report_generation**（`L607-L706`）：把 `notes` 拼成 `findings` 交给报告模型；token 超限时**按 `model_token_limit * 4` 估字符数，之后每次 ×0.9 截断重试**（`L672-L684`）——很粗暴但有效。

**关键配置默认值**（`src/open_deep_research/configuration.py`）

| 字段 | 默认 | 行 |
|---|---|---|
| `max_structured_output_retries` | 3 | L42 |
| `max_concurrent_research_units` | 5 | L64 |
| `search_api` | `tavily` | L78 |
| `max_researcher_iterations` | 6 | L94 |
| `max_react_tool_calls` | 10 | L107 |
| `summarization_model` | `openai:gpt-4.1-mini` | L121 |

检索后端只有 4 种（`SearchAPI` enum `L11-L17`）：Tavily、OpenAI native web search、Anthropic native web search、none；**MCP 是正交的另一条工具来源**（`utils.py:L449-L520`，OAuth token 交换在 `L250-L385`）。**没有 Bing/SearXNG/Google 直连**。
网页内容先经 `summarize_webpage` 摘要再进上下文（`utils.py:L175-L218`，`max_content_length` 控制），这是它控制 token 的主要手段之一。

**三个变体（`src/legacy/`，README + `legacy/legacy.md:L116-L168` 有官方对比）**

1. **Plan-and-Execute（`legacy/graph.py`，503 行）**
   `generate_report_plan`（`L43`）产出 `Sections(List[Section])`，`Section = {name, description, research: bool, content}`（`legacy/state.py:L5-L17`）——**这就是最接近「知识框架骨架」的现成设计：每个节点自带"是否需要检索"的布尔位。**
   `human_feedback`（`L142-L192`）用 **LangGraph `interrupt()`** 做人审，可改 plan 或直接批准；批准后用 **`Send()` API 并行 fan-out 每个 section**（`L181`，`L451-L466`）。
   每个 section 是可中断的 ReAct：`generate_queries`(L194) → `search_web`(L235) → `write_section`(L268) → **`Feedback{grade: pass|fail, follow_up_queries}` 反思**，`grade=="pass" or search_iterations >= max_search_depth` 才收工（`L340-L355`）。`max_search_depth` 默认 **2**、`number_of_queries` 默认 **2**（`legacy/configuration.py:L46`）。
2. **Multi-Agent（`legacy/multi_agent.py`，487 行）**
   supervisor + N 个 researcher，`Send("research_team", ...)` 并行（`L306`），且每个 agent 的工具面不同（`get_supervisor_tools` L161 / `get_research_tools` L176）。比 workflow 快但质量差（README 自述 "less performant"）。
3. **当前版（supervisor-worker + 压缩）** → 见上。

**对 Ariadne 可复用点**

- **`Section.research: bool` 这个"节点是否落地检索"的设计**，可直接映射到知识框架的节点类型（概念节点 vs 待验证节点）。
- **`Feedback{grade, follow_up_queries}` 的结构化反思**：把"反思"约束成枚举 + 查询列表，比自由文本反思更可控，也更容易写进契约校验器。
- **已知失败模式**：① 并发超额不排队只报错，模型需要重试同一批（`L300-L325` 的注释即承认）；② `supervisor_tools` 的 except 分支里写着 `or True`，**任何异常都会直接终止研究阶段**（`L336-L344`），这是仓库里一处明显的坏味道；③ 归档且 README 无迁移说明，长期不可依赖。

**证据链接**
- https://github.com/langchain-ai/open_deep_research/blob/main/src/open_deep_research/deep_researcher.py#L708-L716
- https://github.com/langchain-ai/open_deep_research/blob/main/src/open_deep_research/configuration.py#L94-L120
- https://github.com/langchain-ai/open_deep_research/blob/main/src/legacy/graph.py#L142-L192
- https://github.com/langchain-ai/open_deep_research/blob/main/src/legacy/legacy.md#L116-L168

---

### 2.2 langchain-ai/deepagents ★30,028 · Python · MIT · 活跃（pushed 2026-10-08）

**定位**：LangChain 现役的「batteries-included agent harness」。它**不是** deep research 专用，但它是 open_deep_research 同 org 的接续方向，且把 odr 那一代的手写 supervisor 全部下沉成了可复用 middleware。**odr 归档与它的关系为「强相关但未见官方明文声明」→ 关系表述为未验证。**

**架构要点**（`libs/deepagents/deepagents/graph.py`，1011 行）

`create_deep_agent()`（`L277`）组装的是一个 middleware 栈（`L719,L825,L890-L920`）：

| Middleware | 文件 · 行数 | 作用 |
|---|---|---|
| `FilesystemMiddleware` | `middleware/filesystem.py` · 3739 | fs 工具 + **工具结果超长自动落盘**（`L113`）+ 路径权限 |
| `SubAgentMiddleware` | `middleware/subagents.py` · 1007 | `task` 工具委派给**独立上下文窗口**的子 agent；支持 `mode="fork"` 继承父对话（`L79`）；默认带一个 `researcher` 子 agent（`L236`） |
| `SummarizationMiddleware` | `middleware/summarization.py` · 2314 | 长线程摘要压缩 |
| `AsyncSubAgentMiddleware` | `middleware/async_subagents.py` · 931 | 异步子 agent |
| `memory` / `rubric` / `skills` | `middleware/memory.py` 417 / `rubric.py` 1438 / `skills.py` 1432 | 跨会话记忆、评分标准、技能包 |

fs 工具集是固定的 6 个：`ls / read_file / glob / grep / write_file / edit_file`，且每个工具绑定一个权限算子（`_DEFAULT_FS_TOOL_OPS`，`L170-L179`）——**读操作与写操作在工具层就分离了权限**，这跟 Ariadne「门槛在工具层」的做法同源。

**对 Ariadne 可复用点**

- **「工具返回过大 → 自动落盘 + 在 ToolMessage 里给路径」**（`filesystem.py:L113`）：比摘要压缩可回溯，且能避免一次性打爆 context。cos 的 fs 工具族加这一条成本很低。
- **子 agent 的两种模式（独立上下文 vs fork 继承）**：Ariadne 若要做多线并行（如同时抽节点与抽关系），fork 模式能省掉重复的领域上下文重建。
- **已知局限（README 明示）**：它是通用 harness，**默认面向"长跨度代码/多步任务"，没有针对 research 的查询生成、引用落库、来源可信度**——research 需要自己加。且代码体量巨大（libs 下去掉测试仍有 ~3 万行），直接借用会带来依赖负担。

- https://github.com/langchain-ai/deepagents/blob/main/libs/deepagents/deepagents/graph.py#L277-L300
- https://github.com/langchain-ai/deepagents/blob/main/libs/deepagents/deepagents/middleware/filesystem.py#L113-L181
- https://github.com/langchain-ai/deepagents/blob/main/libs/deepagents/deepagents/middleware/subagents.py#L75-L100

---

### 2.3 assafelovic/gpt-researcher ★29,953 · Python · Apache-2.0 · 活跃（pushed 2026-10-01）

**定位**：最流行的开源 research agent（★近 3 万）。**它其实有两个不同的东西**：默认的「plan → 并行 sub-query → 写报告」，以及后加的 **deep research 递归 BFS skill**，外加一个独立的 **multi_agents/** 编辑部流水线。

**架构要点**

**(a) 默认流水线**（`gpt_researcher/skills/researcher.py`，1148 行）
`conduct_research`（`L97`）按 `report_source`（web / local / hybrid / azure / langchain-docs）选路径。web 路径：`plan_research`（`L68`）→ `plan_research_outline` 产出 sub_queries → **`asyncio.gather` 并行跑每个 sub_query**（`L388-L398`）→ 合并 context。
`visited_urls` **刻意不在入口清空**，注释明确说这是为了跨 subtopic 复用、避免重复抓取（`L110-L112`）——**这是"去重状态要被继承而不是被重置"的少见显式设计**。

**(b) deep research skill**（`gpt_researcher/skills/deep_research.py`，654 行）
dzhng 算法的 Python 化：
- `MAX_CONTEXT_WORDS = 25000`（`L18`）+ `trim_context_to_word_limit`（`L219`）。
- 默认 `breadth=3 / depth=2 / concurrency=2`（`L253-L255`，来自 config `deep_research_breadth/depth/concurrency`）。
- `deep_research()`（`L386`）递归：本轮 `breadth` 条查询 → `asyncio.Semaphore` 限流并发 → 每查询抽 `learnings + citations + followUpQuestions + researchGoal` → `new_breadth = max(2, breadth//2)`、`depth-1` 递归（`L540-L565`）。
- **两处显式的"别空转"补丁**（值得学）：① 生成了 0 条 query 直接停（`L420-L430`）；② 本层所有分支都失败时直接停，注释点名 issue #1579，避免"从空 goals 无限生成 follow-up"（`L503-L520`）。
- `citations: Dict[learning -> sourceUrl]` 是 learnings 与来源的绑定实体（`L156-L210`）。

**(c) 上下文压缩**（`gpt_researcher/skills/context_manager.py` 163 行 + `context/compression.py` 265 行）
用 embedding 相似度选 context 片段，`SIMILARITY_THRESHOLD=0.42`、`MAX_SEARCH_RESULTS_PER_QUERY=5`、`MAX_ITERATIONS=3`（`gpt_researcher/config/variables/default.py:L6,L22,L26`）。`skills/curator.py`（114 行）用 LLM 给来源排序，**默认关**（`CURATE_SOURCES=False`）。

**(d) multi_agents 流水线**（`multi_agents/agents/orchestrator.py`，172 行）
LangGraph `StateGraph`，节点：`browser → planner → human → researcher → writer → fact_checker → visualizer → publisher`（`L65-L105`）。
**两条有界回环**：人审 `accept/revise`（`max_plan_revisions=3`，`multi_agents/task.json:L4`）、事实核查 `accept/revise`（`max_fact_check_revisions`）。注释明确写"超过上限 `route_human_feedback` 会抛异常 / 当作 accept"（`L107-L135`）——**是把"回环爆炸"当显式失败处理的正面例子**。

**(e) 检索后端**：`gpt_researcher/retrievers/` 下 **23 个后端**（tavily、bing、brave、google、duckduckgo、searx、serpapi、serper、searchapi、exa、arxiv、pubmed_central、semantic_scholar、openalex、mcp、bocha、crw、getxapi、groundroute、xquik、custom…），默认 `RETRIEVER=tavily`。

**对 Ariadne 可复用点**

- **"分支全失败就停"的显式短路**（`deep_research.py:L503-L520`）：知识框架生成同样会在检索全失败时无限重构，必须显式短路并把"未覆盖"写进产物。
- **有界回环 + 超限即抛/降级**（orchestrator `L107-L135`）：比"静默接受质量差的 plan"更可诊断。
- **已知失败模式（README / 代码注释自认）**：① 成本高（README 给出评测花费 45.98–187.09 美元/100 题）；② `deep_agents/BENCHMARK.md` 显示它自己在做宽度/混合基准，说明 breadth/depth 调参不稳；③ `CURATE_SOURCES` 默认关，说明 LLM 来源排序的性价比存疑。

- https://github.com/assafelovic/gpt-researcher/blob/main/gpt_researcher/skills/deep_research.py#L503-L565
- https://github.com/assafelovic/gpt-researcher/blob/main/gpt_researcher/skills/researcher.py#L97-L115
- https://github.com/assafelovic/gpt-researcher/blob/main/multi_agents/agents/orchestrator.py#L65-L135

---

### 2.4 dzhng/deep-research ★19,769 · TypeScript · MIT · 活跃（pushed 2026-04-11）

**定位**：**整个品类的参考实现**（OpenAI Deep Research 开源复刻的第一波），代码只有 877 行 TS，但 gptr / u14 / 大量 fork 都抄它。算法极其干净，值得逐行读。

**架构要点**（`src/deep-research.ts`，294 行）

| 环节 | 代码 | 说明 |
|---|---|---|
| 生成 SERP 查询 | `generateSerpQueries` `L40-L79` | `generateObject` + zod schema，每条 query 强制带 `researchGoal`（"先讲目标，再讲拿到结果后怎么推进"） |
| 每轮抽取 | `processSerpResult` `L81-L118` | 返回 `{learnings[], followUpQuestions[]}`，`numLearnings=3`、`numFollowUpQuestions=3` |
| 网页截断 | `L92-L94` | 每篇 markdown 先 `trimPrompt(content, 25_000)` |
| 并发 | `pLimit(ConcurrencyLimit=2)` `L30,L216` | Firecrawl `limit: 5, timeout: 15000` |
| 递归 | `L230-L263` | `newBreadth = ceil(breadth/2)`、`newDepth = depth-1`；`nextQuery` = researchGoal + follow-up directions |
| 去重 | `L291-L292` | `new Set()` 合并 learnings / visitedUrls |
| 错误 | `L275-L285` | 单条查询失败**只记日志并返回空**，不影响兄弟分支 |
| 报告 | `writeFinalReport` `L120-L147` | 要求"包含 ALL the learnings"，然后**在末尾拼 `## Sources` 列表** |

token 管理靠 `trimPrompt`（`src/ai/providers.ts:L65-L98`）：默认 `contextSize=128000`，超出则**递归截断**。CLI（`src/run.ts`，120 行）先跑 `generateFeedback`（3 个澄清问题，`src/feedback.ts:L7-L28`）再研究。

**对 Ariadne 可复用点**

- **`researchGoal` 字段是被严重低估的设计**：它把"为什么搜这条"显式化，并直接成为下一轮的查询上下文（`L251-L254`）。知识框架里等价物是"这条边/这个节点为何需要验证"。
- **分级降级**：单分支失败 → 返回空；全层失败 → 上层自然收敛；到了 depth 0 → 出报告。**每层都不抛异常**，这使长跑稳定，代价是"静默丢失"（没有 failed 标记）。
- **已知失败模式**：① 无引用级溯源，只有末尾 URL 列表；② 无 checkpoint，进程死掉全丢；③ `FirecrawlApp` 强绑定单一供应商（README 未提其他后端）；④ 递归是"每条 query 各自递归"，`breadth` 会指数衰减，深度 >3 时几乎没有查询（`ceil` 衰减），README 也建议 depth 1–5。

**证据**：https://github.com/dzhng/deep-research/blob/main/src/deep-research.ts#L176-L293 · https://github.com/dzhng/deep-research/blob/main/src/ai/providers.ts#L65-L98

---

### 2.5 huggingface/smolagents · Open Deep Research（code agent 形态）★29,736 · Python · Apache-2.0

**定位**：用 CodeAgent（**写 Python 并在解释器里执行**）复刻 OpenAI Deep Research 的 GAIA 级 agent。README 自称 **GAIA validation pass@1 = 55%，OpenAI 原版 67%**。

**架构要点**（`examples/open_deep_research/run.py`，仅 **125 行**）

两级 agent，全部靠框架的 `managed_agents`：**

- **manager = `CodeAgent`**（`L101-L109`）：`max_steps=12`、`planning_interval=4`、`additional_authorized_imports=["*"]`、`tools=[visualizer, TextInspectorTool(model, 100_000)]`。
- **search_agent = `ToolCallingAgent`**（`L82-L96`）：`max_steps=20`、`planning_interval=4`、`provide_run_summary=True`，工具是 `GoogleSearchTool(provider="serper") + VisitTool/PageUp/PageDown/Finder/FindNext/ArchiveSearchTool/TextInspectorTool`。
- **委托消息被刻意改写**：往 `managed_agent.task` 模板追加"可导航 .txt / 非 HTML 用 inspect_file_as_text / 信息不足可用 `final_answer` 请求澄清"（`L97-L99`）。
- 浏览器是一个 `SimpleTextBrowser`（`scripts/text_web_browser.py`，567 行）**把网页转成带行号的文本**，配合 PageUp/PageDown/Finder 做"文本浏览器"——这是它不依赖截图/多模态的关键。

**`planning_interval=4` 是这里最重要的参数**：框架每 4 步重新让 agent 生成/更新一次 plan——**这是本报告中少数"周期性全量再规划"的实现之一**。

**对 Ariadne 可复用点**

- **周期性再规划（每 N 步）比"只在开头规划一次"更适合长任务**，且实现成本只是循环里加个计数器。
- **文本浏览器 + Finder/分页工具**：把网页降维成可 grep 的文本，是控制 context 的实用手法（Ariadne 的 fs + grep 工具族已有同构能力）。
- **已知失败模式 / 风险（重要）**：① `additional_authorized_imports=["*"]`（`L106`）——**沙箱默认是本地 Python 解释器**，等于给模型任意代码执行权；示例里未启用 E2B/Docker（smolagents 主线提供 `sandboxed_execution.py`，但此例未用）；② 硬编码 `o1` 且 README 警告需 tier-3 权限、o1 对部分用户不可用；③ `text_limit=100000` 字符是硬编码，长文档静默截断。

**证据**：https://github.com/huggingface/smolagents/blob/main/examples/open_deep_research/run.py#L60-L111 · https://github.com/huggingface/smolagents/blob/main/examples/open_deep_research/README.md

---

### 2.6 nickscamara/open-deep-research ★6,294 · TypeScript · 非标准许可(NOASSERTION) · 停止维护迹象（pushed 2025-05-07）

**定位**：**把 deep research 做成 chat 应用里的一个 tool**（Vercel AI SDK + Next.js + Firecrawl），不是独立 agent 进程。适合看"如何把研究能力嵌进产品"。

**架构要点**（`app/(chat)/api/chat/route.ts`）

- 宿主循环是 `streamText({ maxSteps: 10 })`（`L183-L189`）——**agent 循环完全交给 AI SDK**，通过 `experimental_activeTools` 开关 deepResearch 工具（`L68,L189`）。
- `deepResearch` 工具（`L312` 起）是一个**内嵌的状态机而非多 agent**：
  `researchState = { findings[], summaries[], nextSearchTopic, urlToSearch, currentDepth, failedAttempts, maxFailedAttempts: 3, completedSteps, totalExpectedSteps: maxDepth*5 }`（`L317-L330`），默认 `maxDepth = 7`。
- **硬时间预算**：`timeLimit = 4.5 * 60 * 1000`（4 分 30 秒），`analyzeAndPlan` 每轮把 `timeRemainingMinutes` 喂给模型，并指示"**剩不到 1 分钟就 `shouldContinue=false`，给最终合成留时间**"（`L392-L432`）。**这是"给收尾留预算"最直白的实现。**
- `analyzeAndPlan` 要求模型返回严格 JSON：`{analysis:{summary, gaps[], nextSteps[], shouldContinue, nextSearchTopic, urlToSearch}}`——**gaps 显式成为状态**。
- 全程用 `dataStream.writeData({type:'progress-init'|'activity-delta'|'source-delta', ...})` 把进度/来源单条流给前端。

**对 Ariadne 可复用点**

- **显式时间/预算闸门 + "留出收尾预算"的提示词**：比事后截断友好得多。
- **`gaps[]` 作为一等状态字段**（与 jina 的 gaps 队列同构，独立出现两次 → 是稳定模式）。
- **已知失败模式**：① `failedAttempts/maxFailedAttempts=3` 触发什么行为**未追溯完整**（本报告未验证）；② 强依赖 Firecrawl 与单轮 4.5 分钟，长任务无法续跑；③ 无 checkpoint，流断即丢；④ 仓库最后提交 2025-05，**已 17 个月无更新**。

**证据**：https://github.com/nickscamara/open-deep-research/blob/main/app/(chat)/api/chat/route.ts#L312-L432

---

### 2.7 jina-ai/node-DeepResearch ★5,237 · TypeScript · Apache-2.0 · 活跃（pushed 2026-05-01）

**定位**：本报告里**工程密度最高、最值得逐行读**的实现。Jina 明确声明它与 OpenAI/Gemini 路线不同：**不做长文报告，只追求"通过迭代找对答案"**（README 顶部的 IMPORTANT 块明说 "We don't optimize for long-form articles"）。

**架构要点**（`src/agent.ts`，1212 行）

**主循环是一个 while + switch-case（动作空间 6 个）**，不是 ReAct 框架：

```ts
while (context.tokenTracker.getTotalUsage().totalTokens < regularBudget) { ... }
```
（`L521`；`regularBudget = tokenBudget * 0.85`，`L499`）

核心机制逐条：

1. **`gaps` 队列 = 自生长的子问题图**（`L473,L483`）。每步 `currentQuestion = gaps[totalStep % gaps.length]`（`L537`）——**轮转而不是 FIFO**，保证长尾子问题不被饿死。
2. **动作可用性动态收窄**（这是精髓）：每轮根据状态决定哪些动作可被模型选中——
   `allowReflect = allowReflect && gaps.length <= MAX_REFLECT_PER_STEP`（`L524`）；
   `allowRead = allowRead && weightedURLs.length > 0`（`L566`）；
   `allowSearch = allowSearch && weightedURLs.length < 50`（`L568`，**URL 太多时禁用搜索**）；
   schema 也随可用动作重建（`L584`，`SchemaGen.getAgentSchema(allowReflect, allowRead, allowAnswer, allowSearch, allowCoding, currentQuestion)`）。**不是靠提示词说"别搜了"，而是结构上不给这个选项。**
3. **形式化 evaluator（5 类指标）**：`evaluateQuestion` 先判定该问题需要哪些评估——`needsDefinitive / needsFreshness / needsPlurality / needsCompleteness`（`src/tools/evaluator.ts:L580-L583`），对原始问题额外强制一项 `strict`（`agent.ts:L542-L546`）；`evaluateAnswer` 再按类型分发（`evaluator.ts:L637-L649`）。每个指标有 `numEvalsRequired = maxBadAttempts(默认2)` 的次数预算，**失败一次就减一，减到 0 说明"怎么答都不过"，放弃并进入 beast mode**（`agent.ts:L725-L752`）。
4. **失败也会变成知识**：答案被判 fail 时，用 `analyzeSteps` 生成 recap/blame/improvement，包装成一个 `allKnowledge` 条目（"Why is the following answer bad for..."，`L754-L772`），并 `allowAnswer = false` **禁止下一步再答**（`L785`），`diaryContext` 清空。
5. **beast mode（预算兜底）**：连续失败达上限或预算将尽时，关闭所有探索动作，只允许"决断式作答"（`L700` 注释 "give up, route to beast mode"）。Jina 博客给出了对应实现片段与理由："To avoid wasting tokens on unproductive paths... we activate beast mode to guarantee that we deliver some answer rather than none."
6. **检索质量链**：`rankURLs`（Jina Reranker 语义排序）→ **`keepKPerHostname(weightedURLs, 2)` 提升来源多样性**（`L557-L565`）→ 抓取时用 `dedupQueries` 与 `rewriteQuery` 二次改写查询（`L813-L830`）。
7. **token 预算是一等对象**：`TokenTracker`（`src/utils/token-tracker.ts:L7-L32`）记录每次 LLM 调用的 usage 并广播事件；`ActionTracker`（43 行）记录每一步的动作轨迹供调试/评测。
8. **多 agent 是可选开关**：`teamSize > 1` 时用 `researchPlan()` 拆子问题并对每个子问题**递归调用 `getResponse(..., teamSize=1)` 并 `Promise.all` 并行**，最后把子答案合并、引用按 URL 去重（`L845-L875`）。默认 `teamSize=1`。
9. **可恢复性**：`getResponse(..., existingContext?)` 接受外部传入的 `TrackerContext`（`L436,L469-L470`），**状态对象与函数调用解耦**，因此宿主可以自己持久化。

**硬上限**（`src/utils/schemas.ts:L6-L9`）：`MAX_URLS_PER_STEP=5`、`MAX_QUERIES_PER_STEP=5`、`MAX_REFLECT_PER_STEP=2`、`MAX_CLUSTERS=5`。

**对 Ariadne 可复用点（三条，都是高质量的）**

- **「动作可用性收窄」取代「提示词劝阻」**：把"不该做"变成 schema 上不存在。与 Ariadne「硬约束不靠提示词自觉，enforce 在工具层」是同一条哲学，这里给出了**动作空间维度**的具体做法。
- **`gaps` 轮转队列 + 每步只处理一个 gap**：天然形成"广度优先但不丢长尾"的子问题调度，且 `gaps` 就是知识框架的**待验证节点队列**。
- **失败知识化（negative knowledge）+ 预算兜底（beast mode）**：把"答错的原因"存成可检索条目，并在预算尽头保证产出部分结果。对知识框架而言等价于"把证伪/冲突也作为节点入库"，这是 Ariadne 目前 11 表里值得检查是否覆盖的一环。
- **已知失败模式（README/blog 自认）**：① 明确不做长报告（对"生成知识框架"是够用的，对"生成综述"不够）；② 单线程状态机 + 全局预算，长任务无法中途人工干预；③ 博客中的主循环片段（`while (tokenUsage < tokenBudget && badAttempts <= maxBadAttempts)`、`gaps.shift()`）与当前源码（`gaps[totalStep % gaps.length]`）**不一致**，说明该文描述的是较早版本，**引用博客需注意版本漂移**；④ `minRelScore` 默认 0.8 很严，可能过滤掉大量可用来源（未验证实际影响）。

**证据链接**
- https://github.com/jina-ai/node-DeepResearch/blob/main/src/agent.ts#L521-L600
- https://github.com/jina-ai/node-DeepResearch/blob/main/src/agent.ts#L700-L790
- https://github.com/jina-ai/node-DeepResearch/blob/main/src/tools/evaluator.ts#L560-L600
- https://github.com/jina-ai/node-DeepResearch/blob/main/src/utils/schemas.ts#L6-L9
- 工程博客：https://jina.ai/news/a-practical-guide-to-implementing-deepsearch-deepresearch/（Part II: https://jina.ai/news/snippet-selection-and-url-ranking-in-deepsearch-deepresearch/）

---

### 2.8 langchain-ai/local-deep-researcher（原名 **ollama-deep-researcher**）★9,363 · Python · MIT · 活跃（pushed 2026-09-20）

> ⚠️ **重要身份修正**：`github.com/langchain-ai/ollama-deep-researcher` **已重命名**为 `local-deep-researcher`。用旧 URL `git clone` 会得到新仓库（本次实测：clone 出的 `README.md` 标题是 "# Local Deep Researcher"，`git remote -v` 仍显示旧名）。**它与 `LearningCircuit/local-deep-research` 是两个完全不同的项目**，切勿合并统计。

**定位**：极小的（全部源码 1166 行）「本地模型版」迭代研究循环，是 LangGraph 官方教程级示例。

**架构要点**（`src/ollama_deep_researcher/graph.py`，465 行）

线性五节点 + 一条条件边，**教科书式的 reflect-and-repeat**：

```
START → generate_query → web_research → summarize_sources → reflect_on_summary
                                          ↑                        │
                                          └── route_research ──────┘
                                     (research_loop_count <= max_web_research_loops)
                                                    │ else
                                                    ↓
                                            finalize_summary → END
```
（节点 `L121-L125`，边 `L128-L133`，路由 `reflect_on_summary` 内 `L98-L111`）

- `generate_query`（`L138`）：结构化输出，且**带 fallback query** —— 结构化解析失败时退回一个可用查询（`L63-L95`），而不是崩掉。
- `web_research`（`L192`）：按 `search_api` 分派。
- `summarize_sources`（`L265`）：**滚动摘要**——把 `<Existing Summary>` 和新检索结果一起喂进去增量更新 `running_summary`，并 `strip_thinking_tokens`（`L324-L326`）。
- `reflect_on_summary`（`L331`）：产出下一个 `search_query`，即"知识缺口 → 新查询"。
- `finalize_summary`（`L387`）：**按行去重来源**（`unique_sources`，`L407-L421`）。
- 配置：`max_web_research_loops` 默认 **3**、`local_llm` 默认 `llama3.2`、`search_api ∈ {perplexity, tavily, duckduckgo, searxng}`、`fetch_full_page` 开关（`configuration.py:L19-L40`）。另有 `use_tool_calling` 兼容 gpt-oss（README 警告 gpt-oss 不支持 JSON mode）。
- 状态极小：`state.py` 只有 23 行。

**对 Ariadne 可复用点**

- **滚动摘要（rolling summary）作为"已确立知识"的单点累积**：极简且有效，适合当基线；但它是**有损不可回溯源**的，比 jina/deepagents 的落盘方案弱。
- **structured-output 一定配 fallback**（`L63-L95`）：本地小模型结构化输出失败率不低，这是低成本高收益的健壮性设计。
- **已知失败模式（README 自认）**：① gpt-oss 等模型不支持 JSON mode，需切 tool calling，README 有显式 WARNING；② 循环固定次数（默认 3），没有自适应停止；③ 来源只是去重后的行列表，无溯源；④ 完全依赖 LangGraph Studio/checkpointer，脚本外无状态。

**证据**：https://github.com/langchain-ai/local-deep-researcher/blob/main/src/ollama_deep_researcher/graph.py#L121-L133 · https://github.com/langchain-ai/local-deep-researcher/blob/main/src/ollama_deep_researcher/configuration.py#L19-L40

---

### 2.9 LearningCircuit/local-deep-research ★9,165 · Python · 活跃（pushed 2026-10-08）· **237,367 行 Python**

**定位**：本清单里**唯一的"产品级"系统**：自托管、隐私优先（SQLCipher 加密库、egress 策略）、带 Web UI、RAG 资料库、Zotero 同步、定时任务、基准测试、38+ 检索源。它不是"一个 agent"，而是**一个可插拔的多策略研究平台**。

**架构要点：策略（strategy）是一等抽象**

`advanced_search_system/strategies/`（共 7629 行）与设置项里给出的官方定位（`src/local_deep_research/defaults/default_settings.json` 的 `search.search_strategy` 描述，`L1282`）：

| 策略 | 文件 · 行数 | 官方定位 |
|---|---|---|
| `langgraph-agent` | `langgraph_agent_strategy.py` · 3486 | "Autonomous agentic research where the LLM decides what to search and when to synthesize"（**默认值**） |
| `topic-organization` | `topic_organization_strategy.py` · 1801 | "Organizes research around discovered topic clusters" |
| `source-based` | `source_based_strategy.py` · 646 | "Finds and extracts from sources（适合综合研究）" |
| `focused-iteration` | `focused_iteration_strategy.py` · 551 | "entity-based progressive exploration（面向事实问答，README 称 ~95% SimpleQA）" |
| `news` / `followup` | `news_strategy.py` 299 / `followup/enhanced_contextual_followup.py` 427 | 新闻订阅 / 追问 |

**最值得 Ariadne 借鉴的：`findings/topic.py`（191 行）里的 Topic / TopicGraph —— 全报告中最接近"知识框架"的现成数据结构。**

```python
@dataclass
class Topic:
    id: str; title: str
    lead_source: Dict[str, Any]                      # 代表该主题的主来源
    supporting_sources: List[Dict] = ...
    rejected_sources: List[Dict] = ...               # 被否定的来源也留存
    related_topic_ids: List[str] = ...
    parent_topic_id: Optional[str] = None
    child_topic_ids: List[str] = ...

@dataclass
class TopicGraph:
    topics: Dict[str, Topic] = ...
    # add_topic / link_topics(双向) / set_parent_child / get_root_topics / get_related_topics
```
（`L8-L26,L60-L120`）。`TopicOrganizationStrategy` 的工作方式是**用 LLM 逐个来源迭代归并主题**，且**随机打乱来源顺序以消除顺序偏置**（`topic_organization_strategy.py:L247-L306`，注释 "Shuffle sources to avoid ordering bias in topic organization"）。

**langgraph-agent 策略的并行子 agent 设计**（`langgraph_agent_strategy.py`）

- `research_subtopic` 工具在**固定的 worker 池**里跑子 agent：`max_subagent_workers` 默认 **4**，超出任务的子主题**排队**而不是报错（与本报告 §2.1 odr 的"超额报错"形成对比），每个排队子任务保留自己的计时（`L99-L135,L1522-L1543,L1610-L1623`）。
- **每个子 agent/lead 有独立的 fetch 预算**（`langgraph_agent.max_fetches` 默认 2，注释解释："防止 agent 把递归/turn 预算耗在抓页面上而不是搜索推理上"），用 `ContextVar` 区分当前 subagent（`L1071-L1116`）。
- `SUBAGENT_TIMEOUT_SECONDS = 1800`（30 分钟/子 agent，`L99`）。
- 关键配额（`default_settings.json`）：`langgraph_agent.max_iterations=50`、`max_sub_iterations=8`、`include_sub_research=True`、`max_subagent_workers=4`；`search.iterations=3`、`questions_per_iteration=1`、`max_results=50`、`snippets_only=True`、`max_filtered_results=20`、`search.tool=searxng`。

**引用处理是三档可换的策略**（`citation_handler.py` 108 行 + `citation_handlers/`）：`standard` / `forced_answer` / `precision_extraction`，按设置委派（`L38-L85`）。另有 `text_optimization/citation_formatter.py`（2218 行）做引用渲染。

**检索源**：`web_search_engines/engines/` 下 38 个实现，含 **SearXNG（默认）、Tavily、Brave、DDG、Google PSE、arXiv、PubMed、Semantic Scholar、OpenAlex、Wikipedia、Wayback、Elasticsearch、GitHub、StackExchange、OpenLibrary、NASA ADS、Zenodo、以及"library"（本地文档库 RAG）**。

**对 Ariadne 可复用点**

- **Topic/TopicGraph 直接可抄形状**：`lead_source + supporting_sources + rejected_sources` 三分类，加上 `parent/child/related` 三种边 —— 这正是"知识框架"需要的节点/边/证据类型，且证明了 `rejected_sources` **值得落库**（记录"看过但否定"对后续推理有用）。
- **"逐个来源归并 + 打乱顺序"** 的 anti-bias 手法：比一次性让 LLM 从 50 条来源里选题有更稳定的结果。
- **per-subagent 资源预算（fetch 次数、超时、递归上限）三层分离**：直接对应 Ariadne 的多线并行场景。
- **已知局限**：① 体量巨大（去重后仍 23 万行 Python），依赖面广（FastAPI/加密库/前端/Playwright），**不可作为库直接借用，只能借鉴设计**；② README 自认"不适合共享部署"的明文降级路径 `LDR_BOOTSTRAP_ALLOW_UNENCRYPTED=true` 会**明文存 SQLite 且不校验密码**（README `L98`）；③ 策略数量多但缺少跨策略的统一质量对比（`community_benchmark_results/` 存在但**未验证**其可比性）。

- https://github.com/LearningCircuit/local-deep-research/blob/main/src/local_deep_research/advanced_search_system/findings/topic.py#L8-L120
- https://github.com/LearningCircuit/local-deep-research/blob/main/src/local_deep_research/advanced_search_system/strategies/topic_organization_strategy.py#L247-L306
- https://github.com/LearningCircuit/local-deep-research/blob/main/src/local_deep_research/defaults/default_settings.json#L1282-L1291

---

### 2.10 TheBlewish/Automated-AI-Web-Researcher-Ollama ★3,018 · Python · MIT · 活跃（pushed 2026-09-02）

**定位**：单文件风格的本地 Ollama 全自动研究者 + curses TUI，主打「**无限期地研究下去，直到你喊停**」。作者自述是第二个程序，README 直说 "This is a prototype"。

**架构要点**（`research_manager.py`，1481 行）

- 主循环 `_research_loop`（`L838`）：**外层 while 无总次数上限**，直到 `should_terminate` / `shutdown_event`：
  `1) 生成 5 个带优先级的 focus areas → 2) 按优先级逐个 → 3) 每个 area 生成查询 → 检索/抓取 → 4) 所有 focus 处理完后，用已有发现"再生成一批新的 focus areas"，形成持续发散`（README "Here's How It Works" 第 2–4 步；循环体 `L844-L900`）。
- 状态与并发：`searched_urls: Set[str]`（`L608`）做 URL 去重；`ResearchFocus`（含 `priority`）来自 `strategic_analysis_parser.py`（219 行，`_extract_research_areas` L154）带 3 次重试。
- **暂停/恢复是自己实现的**：`self.research_paused` 在循环的每个层级各插一次 `while ... time.sleep(1)`（`L844,L876,L894`），`should_terminate` 是 `threading.Event`（`L597`）。
- 产出：**所有抓到的正文 + 来源 URL 持续写入一个研究文本文件**（README 第 3 步），退出时全量回顾生成总结，然后进入问答模式。
- 检索后端：DuckDuckGo（README 致谢）；抓取在 `web_scraper.py`（149 行）。

**对 Ariadne 可复用点**

- **"先把原始素材落文件，最后再全量回顾"** —— 与 jina / deepagents 的思路一致，是这个品类的稳定解。
- **focus areas 带 priority + 每轮结束后重新生成 focus**：一种廉价的"长跑自主发散"机制，可以用在 Ariadne 的探索阶段（发现新概念 → 生成新的验证目标）。
- **已知失败模式（README 自认 + 代码可见）**：① "prototype"，仅在 `phi3:3.8b-mini-128k-instruct` 上验证过；② Windows 支持在另一个 feature 分支上，主线不可用；③ 无总预算、无质量评估，可能长时间空转；④ 暂停用 `time.sleep(1)` 轮询，非事件驱动。

**证据**：https://github.com/TheBlewish/Automated-AI-Web-Researcher-Ollama/blob/main/research_manager.py#L838-L900 · https://github.com/TheBlewish/Automated-AI-Web-Researcher-Ollama/blob/main/README.md

---

### 2.11 Intelligent-Internet/ii-researcher ★504 · Python · Apache-2.0 · 活跃（pushed 2026-07-02）

**定位**：**推理模型（DeepSeek-R1 系）驱动的 deep search agent**，强调"浏览网页 → 推理 → 写全引用答案"。README 称用 DeepSeek-R1-0528 在 Google Frames benchmark 上 **84.12%**。规模小而结构清晰（`ii_researcher/reasoning/` 共 3670 行）。

**架构要点**

- 循环在 `reasoning/agent.py` 的 `ReasoningAgent.run()`（`L107-L113`）：`turn = 0; while True:` —— **纯 turn 循环，无显式步数常量**（上限**未验证**，可能在 config 里）。
- **模型输出被解析成 `Action` 对象**（`reasoning/models/action.py` 86 行），动作经 `tools/registry.py`（81 行）分发；`Trace/Turn`（`models/trace.py` 59 行）记录完整轨迹，`ToolHistory` 单独管理工具调用历史。
- **流式处理专门写了停止序列逻辑**：`process_stream` 逐 token 累积并检查 `config.llm.stop_sequence`，命中即返回（`L59-L80`）——因为 **R1 系模型的 `</think>` 需要作为停止符**（`config.py:L87` 注释）。
- 资源配额集中在 `reasoning/config.py`（394 行）：`max_search_results=4`、`max_search_queries=2`、`max_urls_to_visit=3`（`L56-L58`）、`temperature=0.2`、`top_p=0.95`。
- 工具：`tools/web_search.py`(85) + `tools/web_scraper.py`(111)；检索客户端 `tool_clients/search_client.py`(149)、抓取器含 browser(257)/pymupdf(85)/youtube(61)/tavily_extract(63)；**上下文压缩独立成 client**：`tool_clients/compressor/context_compressor.py`(117)。
- 报告生成是独立 builder：`reasoning/builders/report.py`(395)，有 `ReportType` 分层（`agent.py:L18,L27,L45`）；另有 `examples/ii_search_4b/` 展示 4B 搜索推理模型（含 `core/code_executor.py`，Code-Integrated Reasoning）。

**对 Ariadne 可复用点**

- **把"压缩"做成独立 client 而非内联函数**（`context_compressor.py`）：压缩策略可替换、可单测，符合 Ariadne 的分层要求。
- **动作解析 + 工具注册表 + 轨迹三件套分离**：`Action` / `registry` / `Trace` 各司其职，是"可观测的 agent 循环"的干净骨架。
- **停止序列显式建模**（`L59-L80,L87`）：用推理模型时这是必需件，容易被忽略。
- **已知局限**：① 无独立评测脚本外的质量保障，Frames 单榜；② 无 checkpoint（**未验证**是否有）；③ 默认 `max_search_queries=2 / max_urls_to_visit=3` 非常保守，深研究能力受限。

**证据**：https://github.com/Intelligent-Internet/ii-researcher/blob/main/ii_researcher/reasoning/agent.py#L59-L113 · https://github.com/Intelligent-Internet/ii-researcher/blob/main/ii_researcher/reasoning/config.py#L53-L90

---

### 2.12 u14app/deep-research ★4,694 · TypeScript/Next.js · MIT · 活跃（pushed 2026-06-18）

**定位**：**"报告计划 + 用户确认 + 逐任务检索 + 复核"的 Web 产品化实现**，同时支持本地知识库（RAG）检索。是"知识框架 → 报告"两段式最完整的开源样例之一。

**架构要点**

流程（`src/utils/deep-research/index.ts` 577 行 + `src/hooks/useDeepResearch.ts` 857 行）：

```
writeReportPlan(query)                    # L121  生成报告章节计划（流式，可展示给用户改）
  → generateSERPQuery(reportPlan)         # L159  按计划生成 (query, researchGoal) 列表
  → runSearchTask(item) ×N                # L198  每个任务：检索→抓取→抽 learnings + sources
  → reviewSearchResult()                  # hook L544 追问式复核：产出 follow-up queries，空=结束
  → writeFinalReport(reportPlan, tasks)   # L401  合成
```

**关键设计点**

- **计划先给用户确认**：`reportPlanPrompt`（`src/constants/prompts.ts:L67-L77`）"Generate a list of sections for the report based on the topic and feedback"；`reviewPrompt`（`L169-L189`）明确 "If you believe no further research is needed, you can output an **empty queries**" —— **空列表即终止信号**，与 odr 的 `ResearchComplete` 同类但更省 token。
- **`researchGoal` 同样是必填字段**（`DeepResearchSearchTask = {query, researchGoal}`，`index.ts:L50-L53`），与 dzhng 一致。
- **引用规则写死在提示词里**：正文用 `[number]` 内联引用、**"Do not add references at the end of the report"**（`prompts.ts:L197-L204`）——与 dzhng 的"末尾列 Sources"是**相反**的选择。
- **来源去重按 URL**：`unique(flat(tasks.map(t=>t.sources||[])), item=>item.url)`（`index.ts:L411-L417`），图片同理。
- **本地知识库分支**：`searchKnowledgeResultPrompt`（`prompts.ts:L148`）+ `useDeepResearch.ts:L284 searchLocalKnowledges()`，走 `useKnowledgeStore` 的本地资源，与 Web 检索并列产出 learnings。**这是"外部检索 + 私有知识"双源融合的最简实现。**
- 多 provider：`getThinkingModel()` / `getTaskModel()` 分离（`L90,L100`），并为 Google/OpenAI/OpenRouter 分别接原生 web search（`L226-L262`）。

**对 Ariadne 可复用点**

- **"计划 → 用户确认 → 逐任务执行 → 追问复核（空即停）"** 四段式：与 Ariadne 的 stage 化 CLI（`generate --stages`）天然同构，且复核终止条件（空数组）比自然语言判定可靠。
- **thinking model 与 task model 分离**：规划/复核用强推理模型，抽取/摘要用便宜模型，是成本结构上的通用优化。
- **已知失败模式**：① 计划一旦确认，中途不重新规划（只有 follow-up 查询级再规划）；② 强依赖浏览器端流，**无服务端 checkpoint**；③ 报告长度提示"aim for 5 pages or more, the more the better"（`prompts.ts:L232`）容易催生注水。

**证据**：https://github.com/u14app/deep-research/blob/main/src/utils/deep-research/index.ts#L401-L420 · https://github.com/u14app/deep-research/blob/main/src/constants/prompts.ts#L169-L232

---

### 2.13 miurla/morphic ★9,157 · TypeScript · Apache-2.0 · 活跃（pushed 2026-10-08）

**定位**：AI 搜索/研究 UI（Next.js），**"研究"是产品的一个模式而非独立 agent**。最值得看的是它把"快/慢"两种研究模式做成同一 agent 的两套配额。

**架构要点**（`lib/agents/researcher.ts`，189 行）

- `createResearcher`（`L74`）按 `searchMode` 分档：
  - **Quick mode**：`maxSteps = 20`，工具 `[search, fetch]`，并把 search 工具包一层 `wrapSearchToolForQuickMode`（`L110-L115`）。
  - **Adaptive mode**：`maxSteps = 50`，工具 `[search, fetch, todoWrite]`（`L121-L126`）。
- 循环由 AI SDK 驱动：`stopWhen: isStepCount(maxSteps)`（`L155`）——**停止条件是一个可组合的谓词，而不是 if/else**，这点值得注意。
- 有 `createTodoTools()`（`lib/tools/todo`）——**todo 显式作为工具给模型**，与 deepagents 的 planning middleware 同思路。
- 提示词集中在 `lib/agents/prompts/search-mode-prompts.ts`（341 行）。

**对 Ariadne 可复用点**

- **同一 agent + 不同工具面/步数配额 = 快慢两档**：比维护两条管线省一半代码。Ariadne 的三条线（`AgentSetup + AgentTools`）已是这个思路，可以再补"预算档位"。
- **`stopWhen` 谓词化**：停止条件（步数 / 预算 / 显式完成）可组合，便于测试。
- **未验证**：morphic 的 Redis/可恢复状态、generative UI 与 `lib/stream` 的细节本次**未读源码**，故不对其可中断性下结论；`lib/actions` 下只有 account/chat/feedback/files/notes 等，**未发现独立的 research 任务编排文件**。

**证据**：https://github.com/miurla/morphic/blob/main/lib/agents/researcher.ts#L74-L160

---

### 2.14 stanford-oval/storm ★31,592 · Python · MIT · pushed 2025-09-30（学术线，按要求只列名）

- **STORM**: "Synthesis of Topic Outlines through Retrieval and Multi-perspective Question Asking"，NAACL 2024，论文 https://arxiv.org/abs/2402.14207
- **Co-STORM**（人机协同知识整理）：EMNLP 2024，https://arxiv.org/abs/2408.15232
- 仓库：https://github.com/stanford-oval/storm ；PyPI 包 `knowledge-storm`；核心入口 `knowledge_storm/interface.py`，STORM-wiki 实现在 `knowledge_storm/storm_wiki/`，Co-STORM 在 `knowledge_storm/collaborative_storm/`（含 `engine.py`、`modules/co_storm_agents.py`）
- README 自述局限（原文）："the system cannot produce publication-ready articles that often require a significant number of edits"，定位在 Wikipedia 编辑的 **pre-writing** 阶段。
- 支持 `YouRM / BingSearch / VectorRM`（本地文档 grounding）与 litellm 多模型接入。
- **按要求不深挖**，且其"多视角提问 → outline → 生成"的路线与 Ariadne 的框架生成最接近，建议由学术线 agent 覆盖。

---

### 2.15 openperplex（`YassKhazzan/openperplex_backend_os` ★889 / `openperplex_front` ★171）· Python+Vue · pushed 2024-08-04

**结论：这不是 deep research agent，是"开放源码 AI 搜索引擎"（单轮回答）。**

- 后端文件即流水线：`main.py` + `build_context.py` + `cohere_reranking.py` / `jina_rerank.py` + `extract_content_from_website.py` + `prompts.py`。
- README 自述技术栈：semantic chunking（Cohere semantic-chunkers）+ **Jina rerank** + serper.dev Google 搜索 + **Groq 推理 + Llama 3 70B**。
- **未找到**：任何迭代循环、反思、planning、多轮 query 生成。全仓库 `main.py` 是单次 request→search→rerank→answer。
- **对 Ariadne 的唯一可借鉴点**：**semantic chunking + rerank 的检索后处理链条**（把网页切成语义块再按问题重排），这是"证据片段"粒度化的现成参考——比按整页当作证据更接近知识框架的需要。
- 已 26 个月无更新（最后提交 2024-08-04），**不建议依赖**。

**证据**：https://github.com/YassKhazzan/openperplex_backend_os/blob/main/README.md

---

### 2.16 btahir/open-deep-research ★2,142 · TypeScript · MIT · **archived=true**（pushed 2025-12-15）

**定位**：Gemini Deep Research 的 Web 复刻，"search → extract → report"，带**浏览器 localStorage 侧的知识库**。

**架构要点（仅路由级证据，未逐行读实现）**

- 流程被切成 4 个 HTTP 端点：`app/api/search/route.ts`(342 行，provider 可选 exa / google+bing，`L105,L181`)、`app/api/analyze-results/route.ts`(167)、`app/api/optimize-research/route.ts`(135)、`app/api/report/route.ts`(174)、`app/api/consolidate-report/route.ts`(178)。
- `lib/documents.ts`(251) + `lib/localStorage-utils.ts`(256)：**报告与文档存浏览器 localStorage**（"Knowledge Base"）。
- 模型抽象在 `lib/models.ts`(214)，多平台（Google/OpenAI/Anthropic/DeepSeek/Ollama）。
- README 三步自述：Google CSE 或 Bing 检索 → JinaAI 抓正文 → 选模型出报告；支持 TXT/PDF/DOCX 本地文件。
- **未验证**：是否有迭代/反思循环（从端点划分看更像**单向 pipeline**，无反思）；**已归档**，不建议依赖。

**证据**：https://github.com/btahir/open-deep-research/blob/main/README.md

---

### 2.17 langchain-ai/deep_research_from_scratch ★793 · Python · pushed 2026-08-11

**定位**：LangChain Academy deep research 课程的配套仓库，**按教学顺序保留了三代实现**，是读"架构演化"的最佳单仓库。

文件即演化史（`src/deep_research_from_scratch/`）：
- `research_agent.py`(144) 最小版 → `research_agent_scope.py`(104) 加澄清/scope（`clarify_with_user` L36、`write_research_brief` L66，与 odr 同名同构）→ `research_agent_full.py`(74) 组合四阶段图（`L62-L71`）→ `multi_agent_supervisor.py`(248) 换成 supervisor 子图 → `research_agent_mcp.py`(208) 加 MCP。
- `state_scope.py` / `state_research.py` / `state_multi_agent_supervisor.py` 分别 62/65/46 行，是 odr 状态的精简教学版。
- **价值**：同一份代码能看到"单 agent → 加 scope → 加 supervisor → 加 MCP"每一步的增量，对 Ariadne 的 `assemble_agent` 单入口设计是很好的对照（它把"哪一步加什么"显式化成不同文件）。

**证据**：https://github.com/langchain-ai/deep_research_from_scratch/blob/main/src/deep_research_from_scratch/research_agent_full.py#L62-L71

---

### 2.18 未找到 / 未覆盖

- `openperplex/openperplex_front` → **仓库不存在**（API 404）；真实仓库是 `YassKhazzan/openperplex_front`，已按 §2.15 处理。
- 三项"指定要查"的目标**全部找到**：odr 三变体见 §2.1；gptr 的 deep research 变体见 §2.3；`ollama-deep-researcher` 已重命名为 `local-deep-researcher`（同一仓库）见 §2.8。
- **未验证**：Jina 博客 Part II 正文（仅确认链接存在）；morphic 的 Redis 可恢复状态 / `lib/stream`；ii-researcher 的 checkpoint 与迭代上限常量；nickscamara 的 `failedAttempts` 全路径；LearningCircuit `community_benchmark_results/` 的可比性。
- **本次未调研**：`olmo`/zettelkasten 类"知识图谱生成"项目（不在给定清单内；Ariadne 领域更接近 STORM/LDR 的 Topic 组织，建议单列一条线）。

---

## 3. 横向对照表（速查）

| 项目 | ★ | 语言 | 主循环 | 规划时机 | 反思/评估 | 并行 | 上下文管理 | 引用落库 | 可恢复 | 输出 |
|---|---|---|---|---|---|---|---|---|---|---|
| open_deep_research | 12.7k | Py | supervisor-worker | 开头一次 brief | think_tool（自由文本） | asyncio.gather，超额报错 | **压缩**（compress_research）+ 网页摘要 | notes 拼接 | LangGraph | 报告 |
| deepagents | 30.0k | Py | middleware 栈 + 子 agent | todo tool | rubric middleware | worker 池 | **fs 落盘 + 摘要 + 超长工具结果自动落盘** | 无（通用 harness） | LangGraph | 任意 |
| gpt-researcher | 30.0k | Py | 并行 sub-query / 递归 BFS | 每轮 outline | 结构化 follow-up | gather + visited_urls 继承 | embedding 压缩 + 25k 词截断 | `citations{learning→url}` | LangGraph | 报告 |
| dzhng/deep-research | 19.8k | TS | 递归 BFS | 无全局 plan | follow-up questions | pLimit(2) | 递归 trimPrompt | 末尾 URL 列表 | ❌ | 报告/答案 |
| smolagents ODR | 29.7k | Py | CodeAgent 两级 | **每 4 步重新规划** | 框架 plan | managed_agents | 文本浏览器 + 100k 截断 | ❌ | 框架 | 答案 |
| nickscamara | 6.3k | TS | 单 tool 状态机 | 每轮 analyzeAndPlan | JSON gaps/shouldContinue | Promise.all 抽取 | 时间预算 4.5min | source-delta 流 | ❌ | 报告 |
| **jina node-DeepResearch** | 5.2k | TS | **while + 6 动作 switch** | **gaps 队列自生长** | **5 类 evaluator + strict** | teamSize 递归 | **fs + token 硬预算 85%** | references + 脚注 | 显式 context 传入 | 答案 |
| local-deep-researcher | 9.4k | Py | 线性 5 节点循环 | 开头一次 | reflect→新查询 | ❌ | **滚动摘要** | 去重行列表 | LangGraph | 报告 |
| **LearningCircuit LDR** | 9.2k | Py | 5 种策略可选 | 策略相关 | rubric/followup | worker 池 + 排队 | SQLite + RAG + 摘要 | **Topic/lead_source + 3 档 handler** | 显式 | 报告/主题簇 |
| blewish | 3.0k | Py | 无限 focus 循环 | 每轮重新生成 focus | ❌ | ❌ | **落文件** | 文件内 URL | 自实现暂停 | 文件+总结 |
| ii-researcher | 504 | Py | turn 循环 + Action | ✅（细节未验证） | ✅ 未验证 | 未验证 | **独立 compressor client** | report builder | 未验证 | 报告 |
| u14app | 4.7k | TS | 计划→任务→复核 | 开头计划 + 用户确认 | 复核（空 queries 停） | 未验证 | 未验证 | `[n]` 内联 + sources 去重 | ❌ | 报告 |
| morphic | 9.2k | TS | AI SDK agent | todo 工具 | — | — | — | — | 未验证 | UI |
| STORM | 31.6k | Py | 多视角问答 pipeline | 多视角后成 outline | 视角追问 | — | — | 未验证 | — | 类维基长文 |
| openperplex | 889 | Py | **单轮（无循环）** | ❌ | ❌ | ❌ | ❌ | 未验证 | ❌ | 答案 |
| btahir | 2.1k | TS | 单向 pipeline | ❌ | ❌ | ❌ | localStorage | 报告内 | ❌ | 报告 |

---

## 4. 来源清单

**本地克隆**（`.scratch/research-agents/repos/`）：`odr`、`deepagents`、`drfs`、`gptr`、`dzhng`、`smol`、`nicks`、`jina`、`ollama_dr`（= local-deep-researcher）、`localdr`（= LearningCircuit）、`blewish`、`ii`、`u14`、`morphic`、`storm`、`openperplex`、`btahir`

**仓库与文档**（`src/open_deep_research/*`、`src/legacy/*` 指 odr 内路径）
- LangChain 线：https://github.com/langchain-ai/open_deep_research （archived） · https://github.com/langchain-ai/deepagents · https://github.com/langchain-ai/deep_research_from_scratch · https://github.com/langchain-ai/local-deep-researcher （原 ollama-deep-researcher）
- odr 演化自述：https://rlancemartin.github.io/2025/07/30/bitter_lesson/ · https://blog.langchain.com/open-deep-research/
- 递归 BFS 线：https://github.com/assafelovic/gpt-researcher · https://github.com/dzhng/deep-research · https://github.com/u14app/deep-research
- 工具/ReAct 线：https://github.com/huggingface/smolagents/tree/main/examples/open_deep_research · https://github.com/nickscamara/open-deep-research · https://github.com/miurla/morphic · https://github.com/Intelligent-Internet/ii-researcher
- Jina：https://github.com/jina-ai/node-DeepResearch · https://jina.ai/news/a-practical-guide-to-implementing-deepsearch-deepresearch/ （Han Xiao, 2025-02-25） · https://jina.ai/news/snippet-selection-and-url-ranking-in-deepsearch-deepresearch/ （Part II，未抓正文）
- 组织/平台线：https://github.com/LearningCircuit/local-deep-research · https://github.com/TheBlewish/Automated-AI-Web-Researcher-Ollama · https://github.com/btahir/open-deep-research
- 学术与搜索：https://github.com/stanford-oval/storm · https://arxiv.org/abs/2402.14207 · https://arxiv.org/abs/2408.15232 · https://github.com/YassKhazzan/openperplex_backend_os · https://github.com/YassKhazzan/openperplex_front

**元数据采样**：GitHub REST `GET /repos/{owner}/{repo}`，2026-10-08（star / language / license / pushed_at / archived）。
