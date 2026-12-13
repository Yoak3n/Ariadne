# 换机交接（Handoff）

> 写于 2026-10-02，最近更新 2026-12-13；当前分支 `gpui`（`main` 还停在换壳前，待合并）；此后 HEAD 见 `git log -1`。
> 目的是**换一台电脑后能原样继续开发**：哪些东西不在库里、依赖怎么取、怎么跑、哪些坑已经踩过。
>
> 桌面端已于 2026-11-12 从 Tauri 换成 gpui（`crates/ariadne-gpui`）：没有 `pnpm` / Vite / WebView，
> 也没有 IPC。尚未移植的能力见 [gpui-port-gaps.md](gpui-port-gaps.md)。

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
| 线① 预算熔断 + 事件投影（P4） | 2026-10-09：三上限（步数/墙钟/token，CLI `--max-*`）+ reserve-then-degrade；桌面端「生成」工作台（专用线程 + 事件通道上屏六阶段进展）。2026-10-11 口径调整：**token 不设上限**（完成任务为先，0 = 不限），墙钟是防挂死的最后防线（当时缺省 7200s，现为 21600s = 6 小时） |
| 线① 证据硬门槛 | 2026-10-09：`graph/evidence_gate.rs`——标【锚定依据】的节点必须挂真抓过的来源、标【锚定】的来源必须真抓过且带网址，否则**整块拒收**；取数 = 本轮台账 ∪ 历史已抓（续跑不误伤）；自查清单进 build 任务消息层。2026-10-21：用户提供的可读资料（`imported_by='user'` + 内容指纹）与真抓网页同等视为可核验来源 |
| 线① 用户参考资料 | 2026-10-21：建课时可选**本地文件 / 网址 / 粘贴长文本**；生成前分路解析——PDF/Office/EPUB 抽正文、网页抓正文、图片尝试 OCR、在线视频尝试字幕；可读资料落 `references/index.md` + `manifest.json` + `source`（`imported_by='user'`），agent 先读索引再按需 `read_file`；不可读媒体明确标出，不能当依据；续跑按 manifest 恢复 |
| 线① 图谱深度 | 2026-10-21：默认 3 层；某个分支内容确实需要时才继续细分。校验/任务消息/提示词/运行期改挂载统一用 `graph::MAX_DEPTH`；分章规格第 4 层沿用「条目」。2026-11-12：**节点总数取消 20–40 硬限**（规模按内容需要；模型原先每次写到 40 顶格），一级分支仍 5–8；课表改为按节、树前序（ADR-0019）。2026-11-15：上限放宽到 5 层（`MAX_DEPTH = 5`；分章规格第 4、5 层沿用「条目」），手动整理课程时可以再嵌一层 |
| 线① 课程命名 | 2026-10-21：输入框改为**学习需求提示词**；`domain.name` 存需求（续跑与界面定位的稳定键），消歧阶段用 `submit_course_title` 推断 `domain.title`（2–24 字，工具层校验），侧栏/快照显示 `title`；续跑仅在已有 `title` 时跳过消歧 |
| 线① 迷你评测集（P5 收尾） | 2026-10-09：`eval/mini.toml`（16 条真实 query + 4 条自建留出题）+ `ariadne eval`（指标三态计引用 / 规格覆盖 / 计划完成度 / token / 墙钟；`--grade` rubric 评分员强制产证；`--no-fanout` 基线 + `--baseline` 对照差值）。**联网实跑留给用户** |
| 线② 交流线 | 主干陪伴 agent（四表快照 + 记忆层 digest 喂上下文）+ **树状支线**（岔路物理隔离、折叠摘要回流主干） |
| 线② 主干学习 | 2026-10-13：学习在主干按当前位置推进（`chat/learn.rs`：本节规格注入 + 模型视野按收束地板裁剪）；「开始某节 / 下一节」= **换节收束**（`chat/section.rs` + `chat/converge/`：收束点=有叶的支，叶→支→干逐级提炼，收完才开新节）；`path_state` 当前位置落**第一章**（根是挂载点、不落位） |
| 线② 流式上屏 | 2026-10-13：正文增量逐字上屏（`run/stream.rs` 的 TeeAdapter 包在适配器外）；换节首轮的等待期用占位卡显示流式尾部与阶段措辞（收束进度出口）。2026-10-18：**等待期显示过程活动**（思考增量 + 每一次工具开始/结束；`run/activity.rs` 挂 cos 的 `tools/pre-execute`/`tools/result`，驱动器零改动）——实测前 100 秒只有思考与工具调用、没有正文；轮末由投影接手，步明细折叠行主干轮也给（ADR-0014）；gpui 版已接（`features/conversation/live_activity.rs`） |
| 联网面 | 2026-10-13：Tavily 拆独立 crate `ariadne-tavily`（多 key 轮转）；**无头浏览器渲染**（ADR-0012：chromiumoxide/CDP，`[browser]` 门控，懒加载滚动收敛，渲染失败回退 HTTP 并注明）；`fetch_source` 长正文落盘 `sources/`、上下文只回预览；`crawl` 批量取材（不进台账） |
| 术语治理 5.7 | 认识等级随聊更新 + 前置依赖显式化（未接触前置标「待补」不递归展开）；2026-10-15 **点术语直接问**：没问过→自动发一轮（`chat/term_ask.rs`）并落一张卡；问过（有活跃卡）→凭 `card.creator_branch` 调出那轮完整回答，零 LLM（ADR-0013）；正文内联 chip 已定调不做（2026-11-16） |
| 桌面端（gpui） | 可折叠侧栏 + 四个学习视图（会话 / 知识地图 / 费曼检查 / 生成工作台）+ 设置；右侧「资料」是覆盖式抽屉（概览 / 卡片 / 术语 / 材料）。Tauri 版的写侧工作台、七标签页资料栏与承载量基准已随换壳删除 |
| 渲染架构 5.10 | Tauri 版的双管道与承载量基准（WebView2）已随换壳作废；gpui 版尚未量过承载量 |
| 线③费曼检查 | 用户讲回来 → 邻域清单比对 → 缺的落待补 / 错的记信号 / 讲清了推「已检查」；CLI `check` + 桌面端「费曼检查」视图 |

**验证基线（2026-12-13 实测）**

```bash
cargo test --workspace      # 738 passed / 0 failed / 4 ignored
                            #   （agent 168 / pipeline 423 / gpui 141 / tavily 4 / cli 2）
cargo clippy --workspace --all-targets -- -D warnings   # 干净
cargo fmt -p ariadne-agent -p ariadne-pipeline -p ariadne-cli -p ariadne-gpui -p ariadne-tavily -- --check   # 0 差异
node scripts/check-rust-layers.mjs                       # 通过
```

> 4 个 ignored 是需要联网、真实 key 或本机 Chromium 的测试（`--ignored` 手动跑）。
>
> ⚠️ 这份基线跑在**带本地 cos 补丁**的构建上；分支钉的远端 cos-rs `b7436bc` 不含「系统提示词」
> 与「结束原因」两处修复（见 §4 的第 8、9 条）。干净构建的测试结果还没有人量过。

## 2. 新机器上必须先准备的东西

### 2.1 cos 仓库 —— **不用手动准备**（已是 git 依赖）

根 `Cargo.toml` 的 `[workspace.dependencies]` 用的是 **`git + rev`**：

```toml
cos = { git = "https://github.com/Yoak3n/cos-rs.git", rev = "b7436bc37a9873aafb5d6bb55d2ad0f2b8d514d8", default-features = false, features = ["llm-adapters"] }
```

> （2026-10-09 从 `path = "../cos"` 切换；声明始终只在**根** manifest 一处，成员写
> `cos.workspace = true`。文件里的 `rev` 可能已被更新——**以根 `Cargo.toml` 为准**。）

- 不需要同级目录、不需要手动 `git clone`：`cargo` 自己拉到 `~/.cargo/git/`，版本由
  `Cargo.lock` 锁死到该 commit。
- 升级 cos：改根 `Cargo.toml` 的 `rev` → `cargo update -p cos`（若提示匹配不到包名，用
  `cargo fetch` 重解析即可）。
- 本地联动改 cos（可选）：**用完必须删，绝不提交**（2026-12-13 它被提交后，换机器 cargo
  直接起不来，见 §4 第 8 条）；本机临时加
  `[patch."https://github.com/Yoak3n/cos-rs.git"] cos = { path = "../cos" }`；
  `[patch]` / `[profile]` 只在根 manifest 生效。

> `cargo fmt --all` 的连坐风险随 path 依赖一起消失（cos 源码在 `~/.cargo/git/` 下、
> 不是 workspace 成员）；本仓库仍习惯用
> `cargo fmt -p ariadne-agent -p ariadne-pipeline -p ariadne-cli -p ariadne-gpui -p ariadne-tavily`，只是命令自解释。

**两个 cos 远端别搞混（2026-10-09 实测）**

| 远端 | 内容 | 用途 |
|---|---|---|
| `https://github.com/Yoak3n/cos-rs.git` | **Rust 线**（`crates/`、workspace） | Ariadne 依赖的就是它；`main` = `b7436bc`（2026-12-13；仓库公开，匿名可拉） |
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
`crates/ariadne-pipeline/src/run/config/paths.rs`（设置页保存时写回同一份，Unix 上权限 0600）：
`./ariadne.local.toml` → `../ariadne.local.toml` → 应用数据目录同名文件。

**API key 不走环境变量**——这是用户定的口径，代码里没有 env 通道，别再加。

### 2.3 学习状态（想接着用现在这份数据的话）

这些都在**应用数据目录**下（`run::paths::app_data_dir`：Linux `~/.local/share/ariadne`，
macOS `~/Library/Application Support/ariadne`，Windows `%APPDATA%\ariadne`），同样不在库里：

| 路径 | 是什么 | 不拷的后果 |
|---|---|---|
| `state.db`（+ `-wal` / `-shm`） | 学习状态投影（17 张表） | 空库：先在设置页配好 key 再建课 |
| `chat-<slug>/session.jsonl` | 学习线会话事件流（主干 + 支线的事实源） | 会话树是空的 |
| `check-<slug>.jsonl` | 费曼检查事实源（一次检查一行） | 检查历史丢（库里只剩待补与信号两条投影） |
| `sessions/<slug>/` | 建课线阶段会话（一阶段一会话） | 过程记录没了；续跑按库里的产物走 |
| `research-<slug>/` | 没有课程目录时的资料工作区 | 网页来源正文与用户参考资料没了 |
| `ariadne.local.toml` | 设置页保存的配置 | 回到未配置状态 |

拷贝时**连 `-wal` 一起拷**（WAL 里可能还有没落盘的页）。

## 3. 怎么跑

| 目的 | 命令 |
|---|---|
| 起桌面端 | `cargo run -p ariadne-gpui`（仓库根） |
| CLI 调试台 | `cargo run -p ariadne-cli -- inspect --db <路径>`（`--help` 看全部子命令） |
| 结构检查 | `node scripts/check-rust-layers.mjs` |
| 全量测试 | `cargo test --workspace` |

> gpui 需要 Linux 桌面开发库（Wayland / X11 / 字体 / Mesa）。没有浏览器、没有 Vite；
> 界面验证归用户，不要为了验证去截屏。macOS / Windows 还没有构建验证过。

## 4. 已经踩过的坑（换机器还会遇到）

1. **别用 PowerShell 改本仓库的源码文件**。PS 5.1 按 ANSI 读无 BOM 的 UTF-8，中文源码会变乱码
   （已踩两次）。要改文件用编辑器/编辑工具；`Get-Content` 看到乱码不代表文件坏了。
2. **二进制名**：CLI 是 `ariadne`（`crates/ariadne-cli`），桌面端是 `ariadne-gpui`；
   两个名字不同，不会再互相覆盖。
3. **`runs/` 与 `ariadne.local.toml` 都不进库**（`docs/handoff.md` 之所以存在就是因为这个）。
4. **前端工具链已删除**：`pnpm` / Vite / Vue 不再参与构建；结构检查用
   `node scripts/check-rust-layers.mjs`（零依赖，不需要 `npm install`）。
5. **gpui 构建依赖系统库**：换机器先装 Linux 桌面开发包（见
   [development.md](development.md) 的「环境要求」），否则编译在 `gpui-pre-linux` 处失败。
6. **改 Rust 后要重启 `cargo run -p ariadne-gpui`** 才生效，进行中的一轮对话会断。
7. **`db-schema.sql` 是唯一 schema 来源**（`include_str!` 进代码）。加列 / 删列必须登记进
   `crates/ariadne-pipeline/src/db/schema.rs` 的 `ADDED_COLUMNS` / `DROPPED_COLUMNS`，否则
   老库一 SELECT 新列就炸；动现有库之前先备份。
8. **把 cos 指到本机路径的 `[patch]` 段绝不提交**（2026-12-13 实测）。它一旦进了提交，别的
   机器上 cargo 读清单就退出（`patch location … does not contain packages matching cos`），
   CI 也一样，`Cargo.lock` 还会被按本地路径锁住。联动 cos 的正确顺序：**先把 cos-rs 的改动
   提交并推上远端 → 删掉 `[patch]` → 把 `rev` 指到新提交 → `cargo update -p cos` → 重跑全套**。
9. **cos-rs 的本地改动不进远端 = 干净构建缺修复**。cos 的 OpenAI 适配器要把 `LlmRequest.system`
   翻译成 messages 里的 system 消息，否则提示词整段静默丢失；Ariadne 的驱动只填这个字段
   （`crates/ariadne-agent/src/driver/turn.rs`）。修在 cos 里的东西不推上去，发出去的程序就是
   坏的，而本机测试全绿、发现不了。
10. **配置文件按当前目录找**（`./` → `../` → 应用数据目录）：从仓库根启动，设置页改的是仓库里
    那份；从别处启动改的是应用数据目录那份。
11. **桌面端没有应用日志**：错误只打到 stderr，排查时从终端启动看输出。

## 5. 接下来可以做的（2026-12-13）

已定：合并 `gpui` 进 `main`；尽量适配多平台；仓库可以公开；不做 AUR，只在 GitHub Release 发通用包。

- **合并前**：cos-rs 的两处修复推上远端并撤掉 `[patch]`（§4 第 8、9 条）→ 提交工作区改动 →
  gpui 的依赖从 crate 清单上移到根 `[workspace.dependencies]` → CI 在这套代码上跑绿一次
  （此前全仓库只在 `main` 上跑过一次且失败）。
- **公开前**：⚠️ 真 Tavily key 曾以测试样例形式进了 36 个提交的 `gpui` 历史（`dev` 分支当前
  文件里是明文；仓库已转公开）。2026-12-13 决定：**作废该 key 即止**，不清理历史（历史里留下
  的是失效值）、仓库保持公开。许可证已就位；发布按 `release.yml` 走。
- **分发前**：release 构建已验证（`lto + strip`，桌面端 58 MB / CLI 22 MB）；OpenSSL 已静态链入，
  不再绑目标机的 libssl；剩 Linux 通用包在旧 glibc 环境构建（`release.yml` 用 bullseye 容器，
  首次跑尚未验证）、macOS / Windows 的编译检查（CI 矩阵）、日志与崩溃兜底、首次使用引导。

## 6. 关键决策速查（改代码前值得知道的）

| 决策 | 要点 |
|---|---|
| 存储 DAG，呈现树 | 底层存概念节点 + 依赖边（DAG）；默认视图渲染成树，依赖关系是**可开关的叠加层** |
| 呈现树顺序 | = 手排优先，否则**生成顺序**（`ORDER BY sort_index IS NULL, sort_index, created_at, id`）。**不要**按标签排——中文码点序会把「语言核心」排到中间。见 `docs/framework.md` |
| 依赖边怎么显示 | **一次只看一个概念**：卡片上出直接前置 / 相关的 chip（带一句为什么，点击在地图内跳转）；不提供「全部画出」（跨分支的边必糊） |
| 校验器分层 | **只拒「写了但写错」，不拒「没写」**——新增可选字段为空必须放行 |
| 硬约束靠工具层 | 提示词只引导；「先自查再交正文」的清单放**任务消息层**（写进 system 段会被系统性无视） |
| 删除语义 | 一切皆 `retire`（`retired_at` + `retire_reason`），可恢复；唯一的硬删除是课程级删除（ADR-0017） |
| cos 可以改 | 通用能力进 cos，领域专用留 Ariadne；不把 cos 改成只伺候 Ariadne 的形状 |

## 7. 交接清单（打勾用）

- [ ] `git clone https://github.com/Yoak3n/Ariadne.git`（公开前需要权限）
- [ ] cos 不需要手动 clone（`git + rev` 依赖，cargo 自取；见 §2.1）
- [ ] 装 Linux 桌面开发库（gpui 的 Wayland / X11 / 字体 / Mesa）
- [ ] 重建 `ariadne.local.toml`（api_key），或在桌面端设置页填写
- [ ] （可选）拷应用数据目录（`state.db` 连 `-wal`、`chat-<slug>/`、`check-<slug>.jsonl`）
- [ ] §1 的验证基线全绿（4 个 ignored 是联网 / Chromium 测试）
