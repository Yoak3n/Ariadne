<script setup lang="ts">
/** 节点树容器：把平铺节点交给纯函数建树，再交给递归项渲染。 */

import { computed } from "vue";

import { buildTree } from "../lib/tree";
import type { NodeRow } from "../types";
import TreeNodeItem from "./TreeNodeItem.vue";

const props = defineProps<{ nodes: NodeRow[] }>();

const emit = defineEmits<{ mark: [nodeId: string, label: string] }>();

const roots = computed(() => buildTree(props.nodes));
</script>

<template>
  <section class="panel">
    <h2>全景图 <span class="count">{{ nodes.length }} 节点</span></h2>
    <ul class="tree">
      <TreeNodeItem
        v-for="r in roots"
        :key="r.node.id"
        :item="r"
        @mark="(id, label) => emit('mark', id, label)"
      />
    </ul>
  </section>
</template>

<style scoped>
.tree {
  list-style: none;
  margin: 0;
  padding-left: 0;
}
.count {
  color: var(--fg-dim);
  font-size: 0.8rem;
  font-weight: 400;
  margin-left: 0.4rem;
}
</style>
