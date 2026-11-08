/**
 * 画布轮卡片的数据形状（由 `useConversationCanvas` 组装，`TurnCard.vue` 渲染）。
 *
 * 类型单独放一个文件：组件只管画（`components/`），形状归 `lib/`——见 AGENTS.md
 * 「功能内部仍按 kind 分文件」。预览文本在这里已经是截断过的。
 */
export interface TurnCardData {
  /** 用户那句（预览）。 */
  user: string | null;
  /** 模型回复（预览）。 */
  reply: string | null;
  /** 结束原因；没有 `turn/end` 时为 null（中断 / 崩溃）。 */
  end: string | null;
  /** 结束细节（中断原因 / 错误文本）。 */
  endDetail: string | null;
  /** 当前选中。 */
  active: boolean;
  /** 在「根 → 当前」这条路径上（高亮用）。 */
  onPath: boolean;
  /** 所属分支键（主干 = `trunk`）；「分支」以它为父。 */
  branch: string;
  /** 本轮最后一个事件的 seq；「分支」以它为分叉点（以这段对话为基）。 */
  seqEnd: number | null;
  /** 本轮耗时（人读文本，如「2 分 0 秒」；没时间戳的旧日志为 null）。 */
  duration: string | null;
  /** 主线（主干）上的轮：卡片样式与支线的轮区分（主干不靠文字标注）。 */
  trunk: boolean;
  /**
   * 中间几步：步数与工具调用次数（支线轮才有；主线轮是 0）。
   *
   * 卡片只放一行入口——明细（思考 / 工具调用与结果）在右侧正文流里折着，
   * 选中这一轮就能看到。
   */
  steps: number;
  tools: number;
  /**
   * 生成中占位：这张卡还没落库，`reply` 是**正在到达的增量**（尾部一段）。
   *
   * 它占的就是真卡片将要出现的那一格，所以真卡片一到就原地换人（见
   * `useConversationCanvas.nextTurnSpot`）。
   */
  generating?: boolean;
  /** 生成中的状态行（收束到第几层 / 正在生成）；缺省即「正在生成」。 */
  status?: string;
  /** 空会话的占位（「第一节会长在这里」）：虚线、不参与业务（没有在跑，故无呼吸点）。 */
  ghost?: boolean;
  /**
   * 这张卡可以「重试本节」：它是**最近一条主干轮**且生成失败。
   *
   * 失败 = 没正常完成（出错 / 中断 / 没有 turn/end），或完成了但一个字正文都没有。
   * 只给最近一条：重试跑的是「当前这一节」，历史失败卡不能把别节的生成再跑一遍。
   * 重试是**原地续跑**同一轮——这一格会就地变成生成中，不在后面另长一张卡。
   */
  retryable: boolean;
  /**
   * 这张卡可以「开分支」：不在生成中，且最近一条主干轮没有失败。
   *
   * 失败轮之后一律收掉所有分支入口（不只失败卡自己）：只要失败轮后面追加了
   * 支线事件，那一轮就无法原地续跑，「重试本节」只能另起一张卡。先重试本节，
   * 收口后再开分支。后端 `branch::open_branch` 有一道同样的门槛。
   */
  branchable: boolean;
}
