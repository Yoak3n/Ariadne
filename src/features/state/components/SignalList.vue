<script setup lang="ts">
/** 行为信号内容：问过什么 / 检查错哪类（调提示词与检查策略的依据）。 */

import { NEmpty, NSpace, NTag, NText } from "naive-ui";
import { computed } from "vue";

import type { SignalRow } from "../../../shared/types";

const props = defineProps<{ signals: SignalRow[] }>();

/** kind → 条数。 */
const byKind = computed(() => {
  const acc: Record<string, number> = {};
  for (const s of props.signals) acc[s.kind] = (acc[s.kind] ?? 0) + 1;
  return Object.entries(acc).map(([kind, count]) => ({ kind, count }));
});
</script>

<template>
  <NEmpty v-if="!signals.length" size="small" description="还没有信号" />
  <template v-else>
    <NSpace :size="4" style="margin-bottom: 0.4rem">
      <NTag v-for="k in byKind" :key="k.kind" size="tiny" :bordered="false">
        {{ k.kind }}={{ k.count }}
      </NTag>
    </NSpace>
    <ul class="list">
      <li v-for="(s, i) in signals.slice(0, 8)" :key="i">
        <NTag size="tiny" :bordered="false">{{ s.kind }}</NTag>
        <NText depth="3" style="font-size: var(--fs-sm)">{{ s.detail ?? "-" }}</NText>
      </li>
    </ul>
  </template>
</template>

<style scoped>
.list {
  list-style: none;
  margin: 0;
  padding: 0;
}
.list li {
  align-items: baseline;
  display: flex;
  gap: var(--sp-2);
  margin: var(--sp-1) 0;
}
</style>
