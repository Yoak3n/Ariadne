# ADR-0014：生成中过程上屏——等待期显示思考与工具往返（显示层，不改模型）

- 状态：已采纳（2026-10-18）
- 相关：`crates/ariadne-pipeline/src/run/{activity.rs,stream.rs,activity_tests.rs}` ·
  `crates/ariadne-pipeline/src/chat/trunk/turn.rs` ·
  `src-tauri/src/commands/chat_stream.rs` ·
  `src/features/conversation/{lib/activity.ts,composables/useChatLine.ts,components/ConversationCanvas.vue}` ·
  `src/shared/reading/DocStream.vue` · [`docs/framework.md`](../framework.md) 线② ·
  [ADR-0009](0009-fanout-and-scope-parent.md)（同样的「能用公开面就不改驱动器」取舍）·
  [ADR-0010](0010-in-flight-tool-interruption.md)

## 背景

2026-10-13 实测换节首轮（`session.jsonl` 时间线）：全程 120.3 秒 / 7 步，**前 100 秒
只有思考与工具调用**（思考合计 23,772 字、24 次工具调用：view_tree 探图、mark_term、
mark_pending、write_card），正文 3,077 字只出现在最后一步（19.7 秒）。链路本身是通的
——curl 直连网关会流式分片、`chat://delta` 逐字上屏、`chat://phase` 也到——**是那段时间
根本没有正文可显示**，用户看到的就是一句静止的「正在准备本节」。

当时给了两条路：**A 显示层**（把思考与工具也接上屏）或 **B 行为层**（提示词/任务消息
让模型「先讲后落卡」，压短静默期）。用户 2026-10-18 选 A，并要求：轮末明细保留、
主干轮也渲染（标题措辞沿用现状）。

## 决策

- **等待期显示两样东西**：思考增量（灰字，底部对齐、超出裁顶——永远看得到最新一段）
  与每个工具一行（名字 · 参数预览 · 状态 ✓/✗）。转出是**旁路**：`chat://activity`
  与 `chat://delta` / `chat://phase` 同性质，丢了不影响任何落库。
- **思考由 `TeeAdapter` 转**：它本来就看得见每个分片（`ChunkDelta::Thinking` 此前被丢）。
- **工具往返挂 cos 两个公开事件**，在**装配根**上监听、不改能力层/驱动器一行：
  `tools/pre-execute`（waterfall，只旁听——调 `next()` 原样放行，不改变任何决策）
  与 `tools/result`（emit，结果入账后的实时通知）。接线面
  （`run::activity::ActivityFace`）**drop 即卸载**，调用方拿住到这一轮结束。
- **事实源不变**：活动只在生成期上屏，轮末由会话投影接手；投影里的步明细折叠行
  改为**主干轮也渲染**（此前只给支线轮）——生成期看得见、跑完就抹掉会前后不一。
- **上屏有界**：工具参数在服务端截断（160 字，`write_card` 正文不进事件）；
  思考在前端只留最近 6000 字（全文在轮末投影的折叠行里）。
- **收束阶段不接**：换节的逐级提炼有自己的进度条（`chat://phase`），且它的模型调用
  不走 `TeeAdapter`（`build_adapter`），要接是独立一处。

## 当时排除的方案

- **轮询内存会话日志**（cos REPL / RPC 的做法：`Session::events_after`）：能满足两种信息，
  但要起转发任务 + 游标 + 停表，且与既有 `TeeAdapter` 并存两套机制；挂事件点更短，
  语义也更准（「工具开始」= 真的开始执行，而不是「调用被写了日志」——批量调用时
  后者会一次全写）。
- **给驱动器加 activity 回调**：要动能力层签名（三条线共用的驱动），而 cos 公开事件
  已经够用（同 ADR-0009 的取舍：能用公开面就不改 cos / 驱动器）。
- **思考显示全文**：等待期要看的是「正在想什么」；留全量只让这一块每帧的重排越来越贵，
  屏幕上也放不下。
- **让模型少磨蹭（B 路）**：属于提示词 / 任务消息层的调优，与本条正交；未做。
- **把活动写进会话或库**：它就是等待期显示——事实源（会话事件 + 投影）已经全有，
  再抄一份就是两份真源（同 ADR-0008 的立场）。

## 后果

- 新增 `chat://activity` 事件；前后端各持一份线形状（Rust `run::activity::Activity` /
  TS `lib/activity.ts::parseActivity`），键名有单测钉住（同 `SectionPhase` 的口径）。
- 主干轮的步明细从此上屏（`branch.ts::blocksOfTurn` 的门去掉、`TurnCard` 的
  「N 步 · M 次工具」同步）——这是对 5.10 旧口径（「主线轮不给步明细」）的**修正**，
  不是遗漏。
- 等待期的占位卡（左）与右栏共用同一份 `activity`：**左卡仍只给状态行**，不加当前工具。
- 已知软处：思考是模型的原始自语（不是人话），按原文灰字显示；工具行只给参数预览与
  成败，不给结果正文（结果在轮末投影的折叠行里）。
- 收束阶段仍只有进度条；将来若要给它也接，需在 converge 的调用点单独接。
