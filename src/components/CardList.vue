<script setup lang="ts">
/** 卡片列表：落卡理由 / 沉淀来源 / 概念 + 一句话；带处置动作（设计 5.4）。 */

import { ref } from "vue";

import type { CardAction, CardRow } from "../types";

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
  <section class="panel">
    <h2>知识卡片 <span class="count">{{ cards.length }} 张</span></h2>
    <p v-if="!cards.length" class="empty">（空）</p>
    <ul v-else class="list">
      <li v-for="c in cards" :key="c.id">
        <div class="head">
          <span class="tag">{{ c.reason }}</span>
          <span class="tag">{{ c.origin }}</span>
          <span class="tag">{{ c.source_grade }}</span>
          <span v-if="c.doubt_flag" class="tag tag--doubt">存疑</span>
          <strong>{{ c.concept }}</strong>
          <span class="acts">
            <button class="btn" type="button" title="改这句话" @click="startEdit(c)">改</button>
            <button
              class="btn"
              type="button"
              :title="c.doubt_flag ? '取消存疑' : '标记存疑'"
              @click="emit('action', { kind: 'doubt', cardId: c.id, doubt: !c.doubt_flag })"
            >
              {{ c.doubt_flag ? "消疑" : "存疑" }}
            </button>
            <button
              class="btn btn--danger"
              type="button"
              title="撤下（进回收站，可恢复）"
              @click="emit('action', { kind: 'retire', cardId: c.id })"
            >
              撤下
            </button>
          </span>
        </div>
        <input
          v-if="editingId === c.id"
          v-model="draft"
          class="edit"
          spellcheck="false"
          @keyup.enter="commitEdit(c)"
          @keyup.esc="editingId = null"
        />
        <p v-else class="one-line">{{ c.one_line }}</p>
      </li>
    </ul>
  </section>
</template>

<style scoped>
.list {
  list-style: none;
  margin: 0;
  padding: 0;
}
.list li {
  border-top: 1px solid var(--line);
  padding: 0.4rem 0;
}
.list li:first-child {
  border-top: none;
}
.head {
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
.tag--doubt {
  border-color: #d6a545;
  color: #b8860b;
}
.acts {
  display: inline-flex;
  gap: 0.2rem;
  margin-left: auto;
}
.btn {
  background: var(--bg-soft);
  border: 1px solid var(--line);
  border-radius: 4px;
  color: var(--fg-dim);
  cursor: pointer;
  font-size: 0.68rem;
  padding: 0 0.35em;
}
.btn:hover {
  border-color: var(--accent);
  color: var(--accent);
}
.btn--danger:hover {
  border-color: #d64545;
  color: #d64545;
}
.one-line {
  color: var(--fg-dim);
  font-size: 0.82rem;
  line-height: 1.5;
  margin: 0.25rem 0 0;
}
.edit {
  background: var(--bg-soft);
  border: 1px solid var(--accent);
  border-radius: 4px;
  color: inherit;
  font-size: 0.82rem;
  margin-top: 0.25rem;
  padding: 0.15em 0.4em;
  width: 100%;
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
