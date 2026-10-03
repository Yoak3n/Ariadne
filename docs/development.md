# 开发指引

代码组织约定见仓库根 [AGENTS.md](../AGENTS.md)——**改代码前先读**。

## 环境要求

- Rust 工具链（stable，edition 2021）
- Node.js ≥ 18 + pnpm
- Tauri CLI（已在 devDependencies 里）

## 快速开始

```bash
# 只跑管线（不需要前端）：骨架模式，不调 LLM
cargo run -p ariadne-pipeline --bin ariadne -- generate Python

# 真跑：接真实 LLM
cargo run -p ariadne-pipeline --bin ariadne -- generate Python --live

# 查学习状态库（CLI 读侧）
cargo run -p ariadne-pipeline --bin ariadne -- inspect --db runs/state-Python.db

# 主干对话跑一轮（线②；上下文由状态库现取）
cargo run -p ariadne-pipeline --bin ariadne -- chat Python --say "装饰器到底是什么？" --db runs/state-Python.db

# 支线（线②，设计 5.9）：看会话树 / 开一条 / 在里面问 / 折叠回去
cargo run -p ariadne-pipeline --bin ariadne -- branch Python --dir runs/chat-Python
cargo run -p ariadne-pipeline --bin ariadne -- branch Python --dir runs/chat-Python --open "装饰器"
cargo run -p ariadne-pipeline --bin ariadne -- chat Python --say "装饰器的 @ 什么时候执行？" --branch br_1 --db runs/state-Python.db
cargo run -p ariadne-pipeline --bin ariadne -- branch Python --dir runs/chat-Python --close br_1 --summary "定义期执行：@deco 等价于 f = deco(f)"

# 校准三参数回填（生成后也能改；只覆盖给了值的项）
cargo run -p ariadne-pipeline --bin ariadne -- calibrate Python --purpose "上手写项目" --budget "每天 2 小时 × 6 周" --db runs/state-Python.db

# 费曼检查（线③）：你讲回来，对着 DAG 挑缺的
cargo run -p ariadne-pipeline --bin ariadne -- check Python --node 语言核心 --say "语言核心就是 Python 的语法，多练就行" --db runs/state-Python.db
cargo run -p ariadne-pipeline --bin ariadne -- check Python --node 函数 --file my-notes.txt --db runs/state-Python.db

# 桌面端（前端 + 后端）
pnpm install
pnpm tauri dev
```

> 启动 Tauri 一律走 `pnpm tauri dev`，不要裸跑 `target/debug/ariadne.exe`——
> 后者没有 Vite dev server，前端资源是打包时的快照。

桌面端首屏默认读**应用数据目录**下的 `state.db`；开发期用顶栏的**库路径输入**指向
`runs/state-Python.db` 即可看到 CLI 跑出来的那份数据（两者读的是同一个库）。

## LLM 配置

API key **不走环境变量**：只从 CLI 参数 `--llm-api-key` 或本地配置文件
`ariadne.local.toml`（gitignore）解析。

```toml
# ariadne.local.toml
api_key = "…"
base_url = "https://ark.cn-beijing.volces.com/api/plan/v3"   # 可省略
model = "deepseek-v4.1-flash"                                 # 可省略
```

优先级：CLI 参数 > 配置文件 > 缺省值；`api_key` 没有缺省，缺了直接报错。

## 库路径的粘性

顶栏「库路径」不是每次都要重敲：载入成功会把它记进**应用设置**
`{应用数据目录}/settings.json`（Linux `~/.local/share/ariadne/settings.json`）：

```json
{ "db_path": "/…/runs/state-Python.db" }
```

- 读：启动时 `learning_saved_db_path` 取回 → 作为库覆盖值注入（在首次取数**之前**）。
- 写：`learning_save_db_path`（顶栏载入时调用）；传空白 = 清掉，回到默认库。
- 文件坏了 / 缺字段一律回缺省，不报错（设置丢了不该让应用起不来）。
- 缺省库仍是 `{应用数据目录}/state.db`，配置步骤见 `src-tauri/src/config/settings.rs`。

## 校准三参数

```bash
cargo run -p ariadne-pipeline --bin ariadne -- generate Python --live \
  --purpose "上手写项目" --level "有相邻语言经验" --budget "每天 2 小时 × 6 周"
```

不传就落代填假设，并在 `domain.calibration_json` 里标注 `"来源":"代填假设（待回填）"`。

## 手写图谱入库（`import`）

不接 LLM：图谱 JSON（形状同 build 阶段的 ```json 块）先过工具层结构校验，再走**同一条落库路径**；
校验不过整块拒收。手写基准走这条，例：

```bash
cargo run -p ariadne-pipeline --bin ariadne -- import Python \
  --graph fixtures/golden/python.graph.json --db runs/state-Python.db
```

`fixtures/golden/python.md` 是同一份骨架的人读版（mermaid），改动要两份同步。

## 目录结构

```
crates/ariadne-pipeline/src/
├── bin/ariadne.rs       # CLI 入口（薄壳，只调 cli::run）
├── chat/                # 线②：state_digest（状态摘要）/ tools（一工具一文件：
│                        #   view_tree / pending / term）/ trunk（一轮编排）/
│                        #   session（会话日志读写）/ branch（支线：开 / 折叠 / 会话树）
├── check/               # 线③费曼检查：neighborhood（邻域清单，纯函数）/ verdict（判定契约
│                        #   + 工具层门槛）/ tool（submit_verdict）/ persist（缺→待补、
│                        #   错→信号、讲清了→生命周期）/ log（check-<领域>.jsonl 事实源）
├── cli/                 # 调试台：task（阶段消息）/ generate / import_graph（外部图谱入库）/
│                        #   chat / check（费曼检查）/ calibrate（校准回填）/
│                        #   branch / report / inspect
├── db/                  # 11 张表：types / util / write{,_graph,_term,_path} /
│                        #   read{,_graph,_card,_domain} / edit{_node,_card,_term} /
│                        #   tree（深度/后代）/ order（阅读序上的兄弟重排）/ grade
├── graph/               # 图谱契约：types / parse / validate
├── prompts/             # 提示词段（是数据不是代码）：core（跨线纪律）/ gen（线①角色）/
│                        #   trunk（线②角色）/ check（线③费曼检查角色）/ s1–s5（生成线阶段）
└── calibration.rs  llm.rs  pipeline.rs  prompts.rs  store.rs  tools.rs

src-tauri/src/
├── app/                 # 组装与生命周期：setup / handle / state / tray / timer
├── shell/               # 窗口与桌面集成：window（manager/create/activate/…）/ lightweight
├── core/                # 可单测业务：learning_state（读）/ learning_edit（写）/
│                        #   learning_chat（线②一轮）/ learning_branch（线②支线）/
│                        #   learning_check（线③一轮）/ learning_calibration（校准读 + 回填）；
│                        #   不碰 Tauri
├── config/              # 持久化路径与配置：paths（含 chat-<领域> 会话目录、
│                        #   check-<领域>.jsonl 事实源路径）/ llm /
│                        #   settings（应用设置 settings.json：上次打开的库路径）
└── commands/            # IPC 薄适配：system / learning（读）/ learning_edit（写）/
                         #   learning_chat（线②，长耗时）/ learning_check（线③，长耗时）/
                         #   learning_calibration（校准读 / 回填）/ learning_branch（线②支线）；
                         #   命令注册表在 mod.rs

src/                     # 前端
├── types.ts             # 与 Rust Serialize 形状对齐的手写镜像
├── api/learning.ts      # IPC 传输（只包 invoke）
├── styles/theme.css     # 全局语义色（浅/深两套**字面值**，见下方「配色」那条约定）
├── composables/         # 状态与生命周期（useLearningState 装配 + useChatLine 线②
├── composables/useCalibration.ts  # 校准三参数：读当前值 + 回填（只发改过的项）
├── composables/useFeynmanCheck.ts  # 线③一次检查的状态（提交 / 禁重复 / 结束刷快照）
├── composables/useGraphCanvas.ts  # 图谱画布的几何与视口（布局 / LOD / 裁剪 / 适应窗口 / 定位）
├── composables/useNodeDrag.ts  # 画布卡片拖拽排序（临时状态 + 事件适配，落点在 lib/reorder）
├── composables/useDependencyFocus.ts  # 依赖叠加层的焦点（悬停/钉住、该亮的集合、底栏清单）
├── lib/tree.ts          # 纯函数：知识图谱节点树（平铺 → 树、生命周期推进、挪位候选）
├── lib/reorder.ts       # 纯函数：同级拖拽的落点判定（beforeId / 是否可落）
├── lib/branch.ts        # 纯函数：会话分支树（展平 / 查找 / 计数 / 画布模型）
├── lib/mindmap.ts       # 纯函数：思维导图整齐布局（tidy tree）+ 折叠 / 关键字过滤
├── lib/graph-model.ts   # 纯函数：节点 + 依赖边 → 画布模型（呈现树骨架 + 叠加层分开）
├── lib/flow-shapes.ts   # 纯函数：画布模型 → Vue Flow 的边（骨架实线 / 依赖橙色虚线）
├── lib/terms.ts         # 纯函数：正文按已知术语切片段（chip 匹配）+ hover 文案
├── lib/markdown.ts      # markdown 渲染 + 术语 chip 的 inline 装饰（渲染后处理 HTML）
├── lib/graph-lod.ts     # 纯函数：画布的 LOD 档位 + 视口裁剪（只认 node/edge model）
├── lib/views.ts         # 主区视图清单（对话 / 知识图谱 / 会话树 / 费曼检查）——一处声明，导航条照着渲染
├── lib/bench.ts         # 承载量基准的测量骨架（rAF 帧时长统计）
├── lib/fixtures.ts      # 承载量基准的合成负载（2000 块 / 2000 节点，固定种子）
├── components/shell/    # 应用外壳：Ribbon（导航条）/ AppHeader（顶栏）/ NavRail（左栏）/ StateRail（右栏）
├── components/NodeActions.vue  # 节点的悬停工具栏（我懂了/+待补/↑↓/改名/挪位/撤下），
│                        #   节点树与画布卡片共用；**悬停显形那条规则必须是非 scoped 的
│                        #   独立 <style> 块 + 直接子代选择器**（见文件内注释，踩过两次）
├── components/canvas/   # 画布：GraphCanvas（知识图谱）/ BranchCanvas（会话树）/
│                        #       GraphToolbar、NodeCard、BranchCard、DependencyStrip
└── components/          # 叶子组件（**纯内容**，卡片外壳由所在栏提供）：
                         #   NodeTree / TreeNodeItem / NodeActions / BranchPanel / ChatPanel / CheckPanel /
                         #   CalibrationPanel（校准回填表单）/
                         #   DocStream（方案 A 正文流 + 虚拟化）/ TermList / CardList /
                         #   SourceList / SignalList / PathEntryList / TrashPanel /
                         #   OverviewStats / BenchPanel / CanvasBench
```

### 界面骨架（app shell）

控件用 **Naive UI**（`naive-ui`）。布局按笔记类软件（Obsidian）的手感排：
最左一条**导航条**（换主视图 / 开关侧栏）+ 左右两个**可收起侧栏** + 中间主视图；
全部用 flex 分高，**各栏独立滚动、整页不滚**（`body { overflow: hidden }`）。

主区三个视图（清单在 `src/lib/views.ts`，导航条照着渲染，加视图不用改两处 switch）：

| 视图 | 装什么 | 为什么值得独占主区 |
|---|---|---|
| 对话 | 每轮正文流（方案 A：一轮一块 + 虚拟化） | 教学内容的**本体**，给它最宽的位置与全部高度 |
| 知识图谱 | 思维导图画布（XMind 式卡片） | 树是默认呈现；**依赖边只画焦点那一个概念的**（`useDependencyFocus`），其余卡片压暗。跨分支的依赖边全画必然横穿整张图，实测 77 条线糊成一片，所以「全画」不作为画布选项——想看全景去底部「依赖清单」文字表 |
| 会话树 | 支线画布 + 开 / 折叠表单 | 「谁挂在谁下面、在第几轮分岔」是支线机制的全部意义，列表表达不了 |

两侧栏：左 = 知识树 + 概览（定位信息，常驻）；右 = 术语 / 卡片 / 来源 / 待补 / 信号 / 回收站
（六类互斥，一次只看一类；堆起来只会把栏拉成一条长滚动条）。

两条约定：

1. **叶子组件是纯内容**——不写 `<section class="panel"><h2>`，标题由所在栏（NCard 或
   NTabs 的标签）提供。早先 11 个面板各写一套外壳，正是「整页挤成一条长条」的成因之一。
2. **配色自带字面值**（`src/styles/theme.css`），浅 / 深两套、跟随 `prefers-color-scheme`。
   **不要**再把 `--line` 之类别名到 `var(--n-*)`——Naive **不会**把 common 变量发布到全局：
   它只在**自己的组件**上挂该组件用到的子集（`.n-tag` 上确实有 `--n-color`，但那是 tag
   自己的底色 `#eee`）。而 `--n-border-color` / `--n-text-color-3` / `--n-primary-color` /
   `--n-color-embedded` 在文档里**根本没有定义**，别名会静默解析成空，`border` / `background`
   退化成 transparent——画布卡片"看不见边框"、暗色下文字没颜色，都是这一个原因。


> 渲染架构（设计 5.10）的承载量数字与测量方法见 [performance.md](performance.md)——
> 顶栏「承载量基准」按钮就是那套基准，结果渲染成文本行（UIA 可读）。

## 日常开发入口

| 要改什么 | 去哪 |
|---|---|
| 提示词措辞 / 阶段纪律 | `crates/ariadne-pipeline/prompts/*.md` |
| 阶段的用户消息与 JSON 契约 | `crates/ariadne-pipeline/src/cli/task.rs` |
| 结构硬标准（校验规则） | `crates/ariadne-pipeline/src/graph/validate.rs` |
| 落卡门槛 | `crates/ariadne-pipeline/src/tools.rs` |
| 表结构与落库 | `docs/db-schema.sql` + `crates/ariadne-pipeline/src/db/` |
| 提示词段编排 | `crates/ariadne-pipeline/src/prompts.rs` |
| 主干上下文（喂给模型什么） | `crates/ariadne-pipeline/src/chat/state_digest.rs` |
| 主干工具面 / 一轮编排 | `crates/ariadne-pipeline/src/chat/{tools,trunk}/` |
| 术语治理（等级 / 解释 / 前置） | `crates/ariadne-pipeline/src/chat/tools/term.rs` + `db/edit_term.rs` + `src/lib/terms.ts` |
| 支线（会话树 / 开 / 折叠） | `crates/ariadne-pipeline/src/chat/branch.rs` |
| 正文排版（markdown / chip / 虚拟化） | `src/lib/{markdown,terms}.ts` + `src/components/DocStream.vue` |
| 画布 LOD 与视口裁剪 | `src/lib/graph-lod.ts`（只认 node/edge model，换渲染后端不用改） |
| 图谱画布（布局 / 卡片 / 依赖叠加层） | `src/lib/{mindmap,graph-model,flow-shapes}.ts` + `src/components/canvas/` + `src/composables/{useGraphCanvas,useDependencyFocus}.ts` |
| 呈现树顺序与手排（教学顺序 / ↑↓ / 拖拽） | `crates/ariadne-pipeline/src/db/read_graph.rs` 的 `list_nodes` + `db/{tree,edit_node}.rs`（`move_sibling` / `move_sibling_before`）；前端落点在 `src/lib/reorder.ts`；见 framework.md 的「呈现树的顺序」 |
| 主区视图切换 | `src/lib/views.ts` + `src/App.vue` |
| 承载量基准（spike） | `src/lib/{bench,fixtures}.ts` + `src/components/{BenchPanel,CanvasBench}.vue` |
| 桌面端读侧命令 | `src-tauri/src/commands/learning.rs` |
| 桌面端写侧命令 | `src-tauri/src/commands/learning_edit.rs` |
| 线②命令与配置 | `src-tauri/src/commands/learning_chat.rs`、`src-tauri/src/commands/learning_branch.rs`、`src-tauri/src/config/llm.rs` |
| 校准三参数（读 / 回填 / 来源标注） | `crates/ariadne-pipeline/src/calibration.rs` + `db/write.rs::update_calibration` + `src-tauri/src/{core,commands}/learning_calibration.rs` + `src/components/CalibrationPanel.vue` |
| 线③费曼检查（邻域 / 判定门槛 / 落库 / 事实源） | `crates/ariadne-pipeline/src/check/{neighborhood,verdict,tool,persist,log}.rs` + `prompts/check.md` |
| 线③桌面端（讲回来 + 判定回显） | `src-tauri/src/commands/learning_check.rs` + `src/composables/useFeynmanCheck.ts` + `src/components/CheckPanel.vue` |
| 桌面端读侧逻辑 | `src-tauri/src/core/learning_state.rs` |
| 库路径 / 会话目录 / 检查事实源解析 | `src-tauri/src/config/paths.rs` |
| 窗口 / 托盘 / 轻量模式 | `src-tauri/src/shell/`、`src-tauri/src/app/` |
| 前端取数 / 渲染 | `src/composables/`、`src/components/` |
| 界面骨架（导航条 / 可收起侧栏 / 主区视图） | `src/App.vue`、`src/components/shell/` |

改完跑一遍：

```powershell
cargo test --workspace                                                   # Rust 全绿（当前 113 passed）
node_modules\.bin\vue-tsc.CMD --noEmit                                   # 前端类型检查
node_modules\.bin\vite.CMD build                                         # 前端构建
cargo run -p ariadne-pipeline --bin ariadne -- generate Python           # 管线骨架，验连通
cargo run -p ariadne-pipeline --bin ariadne -- generate Python --live    # 真跑，验输出
cargo tauri dev                                                          # 桌面端冒烟
```

> 起桌面端用 **`cargo tauri dev`**，不要用 `pnpm tauri dev`（本机 PATH 上 pnpm shim 抢名，
> `pnpm <script>` 会静默退出 1）。抓界面不开前台的办法见
> [`scripts/cdp.mjs`](../scripts/cdp.mjs)，逐步说明在 [handoff.md](handoff.md) §3.1。
> **换机器开发**先看 [handoff.md](handoff.md)（依赖仓库位置、进不了库的文件、已知坑）。

## 运行档案

`runs/` 是运行产物目录（未纳入版本控制）：

- `session-<领域>.jsonl` — 生成线会话事件流（事实源）
- `chat-<领域>/session.jsonl` — 交流线会话事件流（事实源：主干 + 所有支线都在这一份里，
  靠事件上的 `branch` 标记区分）
- `state-<领域>.db` — SQLite 学习状态库（投影）
- `*.log` / `run-*.jsonl` — 单次跑的日志与事件

- `chat-<领域>/session.jsonl` — 交流线事实源（主干 + 所有支线一份）
- `check-<领域>.jsonl` — 费曼检查事实源（一次检查一行，append-only）

> 会话目录与检查事实源都按**库所在目录 + 领域名**定位（`config::paths::
> {chat_session_dir,check_log_path}`）：同一目录下多个 `state-<领域>*.db` 会共用一份
> 会话日志。生产只有一份库，开发期想跑干净的一轮就把 `runs/chat-<领域>/` 挪走。

## 已知边界

见 [framework.md](framework.md) 末尾「边界与下一步」。已修：卡片依据等级按来源回填、
术语级出处落地、`path_entry` 运行期写入通道、落卡拒收留痕、卡片编辑与节点轻编辑、
线②主干（状态摘要 + 工具面 + CLI + 桌面端面板）、线②**支线**（树状会话：岔路物理隔离 +
折叠摘要回流 + 嵌套，桌面端会话树面板）、线②**术语治理**（设计 5.7：认识等级随聊更新 +
一句话解释入库 + 未接触前置显式化 + 桌面端内联 chip，点 chip 即开支线追问）。

线③**费曼检查闭环**也已落地（邻域清单 + `submit_verdict` 门槛 + 缺→待补 / 错→信号 /
讲清了→`已检查` + `check-<领域>.jsonl` 事实源 + CLI `check` + 桌面端「费曼检查」视图）。

**校准三参数回填**也已落地：`calibrate`（CLI）与左栏「学习状态概览」里的回填表单，
只覆盖给了值的项，`来源` / `仍为代填的字段` 逐项标在 `domain.calibration_json` 里。

仍挂账：检查历史的读侧（事实源目前只能直接看 JSONL）、图谱全景图与会话树 mini-map、
回填后自动重跑生成线复验（目前是手动带参数重跑）。

## 已知迁移

`term.definition` 是 schema 定稿之后加的列。`CREATE TABLE IF NOT EXISTS` **不会**给已存在的
表加列，所以 `StateDb::open` 里有一道补列迁移（`db/mod.rs::ADDED_COLUMNS`）——
加列时把 (表, 列, ALTER DDL) 登记进那个常量即可，新库由 DDL 直接带上。
