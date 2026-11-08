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
| 纯逻辑（无 IO、无 Tauri） | 独立纯函数模块，优先可单测 |
| 文件 / 进程 / 网络 IO | `io` / `store` / `process` 等 |
| `#[tauri::command]` | `src-tauri/src/commands/` 下按领域一个文件 |
| 单元测试 | 同模块 `#[cfg(test)]`，或 `tests.rs` 子模块 |

### 3. Command 只做适配

`#[tauri::command]` 函数只允许：

1. 参数 / 类型转换
2. 从 `AppHandle` 取路径、配置、状态
3. 调用下层逻辑并把结果转成 IPC 类型

禁止在 command 里写业务分支、SQL、文件格式细节。

### 4. 依赖方向（单向）

```
commands/  →  app/  shell/  core/  →  config/  crates/*
```

- `config/` 不得依赖 `app/` `shell/` `core/` `commands/`
- `core/` 不得摸 `app/` `shell/` 的句柄；需要的东西用参数注入
- 需要路径时优先 `&Path` / `PathBuf`，不要为测试逼着构造 `AppHandle`
  （参考 `config::paths::state_db_path_at`）
- `crates/*` 不得依赖 `src-tauri`、Tauri
- core 逻辑不直接摸全局单例；层内进程级句柄允许 `global()`，但**禁止被下层/旁层反向摸**

### 5. 可单测（Rust 端优先）

- 纯函数：解析、校验、路径拼接、树构建 —— 必须能 `cargo test`，不碰 Tauri。
- IO：拆出「算什么」和「读写什么」；读写用 `Path` 注入，临时目录做测试。
- 新 core 模块合入时附带关键路径单测。

## 目标模块图

```
src-tauri/src/
├── lib.rs / main.rs     # 入口，保持极薄
├── app/                 # 组装与生命周期（setup / handle / state / tray / timer）
├── shell/               # 窗口与桌面集成（window / lightweight）
├── core/                # 可单测业务（learning_state；不碰 Tauri 句柄）
├── config/              # 持久化路径（不得依赖 app/shell/core/commands）
└── commands/            # Tauri IPC 薄适配（system / learning / research；含课程修订
                         #   course_revision_plan / apply / course_restart），命令注册表在此

crates/                  # 成员用 glob（`members = ["crates/*", "src-tauri"]`）：加 crate 只建目录、不改清单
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
│       │                #     tool = run_command：课程目录内执行，危险命令先确认）
│       ├── domain/      # 领域工具（门槛在工具层，落库由编排层 flush）：
│       │                #   card / pending / term / view_tree / verdict / evidence /
│       │                #   plan / chapter / graph（submit_graph + finish_graph）/
│       │                #   course_revision（submit_course_revision：只收改动清单）
│       │                #   （各为 contract+store+tool；evidence = fetch_source 抓取台账）
│       │                #   view.rs = DomainView 接缝（形状在此，实现在 pipeline）
│       ├── toolbox.rs   # 按能力（文件 / 只读文件 / 网络）产出工具子集
│       └── profile.rs   # 画像构件：角色 + 提示词段（带显式段序）+ 工具集 → 一个 agent
├── ariadne-tavily/      # Tavily 独立客户端：多 key 轮转负载均衡（429 冷却换 key / 401 作废，
│                        #   key 只以掩码出现；解析留在 agent 的 search.rs，本 crate 只管传输）
├── ariadne-pipeline/    # 领域层：三条线的编排 + 11 张业务表 + 研究三表 + 契约 + 提示词
└── ariadne-cli/         # 交付面（终端）：`ariadne` 二进制——args（clap）/ dispatch /
                          #   generate / import_graph / chat / check / branch /
                          #   inspect / eval；**只做参数适配，不含编排**
    ├── eval/            # 迷你评测集（P5）：mini.toml（~20 条 + 留出题）
    ├── prompts/         # 提示词段（是数据不是代码）：core / gen / trunk / learn / converge / check / eval-grade
    │                    #   + research/（线① 阶段段：clarify 两段 / plan / investigate /
    │                    #     build / spec / deliver；一阶段一文件）
    │                    #   + research/probe.md（线① 的探测子角色段）
    │                    #   + research/revise.md（课程修订角色段：独立步骤，不占阶段表）
    └── src/
        ├── agent/       # ★ 统一装配：assemble_agent（三条线共用）；view.rs = DomainView 实现
        ├── chat/        # 线②：state_digest / trunk（一轮编排 + sediment 落库件）/ session /
        │                #   branch / tree（会话树投影）/
        │                #   learn（主线学习：按当前位置注入规格）/ section（开始某节 / 下一节）/
        │                #   term_ask（术语追问措辞：点了术语、库里没卡时自动发的那一轮）/
        │                #   materials（本节材料：locator + 读取路径，教学段渲染）/
        │                #   converge（换节收束：收束点=有叶的支，叶→支→干逐级提炼）
        ├── check/       # 线③：neighborhood / materials（材料位置 + 验收点 + 判定纪律）/
        │                #   persist / log
        ├── research/    # ★ 线① 编排（与 chat/ check/ 平级）：
        │                #   stages（编排单点：阶段表）/ prepare（输入准备：库/目录/LLM/检索/
        │                #     工作区/参考资料）/ stage_agent（一阶段一会话：
        │                #     sessions/<slug>/<label>.jsonl）/ run / turn /
        │                #   plan（submit_plan 落库）/ investigate（有界循环：一步一会话，
        │                #     第一个未完成 step）/
        │                #   build / spec（分章规格：同形/有序/层级分明）/ resume（续跑路由）/
        │                #   revise（课程修订：digest / task / plan / apply / restart；
        │                #     干跑 + 预览 + 备份后按用户要求改大纲）/
        │                #   budget（三上限熔断）/ task /
        │                #   textbook（主教材骨架 + 材料覆盖门槛）/ title（课程名收尾与兜底）/
        │                #   fanout（spawn_research：预算 + 回收 + scope 接线）/
        │                #   references（用户参考资料：文件/网页/长文本分路摄取 +
        │                #     PDF/Office/EPUB 抽取 + 图片 OCR / 视频字幕尽力解析 +
        │                #     index.md 索引 + manifest 续跑）
        ├── db/          # 14 张表（11 业务 + 计划两表 + chapter_spec）：
        │                #   state（库句柄与生命周期）/ schema（建库与补列）/
        │                #   types / write* / read / util
        ├── graph/       # 图谱契约：types / parse / validate / evidence_gate（证据门槛）/
        │                #   order（教材前序：章 → 其节 → 下一章）
        ├── eval/        # 迷你评测集（P5）：set（评测集）/ metrics（三态计引用等）/
        │                #   grade（rubric 评分员）/ run（跑批 + 报告 + 基线对照）
        ├── run/         # 一次运行的**外壳契约**（三线共用的外围）：
        │                #   stage（阶段词表）/ events（stdout 事件出口 + 订阅投影）/
        │                #   report（收尾报告）/ llm + search（外部服务设置）/
        │                #   paths（课程目录 / 材料工作区解析）/ approval（命令审批类型）
        └── prompts/     # 段常量 / 清单 / 显式段序（数据在 prompts/*.md）
```

> **一条线一个领域模块**：线① `research/`、线② `chat/`、线③ `check/`——编排住在领域层，
> 交付面（`ariadne-cli` / `src-tauri`）在库外，只把参数映射过去。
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

> **二进制重名坑**：`crates/ariadne-cli` 的 `[[bin]] name = "ariadne"` 占用了
> `target/debug/ariadne.exe`（用户对外的 CLI 就叫 `ariadne`，不改）。因此
> `src-tauri` 的**包名必须是 `ariadne-desktop`**。两个包产出同名二进制会互相覆盖：
> 跑一次 `cargo build -p ariadne-cli` 就会把 Tauri 应用的可执行文件换成 CLI，
> 之后 `pnpm tauri dev` 起的是 CLI 并立刻退出（exit code 2）。
> 安装包名由 `tauri.conf.json` 的 `productName` 决定，仍是 Ariadne，不受影响。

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
- **图谱深度**：默认 3 层；只有某个分支内容一层说不清时才细分到第 4 层。上限单点在
  `graph/types.rs::MAX_DEPTH`（生成校验与运行期改挂载共用）；总节点仍 20–40，
  分章规格第 4 层沿用「条目」，课表顺序不变。
- **输入是学习需求，课程名由 agent 推断**：`Params.domain` / `domain.name` 存用户需求
  （续跑与前端定位的稳定键）；消歧阶段用 `submit_course_title` 推断显示名，写
  `domain.title`。UI 显示 `title`，`learning_*` 命令与续跑仍用 `name`。
- 校验器分层原则：**只拒「写了但写错」，不拒「没写」**。新增可选字段为空时必须放行，
  否则新契约会把已跑通的管线卡死。

## 前端（`src/`）——四层，按功能纵切

```
src/
├── App.vue / main.ts   组合根：可以引任何人
├── app/                外壳与装配（AppSidebar / AppearanceMenu / Drawer / Onboarding / useLearningState / views）
├── features/<功能>/     功能纵切，每个功能自成一体：
│   ├── components/       该功能的 UI
│   ├── composables/      该功能的状态与生命周期
│   └── lib/              该功能的纯逻辑
├── shared/             跨功能内核与共用件（types / api / styles / lib / reading / composables / theme）
└── dev/bench/          开发期工具（承载量基准），不是业务
```

**当前功能**：`conversation`（线②会话树+对话）/ `graph`（知识地图）/ `check`（线③费曼检查）
/ `state`（11 表读侧，右侧「资料」抽屉的内容）/ `research`（线① 生成：起跑 + 阶段进展事件流 + 参考资料选择）。

- **依赖方向单向**：`root → app → features → shared`；**shared 是叶子**。
  - 不许**功能之间互相引用**（共用就上移到 `shared/`）；
  - 不许**功能引 app**；
  - 不许**业务引 dev**。
- 这条规则**有检查**：`pnpm check:layers`（`scripts/check-layers.mjs`，零依赖、几十毫秒）。
  改完 import 请跑一次——文档里的规则没人会逐条核对，检查会。它同时把 `@/`、`~/` 这类
  别名判为违规：脚本只认相对导入，别名一旦引入检查就会静默失效，所以宁可报错让人先更新脚本。
- 同一条检查的 Rust 版在「提交与检查」一节（`pnpm check:rust`）。
- 添加新功能 = 在 `features/` 下开一个目录，不要往 `shared/` 里塞（`shared/` 只有
  **被两个以上功能用到**、或**谁都不属于**的东西才进去；它是内核不是杂物间）。
- 功能内部仍按 kind 分文件：类型 / 传输 / 状态（`composables/`）/ 纯逻辑（`lib/`）/ UI（`components/`）。

其余约定：

- 行数软限 **300**、硬限 **500**；`.vue` 大组件按职责拆子组件 / composable。
- **字号 / 间距 / 圆角一律取 `src/shared/styles/tokens.css` 的刻度**，不在组件里写零散数值；
  层级底色只有四档（`--bg` / `--bg-soft` / `--bg-raised` / `--bg-hover`）。
  颜色取 `src/shared/styles/palette.css` 的语义变量（`--accent` / `--ok` / `--info` /
  `--warning` / `--error`），明暗 × 配色由 `src/shared/theme/` 切换；组件里不写死色值。
- **每类信息只有一个「家」**：同一份数据不要在侧栏与主区各列一遍。
- **会话树与对话是同一个视图**（`ConversationCanvas`）：结构（谁挂在谁下面）与内容
  （那轮谈了什么）是同一件事的两面，不要再拆成两个主视图。卡片要带轮数与最近一句。
- 布局是**左侧可折叠导航栏 + 主区**：展开默认 15rem（可拖 12–22rem）/ 收起 3.25rem，窄窗（<1200px）默认收起；
  右侧「资料」仍是**覆盖式抽屉**（缺省 30rem，可拖 20–46rem），只盖主区、不挤压它。
  （原先「导航条 + 左右常驻栏」固定吃掉 733px，画布永远挤——不要再加常驻栏；
  侧栏可折叠是这条约束下的折中，不是回到三栏常驻。）
- 入口 composable（`app/useLearningState.ts`）只做装配与生命周期；取数与渲染分离。
- 纯函数（顺序、摘要格式化）独立可测；禁止在组件里写 IPC 细节。
- `shared/types.ts` 是 Rust `Serialize` 形状的手写镜像：**改 Rust 端字段要同步这里**。
  这条**有检查**：`pnpm check:types`（`scripts/check-types-mirror.mjs`）按名字配对
  interface / struct，**字段名与字段类型两级**双向比对。类型按可归一的写法判定：
  `String→string`、`bool→boolean`、整数→`number`、`Option<T>→T | null`、`Vec<T>→T[]`、
  `HashMap<String,V>→Record<string,V>`；归一化不了的组合只提示不报错（列进「未能判定」）。
  名字不同的镜像在脚本的 `ALIASES` 里登记（`MissingItem→CheckMissing` 等）。
  它上线当天就抓到 `ChatTurn.session_warning`、`Snapshot.current_node_id` 两处真实漂移。
  它仍然**不生成**代码——要彻底消灭漂移得让 TS 从 Rust 生成（见
  [docs/code-organization.md](docs/code-organization.md) 的 B3）。
- 迁移完成后**删除**被替代文件，不留 `xxx-v2` / 旧版保留死文件。

## 重构节奏

1. **拆超长文件**（行为不变）：超 500 行按职责拆开。
2. **清历史分层**：`base/` 这类杂物间迁到目标分层，编译通过即可合。
3. **去 `AppHandle` 耦合**：command 取数，core 收 `Path` / 配置 / trait。
4. **补关键单测**：优先 pure 逻辑与解析 / 校验路径。

每步要求：受影响 crate 的测试全绿（范围见「提交与检查」）；能跑则 `pnpm tauri dev` 冒烟主流程
（窗口、托盘、学习状态首屏）。

禁止一次性大爆炸重写；每个 PR 只做一层 / 一组文件，可独立回滚。

## 提交与检查

- 提交信息：`refactor(rust): …` / `feat(ui): …` / `docs: …`。
- **验证范围跟着改动面走**：每次改动只跑**受影响 crate** 的测试
  （`cargo test -p <改到的 crate>`，如 `-p ariadne-agent -p ariadne-pipeline`），
  不必每次全量。全量 `cargo test --workspace`（仓库根）留给**阶段验收**：一组切片
  做完、或合并进 `main` 之前跑一次全绿；跨 crate 契约变动、影响面不明时按全量处理。
- 动 Rust 后每次：`cargo fmt -p ariadne-agent -p ariadne-pipeline -p ariadne-cli -p ariadne-desktop -- --check`
  + `cargo clippy --workspace --all-targets -- -D warnings`——clippy 覆盖全 workspace 的
  **编译面**，所以测试不必为「还能不能编过」跑全量。
  cos 已是 `git + rev` 依赖（cos-rs，见根 `Cargo.toml`）：源码在 `~/.cargo/git` 下、不是
  workspace 成员，`cargo fmt --all` 不再有连坐风险；上面显式列 `-p` 只为命令自解释。
- **动前端后至少**：`pnpm check:layers`（分层）+ `node_modules/.bin/vue-tsc --noEmit`（类型）
  + `node_modules/.bin/vite build`（构建）。
- **结构检查**：`pnpm check` 一次跑三条零依赖脚本——
  `check-layers.mjs`（前端分层）、`check-rust-layers.mjs`（crate 依赖方向、`graph/` 零 IO、
  `config/` 是叶子、500 行硬限）、`check-types-mirror.mjs`（`shared/types.ts` 与 Rust
  `Serialize` 的字段名 + 字段类型双向比对）。CI（`.github/workflows/ci.yml`）跑同一套命令
  （全量测试也在那里），**合并前**本地要能过同一套。
- 依赖与工具链：新依赖进根 `[workspace.dependencies]`，成员写 `<name>.workspace = true`；
  lint 基线在根 `[workspace.lints]`（成员 `[lints] workspace = true`）；工具链钉在
  `rust-toolchain.toml`。加 lint 规则前先跑一次 clippy，确认零新增告警再提交。
- 动 `src-tauri` 模块路径或前端结构后：更新 [docs/development.md](docs/development.md)
  的目录结构一节，避免文档漂移。

## 已知偏差

- `shell/lightweight.rs` 与 `shell/window/{manager,create}.rs` 仍通过
  `app::handle::Handle::global()` 取 `AppHandle`。diver 的约定只明令禁止
  **core/services 反向摸 app/shell 句柄**，shell→app 属未明令的旁层依赖。
  彻底解法是把 `&AppHandle` 参数化传进窗口层，属独立重构，未在本次偿还。
