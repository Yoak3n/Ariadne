/**
 * 画布视口适配：算适配 + 「用户动过就不抢」+ 尺寸变化自动重适配。
 *
 * 为什么抽成一个 hook：会话画布和知识图谱画布要的是**同一套行为**——
 * 首次进入适配、窗口/分栏变化重适配、用户手动平移后不再自动适配。
 * 这套逻辑之前在两个画布各写一份（`ConversationCanvas` 与 `useGraphCanvas`），
 * 于是「首帧量到 0 宽算出负缩放」这个坑只在一边修了。纯数学在 `shared/lib/fit.ts`。
 *
 * 待办：`useGraphCanvas` 里那份适配逻辑尚未并入本 hook（改动会动到图谱视野行为，
 * 单独一步做，避免和目录重构混在一起）。
 */

import { useVueFlow } from "@vue-flow/core";
import { onBeforeUnmount, onMounted, ref, type Ref } from "vue";

import { fitViewport } from "../lib/fit";

/** 一个画布的适配参数。 */
export interface CanvasViewportOpts {
  /** 画布舞台元素（量视口尺寸用）。 */
  stage: Ref<HTMLElement | null>;
  /**
   * 内容包围盒（**不含**卡片自身宽高，由下面两项补）。
   *
   * 宽度是**跨度**（max − min）；`minX` / `minY` 单列是因为内容坐标可以为负
   * （会话画的左侧支线就在负 x 上），适配时要把这段位移补回来。
   */
  content: () => { minX: number; minY: number; width: number; height: number };
  /** 卡片宽（与布局共用同一常量）。 */
  cardWidth: number;
  /** 卡片高。 */
  cardHeight: number;
}

export function useCanvasViewport(opts: CanvasViewportOpts) {
  const { setViewport } = useVueFlow();
  /** 用户自己动过视野之后，就不再自动适配——别跟他抢。 */
  const userMoved = ref(false);
  let ro: ResizeObserver | null = null;

  /** 立刻适配一次。 */
  function fit(): void {
    const el = opts.stage.value;
    if (!el) return;
    const content = opts.content();
    const { scale, x, y } = fitViewport({
      contentWidth: content.width + opts.cardWidth,
      contentHeight: content.height + opts.cardHeight,
      viewWidth: el.clientWidth,
      viewHeight: el.clientHeight,
    });
    // 内容最小坐标不为 0（左支线是负 x）时把位移补上：`fitViewport` 算的是
    // 「内容从 (0,0) 开始」的位移，负坐标会让左半部分跑到视口外。
    // 走 Vue Flow 的 setViewport，不能直接改 `.vue-flow__viewport` 的 transform：
    // 直接写 DOM 不更新它内部的视口状态，用户下一次拖动会跳回旧位置。
    setViewport({
      x: x - content.minX * scale,
      y: y - content.minY * scale,
      zoom: scale,
    });
  }

  /** 「适应窗口」：显式适配，并把视野交还给自动逻辑。 */
  function fitNow(): void {
    userMoved.value = false;
    fit();
  }

  /** 结构变了（增删支线）时重适配，除非用户自己动过。 */
  function fitIfAuto(): void {
    if (!userMoved.value) fit();
  }

  /**
   * 标记「用户动过视野」。
   *
   * 由 `pointerdown` / `wheel` 调用，而不是听 Vue Flow 的 move 事件——
   * 那两个事件只可能是人发出来的，不会被自己的 `setViewport` 误触发
   * （否则首次适配就会把自动适配关掉，等于白修）。
   */
  function markUserMoved(): void {
    userMoved.value = true;
  }

  onMounted(() => {
    // 视口尺寸一变就重适配。首帧常常量到 0 宽，那一次适配是错的——
    // 没有这条，错误位移会一直留在画布上（实测踩过）。
    if (opts.stage.value && typeof ResizeObserver !== "undefined") {
      ro = new ResizeObserver(fitIfAuto);
      ro.observe(opts.stage.value);
    }
    requestAnimationFrame(fit);
  });
  onBeforeUnmount(() => ro?.disconnect());

  return { fit, fitNow, fitIfAuto, userMoved, markUserMoved };
}
