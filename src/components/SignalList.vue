<script setup lang="ts">
/** 行为信号：问过什么 / 检查错哪类（调提示词与检查策略的依据）。 */

import { computed } from "vue";

import type { SignalRow } from "../types";

const props = defineProps<{ signals: SignalRow[] }>();

/** kind → 条数。 */
const byKind = computed(() => {
  const acc: Record<string, number> = {};
  for (const s of props.signals) acc[s.kind] = (acc[s.kind] ?? 0) + 1;
  return Object.entries(acc).map(([kind, count]) => ({ kind, count }));
});
</script>

<template>
  <section class="panel">
    <h2>行为信号 <span class="count">{{ signals.length }} 条</span></h2>
    <p v-if="!signals.length" class="empty">（空）</p>
    <template v-else>
      <p class="kinds">
        <span v-for="k in byKind" :key="k.kind" class="tag">{{ k.kind }}={{ k.count }}</span>
      </p>
      <ul class="list">
        <li v-for="(s, i) in signals.slice(0, 8)" :key="i">
          <span class="tag">{{ s.kind }}</span>
          <span class="detail">{{ s.detail ?? "-" }}</span>
        </li>
      </ul>
    </template>
  </section>
</template>

<style scoped>
.kinds {
  margin: 0 0 0.4rem;
}
.list {
  font-size: 0.82rem;
  list-style: none;
  margin: 0;
  padding: 0;
}
.list li {
  margin: 0.15rem 0;
}
.detail {
  color: var(--fg-dim);
}
.tag {
  border: 1px solid var(--line);
  border-radius: 4px;
  color: var(--fg-dim);
  font-size: 0.7rem;
  margin-right: 0.35rem;
  padding: 0 0.3em;
}
.count {
  color: var(--fg-dim);
  font-size: 0.8rem;
  font-weight: 400;
  margin-left: 0.4rem;
}
.empty {
  color: var(--fg-dim);
  font-size: 0.85rem;
  margin: 0;
}
</style>
