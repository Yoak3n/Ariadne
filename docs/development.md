# 开发指引

代码组织约定见仓库根 [AGENTS.md](../AGENTS.md)——**改代码前先读**。

## 环境要求

- Rust 工具链（stable，edition 2021）
- Linux 桌面开发库（gpui 的 Wayland + X11 后端）：`libfontconfig1-dev` /
  `libfreetype6-dev` / `libxkbcommon-dev` / `libwayland-dev` / `libx11-xcb-dev` /
  Mesa（GL/EGL/Vulkan）开发包
- Node.js（仅结构检查脚本用，零依赖，不需要 `npm install`）

## 快速开始

```bash
# 只跑管线（不需要前端）：骨架模式，不调 LLM
cargo run -p ariadne-cli --bin ariadne-cli -- generate Python

# 真跑：接真实 LLM
cargo run -p ariadne-cli --bin ariadne-cli -- generate Python --live

# 教材模式 + 课程目录（xv6 这类代码课）：
# 主教材按章序建图，每个非根节点带章/节 locator；agent 在课程目录里读源码、跑 make
cargo run -p ariadne-cli --bin ariadne-cli -- generate "学习 xv6" --live \
  --reference /path/to/xv6-book.pdf --textbook-index 0 \
  --course-dir /path/to/xv6

# 查学习状态库（CLI 读侧；会打印课程目录与每个节点的材料锚点）
cargo run -p ariadne-cli --bin ariadne-cli -- inspect

# 主干对话跑一轮（线②；上下文由状态库现取）
# CLI 没有审批弹窗：Confirm 类命令默认拒绝；要放行加 --allow-risky（Deny 类永远拒）
cargo run -p ariadne-cli --bin ariadne-cli -- chat Python --say "装饰器到底是什么？"
cargo run -p ariadne-cli --bin ariadne-cli -- chat "学习 xv6" --say "讲讲 scheduler" --allow-risky

# 支线（线②，设计 5.9）：看会话树 / 开一条 / 在里面问 / 折叠回去
cargo run -p ariadne-cli --bin ariadne-cli -- branch Python
cargo run -p ariadne-cli --bin ariadne-cli -- branch Python --open "装饰器"
cargo run -p ariadne-cli --bin ariadne-cli -- chat Python --say "装饰器的 @ 什么时候执行？" --branch br_1
cargo run -p ariadne-cli --bin ariadne-cli -- branch Python --close br_1 --summary "定义期执行：@deco 等价于 f = deco(f)"

# 费曼检查（线③）：你讲回来，对着 DAG 挑缺的
cargo run -p ariadne-cli --bin ariadne-cli -- check Python --node 语言核心 --say "语言核心就是 Python 的语法，多练就行"
cargo run -p ariadne-cli --bin ariadne-cli -- check Python --node 函数 --file my-notes.txt

# 桌面端（gpui 窗口直调领域层，无 IPC）
cargo run -p ariadne-gpui
```

> 桌面端是 `crates/ariadne-gpui`。Wayland 后端优先、X11 兜底；无显示环境（CI / SSH）
> 只跑测试与结构检查，不开窗。macOS / Windows 还没有构建验证过，在那之前只保证 Linux。

两端都是**一份库装多个领域**（领域在库内 `domain` 表分行）：桌面端与 CLI 缺省都指向
应用数据目录下的 `state.db`（CLI 可用 `--db` 另指）。

## LLM 与检索配置

API key **不走环境变量**：只从 CLI 参数 `--llm-api-key` 或本地配置文件
`ariadne.local.toml`（gitignore）解析。

```toml
# ariadne.local.toml
api_key = "…"
base_url = "https://opencode.ai/zen/go/v1"   # 可省略（opencode go 网关；任意 OpenAI 兼容端点）
model = "deepseek-v4.1-flash"                # 可省略

# 检索后端（线① 的 web_search）——不写这张表 = 不挂该工具
[search]
backend = "tavily"                   # tavily（托管 API，多 key 轮转）| searxng（自建、零成本）
base_url = "https://api.tavily.com"  # searxng 必填；tavily 缺省 https://api.tavily.com
api_key = "tvly-…"                   # tavily 必填；searxng 不需要
api_keys = ["tvly-…", "tvly-…"]      # 可选：与 api_key 合并去重；多 key 轮转摊开月度配额
max_results = 8                      # 缺省 8，上限 20

[browser]                            # 无头浏览器渲染（可选）——不写这张表 = 纯 HTTP 抓取
executable = "/usr/bin/chromium"     # 可省：CHROME 环境变量 → PATH 常见名自动探测
timeout_secs = 45                    # 可省：单页渲染总超时，缺省 45（5..=300）
```

优先级：CLI 参数 > 配置文件 > 缺省值；LLM 的 `api_key` 没有缺省，缺了直接报错。
LLM 侧：请求带 `x-opencode-session`（值 = 本线会话 id，opencode go 网关的会话路由要求）
与自报 UA；网关识别不了这些头时忽略即可。
检索侧：**没有 `[search]` 表就不挂 `web_search`**（能力不存在，而不是挂一个永远报错的工具）；
写了但写错（backend 不认识 / 缺 base_url / 缺 key）**启动即报错**，不静默降级。
tavily 的多 key 轮转（`ariadne-tavily` crate）：按请求轮转均摊配额；429 冷却 60s 换下一个
key、401/403 直接作废，key 只以掩码出现在日志里——**加 key 只改配置，不改代码**。
抓取（`fetch_source` / `crawl`）不需要配置，任何情况下都在线；`crawl` 只批量取材不进
台账，URL 写进来源前仍须逐条 `fetch_source` 真抓。
渲染侧（`[browser]`）：配置后 `fetch_source` / `crawl` 先经真实 Chromium 渲染
（JS 页面可读、懒加载触发），需要本机有 Chromium 系浏览器；渲染失败回退纯 HTTP
并在正文注明。背景与取舍见 [ADR-0012](adr/0012-headless-rendering.md)。

> **SearXNG 的坑**：`format=json` 默认**关着**，要在 `settings.yml` 里给
> `search.formats` 加上 `json`（`formats: [html, json]`）并重启，否则我们拿到的是 HTML。
> 最小起法：`docker run -d -p 8080:8080 searxng/searxng`（改配置挂载 `settings.yml`）。

## 生成一次

```bash
cargo run -p ariadne-cli --bin ariadne-cli -- generate Python --live
```

### 断点续跑（`--resume`）

中断后重跑不重做已完成步——复用同名领域的最新状态：

```bash
cargo run -p ariadne-cli --bin ariadne-cli -- generate Python --live --resume
```

语义：消歧阶段不重跑、已有研究计划不重规划、「检索执行」从**第一个未完成 step**
继续（`pending`/`running`；`completed`/`blocked` 不重做）；图谱已在库则跳过构建阶段。
新跑（不带 `--resume`）仍是一跑一新 domain 行，历史不覆盖。

### 迷你评测集（P5，联网实跑）

```bash
# 单 agent 基线（不挂子探测）→ 正式跑（fan-out）并对照基线差值：
cargo run -p ariadne-cli --bin ariadne-cli -- eval --no_fanout --grade
cargo run -p ariadne-cli --bin ariadne-cli -- eval --baseline runs/eval/eval-<时间戳>/report.json
```

评测集是数据：内置 `crates/ariadne-pipeline/eval/mini.toml`（~20 条真实 query +
自建留出题），`--set <路径>` 换集。每条 query 跑完整管线（产物在
`runs/eval/eval-<时间戳>/<题 id>/`），报告 `report.json` 含：墙钟 / token /
节点与分支 / 分章规格覆盖 / 计划步骤完成度 / **引用三态**（无 / 有 / 支持）/
来源抓取率；`--grade` 另起**独立上下文的 rubric 评分员**（六轴，每分必带证据）。

### 预算与熔断（P4）

三个上限：`--max-steps`（检索执行轮数，缺省 24）/ `--max-wall-secs`（缺省 21600 = 6 小时）/
`--max-tokens`（缺省 0 = 不限）；任一为 0 即该项不限。到顶**不失败**：检索执行留 15%
给合成阶段（reserve-then-degrade），未完成的 step 全部记 `blocked`（原因写明），
交付阶段输出「部分框架 + 未覆盖清单」。桌面端「生成」工作台用默认预算跑，阶段进展经
事件通道实时上屏（桌面的墙钟兜底比预算多留 5 分钟）。

## 手写图谱入库（`import`）

不接 LLM：图谱 JSON（形状同 `submit_graph` 提交的图谱，见 `graph/types.rs`）先过工具层结构校验，再走**同一条落库路径**；
校验不过整块拒收。手写基准走这条，例：

```bash
cargo run -p ariadne-cli --bin ariadne-cli -- import Python \
  --graph fixtures/golden/python.graph.json
```

`fixtures/golden/python.md` 是同一份骨架的人读版（mermaid），改动要两份同步。

## 目录结构

三层分工（cos / ariadne-agent / ariadne-pipeline）见 [framework.md](framework.md)。
**装配只有一个入口**：`crate::assemble::assemble_agent`。

```
crates/ariadne-agent/src/            # agent 能力层（通用能力 + 领域工具 + 驱动 + 画像）
├── driver/            # turn/step 驱动器（cos-agent-loop 移植，注册为 ariadne-loop）：
│                      #   mod（驱动 id + 工厂注册）/ core（内部状态）/ turn / agent /
│                      #   interrupt（取消打断给已写 tool/call 补合成 tool/result）/
│                      #   resume（失败轮同轮续跑：不新写 turn/start、按同轮号补完）/
│                      #   scope（子 agent 的 scope 父子接线：ParentScope 介入面）/
│                      #   compact（生成线自动上下文压缩：20k tokens 触发，摘要检查点 +
│                      #     保留最近 6 轮原文；只改模型视野，会话日志全量保留）
├── tools/             # 通用工具，一个能力一目录：
│                      #   fs（mod/paths/read/write/search/list/glob：区间读 + 文本搜索 +
│                      #     工作区围栏；research 写盘守 ASCII 笔记命名，课程目录用自由命名）
│                      #   web（mod/client/fetch/crawl/html/search：抓取 + 反爬识别 +
│                      #     正文抽取 + web_search——后端见「LLM 与检索配置」）
│                      #   shell（policy 风险三档 / run 子进程 / approval 审批表 /
│                      #     tool = run_command：课程目录内执行，危险命令先确认）
├── toolbox.rs         # 按能力（文件 / 网络）产出工具子集
├── profile.rs         # 画像构件：角色 + 提示词段（带显式段序）+ 工具集 → 一个 agent
│                      #   （装配 root 在编排层：pipeline 的 assemble_agent）
└── domain/            # Ariadne 领域工具面（门槛在工具层，落库由编排层 flush）
    ├── card.rs        #   write_card + CardStore（拒收尝试也留痕，可审计）
    ├── pending.rs     #   mark_pending + PendingStore
    ├── term.rs        #   mark_term + TermStore（设计 5.7 术语表随聊更新）
    ├── view_tree.rs   #   view_tree 看状态下钻（经 DomainView 接缝取数）
    ├── view.rs        #   DomainView 接缝：形状在能力层、实现在领域层
    ├── vocab.rs       #   领域词表（认识等级 / 长度上限）
    ├── course_title.rs #  submit_course_title：从学习需求推断课程显示名
    ├── verdict/       #   contract（词表 + 类型 + validate）/ store / tool（submit_verdict）
    ├── graph/         #   contract（批形状 + 批级门槛）/ store（跨批合并）/ tool
    │                  #   （submit_graph 分批提交 + finish_graph 收尾；结构校验在 pipeline）
    ├── evidence/      #   contract（URL 归一化 / 内容指纹 / 片段）/ store / tool（fetch_source
    │                  #   ——抓取即记账，落库时给 source 盖 content_hash / snippet）
    ├── plan/ chapter/ #   submit_plan + close_step、submit_chapter_spec（contract + store + tool）
    ├── evidence/      #   fetch_source 抓取台账（contract + store + tool）
    ├── ask/           #   ask_user 提问表单（contract / parse / render / sink / tool）
    ├── brief/ framework_draft/   #   submit_learning_brief、submit_framework_draft
    ├── course_revision/ #  submit_course_revision：只收改动清单（contract + validate + store + tool）
    └── tests/         #   fixtures（假视图）+ 按工具族拆的测试（tools_card / tools_term / …）

crates/ariadne-pipeline/src/
├── assemble/            # ★ 统一装配：assemble_agent / AgentSetup / AgentTools / Assembled::finish
│                        #   + view.rs（SnapshotView：DomainView 的领域侧实现）
│                        #   （装配前校验本线提示词段：core 在最前、段名段序不重复）
├── chat/                # 线②：state_digest（状态摘要）/ trunk（一轮编排 + sediment 落库件 +
│                        #   summary 轮摘要 + sections 基础提示词段）/
│                        #   blocks（教学块：:::callout / :::quiz / :::chart 的解析 + 降级 +
│                        #   纯文本投影；渲染在 gpui）/
│                        #   session（会话日志读写 + 失败轮续跑准备）/ branch（支线：开 / 折叠 / 会话树）/
│                        #   tree（会话树投影）/ learn（主线学习：按当前位置注入规格）/
│                        #   section（开始某节 / 下一节 / 原地重试本节）/
│                        #   section_log（轮号→教学节点台账：会话树按章画分隔线）/
│                        #   term_ask（术语追问措辞）/
│                        #   materials（本节材料：locator + 读取路径）/ converge（换节收束：叶→支→干）
├── check/               # 线③费曼检查：neighborhood（邻域清单，纯函数）/ materials（材料位置 +
│                        #   验收点 + 判定纪律）/ persist（缺→待补、错→信号、讲清了→生命周期）/
│                        #   log（check-<领域>.jsonl 事实源）
├── db/                  # 17 张表（14 业务 + 计划两表 + chapter_spec）：
│                        #   state（库句柄）/ schema（建库与补列）/ types / util /
│                        #   write{,_graph,_term,_path,_plan,_spec,_note,_quiz} /
│                        #   read{,_graph,_card,_domain,_term_mentions,_note,_quiz} / edit{_node,_card,_term} /
│                        #   tree（深度/后代）/ order（阅读序上的兄弟重排）/ grade /
│                        #   syllabus（课表：树前序、按节开课；章只分组，条目并入节）
├── graph/               # 图谱契约：types / parse / validate / order（教材前序，纯函数）
├── term_scan.rs         # 术语 / 别名提及扫描（纯函数：最长匹配 + ASCII 词边界，不落库）
├── research/            # ★ 线① 编排（与 chat/ check/ 平级，目录即材料清单）：
│                        #   stages（**编排单点**：阶段表）/
│                        #   prepare（输入准备：库/目录/LLM/检索/工作区/参考资料）/
│                        #   stage_agent（一阶段一会话：sessions/<slug>/<label>.jsonl）/
│                        #   run（主流程：每阶段独立会话 → 落库 → 收尾报告）/
│                        #   turn（单阶段一轮）/
│                        #   plan（submit_plan → 研究计划落库）/ investigate（有界循环：
│                        #   一步一会话，取第一个未完成 step）/ build（图谱校验落库 + flush）/
│                        #   spec（分章规格：图依赖校验 + 幂等落库）/
│                        #   revise（课程修订：digest / task / plan / apply / restart；
│                        #     干跑 + 预览 + 备份后按用户要求改大纲）/
│                        #   resume（续跑路由；会话不跨 run 续载）/
│                        #   budget（三上限熔断：reserve-then-degrade）/
│                        #   task（阶段任务消息）/ fanout（spawn_research 子探测 + scope 接线）/
│                        #   textbook（主教材骨架 + 材料覆盖门槛）/ title（课程名收尾与兜底）/
│                        #   references（用户参考资料：文件/网页/长文本分路摄取 +
│                        #     PDF/Office/EPUB 抽取 + 图片 OCR / 视频字幕尽力解析 +
│                        #     references/index.md 索引 + manifest 续跑）
├── eval/                # 迷你评测集（P5）：set / metrics / grade / run
├── run/                 # 一次运行的**外壳契约**（三线共用的外围）：
│                        #   stage（阶段词表）/ events（stdout 事件出口 + 订阅投影）/
│                        #   report（收尾报告）/ llm + search + browser（外部服务设置；
│                        #   指数退避用 cos-llm 的 RetryAdapter）/
│                        #   stream（正文增量旁路）/ activity（过程活动旁路）/
│                        #   config（设置页读状态 + toml_edit 写回，保注释与其他表）/
│                        #   paths（课程目录 / 材料工作区解析）/ approval（命令审批类型）
├── prompts/             # 提示词段（是数据不是代码）：core（跨线纪律）/ gen（线①角色）/
│                        #   trunk（线②角色）/ learn（线②教学，主线注入）/
│                        #   blocks（线②教学块，主线+支线）/ converge（收束提炼）/
│                        #   check（线③费曼检查角色）/
│                        #   + research/（线① 阶段段：s1-disambiguate / plan / investigate /
│                        #     s4-build / spec / s5-deliver；一阶段一文件）
│                        #   + research/revise.md（课程修订角色段，独立步骤，不占阶段表）
└── prompts/             # 段常量 / 清单 / 显式段序（数据在 prompts/*.md）

crates/ariadne-cli/src/               # 交付面（终端）：`ariadne-cli` 二进制（**只做参数适配，不含编排**）
├── main.rs             # 入口：声明模块树 + tokio main（编排都在 ariadne-pipeline）
├── args.rs             # clap 参数声明（全部子命令）
├── dispatch.rs         # 命令名 → 实现函数的分派（加子命令只改这里加一行）
├── generate.rs         # 线① 参数 → research::run；import_graph.rs 外部图谱入库
├── chat.rs / branch.rs # 线② 参数 → chat::trunk / 支线操作；inspect.rs 读侧渲染
├── check.rs / eval.rs           # 线③ / 评测参数适配

crates/ariadne-gpui/src/          # 桌面交付面：gpui 窗口直调领域层（无 IPC）
├── main.rs             # 入口：gpui 应用 + 主题装配 + 开窗（唯一一处）
├── app.rs              # 壳：四学习视图 + 设置入口 + 顶条 + 右侧覆盖式资料抽屉 + 课程切换
├── app/                # delete（课程删除确认与执行）/ nav（侧栏）/ subscriptions（跨功能订阅）
├── courses.rs          # 课程列表 / 切换 / 删除框（切课的唯一真源）
├── store.rs / store/   # 库句柄 / 课程数据读取 / 外观偏好（路径与配置解析在 pipeline）
├── theme.rs            # 字号 / 间距 / 圆角与语义色板
├── pan.rs              # 画布缩放 / 平移纯算法
├── course_map.rs / course_map/   # 知识地图投影（章 / 节 / 条目；links = 前置/相关边投影）
└── features/           # 功能纵切：conversation / graph / check / state / research / settings
    ├── <功能>/view.rs | view/     # UI 与事件接线（大的按 render / controls / references 拆）
    ├── <功能>/actions.rs          # 长耗时动作（专用线程 + 事件通道）
    ├── <功能>/<纯逻辑>.rs         # 可单测的投影 / 布局 / 标签
    ├── conversation/{canvas,layout,detail}/   # 会话树画布 / 列布局 / 轮详情
    ├── conversation/view/composer/            # 输入区（引用块 / 排队 / 停止）
    ├── research/{draft,state}.rs + view/framework/   # 工作台：草稿树 + 框架画布
    ├── state/{terms,mentions}.rs  # 术语行（别名 + 提及反链）/ 范围投影
    └── graph/links.rs             # 前置/相关 chip（note tooltip，点击地图内跳转）

> **结构靠一条可执行的检查兜底**：`node scripts/check-rust-layers.mjs`（零依赖，CI 同一套）。
> 它查 crate 依赖方向、`crates/*` 不得依赖 Tauri、`graph/` 零 IO、能力层不得反向依赖
> 领域层、500 行硬限。行数软限与超大 `mod.rs` 只提示，不挡提交。
> 桌面端没有 IPC，也没有手写前后端类型镜像——界面直接消费 `ariadne-pipeline` 的
> `Serialize` 形状，字段改名由编译器暴露。

### 界面骨架（app shell）

布局是**左侧可折叠导航栏 + 主区**，右侧「资料」是覆盖式抽屉；各栏独立滚动、整窗不滚
（gpui 里是 `v_flex().size_full()` + 内容区 `overflow_y_scroll()`）。

侧栏（`app.rs` + `app/nav.rs`）：
- 展开 **15rem**、收起 **3.25rem**（图标 + 侧栏开合按钮）；
- 顶部：课程切换器；中部：会话 / 知识地图 / 费曼检查 / 生成；底部：设置（齿轮）；
- 顶条：视图标题、完全访问开关、资料抽屉开关；
- 收起态用线性图标（`IconName`），不用单字：早先「话 / 图 / 树 / 讲」被实机证明猜不出来。

**为什么不是「顶栏 + 左右常驻栏」**（2026-10-07 首轮重排，2026-10-20 改为可折叠侧栏）：
那套三栏常驻的固定占用是 `2.6 + 19 + 24 = 45.6rem` = **733px**，1440 窗口下主区只剩 707px，
而画布要 ≥900px 才看得清——**画布永远是挤的**。现在的折中是：

1. 导航收进**可折叠侧栏**：展开时主区在 1440 下仍有约 1200px；窄窗自动收起后回到 ≈972px；
2. **右侧「资料」仍是覆盖式抽屉**（`app.rs` 的自绘非模态面板），浮在主区之上而非挤压它；
3. 左侧知识树抽屉已删除——它与知识地图是同一份层级数据的两套呈现。

主区四个学习视图（`ViewId::ALL`，加学习视图只改 `app/nav.rs` 一处；设置是第五个视图，
不在 `ALL` 里，入口固定在侧栏底部）：

| 视图 | 装什么 | 为什么值得独占主区 |
|---|---|---|
| 会话 | **会话树 + 选中分支的对话**（同一画布） | 结构与内容是同一件事的两面；拆成两个视图会逼用户来回切 |
| 知识地图 | 章 / 节 / 条目卡片 + 前置 chip | 学习视图；「✎ 编辑框架」跳到「生成」工作台，避免两个编辑器 |
| 费曼检查 | 复述输入 + 判定回显 + 历史 | 「你讲、它挑缺的」需要一块安静的输入区 |
| 生成 | 交互工作台：目标 / 框架入口 → 澄清聊天（提问卡）→ 可手搭/导入的框架画布 → 六阶段进展 → 复核（聊天式连续修改 + 补齐） | 建课是与 agent 一起搭框架的过程，不是一次性表单；低频但需要整块交互面 |

**会话视图的两个要点**：

1. **卡片带对话内容**：每张会话卡片显示轮数、最近一句、全局轮次区间（`#12–18`），
   以及它是否在「根 → 当前分支」这条路径上。
2. **在树里直接聊**：选中节点即切换「下一轮说在哪儿」，底部输入框发到该分支；
   生成中可回看旧卡，「回到实时」跳回正在生成的一轮。

右侧「资料」抽屉：当前分类是概览 / 卡片 / 术语 / 材料（本节 / 全部切换），另有材料阅读窗。
抽屉缺省 **30rem**，可拖左边缘在 20–46rem 之间调宽，只盖主区，侧栏始终可见、可点。
来源 / 信号 / 待补 / 回收站（以及卡片写侧）尚未移植；节点的框架编辑已在生成工作台落地，
见缺口清单。

**信息归属原则：每类信息只有一个「家」。** 「概览」只在右抽屉；主区正文里的**术语入口保留**
（点一下没问过就直接问、问过就打开它的卡），但不在别处重复列同一份清单。

**首次使用**：配置在设置页（侧栏底部齿轮）：模型三项 + 测试连接、检索 / 渲染、外观；
写入活动配置文件（`./` → `../` → 应用数据目录，取第一个存在项）。缺 key 时生成 / 会话 /
检查仍会在报错里给出配置文件路径。三步式 onboarding 尚未做，见缺口清单第一项。

四条约定：

1. **叶子视图是纯内容**——标题由所在容器（抽屉标题栏 / 主区顶条）提供，视图里不重复画外壳。
2. **字号 / 间距 / 圆角一律取 `theme.rs` 的刻度**，不要在视图里写零散数值；
   层级底色四档（`bg` / `bg_soft` / `bg_raised` / `bg_hover`）。
3. **抽屉是非模态的**：打开时点画布上的其他卡直接切换详情，不必先关抽屉；关闭走抽屉头按钮。
4. **颜色只有一个来源**：`theme::palette(is_dark)` 发布语义色（`accent` / `ok` / `info` /
   `warning` / `error` 等）；外观偏好（跟随系统 / 浅色 / 深色）在设置页切换，
   `main.rs` 启动时装配一次，`theme::apply` 是唯一压色板入口；视图里不写死色值。
   明暗切换已随设置页落地，不再是缺口。

## 日常开发入口

| 要改什么 | 去哪 |
|---|---|
| 提示词措辞 / 阶段纪律 | `crates/ariadne-pipeline/prompts/`（线① 阶段段在 `prompts/research/`） |
| 线① 的阶段顺序 / 产出去处 | `crates/ariadne-pipeline/src/research/stages.rs`（编排单点） |
| 阶段的用户消息与 JSON 契约 | `crates/ariadne-pipeline/src/research/task.rs` |
| 结构硬标准（校验规则） | `crates/ariadne-pipeline/src/graph/validate.rs` |
| 落卡门槛 | `crates/ariadne-pipeline/src/tools.rs` |
| 表结构与落库 | `docs/db-schema.sql` + `crates/ariadne-pipeline/src/db/` |
| 提示词段编排 + 显式段序 | `crates/ariadne-pipeline/src/prompts/`（`segments` / `order`） |
| 主干上下文（喂给模型什么） | `crates/ariadne-pipeline/src/chat/state_digest.rs` |
| 主干一轮编排 | `crates/ariadne-pipeline/src/chat/trunk/` |
| **任何 agent 装配**（三条线共用） | `crates/ariadne-pipeline/src/assemble/mod.rs`（`assemble_agent`） |
| 领域工具（落卡 / 待补 / 术语 / 看树 / 判定 / 抓取台账） | `crates/ariadne-agent/src/domain/` |
| 通用工具（文件 / 网络 / 检索 / 命令） | `crates/ariadne-agent/src/tools/`（`fs/` 含 `search.rs`、`web/`、`shell/`；`web/search.rs` = `web_search`，后端见「LLM 与检索配置」；`shell/` = `run_command` 三档 + 审批） |
| 课程目录与本节材料 | `crates/ariadne-pipeline/src/run/paths.rs` + `db/read_graph.rs::materials_of_node` + `chat/materials.rs`；教材模式在 `research/textbook.rs` + `graph/order.rs`（ADR-0015） |
| 画像构件（能力 = 工具子集） | `crates/ariadne-agent/src/profile.rs` 的 `AgentProfile` + `profile::create` |
| 驱动器（turn/step 循环） | `crates/ariadne-agent/src/driver/` |
| 术语治理（等级 / 解释 / 前置 / 别名 / 提及） | `crates/ariadne-agent/src/domain/term.rs`（`mark_term`）+ `db/edit_term.rs` + `term_scan.rs` + `db/read_term_mentions.rs`；桌面端入口 `features/state/{sections,terms}.rs` |
| 支线（会话树 / 开） | `crates/ariadne-pipeline/src/chat/branch.rs`；桌面端 `features/conversation/view/{turn,dispatch,actions}.rs` |
| 正文排版（markdown / 思考 / 工具步骤） | `features/conversation/{detail,detail_process}.rs`（`TextViewState` 可选中 + 步骤折叠） |
| 教学块（重点 / 练习 / 图表） | `crates/ariadne-pipeline/src/chat/blocks/`（parse / validate / plain）+ `features/conversation/blocks/`（callout / quiz / chart / view；实时面只读，详情面可作答） |
| 知识地图投影（章 / 节 / 条目 / 前置 / 相关） | `course_map.rs` + `course_map/links.rs` + `features/graph/{overview,chapter,parts,links}.rs` |
| 呈现树顺序与手排（教学顺序 / ↑↓ / 拖拽） | `crates/ariadne-pipeline/src/db/read_graph.rs` 的 `list_nodes` + `db/{tree,edit_node}.rs`（`move_sibling` / `move_node` / `reparent_node`）；桌面端的 ↑↓ 与拖拽在「生成」工作台的框架画布（`features/research/view/framework/`），知识地图只读 |
| 主区视图切换 | `app.rs` 的 `ViewId` / `menu` |
| 会话视图（树 + 对话合并） | `features/conversation/{canvas,layout,detail,detail_process,detail_selection}.rs` + `view/`（竖向树干：主干往下长、支线**左右岔**；行号 = 链内序号。右栏常驻轮详情，可拖宽；选段 → 引用块） |
| 应用外壳（可折叠侧栏 / 抽屉） | `app.rs` + `courses.rs` |
| 设计刻度与配色 | `theme.rs`（字号 / 间距 / 圆角 + 语义色板） |
| 课程级删除（库行 + 应用私有文件） | `crates/ariadne-pipeline/src/db/delete_domain.rs` + `crates/ariadne-gpui/src/{courses.rs,app/delete.rs}`；见 ADR-0017 |
| 线②桌面端（一轮收发 / 支线 / 下一节 / 审批） | `features/conversation/actions.rs` + `view/{turn,dispatch,controls}.rs` + `view/composer/`（引用块 / 排队 / 停止）+ `store.rs` |
| 线②引用块与过程人话 | `chat/reference.rs`（格式）+ `conversation/references.rs`（解析/标签）+ `tools/narrated.rs`（`note` 包装）+ `run/activity.rs` |
| 线③费曼检查（邻域 / 落库 / 事实源） | `crates/ariadne-pipeline/src/check/{neighborhood,persist,log}.rs` + `prompts/check.md` |
| 线③判定契约与工具（词表 / validate / submit_verdict） | `crates/ariadne-agent/src/domain/verdict/` |
| 线③桌面端（讲回来 + 判定回显 + 历史） | `crates/ariadne-gpui/src/features/check/{view,actions}.rs` |
| 三条线各自的画像（段 + 工具面） | `crates/ariadne-pipeline/src/assemble/setup.rs`（`AgentSetup` + `AgentTools`） |
| 桌面端读侧（快照 / 材料 / 会话投影） | `crates/ariadne-gpui/src/store.rs` + `features/state/` |
| 会话目录 / 检查事实源解析（与库同目录） | `crates/ariadne-pipeline/src/run/paths.rs` + `crates/ariadne-gpui/src/store.rs` |
| 窗口 / 主题装配 | `crates/ariadne-gpui/src/main.rs`；托盘 / 单实例未移植，见缺口清单 |

改完跑一遍：

```bash
cargo test -p ariadne-agent -p ariadne-pipeline -p ariadne-cli -p ariadne-gpui -p ariadne-tavily
cargo test --workspace                       # 全量：阶段验收 / 合并前
node scripts/check-rust-layers.mjs           # 结构检查（零依赖）
cargo run -p ariadne-cli --bin ariadne-cli -- generate Python           # 管线骨架，验连通
cargo run -p ariadne-cli --bin ariadne-cli -- generate Python --live    # 真跑，验输出
cargo run -p ariadne-gpui                    # 桌面端冒烟
```

> **换机器开发**先看 [handoff.md](handoff.md)（依赖仓库位置、进不了库的文件、已知坑）。

## 发布（Linux 通用包）

打 `v*` tag 触发 `.github/workflows/release.yml`，三个平台并行构建，产物挂到 GitHub Release：

| 平台 | 产物 | 说明 |
|---|---|---|
| Linux | `ariadne-<版本>-linux-x86_64.tar.gz` | Ubuntu 22.04 容器（glibc 2.35 基线）+ 静态 OpenSSL；桌面端二进制 + `.desktop` / 图标 / 安装说明 |
| macOS | `ariadne-<版本>-macos-universal.zip` | arm64 + x86_64 通用二进制，装进 `Ariadne.app`；ad-hoc 签名、未公证 |
| Windows | `ariadne-<版本>-windows-x86_64-setup.exe` | NSIS 安装程序：按用户安装、开始菜单快捷方式、卸载项；未签名 |

```bash
git tag v0.1.1 && git push origin v0.1.1
```

> 首次用 `gh workflow run release.yml --ref main` 手动跑一遍，确认三个平台的打包都对，再打 tag。
> macOS / Windows 的包未签名 / 未公证，放行方式写在包内 README 里。

## 运行数据

学习状态与会话都落在**应用数据目录**（`run::paths::app_data_dir`：Linux `~/.local/share/ariadne`，
macOS `~/Library/Application Support/ariadne`，Windows `%APPDATA%\ariadne`），不进版本控制：

- `state.db` — SQLite 学习状态库（投影；一个库装多个领域，**不做多库**）
- `chat-<slug>/session.jsonl` — 学习线事实源（主干 + 所有支线一份，靠事件上的 `branch` 标记区分）
- `check-<slug>.jsonl` — 费曼检查事实源（一次检查一行，append-only）
- `sessions/<slug>/<label>.jsonl` — 建课线阶段会话（一阶段一会话，检索一步一会话）
- `research-<slug>/` — 没有课程目录时的资料工作区（`references/` 与 `sources/`）
- `backups/` — 课程修订前的库备份
- `ariadne.local.toml` — 设置页保存的配置（Unix 上权限 0600）

> 路径按**库所在目录 + 课程稳定键的 slug**拼接（`run::paths`）；老库的原始目录名仍在时回退使用。
> 开发期想跑干净的一轮，把对应的 `chat-<slug>/` 挪走即可。
> 仓库根的 `runs/` 现在只剩评测跑批产物（`ariadne-cli eval` 的缺省输出目录 `runs/eval`）。

## 已知边界

见 [framework.md](framework.md) 末尾「边界与下一步」。已修：卡片依据等级按来源回填、
术语级出处落地、`path_entry` 运行期写入通道、落卡拒收留痕、卡片编辑与节点轻编辑、
线②主干（状态摘要 + 工具面 + CLI + gpui 会话视图）、线②**支线**（树状会话：岔路物理隔离 +
折叠摘要回流 + 嵌套；gpui 可开 / 选 / 分叉，折叠写摘要未移植）、线②**术语治理**
（设计 5.7：认识等级随聊更新 + 一句话解释入库 + 未接触前置显式化 + gpui 术语列表点击追问）。

线③**费曼检查闭环**也已落地（邻域清单 + `submit_verdict` 门槛 + 缺→待补 / 错→信号 /
讲清了→`已检查` + `check-<领域>.jsonl` 事实源 + CLI `check` + 桌面端「费曼检查」视图）。

检查历史已接进桌面端「费曼检查」视图。仍挂账：图谱全景图与会话树 mini-map、
回填后自动重跑生成线复验（目前是手动带参数重跑）。

## 已知迁移

`term.definition` 是 schema 定稿之后加的列。`CREATE TABLE IF NOT EXISTS` **不会**给已存在的
表加列，所以 `StateDb::open` 里有一道补列迁移（`db/schema.rs::ADDED_COLUMNS`，删列
同理登记 `DROPPED_COLUMNS`）——加列时把 (表, 列, ALTER DDL) 登记进那个常量即可，
新库由 DDL 直接带上；`db/tests_migrate.rs` 逐个钉住「删列 → 重开 → 能读能写」。
