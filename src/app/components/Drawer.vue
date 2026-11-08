<script setup lang="ts">
/**
 * 覆盖式抽屉：从左右滑出，**浮在主区之上**，不挤压它。
 *
 * 为什么不是「挤压式侧栏」：挤压会让画布视图随着侧栏开合反复变窄，
 * 而画布要 ≥900px 才看得清——开一次侧栏就得重排一次布局，体验很碎。
 * 覆盖式则是「看一眼就走」，主区宽度恒定。
 *
 * 右侧「资料」抽屉可拖左边缘调宽（缺省 30rem，20–46rem），宽度记 localStorage；
 * 窄窗口由 CSS `max-width: 100%`（相对主区，不含侧栏）兜底。关闭有三条路：点遮罩、
 * 按 Esc（由 `App` 统一监听）、点右上角的关闭按钮——浮层如果不明显可退，用户会不敢点开。
 */

import { NIcon } from "naive-ui";

import { usePanelWidth } from "../composables/usePanelWidth";

const { width, dragging, startDrag } = usePanelWidth({
  initial: 30 * 16,
  min: 20 * 16,
  max: 46 * 16,
  storageKey: "ariadne.drawer.width",
  edge: "left",
  viewportRatio: 0.9,
});

defineProps<{
  side: "left" | "right";
  open: boolean;
  title: string;
}>();

defineEmits<{ close: [] }>();
</script>

<template>
  <Transition :name="`drawer-${side}`">
    <div v-if="open" class="drawer" :class="[`drawer--${side}`, { 'drawer--dragging': dragging }]">
      <div class="drawer__scrim" @click="$emit('close')" />
      <aside class="drawer__panel" :style="{ width: `${width}px` }">
        <div
          class="drawer__resize"
          role="separator"
          aria-orientation="vertical"
          title="拖动调整宽度"
          @pointerdown="startDrag"
        />
        <header class="drawer__head">
          <span class="drawer__title">{{ title }}</span>
          <button class="drawer__close" title="关闭（Esc）" @click="$emit('close')">
            <NIcon size="16">
              <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                <path d="M6 6l12 12M18 6L6 18" stroke-linecap="round" />
              </svg>
            </NIcon>
          </button>
        </header>
        <div class="drawer__body">
          <slot />
        </div>
      </aside>
    </div>
  </Transition>
</template>

<style scoped>
.drawer {
  inset: 0;
  position: absolute;
  z-index: 20;
}
.drawer__scrim {
  background: var(--scrim);
  inset: 0;
  position: absolute;
}
.drawer__panel {
  background: var(--bg-raised);
  box-shadow: var(--shadow-2);
  display: flex;
  flex-direction: column;
  height: 100%;
  max-width: 100%;
  position: absolute;
  top: 0;
  /* 右栏改成竖排分类后要留出内容宽度；实际宽度由拖拽写入行内 style */
  width: min(30rem, 90vw);
}
.drawer__resize {
  bottom: 0;
  cursor: col-resize;
  position: absolute;
  top: 0;
  touch-action: none;
  width: 5px;
  z-index: 1;
}
.drawer--left .drawer__resize {
  right: 0;
}
.drawer--right .drawer__resize {
  left: 0;
}
.drawer__resize:hover,
.drawer--dragging .drawer__resize {
  background: var(--accent);
}
.drawer--dragging {
  cursor: col-resize;
  user-select: none;
}
.drawer--left .drawer__panel {
  border-right: 1px solid var(--line);
  left: 0;
}
.drawer--right .drawer__panel {
  border-left: 1px solid var(--line);
  right: 0;
}

.drawer__head {
  align-items: center;
  border-bottom: 1px solid var(--line);
  display: flex;
  flex: 0 0 auto;
  gap: var(--sp-2);
  padding: var(--sp-2) var(--sp-3);
}
.drawer__title {
  flex: 1;
  font-size: var(--fs-lg);
  font-weight: 600;
  line-height: var(--lh-tight);
}
.drawer__close {
  align-items: center;
  background: none;
  border: none;
  border-radius: var(--radius-md);
  color: var(--fg-dim);
  cursor: pointer;
  display: flex;
  height: 1.7rem;
  justify-content: center;
  width: 1.7rem;
}
.drawer__close:hover {
  background: var(--bg-hover);
  color: var(--fg);
}
.drawer__body {
  flex: 1;
  min-height: 0;
}

/* 滑入滑出：只动 transform，不动宽度（避免每帧重排） */
.drawer-left-enter-active,
.drawer-left-leave-active,
.drawer-right-enter-active,
.drawer-right-leave-active {
  transition: opacity 0.16s ease;
}
.drawer-left-enter-from,
.drawer-left-leave-to,
.drawer-right-enter-from,
.drawer-right-leave-to {
  opacity: 0;
}
.drawer-left-enter-from .drawer__panel,
.drawer-left-leave-to .drawer__panel {
  transform: translateX(-1.5rem);
}
.drawer-right-enter-from .drawer__panel,
.drawer-right-leave-to .drawer__panel {
  transform: translateX(1.5rem);
}
.drawer-left-enter-active .drawer__panel,
.drawer-left-leave-active .drawer__panel,
.drawer-right-enter-active .drawer__panel,
.drawer-right-leave-active .drawer__panel {
  transition: transform 0.16s ease;
}
</style>
