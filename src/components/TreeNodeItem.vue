<script setup lang="ts">
/** 节点树单项：递归渲染自身与子节点（组件自引用）+ 动作工具栏。 */

import type { TreeNode } from "../lib/tree";
import type { NodeAction, NodeRow } from "../types";
import NodeActions from "./NodeActions.vue";

defineProps<{
  item: TreeNode;
  nodes: NodeRow[];
}>();

const emit = defineEmits<{ action: [a: NodeAction] }>();
</script>

<template>
  <li class="node">
    <span class="node__label">{{ item.node.label }}</span>
    <span class="node__tags">
      <span class="tag">{{ item.node.evidence_grade }}</span>
      <span class="tag">{{ item.node.lifecycle }}</span>
    </span>
    <NodeActions :node="item.node" :nodes="nodes" @action="(a) => emit('action', a)" />
    <ul v-if="item.children.length" class="node__children">
      <TreeNodeItem
        v-for="c in item.children"
        :key="c.node.id"
        :item="c"
        :nodes="nodes"
        @action="(a) => emit('action', a)"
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
.node__children {
  border-left: 1px solid var(--line);
  list-style: none;
  margin: 0.15rem 0 0.15rem 0.5rem;
  padding-left: 0.7rem;
}
</style>
