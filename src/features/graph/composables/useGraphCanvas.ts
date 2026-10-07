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
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch, type Ref } from "vue";

import { useDependencyFocus } from "./useDependencyFocus";
import { buildGraphModel } from "../lib/graph-model";
import { lodOf, visibleNodes } from "../lib/graph-lod";
import { toFlowEdges } from "../lib/flow-shapes";
import { filterTree, matchTree, pruneTree, tidyLayout } from "../../../shared/lib/mindmap";
import type { EdgeRow, NodeAction, NodeRow } from "../../../shared/types";
import type { CardData } from "../components/NodeCard.vue";

/** 卡片尺寸与间距（布局几何必须与 `NodeCard` 的 CSS 一致，否则会叠）。 */
export const CARD_W = 200;
const GAP_X = CARD_W + 44;
const GAP_Y = 68;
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
  focus: () => string | null;
  onAction: (a: NodeAction) => void;
}

export function useGraphCanvas(deps: GraphCanvasDeps) {
  const { setViewport, viewport: flowViewport, onNodeMouseEnter, onNodeMouseLeave } =
    useVueFlow();

  const size = ref({ w: 800, h: 400 });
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

  const visible = computed(() => {
    const view = {
      x: flowViewport.value.x,
      y: flowViewport.value.y,
      zoom: flowViewport.value.zoom,
    };
    // 两条分支返回**同一个形状**：小图不过滤但也不限层，徽标照样能读 `level`
    if (!big.value) {
      return {
        list: placed.value.map((n) => ({ ...n, detail: true })),
        level: lodOf(view.zoom),
        maxDepth: Number.POSITIVE_INFINITY,
        total: placed.value.length,
      };
    }
    return visibleNodes(placed.value, view, size.value, new Set());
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

  const flowNodes = computed(() =>
    visible.value.list.map((n) => {
      const row = rowById.value.get(n.id);
      const card = model.value.nodes.get(n.id);
      const data: CardData = {
        row: row as NodeRow,
        all: deps.nodes(),
        childCount: card?.childCount ?? 0,
        collapsed: collapsed.value.has(n.id),
        prereqs: prereqLabels.value.get(n.id) ?? [],
        compact: !n.detail,
        // `litSet` 为 null = 没有焦点（全都亮）
        dim: litSet.value !== null && !litSet.value.has(n.id),
        /** 钉住的那张（参考点），给个不能认错的环。 */
        focused: pinnedId.value === n.id,
        onToggle: toggle,
        onPin: pin,
        onAction: deps.onAction,
      };
      return {
        id: n.id,
        type: "card",
        position: { x: n.x, y: n.y },
        data,
        draggable: false,
        selectable: false,
        connectable: false,
      };
    }),
  );

  const flowEdges = computed(() =>
    toFlowEdges(model.value.edges, {
      rendered: new Set(flowNodes.value.map((n) => n.id)),
      focus: focusId.value,
    }),
  );

  /** 记住视口尺寸（裁剪要用真实尺寸，不然裁错一片）。 */
  function syncSize(): void {
    const el = deps.stage.value;
    if (el) size.value = { w: el.clientWidth || 800, h: el.clientHeight || 400 };
  }

  /**
   * 适应窗口：从**布局包围盒**直接算视口，而不是 `fitView()`。
   *
   * 理由：大图启用了视口裁剪，`fitView` 只看得到当前渲染出来的那部分节点，
   * 会越缩越小。包围盒是纯几何，和渲染无关。
   */
  function fit(): void {
    const el = deps.stage.value;
    const l = layout.value;
    if (!el || !l.count) return;
    const w = el.clientWidth || 800;
    const h = el.clientHeight || 400;
    const left = -24;
    const top = -44;
    const right = l.width + CARD_W + 24;
    const bottom = l.height + 44;
    const zoom = Math.max(0.1, Math.min(w / (right - left), h / (bottom - top), 1.1));
    setViewport({
      zoom,
      x: w / 2 - ((left + right) / 2) * zoom,
      y: h / 2 - ((top + bottom) / 2) * zoom,
    });
  }

  /** 把某个节点露出来（展开它的祖先）并居中。 */
  async function reveal(id: string): Promise<void> {
    const next = new Set(collapsed.value);
    let cur = parentById.value.get(id);
    while (cur) {
      next.delete(cur);
      cur = parentById.value.get(cur);
    }
    collapsed.value = next;
    await nextTick();
    await new Promise((r) => requestAnimationFrame(r));
    const p = layout.value.byId.get(id);
    const el = deps.stage.value;
    if (!p || !el) return;
    const zoom = Math.max(flowViewport.value.zoom, 0.8);
    setViewport({
      zoom,
      x: el.clientWidth / 2 - (p.x + CARD_W / 2) * zoom,
      y: el.clientHeight / 2 - p.y * zoom,
    });
  }

  watch(
    () => deps.focus(),
    (id) => {
      if (id) void reveal(id);
    },
  );

  let ro: ResizeObserver | null = null;
  /** 是否已经自动适配过一次窗口。 */
  let fitted = false;

  /**
   * 内容**晚于挂载**到位时补一次适配。
   *
   * 快照是异步读的：挂载那一刻 `nodes` 很可能还是空的，`fit()` 会因 `count === 0`
   * 直接返回——不补这一次，画布就永远停在默认视口（左上角、zoom=1）。
   * 只补**第一次**：之后再自动 fit 就会把用户自己挪好的视角反复拽走。
   */
  watch(
    () => layout.value.count,
    (n) => {
      if (n > 0 && !fitted) {
        fitted = true;
        if (!deps.focus()) void nextTick(fit);
      }
    },
  );

  onMounted(() => {
    syncSize();
    const el = deps.stage.value;
    if (el && typeof ResizeObserver !== "undefined") {
      ro = new ResizeObserver(syncSize);
      ro.observe(el);
    }
    onNodeMouseEnter(({ node }) => {
      depFocus.setHover(String(node.id));
    });
    onNodeMouseLeave(() => {
      depFocus.setHover(null);
    });
    // 挂载时若已经指定了要定位的节点（异步组件刚载入就带着 focus），直接定位；
    // 否则适应窗口。watch 只在**之后**的变化上生效，所以要在这里补一次。
    requestAnimationFrame(() => {
      const id = deps.focus();
      if (id) void reveal(id);
      else if (layout.value.count) {
        fitted = true;
        fit();
      }
    });
  });
  onBeforeUnmount(() => ro?.disconnect());

  return {
    model,
    layout,
    visible,
    flowNodes,
    flowEdges,
    collapsed,
    query,
    big,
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
