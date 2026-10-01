<script setup lang="ts">
/** 回收站：撤下的节点与卡片（设计 5.4：删除 = retire，可恢复）。 */

import type { Trash } from "../types";

const props = defineProps<{ trash: Trash }>();

const emit = defineEmits<{ restore: [kind: "node" | "card", id: string] }>();

/** 条目总数（为 0 时整块收起）。 */
function total(): number {
  return props.trash.nodes.length + props.trash.cards.length;
}
</script>

<template>
  <section v-if="total()" class="panel">
    <h2>回收站 <span class="count">{{ total() }} 项</span></h2>
    <ul class="list">
      <li v-for="n in trash.nodes" :key="n.id">
        <span class="tag">节点</span>
        <span class="name">{{ n.label }}</span>
        <span class="why">{{ n.retire_reason ?? "" }}</span>
        <button class="btn" type="button" @click="emit('restore', 'node', n.id)">恢复</button>
      </li>
      <li v-for="c in trash.cards" :key="c.id">
        <span class="tag">卡片</span>
        <span class="name">{{ c.concept }}</span>
        <span class="why">{{ c.retire_reason ?? "" }}</span>
        <button class="btn" type="button" @click="emit('restore', 'card', c.id)">恢复</button>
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
  align-items: baseline;
  display: flex;
  gap: 0.35rem;
  padding: 0.15rem 0;
}
.tag {
  border: 1px solid var(--line);
  border-radius: 4px;
  color: var(--fg-dim);
  flex: none;
  font-size: 0.7rem;
  padding: 0 0.3em;
}
.name {
  flex: none;
  font-weight: 600;
}
.why {
  color: var(--fg-dim);
  flex: 1;
}
.btn {
  background: var(--bg-soft);
  border: 1px solid var(--line);
  border-radius: 4px;
  color: inherit;
  cursor: pointer;
  flex: none;
  font-size: 0.72rem;
  padding: 0.1em 0.5em;
}
.btn:hover {
  border-color: var(--accent);
}
.count {
  color: var(--fg-dim);
  font-size: 0.8rem;
  font-weight: 400;
  margin-left: 0.4rem;
}
</style>
