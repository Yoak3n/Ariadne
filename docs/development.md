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

## 校准三参数

```bash
cargo run -p ariadne-pipeline --bin ariadne -- generate Python --live \
  --purpose "上手写项目" --level "有相邻语言经验" --budget "每天 2 小时 × 6 周"
```

不传就落代填假设，并在 `domain.calibration_json` 里标注 `"来源":"代填假设（待回填）"`。

## 目录结构

```
crates/ariadne-pipeline/src/
├── bin/ariadne.rs       # CLI 入口（薄壳，只调 cli::run）
├── chat/                # 线②：state_digest（状态摘要）/ tools（一工具一文件：
│                        #   view_tree / pending / term）/ trunk（一轮编排）/
│                        #   session（会话日志读写）/ branch（支线：开 / 折叠 / 会话树）
├── cli/                 # 调试台：task（阶段消息）/ generate / chat / branch / report / inspect
├── db/                  # 11 张表：types / util / write{,_graph,_term,_path} /
│                        #   read{,_graph,_card,_domain} / edit{_node,_card,_term} / tree / grade
├── graph/               # 图谱契约：types / parse / validate
├── prompts/             # 提示词段（是数据不是代码）：core（跨线纪律）/ gen（线①角色）/
│                        #   trunk（线②角色）/ s1–s5（生成线阶段）
└── calibration.rs  llm.rs  pipeline.rs  prompts.rs  store.rs  tools.rs

src-tauri/src/
├── app/                 # 组装与生命周期：setup / handle / state / tray / timer
├── shell/               # 窗口与桌面集成：window（manager/create/activate/…）/ lightweight
├── core/                # 可单测业务：learning_state（读）/ learning_edit（写）/
│                        #   learning_chat（线②一轮）/ learning_branch（线②支线）；不碰 Tauri
├── config/              # 持久化路径与 LLM 配置：paths（含 chat-<领域> 会话目录）/ llm
└── commands/            # IPC 薄适配：system / learning（读）/ learning_edit（写）/
                         #   learning_chat（线②，长耗时）/ learning_branch（线②支线）；
                         #   命令注册表在 mod.rs

src/                     # 前端
├── types.ts             # 与 Rust Serialize 形状对齐的手写镜像
├── api/learning.ts      # IPC 传输（只包 invoke）
├── composables/         # 状态与生命周期（useLearningState 装配 + useChatLine 线②）
├── lib/tree.ts          # 纯函数：知识图谱节点树（平铺 → 树、生命周期推进、挪位候选）
├── lib/branch.ts        # 纯函数：会话分支树（展平 / 查找 / 计数）——与上面那棵不同的树
├── lib/terms.ts         # 纯函数：正文按已知术语切片段（chip 匹配）+ hover 文案
├── lib/markdown.ts      # markdown 渲染 + 术语 chip 的 inline 装饰（渲染后处理 HTML）
├── lib/graph-lod.ts     # 纯函数：画布的 LOD 档位 + 视口裁剪（只认 node/edge model）
├── lib/bench.ts         # 承载量基准的测量骨架（rAF 帧时长统计）
├── lib/fixtures.ts      # 承载量基准的合成负载（2000 块 / 2000 节点，固定种子）
├── components/shell/    # 应用外壳：AppHeader（顶栏）/ NavRail（左导航）/ StateRail（右标签页）
└── components/          # 叶子组件（**纯内容**，卡片外壳由所在栏提供）：
                         #   NodeTree / TreeNodeItem / NodeActions / BranchPanel / ChatPanel /
                         #   DocStream（方案 A 正文流 + 虚拟化）/ TermList / CardList /
                         #   SourceList / SignalList / PathEntryList / TrashPanel /
                         #   OverviewStats / BenchPanel / CanvasBench
```

### 界面骨架（app shell）

控件用 **Naive UI**（`naive-ui`），布局是固定顶栏 + 三栏、**各栏独立滚动、整页不滚**
（`body { overflow: hidden }` + `NLayout position="absolute"`）：

| 栏 | 装什么 | 理由 |
|---|---|---|
| 左（导航） | 全景图 / 会话树 / 概览 | 「我在哪、图长什么样、追问过什么」——定位信息 |
| 中（主视图） | 对话正文流 | 每轮正文是**教学内容本体**，给它最宽的位置与全部高度 |
| 右（状态细节） | 标签页：术语 / 卡片 / 来源 / 待补 / 信号 / 回收站 | 六类互斥，一次只看一类；堆起来只会把栏拉成一条长滚动条 |

两条约定：

1. **叶子组件是纯内容**——不写 `<section class="panel"><h2>`，标题由所在栏（NCard 或
   NTabs 的标签）提供。早先 11 个面板各写一套外壳，正是「整页挤成一条长条」的成因之一。
2. **配色不自己维护**：全局把 `--line` / `--fg-dim` / `--accent` / `--bg` / `--bg-soft`
   别名到 Naive UI 的主题变量（`--n-border-color` 等）。自定义属性是惰性替换——
   `var(--line)` 在用到它的元素上下文里才解析 `var(--n-*)`，所以旧样式（含 markdown
   正文里的 `:deep` 与术语 chip）一行不改就跟着主题（含暗色）走。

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
| 承载量基准（spike） | `src/lib/{bench,fixtures}.ts` + `src/components/{BenchPanel,CanvasBench}.vue` |
| 桌面端读侧命令 | `src-tauri/src/commands/learning.rs` |
| 桌面端写侧命令 | `src-tauri/src/commands/learning_edit.rs` |
| 线②命令与配置 | `src-tauri/src/commands/learning_chat.rs`、`src-tauri/src/commands/learning_branch.rs`、`src-tauri/src/config/llm.rs` |
| 桌面端读侧逻辑 | `src-tauri/src/core/learning_state.rs` |
| 库路径 / 会话目录解析 | `src-tauri/src/config/paths.rs` |
| 窗口 / 托盘 / 轻量模式 | `src-tauri/src/shell/`、`src-tauri/src/app/` |
| 前端取数 / 渲染 | `src/composables/`、`src/components/` |
| 界面骨架（顶栏 / 三栏 / 标签页） | `src/App.vue`、`src/components/shell/` |

改完跑一遍：

```bash
cargo test --workspace
cargo run -p ariadne-pipeline --bin ariadne -- generate Python          # 骨架，验连通
cargo run -p ariadne-pipeline --bin ariadne -- generate Python --live   # 真跑，验输出
pnpm build                                                              # 前端类型检查 + 构建
pnpm tauri dev                                                          # 桌面端冒烟
```

## 运行档案

`runs/` 是运行产物目录（未纳入版本控制）：

- `session-<领域>.jsonl` — 生成线会话事件流（事实源）
- `chat-<领域>/session.jsonl` — 交流线会话事件流（事实源：主干 + 所有支线都在这一份里，
  靠事件上的 `branch` 标记区分）
- `state-<领域>.db` — SQLite 学习状态库（投影）
- `*.log` / `run-*.jsonl` — 单次跑的日志与事件

> 会话目录按**库所在目录 + 领域名**定位（`config::paths::chat_session_dir`）：
> 同一目录下多个 `state-<领域>*.db` 会共用一份会话日志。生产只有一份库，开发期
> 想跑干净的一轮就把 `runs/chat-<领域>/` 挪走。

## 已知边界

见 [framework.md](framework.md) 末尾「边界与下一步」。已修：卡片依据等级按来源回填、
术语级出处落地、`path_entry` 运行期写入通道、落卡拒收留痕、卡片编辑与节点轻编辑、
线②主干（状态摘要 + 工具面 + CLI + 桌面端面板）、线②**支线**（树状会话：岔路物理隔离 +
折叠摘要回流 + 嵌套，桌面端会话树面板）、线②**术语治理**（设计 5.7：认识等级随聊更新 +
一句话解释入库 + 未接触前置显式化 + 桌面端内联 chip，点 chip 即开支线追问）。

仍挂账：聊天正文的 markdown 排版与虚拟化（设计 5.10）、线③费曼检查闭环、
图谱可视化与承载量 spike。

## 已知迁移

`term.definition` 是 schema 定稿之后加的列。`CREATE TABLE IF NOT EXISTS` **不会**给已存在的
表加列，所以 `StateDb::open` 里有一道补列迁移（`db/mod.rs::ADDED_COLUMNS`）——
加列时把 (表, 列, ALTER DDL) 登记进那个常量即可，新库由 DDL 直接带上。
