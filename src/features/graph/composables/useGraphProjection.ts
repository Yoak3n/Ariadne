/**
 * 图谱模型 → Vue Flow 的节点/边投影（稳定对象缓存）。
 *
 * 从 `useGraphCanvas.ts` 拆出来的：那边管布局、折叠、视口与挂载；
 * 这里只管「把算好的布局投影成 Vue Flow 认识的东西」。
 *
 * 关键约束：**节点对象按 id 缓存，边数组不依赖焦点**。
 * 平移/缩放/悬停/钉住都不该重建它们——Vue Flow 会把整批节点/边重新灌进 store
 * （`setEdges` 还会为每条边重建对象），那就是整张图重绘的来源。
 * 展示状态（谁亮谁暗、是否紧凑）不在这里，走 `GRAPH_FOCUS` 由卡片/边自己订阅。
 */

import type { Node as FlowNode } from "@vue-flow/core";
import { computed } from "vue";

import { toFlowEdges } from "../lib/flow-shapes";
import type { GraphModel } from "../lib/graph-model";
import type { Layout } from "../../../shared/lib/mindmap";
import type { NodeAction, NodeRow } from "../../../shared/types";
import type { CardData } from "../components/NodeCard.vue";

/** 投影需要的数据与回调（都是 getter：保持响应式，但不替调用方缓存）。 */
export interface GraphProjectionDeps {
  model: () => GraphModel;
  layout: () => Layout;
  /** 行 id → 原始节点行。 */
  rows: () => Map<string, NodeRow>;
  /** 全量节点行（卡片的「挪位」候选要用）。 */
  allNodes: () => NodeRow[];
  collapsed: () => ReadonlySet<string>;
  /** 卡片上「前置 N」的提示。 */
  prereqLabels: () => Map<string, string[]>;
  /** 当前该渲染哪些节点（小图 = 全部；大图 = 裁剪后的集合）。 */
  visible: () => ReadonlyArray<{ id: string }>;
  onToggle: (id: string) => void;
  onPin: (id: string) => void;
  onAction: (a: NodeAction) => void;
}

export function useGraphProjection(deps: GraphProjectionDeps) {
  /**
   * 稳定节点对象：按 id 缓存，只随布局 / 折叠 / 依赖变化重建。
   * 平移、缩放、悬停、钉住都不改这里的东西。
   */
  const nodeById = computed(() => {
    const map = new Map<string, FlowNode<CardData>>();
    const all = deps.allNodes();
    for (const p of deps.layout().list) {
      const row = deps.rows().get(p.id);
      const card = deps.model().nodes.get(p.id);
      if (!row) continue;
      const data: CardData = {
        row,
        all,
        childCount: card?.childCount ?? 0,
        collapsed: deps.collapsed().has(p.id),
        prereqs: deps.prereqLabels().get(p.id) ?? [],
        onToggle: deps.onToggle,
        onPin: deps.onPin,
        onAction: deps.onAction,
      };
      map.set(p.id, {
        id: p.id,
        type: "card",
        position: { x: p.x, y: p.y },
        data,
        draggable: false,
        selectable: false,
        connectable: false,
      });
    }
    return map;
  });

  const flowNodes = computed(() => {
    const out: FlowNode<CardData>[] = [];
    for (const n of deps.visible()) {
      const node = nodeById.value.get(n.id);
      if (node) out.push(node);
    }
    return out;
  });

  const rendered = computed(() => new Set(flowNodes.value.map((n) => n.id)));

  /** 边数组不依赖焦点：依赖叠加边也全部注册，由 `DepEdge` 自己决定画不画。 */
  const flowEdges = computed(() => toFlowEdges(deps.model().edges, { rendered: rendered.value }));

  return { nodeById, flowNodes, flowEdges, rendered };
}
