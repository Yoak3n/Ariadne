# ADR-0003：提示词是数据，且角色段按线分离

- 状态：已采纳
- 相关：[AGENTS.md](../../AGENTS.md) 「提示词是数据，不是代码」 · [`crates/ariadne-pipeline/prompts/manifest.toml`](../../crates/ariadne-pipeline/prompts/manifest.toml)

## 背景

提示词最初写在 Rust 字符串里。问题有两个：

1. 调提示词要改代码、重编译，而且 diff 里混着代码变更；
2. 三条线共用一个 system 前缀时，**角色声明会互相污染**。

第 2 点有实测证据：`core.md` 曾以「你是 Ariadne 的『初始图谱生成 agent』」开头。
交流线的 system 是 `[CORE, TRUNK, state]`，于是主干 agent 拿到两个 `# 角色`，
且**第一个**自称生成 agent——落卡口径与锚点判断都被带偏。

## 决策

- 提示词段是 `crates/ariadne-pipeline/prompts/*.md`，用 `include_str!` 编译期内嵌
  （打包后不依赖外部文件），编排在 `src/prompts/`（段常量 + 清单 + 显式段序刻度）。
- **`core` 段只放真正跨线共用的纪律，不含任何角色声明**；角色段按线分：
  线① `gen`、线② `trunk`、线③ `check`。
- 段清单（有哪些段 / 属于哪条线 / 线内第几段 / 哪段声明角色）落在
  `prompts/manifest.toml`，由 `src/prompts/` 的单测与代码常量、磁盘文件三方交叉校验。
- 需要模型「先自查再交正文」的清单放**任务消息层**（`src/research/task.rs` 的 `stage_task`），
  不放 system 段——写进 system 段会被系统性无视。
- 线① 的阶段段放 `prompts/research/`（一阶段一文件，打开目录即见流程）；
  阶段 → 段的对应关系由 `src/research/stages.rs` 统一应用（编排单点）。

## 当时排除的方案

- **运行时读文件加载提示词**：桌面端打包后路径不可控，且失败点在运行时；
  `include_str!` 把「文件在不在」变成编译期错误。
- **引入模板引擎（tera / jinja）**：只有提示词里有大量可变插值时才值得；
  现在是「段拼接 + 任务消息层」，模板引擎只增加一层渲染失败面。
- **每个提示词段就近放在使用它的模块旁**（swiftide 的做法）：就近改方便，
  但「一眼看全所有段与顺序」没了；对本仓库，段的**顺序可审计**更重要。

## 后果

- 加一个段 = 加 `prompts/x.md` + 在 `manifest.toml` 登记 + 在 `prompts/segments.rs` 注册 `include_str!`；
  漏一步单测就红（`manifest_matches_files_on_disk` / `manifest_ids_match_registered_sections`）。
- 角色污染变成可测的：`each_line_has_continuous_order_and_one_role` 要求每条线恰好一个角色段，
  `core_carries_no_role_so_lines_do_not_cross_contaminate` 要求 core 不含「角色」字样。
