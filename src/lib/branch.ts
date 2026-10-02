/**
 * 纯函数：会话树（线②支线）的展平与查找。
 *
 * 不碰 Vue、不碰 IPC。注意与 `lib/tree.ts` 的区别：那个是**知识图谱**的节点树
 * （`parent_id` 平铺挂树），这个是**会话**的分支树（`children` 嵌套投影）——
 * 两棵不同的树，别混用。
 */

import type { BranchNode } from "../types";

/** 展平后的一项：节点 + 缩进深度（供列表渲染）。 */
export interface FlatBranch {
  node: BranchNode;
  depth: number;
}

/** 深度优先展平（**不含主干自身**），带缩进深度。 */
export function flattenBranches(root: BranchNode | null): FlatBranch[] {
  const out: FlatBranch[] = [];
  const walk = (node: BranchNode, depth: number): void => {
    for (const child of node.children) {
      out.push({ node: child, depth });
      walk(child, depth + 1);
    }
  };
  if (root) walk(root, 0);
  return out;
}

/** 按 id 找一条支线；找不到返回 null。 */
export function findBranch(root: BranchNode | null, id: string): BranchNode | null {
  return flattenBranches(root).find((x) => x.node.id === id)?.node ?? null;
}

/** 一条支线的父分支 id（挂在主干下为 null）。 */
export function branchParentId(root: BranchNode | null, id: string): string | null {
  return findBranch(root, id)?.parent ?? null;
}

/** 支线总数（不含主干）。 */
export function countBranches(root: BranchNode | null): number {
  return flattenBranches(root).length;
}

/** 仍在进行中（未折叠）的支线条数。 */
export function openBranchCount(root: BranchNode | null): number {
  return flattenBranches(root).filter((x) => x.node.closed === null).length;
}

/** 一条支线的显示名：`br_1 装饰器`。 */
export function branchTitle(node: BranchNode): string {
  return node.id ? `${node.id} ${node.label}` : node.label;
}
