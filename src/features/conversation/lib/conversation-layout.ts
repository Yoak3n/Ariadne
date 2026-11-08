/**
 * 会话画布布局：**主干竖着长，分支左右岔**（对话是时间线，不是导图）。
 *
 * 与知识图谱刻意不同：图谱用 `shared/lib/mindmap` 的 XMind 式横向布局（根在左、
 * 一层一条竖带）；会话树是「一条主干 + 从各轮岔出去的支线」。这里按树干来：
 *
 * - **列（x）= 分支层级**：主干在第 0 列；主干的支线**左右交替**（先右后左、再右再左），
 *   支线的支线往**自己那一侧**再外扩——两侧都用起来，画布不至于单边越拉越宽。
 *   同一侧就近找第一个空列（空 = 还没有任何链占着）。列号可为负（左侧支线），
 *   视口适配按包围盒的最小值补偿（见 `useCanvasViewport`）。
 * - **行（y）= 链内序号**：主干从第 1 行起往下排；每条支线的轮从**它分叉那一行的下一行**
 *   开始往下排。纵向仍有时间感（越往下越晚），但**不使用全局轮号**——否则一条后创建、
 *   却从早期那一轮分出的支线，会被自己的全局轮号甩到很远的下方（用户 2026-10-19 明确要求：
 *   全局轮号不应该影响布局）。同一列里的行号按序唯一，天然不重叠。
 *
 * 只给**轮**定位：分支不落卡片（一张卡 = 一轮对话），层级靠列与分叉的连线表达；
 * 空支线（还没有轮）因此不占任何格子，**也不占列**（占列＝给后面的兄弟支线留一整列空气）。
 *
 * 纯函数：不碰 Vue、不碰 IPC，输入投影树输出坐标。
 */

import type { SessionNode } from "../../../shared/types";

/** 布局输入：卡片尺寸（与画布共用同一份常量）。 */
export interface ConversationLayoutOpts {
  /** 卡片宽度。 */
  cardW: number;
  /** 卡片高度。 */
  cardH: number;
}

/** 一个已定位的节点。 */
export interface Placed {
  /** 节点键（分支键或轮键）。 */
  id: string;
  /** 坐标（左侧支线的 x 为负——调用方按包围盒最小值补偿）。 */
  x: number;
  y: number;
  /** 所在列（分支层级；主干 = 0，左侧支线为负）。 */
  col: number;
  /** 所在行（链内序号：主干 / 每条支线各自从 1 起往下排，不是全局轮号）。 */
  row: number;
}

/** 列间距（卡片之间的留白）。对外：生成中的占位卡要落在「右边一列」。 */
export const COL_GAP = 44;
/** 行间距（卡片之间的留白）。对外：生成中的占位卡要落在「下一行」上。 */
export const ROW_GAP = 28;

/** 这棵子树里有没有轮（**没有就不占列**——空支线占着列，它后面的兄弟支线会被整列空气推开）。 */
export function hasTurns(node: SessionNode): boolean {
  if (node.kind === "turn") return true;
  return node.children.some(hasTurns);
}

/**
 * 下一条支线占哪一列：**主干两侧交替，支线的支线往自己那一侧外扩**。
 *
 * `index` 是它在父节点（父轮或父分支）的**有轮的**孩子里的顺序（0 起）——
 * 与 `conversationLayout` 的调用顺序同一口径，所以生成中的占位卡能提前算出同一列
 * （见 `useConversationCanvas` 的 `pendingSpot`）。
 *
 * `used` 是已占用的列（主干恒占 0）；纯函数，不改 `used`。
 */
export function nextBranchCol(parentCol: number, index: number, used: Set<number>): number {
  const toRight = parentCol === 0 ? index % 2 === 0 : parentCol > 0;
  for (let step = 1; ; step += 1) {
    const candidate = parentCol + (toRight ? step : -step);
    if (!used.has(candidate)) return candidate;
  }
}

/** 由会话树算出竖向布局（主干在左上，时间往下）。 */
export function conversationLayout(
  root: SessionNode | null,
  { cardW, cardH }: ConversationLayoutOpts,
): Placed[] {
  const colStep = cardW + COL_GAP;
  const rowStep = cardH + ROW_GAP;
  const list: Placed[] = [];
  /** 已占用的列：主干恒占第 0 列。 */
  const used = new Set<number>([0]);

  /** 分一条支线的列（占住它，后续支线让开）。 */
  const allocate = (parentCol: number, index: number): number => {
    const col = nextBranchCol(parentCol, index, used);
    used.add(col);
    return col;
  };

  function walk(node: SessionNode, col: number, row: number): void {
    // 只给轮定位：分支不落卡片，它的轮各占自己轮号的行（列由上面的递归定）
    if (node.kind === "turn") {
      list.push({ id: node.id, x: col * colStep, y: row * rowStep, col, row });
    }
    if (node.kind === "branch") {
      // 本分支的轮：**从进入这一层的下一行开始顺序往下排**（链内序号，不用全局轮号）
      let nextRow = row + 1;
      let index = 0;
      for (const child of node.children) {
        if (child.kind === "turn") {
          walk(child, col, nextRow);
          nextRow += 1;
          continue;
        }
        // 定位不到分叉轮的支线（fork_seq=0）：贴着父分支、按开岔顺序左右让开；
        // 一条轮都没有的支线直接跳过（不占列）
        if (!hasTurns(child)) continue;
        walk(child, allocate(col, index), row);
        index += 1;
      }
    } else {
      // 某一轮岔出的支线：坐在这轮的行上、按「主干交替 / 支线外扩」分列。
      let index = 0;
      for (const child of node.children) {
        if (!hasTurns(child)) continue;
        walk(child, allocate(col, index), row);
        index += 1;
      }
    }
  }

  if (root) walk(root, 0, 0);
  return list;
}
