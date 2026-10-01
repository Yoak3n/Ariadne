<script setup lang="ts">
/** 节点树单项：递归渲染自身与子节点（组件自引用）；可把节点标为待补。 */

import type { TreeNode } from "../lib/tree";

defineProps<{ item: TreeNode }>();

const emit = defineEmits<{ mark: [nodeId: string, label: string] }>();
</script>

<template>
  <li class="node">
    <span class="node__label">{{ item.node.label }}</span>
    <span class="node__tags">
      <span class="tag">{{ item.node.evidence_grade }}</span>
      <span v-if="item.node.lifecycle !== '待补'" class="tag">{{ item.node.lifecycle }}</span>
    </span>
    <button
      class="node__mark"
      type="button"
      title="标为待补"
      @click="emit('mark', item.node.id, item.node.label)"
    >
      +待补
    </button>
    <ul v-if="item.children.length" class="node__children">
      <TreeNodeItem
        v-for="c in item.children"
        :key="c.node.id"
        :item="c"
        @mark="(id, label) => emit('mark', id, label)"
      />
    </ul>
  </li>
</template>

<style scoped>
.node {
  margin: 0.15rem 0;
}
.node__label {
  font-size: 0.9rem;
}
.node__tags {
  margin-left: 0.45rem;
}
.tag {
  border: 1px solid var(--line);
  border-radius: 4px;
  color: var(--fg-dim);
  font-size: 0.7rem;
  margin-right: 0.25rem;
  padding: 0 0.3em;
}
.node__mark {
  background: none;
  border: 1px solid transparent;
  border-radius: 4px;
  color: var(--fg-dim);
  cursor: pointer;
  font-size: 0.7rem;
  margin-left: 0.3rem;
  padding: 0 0.3em;
  visibility: hidden;
}
.node:hover > .node__mark {
  visibility: visible;
}
.node__mark:hover {
  border-color: var(--accent);
  color: var(--accent);
}
.node__children {
  border-left: 1px solid var(--line);
  list-style: none;
  margin: 0.15rem 0 0.15rem 0.5rem;
  padding-left: 0.7rem;
}
</style>
