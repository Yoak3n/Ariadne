<script setup lang="ts">
/** 节点树内容：把平铺节点交给纯函数建树，再交给递归项渲染。 */

import { NText } from "naive-ui";
import { computed } from "vue";

import { buildTree } from "../lib/tree";
import type { NodeAction, NodeRow } from "../types";
import TreeNodeItem from "./TreeNodeItem.vue";

const props = defineProps<{ nodes: NodeRow[] }>();

const emit = defineEmits<{ action: [a: NodeAction] }>();

const roots = computed(() => buildTree(props.nodes));
</script>

<template>
  <div>
    <NText depth="3" style="display: block; font-size: 11px; margin-bottom: 0.35rem">
      悬停节点可「我懂了 / +待补 / 改名 / 挪位 / 撤下」
    </NText>
    <ul class="tree">
      <TreeNodeItem
        v-for="r in roots"
        :key="r.node.id"
        :item="r"
        :nodes="nodes"
        @action="(a) => emit('action', a)"
      />
    </ul>
  </div>
</template>

<style scoped>
.tree {
  list-style: none;
  margin: 0;
  padding: 0;
}
</style>
