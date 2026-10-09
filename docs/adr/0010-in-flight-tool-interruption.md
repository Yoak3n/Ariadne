# ADR-0010：在途工具打断——协作取消信号 + 宽限后硬弃

- 状态：已采纳（2026-10-09）
- 相关：[ADR-0009](0009-fanout-and-scope-parent.md)（fan-out 拓扑；其「父取消硬中断」挂账由本篇解决）
  · [docs/handoff.md](../handoff.md) §5 · `crates/ariadne-agent/src/driver/{signal,turn}.rs`
  · `crates/ariadne-pipeline/src/research/fanout.rs`

## 背景

驱动器（`ariadne-loop`，cos-agent-loop 的移植）原先只在 **step 边界**查取消：
`AbortHandle` 是一个被轮询的原子标志，`run_step` 在每次工具调用**之前** `check_abort`。
后果是「取消」在真实的在途工作上没有语义——一次 `fetch_source`、一次 LLM 流式往返、
一次 `spawn_research` 的子 agent 跑批，都要**自然跑完**才轮到下一次检查。

ADR-0009 的 fan-out 把这个问题放大：父取消时，子在途的那一轮要跑完才收束；用户定调
「在途工具应该要支持打断」。（cos 侧的 `AbortSignal` 也只是 `AtomicBool` 轮询，
没有等待原语，等上游不解决问题；自有驱动本来就是我们维护的。）

## 决策

1. **取消通道**：每个 agent 一条 `tokio::sync::watch<bool>`（`AgentCore::cancel_tx`）。
   驱动器在**同一把相位锁下**复位（`wake_driver`）与置位（`LoopAgent::cancel`），
   消除「复位吃掉一次取消」的窗口；拉锯的 `AbortHandle` 继续管轮询，通道管等待。
2. **工具可见的取消信号**：`RunSignal`（cos `Service`）在工厂创建 agent 时注册到
   agent ctx；工具 `ctx.get::<RunSignal>()` 拿到接收端做 `select!` → **协作式收束**。
   `spawn_research` 借此把 `AbortCause::Parent` 传给每个子 agent、并停止派发新子；
   拿不到服务（单测等）＝ 没有取消渠道，按旧行为跑完。
3. **驱动器双保险**：工具执行与取消赛跑；取消先到给一个**宽限窗口**
   （`INTERRUPT_GRACE = 2s`）让工具自行收束，宽限内没回来就**硬弃**——丢弃 future
   （在途 IO 随之一并取消）。**LLM 流式循环同样与取消赛跑**：它才是这条链路里最长的
   在途操作（可能几分钟）。
4. **配对不变量**：硬弃时「已记 `tool/call`、没有结果」的调用（含根本没执行的后续调用）
   一律补**合成 `tool/result`**（`Interrupted` 错误码，内容写清原因）——
   `tool-call-result-pairing` 不允许悬空。
5. **可达性**：桌面端 `research_generate` 持取消标志（研究线 `Params.cancel` →
   `StageSink` → 每次 `run_turn`），新增 `research_cancel` IPC；「研究线」面板有停止按钮。

## 当时排除的方案

- **只在 step 边界查取消（现状）**：在途工具与流式往返完全不可打断——「取消」只是
  排队效果，作为产品语义是半成品，否。
- **直接硬弃、不设宽限**：子 agent 的 `Parent` 收尾与台账回收都会丢；宽限不是宽容，
  是给协作收束的窗口（我们的工具都能在窗口内回来），否。
- **等 cos 暴露 abort 给工具**：cos 的 `AbortSignal` 是纯轮询、无等待原语；在自有
  驱动里做一条 watch 通道成本更低、语义更清楚，否。

## 后果

- 取消有了真实语义：父/用户取消 → 在途 fetch、子跑批、LLM 流被打断，未完成任务
  如实标注（合成结果写明「取消打断」），turn 以 `Aborted` 收束。
- 硬弃路径会丢工具自身的清理逻辑；子 agent 由协作分支（Parent 取消）兜住——
  宽限窗口保证协作分支几乎总是先到，硬弃只是双保险。
- 全局扫描：`ctx.get::<RunSignal>()` 是可选服务，工具不感知取消也能跑（旧行为），
  新增工具想被「停止」打断就接它。
