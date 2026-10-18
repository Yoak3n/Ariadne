/**
 * 会话画布布局：**主干竖着长，分支往右岔**（对话是时间线，不是导图）。
 *
 * 与知识图谱刻意不同：图谱用 `shared/lib/mindmap` 的 XMind 式横向布局（根在左、
 * 一层一条竖带）；会话树是「一条主干 + 从各轮岔出去的支线」——横着长会让主干
 * 读起来像一堆从主干上岔出去的分支。这里按树干来：
 *
 * - **列（x）= 分支层级**：主干第 0 列；某一轮岔出的支线落在它右边一列；再岔再往右。
 * - **行（y）= 轮的全局轮号**：时间往下走（第 1 轮在最上）。同一列里轮号唯一，
 *   天然不重叠（两条不同支线的轮不会同号）。
 *
 * 只给**轮**定位：分支不落卡片（一张卡 = 一轮对话），层级靠列与分叉的连线表达；
 * 空支线（还没有轮）因此不占任何格子，**也不占列**（占列＝给后面的兄弟支线留一整列空气）。
 *
 * 主干因此是一条竖线，支线是右侧的平行竖线——轮之间「往下接」的连线在
 * `useConversationCanvas` 的边里（链式），这里只算坐标。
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
  x: number;
  y: number;
  /** 所在列（分支层级；主干 = 0）。 */
  col: number;
  /** 所在行（轮的全局轮号）。 */
  row: number;
}

/** 列间距（卡片之间的留白）。对外：生成中的占位卡要落在「右边一列」。 */
export const COL_GAP = 44;
/** 行间距（卡片之间的留白）。对外：生成中的占位卡要落在「下一行」上。 */
export const ROW_GAP = 28;

/** 这棵子树里有没有轮（**没有就不占列**——空支线占着列，它后面的兄弟支线会被整列空气推开）。 */
function hasTurns(node: SessionNode): boolean {
  if (node.kind === "turn") return true;
  return node.children.some(hasTurns);
}

/** 由会话树算出竖向布局（主干在左上，时间往下）。 */
export function conversationLayout(
  root: SessionNode | null,
  { cardW, cardH }: ConversationLayoutOpts,
): Placed[] {
  const colStep = cardW + COL_GAP;
  const rowStep = cardH + ROW_GAP;
  const list: Placed[] = [];

  function walk(node: SessionNode, col: number, row: number): void {
    // 只给轮定位：分支不落卡片，它的轮各占自己轮号的行（列由上面的递归定）
    if (node.kind === "turn") {
      list.push({ id: node.id, x: col * colStep, y: row * rowStep, col, row });
    }
    if (node.kind === "branch") {
      // 轮：行 = 轮号（全局单调），列不变——主干 / 支线各自竖成一条线
      let last = row;
      let orphanCol = col + 1;
      for (const child of node.children) {
        if (child.kind === "turn") {
          const childRow = child.turn ?? last + 1;
          last = childRow;
          walk(child, col, childRow);
        } else {
          // 定位不到分叉轮的支线（fork_seq=0）：贴着父分支、按开岔顺序往右让开；
          // 一条轮都没有的支线直接跳过（不占列）
          if (!hasTurns(child)) continue;
          walk(child, orphanCol, row);
          orphanCol += 1;
        }
      }
    } else {
      // 某一轮岔出的支线：坐在这轮的行上、右移一列；同一轮岔出多条就依次再右；
      // 没有轮的支线不占列（同「空支线不占格子」的口径）
      let forkCol = col + 1;
      for (const child of node.children) {
        if (!hasTurns(child)) continue;
        walk(child, forkCol, row);
        forkCol += 1;
      }
    }
  }

  if (root) walk(root, 0, 0);
  return list;
}
