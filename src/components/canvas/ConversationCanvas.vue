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
import { computed, nextTick, onMounted, ref, useTemplateRef, watch } from "vue";

import BranchCard from "./BranchCard.vue";
import ChatComposer from "./ChatComposer.vue";
import TreeToolbar from "./TreeToolbar.vue";
import DocStream from "../DocStream.vue";
import { CARD_H, CARD_W, useConversationCanvas } from "../../composables/useConversationCanvas";
import { trunkToNull } from "../../lib/branch";
import type { BranchNode, ChatMessage, DocBlock, TermRow } from "../../types";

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

/** 首次有内容时自动适应窗口一次（之后交给用户）。 */
const stageEl = useTemplateRef<HTMLElement>("stage");
let fitted = false;

async function fit(): Promise<void> {
  const el = stageEl.value;
  if (!el || !canvas.count.value) return;
  await nextTick();
  const viewport = el.querySelector(".vue-flow__viewport") as HTMLElement | null;
  if (!viewport) return;
  const w = el.clientWidth;
  const h = el.clientHeight;
  const box = canvas.box.value;
  const scale = Math.min((w - 48) / (box.width + CARD_W), (h - 48) / (box.height + CARD_H), 1);
  viewport.style.transform = `translate(${(w - (box.width + CARD_W) * scale) / 2}px, ${
    (h - box.height * scale) / 2
  }px) scale(${scale})`;
}

watch(
  () => canvas.count.value,
  (n) => {
    if (n > 0 && !fitted) {
      fitted = true;
      void fit();
    }
  },
);

onMounted(() => {
  requestAnimationFrame(() => {
    if (canvas.count.value) {
      fitted = true;
      void fit();
    }
  });
});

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
        @fit="fit"
        @open="(label) => emit('open', label, active)"
        @fold="(summary) => active && emit('fold', active, summary)"
      />

      <div ref="stage" class="stage">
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
          @node-click="(e) => emit('focus', trunkToNull(String(e.node.id)))"
        >
          <template #node-branch="cardProps">
            <BranchCard v-bind="cardProps" />
          </template>
        </VueFlow>
        <p v-if="canvas.count.value <= 1" class="empty">
          还没有支线。点卡片切换在哪儿说话：主干谈主线，支线谈岔路——
          支线里说的话不回流主干，只有折叠时写的那句摘要回流。
        </p>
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
.empty {
  color: var(--fg-dim);
  font-size: var(--fs-sm);
  left: var(--sp-4);
  line-height: var(--lh-base);
  margin: 0;
  max-width: 20rem;
  position: absolute;
  top: var(--sp-4);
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
