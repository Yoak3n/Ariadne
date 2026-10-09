# ADR-0009：fan-out 子 agent 拓扑——每子一独立 root，scope 父子链绑在子侧

- 状态：已采纳（2026-10-09）
- 相关：[docs/research-agents.md](../research-agents.md) §6.7 · [docs/research/05](../research/05-cos-capability-audit.md) §3
  · [docs/handoff.md](../handoff.md) §5.8 · `crates/ariadne-agent/src/driver/scope.rs` ·
  `crates/ariadne-pipeline/src/research/fanout.rs`

## 背景

P5 要给线① 加 fan-out 子 agent（coverage 型取材）。两份文档给的口径各执一半：

- `05 审计`方案 2：**每个子 agent 一个独立装配 root**（复用 `profile::assemble` /
  `assemble_agent`），各自工具面与提示词段——隔离彻底，代价是每子一次装配。
- `handoff` §5.8（用户定调「这种事做一半怎么行」）：**必须接 `bind_scope_parent` 父子链**，
  父经上游 waterfall（`agent/pre-step` / `agent/request` / `tools/pre-execute`）介入子，
  子之间互不感知；在此之前不得宣称事件隔离能力可用。

但 cos 的机制决定了这两条**不能简单同处**：`Registry` 在 fork 之间共享（服务是每
registry 单例——`ToolRegistry` / `PromptSections` 全 root 一份），scope 路由
（`scope_parents` 表 + 监听器 tag admit）只发生在**分发方的那个 registry** 里。
两个独立装配的 root 各有一个 Registry，跨 root 的共享监听器不存在；反之同一 root
里 fork 出多个 agent，工具面与提示词段就互相污染（`profile.rs` 开头的注释原话）。

## 决策

1. 子 agent **各自独立 root 装配**（方案 2 不变，隔离优先）。
2. 父子链**绑在子的 root 上**：`bind_scope_parent("agent:<child>", "agent:<parent>")`；
   父的介入监听器以**父 tag**（`child_root.fork_scoped("agent:<parent>")`）注册进
   子的 registry。子的驱动分发 `target = Key("agent:<child>")` 时路由链 =
   `[child, parent]` → 父监听器被 admit；**事件只向上流**的语义由真链路兑现。
3. 介入面载体 [`ParentScope`](../../../crates/ariadne-agent/src/driver/scope.rs)：
   drop 即自动卸载（cos Fiber 逆序回滚）——介入面寿命 = 子活跃期。
4. 第一版具体策略：`agent/pre-step` 上挂**步数预算**（超限 `Reject`，turn 收束
   `Blocked`）——这就是子 agent 预算的 enforcement 路径；`agent/request` /
   `tools/pre-execute` 的介入面（`on_request` / `on_pre_execute`）机制已挂，策略留待
   需要时再填（拒工具单 / 收敛指令注入都走这两个面）。

## 当时排除的方案

- **同 root fork 子 agent**：`bind_scope_parent` 直接生效，但服务单例使子工具出现在
  父的 schema、子的提示词段替换覆盖父的 system——隔离破产，否。
- **独立 root + 把父监听器留在父 root**：跨 registry 无事件流，绑了等于没绑（这正是
  handoff 点名批评的「机制摆着不接线」），否。
- **父 agent 内 `spawn_research` 返回句柄、后续工具收割**（真异步 fan-out）：需要
  「等待 + 取结果」的有状态句柄管理，第一版收益配不上复杂度；改为**工具内并发等待、
  回收后一次回传**（阻塞型，LLM 调用期间并发度由信号量控制），句柄管理留待真需要
  「边跑边汇总」时再做，否（暂缓）。

## 后果

- `bind_scope_parent` 有了生产调用者，「事件隔离能力可用」可以开始说：整合测钉住
  「预算 0 → LLM 零调用」（父介入面在 step 层真实挡下）。
- **父取消子的传播只到介入面层面**（revoked 后续 step 全拒收）：cos 驱动器的在途
  工具调用不可打断，父取消时子的当前轮会自然跑完才收束；「硬中断」路径待 cos 驱动
  把 abort 暴露给工具后再接（挂账）。
- 子 agent 不落卡（`AgentTools::probe` 无 `write_card`），抓取台账回收时并进父台账，
  `source` 表 flush 才能盖到 content_hash——落库仍只在编排层。
- 迷你评测集（~20 条 + 留出题）属 P5 收尾切片，不在本切片：先固定单 agent 基线。

---

> （2026-10-09 更新）本文「后果」里的挂账——父取消对子的**硬中断**——已由 [ADR-0010](0010-in-flight-tool-interruption.md) 解决。
