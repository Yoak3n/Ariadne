# Ariadne 数据 / 领域框架

最近更新 2026-12-13 · 对应代码 `crates/ariadne-pipeline/`

本文只讲**框架的骨架与接缝**：数据往哪落、契约长什么样、读侧怎么取。设计理念见总体设计文档。

## 三层分工：cos / ariadne-agent / ariadne-pipeline

**框架进 cos，领域留 Ariadne**——这条口径的落地形状是三个 crate：

```text
cos（框架，独立仓库 https://github.com/Yoak3n/cos-rs，Rust 线）
  契约 / DI 与事件总线 / 会话事实源 / 工具管线 / LLM 接缝 / 零插件装配
      ↑  单向依赖
ariadne-agent（Ariadne 的 agent 能力层）
  驱动器（ariadne-loop）+ 通用工具（fs / web / html）+ 画像组装
  + 领域工具（write_card / mark_pending / mark_term / view_tree / submit_verdict）
      ↑  单向依赖
ariadne-pipeline（领域层）
  三条线的编排 / 17 张表 / 图谱契约 / 提示词（CLI 与桌面端在库外）
```

| 层 | 该放什么 | 不该放什么 |
|---|---|---|
| cos | 与 Ariadne 无关的框架能力（会话、工具管线、驱动契约） | 教学语义、业务表、落卡门槛 |
| ariadne-agent | agent 侧的一切：驱动实现、工具、画像组装 | 领域数据存取（`StateDb`、快照查询） |
| ariadne-pipeline | 三条线的编排、领域数据、提示词、校验 | 重写一遍装配接线 |

### 装配只有一个入口

`crate::assemble::assemble_agent`（`crates/ariadne-pipeline/src/assemble/mod.rs`）。
三条线各写一遍 `anchor + RunConfig + assemble + 建 agent + 替提示词段` 是早先重复与漂移的
根源，现在各线只声明**本线的提示词段与工具面**：

| 线 | 角色 | 提示词段 | 工具面 |
|---|---|---|---|
| ① 生成 | `gen` | core + gen + 阶段段（每阶段换） | `AgentTools::research()`（落卡 + `fetch_source` 抓取台账 + `web_search`（配了后端才挂）+ 工作区文件） |
| ② 交流 | `trunk` | core + trunk + 本轮状态摘要 | `AgentTools::companion(snapshot)`（下钻 + 落卡 + 待补 + 术语） |
| ③ 检查 | `check` | core + check + 概念邻域 | `AgentTools::none().with(submit_verdict)` |

收尾三件套（不变量 + 会话落盘 + 重放校验）包成 `Assembled::finish()`。

### 领域工具在能力层，领域数据在领域层

工具只做**校验与收集**（门槛在工具层），落库由编排层在一轮结束后统一 flush——
工具里不摸数据库。仓储类型（`CardStore` / `PendingStore` / `TermStore` / `VerdictStore`）
与工具同源，工具写、编排层读，不跨 crate 复制形状。

`view_tree` 要看领域状态，但反向依赖不允许（能力层 → 领域层是单向的），所以
**接缝声明在能力层、实现留在领域层**：`ariadne_agent::domain::DomainView` 是形状，
`ariadne_pipeline::assemble::view::SnapshotView` 是「从 14 张业务表取数」的那一侧。
渲染逻辑（怎么组织给模型看的文本）在能力层，取数在领域层，两边各自可单测。

### 画像：能力 = 工具子集

能力层给的是**画像构件**：`AgentProfile`（角色 + 提示词段 + 工具集 + 模型选项）与
`profile::create`（落到一个已装配的 root）。三条线各自的画像在领域层装配
（`ariadne-pipeline::assemble::assemble_agent`）：各线只声明**本线的提示词段与工具面**，
装配与校验收在一处。段序是显式数字（`prompts::ORDER_*`，10 一档），
cos 的 `PromptSections::replace` 按它排序并查重——顺序不取决于调用次序。

## 分层纪律

| 层 | 载体 | 角色 |
|---|---|---|
| 事实源 | 应用数据目录下的会话事件流（`sessions/<slug>/<label>.jsonl`、`chat-<slug>/session.jsonl`） | append-only，含 branch/parent 指针 |
| 投影 | SQLite（`docs/db-schema.sql` 是唯一 schema 来源） | 可查询元数据，由事件流之上推导后写回 |
| 调试台 | `ariadne-cli` CLI | 跑管线（`generate`）与查状态（`inspect`） |

规则：历史追加不做元数据推断；删除 = retire（`retired_at` / `retire_reason`），硬删除留给用户。

## 14 张业务表 + 研究三表（计划/步骤/分章规格）：职责与接缝

`db-schema.sql` 的 14 张业务表，**全部已接通写入与读取**；另有研究线执行侧三张：
`research_plan` / `research_step`（P2 计划即状态）与 `chapter_spec`（P3 分章规格）。

| 表 | 角色 | 写入时机 | 读出口 |
|---|---|---|---|
| `domain` | 课程行：`name` = 用户学习需求（稳定键），`title` = agent 推断的课程名，`course_dir` = 课程目录（源码/实验） | 起手 `ensure_domain(name)`；消歧阶段 `set_domain_title`；生成时 `set_domain_course_dir` | 领域列表（显示 `title`）/ 快照 |
| `node` | 全景图节点（呈现按 `parent_id` 树） | build 阶段落库；运行期轻编辑（改名 / 挪位 / 生命周期 / 撤下） | `list_nodes` |
| `edge` | 边（`prereq` 前置 → 后继；`related` 横向关联，概念上无向）；`note` 是一句为什么 | build 阶段落库；修订 `add_edges[].reason` 落成 `note` | `list_edges` / 课程地图（前置 + 相关 chip） |
| `source` | 来源（回溯用）：`fetched_at` / `content_hash` / `snippet` **从抓取台账或用户资料摄取来**；`path` = 用户资料正文路径 | build 块 `sources[]`；网页由 `fetch_source` 盖章；用户提供的可读资料在生成前落库（`imported_by='user'`） | `list_sources` |
| `node_source` | 节点 ↔ 来源（可带 `locator`） | 节点条 `sources` 引用；教材模式要求非根节点带 locator | `overview` / `materials_of_node` |
| `term` | 术语表（认识等级 + 挂图位置 + 出处 + 常见叫法） | build 块 `terms[]` | `list_terms` |
| `term_prereq` | 术语前置依赖（术语爆炸治理） | 术语条 `prereqs` | `overview` / `list_terms` |
| `term_alias` | 术语别名（英文名 / 缩写 / 译名；只做提及匹配） | build 块 `terms[].aliases` | `list_terms` / `term_mentions` |
| `path_state` | 路径当前位置（课表上的「这一节」） | build 块 `path` 里的第一章（根是挂载点、不落位；见 `db::write_path`） | `overview` |
| `path_entry` | 岔路 / 待补节点 | build 块 `path_entries[]`；运行期 `add_path_entry` | `list_path_entries` |
| `behavior_signal` | 问过什么 / 检查错哪类 | 阶段事件、校验违规、用户标记 | `list_signals` |
| `card` | 知识卡片（三条线的共同货币） | `write_card` 工具 → `flush_cards`；用户处置（改一句话 / 存疑 / 撤下） | `list_cards` / `card_distribution` |
| `note` | 用户选段笔记：`quote` 是选中的原文，`body` 是自己的话；按轮挂 | 正文选段「做笔记」 | `notes_for_turn`（轮详情高亮 + 悬停卡） |
| `quiz_attempt` | 选择题作答历史：每次「显示答案」追加一条，含选项与对错 | quiz 卡「显示答案」 | `quiz_attempts_for_turn`（恢复选中/判定 + 次数） |
| `research_plan` / `research_step` | 研究计划与步骤四态（P2） | `submit_plan` → 编排层落库；执行循环改状态（`close_step`） | `active_plan` / `list_steps` / `plan_summary` |
| `chapter_spec` | 分章规格（P3）：与图谱同形/有序/层级分明，写作阶段的输入 | `submit_chapter_spec` → 图依赖校验 → 幂等 upsert | `list_chapter_specs` |

幂等：`StateDb::open` 对 DDL 施加 `IF NOT EXISTS`，同一个库可反复打开，历史不覆盖、只补缺表。

### 用户输入是学习需求，课程名由 agent 推断

建课输入框（首次使用与「生成课程」）收的是**学习需求提示词**（想学什么、到什么程度、有什么资料），
不是领域名。管线做的事：

1. `domain.name` 原样存需求——它是续跑与界面定位的**稳定键**；会话 / 工作区文件用它的 slug。
2. 消歧阶段先让 agent 调 `submit_course_title`，从需求 + 参考资料里总结一个 2–24 字的课程名，
   写进 `domain.title`；工具层校验长度 / 换行 / 至少一个文字，违规拒收。
3. 侧栏、快照、报告显示 `title`（`COALESCE(title, name)`，老库自动回落）；`name` 仍用于
   续跑匹配与界面定位。
4. 续跑只在**已有 `title`** 时跳过消歧；上次没命名就补跑一次，把名字补上。

### 两种建课起点与交互工作台（2026-11-15）

建课不是一次性表单，而是「用户 + agent 一起搭框架」的过程（ADR-0021）：

- **只给目标**：一句话需求 → 澄清聊天（`research/grill.rs`，多轮会话
  `sessions/<slug>/grill.jsonl`）→ agent 用 `ask_user` 发提问卡收敛 brief，并可选给一版
  框架草稿 → 用户改完 → 六阶段生成。
- **已有部分框架**：粘贴 Markdown/缩进大纲、导入 OPML/FreeMind/XMind，或直接在「生成」工作台的
  画布上手动搭（加子节点/同级、双击改名、移动、上下移、撤下/恢复）→ 落成种子图
  （`node.created_by='user'`，`db/seed.rs`）→ **Build 跳过**，Plan/Investigate/Spec
  围绕用户结构跑，不重生成覆盖它。
- **生成中提问**：`ask_user` 也挂在 Disambiguate/Plan/Investigate/Build 的工具面；一张表单
  可问多题（single / multiple / text），一次提交，工具等待整张答案（oneshot），跳过/超时按
  最合理假设继续。CLI 无提问通道时不挂该工具。
- **教学线提问**：桌面端右栏读讲义时可划词 → 引用块（选段 / 文件 + 行区间 / URL）；
  生成中输入不锁，发送变成排队，本轮结束自动发下一条；停止是真停（`Agent::cancel`）。
  引用块只进模型视野，不建卡、不建课程节点。过程区优先显示模型写的 `note` 人话。
- **补齐**：复核页可「继续补齐」（`regrow` 重跑 Plan/Investigate）→「让 agent 补齐」
  （复用课程修订 + 检索/抓取工具：干跑 → 预览 → 应用 + 备份；新来源可写 URL，编排层
  先落库再解析）→「补规格」（`fill_specs` 只补缺的节点）。
- **编辑归属**：框架编辑只在工作台画布；知识地图保持学习视图，但有「✎ 编辑框架」跳到
  工作台，避免同一份层级数据两个编辑器。工作台改动后发 `GraphChanged`，壳刷新地图与
  资料抽屉。

### 用户参考资料（建课时可选）

用户可以在建课时主动给材料——本地文件、网址或直接粘贴长文本。管线在**生成之前**
先把它们分路解析，落到工作区 `references/`：

| 输入 | 处理 |
|---|---|
| 网页 / URL | 抓正文与标题；在线视频站点尝试 `yt-dlp` 字幕，没有字幕就抓页面简介并标明视频内容不可读 |
| PDF / DOCX / PPTX / EPUB | 抽正文（`pdf-extract` + zip 容器） |
| Markdown / 纯文本 / HTML | 直接读 / 去标签 |
| 图片 | 有 `tesseract` 就 OCR；没有就存原图并明确标「不可读」 |
| 本地视频 | 登记元信息与说明；当前没有语音转写能力，不可读 |

可读资料按内容指纹落 `source` 表（`imported_by='user'`、`fetched_at` 在摄取时盖章），
证据门槛把它们与 `fetch_source` 真抓过的网页同等视为可核验来源；`sources[]` 里写标题 +
`fingerprint`、不写 url，节点可标【锚定依据】。不可读媒体只进索引，不能当依据。
agent 先读 `references/index.md`（类型 / 字数 / 预览 / 小标题），再按需 `read_file` 正文；
索引与 `manifest.json` 让续跑不必重新选择材料。

### 主教材、课程目录与本节材料（2026-11-01）

**教材模式**：用户可把一份可读资料标成主教材（`ReferenceInput.primary`，manifest 持久化）。
有主教材时，构建阶段按它的章序建骨架，每个非根节点必须在 `sources[]` 里引用主教材并带
`locator`（章/节）；缺锚点的图谱走 build retry 整块打回
（`behavior_signal` 的 `category=教材锚点`）。构建成功后 `node.sort_index` 实体化成前序
（章 1 → 其节 → 章 2），`list_nodes` 因此按教材顺序走；课表按节走 `db::syllabus`
（树前序，与是否教材模式无关）。没有主教材时行为不变。
图谱深度默认 3 层、最多 5 层（ADR-0022）；一级分支 5–8 **只用于从零生成**（用户框架 / 修订已有图用
`GraphLimits::user_shaped` 跳过分支数校验）；节点总数按内容需要、不设上限；
教材章数多于 8 时合并成「部分」。

**课程目录**：`domain.course_dir` 是用户选的源码/实验目录。Ariadne 只在里面建
`.ariadne/`（资料、笔记、抓取缓存、shell 日志），源码原样不动。教学/检查的 fs 工具以
课程目录为根；研究资料工作区是 `<course_dir>/.ariadne/research-<slug>`。
没有课程目录时沿用 `<work_dir>/research-<slug>`（fs 根 = 研究资料工作区）。

**本节材料**：`node_source.locator` + `source.path`（相对研究资料工作区）就是「这一节读哪一段」。
`db::materials_of_node` 把两者一起读出来；教学段（`chat/materials.rs`）与检查段
（`check/materials.rs`）给出标题 / locator / 读取路径，agent 用 `search_text` 找定位、
`read_file` 读那一段。网页来源没有 `path` 时按 `sources/<content_hash>.md` 回读。

**检索阶段的两道保险**（2026-11-02，xv6 首跑卡在 Build 的实测修复）：

- 抓取台账在**检索阶段结束**就落 `source`（不再只等 run 收尾）；Build 很慢或被打断，
  续跑仍有「历史已抓」可核验。
- 续跑从工作区 `sources/*.md` 的文件头（`# <url>`）与文件名（内容指纹）恢复来源，
  补上旧版「抓过但库里没有」的空档。
- Build 前生成**检索摘要**（计划步骤 + 各步结果，单条截断）并写一条视野地板事件：
  驱动器的 `derive_messages_with_floor` 会裁掉检索阶段的原始轮次，Build 不再重放
  十几轮长结果（会话文件仍保留全量）。

### 呈现树的顺序 = 手排优先，否则生成顺序

`node.sort_index` 是**全树阅读序的全局序号**（0 起，NULL = 没手排过）。读侧
`list_nodes` 排序 = `sort_index IS NULL, sort_index, created_at, id`：手排过的排前面、
按手排值；没排过的退化到生成顺序。

- **生成顺序本身就是教学顺序**：生成阶段照顺序吐节点（实测一级分支 = 环境与工具 →
  语言核心 → 数据模型与类型 → 面向对象与异常 → 标准库与 I/O → 并发与运行时 →
  工程实践与交付；语言核心内部 = 变量 → 控制流 → 字符串 → 容器 → 函数 → 模块），
  写侧 `order_nodes` 按深度落库、同深度保持源顺序。
- `created_at` 同批插入时完全相同，所以必须用单调的 `id` 兜底，否则顺序不稳定。
- 早先写的是 `ORDER BY depth, label`（中文码点序），把顺序整个毁掉：一级分支变成
  「…语言核心…」落在中间。`db::tests::node_order_follows_writer_not_alphabet` 防改回去。

> **课表不直接用这条顺序**：`list_nodes` 是写库顺序（按深度广度优先落库，所有章先于
> 所有节），而教学按**树前序**走「章 → 它的节 → 下一章」，且**按节开课**——章有子节时
> 只做分组，深度 4 的条目并进所属节、不单独开课。实现在 `db/syllabus.rs`。
> 会话树的章分隔线靠 `chat/section_log.rs` 的「轮号 → 教学节点」台账（旧会话没有台账，
> 不画线）。

**手排**（`move_sibling`，界面上是「生成」工作台里节点卡片的「上移 / 下移」）：第一次手排把整棵树按当前顺序实体化成
`0..n-1`（顺序不变，只是从"靠 created_at 推"变成"写死"），再交换相邻两个兄弟的序号。

- 只动两个值 → 其他节点的相对顺序天然不变；不需要"按 parent 分组排序"（那种排法会把
  整个读取顺序打乱，挪位下拉框之类的地方会看着莫名其妙）。
- 边界（第一个再上移 / 最后一个再下移）返回 `false`，不是错误——界面上按钮本来就该禁用。
- 手排之后**新生成**的节点 `sort_index` 为 NULL，在同级里排到最后，不需要每次插入都重排。
- 界面上顺序是**可见的**：知识地图里同级卡片从上到下的排列就是阅读序；调整顺序在
  「生成」工作台的框架画布里（上移 / 下移 / 拖拽），知识地图本身只读。

**拖拽**（「生成」工作台的框架画布）：`↑ ↓` 一次挪一格，拖拽一次到位。
落点判定是纯函数（`crates/ariadne-gpui/src/features/research/draft/drop.rs`）：落在目标卡片
上 / 下 1/4 = 插到它前 / 后，落在中间 = 挂到它下面（`StateDb::move_node`：一个事务里
改挂载 + 排序）。排序与 `↑ ↓` 走**同一套做法**（整棵树实体化 + 只置换这一组兄弟的槽位），
所以两个入口不会打架。


## 图谱契约（build 阶段 `submit_graph` 分批提交）

模型用 `submit_graph` 分批提交（按 id 合并，每批节点 ≤12、边/术语/来源 ≤20），
全部提交后调用 `finish_graph` 收尾；**正文不再要求 ```json 围栏块**。
工具层校验器（`graph/validate.rs::validate`）是真正的门槛，违规**拒收不落库**；
数据形状如下（也是 `ariadne-cli import` 的外部 JSON 形状）：

```json
{"nodes":[{"id":"A1","label":"环境与工具","parent":"A","depth":2,"tier":"学习",
           "evidence":"属推断待验","summary":"一句话","sources":["S1"]}],
 "edges":[{"pre":"A1","suc":"B1","kind":"prereq","note":"先有环境再谈语法"}],
 "terms":[{"term":"示例术语","aliases":["alias"],"familiarity":"没见过","node":"A4","prereqs":["前置术语"]}],
 "path":["A1","B1"],
 "sources":[{"id":"S1","title":"官方 Tutorial","url":"https://…","grade":"目录级","fingerprint":"toc-v1"}],
 "path_entries":[{"kind":"pending","node":"C3","note":"标准库待展开"}]}
```

校验器硬标准：

- 节点总数按内容需要（不设上限）、默认 3 层（确需细分时最多 5 层）、一级分支 5–8、单根无环；
- 证据词表只许【锚定依据】【仅联网源】【属推断待验】；
- 环境与工具类节点（若该领域有）按领域实际工具以【指引】级入图；**可选，校验不点名具体条目**
  （不写死 `venv` / `pip` 这类其他领域的工具名）；
- 边端点存在、无自环、无重复；类型只许 `prereq` / `related`（与 `edge.kind` 的 CHECK 对齐）；
  **只有 `prereq` 组成前置 DAG，`related` 允许成环**（横向关联不是依赖）；`note` 可空，
  写了就是这条边在界面上的解释；
- 来源等级只许【锚定】【目录级】【参考】，每条须带 `fingerprint`，`id` 唯一；
- 节点引用的来源、术语引用的前置必须能解析到本次提交内的实体。

> **新增字段全部可选**：模型不给 `sources` / `prereqs` / `path_entries` 时校验照过——
> 校验只拒「写了但写错」，不拒「没写」，避免新契约把已跑通的管线卡死。

## 行为信号

四种 `kind`，`event_seq` 指回会话事件流行号（不设外键）：

| kind | 触发点 |
|---|---|
| `question_asked` | 消歧阶段问出的问题 |
| `check_error` | 图谱结构校验违规（逐条记，category=结构校验） |
| `digression` | build 块里 `path_entries.kind = digression` |
| `user_mark` | 落卡理由为「用户标记」 |

## 线② 交流线：主干陪伴 agent

上下文机制（总体设计 5.9）：**主干不靠原始聊天记录**，靠四张表快照压成 digest 喂。
每轮「读状态库 → 压摘要 → 跑一轮 → 沉淀回库」——连续性在**库里**，不在会话文件里。

```bash
ariadne-cli chat Python --say "装饰器到底是什么？"
```

- **状态摘要**（`chat/state_digest.rs`）：预算 4000 字符，按段落优先级花
  （图谱骨架 > 当前位置与待补 > 术语 > 卡片 > 行为信号），超预算整行跳过并记账——
  先保证主干能回答「我在哪、学过什么、下一步学什么」。
- **工具面**（设计 5.8 的授权切面）：领域工具 `view_tree`（下钻看节点）+ `write_card`
  （三类判据才落）+ `mark_pending`（记待补项）+ `mark_term`（术语表随聊更新）；门槛仍在工具层，
  工具只收集，落库在轮末统一 flush。有课程目录/资料工作区时再加 **课程目录能力**：
  `read_file` / `search_text` / `write_file` / `list_dir` / `glob`（文件围栏）、
  `fetch_url` / `crawl`（+ 配了检索后端才挂的 `web_search`）、`run_command`（命令）。
  命令分 Allow / Confirm / Deny 三档：只读/构建类直接跑，改动类经审批弹条确认
  （桌面端用户点了回决议；CLI `--allow-risky` 自动决议，缺省拒绝），
  灾难性模式直接拒。**围栏不是沙箱**：命令以用户权限运行，弹窗是闸门（ADR-0016）。
- **术语治理**（设计 5.7）：见下一节。
- **生成中的实时显示**（ADR-0014）：三个旁路出口——`on_delta`（正文逐段；
  `TeeAdapter` 包在适配器外）、`on_activity`（**思考增量 + 每一次工具开始/结束**）、
  `on_phase`（换节收束到第几层）。活动出口就是给**等待期那段静默**用的：实测换节
  首轮前 100 秒只有思考（2.3 万字）与 24 次工具调用、正文只占最后 20%。思考走 adapter
  （`ChunkDelta::Thinking` 本就路过 `TeeAdapter`）；工具往返挂 cos 的 `tools/pre-execute`
  （只旁听、不改决策）与 `tools/result`，**驱动器一行不用改**；接线面 drop 即卸载。
  只在生成期上屏，轮末由投影接手——投影里的过程明细**一轮一条**折叠行
  （「过程 · 2 分 0 秒 · 7 步 · 24 次工具」，点开是逐条预览；耗时是投影字段
  `SessionNode.duration_ms` = `turn/start` → 轮内最后一个事件；三四十条明细铺开会把
  正文挤出屏幕），**主干轮与支线轮一视同仁**（跑完就抹掉会前后不一）。
  旁路性质：事件丢了不影响任何落库。
- **会话落盘**：与状态库同目录的 `chat-<领域>/session.jsonl`，**一个领域一份**
  （主干与所有支线都在这一份里，靠事件上的 `branch` 标记区分）。seq 跨轮续接、事件只追加不改写，
  所以它既是事实源，也能直接重放。**turn 号也是会话级的**（从日志续接）——
  驱动器实例的生命周期不等于会话的生命周期（CLI 每次调用、进程重启都会换实例）。
- **验收口诀**（设计）：一次会话后四张表必须有可指认的更新。
  `ChatTurn::has_sediment()` 与 CLI 的「本轮没有可指认的更新」提示就是这条的落地。

## 线② 术语治理（设计 5.7）

零基础用户的最大摩擦是**术语爆炸**：一个解释里冒出三个新词，再展开又是九个。
治理不是「少讲点」，是让解释边界**由依赖图决定，而不是由模型倾诉欲决定**。

- **术语表随聊更新**：等级是 `没见过 / 见过 / 查过 / 已掌握`，决定解释深度与比喻复用。
  写侧从「只有 build 阶段写一次」变成**运行期也能改**：`mark_term` 工具（等级词表 +
  术语名与解释的长度门槛）→ 轮末 `StateDb::upsert_term` 落库（图里没有的词当场登记）。
  等级越界的最后一道是 schema 的 `CHECK` 约束。
- **一句话解释入库**：`term.definition`（≤15 字）是资料抽屉里术语行上的一句话解释。老库靠
  `StateDb::open` 的补列迁移长出新列（`CREATE TABLE IF NOT EXISTS` 不会给已存在的表加列）。
- **前置依赖显式化**：读侧 `list_terms` 连带读 `term_prereq`（含前置各自的等级）。
  状态摘要里单列一行「前置未接触（讲到这儿为止，先标待补）」；`view_tree` 的节点细节
  也把未接触的前置标在术语后面。未接触的前置用 `mark_pending` 记成待补项，
  **不顺手展开**。
- **术语别名与提及反链**（gpui 已落地）：build 阶段术语条可带 `aliases`（英文名 / 缩写 /
  译名）；`term_scan` 纯函数在节点概述、分章规格、卡片一句话里做最长匹配（ASCII 词边界、
  非 ASCII 单字跳过），`db::read_term_mentions` 读侧按宿主去重。资料抽屉的术语行显示
  「又称」与「出现在」，chip 点击复用 `ShowInMap`。提及是**派生数据、不落库**，随抽屉载入重算。
- **内联术语 chip**（已定调不做，2026-11-16；下面留作旧设计的记录）：原设计是正文里命中术语表的名字就渲染成 chip，
  hover 给解释 + 等级 + 未接触的前置，**点一下就问**；匹配靠术语表（旧 Tauri 前端
  `src/lib/terms.ts`，最长优先 + ASCII 词边界 + 跳过反引号代码段），**不要求模型在正文里
  打标记**：标记法多一个可犯的错，而术语表本来就是权威名单。
- **问过就直接看**（判据：库里有 `concept` 等于术语名的活跃卡——那张卡是
  `write_card` 在追问轮里落下的，「术语表有 15 字解释」不算）。没问过：开一条支线，
  系统自动发一句「这个术语是什么」（措辞在 `chat/term_ask.rs`），并要求这一轮把术语
  落成卡；卡上盖 `creator_branch`，下次点击即凭它把那条支线的完整回答调出来，不重跑模型。
  不回到「支线命名」那条路（2026-10-12 定调：分支名与 id 一律不上屏）。
- **比喻复用**：状态摘要里单列一行「已有解释（沿用，别换比喻）」——同一个词换着比喻说，
  零基础用户就认不出是同一个词了。

## 线② 支线：树状会话（岔路物理隔离）

追问跑偏时不该把主干带跑，于是把「岔路」做成会话层的结构，而不是靠提示词自律。

```bash
ariadne-cli branch Python                       # 看会话树
ariadne-cli branch Python --open "装饰器"        # 挂主干开一条
ariadne-cli branch Python --open "多层顺序" --parent br_1   # 嵌套
ariadne-cli chat Python --say "…" --branch br_1          # 在里面说
ariadne-cli branch Python --close br_1 --summary "一句话结论"
```

- **隔离规则**：一条支线看得到**祖先链在分叉点之前**的上下文，看不到父分支在分岔
  之后的新内容；主干**永远看不到**支线里的对话。这是机制级的隔离，不靠模型自觉。
- **回流只有一条路**：折叠时写的一句话摘要进主干的状态摘要（`已折叠的追问` 段）。
  支线本身不再占主干上下文。
- **分叉点显式传入**（`--parent`；桌面端开支线时同样显式传）：会话重载后游标回主干，
  靠游标会让「在支线里再开一条」静默挂到主干上——树看着对，语义已经错了。
- **事实源**：`BranchOpen` / `BranchClose` 事件带 `branch_id` / `parent_branch` /
  `parent_seq`，归属**子分支**。会话树是这两类事件的投影（`branch_tree`），
  不是另一份状态。
- **落位**：通用能力（事件字段、树投影、可见性推导、不变量）在 cos 的
  `cos-session` / `cos-invariants`；领域相关（开/折叠的业务编排、CLI、桌面端面板）
  在 Ariadne。桌面端把会话树与对话画在同一张画布上：结构与内容是同一件事的两面。

## 线③ 费曼检查闭环

前两条线是「agent 讲给你听」，线③ 是**「你讲回来，它挑缺的」**。闭环的每一步都落在库上：

```bash
ariadne-cli check Python --node 语言核心 --say "语言核心就是 Python 的语法，多练就行" \
 
```

- **检查单位是概念**：目标节点的**组成部件**（子节点）+ **直接前置**（依赖边指进来）
  + 挂在它们上的卡片一句话，就是这张清单（`check/neighborhood.rs`，纯函数）。
  只取直接邻域、**不递归**——递归展开会把清单变成第二个全景图，判不出重点。
  「讲回来」是验收，不是教学：**检查 agent 只比对、不补课**（`prompts/check.md`），
  一补课「没讲到」就变成「被讲过了」，闭环失效。
- **对着材料判**（2026-11-01）：除邻域清单外，检查 agent 还拿到**本节材料**
  （目标 + 直接部件的 `locator` / 读取路径 / 规格验收点索引，`check/materials.rs`），
  并挂只读文件工具（`read_file` / `search_text` / `list_dir` / `glob`）。先读原文再判：
  材料里讲到、用户没讲到的关键点写进 `wrong[].point` 并注明材料位置；`covered` / `missing`
  仍只收概念邻域里的节点原名。材料缺口暂不落成待补（它们不是图上的节点）。
- **判定走工具层**（`submit_verdict`）：判定词表、引用必须在清单内、写了条目就得写清说明，
  违规**拒收**；拒收信息里把可用名字直接摆出来（实测模型第一次会把清单外的概念塞进
  `missing`，给它名单一次就能改对）。「差一点 / 没讲清」却一条缺错都不写算自相矛盾，同样拒收。
  门槛仍守**「只拒写了但写错，不拒没写」**：空数组一律放行。
- **落库零 schema 变更**（复用现有表）：缺的每一块 → `path_entry(kind=pending)`
  （线②那套待补机制；桌面端的「已解决」入口未接，见缺口清单；同一条未解决待补不重复落）；有缺有错 →
  `behavior_signal(kind=check_error, category=费曼检查)`；判定 `讲清了` →
  目标节点生命周期推到 `已检查`（`已巩固` 不降级）。
  **回流路径**：待补项与行为信号都会进主干的状态摘要，所以线③ 的发现线② 看得见。
- **每次自足**：检查不沿用上一次的讲解做上下文（那会污染判定）。所以事实源不是 cos 会话，
  而是与库同目录的 `check-<领域>.jsonl`——一次检查一行、append-only，行为信号的
  `event_seq` 指它。判定缺失（模型没调工具）也写一行：不静默。

## CLI

```bash
# 骨架模式（不调 LLM，只走事件流）
ariadne-cli generate Python

# 真跑
ariadne-cli generate Python --live

# 读侧
ariadne-cli inspect [--domain Python] [--json]
```

`inspect` 打印：领域、11 表概览、落卡理由分布、来源清单、节点树（按 `parent_id` 缩进）、
卡片、行为信号；`--json` 输出同一份数据的机器可读版本。

## 边界与下一步

- **三层分工已落地**（见本文开头）：领域工具上移到 `ariadne-agent/domain/`、
  装配收敛到 `ariadne-pipeline::assemble::assemble_agent`（含提示词段校验）。
  **线① 的编排也已搬出 `cli/`**：阶段顺序与产出去处在 `research/stages.rs`（编排单点），
  主流程 / 单阶段一轮 / 图谱落库在 `research/`；提示词段在 `prompts/research/`（一阶段一文件）。
  每阶段换提示词段仍是「同一 root 的多次 `replace`」（`research/stages.rs::apply_sections`），
  没有收进 `AgentSetup`——那与「一画像一 root」的模型不同；**这是有意的**，
  因为阶段段随阶段变，而 `AgentSetup` 描述的是整条线的固定装配。
- ~~卡片 `source_grade` 恒为「推断」~~ → **已修**：按锚点节点已挂来源的最高档回填
  （锚定 > 目录级 > 参考），节点没挂来源则按依据等级映射（`db/grade.rs`），
  锚点解析不到才兜底「推断」。
- ~~`path_entry` 只有 build 一次写入~~ → **已开运行期通道**：
  `StateDb::add_path_entry` / `resolve_path_entry`，门槛在工具层（类型词表、节点归属校验）；
  桌面端的「+待补 / 已解决」入口尚未接（见缺口清单）。
- ~~`term.source_id`（术语出处）未落~~ → **已落**：术语条 `source` 引用来源 id，
  校验器拦「出处不在来源清单」。
- **落卡判据**：分布已可观测（`card_distribution`），且**被门槛拒收的尝试也逐条记为
  行为信号**（`category=落卡门槛`）——否则分不清模型是「没想落」还是「想落被拦」。
  但「候选清单逐条对判据」的**逐条结论**仍靠提示词自律；要真在工具层留痕，
  需给 `behavior_signal.kind` 扩词表或加表，属 schema 变更，**待拍板**。
- 桌面端的框架编辑只在「生成」工作台的框架画布（加子 / 同级、改名、移动、上下移、撤下 / 恢复、
  拖拽），全部走 retire 可恢复：改挂载守图谱深度上限（默认 3 层、最多 5 层）且拒绝成环。
  资料抽屉的卡片处置与卡片写侧尚未移植（见缺口清单）。
- **线② 交流线主干与支线都已落地**：主干 = 状态摘要 + 工具面 + CLI + 桌面端面板；
  支线 = 树状会话（岔路物理隔离 + 折叠摘要回流 + 嵌套）+ 桌面端会话树面板。
  术语治理（设计 5.7）也已落地：认识等级随聊更新、一句话解释入库；正文内联 chip 已定调不做。
  正文排版在 `features/conversation/detail/`（可选中；教学块渲染在 `blocks/`）。
- **承载量**：Tauri 版的基准量的是 WebView2，已随换壳作废并删除；gpui 版还没有量过承载量。
  仍缺：图谱全景图、会话树 mini-map。
- **线③ 费曼检查闭环已落地**：邻域清单（纯函数）+ `submit_verdict` 工具层门槛 + 落库
  （待补 / 信号 / 生命周期）+ `check-<领域>.jsonl` 事实源 + CLI `check` + 桌面端「费曼检查」视图。
  检查历史已接进桌面端「费曼检查」视图（库里只留待补与信号两条投影）。
- **教材模式 / 课程目录 / 命令审批 / 对齐检查（2026-11-01）**：见
  [ADR-0015](adr/0015-textbook-mode.md) / [ADR-0016](adr/0016-shell-approval.md)
  与上面「主教材、课程目录与本节材料」。仍缺：材料缺口结构化落待补、源码树当骨架、
  教材模式放宽 5–8、shell 进程组回收（超时只杀直接子进程）。
- 生成期的 `path_entry` 由 build 块一次写入；运行期新增的记录由用户/前端或主干 agent 产生。
