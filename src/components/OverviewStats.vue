<script setup lang="ts">
/**
 * 概览内容：11 张表行数 + 校准 + 落卡理由分布。
 *
 * **纯内容**——卡片外壳由所在栏（`shell/NavRail`）提供：外壳负责「这块叫什么」，
 * 内容负责「这块显示什么」，免得每个叶子组件各写一套 `<section class="panel">`。
 */

import { NText } from "naive-ui";
import { computed } from "vue";

import { overviewEntries, summarizeBuckets } from "../lib/tree";
import type { Bucket, Overview } from "../types";

const props = defineProps<{
  overview: Overview;
  calibration: string | null;
  cardsByReason: Bucket[];
}>();

const entries = computed(() =>
  overviewEntries(props.overview as unknown as Record<string, number>),
);
const reasonText = computed(() => summarizeBuckets(props.cardsByReason));
</script>

<template>
  <div>
    <ul class="stats">
      <li v-for="e in entries" :key="e.key">
        <NText depth="3" style="font-size: 12px">{{ e.key }}</NText>
        <NText :depth="e.count === 0 ? 3 : 1" strong style="margin-left: 0.35rem">
          {{ e.count }}
        </NText>
      </li>
    </ul>
    <NText depth="3" style="display: block; font-size: 12px">
      落卡理由分布：{{ reasonText }}
    </NText>
    <NText v-if="calibration" depth="3" class="calib" style="font-size: 11px">
      校准：{{ calibration }}
    </NText>
  </div>
</template>

<style scoped>
.stats {
  display: flex;
  flex-wrap: wrap;
  gap: 0.2rem 1rem;
  list-style: none;
  margin: 0 0 0.5rem;
  padding: 0;
}
.calib {
  display: block;
  font-family: var(--mono);
  margin-top: 0.2rem;
  word-break: break-all;
}
</style>
