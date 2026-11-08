/**
 * 图谱画布的视口：尺寸、裁剪快照、LOD 档位、适应窗口、定位节点。
 *
 * 从 `useGraphCanvas.ts` 拆出来的：那边管图与布局，这里管「镜头」。
 *
 * 两条性能约束写在这里：
 * 1. `visible` 只在**大图**时读裁剪快照；快照按 128px / 2% 缩放才更新一次，
 *    不跟着指针帧率重算（小图连快照都不读，见 `useGraphCanvas`）。
 * 2. 视口变化只通过 Vue Flow 自己的 transform 生效，绝不触发节点/边重建。
 */

import { useVueFlow } from "@vue-flow/core";
import {
  nextTick,
  onBeforeUnmount,
  onMounted,
  ref,
  shallowRef,
  watch,
  type Ref,
} from "vue";

import { CARD_W } from "../lib/graph-geometry";
import { lodOf, type LodLevel, type ViewTransform } from "../lib/graph-lod";
import type { Layout } from "../../../shared/lib/mindmap";

export interface GraphViewportDeps {
  /** 画布舞台元素（裁剪与 `fit` 都要真实尺寸）。 */
  stage: Ref<HTMLElement | null>;
  layout: () => Layout;
  /** 节点 id → 父 id（`reveal` 要展开祖先）。 */
  parentById: () => Map<string, string>;
  collapsed: Ref<ReadonlySet<string>>;
}

export function useGraphViewport(deps: GraphViewportDeps) {
  const { setViewport, viewport: flowViewport } = useVueFlow();

  const size = ref({ w: 800, h: 400 });

  /** 实时 LOD 档位：只给工具条显示用，不参与节点数据的构造。 */
  const lodLevel = shallowRef<LodLevel>(lodOf(flowViewport.value.zoom));
  watch(
    () => lodOf(flowViewport.value.zoom),
    (level) => {
      lodLevel.value = level;
    },
  );

  /**
   * 裁剪用的视口快照：只在平移/缩放跨过阈值时更新。
   *
   * 直接读 `flowViewport` 会让 `visible` 每一帧都重算；大图裁剪是必要的，
   * 但没必要按指针的帧率重算。步长取得比裁剪余量（`MARGIN` = 160）小，
   * 所以快照略旧也不会裁掉边缘该出现的卡片。
   */
  const CULL_STEP = 128;
  const ZOOM_STEP = 50;
  const cullView = shallowRef<ViewTransform>({ ...flowViewport.value });
  watch(
    () => {
      const v = flowViewport.value;
      return `${Math.round(v.x / CULL_STEP)}:${Math.round(v.y / CULL_STEP)}:${Math.round(v.zoom * ZOOM_STEP)}`;
    },
    () => {
      const v = flowViewport.value;
      cullView.value = { x: v.x, y: v.y, zoom: v.zoom };
    },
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
    const l = deps.layout();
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
    const next = new Set(deps.collapsed.value);
    let cur = deps.parentById().get(id);
    while (cur) {
      next.delete(cur);
      cur = deps.parentById().get(cur);
    }
    deps.collapsed.value = next;
    await nextTick();
    await new Promise((r) => requestAnimationFrame(r));
    const p = deps.layout().byId.get(id);
    const el = deps.stage.value;
    if (!p || !el) return;
    const zoom = Math.max(flowViewport.value.zoom, 0.8);
    setViewport({
      zoom,
      x: el.clientWidth / 2 - (p.x + CARD_W / 2) * zoom,
      y: el.clientHeight / 2 - p.y * zoom,
    });
  }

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
    () => deps.layout().count,
    (n) => {
      if (n > 0 && !fitted) {
        fitted = true;
        void nextTick(fit);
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
    // 内容第一次到位时适应窗口；之后再自动 fit 会把用户挪好的视角反复拽走。
    requestAnimationFrame(() => {
      if (deps.layout().count) {
        fitted = true;
        fit();
      }
    });
  });
  onBeforeUnmount(() => ro?.disconnect());

  return { size, cullView, lodLevel, fit, reveal };
}
