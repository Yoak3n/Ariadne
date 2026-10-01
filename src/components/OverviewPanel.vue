<script setup lang="ts">
/** 概览面板：11 张表行数 + 校准 + 落卡理由分布。 */

import { computed } from "vue";

import { overviewEntries, summarizeBuckets } from "../lib/tree";
import type { Bucket, Overview } from "../types";

const props = defineProps<{
  overview: Overview;
  calibration: string | null;
  cardsByReason: Bucket[];
}>();

const entries = computed(() => overviewEntries(props.overview as unknown as Record<string, number>));
const reasonText = computed(() => summarizeBuckets(props.cardsByReason));
</script>

<template>
  <section class="panel">
    <h2>学习状态概览</h2>
    <ul class="stats">
      <li v-for="e in entries" :key="e.key">
        <span class="stats__k">{{ e.key }}</span>
        <span class="stats__v" :class="{ 'stats__v--zero': e.count === 0 }">{{ e.count }}</span>
      </li>
    </ul>
    <p class="meta">落卡理由分布：{{ reasonText }}</p>
    <p v-if="calibration" class="meta meta--mono">校准：{{ calibration }}</p>
  </section>
</template>

<style scoped>
.stats {
  display: flex;
  flex-wrap: wrap;
  gap: 0.4rem 1.2rem;
  list-style: none;
  margin: 0 0 0.6rem;
  padding: 0;
}
.stats__k {
  color: var(--fg-dim);
  font-size: 0.82rem;
  margin-right: 0.35rem;
}
.stats__v {
  font-variant-numeric: tabular-nums;
  font-weight: 600;
}
.stats__v--zero {
  color: var(--fg-dim);
  font-weight: 400;
}
.meta {
  margin: 0.2rem 0 0;
  font-size: 0.82rem;
  color: var(--fg-dim);
}
.meta--mono {
  font-family: var(--mono);
  word-break: break-all;
}
</style>
