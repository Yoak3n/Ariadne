<script setup lang="ts">
/**
 * 术语表内容：一句话解释 + 认识等级 + 出处 + 未接触的前置（设计 5.7 的可见面）。
 *
 * 「未接触的前置」是最该突出的信息：它说明解释为什么到此为止，
 * 也告诉用户下一步该补哪个词。
 */

import { NEmpty, NTag, NText } from "naive-ui";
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
  <NEmpty v-if="!terms.length" size="small" description="还没有术语" />
  <ul v-else class="list">
    <li v-for="t in terms" :key="t.id">
      <div class="row">
        <NTag size="tiny" :bordered="false">{{ t.familiarity }}</NTag>
        <NText strong style="font-size: 13px">{{ t.term }}</NText>
        <NText v-if="t.source_id" depth="3" style="font-size: 11px">
          · {{ titleOf.get(t.source_id) ?? "有出处" }}
        </NText>
      </div>
      <NText v-if="t.definition" depth="3" class="def">{{ t.definition }}</NText>
      <NText v-if="unmetPrereqs(t).length" type="warning" class="blocked">
        前置未接触：{{ unmetPrereqs(t).join("、") }} —— 讲到这儿为止
      </NText>
    </li>
  </ul>
</template>

<style scoped>
.list {
  font-size: 0.84rem;
  list-style: none;
  margin: 0;
  padding: 0;
}
.list li {
  margin: 0.25rem 0;
}
.row {
  align-items: baseline;
  display: flex;
  flex-wrap: wrap;
  gap: 0.3rem;
}
.def {
  display: block;
  font-size: 12px;
  margin-left: 0.2rem;
}
.blocked {
  display: block;
  font-size: 11px;
  margin-left: 0.2rem;
}
</style>
