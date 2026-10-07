/**
 * 纯函数：同级拖拽排序的落点判定。
 *
 * 与 `tree.ts::siblingPosition` 同一口径：**顺序的真值在 Rust 侧**（`list_nodes` 的
 * ORDER BY），`nodes` 的数组顺序就是呈现顺序；这里只判「这次拖拽合不合法、
 * 落位该插到谁前面」，不发明第二套排序规则。
 *
 * 只认兄弟：跨父拖拽不是排序而是「挪位」，那条路有显式表单（`NodeActions` 的挪位），
 * 不在这里偷偷做第二遍——所以落点判定只比较 `parent_id`。
 */

import type { NodeRow } from "../../../shared/types";

/** 同一父下的兄弟（保持 `nodes` 里的呈现顺序）。 */
export function siblingsOf(nodes: NodeRow[], nodeId: string): NodeRow[] {
  const self = nodes.find((n) => n.id === nodeId);
  if (!self) return [];
  return nodes.filter((n) => n.parent_id === self.parent_id);
}

/** 落点是否合法：不是自己、且是同一个父下的兄弟。 */
export function canDropOn(nodes: NodeRow[], dragId: string, targetId: string): boolean {
  if (!dragId || dragId === targetId) return false;
  const drag = nodes.find((n) => n.id === dragId);
  const target = nodes.find((n) => n.id === targetId);
  if (!drag || !target) return false;
  return drag.parent_id === target.parent_id;
}

/**
 * 落点 → 「插到谁前面」的 `beforeId`（Rust 侧 `move_sibling_before` 的参数）。
 *
 * - 落在目标**上半** → 插到目标前面（`beforeId = targetId`）
 * - 落在目标**下半** → 插到目标后面（`beforeId` = 目标的下一个兄弟；没有则 `null` = 末尾）
 * - 落点不合法 → `undefined`（调用方据此显示禁止光标、不发 IPC）
 *
 * `beforeId` 可能与 `dragId` 相同（例如「把 B 拖到 A 下面」而 B 本来就紧随 A）——
 * 这是**原地落位**，Rust 侧会返回 `false`，调用方据此省掉一次往返。
 */
export function dropBeforeId(
  nodes: NodeRow[],
  dragId: string,
  targetId: string,
  below: boolean,
): string | null | undefined {
  if (!canDropOn(nodes, dragId, targetId)) return undefined;
  if (!below) return targetId;
  const siblings = siblingsOf(nodes, dragId);
  const at = siblings.findIndex((n) => n.id === targetId);
  return siblings[at + 1]?.id ?? null;
}
