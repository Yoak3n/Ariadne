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
 *
 * 注意：这里的「只画」指**不显示**，不是「不注册」。依赖边全部留在边数组里，
 * 由 `DepEdge` 自己根据焦点决定要不要渲染路径——数组稳定，悬停/钉住就不会
 * 触发 Vue Flow 重灌整批边（`setEdges` 会为每条边重建对象）。
 */

import { MarkerType, type Edge } from "@vue-flow/core";

import type { CanvasEdge } from "./graph-model";

/** 渲染一批边需要的选项。 */
export interface EdgeShapeOpts {
  /** 这一帧真正渲染出来的节点（两端缺一就画不出线）。 */
  rendered: ReadonlySet<string>;
}

/** 依赖叠加边的类型名（对应 `GraphCanvas` 的 `#edge-dep` 插槽）。 */
export const DEP_EDGE_TYPE = "dep";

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

    out.push({
      id: e.id,
      source: e.source,
      target: e.target,
      type: DEP_EDGE_TYPE,
      markerEnd: MarkerType.ArrowClosed,
      style: {
        stroke: "var(--warning)",
        strokeWidth: 1.8,
        strokeDasharray: "5 3",
      },
    });
  }
  return out;
}
