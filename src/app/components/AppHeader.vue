<script setup lang="ts">
/**
 * 顶栏：标识 + 视图切换 + 领域 + 抽屉开关 + 基准。
 *
 * 这一栏是「环境与导航」，只有一行。视图切换从原来的最左导航条搬到这里，
 * 并且**从单字图标改成文字标签**——原来「话 / 图 / 树 / 讲」四个字，
 * 不悬停根本猜不出是哪个视图；柜子里的东西不该上锁。
 *
 * 布局分三段：左（标识 + 视图）/ 中（领域）/ 右（抽屉与基准开关）。
 * 窄窗口下先让领域选择器走（它没视图切换高频）。
 *
 * 领域选择原先是个独立组件，早先合到这里——它的全部内容就是一个 Naive 控件，
 * 为一个控件留一个文件反而更难追踪。
 */

import { NButton, NSelect, NText, NTooltip } from "naive-ui";
import { computed } from "vue";

import { VIEWS, type CenterView } from "../views";
import type { DomainRow } from "../../shared/types";

const props = defineProps<{
  view: CenterView;
  domains: DomainRow[];
  current: string | null;
  showBench: boolean;
  /** 当前打开的抽屉（`null` = 全关）。 */
  drawer: "left" | "right" | null;
}>();

const emit = defineEmits<{
  pick: [v: CenterView];
  select: [name: string];
  toggleBench: [];
  toggleDrawer: [side: "left" | "right"];
}>();

const domainOptions = computed(() =>
  props.domains.map((d) => ({ label: d.name, value: d.name })),
);

/** NSelect 的选中值（无领域时为 null）。 */
const selected = computed(() => props.current ?? null);
</script>

<template>
  <div class="head">
    <div class="head__brand">
      <NText strong class="head__logo">Ariadne</NText>
    </div>

    <nav class="head__views">
      <button
        v-for="v in VIEWS"
        :key="v.id"
        class="head__view"
        :class="{ 'head__view--on': view === v.id }"
        :title="v.hint"
        @click="emit('pick', v.id)"
      >
        {{ v.label }}
      </button>
    </nav>

    <NSelect
      v-if="domains.length"
      :value="selected"
      :options="domainOptions"
      size="small"
      class="head__domain"
      placeholder="选择领域"
      @update:value="(v: string) => emit('select', v)"
    />

    <div class="head__spacer" />

    <NTooltip>
      <template #trigger>
        <NButton
          size="small"
          :type="drawer === 'left' ? 'primary' : 'default'"
          @click="emit('toggleDrawer', 'left')"
        >
          知识树
        </NButton>
      </template>
      知识树与定位（左抽屉）
    </NTooltip>

    <NTooltip>
      <template #trigger>
        <NButton
          size="small"
          :type="drawer === 'right' ? 'primary' : 'default'"
          @click="emit('toggleDrawer', 'right')"
        >
          状态细节
        </NButton>
      </template>
      术语 / 卡片 / 来源 / 待补 / 信号 / 回收站 / 概览（右抽屉）
    </NTooltip>

    <NButton size="small" :type="showBench ? 'primary' : 'default'" @click="emit('toggleBench')">
      {{ showBench ? "回工作台" : "承载量基准" }}
    </NButton>
  </div>
</template>

<style scoped>
.head {
  align-items: center;
  display: flex;
  gap: var(--sp-2);
  min-height: 3rem;
  padding: 0 var(--sp-3);
}

.head__brand {
  flex: 0 0 auto;
}
.head__logo {
  font-size: var(--fs-lg);
  letter-spacing: 0.02em;
}

/* 视图切换：文字标签；选中态用抬起底色 + 加粗，一眼看出在哪 */
.head__views {
  background: var(--bg);
  border: 1px solid var(--line);
  border-radius: var(--radius-md);
  display: flex;
  flex: 0 0 auto;
  gap: 2px;
  padding: 2px;
}
.head__view {
  background: none;
  border: none;
  border-radius: var(--radius-sm);
  color: var(--fg-dim);
  cursor: pointer;
  font-size: var(--fs-md);
  padding: 3px 10px;
  white-space: nowrap;
}
.head__view:hover {
  background: var(--bg-hover);
  color: var(--fg);
}
.head__view--on {
  background: var(--bg-soft);
  box-shadow: var(--shadow-1);
  color: var(--fg);
  font-weight: 600;
}

.head__domain {
  flex: 0 0 auto;
  width: 10rem;
}
.head__spacer {
  flex: 1;
  min-width: var(--sp-2);
}

/* 窄窗口：先让领域选择器走（没视图切换高频） */
@media (max-width: 1440px) {
  .head__domain {
    display: none;
  }
}
</style>
