/**
 * 图谱画布的状态与视口逻辑（组件只负责装配与渲染）。
 *
 * 从 `GraphCanvas.vue` 里拆出来的：那是 408 行，软限 300 行按约定必须按职责拆开。
 * 这里全是「算什么」（布局、LOD、裁剪、视口），组件那边只剩「画什么」。
 *
 * 设计 5.10 的四层防御里，这一层负责三层：
 * 1. 结构性限流：小图全画；大图按缩放档位降级成「只有名字」的紧凑卡 + 视口裁剪
 * 2. 布局算一次：`tidyLayout` 是纯几何，不做每帧物理
 * 3. 视口是纯几何推导（不依赖渲染出来的节点），换渲染后端不用改这里
 *
 * **不自动重排**：每轮对话都会换掉 `snapshot`，跟着 fitView 会把用户的视角反复拽走。
 * 视角是用户的，只有「适应窗口」和从外面定位某个节点时才动。
 */

import { useVueFlow } from "@vue-flow/core";
import { computed, onMounted, provide, ref, type Ref } from "vue";

import { useDependencyFocus } from "./useDependencyFocus";
import { useGraphProjection } from "./useGraphProjection";
import { useGraphViewport } from "./useGraphViewport";
import { buildGraphModel } from "../lib/graph-model";
import { GRAPH_FOCUS } from "../lib/graph-focus";
import { visibleNodes, type LodLevel } from "../lib/graph-lod";
import { GAP_X, GAP_Y } from "../lib/graph-geometry";
import { filterTree, matchTree, pruneTree, tidyLayout } from "../../../shared/lib/mindmap";
import type { EdgeRow, NodeAction, NodeRow } from "../../../shared/types";

/** 超过这么多张卡片才开裁剪与限层；小图全画（少一层间接，少一类 bug）。 */
const CULL_OVER = 300;

/** LOD 档位的中文名（面板上给用户看，别露 `branch/cluster/node/detail` 这种内部词）。 */
export const LOD_LABEL: Record<string, string> = {
  branch: "分支视图",
  cluster: "聚合视图",
  node: "节点视图",
  detail: "细节视图",
};

/** 组件要提供的东西（模板 ref 与取数都在组件那边）。 */
export interface GraphCanvasDeps {
  /** 画布舞台元素（裁剪与 `fit` 都要真实尺寸）。 */
  stage: Ref<HTMLElement | null>;
  nodes: () => NodeRow[];
  edges: () => EdgeRow[];
  onAction: (a: NodeAction) => void;
}

export function useGraphCanvas(deps: GraphCanvasDeps) {
  const { onNodeMouseEnter, onNodeMouseLeave } = useVueFlow();

  const collapsed = ref<ReadonlySet<string>>(new Set());
  const query = ref("");

  const model = computed(() => buildGraphModel(deps.nodes(), deps.edges()));
  const rowById = computed(() => new Map(deps.nodes().map((n) => [n.id, n])));

  /** 依赖焦点（悬停/钉住、该亮的集合、底栏清单）：见 `useDependencyFocus.ts`。 */
  const depFocus = useDependencyFocus({
    edges: () => model.value.edges,
    labelOf: (id) => rowById.value.get(id)?.label,
  });
  const { pinnedId, focusId, pin, litSet, prereqLabels, focusDeps } = depFocus;

  const parentById = computed(() => {
    const m = new Map<string, string>();
    for (const n of deps.nodes()) {
      if (n.parent_id && rowById.value.has(n.parent_id)) m.set(n.id, n.parent_id);
    }
    return m;
  });

  /** 过滤 + 折叠后的树（折叠要在布局之前，卡片才会真的往上收）。 */
  const roots = computed(() => {
    const pruned = pruneTree(model.value.roots, collapsed.value);
    const q = query.value.trim();
    if (!q) return pruned;
    return filterTree(
      pruned,
      matchTree(pruned, (id) => (model.value.nodes.get(id)?.label ?? "").includes(q)),
    );
  });

  const layout = computed(() => tidyLayout(roots.value, { gapX: GAP_X, gapY: GAP_Y }));

  /** 已定位的节点（LOD 与裁剪认识的形状）。 */
  const placed = computed(() =>
    layout.value.list.map((p) => {
      const c = model.value.nodes.get(p.id);
      return {
        id: p.id,
        x: p.x,
        y: p.y,
        depth: p.depth,
        label: c?.label ?? p.id,
        summary: c?.lifecycle ?? "",
      };
    }),
  );

  const big = computed(() => placed.value.length > CULL_OVER);

  /** 视口：尺寸、裁剪快照、LOD 档位、适应窗口与定位（见 `useGraphViewport`）。 */
  const { size, cullView, lodLevel, fit, reveal } = useGraphViewport({
    stage: deps.stage,
    layout: () => layout.value,
    parentById: () => parentById.value,
    collapsed,
  });

  /** 低缩放档：卡片只画名字。由缩放档位决定，与单个节点的数据无关。 */
  const compact = computed(() => big.value && lodLevel.value !== "detail");
  provide(GRAPH_FOCUS, { focusId, litSet, pinnedId, compact });

  const visible = computed(() => {
    const list = placed.value;
    // 小图全画：**不读视口**。视口变化只该动 Vue Flow 自己的 transform，
    // 不该让 `flowNodes` 重建——那是「每帧重绘整张图的卡」的根源。
    if (!big.value) {
      return {
        list: list.map((n) => ({ ...n, detail: true })),
        level: "detail" as LodLevel,
        maxDepth: Number.POSITIVE_INFINITY,
        total: list.length,
      };
    }
    return visibleNodes(list, cullView.value, size.value, new Set());
  });

  function toggle(id: string): void {
    const next = new Set(collapsed.value);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    collapsed.value = next;
  }

  /** 空集合 → 全部折叠；已有折叠 → 全部展开（一个按钮两态）。 */
  function foldAll(): void {
    const foldable = new Set(
      deps.nodes().filter((n) => model.value.nodes.get(n.id)?.childCount).map((n) => n.id),
    );
    collapsed.value = collapsed.value.size ? new Set() : foldable;
  }

  /** 模型 → Vue Flow 节点/边（稳定对象缓存，见 `useGraphProjection`）。 */
  const { flowNodes, flowEdges } = useGraphProjection({
    model: () => model.value,
    layout: () => layout.value,
    rows: () => rowById.value,
    allNodes: () => deps.nodes(),
    collapsed: () => collapsed.value,
    prereqLabels: () => prereqLabels.value,
    visible: () => visible.value.list,
    onToggle: toggle,
    onPin: pin,
    onAction: deps.onAction,
  });

  onMounted(() => {
    onNodeMouseEnter(({ node }) => {
      depFocus.setHover(String(node.id));
    });
    onNodeMouseLeave(() => {
      depFocus.setHover(null);
    });
  });

  return {
    model,
    layout,
    visible,
    flowNodes,
    flowEdges,
    collapsed,
    query,
    big,
    /** 实时 LOD 档位（工具条显示用；不参与卡片数据）。 */
    level: lodLevel,
    /** 依赖叠加层的焦点与清单（组件与底栏用）。 */
    focusId,
    pinnedId,
    focusDeps,
    pin,
    toggle,
    foldAll,
    fit,
    reveal,
  };
}
