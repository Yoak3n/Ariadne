# ADR-0001：三层分工与唯一装配入口

- 状态：已采纳（2026-10-07）
- 相关：[AGENTS.md](../../AGENTS.md) 目标模块图 · [`docs/framework.md`](../framework.md) §三层分工

## 背景

Ariadne 的 agent 能力一开始和领域流程混在同一个 crate 里：驱动器、通用工具、领域工具、
三条线各自的装配代码，以及五阶段管线、11 张表、提示词全挤在一起。
后果是三处装配点（生成线 / 交流线 / 检查线）各写一遍同样的
`anchor + RunConfig + assemble + 建 agent + 替换提示词段`，改一处忘两处。

同时 `view_tree` 这个工具要看领域状态（节点树），而领域状态在库里——
能力层的工具如果直接读库，就会形成「能力层 → 领域层」的反向依赖。

## 决策

1. **切成三层**：`cos`（框架，独立仓库）→ `crates/ariadne-agent`（能力层：驱动 + 通用工具 +
   领域工具 + 画像）→ `crates/ariadne-pipeline`（领域层：三条线编排 + 11 张表 + 契约 + 提示词 + CLI）。
2. **装配只有一个入口**：`ariadne_pipeline::assemble::assemble_agent`。新增一条线只声明
   「本线的提示词段 + 本线的工具面」（`AgentSetup` + `AgentTools`），收尾走 `Assembled::finish()`，
   不得再抄一份接线。
3. **接缝反向声明**：`DomainView` 的形状声明在能力层，实现（`SnapshotView`）留在领域层。
   依赖方向由此保持单向：能力层不知道领域层的存在。

## 当时排除的方案

- **把三条线做成三个独立 crate**：三条线共享 `db` 与 `agent` 装配，拆开后要么互引、要么再抽一层
  共享 crate，收益只有「目录更整齐」。
- **让能力层的 `view_tree` 直接依赖 `db`**：这就是要避免的反向依赖；用它换来的只是少写一个 trait。
- **在装配层理解「哪些段属于哪条线」**：领域语义（线①/②/③ 的角色段）留在领域层，
  装配层只接受一个有序段列表。

## 后果

- 加新线 = 声明 `AgentSetup` + `AgentTools`，不用碰装配实现；`agent/mod.rs` 只做 re-export。
- 能力层可以独立单测（不碰 SQLite、不碰 Tauri）。
- 代价：`AgentSetup` 字段偏多（11 个），新线的作者要读一次它才知道该给什么。
