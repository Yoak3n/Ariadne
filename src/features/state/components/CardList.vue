<script setup lang="ts">
/** 卡片列表内容：落卡理由 / 沉淀来源 / 概念 + 一句话；带处置动作（设计 5.4）。 */

import { NButton, NEmpty, NInput, NSpace, NTag, NText } from "naive-ui";
import { ref } from "vue";

import type { CardAction, CardRow } from "../../../shared/types";

defineProps<{ cards: CardRow[] }>();

const emit = defineEmits<{ action: [a: CardAction] }>();

const editingId = ref<string | null>(null);
const draft = ref("");

function startEdit(c: CardRow): void {
  editingId.value = c.id;
  draft.value = c.one_line;
}

function commitEdit(c: CardRow): void {
  const v = draft.value.trim();
  editingId.value = null;
  if (v && v !== c.one_line) {
    emit("action", { kind: "edit", cardId: c.id, oneLine: v });
  }
}
</script>

<template>
  <NEmpty v-if="!cards.length" size="small" description="还没有卡片" />
  <ul v-else class="list">
    <li v-for="c in cards" :key="c.id">
      <div class="head">
        <NTag size="tiny" :bordered="false">{{ c.reason }}</NTag>
        <NTag size="tiny" :bordered="false">{{ c.origin }}</NTag>
        <NTag size="tiny" :bordered="false">{{ c.source_grade }}</NTag>
        <NTag v-if="c.doubt_flag" size="tiny" type="warning" :bordered="false">存疑</NTag>
        <NText strong style="font-size: var(--fs-md)">{{ c.concept }}</NText>
        <NSpace :size="2" style="margin-left: auto">
          <NButton size="tiny" quaternary title="改这句话" @click="startEdit(c)">改</NButton>
          <NButton
            size="tiny"
            quaternary
            :title="c.doubt_flag ? '取消存疑' : '标记存疑'"
            @click="emit('action', { kind: 'doubt', cardId: c.id, doubt: !c.doubt_flag })"
          >
            {{ c.doubt_flag ? "消疑" : "存疑" }}
          </NButton>
          <NButton
            size="tiny"
            quaternary
            type="error"
            title="撤下（进回收站，可恢复）"
            @click="emit('action', { kind: 'retire', cardId: c.id })"
          >
            撤下
          </NButton>
        </NSpace>
      </div>
      <NInput
        v-if="editingId === c.id"
        v-model:value="draft"
        size="small"
        style="margin-top: 0.25rem"
        @keyup.enter="commitEdit(c)"
        @keyup.esc="editingId = null"
      />
      <NText v-else depth="3" style="display: block; font-size: var(--fs-sm); margin-top: 0.2rem">
        {{ c.one_line }}
      </NText>
    </li>
  </ul>
</template>

<style scoped>
.list {
  list-style: none;
  margin: 0;
  padding: 0;
}
.list li {
  border-top: 1px solid var(--divider);
  padding: var(--sp-2) 0;
}
.list li:first-child {
  border-top: none;
}
.head {
  align-items: center;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1);
}
</style>
