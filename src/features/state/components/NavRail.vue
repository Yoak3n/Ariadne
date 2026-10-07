<script setup lang="ts">
/**
 * 左抽屉内容：知识树（定位）。
 *
 * 会话树已挪到自己的主视图（画布）——它跟「我在哪、图长什么样」不是一类东西：
 * 前者是**岔路结构**，要的是空间；后者是**定位信息**，要的是随手可查。
 *
 * 「概览 + 校准」从这里**移走了**（去右抽屉的「概览」标签页）：
 * 同一类信息只留一个入口，是这轮重构治「找不到东西」的主要手段。
 * 这里因此只剩知识树一件事，标题也交给外面的 [`Drawer`] 提供。
 */

import { NScrollbar, NTag } from "naive-ui";

import NodeTree from "./NodeTree.vue";
import type { NodeAction, NodeRow } from "../../../shared/types";

defineProps<{
  nodes: NodeRow[];
  selected: string | null;
}>();

const emit = defineEmits<{
  nodeAction: [a: NodeAction];
  nodeSelect: [id: string];
  nodeLocate: [id: string];
}>();
</script>

<template>
  <div class="nav">
    <div class="nav__meta">
      <NTag size="tiny" :bordered="false">{{ nodes.length }} 个节点</NTag>
    </div>
    <NScrollbar class="nav__tree">
      <div class="nav__pad">
        <NodeTree
          :nodes="nodes"
          :selected="selected"
          @action="(a) => emit('nodeAction', a)"
          @select="(id) => emit('nodeSelect', id)"
          @locate="(id) => emit('nodeLocate', id)"
        />
      </div>
    </NScrollbar>
  </div>
</template>

<style scoped>
.nav {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
}
.nav__meta {
  border-bottom: 1px solid var(--divider);
  flex: 0 0 auto;
  padding: var(--sp-2) var(--sp-3);
}
.nav__tree {
  flex: 1;
  min-height: 0;
}
.nav__pad {
  padding: var(--sp-2) var(--sp-3);
}
</style>
