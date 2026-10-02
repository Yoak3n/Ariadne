/**
 * 画布模型 → Vue Flow 的**边**形状（纯数据转换）。
 *
 * 两条语义在这里分开画，因为它们说的不是一回事：
 * - **骨架边**（呈现树 `parent_id`）：实线，回答「这概念归谁管」
 * - **依赖边**（`edge` 表）：橙色虚线 + 箭头，回答「先学谁」——它治术语爆炸
 *
 * 依赖边默认**只画与焦点卡片相连的那几条**：39 个概念就有 39 条边，
 * 全画出来是横穿整张图的一堆虚线，噪声会盖过骨架本身。
 *
 * 不碰 Vue 响应式、不碰组件类型，所以能直接单测，也方便换渲染后端。
 */

import { MarkerType, type Edge } from "@vue-flow/core";

import type { CanvasEdge } from "./graph-model";

/** 渲染一条边需要的选项。 */
export interface EdgeShapeOpts {
  /** 这一帧真正渲染出来的节点（两端缺一就画不出线）。 */
  rendered: ReadonlySet<string>;
  /** 全画依赖边（否则只画与 `focus` 相连的）。 */
  showAllDeps: boolean;
  /** 当前悬停/选中的节点。 */
  focus: string | null;
}

/** 折成 Vue Flow 的边列表。 */
export function toFlowEdges(edges: CanvasEdge[], opts: EdgeShapeOpts): Edge[] {
  const out: Edge[] = [];
  const focused = opts.focus !== null;
  for (const e of edges) {
    if (!opts.rendered.has(e.source) || !opts.rendered.has(e.target)) continue;
    if (!e.overlay) {
      out.push({
        id: e.id,
        source: e.source,
        target: e.target,
        type: "smoothstep",
        style: { stroke: "var(--line)", strokeWidth: 1.4 },
      });
      continue;
    }
    const touched = opts.focus === e.source || opts.focus === e.target;
    if (!opts.showAllDeps && !touched) continue;
    out.push({
      id: e.id,
      source: e.source,
      target: e.target,
      type: "straight",
      markerEnd: MarkerType.ArrowClosed,
      style: {
        stroke: "var(--warning)",
        // 焦点上的那几条加粗：一眼看出"这个概念的根在哪"
        strokeWidth: touched ? 1.6 : 1,
        strokeDasharray: "4 3",
        opacity: touched ? 1 : focused ? 0.35 : 0.7,
      },
    });
  }
  return out;
}
