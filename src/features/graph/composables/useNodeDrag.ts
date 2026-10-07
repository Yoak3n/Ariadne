/**
 * 画布卡片的拖拽排序（HTML5 拖放）。
 *
 * Vue Flow 自己的节点拖拽是**关掉的**（`nodes-draggable=false`）：那个拖拽改的是视口里的
 * 坐标，而导图布局是算出来的（`tidyLayout`），挪了也会在下次重排时弹回去。所以卡片拖拽
 * 只做一件事——**改手排顺序**（`node.sort_index`），落位直接落库。
 *
 * 落点判定是纯函数（`features/graph/lib/reorder.ts`）：这里只管拖拽的临时状态与事件适配。
 * 落点非法时**不** `preventDefault`，浏览器自会显示禁止光标——不让用户以为放得下。
 *
 * 只认兄弟（同 `parent_id`）：跨父拖拽是「挪位」，那条路有显式表单，不在这里偷偷做。
 */

import { reactive } from "vue";

import { canDropOn, dropBeforeId } from "../lib/reorder";
import type { NodeRow } from "../../../shared/types";

/** 落点指示：目标卡片上方 / 下方。 */
export type DropSide = "before" | "after";

/** 画布卡片要用的拖拽门面（作为 prop 传进 `NodeCard`）。 */
export interface NodeDrag {
  /** 这张卡是否正在被拖（渲染半透明）。 */
  isDragging(id: string): boolean;
  /** 这张卡是否当前落点、指示条画在上还是下。 */
  indicatorAt(id: string): DropSide | null;
  onStart(id: string, ev: DragEvent): void;
  onOver(id: string, ev: DragEvent): void;
  onDrop(id: string, ev: DragEvent): void;
  onEnd(): void;
}

export interface NodeDragDeps {
  nodes: () => NodeRow[];
  /** 落位确认（`beforeId` 为 null = 同级末尾）。 */
  onReorder: (nodeId: string, beforeId: string | null) => void;
}

export function useNodeDrag(deps: NodeDragDeps): NodeDrag {
  /** 拖拽中的临时状态；不进 `flowNodes`，免得每次 `dragover` 都重算布局。 */
  const state = reactive<{ id: string | null; target: string | null; below: boolean }>({
    id: null,
    target: null,
    below: false,
  });

  /** 指针在目标卡片下半？ */
  function belowPointer(ev: DragEvent): boolean {
    const el = ev.currentTarget as HTMLElement | null;
    const rect = el?.getBoundingClientRect();
    return rect ? ev.clientY > rect.top + rect.height / 2 : false;
  }

  function reset(): void {
    state.id = null;
    state.target = null;
    state.below = false;
  }

  return {
    isDragging: (id) => state.id === id,
    indicatorAt: (id) => {
      if (state.target !== id) return null;
      return state.below ? "after" : "before";
    },

    onStart(id, ev) {
      state.id = id;
      state.target = null;
      state.below = false;
      ev.dataTransfer?.setData("text/plain", id);
      if (ev.dataTransfer) ev.dataTransfer.effectAllowed = "move";
    },

    onOver(id, ev) {
      if (!state.id || !canDropOn(deps.nodes(), state.id, id)) {
        state.target = null;
        return;
      }
      // 只有认了落点才放行——否则浏览器给禁止光标，用户一眼知道放不下
      ev.preventDefault();
      if (ev.dataTransfer) ev.dataTransfer.dropEffect = "move";
      state.target = id;
      state.below = belowPointer(ev);
    },

    onDrop(id, ev) {
      const dragId = state.id;
      if (!dragId || !canDropOn(deps.nodes(), dragId, id)) {
        reset();
        return;
      }
      ev.preventDefault();
      const before = dropBeforeId(deps.nodes(), dragId, id, belowPointer(ev));
      reset();
      // `before === dragId` = 原地落位（Rust 侧也会返回 false），省掉一次往返
      if (before !== undefined && before !== dragId) deps.onReorder(dragId, before);
    },

    onEnd: reset,
  };
}
