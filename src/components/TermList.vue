<script setup lang="ts">
/** 术语表：认识等级 + 出处（术语爆炸治理的可见面）。 */

import { computed } from "vue";

import type { SourceRow, TermRow } from "../types";

const props = defineProps<{
  terms: TermRow[];
  sources: SourceRow[];
}>();

/** 来源行 id → 标题。 */
const titleOf = computed(() => {
  const m = new Map<string, string>();
  for (const s of props.sources) m.set(s.id, s.title);
  return m;
});
</script>

<template>
  <section class="panel">
    <h2>术语表 <span class="count">{{ terms.length }} 条</span></h2>
    <p v-if="!terms.length" class="empty">（空）</p>
    <ul v-else class="list">
      <li v-for="t in terms" :key="t.id">
        <span class="tag">{{ t.familiarity }}</span>
        <span class="term">{{ t.term }}</span>
        <span v-if="t.source_id" class="src">· {{ titleOf.get(t.source_id) ?? "有出处" }}</span>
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
.tag {
  border: 1px solid var(--line);
  border-radius: 4px;
  color: var(--fg-dim);
  font-size: 0.7rem;
  margin-right: 0.35rem;
  padding: 0 0.3em;
}
.src {
  color: var(--fg-dim);
  font-size: 0.78rem;
  margin-left: 0.3rem;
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
