# 换机交接（Handoff）

> 写于 2026-10-02，最近更新 2026-10-21（建课参考资料：文件 / 网址 / 长文本先解析）；分支 `dev`；此后 HEAD 见 `git log -1`。
> 目的是**换一台电脑后能原样继续开发**：哪些东西不在库里、依赖怎么取、怎么跑、哪些坑已经踩过。

## 1. 现在到哪一步了

三条线都在跑，桌面端已经是工作台而不只是查看器：

| 面 | 状态 |
|---|---|
| **三层分工** | cos（框架）/ `crates/ariadne-agent`（能力层：驱动 + 工具 + 画像）/ `crates/ariadne-pipeline`（领域层）；装配只有一个入口 `assemble::assemble_agent` |
| 线① 图谱管线 | 六阶段（消歧 → **研究计划** → **检索执行（有界循环）** → 构建 → 分章规格 → 交付）+ 工具层校验器 + 落库，CLI `ariadne` 可跑 |
| 线① 编排与真检索 | 2026-10-09：阶段编排收进 `crates/ariadne-pipeline/src/research/`（`stages.rs` = 阶段表 + 阶段提示词段的单点），提示词按线分目录 `prompts/research/`，CLI 只做参数适配；检索走 `AgentTools::research()`（写卡 + `fetch_source` 抓取台账 + 配了 `[search]` 才挂 `web_search`），`source` 表带 `fetched_at` / `content_hash` / `snippet` |
| 线① 计划即状态（P2） | 2026-10-09：`research_plan` / `research_step` 两表 + `submit_plan` / `close_step` 工具；「检索执行」是有界循环（取第一个未完成 step）；`ariadne generate --resume` 复跑不重做已完成步（整合测：已完成步不被改写、未被再问） |
| 线① 分章规格（P3） | 2026-10-09：`chapter_spec` 表 + `submit_chapter_spec` 工具 + spec 阶段（与图谱同形/有序/层级分明：角色按深度重算、序号对阅读序、前置照依赖边、术语对词表、证据必须是已抓取来源）；幂等 upsert、覆盖率留痕 |
| 在途工具打断 | 2026-10-09：取消通道 + `RunSignal` 协作取消 + 驱动器宽限后硬弃（合成 tool/result 保配对）+ LLM 流可打断；桌面端停止按钮（ADR-0010） |
| 线① 预算熔断 + 事件投影（P4） | 2026-10-09：三上限（步数/墙钟/token，CLI `--max-*`）+ reserve-then-degrade；桌面端「研究线」视图（`research_generate` 专用线程 + `research://event` 阶段进展 + 六阶段进度条）。2026-10-11 口径调整：**token 不设上限**（完成任务为先，0 = 不限），墙钟是防挂死的最后防线（缺省 7200s） |
| 线① 证据硬门槛 | 2026-10-09：`graph/evidence_gate.rs`——标【锚定依据】的节点必须挂真抓过的来源、标【锚定】的来源必须真抓过且带网址，否则**整块拒收**；取数 = 本轮台账 ∪ 历史已抓（续跑不误伤）；自查清单进 build 任务消息层。2026-10-21：用户提供的可读资料（`imported_by='user'` + 内容指纹）与真抓网页同等视为可核验来源 |
| 线① 用户参考资料 | 2026-10-21：建课时可选**本地文件 / 网址 / 粘贴长文本**；生成前分路解析——PDF/Office/EPUB 抽正文、网页抓正文、图片尝试 OCR、在线视频尝试字幕；可读资料落 `references/index.md` + `manifest.json` + `source`（`imported_by='user'`），agent 先读索引再按需 `read_file`；不可读媒体明确标出，不能当依据；续跑按 manifest 恢复 |
| 线① 图谱深度 | 2026-10-21：默认 3 层；某个分支内容确实需要时才细分到第 4 层。校验/任务消息/提示词/运行期改挂载统一用 `graph::MAX_DEPTH = 4`；总节点仍 20–40；分章规格第 4 层沿用「条目」，课表顺序不变 |
| 线① 课程命名 | 2026-10-21：输入框改为**学习需求提示词**；`domain.name` 存需求（续跑与前端定位的稳定键），消歧阶段用 `submit_course_title` 推断 `domain.title`（2–24 字，工具层校验），侧栏/快照显示 `title`；续跑仅在已有 `title` 时跳过消歧 |
| 线① 迷你评测集（P5 收尾） | 2026-10-09：`eval/mini.toml`（16 条真实 query + 4 条自建留出题）+ `ariadne eval`（指标三态计引用 / 规格覆盖 / 计划完成度 / token / 墙钟；`--grade` rubric 评分员强制产证；`--no-fanout` 基线 + `--baseline` 对照差值）。**联网实跑留给用户** |
| 线② 交流线 | 主干陪伴 agent（四表快照 + 记忆层 digest 喂上下文）+ **树状支线**（岔路物理隔离、折叠摘要回流主干） |
| 线② 主干学习 | 2026-10-13：学习在主干按当前位置推进（`chat/learn.rs`：本节规格注入 + 模型视野按收束地板裁剪）；「开始某节 / 下一节」= **换节收束**（`chat/section.rs` + `chat/converge/`：收束点=有叶的支，叶→支→干逐级提炼，收完才开新节）；`path_state` 当前位置落**第一章**（根是挂载点、不落位） |
| 线② 流式上屏 | 2026-10-13：正文增量走 `chat://delta` 逐字上屏（`run/stream.rs` 的 TeeAdapter 包在适配器外）；换节首轮的等待期用占位卡显示流式尾部与阶段措辞（`chat://phase`）。2026-10-18：**等待期显示过程活动**（`chat://activity`：思考增量 + 每一次工具开始/结束；`run/activity.rs` 挂 cos 的 `tools/pre-execute`/`tools/result`，驱动器零改动）——实测前 100 秒只有思考与工具调用、没有正文；轮末由投影接手，步明细折叠行主干轮也给（ADR-0014） |
| 联网面 | 2026-10-13：Tavily 拆独立 crate `ariadne-tavily`（多 key 轮转）；**无头浏览器渲染**（ADR-0012：chromiumoxide/CDP，`[browser]` 门控，懒加载滚动收敛，渲染失败回退 HTTP 并注明）；`fetch_source` 长正文落盘 `sources/`、上下文只回预览；`crawl` 批量取材（不进台账） |
| 术语治理 5.7 | 内联 chip + 认识等级随聊更新 + 前置依赖显式化（未接触前置标「待补」不递归展开）；2026-10-15 **点术语直接问**：没问过→自动发一轮（`chat/term_ask.rs`）并落一张卡；问过（有活跃卡）→凭 `card.creator_branch` 调出那轮完整回答，零 LLM（ADR-0013） |
| 工作台 5.3/5.4/5.10 | 可折叠侧栏（学习 / 知识地图 / 讲回来 / 生成课程 + 资料 / 外观 / 设置 / 更多）；知识地图画布；会话树画布；右侧「资料」七标签页。知识树抽屉已删除（与知识地图重复） |
| 渲染架构 5.10 | 双管道落地：阅读管道（方案 A：一轮一块 + 虚拟化）+ 结构管道（画布 LOD/裁剪/布局缓存） |
| 线③费曼检查 | 用户讲回来 → 邻域清单比对 → 缺的落待补 / 错的记信号 / 讲清了推「已检查」；CLI `check` + 桌面端「费曼检查」视图 |

**验证基线（2026-10-13 实测，全绿）**

```bash
cargo test --workspace     # 336 passed / 0 failed / 4 ignored
                           #   （agent 79 / pipeline 226 / desktop 25 / tavily 4 / cli 2）
cargo clippy --workspace --all-targets -- -D warnings   # 干净
node_modules/.bin/vue-tsc --noEmit                      # 0 错
node_modules/.bin/vite build                            # 通过；index 529.95 kB（gzip 160.53）
pnpm check                 # 三条结构检查全过（0 个文件超 500 行硬限）
```

> 3 个 ignored 是渲染集成测试（需本机有 Chromium 系浏览器；`cargo test -p ariadne-agent -- --ignored` 手动跑）。

> 已知告警（不阻塞）：`index-*.js` 压缩前 519 KB，触发 vite 的 500 KB chunk 提示——要消掉得改
> 分包策略。**0 个文件超过 500 行硬限**（AGENTS.md 的硬约束，`pnpm check` 兜底）。

## 2. 新机器上必须先准备的东西

### 2.1 cos 仓库 —— **不用手动准备**（已是 git 依赖）

根 `Cargo.toml` 的 `[workspace.dependencies]` 用的是 **`git + rev`**：

```toml
cos = { git = "https://github.com/Yoak3n/cos-rs.git", rev = "53bda7ae27b746d6ab9ae538bce20db6e0e0d756", default-features = false, features = ["llm-adapters"] }
```

> （2026-10-09 从 `path = "../cos"` 切换；声明始终只在**根** manifest 一处，成员写
> `cos.workspace = true`。文件里的 `rev` 可能已被更新——**以根 `Cargo.toml` 为准**。）

- 不需要同级目录、不需要手动 `git clone`：`cargo` 自己拉到 `~/.cargo/git/`，版本由
  `Cargo.lock` 锁死到该 commit。
- 升级 cos：改根 `Cargo.toml` 的 `rev` → `cargo update -p cos`（若提示匹配不到包名，用
  `cargo fetch` 重解析即可）。
- 本地联动改 cos（可选，别提交）：本机加
  `[patch."https://github.com/Yoak3n/cos-rs.git"] cos = { path = "../cos" }`；
  `[patch]` / `[profile]` 只在根 manifest 生效。

> `cargo fmt --all` 的连坐风险随 path 依赖一起消失（cos 源码在 `~/.cargo/git/` 下、
> 不是 workspace 成员）；本仓库仍习惯用
> `cargo fmt -p ariadne-agent -p ariadne-pipeline -p ariadne-cli -p ariadne-desktop`，只是命令自解释。

**两个 cos 远端别搞混（2026-10-09 实测）**

| 远端 | 内容 | 用途 |
|---|---|---|
| `https://github.com/Yoak3n/cos-rs.git` | **Rust 线**（`crates/`、workspace） | Ariadne 依赖的就是它；`main` = `53bda7a`（`c0f6f1f..e3401a4` 快进推送 + 其后一次 `cargo fmt --all` 修 CI） |
| `https://github.com/Yoak3n/cos.git` | `main` 是 **TypeScript/cordis 重写**（`packages/*.ts`、pnpm、**无 Rust**）；Rust 线只落在旧分支 `feat/session-branches` | 历史仓库，Ariadne 不再依赖 |

> 旧账作废：cos.git 的 `origin/main`（TS）与 Rust 线**无共同祖先**，不存在能合并的
> 「两条线」（实测 252 文件 / 160 add-add 冲突）。Rust 线的家是 **cos-rs**——本次只把
> Rust 线快进到 cos-rs `main`，cos.git 原样不动，也**没有** force push 任何东西。
> 历史排查（旧 path 依赖期）已在 Rust 线收敛（cos-rs `main`），无需再 checkout `cos.git` 的任何分支。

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
| `state.db`（+ `-wal` / `-shm`） | 学习状态投影（11 张表） | 空库，桌面端进首次使用引导（连接模型 → 选课 → 生成） |
| `chat-<领域>\session.jsonl` | 会话事件流（支线/轮次的事实源） | 会话树是空的 |
| `check-<领域>.jsonl` | 费曼检查事实源（一次检查一行） | 检查历史丢（库里只剩待补与信号两条投影） |
| `logs\` | 运行日志 | 无所谓 |

拷贝时**连 `-wal` 一起拷**（WAL 里可能还有没落盘的页）。

## 3. 怎么跑

| 目的 | 命令 |
|---|---|
| 起桌面端（**就用这个**） | `cargo tauri dev`（仓库根） |
| 只起前端 | `node_modules\.bin\vite.CMD`（1420） |
| CLI 调试台 | `cargo run -p ariadne-cli -- inspect --db <路径>`（`--help` 看全部子命令） |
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
4. ~~**领域工具归位 + 装配收敛**~~ → **已落地**（2026-10-07，分支 `feat/ariadne-agent`）：
   五个领域工具上移到 `crates/ariadne-agent/src/domain/`，三处装配点收敛到
   `crates/ariadne-pipeline/src/assemble/`（那个只读的桌面端「可用 agent」标签页后来删了：
   列出的画像没法真跑——见 builtin 清理那次）。
   仍挂账：生成线每阶段换提示词段仍是装配后自己 `replace`（见 framework.md 边界一节）。
5. ~~**cos 依赖从 `path` 切 `git + rev`**~~ → **已落地**（2026-10-09）：Rust 线推 `cos-rs`
   的 `main`（`c0f6f1f..e3401a4`，再 `53bda7a` 补 `cargo fmt --all` 让 CI 的 fmt 门转绿），
   根 `Cargo.toml` 改 `git + rev` = `53bda7a…`，`Cargo.lock` 锁到该 commit，
   CI 里的同级 clone 步骤已删（见 §2.1）。
6. ~~**会话目录是否按库文件名隔离**~~ → **已定：不做多库**（2026-10-09，用户定调）：
   应用只有一份库（应用数据目录的 `state.db`），库里可以放多个领域；会话目录与检查日志
   都按**领域**定位（`chat-<领域>/`、`check-<领域>.jsonl`）。多库不是使用场景，那条
   「切库串味」的顾虑随之作废——**不要再加库名那一层**。
7. **线① 的剩余切片（2026-10-09 已全部落地）**：P2 计划即状态（`research_plan` /
   `research_step` 两表 + `submit_plan`/`close_step` + `--resume` 不重做已完成步）；
   P3 分章规格（`chapter_spec` + `submit_chapter_spec` + spec 阶段，同形/有序/层级分明）；
   P4 预算三上限 + 熔断（reserve-then-degrade）+ 桌面端事件投影（「研究线」视图）；
   P5 fan-out（`spawn_research` + scope 父子接线，见下条与 ADR-0009）+ 迷你评测集
   （`eval/mini.toml` + `ariadne eval`，含 rubric 评分员与基线对照）；**证据硬门槛**
   （声称锚定必须带已抓取来源，`graph/evidence_gate.rs` 整块拒收）。调研结论见
   `docs/research-agents.md` + `docs/research/01–08`。
   仍挂账（独立后续）：评测的 **联网实跑**（run 一次 `eval --no_fanout` 出基线再带
   `--baseline` 对照）——离线侧（harness / 指标 / 评分 / 对照机制）已测；
   「live 对照数字」留给用户。
8. **★ 优先级最高（2026-10-09 用户定调「这种事做一半怎么行」）：把 scope 事件路由用起来。**
   → **2026-10-09 已接线（dev 分支）**：cos-core 的 scope 路由（决策 D6：`ScopeTarget::Key(k)`
   = 无 tag 监听器 + `k` 祖先链监听器，**事件只向上流**）在 P5 fan-out 第一刀里真实用上了——
   能力层 `ariadne-agent/src/driver/scope.rs::ParentScope`：子 agent 各自独立装配 root，
   在**子的 root** 上 `bind_scope_parent("agent:<child>", "agent:<parent>")` + 父介入监听器
   以父 tag 借住子的 registry（drop 即自动卸载）；领域层 `research/fanout.rs::spawn_research`
   工具派发 coverage 型子探测，父经 `agent/pre-step` 上游 waterfall 做**步数预算拒收**
   （整合测钉住：预算 0 → LLM 零调用）；`agent/request` / `tools/pre-execute` 两个介入面
   已挂机制、策略留待需要时填。取舍与排除方案见 ADR-0009。
   **在途工具打断已落地（2026-10-09）**：取消通道（watch）+ 工具可见的 RunSignal
   （协作式收束，`spawn_research` 把 `AbortCause::Parent` 传给子）+ 驱动器宽限后硬弃
   + LLM 流式同样可打断；桌面端「研究线」面板有停止按钮（`research_cancel`）。
   细节见 ADR-0010。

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

> ✅ **2026-10-13 已推送**：`dev`（当前工作分支，含 CLI 拆 crate、线② 主干学习/收束/流式、
> 无头渲染、Tavily 独立 crate、校准三参数删除）。`main` 仍停在 `12ddecd`（2026-10-09）。
> cos 依赖 rev 同步升到 `b83f82c`（cos-rs `main` 已推：适配器 extra_headers、会话 JSONL 落盘压缩、
> cordis.yml 解析换 serde-saphyr——原 serde_yaml 底层 unsafe-libyaml 入 RustSec 公告，CI 的
> cargo deny 曾因此转红）。

- [x] （旧机）提交并推送（main / feat / dev 三支都在 origin；dev 已设上游）
- [ ] （新机）`git clone https://github.com/Yoak3n/Ariadne.git` → `git checkout dev`
- [ ] cos 不需要手动 clone（`git + rev` 依赖，`cargo` 自取；见 §2.1）
- [ ] 重建 `ariadne.local.toml`（api_key）
- [ ] `pnpm install`（确认退出码 0）
- [ ] （可选）拷 `%APPDATA%\ariadne\state.db` + `chat-<领域>\session.jsonl` + `check-<领域>.jsonl`
      （连 `-wal`）
- [ ] `cargo test --workspace` 应见 264 passed（3 ignored：渲染集成测试）
- [ ] `cargo tauri dev` 起得来，窗口里七个一级分支按 1–7 序号排
