<script setup lang="ts">
/**
 * 知识图谱画布（结构管道接入工作台）。
 *
 * 呈现方式按设计定稿：**底层存 DAG，默认渲染成树**（XMind 式思维导图），
 * 依赖关系是**可开关的叠加层**——初学者读树没有压力，术语爆炸靠依赖边治。
 *
 * 这个文件只做装配：状态与视口在 `composables/useGraphCanvas.ts`，
 * 工具条在 `GraphToolbar.vue`，卡片在 `NodeCard.vue`，纯几何在 `lib/mindmap.ts`。
 */

import { VueFlow } from "@vue-flow/core";
import "@vue-flow/core/dist/style.css";
import "@vue-flow/core/dist/theme-default.css";
import { useTemplateRef } from "vue";

import GraphToolbar from "./GraphToolbar.vue";
import NodeCard from "./NodeCard.vue";
import { useGraphCanvas } from "../../composables/useGraphCanvas";
import type { EdgeRow, NodeAction, NodeRow } from "../../types";

const props = defineProps<{
  nodes: NodeRow[];
  edges: EdgeRow[];
  /** 要居中并展开到可见的节点（左栏点进来的）。 */
  focus?: string | null;
}>();
const emit = defineEmits<{ action: [a: NodeAction]; ask: [label: string] }>();

const stageEl = useTemplateRef<HTMLElement>("stage");
const canvas = useGraphCanvas({
  stage: stageEl,
  nodes: () => props.nodes,
  edges: () => props.edges,
  focus: () => props.focus ?? null,
  onAction: (a) => emit("action", a),
});

// `toggle`（卡片折叠）由 composable 直接塞进卡片数据里，这里不用取
const { flowNodes, flowEdges, visible, collapsed, query, showAllDeps, big, foldAll, fit } = canvas;

defineExpose({ fit, reveal: canvas.reveal });
</script>

<template>
  <div class="canvas">
    <GraphToolbar
      v-model:query="query"
      v-model:show-all-deps="showAllDeps"
      :big="big"
      :level="visible.level"
      :on-screen="flowNodes.length"
      :total="visible.total"
      :collapsed-count="collapsed.size"
      @fit="fit"
      @fold-all="foldAll"
    />

    <div ref="stage" class="stage">
      <VueFlow
        :nodes="flowNodes"
        :edges="flowEdges"
        :min-zoom="0.1"
        :max-zoom="2.5"
        :nodes-draggable="false"
        :nodes-connectable="false"
        :elements-selectable="false"
        :zoom-on-double-click="false"
        :prevent-scrolling="true"
        class="flow"
      >
        <template #node-card="cardProps">
          <NodeCard v-bind="cardProps" @dblclick="emit('ask', cardProps.data.row.label)" />
        </template>
      </VueFlow>
    </div>

    <p v-if="canvas.model.value.dangling" class="hint">
      有 {{ canvas.model.value.dangling }} 条依赖边指向图外的概念（前置还没补进图谱）
    </p>
  </div>
</template>

<style scoped>
.canvas {
  display: flex;
  flex: 1;
  flex-direction: column;
  min-height: 0;
}
.stage {
  background: var(--bg);
  flex: 1;
  min-height: 0;
}
.flow {
  height: 100%;
  width: 100%;
}
.hint {
  border-top: 1px solid var(--line);
  color: var(--fg-dim);
  font-size: 0.72rem;
  margin: 0;
  padding: 0.3rem 0.5rem;
}
</style>
