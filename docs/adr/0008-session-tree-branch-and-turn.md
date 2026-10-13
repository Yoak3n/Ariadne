# ADR-0008：会话树 = 分支 + 轮两种节点

- 状态：已采纳（2026-10-08）
- 相关：[AGENTS.md](../../AGENTS.md)「会话树与对话是同一个视图」 · [docs/framework.md](../framework.md) 线② ·
  `crates/ariadne-pipeline/src/chat/` · `cos/crates/cos-session/src/derive.rs`

## 背景

会话树现在的节点是**分支**：一次投影出主干 + 各条支线（`branch_tree()` → `BranchNode`），
一张卡片 = 一条支线，带轮数与最近一句。而目标是**每一轮对话（一次 agent loop 完成）
都能单独作为一张节点卡片来查看**。

同时对话正文是**前端内存态**（`useChatLine` 的 `messages`），事实源 `session.jsonl` 里的
东西从来没有读回来过——重启应用后会话树还在，正文全丢。

「每轮一张卡」不需要改持久化方式，因为文件格式已经按轮切好了：cos 在会话里写了
`turn/start` / `turn/end`，并且 `assistant/message` / `tool/call` / `tool/result` /
`step/start` / `step/end` 每条都带 `turn` + `step`，信封上每条事件都带 `seq` + `branch`。
轮号是**会话内单调、跨分支连续**的（`Session::last_turn()` 取全部 `turn/start|end` 的最大值，
驱动器从它续号）。缺的只是**读侧投影**。

另外分支可以再分支（`branch/open` 带 `parent_branch`），所以「两级」不能理解为树只有两层。

## 决策

1. **节点只有两种**：`branch`（主干 / 一条支线）与 `turn`（一轮）。两种节点交替出现，
   树深不限。
2. **轮是投影，不是新实体**：按 `(branch, turn)` 对事件分组即可得到一轮的全部内容。
   事实源仍是 `chat-<领域>/session.jsonl`，**不新增表、不改写入路径**。
3. **子分支挂在它分叉的那一轮下**，不是挂在父分支节点下。`fork_seq` 是父分支 seq 空间里的
   分叉点（`ancestry` 拿它当 `event.seq <= upper` 的上界），因此：
   - `fork_seq` 落在父分支某一轮的 `[turn/start.seq, turn/end.seq]` 内 → 挂**那一轮**；
   - `fork_seq` 在**最后一轮之后**，或落在两轮之间的空档 → 挂**它前面那一轮**（地板规则）。
     这不是边角情况：「在当前位置末尾开一条支线」取的 `fork_seq` 是会话最后一个事件的 seq，
     而它常常是**上一条支线的开启事件**，不属于任何一轮；挂到「第一轮之前」会让它在画布上
     比同级支线高出一整行（主干自身那行），看着像嵌套（2026-10-13 用户实报，
     判据在 `chat/tree.rs::project`）；
   - `fork_seq == 0`（空会话就岔了）或落在**第一轮之前** → 挂**父分支节点**下，
     排在第一轮之前。
4. **排序**：同一父节点下，轮按 `turn` 号升序；子分支按 `fork_seq` 插在它分叉的那一轮之后
   （等于物理日志顺序）；同级多条支线按开岔顺序（`branch_tree()` 的 `children` 已是这个序）。
5. **轮号不显示**，`turn` 号只作内部键（`br_1#t5` / `trunk#t2`）与排序依据。
6. **首屏默认呈现结构与层级**：分支、轮、以及谁挂在谁下面必须一眼可见。
7. **一张轮卡片 = 一轮对话的内容**（用户消息 + 模型回复 + 这轮的结束状态），
   不是单方摘录。卡片怎么排版（几行、截断、展开区）不在本决策内。
8. **不需要摘要**。卡片承载的就是这一轮的对话本身；哪天真在别处顺带生成了摘要
   （例如折叠支线的 `BranchClose` 已经带一条），那也只是可选补充，不构成依赖，
   本决策不为它做任何基建。

## 当时排除的方案

- **只做一级（轮直接平铺，不要分支节点）**：丢掉「分支再分支」的层级；
  层级关系必须直接可见，是这次设计的硬要求。
- **沿用现状的消息数组下标当轮号**（`branch.ts::turnRanges`）：与日志里真实的 `turn` 号对不上，
  会出现两套「第 N 轮」。轮号既然不显示，就统一用日志的，内部键也用它。
- **把摘要做成卡片标题的必需品**（专用存储 + 水位 + 逐层向上 rollup + 专用 LLM 调用）：
  卡片承载的是对话本身，为标题引入一份存储和每次开新轮的开销不成比例。
- **每轮结束立刻总结**：支线里连说几轮会触发一串 LLM 调用；而且没有这个必要。

## 后果

- 读侧新增：`chat/` 下一个纯函数投影（事件 → 两种节点的树；分支骨架复用
  `cos::session::branch_tree()`，自己只负责切轮与定位插点，可单测）；
  `ChatTurn` 补 `turn`（前端发完要能聚焦新卡片）；IPC `learning_session_turns`；
  `shared/types.ts` 加镜像 interface（受 `pnpm check:types` 双向字段比对）。
- 把消息归到轮上的两个确定性依据（已核实，实现时照抄即可）：
  `user/message` 写在 `step/start` **之后**（`cos-agent-loop` 先 append `StepStart`
  再逐条 append `UserMessage`），所以它落在本轮的 `[turn/start.seq, turn/end.seq]` 里，
  按轮分组不会漏；轮号全局单调，支线里会跳号。
- 前端：`buildBranchModel` 扩成产出两种卡（`TreeLike` 只认 `id + children`，tidy 布局不用改）；
  `BranchCard.vue` 旁加 `TurnCard.vue`；`useConversationCanvas` 的 `GHOST_ID` 占位卡要重想；
  `ChatMessage` 内存态退役——**顺带修掉「重启后正文丢失」**。
- `card.creator_turn` 已经是**全局轮号**（驱动器把 loop 的 turn 灌进 `ToolRun`），
  所以「这轮落了哪些卡」可以直接 join 到轮上，不用新字段。
- 一个要记住的坑：**摘要不要写成 `Custom` 事件塞进 `session.jsonl`**。`Custom` 是 surface
  事件（`cos-session::derive` 的 `surface()`），会进 `derive_messages()` → 污染下一轮模型请求，
  也会改变 `model-visible-iff-logged` 不变量的取样口径。将来真要存摘要，得另找地方。

## 待定

- `path_entry`（待补）与 `term` 目前不带轮号，轮卡片上的沉淀计数只能先给卡片数；
  要补齐得走 schema 变更（现在只有 `ADDED_COLUMNS` 补列这一条路）。
- 摘要要不要做、从哪来、放哪——不在本决策内，做的时候再说。
