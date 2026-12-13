# Agent / 维护者约定

本文固化 Ariadne 的代码组织与可维护性约束。改代码前先读；新增功能按此落地，禁止再堆「杂物间」模块。

业务架构见 [docs/framework.md](docs/framework.md)，目录与运行见 [docs/development.md](docs/development.md)，
「为什么这么定」见 [docs/adr/](docs/adr/README.md)。

## 硬性规范

### 1. 文件长度

- 软限 **300 行**，硬限 **500 行**（含测试）。
- 超过软限就按职责拆文件；不允许「再忍一版」。
- `mod.rs` 只做模块声明与稳定 re-export，不写业务逻辑。

### 2. 一文件一职责

同一文件禁止混放下列多类内容（除非整体极短）：

| 内容 | 放哪 |
|------|------|
| 领域类型 / 枚举 / 常量 | `types.rs` / `model.rs` |
| 纯逻辑（无 IO、无界面） | 独立纯函数模块，优先可单测 |
| 文件 / 进程 / 网络 IO | `io` / `store` / `process` 等 |
| gpui 视图 | `crates/ariadne-gpui/src/features/<功能>/`，只做事件接线与呈现 |
| 单元测试 | 同模块 `#[cfg(test)]`，或 `tests.rs` 子模块 |

### 3. 视图只做适配

`crates/ariadne-gpui` 的视图（`features/*/view*`）只允许：

1. 参数 / 类型转换
2. 从 `Context` / 本地状态取当前课程、配置、实体
3. 调用 `ariadne-pipeline` 的公开入口并把结果投影成界面

禁止在视图里写业务分支、SQL、文件格式细节；长耗时动作放专用线程 / 单线程
runtime（参照 `features/research/actions.rs`），视图只消费事件。

### 4. 依赖方向（单向）

```
crates/ariadne-gpui/  →  crates/ariadne-pipeline/  →  crates/ariadne-agent/
```

- gpui 是交付面：`ariadne-pipeline` / `ariadne-agent` 不得依赖 gpui，也不得摸窗口句柄
- 需要路径时优先 `&Path` / `PathBuf`，不要为了测试构造窗口或 `App` 上下文
- 领域层不直接摸界面全局单例；进程级句柄留在 gpui 壳内
- 功能之间不互相引用：跨功能联动走 `AppShell` 订阅事件（`NodeSelected` /
  `MaterialSelected` / `TermAsked` / `ResearchFinished` / `GraphChanged` / `LearningChanged` /
  `CheckFinished`）

### 5. 可单测（Rust 端优先）

- 纯函数：解析、校验、路径拼接、树构建 —— 必须能 `cargo test`，不碰 gpui。
- IO：拆出「算什么」和「读写什么」；读写用 `Path` 注入，临时目录做测试。
- 新模块合入时附带关键路径单测。

## 目标模块图

```
crates/                  # 成员用 glob（`members = ["crates/*"]`）：加 crate 只建目录、不改清单
├── ariadne-gpui/        # 桌面交付面（gpui 窗口直调领域层，无 IPC）
│   └── src/
│       ├── main.rs      # 入口：窗口 + 主题装配（唯一一处）
│       ├── app.rs       # 壳：四学习视图 + 设置入口 + 顶条 + 右侧覆盖式资料抽屉 + 课程切换
│       ├── app/         # 壳内动作（课程删除确认与执行 / 侧栏导航）
│       ├── courses.rs   # 课程列表 / 切换 / 删除框
│       ├── store.rs     # 库句柄 / 课程数据读取 / 外观偏好（路径与配置解析在 pipeline）
│       ├── theme.rs     # 字号 / 间距 / 圆角色板（原 tokens.css + palette.css）
│       ├── pan.rs       # 画布缩放 / 平移纯算法
│       ├── course_map.rs / course_map/   # 图谱投影（章 / 节 / 条目）
│       └── features/    # 一个功能一个目录：conversation / graph / check / state / research / settings
│                        #   视图大的按 `view.rs + view/{render,controls,...}.rs` 拆，
│                        #   纯逻辑放独立模块并带 `#[cfg(test)]`
│                        #   conversation 的输入区另拆 `view/composer/`（引用块 / 排队 / 停止）/
│                        #   轮详情笔记与选择题作答在 `detail/notes.rs`（正文高亮 + 悬停卡 / 历史恢复）
├── ariadne-agent/       # agent 能力层：驱动（ariadne-loop）+ 工具 + 画像组装
│   └── src/
│       ├── driver/      # turn/step 驱动器（cos-agent-loop 移植，注册为 ariadne-loop）
│       │                #   + scope（子 agent 父子接线 ParentScope：bind_scope_parent
│       │                #   在子 root 绑链 + 父介入监听器借住子的 registry，drop 即卸载）
│       │                #   + signal（RunSignal 取消信号：在途工具协作收束；驱动器宽限后硬弃）
│       │                #   + interrupt（取消打断给已写 tool/call 补合成 tool/result）
│       │                #   + compact（生成线自动上下文压缩：视野超阈值→检查点摘要 + 保留
│       │                #   最近 6 轮原文；只改模型视野，会话日志全量保留）
│       ├── tools/       # 通用工具，一个能力一目录：
│       │                #   fs（mod/paths/read/write/search/list/glob：区间读 + 文本搜索；
│       │                #     研究线写盘守 ASCII 笔记命名，课程目录用自由命名）/
│       │                #   web（mod/client/fetch/crawl/html/search/render：抓取 +
│       │                #   反爬页识别 + HTML 正文抽取 + 链接清单 + web_search：
│       │                #   tavily（多 key 轮转）| searxng + render：无头浏览器渲染）/
│       │                #   shell（policy 风险三档 / run 子进程超时 / approval 审批表 /
│       │                #     tool = run_command：课程目录内执行，危险命令先确认）/
│       │                #   narrated（给工具加可选 `note`：一句给人看的说明，执行前剥掉）
│       ├── domain/      # 领域工具（门槛在工具层，落库由编排层 flush）：
│       │                #   card / pending / term / view_tree / verdict / evidence /
│       │                #   plan / chapter / graph（submit_graph + finish_graph）/
│       │                #   ask（ask_user 提问表单：多题、一次提交）/ brief（submit_learning_brief）/
│       │                #   framework_draft（submit_framework_draft）/
│       │                #   course_revision（submit_course_revision：只收改动清单）/
│       │                #   course_title（submit_course_title：从学习需求推断课程显示名）
│       │                #   （各为 contract+store+tool；evidence = fetch_source 抓取台账）
│       │                #   view.rs = DomainView 接缝（形状在此，实现在 pipeline）
│       ├── toolbox.rs   # 按能力（文件 / 只读文件 / 网络）产出工具子集
│       └── profile.rs   # 画像构件：角色 + 提示词段（带显式段序）+ 工具集 → 一个 agent
├── ariadne-tavily/      # Tavily 独立客户端：多 key 轮转负载均衡（429 冷却换 key / 401 作废，
│                        #   key 只以掩码出现；解析留在 agent 的 search.rs，本 crate 只管传输）
├── ariadne-pipeline/    # 领域层：三条线的编排 + 14 张业务表 + 研究三表 + 契约 + 提示词
└── ariadne-cli/         # 交付面（终端）：`ariadne-cli` 二进制——args（clap）/ dispatch /
                          #   generate / import_graph / chat / check / branch /
                          #   inspect / eval；**只做参数适配，不含编排**
    ├── eval/            # 迷你评测集（P5）：mini.toml（~20 条 + 留出题）
    ├── prompts/         # 提示词段（是数据不是代码）：core / gen / trunk / learn /
    │                    #   blocks（教学块，主线+支线共用）/ converge / check / eval-grade
    │                    #   + research/（线① 阶段段：disambiguate / plan / investigate /
    │                    #     build / spec / deliver；一阶段一文件）
    │                    #   + research/probe.md（线① 的探测子角色段）
    │                    #   + research/revise.md（课程修订角色段：独立步骤，不占阶段表）
    │                    #   + research/grill.md（课程澄清角色段：独立步骤，不占阶段表）
    └── src/
        ├── assemble/    # ★ 统一装配：assemble_agent（三条线共用）；view.rs = DomainView 实现
        ├── chat/        # 线②：state_digest / trunk（一轮编排 + sediment 落库件 +
        │                #   sections 基础提示词段）/ session /
        │                #   blocks（教学块：:::callout / :::quiz / :::chart 解析 + 降级 +
        │                #   纯文本投影；渲染在 gpui features/conversation/blocks/）/
        │                #   branch / tree（会话树投影）/
        │                #   learn（主线学习：按当前位置注入规格）/ section（开始某节 / 下一节）/
        │                #   section_log（轮号→教学节点台账：画布按章画分隔线）/
        │                #   term_ask（术语追问措辞：点了术语、库里没卡时自动发的那一轮）/
        │                #   materials（本节材料：locator + 读取路径，教学段渲染）/
        │                #   reference（引用块：选段/文件+行区间/URL → 模型输入的固定格式）/
        │                #   converge（换节收束：收束点=有叶的支，叶→支→干逐级提炼；
        │                #     输入 = 互动原话 + 用户笔记 + 选择题作答）
        ├── check/       # 线③：neighborhood / materials（材料位置 + 验收点 + 判定纪律）/
        │                #   persist / log
        ├── research/    # ★ 线① 编排（与 chat/ check/ 平级）：
        │                #   stages（编排单点：阶段表）/ prepare（输入准备：库/目录/LLM/检索/
        │                #     工作区/参考资料）/ stage_agent（一阶段一会话：
        │                #     sessions/<slug>/<label>.jsonl）/ run / turn /
        │                #   plan（submit_plan 落库）/ investigate（有界循环：一步一会话，
        │                #     第一个未完成 step）/
        │                #   grill（澄清聊天：多轮会话 + brief / 框架草稿）/
        │                #   outline（大纲/OPML/FreeMind 解析 + 用户框架种子落库）/
        │                #   framework（用户框架摘要：注入 Plan/Investigate）/
        │                #   build / spec（分章规格：同形/有序/层级分明）/ spec_task（规格任务材料）/
        │                #   spec_fill（只补缺规格的增量入口）/ resume（续跑路由）/
        │                #   revise（课程修订：digest / task / plan / apply / restart；
        │                #     干跑 + 预览 + 备份后按用户要求改大纲；工作台「让 agent 补齐」复用它）/
        │                #   budget（三上限熔断）/ task / params（一次运行的参数）/
        │                #   build_retry（构建阶段打回重做：违规清单回给模型再试）/
        │                #   settle（收尾算总账：熔断留痕、未覆盖清单、最终报告）/
        │                #   textbook（主教材骨架 + 材料覆盖门槛）/ title（课程名收尾与兜底）/
        │                #   fanout（spawn_research：预算 + 回收 + scope 接线）/
        │                #   references（用户参考资料：文件/网页/长文本分路摄取 +
        │                #     PDF/Office/EPUB 抽取 + 图片 OCR / 视频字幕尽力解析 +
        │                #     index.md 索引 + manifest 续跑）
        ├── db/          # 17 张表（14 业务 + 计划两表 + chapter_spec）：
        │                #   state（库句柄与生命周期）/ schema（建库与补列）/
        │                #   types / write* / read（含 read_term_mentions 术语提及 /
        │                #   read_note / read_quiz）/ util /
        │                #   seed（用户框架种子）/
        │                #   syllabus（课表：树前序、按节开课；章只分组，条目并入节）
        ├── graph/       # 图谱契约：types / parse / validate（含 GraphLimits：用户框架不套 5–8）/
        │                #   evidence_gate（证据门槛）/ order（教材前序：章 → 其节 → 下一章）
        ├── term_scan.rs # 术语 / 别名提及扫描（纯函数：最长匹配 + ASCII 词边界，不落库）
        ├── eval/        # 迷你评测集（P5）：set（评测集）/ metrics（三态计引用等）/
        │                #   grade（rubric 评分员）/ run（跑批 + 报告 + 基线对照）
        ├── run/         # 一次运行的**外壳契约**（三线共用的外围）：
        │                #   stage（阶段词表）/ events（stdout 事件出口 + 订阅投影）/
        │                #   report（收尾报告）/ llm + search + browser（外部服务设置）/
        │                #   stream（正文增量旁路）/ activity（过程活动旁路）/
        │                #   config（设置页读状态 + 写回）/ paths（课程目录 / 材料工作区解析）/
        │                #   approval（命令审批类型）
        └── prompts/     # 段常量 / 清单 / 显式段序（数据在 prompts/*.md）
```

> **一条线一个领域模块**：线① `research/`、线② `chat/`、线③ `check/`——编排住在领域层，
> 交付面（`ariadne-cli` / `ariadne-gpui`）在库外，只把参数映射过去。
> **本节材料是跨线对象**：`node_source.locator` + `source.path` 由 `db::materials_of_node`
> 读出；教学段（`chat/materials.rs`）与检查段（`check/materials.rs`）只渲染位置，读原文走
> fs 工具。教材模式的骨架与门槛在 `research/textbook.rs`，前序在 `graph/order.rs`（ADR-0015）。
>
> 线① 的阶段顺序与产出去处**只在 `research/stages.rs` 声明一次**，
> 与 `Stage::ALL` 的一致性由 `research/tests.rs` 兜住（加阶段不能只改枚举）。

> **装配只有一个入口**：`crates/ariadne-pipeline/src/assemble/mod.rs::assemble_agent`。
> 三条线各写一遍 `anchor + RunConfig + assemble + 建 agent + 替提示词段` 是重复与漂移的
> 根源——各线只声明**本线的提示词段与工具面**（`AgentSetup` + `AgentTools`），
> 收尾走 `Assembled::finish()`。新增一条线照此办理，不要再抄一份接线。
>
> **反向依赖不允许**：能力层 → 领域层是单向的。`view_tree` 要看领域状态，
> 所以接缝（`DomainView`）声明在能力层、实现（`SnapshotView`）留在领域层。

历史模块 `base/` 已拆迁（模板遗留）：**禁止再引入 `base`**，新代码只进上表分层。

> **二进制名**：桌面端（主入口）叫 `ariadne`（`crates/ariadne-gpui`），CLI 调试台叫
> `ariadne-cli`（`crates/ariadne-cli`）。两个名字不同，不会再互相覆盖（ADR-0002 的教训）；
> 改名前先查这张表。

## 提示词是数据，不是代码

- 提示词段在 `crates/ariadne-pipeline/prompts/`（线① 的阶段段在 `prompts/research/` 下，
  一阶段一文件），可单独调换、增删；段常量 / 清单 / **显式段序刻度**在
  `src/prompts/`（`segments` / `order`），
  阶段 → 段的对应只在装配处（`src/research/stage_agent.rs`）取一次。
- **硬约束不靠提示词自觉**：结构标准 enforce 在工具层校验器
  （`graph/validate.rs`，违规整块拒收），**证据门槛** enforce 在 `graph/evidence_gate.rs`
  （声称锚定必须带已真抓过的来源，违规整块拒收），落卡门槛在 `tools.rs`。
- 需要模型「先自查再交正文」的清单放**任务消息层**（`research/task.rs` 的 `stage_task`）——
  实测写进 system 段会被系统性无视。
- **图谱深度**：默认 3 层；只有某个分支内容一层说不清时才继续细分（最多第 5 层）。上限单点在
  `graph/types.rs::MAX_DEPTH`（生成校验与运行期改挂载共用）。**节点总数不设硬限**
  （2026-11-12：原先的 20–40 会让模型每次写到 40 顶格；规模由内容决定），
  一级分支仍 5–8；分章规格第 4、5 层沿用「条目」，课表顺序不变。
- **输入是学习需求，课程名由 agent 推断**：`Params.domain` / `domain.name` 存用户需求
  （续跑与界面定位的稳定键）；消歧阶段用 `submit_course_title` 推断显示名，写
  `domain.title`。界面显示 `title`，续跑与课程切换仍用 `name`。
- 校验器分层原则：**只拒「写了但写错」，不拒「没写」**。新增可选字段为空时必须放行，
  否则新契约会把已跑通的管线卡死。

## 桌面端（`crates/ariadne-gpui`）——按功能纵切

```
crates/ariadne-gpui/src/
├── main.rs             入口：gpui 应用、主题装配、开窗（唯一一处）
├── app.rs              壳：四学习视图 + 设置入口 + 顶条 + 右侧覆盖式资料抽屉 + 跨功能订阅
├── app/                壳内动作（课程删除确认与执行 / 侧栏导航 / 跨功能订阅）
├── courses.rs          课程列表 / 切换 / 删除框（切课的唯一真源）
├── store.rs / store/   库句柄 / 课程数据读取 / 外观偏好（路径与配置解析在 pipeline）
├── theme.rs            字号 / 间距 / 圆角、语义色板与三态外观
├── pan.rs              画布缩放 / 平移纯算法
├── course_map.rs       知识地图投影（章 / 节 / 条目）
└── features/<功能>/    conversation / graph / check / state / research / settings
    ├── view.rs | view/  UI 与事件接线（大的按 render / controls / references 拆）
    ├── actions.rs       长耗时动作（专用线程 + 事件通道）
    └── <纯逻辑>.rs      可单测的投影 / 布局 / 标签
```

**当前视图**：`conversation`（线②会话树+对话）/ `graph`（知识地图，学习视图只读）/
`check`（线③费曼检查）/ `state`（11 表读侧 + 材料阅读，右侧「资料」抽屉）/
`research`（线① 交互工作台：目标/框架入口 + 可手搭/导入的框架画布（拖拽改父/排序）+
澄清聊天 + 提问卡 + 生成/补齐进度 + 复核；编辑只在工作台，地图用「✎ 编辑框架」跳过来）/
`settings`（模型三项 + 连接测试 / 检索与渲染 / 三态外观 / 路径；入口在侧栏底部齿轮）。

- **依赖方向单向**：`main → app → features → store/theme/pan`。
  功能之间不互相引用；跨功能联动统一走 `AppShell` 的事件订阅
  （`NodeSelected` / `MaterialSelected` / `TermAsked` / `ResearchFinished` / `GraphChanged` /
  `LearningChanged` / `CheckFinished`）。
- **纯逻辑必须可单测**：投影、布局、标签、缩放算法放独立模块（例：`pan.rs`、
  `features/conversation/layout.rs`、`features/research/{state,draft/layout}.rs`、
  `features/research/view/references/labels.rs`），
  不依赖 gpui 上下文。
- **长耗时只走线程 + 通道**：tokio 未来不上 gpui 执行器；参照
  `features/research/actions.rs` 与 `features/conversation/actions.rs`。
- 添加新功能 = 在 `features/` 下开一个目录，不要往 `store.rs` / `theme.rs` 里塞业务。
- 行数软限 **300**、硬限 **500**；超限按 `view.rs + view/{render,controls,...}.rs` 拆，
  `mod.rs` 只做声明与 re-export。
- **字号 / 间距 / 圆角一律取 `theme.rs` 的刻度**，不写零散数值；颜色取
  `theme::palette()` 的语义色（`bg` / `bg_soft` / `bg_raised` / `accent` / `ok` / `info` /
  `warning` / `error`），组件里不写死色值。明暗跟随系统由 `main.rs` 装配一次。
- **每类信息只有一个「家」**：同一份数据不要在侧栏与主区各列一遍。
- **会话树与对话是同一个视图**：结构（谁挂在谁下面）与内容（那轮谈了什么）是同一件事，
  不要再拆成两个主视图；卡片要带轮数与最近一句。
- 布局是**左侧可折叠导航栏 + 主区**：展开 15rem、收起 3.25rem；右侧「资料」是**覆盖式
  抽屉**（20–46rem），只盖主区、不挤压它。不要再加常驻栏——早期三栏常驻固定吃掉 733px，
  画布永远挤，这条教训在这里不许重演。
- 入口 `AppShell` 只做装配与生命周期；取数与渲染分离。
- **没有 IPC、没有手写前端类型镜像**：界面直接消费 `ariadne-pipeline` 的 `Serialize`
  形状，改 Rust 字段由编译器把消费点暴露出来。
- 迁移完成后**删除**被替代文件，不留 `xxx-v2` / 旧版保留死文件。

## 重构节奏

1. **拆超长文件**（行为不变）：超 500 行按职责拆开。
2. **清历史分层**：`base/` 这类杂物间迁到目标分层，编译通过即可合。
3. **视图与领域解耦**：gpui 只调 `ariadne-pipeline` 公开入口，不复制编排 / SQL。
4. **补关键单测**：优先 pure 逻辑与解析 / 校验路径。

每步要求：受影响 crate 的测试全绿（范围见「提交与检查」）；能跑则
`cargo run -p ariadne-gpui` 冒烟主流程（窗口、课程切换、学习状态首屏）。

禁止一次性大爆炸重写；每个 PR 只做一层 / 一组文件，可独立回滚。

## 提交与检查

- 提交信息：`refactor(rust): …` / `feat(ui): …` / `docs: …`。
- **验证范围跟着改动面走**：每次改动只跑**受影响 crate** 的测试
  （`cargo test -p <改到的 crate>`，如 `-p ariadne-agent -p ariadne-pipeline`），
  不必每次全量。全量 `cargo test --workspace`（仓库根）留给**阶段验收**：一组切片
  做完、或合并进 `main` 之前跑一次全绿；跨 crate 契约变动、影响面不明时按全量处理。
- 动 Rust 后每次：`cargo fmt -p ariadne-agent -p ariadne-pipeline -p ariadne-cli -p ariadne-gpui -p ariadne-tavily -- --check`
  + `cargo clippy --workspace --all-targets -- -D warnings`——clippy 覆盖全 workspace 的
  **编译面**，所以测试不必为「还能不能编过」跑全量。
  cos 已是 `git + rev` 依赖（cos-rs，见根 `Cargo.toml`）：源码在 `~/.cargo/git` 下、不是
  workspace 成员，`cargo fmt --all` 不再有连坐风险；上面显式列 `-p` 只为命令自解释。
- **结构检查**：`node scripts/check-rust-layers.mjs`（零依赖）——crate 依赖方向、
  `crates/*` 不得依赖 Tauri、`graph/` 零 IO、`crates/*` 不得反向引用 `ariadne_pipeline`
  的能力层、500 行硬限。CI（`.github/workflows/ci.yml`）跑同一套命令（fmt / clippy /
  全量测试也在那里），**合并前**本地要能过同一套。
- 依赖与工具链：新依赖进根 `[workspace.dependencies]`，成员写 `<name>.workspace = true`；
  lint 基线在根 `[workspace.lints]`（成员 `[lints] workspace = true`）；工具链钉在
  `rust-toolchain.toml`。加 lint 规则前先跑一次 clippy，确认零新增告警再提交。
- 动 `crates/ariadne-gpui` 模块结构后：更新 [docs/development.md](docs/development.md)
  的目录结构一节，避免文档漂移。

## 已知偏差

- gpui 换壳尚未补齐 Tauri 版的部分能力（首次使用引导、托盘 / 单实例、课程修订与重开、
  地图与资料写侧、支线折叠等）。清单与状态见
  [docs/gpui-port-gaps.md](docs/gpui-port-gaps.md)，不要凭印象判断「已经有了」。
