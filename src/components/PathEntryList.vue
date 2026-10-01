<script setup lang="ts">
/** 待补 / 岔路清单：桌面端目前的写入面（可标已解决）。 */

import { computed } from "vue";

import type { NodeRow, PathEntryRow } from "../types";

const props = defineProps<{
  entries: PathEntryRow[];
  nodes: NodeRow[];
}>();

const emit = defineEmits<{ resolve: [entryId: string] }>();

/** 节点行 id → 标签（记录里存的是行 id）。 */
const labelOf = computed(() => {
  const m = new Map<string, string>();
  for (const n of props.nodes) m.set(n.id, n.label);
  return m;
});

const unresolved = computed(() => props.entries.filter((e) => !e.resolved_at));
</script>

<template>
  <section class="panel">
    <h2>
      待补 / 岔路
      <span class="count">{{ unresolved.length }} 项未解决</span>
    </h2>
    <p v-if="!entries.length" class="empty">（空）— 在左侧节点上点「+待补」可标记</p>
    <ul v-else class="list">
      <li v-for="e in entries" :key="e.id" :class="{ done: e.resolved_at }">
        <span class="tag">{{ e.kind === "pending" ? "待补" : "岔路" }}</span>
        <span v-if="e.node_id" class="node">{{ labelOf.get(e.node_id) ?? "（节点已不在）" }}</span>
        <span class="note">{{ e.note ?? "" }}</span>
        <button v-if="!e.resolved_at" class="btn" type="button" @click="emit('resolve', e.id)">
          已解决
        </button>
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
  padding: 0.2rem 0;
}
.list li.done {
  color: var(--fg-dim);
  text-decoration: line-through;
}
.tag {
  border: 1px solid var(--line);
  border-radius: 4px;
  color: var(--fg-dim);
  flex: none;
  font-size: 0.7rem;
  padding: 0 0.3em;
}
.node {
  flex: none;
  font-weight: 600;
}
.note {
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
.empty {
  color: var(--fg-dim);
  font-size: 0.85rem;
  margin: 0;
}
</style>
