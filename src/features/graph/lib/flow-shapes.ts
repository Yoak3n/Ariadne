/**
 * 画布模型 → Vue Flow 的**边**形状（纯数据转换）。
 *
 * 两条语义分开画，因为它们说的不是一回事：
 * - **骨架边**（呈现树 `parent_id`）：实线，回答「这概念归谁管」——常驻
 * - **依赖边**（`edge` 表）：橙色虚线 + 箭头，回答「先学谁」——**只画焦点那一个的**
 *
 * 为什么依赖边不能"全画"（这是实测的结论，不是保守）：39 个概念就有 39 条边，
 * 它们是**跨分支**的（变量→控制流、函数→GIL、文件 I/O→日志…），画在树形布局上
 * 必然横穿整张图。开「全部」实测 77 条线糊成一片，用户原话「根本没有可读性」。
 * 所以：一次只讲一个概念的依赖，其余卡片压暗——**可读性来自"同时讲几件事"，
 * 不来自线怎么画**。
 */

import { MarkerType, type Edge } from "@vue-flow/core";

import type { CanvasEdge } from "./graph-model";

/** 渲染一条边需要的选项。 */
export interface EdgeShapeOpts {
  /** 这一帧真正渲染出来的节点（两端缺一就画不出线）。 */
  rendered: ReadonlySet<string>;
  /** 当前焦点（悬停或钉住的节点）；null 时**不画任何依赖边**。 */
  focus: string | null;
}

/** 折成 Vue Flow 的边列表。 */
export function toFlowEdges(edges: CanvasEdge[], opts: EdgeShapeOpts): Edge[] {
  const out: Edge[] = [];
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
    if (!touched) continue;
    out.push({
      id: e.id,
      source: e.source,
      target: e.target,
      type: "straight",
      markerEnd: MarkerType.ArrowClosed,
      label: "前置",
      labelStyle: { fill: "var(--warning)", fontSize: "10px" },
      labelBgStyle: { fill: "var(--bg-soft)", fillOpacity: 0.9 },
      labelBgPadding: [3, 1] as [number, number],
      style: {
        stroke: "var(--warning)",
        strokeWidth: 1.8,
        strokeDasharray: "5 3",
      },
      zIndex: 10,
    });
  }
  return out;
}
