<script setup lang="ts">
/**
 * 会话右栏：**当前选中位置的那一轮正文** + 抬头 + 输入 / 推进。
 *
 * 从 `ConversationCanvas` 拆出来（那边要同时管画布几何与正文流，已触到硬限）。
 * 这个组件只管「读与说」，不碰会话树坐标。
 *
 * 抬头常驻：读主干时也要知道「领域 › 当前章节 › 主干/支线」，
 * 原先那条栏只在支线或有沉淀时出现，读长文时没有任何位置感。
 */

import { NButton, NEmpty, NText } from "naive-ui";
import { computed, ref, watch } from "vue";

import ChatComposer from "./ChatComposer.vue";
import ConvergeProgress from "./ConvergeProgress.vue";
import DocStream from "../../../shared/reading/DocStream.vue";
import type { ConvergePhase } from "../lib/phase";
import type { Sediment } from "../lib/sediment";
import type { CardRow, DocBlock, TermRow } from "../../../shared/types";

const props = defineProps<{
  /** 这一轮（或选中分支最新一轮）的正文块。 */
  blocks: DocBlock[];
  terms: TermRow[];
  busy: boolean;
  /** 是否在支线里（决定底部是输入框还是「主线推进」）。 */
  inBranch: boolean;
  /** 是否已经有过至少一轮（决定主操作叫「开始第一节课」还是「下一节」）。 */
  hasTurns: boolean;
  /** 当前分支的人读标签（主线 / 支线标签）。 */
  branchLabel: string;
  /** 课程名与当前章节（抬头）。 */
  domain: string | null;
  section: string | null;
  sediment: Sediment | null;
  warning: string | null;
  converge: string | null;
  convergePhase: ConvergePhase | null;
  /** 刚点过的术语卡（`write_card` 的原文）。 */
  termCard: CardRow | null;
  /** 生成还在后台跑，而用户正在看别的卡片（给一条回到实时输出的入口）。 */
  liveBusy: boolean;
}>();

const emit = defineEmits<{
  ask: [term: string];
  send: [text: string];
  /** 收束本节并推进到下一节（主干底部的主操作）。 */
  next: [];
  /** 新开支线（主干底部；点了就在当前主干位置开）。 */
  open: [];
  /** 回到正在生成的那一轮。 */
  live: [];
}>();

/** 空态文案：主线还没开讲 / 支线还没聊过。 */
const emptyText = computed(() =>
  props.inBranch
    ? "这条支线还没聊过。在下面接着说，不会打扰主线。"
    : props.hasTurns
      ? "主线按课程顺序推进。点下面的「下一节」继续。"
      : "主线按课程顺序推进。点下面的「开始第一节课」，或从课程地图里选一节开始。",
);

/** 本轮沉淀的紧凑说法（抬头右侧一行）。 */
const sedimentText = computed(() => {
  const s = props.sediment;
  if (!s) return "";
  const parts = [`+${s.cards} 卡`];
  if (s.pending) parts.push(`+${s.pending} 待补`);
  if (s.terms) parts.push(`${s.terms} 术语`);
  if (s.rejections) parts.push(`拒收 ${s.rejections}`);
  if (s.corrections) parts.push(`纠正 ${s.corrections}`);
  return parts.join(" · ");
});

/**
 * 从「翻看别的卡片」切回实时输出时，让正文流贴底一次。
 *
 * 复用同一个滚动容器，切回来时滚动位置还停在旧正文那里；生成中的输出一直
 * 在往前长，回到实时就该看见最新一段。生成结束（busy 也变 false）不触发。
 */
const followSignal = ref(0);
watch(
  () => props.liveBusy,
  (now, before) => {
    if (before && !now && props.busy) followSignal.value += 1;
  },
);
</script>

<template>
  <section class="thread">
    <header class="bar thread__head">
      <div class="thread__where">
        <span v-if="domain" class="thread__domain">{{ domain }}</span>
        <span v-if="section" class="thread__section">{{ section }}</span>
        <span class="thread__branch">{{ branchLabel }}</span>
      </div>
      <NText v-if="sedimentText" depth="3" class="thread__meta">{{ sedimentText }}</NText>
    </header>

    <!-- 点过的术语落下什么卡（`write_card` 的原文）：秒开看的就是它 -->
    <div v-if="termCard" class="termcard">
      <NText depth="3" class="termcard__tag">卡片</NText>
      <NText strong class="termcard__name">{{ termCard.concept }}</NText>
      <NText class="termcard__line">{{ termCard.one_line }}</NText>
    </div>

    <NText v-if="warning" type="warning" class="thread__warning">{{ warning }}</NText>

    <!-- 生成还在后台跑：允许翻看别的卡片，但要能一眼回到实时输出 -->
    <div v-if="liveBusy" class="thread__livebar">
      <span class="thread__livebar-dot" />
      <span class="thread__livebar-text">后台还在继续，你先看着这一张</span>
      <NButton size="tiny" quaternary @click="emit('live')">回到实时</NButton>
    </div>

    <!-- 换节收束：逐级提炼的进度（收完才轮到生成，这一步十几秒起） -->
    <ConvergeProgress v-if="convergePhase" :phase="convergePhase" />

    <!-- 切节时的收束正文：主线接下来的内容就是接着它生成的 -->
    <details v-if="converge" class="thread__converge">
      <summary>本节收束</summary>
      <p>{{ converge }}</p>
    </details>

    <!--
      类名**不能**叫 `stream`：DocStream 的根元素（真正的滚动容器）就叫这个，
      而 Vue 会把父组件的作用域属性也打在子组件根上——两条 `.stream` 同优先级，
      靠后的一条（本文件的 `overflow: hidden`）会盖掉子组件自己的 `overflow-y: auto`，
      结果右栏只能被程序滚动、用户滚轮完全失效（2026-10-18 实测）。
    -->
    <div class="thread__stream">
      <NEmpty v-if="!blocks.length && !convergePhase" class="thread__empty" :description="emptyText" />
      <DocStream
        v-else-if="blocks.length"
        :blocks="blocks"
        :terms="terms"
        :follow-signal="followSignal"
        follow
        @ask="emit('ask', $event)"
      />
    </div>

    <!-- 支线里才收用户消息；主干只推进课程 -->
    <ChatComposer v-if="inBranch" :busy="busy" :in-branch="inBranch" @send="(text) => emit('send', text)" />
    <div v-else class="thread__mainline">
      <span class="thread__mainline-hint">主线只推进课程；提问请从某一轮开分支</span>
      <span class="thread__sp" />
      <NButton size="small" quaternary :disabled="busy" @click="emit('open')">新开支线</NButton>
      <NButton size="small" type="primary" :disabled="busy" @click="emit('next')">
        {{ hasTurns ? "下一节" : "开始第一节课" }}
      </NButton>
    </div>
  </section>
</template>

<style scoped>
.thread {
  display: flex;
  flex: 1;
  flex-direction: column;
  min-height: 0;
  min-width: 0;
}

.thread__head {
  align-items: baseline;
}
.thread__where {
  align-items: baseline;
  display: flex;
  gap: var(--sp-1);
  min-width: 0;
}
.thread__domain {
  color: var(--fg-dim);
  flex: 0 0 auto;
  font-size: var(--fs-sm);
}
.thread__section {
  font-size: var(--fs-md);
  font-weight: 600;
  max-width: 18rem;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.thread__branch {
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  color: var(--fg-dim);
  flex: 0 0 auto;
  font-size: var(--fs-xs);
  padding: 0 var(--sp-1);
}
.thread__meta {
  flex: 0 1 auto;
  font-size: var(--fs-sm);
  margin-left: auto;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.thread__sp {
  flex: 1;
}

.thread__warning {
  background: var(--bg-hover);
  border-radius: var(--radius-sm);
  font-size: var(--fs-xs);
  margin: 0 var(--sp-3) var(--sp-1);
  padding: var(--sp-1) var(--sp-2);
}

/* 后台仍在生成：一行状态 + 回到实时输出的按钮，不占正文流的位置 */
.thread__livebar {
  align-items: center;
  background: var(--bg-soft);
  border-bottom: 1px solid var(--line);
  display: flex;
  gap: var(--sp-1);
  padding: var(--sp-1) var(--sp-3);
}
.thread__livebar-dot {
  background: var(--accent);
  border-radius: 50%;
  height: 0.45em;
  width: 0.45em;
}
.thread__livebar-text {
  color: var(--fg-dim);
  font-size: var(--fs-xs);
}

.thread__converge {
  background: var(--bg-soft);
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  color: var(--fg-dim);
  font-size: var(--fs-sm);
  margin: 0 var(--sp-2) var(--sp-1);
  padding: var(--sp-1) var(--sp-2);
}
.thread__converge summary {
  cursor: pointer;
}
.thread__converge p {
  line-height: var(--lh-base);
  margin: var(--sp-1) 0 0;
  white-space: pre-wrap;
}

/* 术语的卡：一句话的沉淀，抬一档底色与正文区分 */
.termcard {
  align-items: baseline;
  background: var(--bg-raised);
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1);
  margin: var(--sp-2) var(--sp-3) 0;
  padding: var(--sp-1) var(--sp-2);
}
.termcard__tag {
  font-size: var(--fs-xs);
}
.termcard__name,
.termcard__line {
  font-size: var(--fs-sm);
}

.thread__stream {
  flex: 1;
  min-height: 0;
  overflow: hidden;
  position: relative;
}
.thread__empty {
  margin-top: var(--sp-6);
}

.thread__mainline {
  align-items: center;
  border-top: 1px solid var(--line);
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  padding: var(--sp-2) var(--sp-3);
}
.thread__mainline-hint {
  color: var(--fg-dim);
  font-size: var(--fs-sm);
}
</style>
