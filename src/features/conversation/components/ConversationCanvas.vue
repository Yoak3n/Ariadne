<script setup lang="ts">
/**
 * 会话画布（主视图）：**会话树 + 选中分支的对话**，一个视图里既看结构又读内容。
 *
 * 为什么合成一个视图：树知道结构（谁挂在谁下面、在第几轮分岔），消息知道内容
 * （那轮谈了什么）——它们是同一件事的两面。拆成两个主视图时，用户要来回切才能
 * 把「这条支线在讲什么」和「它在树的哪儿」对上。现在：
 *
 * - 左：会话树画布，**每张卡片带着自己那段对话的轮数与最近一句**，点即切换；
 * - 右：选中分支的完整对话（复用阅读管道 `DocStream`：一轮一块 + 虚拟化）；
 * - 下：输入框，发到当前选中的分支里。
 *
 * 几何与视图模型在 `useConversationCanvas`（可单测的纯逻辑）；本文件只管画。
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
import DocStream from "../../../shared/reading/DocStream.vue";
import { useCanvasViewport } from "../../../shared/composables/useCanvasViewport";
import {
  CARD_H,
  CARD_W,
  GHOST_ID,
  useConversationCanvas,
} from "../composables/useConversationCanvas";
import { trunkToNull } from "../lib/branch";
import type { BranchNode, ChatMessage, DocBlock, TermRow } from "../../../shared/types";

const props = defineProps<{
  tree: BranchNode | null;
  messages: ChatMessage[];
  /** 下一轮说在哪条支线（null = 主干）。 */
  active: string | null;
  busy: boolean;
  /** 支线 id → 标签（块头行标归属用）。 */
  branchLabels: Record<string, string>;
  /** 已知术语（正文里据此渲染 chip）。 */
  terms: TermRow[];
}>();

const emit = defineEmits<{
  focus: [id: string | null];
  open: [label: string, parent: string | null];
  fold: [id: string, summary: string];
  send: [text: string];
  ask: [term: string];
}>();

const canvas = useConversationCanvas(() => ({
  tree: props.tree,
  messages: props.messages,
  active: props.active,
  branchLabels: props.branchLabels,
}));

/** 选中分支那段对话 → 正文块（方案 A 的排版单位）。 */
const blocks = computed<DocBlock[]>(() => {
  const key = props.active ?? "trunk";
  return props.messages
    .filter((m) => (m.branch ?? "trunk") === key)
    .map((m, i) => ({
      id: `${key}-${i}`,
      role: m.role,
      title: m.role === "user" ? `第 ${i + 1} 轮 · 你` : `第 ${i + 1} 轮 · ${canvas.selectedLabel.value}`,
      markdown: m.text,
      branch: m.branch ?? null,
      sediment: m.sediment,
      error: m.error,
    }));
});

/** 画布舞台元素与适配（适配逻辑在 `shared/composables/useCanvasViewport`）。 */
const stageEl = useTemplateRef<HTMLElement>("stage");
const { fitNow, fitIfAuto, markUserMoved } = useCanvasViewport({
  stage: stageEl,
  content: () => canvas.box.value,
  cardWidth: CARD_W,
  cardHeight: CARD_H,
});

// 结构变了（新开支线 / 折叠）也要重适配，否则新卡片可能落在视野外
watch(() => canvas.count.value, fitIfAuto);

/** 点卡片 = 切换「下一轮说在哪儿」；占位卡不是分支，点了不做事。 */
function onNodeClick(id: string): void {
  if (id === GHOST_ID) return;
  emit("focus", trunkToNull(id));
}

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

/** 主干不能折叠（折叠的是支线）。 */
const canFold = computed(() => props.active !== null);

</script>

<template>
  <div class="conv" :class="{ 'conv--dragging': dragging }">
    <!-- 左：会话树画布 -->
    <section class="conv__tree" :style="{ flexBasis: `${splitRatio * 100}%` }">
      <TreeToolbar
        :branches="Math.max(0, canvas.count.value - 1)"
        :can-fold="canFold"
        @fit="fitNow"
        @open="(label) => emit('open', label, active)"
        @fold="(summary) => active && emit('fold', active, summary)"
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

    <!-- 右：选中分支的对话 -->
    <section class="conv__thread">
      <header class="bar">
        <NTag size="tiny" :type="active === null ? 'default' : 'primary'" :bordered="false">
          {{ active === null ? "主干" : `支线 ${canvas.selectedLabel.value}` }}
        </NTag>
        <NText depth="3" class="bar__hint">
          {{ canvas.selectedTurns.value }} 轮
          <template v-if="active !== null"> · 这里说的话不回流主干</template>
        </NText>
      </header>

      <div class="stream">
        <NEmpty
          v-if="!blocks.length"
          class="stream__empty"
          :description="
            active === null
              ? '问点什么。主干会先看你的图谱、术语表、当前位置和待补项再回答。'
              : '这条支线还没聊过。在下面接着说，不会打扰主干。'
          "
        />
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
        :in-branch="active !== null"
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
