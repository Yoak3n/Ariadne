<script setup lang="ts">
/**
 * 知识图谱画布（结构管道接入工作台）。
 *
 * 呈现方式按设计定稿：**底层存 DAG，默认渲染成树**（XMind 式思维导图），
 * 依赖关系是**可开关的叠加层**——初学者读树没有压力，术语爆炸靠依赖边治。
 *
 * 这个文件只做装配：状态与视口在 `features/graph/composables/useGraphCanvas.ts`，
 * 工具条在 `GraphToolbar.vue`，依赖清单在 `DependencyStrip.vue`，
 * 卡片在 `NodeCard.vue`，纯几何在 `shared/lib/mindmap.ts`。
 */

import { VueFlow } from "@vue-flow/core";
import "@vue-flow/core/dist/style.css";
import "@vue-flow/core/dist/theme-default.css";
import { computed, ref, useTemplateRef } from "vue";

import DependencyStrip from "./DependencyStrip.vue";
import DepEdge from "./DepEdge.vue";
import GraphToolbar from "./GraphToolbar.vue";
import NodeCard from "./NodeCard.vue";
import { useGraphCanvas } from "../composables/useGraphCanvas";
import { useNodeDrag } from "../composables/useNodeDrag";
import type { EdgeRow, NodeAction, NodeRow } from "../../../shared/types";

const props = defineProps<{
  nodes: NodeRow[];
  edges: EdgeRow[];
}>();
const emit = defineEmits<{ action: [a: NodeAction]; ask: [label: string] }>();

const stageEl = useTemplateRef<HTMLElement>("stage");
const canvas = useGraphCanvas({
  stage: stageEl,
  nodes: () => props.nodes,
  edges: () => props.edges,
  onAction: (a) => emit("action", a),
});

// `toggle`（卡片折叠）由 composable 直接塞进卡片数据里，这里不用取
const {
  flowNodes,
  flowEdges,
  visible,
  level,
  collapsed,
  query,
  big,
  focusDeps,
  pin,
  foldAll,
  fit,
  model,
} = canvas;

/** 底栏的「全部依赖」展开态。 */
const showAllDeps = ref(false);

/**
 * 卡片拖拽排序：落位改的是手排顺序（`sort_index`），不是画布坐标——
 * 布局由 `tidyLayout` 算出来，拖完坐标本来就会弹回去。
 */
const drag = useNodeDrag({
  nodes: () => props.nodes,
  onReorder: (nodeId, beforeId) =>
    emit("action", { kind: "reorder_before", nodeId, beforeId }),
});

/** 全量表：把 39 条边摊成文字（图形上全画没有可读性）。 */
const allDeps = computed(() =>
  model.value.edges
    .filter((e) => e.overlay)
    .map((e) => ({
      preId: e.source,
      sucId: e.target,
      preLabel: model.value.nodes.get(e.source)?.label ?? e.source,
      sucLabel: model.value.nodes.get(e.target)?.label ?? e.target,
    })),
);

/** 点依赖清单里的一项：把焦点挪过去并居中（清单与画布要联动）。 */
function pickDep(id: string): void {
  pin(id);
  void canvas.reveal(id);
}
</script>

<template>
  <div class="canvas">
    <GraphToolbar
      v-model:query="query"
      :big="big"
      :level="level"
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
          <NodeCard
            v-bind="cardProps"
            :drag="drag"
            @dblclick="emit('ask', cardProps.data.row.label)"
          />
        </template>
        <template #edge-dep="edgeProps">
          <DepEdge v-bind="edgeProps" />
        </template>
      </VueFlow>
    </div>

    <DependencyStrip
      :deps="focusDeps"
      :all="allDeps"
      :show-all="showAllDeps"
      @pick="pickDep"
      @toggle-all="showAllDeps = !showAllDeps"
    />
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
</style>
