<script setup lang="ts">
/** 节点树单项：递归渲染自身与子节点（组件自引用）+ 动作工具栏。 */

import { NTag, NSpace } from "naive-ui";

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
    <NSpace align="center" :size="4" :wrap="false" style="display: inline-flex">
      <span class="node__label">{{ item.node.label }}</span>
      <NTag size="tiny" :bordered="false">{{ item.node.evidence_grade }}</NTag>
      <NTag size="tiny" :bordered="false">{{ item.node.lifecycle }}</NTag>
      <NodeActions :node="item.node" :nodes="nodes" @action="(a) => emit('action', a)" />
    </NSpace>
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
  margin: 0.1rem 0;
}
.node__label {
  font-size: 0.86rem;
}
.node__children {
  border-left: 1px solid var(--line);
  list-style: none;
  margin: 0.1rem 0 0.1rem 0.4rem;
  padding-left: 0.6rem;
}
</style>
