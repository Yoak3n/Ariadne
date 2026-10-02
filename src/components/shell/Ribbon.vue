<script setup lang="ts">
/**
 * 导航条（Obsidian 的 ribbon）：最左侧一条窄竖栏。
 *
 * 为什么单独一条而不塞进顶栏：笔记类软件里「换主视图」和「开关侧栏」是**高频**动作，
 * 常驻在拇指/鼠标最常落下的那条竖线上，比藏在顶栏下拉里少一次点击。
 *
 * 只发射意图，不自己切状态——状态在 `App` 一处收口。
 */

import { VIEWS, type CenterView } from "../../lib/views";

defineProps<{
  view: CenterView;
  leftOpen: boolean;
  rightOpen: boolean;
}>();

defineEmits<{
  pick: [v: CenterView];
  toggleLeft: [];
  toggleRight: [];
}>();
</script>

<template>
  <nav class="ribbon">
    <button
      v-for="v in VIEWS"
      :key="v.id"
      class="ribbon__btn"
      :class="{ 'ribbon__btn--on': view === v.id }"
      :title="`${v.label} — ${v.hint}`"
      @click="$emit('pick', v.id)"
    >
      {{ v.glyph }}
    </button>

    <span class="ribbon__gap" />

    <button
      class="ribbon__btn"
      :class="{ 'ribbon__btn--dim': !leftOpen }"
      :title="leftOpen ? '收起左栏' : '展开左栏'"
      @click="$emit('toggleLeft')"
    >
      {{ leftOpen ? "◀" : "▶" }}
    </button>
    <button
      class="ribbon__btn"
      :class="{ 'ribbon__btn--dim': !rightOpen }"
      :title="rightOpen ? '收起右栏' : '展开右栏'"
      @click="$emit('toggleRight')"
    >
      {{ rightOpen ? "▶" : "◀" }}
    </button>
  </nav>
</template>

<style scoped>
.ribbon {
  align-items: center;
  background: var(--bg);
  border-right: 1px solid var(--line);
  display: flex;
  flex-direction: column;
  gap: 0.25rem;
  padding: 0.4rem 0.25rem;
  width: 2.6rem;
}
.ribbon__btn {
  background: none;
  border: none;
  border-radius: 6px;
  color: var(--fg-dim);
  cursor: pointer;
  font-size: 0.95rem;
  height: 2rem;
  line-height: 1;
  width: 2rem;
}
.ribbon__btn:hover {
  background: color-mix(in srgb, var(--accent) 12%, transparent);
  color: var(--accent);
}
.ribbon__btn--on {
  background: color-mix(in srgb, var(--accent) 18%, transparent);
  color: var(--accent);
  font-weight: 700;
}
.ribbon__btn--dim {
  opacity: 0.45;
}
.ribbon__gap {
  flex: 1;
}
</style>
