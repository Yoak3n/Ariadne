<script setup lang="ts">
/**
 * 术语表：一句话解释 + 认识等级 + 出处 + 未接触的前置（设计 5.7 的可见面）。
 *
 * 「未接触的前置」是这个面板最该突出的信息：它说明解释为什么到此为止，
 * 也告诉用户下一步该补哪个词。
 */

import { computed } from "vue";

import { unmetPrereqs } from "../lib/terms";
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
        <div class="row">
          <span class="tag">{{ t.familiarity }}</span>
          <span class="term">{{ t.term }}</span>
          <span v-if="t.source_id" class="src">· {{ titleOf.get(t.source_id) ?? "有出处" }}</span>
        </div>
        <p v-if="t.definition" class="def">{{ t.definition }}</p>
        <p v-if="unmetPrereqs(t).length" class="blocked">
          前置未接触：{{ unmetPrereqs(t).join("、") }} —— 讲到这儿为止
        </p>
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
.row {
  align-items: baseline;
  display: flex;
  flex-wrap: wrap;
  gap: 0.3rem;
}
.tag {
  border: 1px solid var(--line);
  border-radius: 4px;
  color: var(--fg-dim);
  font-size: 0.7rem;
  padding: 0 0.3em;
}
.term {
  font-weight: 600;
}
.src {
  color: var(--fg-dim);
  font-size: 0.78rem;
}
.def {
  color: var(--fg-dim);
  font-size: 0.78rem;
  margin: 0.1rem 0 0 0.2rem;
}
.blocked {
  color: #b8860b;
  font-size: 0.76rem;
  margin: 0.1rem 0 0 0.2rem;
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
