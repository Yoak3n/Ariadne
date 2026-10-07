<script setup lang="ts">
/** 节点树内容：把平铺节点交给纯函数建树，再交给递归项渲染。 */

import { NText } from "naive-ui";
import { computed } from "vue";

import { buildTree } from "../../../shared/lib/tree";
import type { NodeAction, NodeRow } from "../../../shared/types";
import TreeNodeItem from "./TreeNodeItem.vue";

const props = defineProps<{ nodes: NodeRow[]; selected?: string | null }>();

const emit = defineEmits<{
  action: [a: NodeAction];
  /** 单击选中（只高亮）。 */
  select: [id: string];
  /** 双击在图谱里定位（等价于「带我去看这个概念」）。 */
  locate: [id: string];
}>();

const roots = computed(() => buildTree(props.nodes));
</script>

<template>
  <div>
    <NText depth="3" style="display: block; font-size: var(--fs-xs); margin-bottom: 0.35rem">
      悬停可「我懂了 / +待补 / 改名 / 挪位 / 撤下」；双击在图谱中定位
    </NText>
    <ul class="tree">
      <TreeNodeItem
        v-for="(r, i) in roots"
        :key="r.node.id"
        :item="r"
        :nodes="nodes"
        :selected="selected ?? null"
        :idx="i"
        :siblings="roots.length"
        @action="(a) => emit('action', a)"
        @select="(id) => emit('select', id)"
        @locate="(id) => emit('locate', id)"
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
