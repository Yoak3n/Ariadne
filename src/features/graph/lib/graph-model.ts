/**
 * 图谱 → 画布模型（纯函数）。
 *
 * 设计定的呈现是「**底层存 DAG，默认渲染成树**，依赖关系作可开关的叠加层」：
 * - 骨架走 `parent_id`（呈现树）——初学者读树没有压力
 * - `edge` 表里的依赖边是**叠加层**：它治术语爆炸（「这个概念建立在 X 上，你没接触过」），
 *   默认淡出，要用的时候才亮出来
 *
 * 挂在树上的边和叠加层分开放，因为它们的**语义不同**：前者是「归谁管」，后者是「先学谁」。
 */

import type { EdgeRow, NodeRow } from "../../../shared/types";
import type { TreeLike } from "../../../shared/lib/mindmap";

/** 画布上的卡片内容。 */
export interface CanvasNode {
  id: string;
  label: string;
  lifecycle: string;
  grade: string;
  /** 直接子节点数（折叠时卡片上要写「还藏着 N 个」）。 */
  childCount: number;
}

/** 画布上的一条连线。 */
export interface CanvasEdge {
  id: string;
  source: string;
  target: string;
  /** `tree` = 呈现树骨架；`prereq` / `related` = 叠加层。 */
  kind: string;
  /** 叠加层（依赖边）默认淡出。 */
  overlay: boolean;
}

/** 图谱画布模型。 */
export interface GraphModel {
  roots: TreeLike[];
  nodes: Map<string, CanvasNode>;
  edges: CanvasEdge[];
  /** 两端没落在同一棵树上的依赖边（画不出来，报给用户看）。 */
  dangling: number;
}

/**
 * 由平铺节点 + 依赖边建出画布模型。
 *
 * 父节点缺失的行按根处理——脏数据不该让整屏空掉（和 `buildTree` 同一条原则）。
 */
export function buildGraphModel(nodes: NodeRow[], edges: EdgeRow[]): GraphModel {
  const known = new Map<string, NodeRow>();
  for (const n of nodes) known.set(n.id, n);

  const childCount = new Map<string, number>();
  for (const n of nodes) {
    if (n.parent_id && known.has(n.parent_id)) {
      childCount.set(n.parent_id, (childCount.get(n.parent_id) ?? 0) + 1);
    }
  }

  const canvas = new Map<string, CanvasNode>();
  for (const n of nodes) {
    canvas.set(n.id, {
      id: n.id,
      label: n.label,
      lifecycle: n.lifecycle,
      grade: n.evidence_grade,
      childCount: childCount.get(n.id) ?? 0,
    });
  }

  const roots: TreeLike[] = [];
  const kids = new Map<string, TreeLike[]>();
  for (const n of nodes) {
    const self: TreeLike = { id: n.id, children: [] };
    kids.set(n.id, self.children);
    const parent = n.parent_id && known.has(n.parent_id) ? n.parent_id : null;
    if (parent) {
      const bucket = kids.get(parent);
      if (bucket) bucket.push(self);
    } else {
      roots.push(self);
    }
  }

  const out: CanvasEdge[] = [];
  for (const n of nodes) {
    if (n.parent_id && known.has(n.parent_id)) {
      out.push({ id: `t-${n.parent_id}-${n.id}`, source: n.parent_id, target: n.id, kind: "tree", overlay: false });
    }
  }

  let dangling = 0;
  for (const e of edges) {
    if (!known.has(e.pre_id) || !known.has(e.suc_id)) {
      dangling += 1;
      continue;
    }
    out.push({ id: `d-${e.id}`, source: e.pre_id, target: e.suc_id, kind: e.kind, overlay: true });
  }

  return { roots, nodes: canvas, edges: out, dangling };
}

/** 从画布模型里挑出所有依赖边涉及的概念（「这条边在讲哪个前置」用）。 */
export function prereqOf(edges: EdgeRow[], id: string): EdgeRow[] {
  return edges.filter((e) => e.suc_id === id);
}
