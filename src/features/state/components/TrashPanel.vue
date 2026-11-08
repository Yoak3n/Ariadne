<script setup lang="ts">
/** 回收站内容：撤下的节点与卡片（设计 5.4：删除 = retire，可恢复）。 */

import { NButton, NEmpty, NTag, NText } from "naive-ui";
import { computed } from "vue";

import type { Trash } from "../../../shared/types";

const props = defineProps<{ trash: Trash }>();

const emit = defineEmits<{ restore: [kind: "node" | "card", id: string] }>();

const total = computed(() => props.trash.nodes.length + props.trash.cards.length);
</script>

<template>
  <NEmpty v-if="!total" size="small" description="回收站是空的" />
  <ul v-else class="list">
    <li v-for="n in trash.nodes" :key="n.id">
      <NTag size="tiny" :bordered="false">节点</NTag>
      <span class="name">{{ n.label }}</span>
      <NText depth="3" class="why">{{ n.retire_reason ?? "" }}</NText>
      <NButton size="tiny" quaternary type="primary" @click="emit('restore', 'node', n.id)">
        恢复
      </NButton>
    </li>
    <li v-for="c in trash.cards" :key="c.id">
      <NTag size="tiny" :bordered="false">卡片</NTag>
      <span class="name">{{ c.concept }}</span>
      <NText depth="3" class="why">{{ c.retire_reason ?? "" }}</NText>
      <NButton size="tiny" quaternary type="primary" @click="emit('restore', 'card', c.id)">
        恢复
      </NButton>
    </li>
  </ul>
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
  padding: var(--sp-0) 0;
}
.name {
  flex: none;
  font-weight: 600;
}
.why {
  flex: 1;
  font-size: var(--fs-sm);
}
</style>
