<script setup lang="ts">
/** 待补 / 岔路清单内容：桌面端的写入面（可标已解决）。 */

import { NButton, NEmpty, NTag, NText } from "naive-ui";
import { computed } from "vue";

import type { NodeRow, PathEntryRow } from "../../../shared/types";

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
  <div>
    <NText depth="3" style="display: block; font-size: var(--fs-xs); margin-bottom: var(--sp-1)">
      {{ unresolved.length }} 项未解决——在知识地图的节点动作里点「插入『我想搞懂 X』」可标记
    </NText>
    <NEmpty v-if="!entries.length" size="small" description="还没有待补项" />
    <ul v-else class="list">
      <li v-for="e in entries" :key="e.id" :class="{ done: e.resolved_at }">
        <NTag size="tiny" :bordered="false" :type="e.kind === 'pending' ? 'default' : 'info'">
          {{ e.kind === "pending" ? "待补" : "岔路" }}
        </NTag>
        <span v-if="e.node_id" class="node">
          {{ labelOf.get(e.node_id) ?? "（节点已不在）" }}
        </span>
        <NText depth="3" class="note">{{ e.note ?? "" }}</NText>
        <NButton
          v-if="!e.resolved_at"
          size="tiny"
          quaternary
          type="primary"
          @click="emit('resolve', e.id)"
        >
          已解决
        </NButton>
      </li>
    </ul>
  </div>
</template>

<style scoped>
.list {
  font-size: var(--fs-md);
  list-style: none;
  margin: 0;
  padding: 0;
}
.list li {
  align-items: baseline;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1);
  padding: var(--sp-1) 0;
}
.list li.done {
  opacity: 0.55;
  text-decoration: line-through;
}
.node {
  flex: none;
  font-weight: 600;
}
.note {
  color: var(--fg-dim);
  flex: 1;
  font-size: var(--fs-sm);
}
</style>
