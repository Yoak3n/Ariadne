<script setup lang="ts">
/**
 * 侧栏底部：资料（右抽屉）/ 外观 / 设置 / 更多。
 *
 * 抽出来是因为 `AppSidebar` 已经接近 300 行软限；这里只放低频入口，
 * 尤其「更多」里的开发工具不该混进主导航。
 */

import { NDropdown } from "naive-ui";
import type { DropdownOption } from "naive-ui";
import { Ellipsis, Palette, PanelRight, Settings } from "@lucide/vue";
import { computed } from "vue";

import AppearanceMenu from "./AppearanceMenu.vue";

const props = defineProps<{
  detailsOpen: boolean;
  showBench: boolean;
  collapsed: boolean;
  /** 正在上课 / 检查 / 删除：删除入口禁用。 */
  busy: boolean;
  /** 有没有当前课程可管理（调整 / 重开 / 删除）。 */
  canDelete: boolean;
}>();

const emit = defineEmits<{
  toggleDetails: [];
  toggleSettings: [];
  toggleBench: [];
  toggleReload: [];
  requestRevise: [];
  requestRestart: [];
  requestDelete: [];
}>();

const moreOptions = computed<DropdownOption[]>(() => [
  { key: "reload", label: "重新读取" },
  { key: "revise", label: "调整课程…", disabled: !props.canDelete || props.busy },
  { key: "restart", label: "重开课程…", disabled: !props.canDelete || props.busy },
  { type: "divider", key: "d1" },
  { key: "bench", label: props.showBench ? "回工作台" : "承载量基准" },
  { type: "divider", key: "d2" },
  {
    key: "delete",
    label: "删除课程…",
    disabled: !props.canDelete || props.busy,
    props: { style: "color: var(--error)" },
  },
]);

function onMore(key: string): void {
  if (key === "reload") emit("toggleReload");
  if (key === "revise") emit("requestRevise");
  if (key === "restart") emit("requestRestart");
  if (key === "bench") emit("toggleBench");
  if (key === "delete") emit("requestDelete");
}
</script>

<template>
  <div class="foot" :class="{ 'foot--collapsed': collapsed }">
    <button
      type="button"
      class="item"
      :class="{ 'item--on': detailsOpen }"
      :aria-pressed="detailsOpen"
      aria-label="资料"
      title="资料（右侧抽屉）"
      @click="emit('toggleDetails')"
    >
      <PanelRight :size="18" :stroke-width="1.8" />
      <span class="label">资料</span>
    </button>

    <AppearanceMenu placement="right-end">
      <button type="button" class="item" aria-label="外观" title="外观">
        <Palette :size="18" :stroke-width="1.8" />
        <span class="label">外观</span>
      </button>
    </AppearanceMenu>

    <button type="button" class="item" aria-label="模型设置" title="模型设置" @click="emit('toggleSettings')">
      <Settings :size="18" :stroke-width="1.8" />
      <span class="label">设置</span>
    </button>

    <NDropdown trigger="click" placement="right-end" :options="moreOptions" @select="onMore">
      <button type="button" class="item" :class="{ 'item--on': showBench }" aria-label="更多" title="更多">
        <Ellipsis :size="18" :stroke-width="1.8" />
        <span class="label">更多</span>
      </button>
    </NDropdown>
  </div>
</template>

<style scoped>
.foot {
  border-top: 1px solid var(--divider);
  display: flex;
  flex-direction: column;
  gap: var(--sp-0);
  padding: var(--sp-2);
}
.foot--collapsed {
  align-items: center;
  padding: var(--sp-2) var(--sp-1);
}

.item {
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
.item:hover {
  background: var(--bg-hover);
  color: var(--fg);
}
.item--on {
  background: var(--bg-hover);
  color: var(--accent);
  font-weight: 600;
}
.item svg {
  flex: 0 0 auto;
}
.foot--collapsed .item {
  justify-content: center;
  padding: var(--sp-1) 0;
  width: 2.5rem;
}

.label {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.foot--collapsed .label {
  display: none;
}
</style>
