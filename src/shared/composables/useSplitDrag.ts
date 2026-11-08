/**
 * 横向可拖分栏的拖拽部分：只算比例与事件，不画东西。
 *
 * 调用方把 `startDrag` 挂在分隔条上即可；比例会在 pointerup 时回调一次，
 * 由调用方决定存哪儿（会话 / 检查各存各的键）。
 */

import { ref, type Ref } from "vue";

import { clampRatio } from "../lib/split";

export interface SplitDragOptions {
  initial: number;
  min: number;
  max: number;
  /** 拖动结束（pointerup）时回调一次，用于持久化。 */
  onCommit: (ratio: number) => void;
}

export interface SplitDrag {
  ratio: Ref<number>;
  dragging: Ref<boolean>;
  startDrag: (event: PointerEvent) => void;
}

export function useSplitDrag(options: SplitDragOptions): SplitDrag {
  const ratio = ref(options.initial);
  const dragging = ref(false);

  function startDrag(event: PointerEvent): void {
    dragging.value = true;
    const startX = event.clientX;
    const startRatio = ratio.value;
    const host = (event.currentTarget as HTMLElement | null)?.parentElement;
    const total = Math.max(host?.clientWidth ?? window.innerWidth, 1);

    const move = (ev: PointerEvent): void => {
      ratio.value = clampRatio(
        startRatio + (ev.clientX - startX) / total,
        options.min,
        options.max,
        startRatio,
      );
    };
    const finish = (): void => {
      dragging.value = false;
      options.onCommit(ratio.value);
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", finish);
      window.removeEventListener("pointercancel", finish);
    };

    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", finish);
    window.addEventListener("pointercancel", finish);
  }

  return { ratio, dragging, startDrag };
}
