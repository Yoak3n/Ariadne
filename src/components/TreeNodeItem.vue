<script setup lang="ts">
/**
 * 节点树单项：递归渲染自身与子节点（组件自引用）。
 *
 * **动作按钮脱离行流**（绝对定位贴右、悬停才显形）。原因很实在：
 * 5 个按钮按行内布局要占约 200px，与标签+徽标一起超过左栏宽度后，
 * nowrap 的 flex 行会开始收缩——而**中文的最小内容宽度就是一个字**，
 * 于是整个节点名被压成一字一行（实测根节点那项高度 6705px）。
 * 移出行流后行内只剩标签与徽标，永远不会被挤。
 */

import { NTag } from "naive-ui";

import type { TreeNode } from "../lib/tree";
import type { NodeAction, NodeRow } from "../types";
import NodeActions from "./NodeActions.vue";

defineProps<{
  item: TreeNode;
  nodes: NodeRow[];
  selected: string | null;
}>();

const emit = defineEmits<{
  action: [a: NodeAction];
  select: [id: string];
  locate: [id: string];
}>();
</script>

<template>
  <li class="node acts-host">
    <div
      class="node__row"
      :class="{ 'node__row--on': selected === item.node.id }"
      :title="`双击在图谱中定位「${item.node.label}」`"
      @click="emit('select', item.node.id)"
      @dblclick="emit('locate', item.node.id)"
    >
      <span class="node__label">{{ item.node.label }}</span>
      <NTag size="tiny" :bordered="false">{{ item.node.evidence_grade }}</NTag>
      <NTag size="tiny" :bordered="false">{{ item.node.lifecycle }}</NTag>
      <NodeActions
        :node="item.node"
        :nodes="nodes"
        @click.stop="() => {}"
        @action="(a) => emit('action', a)"
      />
    </div>
    <ul v-if="item.children.length" class="node__children">
      <TreeNodeItem
        v-for="c in item.children"
        :key="c.node.id"
        :item="c"
        :nodes="nodes"
        :selected="selected"
        @action="(a) => emit('action', a)"
        @select="(id) => emit('select', id)"
        @locate="(id) => emit('locate', id)"
      />
    </ul>
  </li>
</template>

<style scoped>
.node {
  margin: 0.05rem 0;
}
.node__row {
  align-items: center;
  border-radius: 4px;
  cursor: pointer;
  display: flex;
  gap: 0.25rem;
  padding: 0 0.15rem;
  position: relative; /* 动作按钮的定位基准 */
}
.node__row:hover {
  background: color-mix(in srgb, var(--accent) 8%, transparent);
}
.node__row--on {
  background: color-mix(in srgb, var(--accent) 16%, transparent);
}
.node__label {
  font-size: 0.86rem;
  /* 不给它收缩的余地：中文被收缩会退化成「一字一行」 */
  flex: 0 0 auto;
  overflow-wrap: anywhere;
}
.node__children {
  border-left: 1px solid var(--line);
  list-style: none;
  margin: 0.05rem 0 0.05rem 0.4rem;
  padding-left: 0.6rem;
}
</style>
