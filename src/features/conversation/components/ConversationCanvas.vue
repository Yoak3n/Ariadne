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
import { NEmpty, NText } from "naive-ui";
import { computed, ref, useTemplateRef, watch } from "vue";

import BranchCard from "./BranchCard.vue";
import ChatComposer from "./ChatComposer.vue";
import ConvergeProgress from "./ConvergeProgress.vue";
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
import type { ConvergePhase, SectionPhase } from "../lib/phase";
import type { Sediment } from "../composables/useChatLine";
import type { DocBlock, SessionNode, TermRow } from "../../../shared/types";

const props = defineProps<{
  tree: SessionNode | null;
  /** 选中的节点键（分支键或轮键）。 */
  selected: string | null;
  busy: boolean;
  /** 正在到达的正文（`chat://delta` 增量；等待期间显示，轮末清空）。 */
  streaming: string;
  /** 换节阶段（`chat://phase`：收束到第几层 / 开始生成）。 */
  phase: SectionPhase | null;
  /** 已知术语（正文里据此渲染 chip）。 */
  terms: TermRow[];
  /** 最近一轮的沉淀计数（投影里没有这层信息）。 */
  sediment: Sediment | null;
  /** 会话日志降级说明（后端带出来的）。 */
  warning: string | null;
  /** 最近一次切节的收束正文（展示用；无则 null）。 */
  converge: string | null;
}>();

const emit = defineEmits<{
  focus: [id: string];
  open: [parent: string | null];
  fold: [id: string, summary: string];
  send: [text: string];
  ask: [term: string];
  /** 从某一轮分叉（主干轮卡片的「分支」；点了就开，不问名字）。 */
  branch: [parent: string | null, forkSeq: number];
  /** 收束本节并推进到下一节（主干卡片的「下一节」）。 */
  next: [];
}>();

const canvas = useConversationCanvas(() => ({
  tree: props.tree,
  selected: props.selected,
  busy: props.busy,
  streaming: props.streaming,
  phase: props.phase,
}));

/** 分支键 → 显示名（正文块头行用）。 */
/** 选中节点的对话 → 正文块（方案 A 的排版单位）。 */
const blocks = computed(() => threadBlocks(props.tree, props.selected));

/**
 * 正在收束的那一层（生成阶段与空闲时为 null）。
 *
 * 收束不产正文，它产的是「到第几层了」——所以这一段用进度条说，
 * 不占用正文流的位置（正文流只放真会变成卡片的正文）。
 */
const convergePhase = computed<ConvergePhase | null>(() => {
  const phase = props.phase;
  return props.busy && phase?.stage === "converge" ? phase : null;
});

/** 流式块在正文流里的键（一个回合一块：正文是长出来的，不是一块块冒出来的）。 */
const LIVE_ID = "__live__";

/**
 * 正文流的**实时尾部**：正在生成的那一块接在已完成的轮后面。
 *
 * 生成中的正文没有历史（还在到达），但它就是这一轮的正文——所以复用一个块
 * 而不是另开一块。轮末清空，随即由投影里的真卡片接手。
 */
const liveBlocks = computed<DocBlock[]>(() => {
  if (!props.busy || convergePhase.value) return blocks.value;
  return [
    ...blocks.value,
    {
      id: LIVE_ID,
      role: "assistant",
      // 还没有第一个字时不是「空」，是在准备（组上下文）
      title: props.streaming ? "正在生成" : "正在准备本节",
      markdown: props.streaming || "正在准备本节…",
      branch: null,
    },
  ];
});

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

/** 空态文案：主干还没开讲 / 支线还没聊过。 */
const emptyText = computed(() =>
  inBranch.value
    ? "这条支线还没聊过。在下面接着说，不会打扰主干。"
    : "主干是课程推进：当前这一节会自动开讲。若迟迟没有动静，去「知识图谱」对某个节点点「开始学习」。",
);
</script>

<template>
  <div class="conv" :class="{ 'conv--dragging': dragging }">
    <!-- 左：会话树画布 -->
    <section class="conv__tree" :style="{ flexBasis: `${splitRatio * 100}%` }">
      <TreeToolbar
        :branches="canvas.branchCount.value"
        :can-fold="canFold"
        :busy="busy"
        @fit="fitNow"
        @next="emit('next')"
        @open="emit('open', canvas.selectedBranch.value === TRUNK_ID ? null : canvas.selectedBranch.value)"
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
            <TurnCard
              v-bind="cardProps"
              @branch="(parent, forkSeq) => emit('branch', parent, forkSeq)"
            />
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
        <NText depth="3" class="bar__hint">
          {{ canvas.selectedIsTurn.value ? "只看这一轮" : `${canvas.selectedTurns.value} 轮` }}
          <template v-if="inBranch"> · 这里说的话不回流主干</template>
        </NText>
        <NText v-if="sediment" depth="3" class="bar__hint">
          · 本轮 +{{ sediment.cards }} 卡
          <template v-if="sediment.pending"> · +{{ sediment.pending }} 待补</template>
          <template v-if="sediment.terms"> · {{ sediment.terms }} 术语</template>
          <template v-if="sediment.rejections"> · 拒收 {{ sediment.rejections }}</template>
          <template v-if="sediment.corrections"> · 自动纠正 {{ sediment.corrections }} 轮</template>
        </NText>
      </header>

      <NText v-if="warning" type="warning" class="conv__warning">{{ warning }}</NText>

      <!-- 换节收束：逐级提炼的进度（收完才轮到生成，这一步十几秒起） -->
      <ConvergeProgress v-if="convergePhase" :phase="convergePhase" />

      <!-- 切节时的收束正文：主线接下来的内容就是接着它生成的 -->
      <details v-if="converge" class="conv__converge">
        <summary>本节收束</summary>
        <p>{{ converge }}</p>
      </details>

      <div class="stream">
        <!-- 收束时进度条就是那儿的话，不再叠一句空态提示 -->
        <NEmpty
          v-if="!liveBlocks.length && !convergePhase"
          class="stream__empty"
          :description="emptyText"
        />
        <DocStream
          v-else-if="liveBlocks.length"
          :blocks="liveBlocks"
          :terms="terms"
          follow
          @ask="emit('ask', $event)"
        />
      </div>

      <!-- 主线不接收用户消息（要问要答走「分支」）；支线里才有输入框 -->
      <ChatComposer
        v-if="inBranch"
        :busy="busy"
        :in-branch="inBranch"
        @send="(text) => emit('send', text)"
      />
      <p v-else class="conv__mainline">
        主线不开放输入：答题、提问请悬停某一轮点「分支」；推进下一节用左边主干卡的「下一节」。
      </p>
    </section>
  </div>
</template>

<style scoped>
.conv__mainline {
  border-top: 1px solid var(--line);
  color: var(--fg-dim);
  font-size: var(--fs-sm);
  margin: 0;
  padding: var(--sp-2) var(--sp-3);
}

.conv__converge {
  background: var(--bg-soft);
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  color: var(--fg-dim);
  font-size: var(--fs-sm);
  margin: 0 var(--sp-2) var(--sp-1);
  padding: var(--sp-1) var(--sp-2);
}
.conv__converge summary {
  cursor: pointer;
}
.conv__converge p {
  line-height: var(--lh-normal);
  margin: var(--sp-1) 0 0;
  white-space: pre-wrap;
}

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
</style>
