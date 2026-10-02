<script setup lang="ts">
/**
 * 消息正文：把**已知术语**渲染成可展开的 chip（设计 5.7 的内联术语卡）。
 *
 * hover 给一句话解释（+ 认识等级 + 未接触的前置），点击开一条支线追问——
 * 追问走支线车道，主线不动。匹配靠术语表（`lib/terms.ts`），不要求模型打标记。
 */

import { computed } from "vue";

import { splitTerms, termHint } from "../lib/terms";
import type { TermRow } from "../types";

const props = defineProps<{
  text: string;
  /** 已知术语（来自状态库的术语表）。 */
  terms: TermRow[];
}>();

const emit = defineEmits<{ ask: [term: string] }>();

const segments = computed(() => splitTerms(props.text, props.terms));
</script>

<template>
  <p class="body">
    <template v-for="(s, i) in segments" :key="i">
      <button
        v-if="s.kind === 'term'"
        class="chip"
        :class="{ 'chip--unmet': s.term.familiarity === '没见过' }"
        type="button"
        :title="termHint(s.term)"
        @click="emit('ask', s.text)"
      >
        {{ s.text }}
      </button>
      <span v-else>{{ s.text }}</span>
    </template>
  </p>
</template>

<style scoped>
.body {
  font-size: 0.86rem;
  line-height: 1.65;
  margin: 0.3rem 0 0;
  white-space: pre-wrap;
  word-break: break-word;
}
.chip {
  background: color-mix(in srgb, var(--accent) 10%, transparent);
  border: 1px solid color-mix(in srgb, var(--accent) 45%, transparent);
  border-radius: 4px;
  color: var(--accent);
  cursor: pointer;
  font: inherit;
  font-size: 0.86rem;
  line-height: inherit;
  padding: 0 0.25em;
  vertical-align: baseline;
}
.chip:hover {
  background: color-mix(in srgb, var(--accent) 20%, transparent);
}
/* 没见过 = 用户还没接触过：提醒「这里要停下来」，但一样可点 */
.chip--unmet {
  border-style: dashed;
}
</style>
