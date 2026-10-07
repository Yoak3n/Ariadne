<script setup lang="ts">
/** 来源清单内容：等级 + 标题 + 网址（回溯入口）。 */

import { NEmpty, NTag } from "naive-ui";

import type { SourceRow } from "../../../shared/types";

defineProps<{ sources: SourceRow[] }>();
</script>

<template>
  <NEmpty v-if="!sources.length" size="small" description="还没有来源" />
  <ul v-else class="list">
    <li v-for="s in sources" :key="s.id">
      <NTag size="tiny" :bordered="false">{{ s.grade }}</NTag>
      <a v-if="s.url" :href="s.url" target="_blank" rel="noreferrer">{{ s.title }}</a>
      <span v-else>{{ s.title }}</span>
    </li>
  </ul>
</template>

<style scoped>
.list {
  font-size: var(--fs-md);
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
a {
  color: var(--accent);
}
</style>
