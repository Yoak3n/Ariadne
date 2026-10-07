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

/** 节点生命周期词表（与 Rust `db::LIFECYCLES` 对齐，顺序即推进方向）。 */
export const LIFECYCLES = ["待补", "学习中", "已检查", "已巩固"] as const;

/** 下一档生命周期；已到顶则返回原值（标记「我懂了」用）。 */
export function nextLifecycle(current: string): string {
  const i = LIFECYCLES.indexOf(current as (typeof LIFECYCLES)[number]);
  if (i < 0) return LIFECYCLES[0];
  return LIFECYCLES[Math.min(i + 1, LIFECYCLES.length - 1)];
}

/**
 * 某节点在同一父下的位置（手排上移/下移用）。
 *
 * 顺序的**真值在 Rust 侧**（`list_nodes` 的 ORDER BY），这里只是照着 `nodes` 的数组
 * 顺序数一遍——前端不要自己发明第二套排序规则，否则「上移」会跳到看不见的地方去。
 * 找不到节点时返回 `{ index: 0, count: 1 }`（当独苗，两个方向都不可动）。
 */
export function siblingPosition(
  nodes: NodeRow[],
  nodeId: string,
): { index: number; count: number } {
  const self = nodes.find((n) => n.id === nodeId);
  if (!self) return { index: 0, count: 1 };
  const siblings = nodes.filter((n) => n.parent_id === self.parent_id);
  const index = siblings.findIndex((n) => n.id === nodeId);
  return { index: index < 0 ? 0 : index, count: siblings.length };
}

/**
 * 可作为某节点新父节点的候选（排除自身与自己的后代，避免成环）。
 *
 * 深度预算交给 Rust 侧判定——前端只做「显然不该出现」的过滤，
 * 免得把业务规则复制一份到这里漂移。
 */
export function parentCandidates(nodes: NodeRow[], nodeId: string): NodeRow[] {
  const childrenOf = new Map<string, string[]>();
  for (const n of nodes) {
    if (!n.parent_id) continue;
    const list = childrenOf.get(n.parent_id) ?? [];
    list.push(n.id);
    childrenOf.set(n.parent_id, list);
  }
  const banned = new Set<string>([nodeId]);
  const stack = [nodeId];
  while (stack.length) {
    const cur = stack.pop()!;
    for (const c of childrenOf.get(cur) ?? []) {
      if (!banned.has(c)) {
        banned.add(c);
        stack.push(c);
      }
    }
  }
  return nodes.filter((n) => !banned.has(n.id));
}
