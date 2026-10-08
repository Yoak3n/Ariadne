<script setup lang="ts">
/**
 * 会话画布（主视图）：**会话树（分支 + 轮）+ 选中节点的对话**，一个视图里既看结构又读内容。
 *
 * 为什么合成一个视图：树知道结构（谁挂在谁下面、子分支分岔在哪一轮），轮卡片知道内容
 * （那一轮谈了什么）——它们是同一件事的两面。拆成两个主视图时，用户要来回切才能
 * 把「这条支线在讲什么」和「它在树的哪儿」对上。现在（ADR-0008）：
 *
 * - 左：会话树画布，**分支卡**带自己的轮数与最近一句，**轮卡**带这一轮的用户消息与回复；
 * - 右：选中节点的对话（选中轮 = 就那一轮；选中分支 = 这条分支的全部轮）；
 * - 下：输入框，发到**选中节点所在的分支**里。
 *
 * 内容全部来自后端投影 `learning_session_turns`（事实源 `session.jsonl`），
 * 前端不再自己攒对话——所以重启之后正文还在。
 *
 * 几何与视图模型在 `useConversationCanvas`（纯逻辑）；本文件只管画。
 * 布局用**可拖的分隔条**：读正文要宽还是扫结构要宽，取决于当下在干什么。
 */

import { VueFlow } from "@vue-flow/core";
import "@vue-flow/core/dist/style.css";
import "@vue-flow/core/dist/theme-default.css";
import { NEmpty, NTag, NText } from "naive-ui";
import { computed, ref, useTemplateRef, watch } from "vue";

import BranchCard from "./BranchCard.vue";
import ChatComposer from "./ChatComposer.vue";
import TreeToolbar from "./TreeToolbar.vue";
import TurnCard from "./TurnCard.vue";
import DocStream from "../../../shared/reading/DocStream.vue";
import { useCanvasViewport } from "../../../shared/composables/useCanvasViewport";
import {
  CARD_H,
  CARD_W,
  GHOST_ID,
  useConversationCanvas,
} from "../composables/useConversationCanvas";
import { threadBlocks, TRUNK_ID } from "../lib/branch";
import type { Sediment } from "../composables/useChatLine";
import type { SessionNode, TermRow } from "../../../shared/types";

const props = defineProps<{
  tree: SessionNode | null;
  /** 选中的节点键（分支键或轮键）。 */
  selected: string | null;
  busy: boolean;
  /** 支线 id → 标签（正文块头行标归属用）。 */
  branchLabels: Record<string, string>;
  /** 已知术语（正文里据此渲染 chip）。 */
  terms: TermRow[];
  /** 最近一轮的沉淀计数（投影里没有这层信息）。 */
  sediment: Sediment | null;
  /** 会话日志降级说明（后端带出来的）。 */
  warning: string | null;
}>();

const emit = defineEmits<{
  focus: [id: string];
  open: [label: string, parent: string | null];
  fold: [id: string, summary: string];
  send: [text: string];
  ask: [term: string];
}>();

const canvas = useConversationCanvas(() => ({
  tree: props.tree,
  selected: props.selected,
  branchLabels: props.branchLabels,
}));

/** 分支键 → 显示名（正文块头行用）。 */
function titleOfBranch(id: string): string {
  if (id === TRUNK_ID) return "主干";
  return props.branchLabels[id] ?? id;
}

/** 选中节点的对话 → 正文块（方案 A 的排版单位）。 */
const blocks = computed(() => threadBlocks(props.tree, props.selected, titleOfBranch));

/** 选中的是不是支线（输入框文案与「会不会回流主干」都看它）。 */
const inBranch = computed(() => canvas.selectedBranch.value !== TRUNK_ID);

/** 占位卡不是节点，点了不做事。 */
function onNodeClick(id: string): void {
  if (id === GHOST_ID) return;
  emit("focus", id);
}

/** 画布舞台元素与适配（适配逻辑在 `shared/composables/useCanvasViewport`）。 */
const stageEl = useTemplateRef<HTMLElement>("stage");
const { fitNow, fitIfAuto, markUserMoved } = useCanvasViewport({
  stage: stageEl,
  content: () => canvas.box.value,
  cardWidth: CARD_W,
  cardHeight: CARD_H,
});

// 结构变了（新开分支 / 新的一轮）也要重适配，否则新卡片可能落在视野外
watch(() => canvas.count.value, fitIfAuto);

/** 左右分栏：可拖的分隔条（比例，0.2–0.75）。 */
const splitRatio = ref(0.42);
const dragging = ref(false);

function startDrag(e: PointerEvent): void {
  dragging.value = true;
  const startX = e.clientX;
  const startRatio = splitRatio.value;
  const total = (e.currentTarget as HTMLElement).parentElement?.clientWidth ?? window.innerWidth;
  const move = (ev: PointerEvent): void => {
    splitRatio.value = Math.min(0.75, Math.max(0.2, startRatio + (ev.clientX - startX) / total));
  };
  const up = (): void => {
    dragging.value = false;
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", up);
  };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", up);
}

/** 折叠的是**分支**：选中轮节点时折叠它所在的分支。主干不能折叠。 */
const canFold = computed(() => inBranch.value);

/** 空态文案：主干没聊过 / 支线没聊过。 */
const emptyText = computed(() =>
  inBranch.value
    ? "这条支线还没聊过。在下面接着说，不会打扰主干。"
    : "问点什么。主干会先看你的图谱、术语表、当前位置和待补项再回答。",
);
</script>

<template>
  <div class="conv" :class="{ 'conv--dragging': dragging }">
    <!-- 左：会话树画布 -->
    <section class="conv__tree" :style="{ flexBasis: `${splitRatio * 100}%` }">
      <TreeToolbar
        :branches="canvas.branchCount.value"
        :can-fold="canFold"
        @fit="fitNow"
        @open="(label) => emit('open', label, canvas.selectedBranch.value === TRUNK_ID ? null : canvas.selectedBranch.value)"
        @fold="(summary) => canFold && emit('fold', canvas.selectedBranch.value, summary)"
      />

      <!--
        `pointerdown` / `wheel` 判「用户动过视野」而不是听 Vue Flow 的 move 事件：
        那两个事件只可能是人发出来的，不会被我自己的 `setViewport` 误触发
        （否则首次适配就会把自动适配关掉，等于这个修复不生效）。
      -->
      <div
        ref="stage"
        class="stage"
        @pointerdown="markUserMoved"
        @wheel="markUserMoved"
      >
        <VueFlow
          :nodes="canvas.nodes.value"
          :edges="canvas.edges.value"
          :min-zoom="0.15"
          :max-zoom="2"
          :nodes-draggable="false"
          :nodes-connectable="false"
          :elements-selectable="false"
          :zoom-on-double-click="false"
          :prevent-scrolling="true"
          class="flow"
          @node-click="(e) => onNodeClick(String(e.node.id))"
        >
          <template #node-branch="cardProps">
            <BranchCard v-bind="cardProps" />
          </template>
          <template #node-turn="cardProps">
            <TurnCard v-bind="cardProps" />
          </template>
        </VueFlow>
      </div>
    </section>

    <div
      class="conv__split"
      role="separator"
      aria-orientation="vertical"
      title="拖动调整宽度"
      @pointerdown="startDrag"
    />

    <!-- 右：选中节点的对话 -->
    <section class="conv__thread">
      <header class="bar">
        <NTag size="tiny" :type="inBranch ? 'primary' : 'default'" :bordered="false">
          {{ inBranch ? `支线 ${canvas.selectedLabel.value}` : "主干" }}
        </NTag>
        <NText depth="3" class="bar__hint">
          {{ canvas.selectedTurns.value }} 轮
          <template v-if="inBranch"> · 这里说的话不回流主干</template>
        </NText>
        <NText v-if="sediment" depth="3" class="bar__hint">
          · 本轮 +{{ sediment.cards }} 卡
          <template v-if="sediment.pending"> · +{{ sediment.pending }} 待补</template>
          <template v-if="sediment.terms"> · {{ sediment.terms }} 术语</template>
          <template v-if="sediment.rejections"> · 拒收 {{ sediment.rejections }}</template>
        </NText>
      </header>

      <NText v-if="warning" type="warning" class="conv__warning">{{ warning }}</NText>

      <div class="stream">
        <NEmpty v-if="!blocks.length" class="stream__empty" :description="emptyText" />
        <DocStream
          v-else
          :blocks="blocks"
          :terms="terms"
          :branch-labels="branchLabels"
          follow
          @ask="emit('ask', $event)"
        />
        <NText v-if="busy" depth="3" class="stream__working">在想…（一轮可能几十秒）</NText>
      </div>

      <ChatComposer
        :busy="busy"
        :label="canvas.selectedLabel.value"
        :in-branch="inBranch"
        @send="(text) => emit('send', text)"
      />
    </section>
  </div>
</template>

<style scoped>
.conv {
  display: flex;
  flex: 1;
  min-height: 0;
}
.conv--dragging {
  cursor: col-resize;
  user-select: none;
}

.conv__tree {
  display: flex;
  flex-direction: column;
  flex-grow: 0;
  flex-shrink: 0;
  min-width: 0;
}
.conv__thread {
  display: flex;
  flex: 1;
  flex-direction: column;
  min-width: 0;
}

.conv__split {
  background: var(--line);
  cursor: col-resize;
  flex: 0 0 5px;
}
.conv__split:hover,
.conv--dragging .conv__split {
  background: var(--accent);
}

.conv__warning {
  background: var(--bg-hover);
  border-radius: var(--radius-sm);
  font-size: var(--fs-xs);
  margin: 0 var(--sp-3) var(--sp-1);
  padding: var(--sp-1) var(--sp-2);
}

.stage {
  background: var(--bg);
  flex: 1;
  min-height: 0;
  position: relative;
}
.flow {
  height: 100%;
  width: 100%;
}

.stream {
  flex: 1;
  min-height: 0;
  overflow: hidden;
  position: relative;
}
.stream__empty {
  margin-top: var(--sp-6);
}
.stream__working {
  bottom: var(--sp-1);
  font-size: var(--fs-sm);
  left: var(--sp-3);
  position: absolute;
}
</style>
