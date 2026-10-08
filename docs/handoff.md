# 换机交接（Handoff）

> 写于 2026-10-02，2026-10-07 更新（三层分工落地）；分支 `feat/ariadne-agent`；此后 HEAD 见 `git log -1`。
> 目的是**换一台电脑后能原样继续开发**：哪些东西不在库里、依赖仓库放哪、怎么跑、哪些坑已经踩过。

## 1. 现在到哪一步了

三条线都在跑，桌面端已经是工作台而不只是查看器：

| 面 | 状态 |
|---|---|
| **三层分工** | cos（框架）/ `crates/ariadne-agent`（能力层：驱动 + 工具 + 画像）/ `crates/ariadne-pipeline`（领域层）；装配只有一个入口 `agent::assemble_agent` |
| 线① 图谱管线 | 五阶段（消歧 → 校准 → 检索 → 构建 → 交付）+ 工具层校验器 + 落库，CLI `ariadne` 可跑 |
| 线② 交流线 | 主干陪伴 agent（四表快照 + 记忆层 digest 喂上下文）+ **树状支线**（岔路物理隔离、折叠摘要回流主干） |
| 术语治理 5.7 | 内联 chip + 认识等级随聊更新 + 前置依赖显式化（未接触前置标「待补」不递归展开） |
| 工作台 5.3/5.4/5.10 | 导航条三视图 + 可收起侧栏；知识树（同级序号、悬停六类动作）；知识图谱画布；会话树画布；右栏六标签页 |
| 渲染架构 5.10 | 双管道落地：阅读管道（方案 A：一轮一块 + 虚拟化）+ 结构管道（画布 LOD/裁剪/布局缓存） |
| 线③费曼检查 | 用户讲回来 → 邻域清单比对 → 缺的落待补 / 错的记信号 / 讲清了推「已检查」；CLI `check` + 桌面端「费曼检查」视图 |
| 校准回填 | 三参数可回填（CLI `calibrate` + 左栏表单），只覆盖给了值的项，假设与真实值始终可分辨 |

**验证基线（交接时全绿）**

```powershell
cargo test --workspace                 # 126 passed
node_modules\.bin\vue-tsc.CMD --noEmit # 0 错
node_modules\.bin\vite.CMD build       # 通过；首屏 gzip ≈ 211 KB
```

**0 个文件超过 500 行硬限**（AGENTS.md 的硬约束）。

## 2. 新机器上必须先准备的三样

### 2.1 cos 仓库 —— 必须放成 Ariadne 的**同级目录**

根 `Cargo.toml` 的 `[workspace.dependencies]` 用的是 **path 依赖**（不是 git 依赖）：

```toml
cos = { path = "../cos", version = "0.1.0", default-features = false, features = ["llm-adapters"] }
```

> （2026-10-08 起这份声明只在**根** manifest 一处，成员写 `cos.workspace = true`；
> 所以这里的 path 相对的是 workspace 根，而不是某个 crate 目录。）

所以目录布局必须长这样，否则**直接编不过**：

```
E:\Project\RustProject\
├── Ariadne\      # 本仓库，分支 main
└── cos\          # https://github.com/Yoak3n/cos.git，分支 feat/session-branches
```

```powershell
cd E:\Project\RustProject
git clone https://github.com/Yoak3n/cos.git
git -C cos checkout feat/session-branches   # 2026-10-07 实测 = dca8465，已推 origin
```

> 注意：`cargo fmt --all` 在仓库根会**连坐 cos**（path 依赖在 workspace 外），
> 只格式化 cos 自己拥有的文件——本仓库里请用
> `cargo fmt -p ariadne-agent -p ariadne-pipeline -p ariadne-desktop`。

> cos 侧目前 `feat/session-branches` **没有合进 main**。这条 path 依赖是换机器最大的摩擦点——
> 建议下一次动依赖时把它切成 `git` + 固定 `rev`（见 §5 待办）。

**cos 的 main 目前是分叉的（交接时实测，别硬推）**

| 线 | HEAD | 说明 |
|---|---|---|
| `origin/main` | `e2aaeda`（2026-09-28） | 线上主线，比本地多 17 个提交（`wire 裁剪抽成纯函数`、`user/message source 随标准行持久化`、`settingsValue 回归 cos-settings.json 契约`…） |
| 本地 `main` | `6e564b7`（2026-10-02） | 另一条线，比 `origin/main` 多 37 个提交（适配器族、refactor、插件改名、README 重写…） |

两条线**互不包含**，所以 `git push origin main` 会被拒（non-fast-forward，实测）。好消息是
本地 `main` 的 HEAD **已经通过 `origin/feat/session-branches` 推送了**（`git branch -r --contains 6e564b7`
只回这一个 ref），所以那 37 个提交没有丢失风险——**不要**为了"推上去"而 force push。

Ariadne 只需要 `feat/session-branches` @ `dca8465`；新机器 `clone + checkout` 那个分支即可，
不必关心 main 的分叉。等要把它合进 main 时，那是一次**真正的合并**（两条线都要保），
先想清楚 `origin/main` 那条线要不要——这是需要人来拍板的事，不是能自动化的。

### 2.2 `ariadne.local.toml`（含 API key，**进不了库**）

仓库根下这个文件被 `.gitignore` 挡着，新机器必须自己重建，否则命令行 LLM 线与对话线都跑不了：

```toml
api_key  = "<火山方舟 agent plan 的 key>"
base_url = "https://ark.cn-beijing.volces.com/api/plan/v3"
model    = "deepseek-v4.1-flash"
```

`api_key` 必填，`base_url` / `model` 可省（有缺省）。查找顺序见
`src-tauri/src/config/llm.rs` 与管线的 `config_candidates()`：
`./ariadne.local.toml` → `../ariadne.local.toml` → 应用数据目录同名文件
（中间那条是必需的：tauri dev 跑 cargo 时 cwd 可能是 `src-tauri/`）。

**API key 不走环境变量**——这是用户定的口径，代码里没有 env 通道，别再加。

### 2.3 学习状态（想接着用现在这份数据的话）

这些都在 `%APPDATA%\ariadne\` 下，同样不在库里：

| 路径 | 是什么 | 不拷的后果 |
|---|---|---|
| `state.db`（+ `-wal` / `-shm`） | 学习状态投影（11 张表） | 空库，桌面端显示「还没有学习状态」 |
| `chat-<领域>\session.jsonl` | 会话事件流（支线/轮次的事实源） | 会话树是空的 |
| `logs\` | 运行日志 | 无所谓 |

拷贝时**连 `-wal` 一起拷**（WAL 里可能还有没落盘的页）。

## 3. 怎么跑

| 目的 | 命令 |
|---|---|
| 起桌面端（**就用这个**） | `cargo tauri dev`（仓库根） |
| 只起前端 | `node_modules\.bin\vite.CMD`（1420） |
| CLI 调试台 | `cargo run -p ariadne-pipeline -- inspect --db <路径>`（`--help` 看全部子命令） |
| 装依赖 | `pnpm install` —— **装完确认退出码是 0**（见 §4.5） |
| 抓界面（不开前台） | `node scripts/cdp.mjs …`（见 §3.1） |

> **不要用 `pnpm tauri dev`**。本机 PATH 上 DSH 的 `pnpm.ps1` shim 会抢名，`pnpm <script>`
> 静默退出 1；`cargo tauri dev` 的 `beforeDevCommand` 走 cmd 解析到 `pnpm.cmd` 才正常。
> 用户 2026-10-02 明确要求用 `cargo tauri dev`。

### 3.1 抓 WebView2 界面的正确姿势

`scripts/cdp.mjs` 用 DevTools 协议截图/驱动，**不需要把窗口提到前台**，也不会拍到用户的屏幕：

```powershell
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9222"   # 必须在启动进程里
cargo tauri dev
node scripts/cdp.mjs runs\shot.png --size 2560x1400 --scheme dark `
     --eval "document.querySelectorAll('.ribbon__btn')[1].click()" `
     --hover "[...document.querySelectorAll('.node__row')].find(r => r.textContent.includes('语言核心'))"
```

- `--size WxH` 用 `Emulation.setDeviceMetricsOverride` 模拟全屏视口（**不必最大化窗口**；要按这个尺寸看挂载期布局，得先 `--eval "location.reload()"`）。
- `--scheme dark|light` 用 `Emulation.setEmulatedMedia` 验两套调色板。
- `--hover` 发**真实鼠标事件**：合成的 `mouseenter` 到不了 Vue Flow（它走内部 hook，不是 DOM 监听）。

**两条不要走的路**（都实测过）：
`PrintWindow` 对 Tauri v2 的 WebView2 **全黑**（它走 DirectComposition，没有子 HWND）；
`Graphics.CopyFromScreen` 抓的是物理屏幕，会把用户当时在看的东西一起截进来。

## 4. 已经踩过的坑（换机器还会遇到）

1. **别用 PowerShell 改本仓库的源码文件**。PS 5.1 按 ANSI 读无 BOM 的 UTF-8，中文源码会变乱码
   （已踩两次）。要改文件用编辑器/编辑工具；`Get-Content` 看到乱码不代表文件坏了。
2. **二进制重名**：`crates/ariadne-pipeline` 的 `[[bin]] name = "ariadne"` 占了
   `target/debug/ariadne.exe`，所以 `src-tauri` 的包名必须是 `ariadne-desktop`。
   跑一次 `cargo build -p ariadne-pipeline` 会把桌面端可执行文件换成 CLI——**别改回去**。
3. **`runs/` 与 `ariadne.local.toml` 都不进库**（`docs/handoff.md` 之所以存在就是因为这个）。
4. **前端 `pnpm install` 退出 1 会让 `tauri dev` 起不来**：pnpm 11 不再读 package.json 的
   `pnpm` 字段，放行脚本要写在 `pnpm-workspace.yaml` 的 `allowBuilds`（`vue-demi` 必须放行）。
5. **发布版/perf 测量前先杀掉 `ariadne-desktop` 与 1420 上的 Vite**，否则 `tauri build`
   会因为文件占用报 `os error 5`。
6. **改 Rust 会触发热重编 + 壳重启**，进行中的一轮对话会断；测量要可信时重启应用再测
   （HMR 会留下半新状态）。
7. **`db-schema.sql` 是唯一 schema 来源**（`include_str!` 进代码）。schema 定稿后加列必须
   同时写进 `db/mod.rs` 的 `ADDED_COLUMNS`，否则老库一 SELECT 新列就炸。

## 5. 接下来可以做的（按我看到的优先级）

1. ~~**拖拽排序**~~ → **已落地**（`db/order.rs::sibling_reorder` + `state.move_sibling_before`
   + 画布 HTML5 DnD，落点判定在 `src/lib/reorder.ts`）。
2. ~~**线③费曼检查闭环**~~ → **已落地**（`crates/ariadne-pipeline/src/check/`：邻域清单 /
   `submit_verdict` 门槛 / 缺→待补、错→信号、讲清了→已检查 / `check-<领域>.jsonl` 事实源；
   入口：CLI `ariadne check` + 桌面端「费曼检查」视图）。
3. ~~**校准三参数回填**~~ → **已落地**（CLI `ariadne calibrate` + 左栏「学习状态概览」表单；
   只覆盖给了值的项，`来源` 与 `仍为代填的字段` 逐项标在 `calibration_json` 里）。
4. ~~**领域工具归位 + 装配收敛**~~ → **已落地**（2026-10-07，分支 `feat/ariadne-agent`）：
   五个领域工具上移到 `crates/ariadne-agent/src/domain/`，三处装配点收敛到
   `crates/ariadne-pipeline/src/agent/assemble_agent`，桌面端多一个「可用 agent」标签页。
   仍挂账：生成线每阶段换提示词段仍是装配后自己 `replace`（见 framework.md 边界一节）。
5. **cos 依赖从 `path` 切 `git + rev`**：先决定 `origin/main` 那条线怎么办（见 §2.1，两条线互不包含，
   合并需要人拍板），再把 `feat/session-branches` 合进 main，然后改 `Cargo.toml`。
   切完之后换机器就不必摆同级目录了（§2.1 的坑随之消失）。
6. **会话目录是否按库文件名隔离**（现在是 `chat-<领域>`，切库时两个库会共用一份会话）——未拍板。

## 6. 关键决策速查（改代码前值得知道的）

| 决策 | 要点 |
|---|---|
| 存储 DAG，呈现树 | 底层存概念节点 + 依赖边（DAG）；默认视图渲染成树，依赖关系是**可开关的叠加层** |
| 呈现树顺序 | = 手排优先，否则**生成顺序**（`ORDER BY sort_index IS NULL, sort_index, created_at, id`）。**不要**按标签排——中文码点序会把「语言核心」排到中间。见 `docs/framework.md` |
| 依赖边怎么显示 | **一次只讲一个概念**：点卡片钉住，只画它的直接前置/后继，其余卡片压暗。不提供「全部画出」（39 条跨分支的边必糊）。全景去底部「依赖清单」文字表 |
| 校验器分层 | **只拒「写了但写错」，不拒「没写」**——新增可选字段为空必须放行 |
| 硬约束靠工具层 | 提示词只引导；「先自查再交正文」的清单放**任务消息层**（写进 system 段会被系统性无视） |
| 删除语义 | 一切皆 `retire`（`retired_at` + `retire_reason`），可恢复；没有硬删除 |
| cos 可以改 | 通用能力进 cos，领域专用留 Ariadne；不把 cos 改成只伺候 Ariadne 的形状 |

## 7. 交接清单（打勾用）

- [ ] `git clone https://github.com/Yoak3n/Ariadne.git` → `git checkout main`
- [ ] `git clone https://github.com/Yoak3n/cos.git` 放到**同级目录** → `git checkout feat/session-branches`（= `dca8465`）
- [ ] 重建 `ariadne.local.toml`（api_key）
- [ ] `pnpm install`（确认退出码 0）
- [ ] （可选）拷 `%APPDATA%\ariadne\state.db` + `chat-*\session.jsonl`（连 `-wal`）
- [ ] `cargo test --workspace` 应见 126 passed
- [ ] `cargo tauri dev` 起得来，窗口里七个一级分支按 1–7 序号排
