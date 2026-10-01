/**
 * 纯函数：平铺节点 → 呈现树、分布桶 → 摘要。
 *
 * 不碰 Vue、不碰 IPC，所以能直接单测。
 */

import type { Bucket, NodeRow } from "../types";

/** 呈现树节点。 */
export interface TreeNode {
  node: NodeRow;
  children: TreeNode[];
}

/**
 * 按 `parent_id` 把平铺节点挂成树。
 *
 * 父节点缺失（或指向不存在的行）时按根处理——数据不完整也不该整屏崩掉。
 */
export function buildTree(nodes: NodeRow[]): TreeNode[] {
  const byId = new Map<string, TreeNode>();
  for (const node of nodes) {
    byId.set(node.id, { node, children: [] });
  }

  const roots: TreeNode[] = [];
  for (const node of nodes) {
    const self = byId.get(node.id);
    if (!self) continue;
    const parent = node.parent_id ? byId.get(node.parent_id) : undefined;
    if (parent) {
      parent.children.push(self);
    } else {
      roots.push(self);
    }
  }
  return roots;
}

/** 分布桶 → `key=count key=count` 摘要；空则给占位。 */
export function summarizeBuckets(buckets: Bucket[]): string {
  if (!buckets.length) return "（空）";
  return buckets.map((b) => `${b.key}=${b.count}`).join("  ");
}

/** 概览对象 → `label=count` 列表（表格渲染用）。 */
export function overviewEntries(overview: Record<string, number>): Array<{ key: string; count: number }> {
  return Object.entries(overview).map(([key, count]) => ({ key, count }));
}
