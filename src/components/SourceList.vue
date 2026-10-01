<script setup lang="ts">
/** 来源清单：等级 + 标题 + 网址（回溯入口）。 */

import type { SourceRow } from "../types";

defineProps<{ sources: SourceRow[] }>();
</script>

<template>
  <section class="panel">
    <h2>来源 <span class="count">{{ sources.length }} 条</span></h2>
    <p v-if="!sources.length" class="empty">（空）</p>
    <ul v-else class="list">
      <li v-for="s in sources" :key="s.id">
        <span class="tag">{{ s.grade }}</span>
        <a v-if="s.url" :href="s.url" target="_blank" rel="noreferrer">{{ s.title }}</a>
        <span v-else>{{ s.title }}</span>
      </li>
    </ul>
  </section>
</template>

<style scoped>
.list {
  list-style: none;
  margin: 0;
  padding: 0;
  font-size: 0.85rem;
}
.list li {
  margin: 0.15rem 0;
}
.count {
  color: var(--fg-dim);
  font-size: 0.8rem;
  font-weight: 400;
  margin-left: 0.4rem;
}
.tag {
  border: 1px solid var(--line);
  border-radius: 4px;
  color: var(--fg-dim);
  font-size: 0.7rem;
  margin-right: 0.35rem;
  padding: 0 0.3em;
}
.empty {
  color: var(--fg-dim);
  font-size: 0.85rem;
  margin: 0;
}
a {
  color: var(--accent);
}
</style>
