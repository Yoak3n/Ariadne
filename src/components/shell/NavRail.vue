<script setup lang="ts">
/**
 * 左栏（导航）：全景图 / 会话树 / 概览。
 *
 * 三块都是「我在哪、图长什么样、追问过什么」这类**定位信息**，所以放一栏；
 * 卡片、正文这些「内容本体」在中栏与右栏。
 *
 * 本栏自己滚动（NScrollbar），整页不滚——这是这次布局改造的核心。
 */

import { NCard, NScrollbar, NTag } from "naive-ui";
import { computed } from "vue";

import BranchPanel from "../BranchPanel.vue";
import NodeTree from "../NodeTree.vue";
import OverviewStats from "../OverviewStats.vue";
import { countBranches, openBranchCount } from "../../lib/branch";
import type { BranchNode, Bucket, NodeAction, NodeRow, Overview } from "../../types";

const props = defineProps<{
  overview: Overview;
  calibration: string | null;
  cardsByReason: Bucket[];
  nodes: NodeRow[];
  tree: BranchNode | null;
  activeBranch: string | null;
  busy: boolean;
}>();

const emit = defineEmits<{
  nodeAction: [a: NodeAction];
  focusBranch: [id: string | null];
  openBranch: [label: string, parent: string | null];
  foldBranch: [id: string, summary: string];
}>();

const branches = computed(() => countBranches(props.tree));
const running = computed(() => openBranchCount(props.tree));
</script>

<template>
  <NScrollbar class="rail">
    <div class="rail__inner">
      <NCard size="small" :title="`全景图 · ${nodes.length} 节点`">
        <template #header-extra>
          <NTag size="tiny" :bordered="false">悬停节点有操作</NTag>
        </template>
        <NodeTree :nodes="nodes" @action="(a) => emit('nodeAction', a)" />
      </NCard>

      <NCard size="small" :title="`会话树 · ${branches} 条支线（${running} 进行中）`">
        <BranchPanel
          :tree="tree"
          :active="activeBranch"
          :busy="busy"
          @focus="(id) => emit('focusBranch', id)"
          @open="(label, parent) => emit('openBranch', label, parent)"
          @fold="(id, summary) => emit('foldBranch', id, summary)"
        />
      </NCard>

      <NCard size="small" title="学习状态概览">
        <OverviewStats
          :overview="overview"
          :calibration="calibration"
          :cards-by-reason="cardsByReason"
        />
      </NCard>
    </div>
  </NScrollbar>
</template>

<style scoped>
.rail {
  height: 100%;
}
.rail__inner {
  display: flex;
  flex-direction: column;
  gap: 0.6rem;
  padding: 0.6rem;
}
</style>
