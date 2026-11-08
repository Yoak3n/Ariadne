<script setup lang="ts">
/**
 * 主导航：可折叠的左侧栏（取代原来的顶栏）。
 *
 * 展开默认 15rem，可拖右边缘在 12–22rem 之间调宽；收起 3.25rem：图标 + 悬停提示。
 * 导航只做「去哪个视图 / 换哪门课 / 开哪个面板」，不放业务状态。
 *
 * 为什么不用单字当收起态：早先「话 / 图 / 树 / 讲」被实机证明猜不出来；
 * 这里用一套线性图标，文字标签在展开态始终可见。
 */

import { NSelect } from "naive-ui";
import {
  BookOpen,
  ChevronsLeft,
  ChevronsRight,
  Map,
  Mic,
  Pencil,
  Sparkles,
  Trash2,
} from "@lucide/vue";
import { computed, type Component } from "vue";

import SidebarFooter from "./SidebarFooter.vue";
import { usePanelWidth } from "../composables/usePanelWidth";
import { VIEWS, type CenterView } from "../views";
import type { DomainRow } from "../../shared/types";

const props = defineProps<{
  view: CenterView;
  domains: DomainRow[];
  current: string | null;
  /** 右侧「资料」抽屉是否打开。 */
  detailsOpen: boolean;
  /** 承载量基准是否占着主区（开发工具）。 */
  showBench: boolean;
  collapsed: boolean;
  /** 正在上课 / 检查 / 删除：删除入口禁用。 */
  busy: boolean;
}>();

const emit = defineEmits<{
  pick: [view: CenterView];
  select: [name: string];
  requestRevise: [];
  requestRestart: [];
  requestDelete: [];
  toggleDetails: [];
  toggleSettings: [];
  toggleBench: [];
  toggleReload: [];
  toggleCollapse: [];
}>();

/** 视图 → 线性图标（展开态配文字，收起态配 title）。 */
const VIEW_ICONS: Record<CenterView, Component> = {
  conversation: BookOpen,
  graph: Map,
  check: Mic,
  research: Sparkles,
};

const domainOptions = computed(() =>
  props.domains.map((domain) => ({ label: domain.title, value: domain.name })),
);
const selected = computed(() => props.current ?? null);
/** 侧栏显示 agent 推断的课程名；`current` 仍是稳定键（需求提示词）。 */
const currentTitle = computed(
  () => props.domains.find((domain) => domain.name === props.current)?.title ?? props.current,
);
const courseInitial = computed(() => currentTitle.value?.trim().charAt(0) || "课");

/** 展开态宽度可拖（12–22rem，缺省 15rem）；收起态固定 3.25rem。 */
const {
  width: sideWidth,
  dragging: resizing,
  startDrag: startResize,
} = usePanelWidth({
  initial: 15 * 16,
  min: 12 * 16,
  max: 22 * 16,
  storageKey: "ariadne.sidebar.width",
  edge: "right",
  viewportRatio: 0.4,
});
</script>

<template>
  <aside
    class="side"
    :class="{ 'side--collapsed': collapsed, 'side--dragging': resizing }"
    :style="collapsed ? undefined : { width: `${sideWidth}px` }"
    aria-label="主导航"
  >
    <div class="side__brand">
      <span v-if="!collapsed" class="side__logo">Ariadne</span>
      <button
        type="button"
        class="side__collapse"
        :title="collapsed ? '展开侧栏' : '收起侧栏'"
        :aria-label="collapsed ? '展开侧栏' : '收起侧栏'"
        :aria-expanded="!collapsed"
        @click="emit('toggleCollapse')"
      >
        <ChevronsLeft v-if="!collapsed" :size="16" :stroke-width="1.8" />
        <ChevronsRight v-else :size="16" :stroke-width="1.8" />
      </button>
    </div>

    <div class="side__course">
      <div v-if="!collapsed" class="side__course-row">
        <NSelect
          :value="selected"
          :options="domainOptions"
          size="small"
          class="side__select"
          placeholder="选择课程"
          @update:value="(value: string) => emit('select', value)"
        />
        <button
          type="button"
          class="side__edit"
          :disabled="!selected || busy"
          :title="busy ? '正在上课或检查，结束之后再调整课程' : '调整课程'"
          aria-label="调整课程"
          @click="emit('requestRevise')"
        >
          <Pencil :size="15" :stroke-width="1.8" />
        </button>
        <button
          type="button"
          class="side__delete"
          :disabled="!selected || busy"
          :title="busy ? '正在上课或检查，结束之后再删课程' : '删除当前课程'"
          aria-label="删除当前课程"
          @click="emit('requestDelete')"
        >
          <Trash2 :size="15" :stroke-width="1.8" />
        </button>
      </div>
      <button
        v-else
        type="button"
        class="side__course-btn"
        :title="`课程：${currentTitle ?? '未选择'}（点一下展开侧栏）`"
        :aria-label="`选择课程：${currentTitle ?? '未选择'}`"
        @click="emit('toggleCollapse')"
      >
        {{ courseInitial }}
      </button>
    </div>

    <nav class="side__nav">
      <template v-for="item in VIEWS" :key="item.id">
        <div v-if="item.id === 'research'" class="side__sep" />
        <button
          type="button"
          class="side__item"
          :class="{ 'side__item--on': view === item.id }"
          :aria-current="view === item.id ? 'page' : undefined"
          :aria-label="item.label"
          :title="collapsed ? `${item.label} — ${item.hint}` : item.hint"
          @click="emit('pick', item.id)"
        >
          <component :is="VIEW_ICONS[item.id]" :size="18" :stroke-width="1.8" />
          <span class="side__label">{{ item.label }}</span>
        </button>
      </template>
    </nav>

    <SidebarFooter
      :details-open="detailsOpen"
      :show-bench="showBench"
      :collapsed="collapsed"
      :busy="busy"
      :can-delete="Boolean(selected)"
      @toggleDetails="emit('toggleDetails')"
      @toggleSettings="emit('toggleSettings')"
      @toggleBench="emit('toggleBench')"
      @toggleReload="emit('toggleReload')"
      @requestRevise="emit('requestRevise')"
      @requestRestart="emit('requestRestart')"
      @requestDelete="emit('requestDelete')"
    />

    <div
      v-if="!collapsed"
      class="side__resize"
      role="separator"
      aria-orientation="vertical"
      title="拖动调整侧栏宽度"
      @pointerdown="startResize"
    />
  </aside>
</template>

<style scoped>
.side {
  background: var(--bg-soft);
  border-right: 1px solid var(--line);
  display: flex;
  flex: 0 0 auto;
  flex-direction: column;
  height: 100%;
  max-width: 40vw;
  overflow: hidden;
  position: relative;
  transition: width 0.16s ease;
  width: 15rem;
}
.side--collapsed {
  width: 3.25rem;
}
.side--dragging {
  cursor: col-resize;
  transition: none;
  user-select: none;
}
.side__resize {
  bottom: 0;
  cursor: col-resize;
  position: absolute;
  right: 0;
  top: 0;
  touch-action: none;
  width: 5px;
  z-index: 2;
}
.side__resize:hover,
.side--dragging .side__resize {
  background: var(--accent);
}

.side__brand {
  align-items: center;
  display: flex;
  gap: var(--sp-1);
  min-height: 3rem;
  padding: 0 var(--sp-2);
}
.side--collapsed .side__brand {
  justify-content: center;
  padding: 0;
}
.side__logo {
  flex: 1;
  font-size: var(--fs-lg);
  font-weight: 600;
  letter-spacing: 0.02em;
  overflow: hidden;
  white-space: nowrap;
}
.side__collapse {
  align-items: center;
  background: none;
  border: none;
  border-radius: var(--radius-sm);
  color: var(--fg-dim);
  cursor: pointer;
  display: flex;
  height: 1.7rem;
  justify-content: center;
  padding: 0;
  width: 1.7rem;
}
.side__collapse:hover {
  background: var(--bg-hover);
  color: var(--fg);
}

.side__course {
  border-bottom: 1px solid var(--divider);
  padding: var(--sp-1) var(--sp-2) var(--sp-2);
}
.side--collapsed .side__course {
  align-items: center;
  display: flex;
  justify-content: center;
  padding: var(--sp-1) 0 var(--sp-2);
}
.side__select {
  flex: 1;
  min-width: 0;
}
.side__course-row {
  align-items: center;
  display: flex;
  gap: var(--sp-1);
}
.side__edit,
.side__delete {
  align-items: center;
  background: none;
  border: none;
  border-radius: var(--radius-sm);
  color: var(--fg-dim);
  cursor: pointer;
  display: flex;
  flex: 0 0 auto;
  height: 1.7rem;
  justify-content: center;
  padding: 0;
  width: 1.7rem;
}
.side__edit:hover:not(:disabled) {
  background: var(--bg-hover);
  color: var(--accent);
}
.side__delete:hover:not(:disabled) {
  background: var(--bg-hover);
  color: var(--error);
}
.side__edit:disabled,
.side__delete:disabled {
  cursor: not-allowed;
  opacity: 0.4;
}
.side__course-btn {
  align-items: center;
  background: var(--bg);
  border: 1px solid var(--line);
  border-radius: var(--radius-md);
  color: var(--fg);
  cursor: pointer;
  display: flex;
  font-size: var(--fs-md);
  height: 2rem;
  justify-content: center;
  padding: 0;
  width: 2rem;
}
.side__course-btn:hover {
  border-color: var(--accent);
  color: var(--accent);
}

.side__nav {
  display: flex;
  flex: 1;
  flex-direction: column;
  gap: var(--sp-0);
  min-height: 0;
  overflow-y: auto;
  padding: var(--sp-2);
}
.side--collapsed .side__nav {
  align-items: center;
  padding: var(--sp-2) var(--sp-1);
}
.side__sep {
  background: var(--divider);
  height: 1px;
  margin: var(--sp-1);
}
.side--collapsed .side__sep {
  width: 2rem;
}

.side__item {
  align-items: center;
  background: none;
  border: none;
  border-radius: var(--radius-md);
  color: var(--fg-dim);
  cursor: pointer;
  display: flex;
  font-size: var(--fs-md);
  gap: var(--sp-2);
  min-height: 2.25rem;
  padding: var(--sp-1) var(--sp-2);
  text-align: left;
  width: 100%;
}
.side__item:hover {
  background: var(--bg-hover);
  color: var(--fg);
}
.side__item--on {
  background: var(--bg-hover);
  color: var(--accent);
  font-weight: 600;
}
.side__item svg {
  flex: 0 0 auto;
}
.side--collapsed .side__item {
  justify-content: center;
  padding: var(--sp-1) 0;
  width: 2.5rem;
}
.side__label {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.side--collapsed .side__label {
  display: none;
}
</style>
