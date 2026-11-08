/**
 * 面板宽度拖拽：左侧栏拖右边缘、右侧抽屉拖左边缘。
 *
 * 与 `shared/composables/useSplitDrag` 的区别：那边存的是**相对父容器的比例**
 * （会话树 : 正文），这里存的是**像素宽度**（抽屉/侧栏），min/max 也按像素给。
 *
 * 拖动结束才写一次 `localStorage`；拖动中不写，避免每帧 IO。
 */

import { onMounted, onUnmounted, ref, type Ref } from "vue";

export interface PanelWidthOptions {
  /** 缺省宽度（px）。 */
  initial: number;
  min: number;
  max: number;
  storageKey: string;
  /** 拖哪条边：right = 右边缘（左侧栏）；left = 左边缘（右侧抽屉）。 */
  edge: "left" | "right";
  /** 最宽占视口比例（不传 = 只用 max）。窗口变窄时按它回收，避免拖了半天不生效。 */
  viewportRatio?: number;
}

export interface PanelWidth {
  width: Ref<number>;
  dragging: Ref<boolean>;
  startDrag: (event: PointerEvent) => void;
}

function clamp(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, value));
}

function load(key: string, fallback: number, min: number, max: number): number {
  if (typeof window === "undefined") return fallback;
  try {
    const raw = window.localStorage.getItem(key);
    if (raw === null) return fallback;
    const value = Number(raw);
    return Number.isFinite(value) ? clamp(value, min, max) : fallback;
  } catch {
    return fallback;
  }
}

function save(key: string, value: number): void {
  try {
    window.localStorage.setItem(key, String(value));
  } catch {
    // 存不了只影响「下次记住」，不打断这次拖动
  }
}

export function usePanelWidth(options: PanelWidthOptions): PanelWidth {
  /** 当前视口允许的最大宽度：max 与 viewportRatio 取小。 */
  function maxWidth(): number {
    if (typeof window === "undefined" || options.viewportRatio === undefined) {
      return options.max;
    }
    return Math.min(options.max, window.innerWidth * options.viewportRatio);
  }

  const width = ref(
    load(options.storageKey, clamp(options.initial, options.min, maxWidth()), options.min, maxWidth()),
  );
  const dragging = ref(false);

  function startDrag(event: PointerEvent): void {
    event.preventDefault();
    dragging.value = true;
    const startX = event.clientX;
    const startWidth = width.value;
    // 右侧抽屉拖左边缘：指针左移 = 变宽；左侧栏拖右边缘：指针右移 = 变宽。
    const sign = options.edge === "right" ? 1 : -1;

    const move = (ev: PointerEvent): void => {
      width.value = clamp(
        startWidth + sign * (ev.clientX - startX),
        options.min,
        maxWidth(),
      );
    };
    const finish = (): void => {
      dragging.value = false;
      save(options.storageKey, width.value);
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", finish);
      window.removeEventListener("pointercancel", finish);
    };

    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", finish);
    window.addEventListener("pointercancel", finish);
  }

  /** 窗口变窄时把宽度收回到视口允许的范围，否则行内宽度会溢出去。 */
  function clampToViewport(): void {
    if (typeof window === "undefined") return;
    width.value = clamp(width.value, options.min, maxWidth());
  }

  onMounted(() => window.addEventListener("resize", clampToViewport));
  onUnmounted(() => window.removeEventListener("resize", clampToViewport));

  return { width, dragging, startDrag };
}
