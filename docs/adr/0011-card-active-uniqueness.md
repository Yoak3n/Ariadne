# ADR-0011：落卡在库级兜底——同域同概念的「活跃卡」只允许一张

- 状态：已采纳
- 相关：[`docs/db-schema.sql`](../db-schema.sql) 的 `idx_card_domain_concept_active` ·
  `crates/ariadne-pipeline/src/db/{schema.rs,write.rs,edit_card.rs}` ·
  [ADR-0005](0005-retire-not-delete.md)

## 背景

落卡的查重当时只有**一层**：工具层 `write_card` 在**本轮内存**里查（`CardStore::has_concept`）。
跨轮没人管——线② 每轮新建一套仓储（一个画像一个 root），模型在第 2 轮、第 10 轮再落一次
「装饰器」，库里就会有两张同概念卡。落卡判据随之失真：分布统计、状态摘要、
费曼检查的判定对象都会重复。

而 `card` 表当时只有主键与几个 CHECK，**没有任何唯一约束**——「同概念只有一张」这条不变量
在投影层没有兜底，全靠调用方自律。

## 决策

- card 上加**部分**唯一索引：`(domain_id, concept) WHERE retired_at IS NULL`，
  唯一性只约束「活跃」的行。
  - 为什么是部分的：ADR-0005 的 delete = retire 意味着撤下的卡会长期留在表里；
    全表唯一会让「撤下旧卡之后同名再也落不进来」，与 retire 语义直接冲突。
- `flush_cards` 变成**幂等**：`ON CONFLICT(domain_id, concept) WHERE retired_at IS NULL DO NOTHING`，
  并回报 `CardFlush { inserted, skipped }`；调用方（chat 轮末 / research build）把 skipped
  逐条记成 `behavior_signal`——**被库拦下同样要可见**，这是本仓的一贯口径。
- 老库升级**自动修数据**：建索引之前先把「同域同概念的活跃重复卡」退役
  （保留最早的一张，其余进回收站，`retire_reason` 写清与哪张重复）。实现是
  `db/schema.rs::retire_duplicate_active_cards`，在 DDL 批之前执行。
- 恢复撤下卡时，若同概念已有活跃卡 → **拒绝**，理由是人话（先撤哪张由用户定）。

## 当时排除的方案

- **落库前先查一次「库里有没有同概念」**：把不变量押在调用方自律上，多一个调用点就多一次漏，
  查与插之间也没有原子性。约束放进库里，谁也绕不过。
- **迁移时报错、让人手工清理**：用户手上的 `state.db` 一打开就炸，与「回收站、可恢复」的立场不符。
- **迁移时硬删重复卡**：违反 ADR-0005（删除一律是 retire）。
- **保留最新的一张**：改写历史痕迹更多（id 变了、turn 引用会对不上），
  「保留最早的一张」更好解释；要换保留哪张，用户可在回收站里自行恢复。

## 后果

- 老库首次打开会退役若干重复卡（每个域、每个概念只留最早一张）——在回收站可见，
  理由写着「迁移去重：与 … 同概念（保留最早一张）」。
- 恢复一张已撤下卡时可能被拒（同概念已有活跃卡）：这是不变量在工作，不是故障。
- 工具层查重仍在（拦得更早、给模型的报错更具体）；库级约束是第二道，两道都留痕。
- 落卡从「插入即计数」变成「插入 / 跳过两个数」：报告与信号按 `inserted` / `skipped` 分开说。
