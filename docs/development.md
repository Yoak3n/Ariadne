# 开发指引

代码组织约定见仓库根 [AGENTS.md](../AGENTS.md)——**改代码前先读**。

## 环境要求

- Rust 工具链（stable，edition 2021）
- Node.js ≥ 18 + pnpm
- Tauri CLI（已在 devDependencies 里）

## 快速开始

```bash
# 只跑管线（不需要前端）：骨架模式，不调 LLM
cargo run -p ariadne-cli --bin ariadne -- generate Python

# 真跑：接真实 LLM
cargo run -p ariadne-cli --bin ariadne -- generate Python --live

# 教材模式 + 课程目录（xv6 这类代码课）：
# 主教材按章序建图，每个非根节点带章/节 locator；agent 在课程目录里读源码、跑 make
cargo run -p ariadne-cli --bin ariadne -- generate "学习 xv6" --live \
  --reference /path/to/xv6-book.pdf --textbook-index 0 \
  --course-dir /path/to/xv6

# 查学习状态库（CLI 读侧；会打印课程目录与每个节点的材料锚点）
cargo run -p ariadne-cli --bin ariadne -- inspect

# 主干对话跑一轮（线②；上下文由状态库现取）
# CLI 没有审批弹窗：Confirm 类命令默认拒绝；要放行加 --allow-risky（Deny 类永远拒）
cargo run -p ariadne-cli --bin ariadne -- chat Python --say "装饰器到底是什么？"
cargo run -p ariadne-cli --bin ariadne -- chat "学习 xv6" --say "讲讲 scheduler" --allow-risky

# 支线（线②，设计 5.9）：看会话树 / 开一条 / 在里面问 / 折叠回去
cargo run -p ariadne-cli --bin ariadne -- branch Python --dir runs/chat-Python
cargo run -p ariadne-cli --bin ariadne -- branch Python --dir runs/chat-Python --open "装饰器"
cargo run -p ariadne-cli --bin ariadne -- chat Python --say "装饰器的 @ 什么时候执行？" --branch br_1
cargo run -p ariadne-cli --bin ariadne -- branch Python --dir runs/chat-Python --close br_1 --summary "定义期执行：@deco 等价于 f = deco(f)"

# 费曼检查（线③）：你讲回来，对着 DAG 挑缺的
cargo run -p ariadne-cli --bin ariadne -- check Python --node 语言核心 --say "语言核心就是 Python 的语法，多练就行"
cargo run -p ariadne-cli --bin ariadne -- check Python --node 函数 --file my-notes.txt

# 桌面端（前端 + 后端）
pnpm install
pnpm tauri dev
```

> 启动 Tauri 一律走 `pnpm tauri dev`，不要裸跑 `target/debug/ariadne.exe`——
> 后者没有 Vite dev server，前端资源是打包时的快照。

> **Linux 白窗坑**：webkit2gtk 2.54.1（Arch 2026-10-08 升级）的 DMABUF 渲染器在本机
> 出白窗——DOM 与网络都活着，就是画不出来。已在 `src-tauri/src/main.rs` 入口设
> `WEBKIT_DISABLE_DMABUF_RENDERER=1` 规避（webkit 官方开关，UI 不吃 GPU 无感知代价）；
> webkit 后续版本修好后可移除。症状复发时先查 `pacman -Q webkit2gtk-4.1`。

两端都是**一份库装多个领域**（领域在库内 `domain` 表分行）：桌面端只读应用数据目录下的
`state.db`；CLI 缺省也是 `runs/state.db`（`--db` 可另指）。想让桌面端看 CLI 的数据，
把文件拷进应用数据目录即可。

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
cargo run -p ariadne-cli --bin ariadne -- generate Python --live
```

### 断点续跑（`--resume`）

中断后重跑不重做已完成步——复用同名领域的最新状态：

```bash
cargo run -p ariadne-cli --bin ariadne -- generate Python --live --resume
```

语义：消歧阶段不重跑、已有研究计划不重规划、「检索执行」从**第一个未完成 step**
继续（`pending`/`running`；`completed`/`blocked` 不重做）；图谱已在库则跳过构建阶段。
新跑（不带 `--resume`）仍是一跑一新 domain 行，历史不覆盖。

### 迷你评测集（P5，联网实跑）

```bash
# 单 agent 基线（不挂子探测）→ 正式跑（fan-out）并对照基线差值：
cargo run -p ariadne-cli --bin ariadne -- eval --no_fanout --grade
cargo run -p ariadne-cli --bin ariadne -- eval --baseline runs/eval/eval-<时间戳>/report.json
```

评测集是数据：内置 `crates/ariadne-pipeline/eval/mini.toml`（~20 条真实 query +
自建留出题），`--set <路径>` 换集。每条 query 跑完整管线（产物在
`runs/eval/eval-<时间戳>/<题 id>/`），报告 `report.json` 含：墙钟 / token /
节点与分支 / 分章规格覆盖 / 计划步骤完成度 / **引用三态**（无 / 有 / 支持）/
来源抓取率；`--grade` 另起**独立上下文的 rubric 评分员**（六轴，每分必带证据）。

### 预算与熔断（P4）

三个上限：`--max-steps`（检索执行轮数，缺省 24）/ `--max-wall-secs`（缺省 2400）/
`--max-tokens`（缺省 3000000）；任一为 0 即该项不限。到顶**不失败**：检索执行留 15%
给合成阶段（reserve-then-degrade），未完成的 step 全部记 `blocked`（原因写明），
交付阶段输出「部分框架 + 未覆盖清单」。桌面端「研究线」视图用默认预算跑，
阶段进展经 `research://event` 实时投影。

## 手写图谱入库（`import`）

不接 LLM：图谱 JSON（形状同 `submit_graph` 提交的图谱，见 `graph/types.rs`）先过工具层结构校验，再走**同一条落库路径**；
校验不过整块拒收。手写基准走这条，例：

```bash
cargo run -p ariadne-cli --bin ariadne -- import Python \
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
    ├── verdict/       #   contract（词表 + 类型 + validate）/ store / tool（submit_verdict）
    ├── graph/         #   contract（批形状 + 批级门槛）/ store（跨批合并）/ tool
    │                  #   （submit_graph 分批提交 + finish_graph 收尾；结构校验在 pipeline）
    ├── evidence/      #   contract（URL 归一化 / 内容指纹 / 片段）/ store / tool（fetch_source
    │                  #   ——抓取即记账，落库时给 source 盖 content_hash / snippet）
    └── tests/         #   fixtures（假视图）+ tools_card + tools_verdict

crates/ariadne-pipeline/src/
├── agent/               # ★ 统一装配：assemble_agent / AgentSetup / AgentTools / Assembled::finish
│                        #   + view.rs（SnapshotView：DomainView 的领域侧实现）
│                        #   （装配前校验本线提示词段：core 在最前、段名段序不重复）
├── chat/                # 线②：state_digest（状态摘要）/ trunk（一轮编排 + sediment 落库件 +
│                        #   summary 轮摘要）/
│                        #   session（会话日志读写 + 失败轮续跑准备）/ branch（支线：开 / 折叠 / 会话树）/
│                        #   tree（会话树投影）/ learn（主线学习：按当前位置注入规格）/
│                        #   section（开始某节 / 下一节 / 原地重试本节）/ term_ask（术语追问措辞）/
│                        #   materials（本节材料：locator + 读取路径）/ converge（换节收束：叶→支→干）
├── check/               # 线③费曼检查：neighborhood（邻域清单，纯函数）/ materials（材料位置 +
│                        #   验收点 + 判定纪律）/ persist（缺→待补、错→信号、讲清了→生命周期）/
│                        #   log（check-<领域>.jsonl 事实源）
├── db/                  # 14 张表（11 业务 + 计划两表 + chapter_spec）：
│                        #   state（库句柄）/ schema（建库与补列）/ types / util /
│                        #   write{,_graph,_term,_path,_plan,_spec} /
│                        #   read{,_graph,_card,_domain} / edit{_node,_card,_term} /
│                        #   tree（深度/后代）/ order（阅读序上的兄弟重排）/ grade
├── graph/               # 图谱契约：types / parse / validate / order（教材前序，纯函数）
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
│                        #   report（收尾报告）/ llm + search（外部服务设置；
│                        #   指数退避用 cos-llm 的 RetryAdapter）/
│                        #   paths（课程目录 / 材料工作区解析）/ approval（命令审批类型）
├── prompts/             # 提示词段（是数据不是代码）：core（跨线纪律）/ gen（线①角色）/
│                        #   trunk（线②角色）/ learn（线②教学，主线注入）/ converge（收束提炼）/
│                        #   check（线③费曼检查角色）/
│                        #   + research/（线① 阶段段：clarify / plan / investigate /
│                        #     build / spec / deliver；一阶段一文件）
│                        #   + research/revise.md（课程修订角色段，独立步骤，不占阶段表）
└── prompts/             # 段常量 / 清单 / 显式段序（数据在 prompts/*.md）

crates/ariadne-cli/src/               # 交付面（终端）：`ariadne` 二进制（**只做参数适配，不含编排**）
├── main.rs             # 入口：声明模块树 + tokio main（编排都在 ariadne-pipeline）
├── args.rs             # clap 参数声明（全部子命令）
├── dispatch.rs         # 命令名 → 实现函数的分派（加子命令只改这里加一行）
├── generate.rs         # 线① 参数 → research::run；import_graph.rs 外部图谱入库
├── chat.rs / branch.rs # 线② 参数 → chat::trunk / 支线操作；inspect.rs 读侧渲染
├── check.rs / eval.rs           # 线③ / 评测参数适配

src-tauri/src/
├── app/                 # 组装与生命周期：setup / handle / state / tray / timer
├── shell/               # 窗口与桌面集成：window（manager/create/activate/…）/ lightweight
├── core/                # 可单测业务：learning_state（读）/ learning_edit（写）/
│                        #   learning_delete（课程级硬删除：库行 + 应用私有文件）/
│                        #   learning_chat（线②一轮）/ learning_branch（线②支线）/
│                        #   learning_section（线②主线学习：开始某节 / 下一节，长耗时）/
│                        #   learning_check（线③一轮）；不碰 Tauri
├── config/              # 持久化路径与配置：paths（state.db / 应用数据目录 /
│                        #   chat-<领域> 会话目录 / check-<领域>.jsonl 事实源路径）/ llm /
│                        #   settings（模型设置的 TOML 读写，保留注释与 [search] 表）
└── commands/            # IPC 薄适配：system / learning（读）/
                         #   learning_edit（写）/ learning_delete（课程级删除）/
                         #   learning_chat（线②，长耗时）/
                         #   learning_check（线③，长耗时）/
                         #   learning_branch（线②支线）/ learning_section（线②主线学习）/
                         #   research（线①；含课程修订 course_revision_plan /
                         #     course_revision_apply / course_restart）/ settings（模型设置读 / 写 / 连接测试）；
                         #   命令注册表在 mod.rs

src/                     # 前端：四层，见 AGENTS.md「前端」一节
├── main.ts              # 入口（挂载 + 样式顺序 + 挂载前先落外观，防首屏闪白）
├── App.vue              # 根组件：装配壳、可折叠侧栏、四个主视图与首次使用引导，不含业务
├── app/                 # 应用外壳与装配（单例框架）
│   ├── components/      #   AppSidebar（可折叠侧栏：导航 / 课程切换）/ SidebarFooter（资料 / 外观 / 设置 / 更多）/
│   │                    #   AppearanceMenu（外观）/ Drawer（可拖宽的覆盖式抽屉）/ Onboarding（首次使用）/
│   │                    #   ModelSetup（模型设置）/ CourseCreate（选课）/
│   │                    #   GenerationProgress（生成进度）/ SettingsModal（应用内设置）/
│   │                    #   CourseDeleteDialog（删除课程确认）/
│   │                    #   CourseRevisionDialog（调整课程：预览 + 应用）/
│   │                    #   CourseRestartDialog（重开课程确认）
│   ├── useLearningState.ts  # 装配入口：把各功能的状态接起来，UI 只认它
│   ├── lib/onboarding.ts    # 首次使用的纯逻辑：六阶段 → 三步骤、进度百分比
│   └── views.ts         # 主区视图清单（侧栏照着渲染）
├── features/            # 功能纵切：一个功能的东西都在一个目录里
│   ├── conversation/    #   线②：会话树 + 对话
│   │   ├── components/  #     ConversationCanvas（树 + 分栏）/ ThreadPane（正文与抬头）/
│   │   │                #     TurnCard / TreeToolbar / ChatComposer / ConvergeProgress
│   │   ├── composables/ #     useChatLine（一轮收发）/ useConversationCanvas（画布几何）
│   │   └── lib/         #     branch.ts（会话树纯函数）/ conversation-layout（竖向树干布局）
│   ├── graph/           #   知识地图画布
│   │   ├── components/  #     GraphCanvas / NodeCard / NodeActions / GraphToolbar / DependencyStrip
│   │   ├── composables/ #     useGraphCanvas / useNodeDrag / useDependencyFocus
│   │   └── lib/         #     graph-model / graph-lod / flow-shapes / reorder
│   ├── check/           #   线③费曼检查
│   │   ├── components/  #     CheckPanel（复述 + 可拖分栏）/ CheckReport（判定回显）
│   │   └── composables/ #     useFeynmanCheck
│   ├── research/        #   线① 生成：起跑 + 阶段进展事件流
│   │   ├── components/  #     ResearchPanel / ReferencePicker（文件 / 网址 / 长文本）
│   │   ├── composables/ #     useResearchRun
│   │   └── lib/         #     references.ts（前端资料形状与纯函数）
│   └── state/           #   11 表读侧（右侧「资料」抽屉的内容）
│       ├── components/  #     StateRail / TermList /
│       │                #     CardList / SourceList / PathEntryList / SignalList /
│       │                #     TrashPanel / OverviewStats
├── shared/              # 跨功能内核与共用件（**叶子，不许依赖上面任何一层**）
│   ├── types.ts         #   与 Rust Serialize 形状对齐的手写镜像
│   ├── api/learning.ts  #   IPC 传输（只包 invoke）/ api/settings.ts（模型设置）
│   ├── composables/     #   useCanvasViewport（画布适配）/ useSplitDrag（可拖分栏）
│   ├── lib/             #   mindmap（图谱的 XMind 式横向布局）/ fit / tree / split（分栏比例持久化）
│   ├── reading/         #   阅读管道：DocStream（一轮一块 + 虚拟化）/ markdown / terms
│   ├── styles/          #   tokens.css（字号 / 间距 / 圆角）/ palette.css（明暗 × 配色）/ theme.css（结构）
│   └── theme/           #   外观选择：palettes（选择与持久化）/ color（派生色）/ useAppearance（Naive 同步）
├── dev/bench/           # 承载量基准（设计 5.10 的 spike；**非业务，业务不许依赖它**）
└── vite-env.d.ts

> **分层靠一条可执行的检查兜底**：`node scripts/check-layers.mjs`（或 `pnpm check:layers`）。
> 规则写在文档里没人会在改 import 时逐条核对，所以这条检查直接读相对导入：
> shared 是叶子、功能之间不许互相引用、功能不许引 app、业务不许引 dev。
> 违规报错并给出该上移到 `shared/` 的提示。
>
> Rust 侧对称的一条：`node scripts/check-rust-layers.mjs`（或 `pnpm check:rust`）——
> crate 依赖方向、`graph/` 零 IO、`config/` 是叶子、500 行硬限。
> 还有一条管前后端契约镜像的：`node scripts/check-types-mirror.mjs`（或 `pnpm check:types`）——
> `src/shared/types.ts` 与 Rust `Serialize` 按名字配对，字段名与字段类型两级双向比对。
> `pnpm check` 三条一起跑，CI（`.github/workflows/ci.yml`）里也是同一套。

### 界面骨架（app shell）

控件用 **Naive UI**（`naive-ui`）。布局是**左侧可折叠导航栏 + 主区**，全部用 flex 分高，
**各栏独立滚动、整页不滚**（`body { overflow: hidden }`）。

侧栏（`app/components/AppSidebar.vue`）：
- 展开默认 **15rem**，可拖右边缘在 12–22rem 之间调宽（宽度记 `localStorage`）；收起 **3.25rem**（图标 + 悬停提示）；
- 窄窗（<1200px）默认收起；手动开合记 `localStorage`，之后不再跟随窗口；
- 顶部：品牌 + 开合按钮 + 课程切换；中部：学习 / 知识地图 / 讲回来 / 生成课程；
- 底部：资料（开右侧抽屉）/ 外观 / 设置 / 更多（重新读取、承载量基准）。
- 收起态用线性图标而不是单字：早先「话 / 图 / 树 / 讲」被实机证明猜不出来。

**为什么不是「顶栏 + 左右常驻栏」**（2026-10-07 首轮重排，2026-10-20 改为可折叠侧栏）：
那套三栏常驻的固定占用是 `2.6 + 19 + 24 = 45.6rem` = **733px**，1440 窗口下主区只剩 707px，
而画布要 ≥900px 才看得清——**画布永远是挤的**。现在的折中是：

1. 导航收进**可折叠侧栏**：展开时主区在 1440 下仍有约 1200px；窄窗自动收起后回到 ≈972px；
2. **右侧「资料」仍是覆盖式抽屉**（`app/components/Drawer.vue`），浮在主区之上而非挤压它；
3. 左侧知识树抽屉已删除——它与知识地图是同一份层级数据的两套呈现；检查视图有自己的
   概念选择，图谱靠搜索 + 底部依赖清单定位，不再需要第二棵树。

主区四个视图（清单在 `src/app/views.ts`，侧栏照着渲染，加视图不用改两处 switch）：

| 视图 | 装什么 | 为什么值得独占主区 |
|---|---|---|
| 学习（会话） | **会话树 + 选中分支的对话**（左树右文，可拖分隔条） | 结构与内容是同一件事的两面；原先拆成「对话」「会话树」两个视图，用户要来回切才能把「这条支线在讲什么」和「它在树的哪儿」对上 |
| 知识地图（图谱） | 思维导图画布（XMind 式卡片） | 树是默认呈现；**依赖边只画焦点那一个概念的**（`useDependencyFocus`），其余卡片压暗。跨分支的依赖边全画必然横穿整张图，实测 77 条线糊成一片，所以「全画」不作为画布选项——想看全景去底部「依赖清单」文字表 |
| 讲回来（费曼检查） | 复述输入 + 判定回显 | 「你讲、它挑缺的」需要一块安静的输入区；概念由面板自己的下拉选择 |
| 生成课程（研究线） | 起跑 + 六阶段进展 + note 流；输入是**学习需求提示词**（课程名由 agent 结合资料推断）；**可选参考资料**（文件 / 网址 / 粘贴长文本）先解析再生成 | 生成课程的低频配置，不该和日常学习抢同一层；首次使用走 `Onboarding`，六阶段只进「详情」 |

**会话视图的两个要点**（2026-10-07 合并）：

1. **卡片带对话内容**：每张会话卡片显示轮数、最近一句、全局轮次区间（`#12–18`），
   以及它是否在「根 → 当前分支」这条路径上。原先卡片只说「有条支线叫这名字、折没折过」，
   点进去才知道谈了什么。
2. **在树里直接聊**：选中节点即切换「下一轮说在哪儿」，右下输入框发到该分支；
   右侧那段对话由 `useConversationCanvas` 按 `ChatMessage.branch` 过滤得到。
   折叠 / 新开支线的表单仍在树顶（折叠要写摘要，是表单，塞不进卡片）。

右侧「资料」抽屉：竖排分类：概览 / 术语 / 卡片 / 待补 / 来源 / 信号 / 回收站
（互斥，一次只看一类；竖排是为了不让七个标签挤爆抽屉）。抽屉缺省 **30rem**，
可拖左边缘在 20–46rem 之间调宽（宽度记 `localStorage`）。它只盖主区，侧栏始终可见、可点。

**信息归属原则：每类信息只有一个「家」。** 知识树抽屉与知识地图重复，已删除；
「概览」只在右抽屉第一个标签页。主区正文里的**术语 chip 保留**（那是阅读入口：
点一下没问过就直接问、问过就打开它的卡），但不再在别处重复列同一份清单。

**首次使用（2026-10-20）**：空库不再是错误——`learning_state::open` 自动建库，
`domains` 为空时 `App` 渲染 `Onboarding`（不再显示 CLI 提示，也不让错误挡住研究线）。三步：
连接模型（`ModelSetup`，写 `ariadne.local.toml`，key 只存本地，可测试连接）→ 想学什么
（`CourseCreate`）→ 生成（`GenerationProgress` 只显示「找资料 / 搭结构 / 准备第一节」，
六阶段在「详情」）。生成结束必须 `reload(domain)` 而不是 `refresh()`：新领域要重新取列表并
显式选中；随后 `maybeAutoOpen` 按 `path_state.current_node_id` 开讲第一节。
侧栏「设置」打开 `SettingsModal`，复用同一表单。工作区没有课程时不渲染侧栏，
`Onboarding` 占满窗口；生成完 `reload(domain)` 后侧栏才出现。示例课是次要入口，排在主流程之后。

四条约定：

1. **叶子组件是纯内容**——不写 `<section class="panel"><h2>`，标题由所在容器（抽屉标题栏或
   `NTabs` 标签）提供。早先 11 个面板各写一套外壳，正是「整页挤成一条长条」的成因之一。
2. **字号 / 间距 / 圆角一律取 `src/shared/styles/tokens.css` 的刻度**，不要在组件里写
   `font-size: 0.86rem` 这类零散数值。此前全仓 50 多处各写各的字号，正是
   「卡片、标签、按钮看起来一样重」的成因。颜色在 `palette.css`，层级底色四档
   （`--bg` / `--bg-soft` / `--bg-raised` / `--bg-hover`）。
3. **浮层要能一键退出**：抽屉支持点遮罩、点关闭按钮、按 `Esc` 三条路。
4. **颜色只有一个来源**：`src/shared/styles/palette.css` 按「明暗 × 配色」发布语义变量
   （`--accent` / `--ok` / `--info` / `--warning` / `--error` 等），`<html data-mode data-palette>`
   切换；应用内可选暖纸 / 靛蓝 / 石墨，明暗可选跟随系统 / 浅色 / 深色，选择存 `localStorage`。
   `shared/theme/useAppearance.ts` 在属性落下去后用 `getComputedStyle` 读回颜色，再通过
   `themeOverrides` 覆盖给 Naive 控件——**不要**在 TS 里另存一份色值，也不要把 `--line` 之类别名到
   `var(--n-*)`：Naive **不会**把 common 变量发布到全局，只在**自己的组件**上挂用到的子集
   （`.n-tag` 上的 `--n-color` 是 tag 自己的底色，不是 common）。


> 渲染架构（设计 5.10）的承载量数字与测量方法见 [performance.md](performance.md)——
> 侧栏「更多」菜单里的「承载量基准」就是那套基准，结果渲染成文本行（UIA 可读）。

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
| 术语治理（等级 / 解释 / 前置） | `crates/ariadne-pipeline/src/chat/tools/term.rs` + `db/edit_term.rs` + `src/shared/reading/terms.ts` |
| 支线（会话树 / 开 / 折叠） | `crates/ariadne-pipeline/src/chat/branch.rs` |
| 正文排版（markdown / chip / 虚拟化） | `src/shared/reading/{markdown,terms}.ts` + `src/shared/reading/DocStream.vue` |
| 画布 LOD 与视口裁剪 | `src/features/graph/lib/graph-lod.ts`（只认 node/edge model，换渲染后端不用改） |
| 图谱画布（布局 / 卡片 / 依赖叠加层） | `src/shared/lib/mindmap.ts`（布局）+ `src/features/graph/lib/{graph-model,flow-shapes}.ts` + `src/features/graph/components/` + `src/features/graph/composables/{useGraphCanvas,useDependencyFocus}.ts` |
| 呈现树顺序与手排（教学顺序 / ↑↓ / 拖拽） | `crates/ariadne-pipeline/src/db/read_graph.rs` 的 `list_nodes` + `db/{tree,edit_node}.rs`（`move_sibling` / `move_sibling_before`）；前端落点在 `src/features/graph/lib/reorder.ts`；见 framework.md 的「呈现树的顺序」 |
| 主区视图切换 | `src/app/views.ts` + `src/app/components/AppSidebar.vue` |
| 会话视图（树 + 对话合并） | `src/features/conversation/components/{ConversationCanvas,ThreadPane}.vue` + `composables/useConversationCanvas.ts` + `lib/{branch,conversation-layout}.ts`（竖向树干：主干往下长、支线**左右岔**；行号 = 链内序号，不用全局轮号。主干是泳道小标签**不是卡片**、「下一节」在树工具条与主干底部各有一个入口，与图谱的横向布局刻意不同。右栏常驻「领域 › 当前章节 › 主干/支线」抬头；默认分栏 58:42，可拖并记住） |
| 应用外壳（可折叠侧栏 / 抽屉 / 外观） | `src/App.vue` + `src/app/components/{AppSidebar,AppearanceMenu,Drawer}.vue` |
| 设计刻度与配色 | `src/shared/styles/{tokens,palette,theme}.css` + `src/shared/theme/{palettes,color,useAppearance}.ts` |
| 承载量基准（spike） | `src/dev/bench/{bench,fixtures}.ts` + `src/dev/bench/{BenchPanel,CanvasBench}.vue` |
| 桌面端读侧命令 | `src-tauri/src/commands/learning.rs` |
| 桌面端写侧命令 | `src-tauri/src/commands/learning_edit.rs` |
| 课程级删除（库行 + 应用私有文件） | `crates/ariadne-pipeline/src/db/delete_domain.rs` + `src-tauri/src/core/learning_delete.rs` + `src-tauri/src/commands/learning_delete.rs` + `src/app/components/CourseDeleteDialog.vue`；见 ADR-0017 |
| 线②命令与配置 | `src-tauri/src/commands/learning_chat.rs`、`src-tauri/src/commands/learning_branch.rs`、`src-tauri/src/commands/learning_section.rs`、`src-tauri/src/config/llm.rs` |
| 线③费曼检查（邻域 / 落库 / 事实源） | `crates/ariadne-pipeline/src/check/{neighborhood,persist,log}.rs` + `prompts/check.md` |
| 线③判定契约与工具（词表 / validate / submit_verdict） | `crates/ariadne-agent/src/domain/verdict/` |
| 线③桌面端（讲回来 + 判定回显） | `src-tauri/src/commands/learning_check.rs` + `src/features/check/composables/useFeynmanCheck.ts` + `src/features/check/components/{CheckPanel,CheckReport}.vue` |
| 三条线各自的画像（段 + 工具面） | `crates/ariadne-pipeline/src/assemble/setup.rs`（`AgentSetup` + `AgentTools`） |
| 桌面端读侧逻辑 | `src-tauri/src/core/learning_state.rs` |
| 会话目录 / 检查事实源解析（与库同目录） | `src-tauri/src/config/paths.rs` |
| 窗口 / 托盘 / 轻量模式 | `src-tauri/src/shell/`、`src-tauri/src/app/` |
| 前端取数 / 渲染 | `src/composables/`、`src/components/` |
| 界面骨架（可折叠侧栏 / 主区视图） | `src/App.vue`、`src/app/components/` |

改完跑一遍：

```powershell
cargo test -p ariadne-agent -p ariadne-pipeline -p ariadne-cli           # 改了哪些 crate 就点哪些（按改动面）
cargo test --workspace                                                   # 全量：阶段验收 / 合并前（当前 215 passed）
node_modules\.bin\vue-tsc.CMD --noEmit                                   # 前端类型检查
node_modules\.bin\vite.CMD build                                         # 前端构建
cargo run -p ariadne-cli --bin ariadne -- generate Python           # 管线骨架，验连通
cargo run -p ariadne-cli --bin ariadne -- generate Python --live    # 真跑，验输出
cargo tauri dev                                                          # 桌面端冒烟
```

> 起桌面端用 **`cargo tauri dev`**，不要用 `pnpm tauri dev`（本机 PATH 上 pnpm shim 抢名，
> `pnpm <script>` 会静默退出 1）。抓界面不开前台的办法见
> [`scripts/cdp.mjs`](../scripts/cdp.mjs)，逐步说明在 [handoff.md](handoff.md) §3.1。
> **换机器开发**先看 [handoff.md](handoff.md)（依赖仓库位置、进不了库的文件、已知坑）。

## 运行档案

`runs/` 是运行产物目录（未纳入版本控制）：

- `session-<领域>.jsonl` — 生成线会话事件流（事实源）
- `state.db` — SQLite 学习状态库（投影；一个库装多个领域）
- `*.log` / `run-*.jsonl` — 单次跑的日志与事件

- `chat-<领域>/session.jsonl` — 交流线事实源（主干 + 所有支线一份，靠事件上的
  `branch` 标记区分）
- `check-<领域>.jsonl` — 费曼检查事实源（一次检查一行，append-only）

> 两份事实源都按**库所在目录 + 课程稳定键的 slug**定位（`config::paths::{chat_session_dir,
> check_log_path}`）；老库的原始目录名仍在时回退使用。
> 应用只有一份库（应用数据目录的 `state.db`），**不做多库**
> （2026-10-09 定调）；开发期想跑干净的一轮就把 `runs/chat-<课程键>/` 挪走。

## 已知边界

见 [framework.md](framework.md) 末尾「边界与下一步」。已修：卡片依据等级按来源回填、
术语级出处落地、`path_entry` 运行期写入通道、落卡拒收留痕、卡片编辑与节点轻编辑、
线②主干（状态摘要 + 工具面 + CLI + 桌面端面板）、线②**支线**（树状会话：岔路物理隔离 +
折叠摘要回流 + 嵌套，桌面端会话树面板）、线②**术语治理**（设计 5.7：认识等级随聊更新 +
一句话解释入库 + 未接触前置显式化 + 桌面端内联 chip，点 chip 即开支线追问）。

线③**费曼检查闭环**也已落地（邻域清单 + `submit_verdict` 门槛 + 缺→待补 / 错→信号 /
讲清了→`已检查` + `check-<领域>.jsonl` 事实源 + CLI `check` + 桌面端「费曼检查」视图）。

仍挂账：检查历史的读侧（事实源目前只能直接看 JSONL）、图谱全景图与会话树 mini-map、
回填后自动重跑生成线复验（目前是手动带参数重跑）。

## 已知迁移

`term.definition` 是 schema 定稿之后加的列。`CREATE TABLE IF NOT EXISTS` **不会**给已存在的
表加列，所以 `StateDb::open` 里有一道补列迁移（`db/mod.rs::ADDED_COLUMNS`）——
加列时把 (表, 列, ALTER DDL) 登记进那个常量即可，新库由 DDL 直接带上。
