<script setup lang="ts">
/** 卡片列表：落卡理由 / 沉淀来源 / 概念 + 一句话。 */

import type { CardRow } from "../types";

defineProps<{ cards: CardRow[] }>();
</script>

<template>
  <section class="panel">
    <h2>知识卡片 <span class="count">{{ cards.length }} 张</span></h2>
    <p v-if="!cards.length" class="empty">（空）</p>
    <ul v-else class="list">
      <li v-for="c in cards" :key="c.concept">
        <div class="head">
          <span class="tag">{{ c.reason }}</span>
          <span class="tag">{{ c.origin }}</span>
          <strong>{{ c.concept }}</strong>
        </div>
        <p class="one-line">{{ c.one_line }}</p>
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
  gap: 0.3rem;
}
.tag {
  border: 1px solid var(--line);
  border-radius: 4px;
  color: var(--fg-dim);
  font-size: 0.7rem;
  padding: 0 0.3em;
}
.one-line {
  color: var(--fg-dim);
  font-size: 0.82rem;
  line-height: 1.5;
  margin: 0.25rem 0 0;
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
