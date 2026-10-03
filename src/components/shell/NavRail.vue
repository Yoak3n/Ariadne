<script setup lang="ts">
/**
 * 左栏（导航）：知识树为主，概览收在底部可折叠。
 *
 * 会话树已挪到自己的主视图（画布）——它跟「我在哪、图长什么样」不是一类东西：
 * 前者是**岔路结构**，要的是空间；后者是**定位信息**，要的是常驻。
 * 挤在一起的结果是两边都看不清，这也正是原来整页滚动的原因之一。
 */

import { NCollapse, NCollapseItem, NCard, NScrollbar, NTag } from "naive-ui";

import CalibrationPanel from "../CalibrationPanel.vue";
import NodeTree from "../NodeTree.vue";
import OverviewStats from "../OverviewStats.vue";
import type { Bucket, CalibrationView, NodeAction, NodeRow, Overview } from "../../types";

defineProps<{
  overview: Overview;
  calibration: CalibrationView | null;
  calibrationSaving: boolean;
  cardsByReason: Bucket[];
  nodes: NodeRow[];
  selected: string | null;
}>();

const emit = defineEmits<{
  nodeAction: [a: NodeAction];
  nodeSelect: [id: string];
  nodeLocate: [id: string];
  calibrationSave: [values: { purpose?: string; level?: string; budget?: string }];
}>();
</script>

<template>
  <div class="rail">
    <div class="rail__head">
      <span class="rail__title">知识树</span>
      <NTag size="tiny" :bordered="false">{{ nodes.length }} 节点</NTag>
    </div>

    <NScrollbar class="rail__tree">
      <div class="rail__pad">
        <NodeTree
          :nodes="nodes"
          :selected="selected"
          @action="(a) => emit('nodeAction', a)"
          @select="(id) => emit('nodeSelect', id)"
          @locate="(id) => emit('nodeLocate', id)"
        />
      </div>
    </NScrollbar>

    <NCollapse class="rail__more" :default-expanded-names="[]">
      <NCollapseItem title="学习状态概览" name="overview">
        <NCard size="small" :bordered="false">
          <OverviewStats :overview="overview" :cards-by-reason="cardsByReason" />
          <CalibrationPanel
            :view="calibration"
            :saving="calibrationSaving"
            @save="(v) => emit('calibrationSave', v)"
          />
        </NCard>
      </NCollapseItem>
    </NCollapse>
  </div>
</template>

<style scoped>
.rail {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
}
.rail__head {
  align-items: center;
  border-bottom: 1px solid var(--line);
  display: flex;
  gap: 0.4rem;
  padding: 0.45rem 0.6rem;
}
.rail__title {
  font-size: 0.86rem;
  font-weight: 600;
}
.rail__tree {
  flex: 1;
  min-height: 0;
}
.rail__pad {
  padding: 0.5rem 0.6rem;
}
.rail__more {
  border-top: 1px solid var(--line);
  flex: 0 0 auto;
}
</style>
