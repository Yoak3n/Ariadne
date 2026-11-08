/**
 * 一轮结束后的沉淀计数（轮末提示用）。
 *
 * 投影（`session.jsonl`）里没有这层信息，只能由本轮返回的 `ChatTurn` 带出；
 * 形状住在 `lib/`，`useChatLine` / `useSectionActions` 与右栏共用。
 * 从 `useChatLine` 拆出（那里曾把它与状态混在一个文件里，超了硬限）。
 */
export interface Sediment {
  cards: number;
  pending: number;
  terms: number;
  rejections: number;
  /** 库级拒收触发的自动纠正轮数（0 = 没发生）。 */
  corrections: number;
}
