# ADR-0017：课程级删除是唯一的硬删除

- 状态：已采纳
- 相关：[ADR-0005](0005-retire-not-delete.md) · `crates/ariadne-pipeline/src/db/delete_domain.rs` · `src-tauri/src/core/learning_delete.rs`

## 背景

ADR-0005 规定所有业务行的「删除 = retire」。这对节点 / 术语 / 卡片是对的：它们挂在课程里，
撤下可恢复，事件流还能解释「这条为什么没了」。

但整门课程是**顶层容器**。用户要「删掉这门课、从头再来」时，只 retire 课程行会让同名再生成
复用旧会话 / 资料目录——会话、资料工作区、阶段日志都是按需求名的 slug 落在磁盘上的。
上一轮遇到这个问题时只能手工清 `state.db` 与 `chat-*` / `research-*` / `sessions/` 目录。

## 决策

- 课程级删除是**用户显式动作**：命令 `learning_delete_course`，界面是课程选择器旁的垃圾桶
  + 确认弹窗（折叠态从「更多」菜单进）。
- 删除 = 硬删除该 domain 行及其全部子行（node / edge / source / node_source / term /
  term_prereq / path_state / path_entry / behavior_signal / card / chapter_spec /
  research_plan / research_step），并删除该课程的**应用私有文件**：
  `chat-*` / `check-*.jsonl` / `research-*` / `sessions/<slug>` / 老 `session-*.jsonl`。
- 不动用户选的 `course_dir`（只删它下面的 `.ariadne/research-<slug>`，不碰 `.ariadne/shell`）。
- 同名课程还有别的行时**只删这一行、保留共用文件**——文件按需求名共用，删了会伤到另一门。
- 节点 / 卡片的 retire 语义不变；课程删除不经过回收站。
- 本次不做自动备份与撤销；确认弹窗写明「不可恢复」。

## 当时排除的方案

- **domain 软删除**（加 `retired_at` + 迁移 + 所有读侧过滤）：课程删了但文件还在，同名再生成
  仍会复用旧会话；而且 9 张子表没有 `retired_at`，要做「整门课不可见」得在每一层加过滤。
- **硬删除 + 事件流补一条 `deleted` 事件**：课程级动作不需要重放解释，用户要的就是清空；
  节点 / 卡片仍保留事件流语义。
- **删除前自动打包备份**：确认弹窗已经足够；备份会让删除变慢、占空间，留作以后的可选项。

## 后果

- 课程删除不可恢复（只有用户自己先备份才能找回）。
- 节点 / 卡片仍只 retire；两套语义在界面上分得很清楚（回收站 vs 删除课程）。
- 同名多行是历史遗留（每次 generate 新插一行）；删除按 `domain_id` 精确到行，不按 name。
