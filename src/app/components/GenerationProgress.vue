<script setup lang="ts">
/**
 * 首次使用的生成进度：只讲三个用户步骤，六个管线阶段只进「详情」。
 *
 * 生成是长任务：给出可停止的出口，失败给「继续生成 / 改设置 / 换个说法」，
 * 成功由父组件切进课程（这里不负责导航）。
 */

import { NButton } from "naive-ui";
import { computed } from "vue";

import { groupStages, stagePercent } from "../lib/onboarding";
import type {
  ResearchNote,
  StageProgress,
} from "../../features/research/composables/useResearchRun";

const props = defineProps<{
  domain: string;
  stages: StageProgress[];
  running: boolean;
  stopping: boolean;
  lastError: string | null;
  notes: ResearchNote[];
}>();

const emit = defineEmits<{ stop: []; retry: []; settings: []; back: [] }>();

const steps = computed(() => groupStages(props.stages));
const percent = computed(() => stagePercent(steps.value));
const tail = computed(() => props.notes.slice(-4));
</script>

<template>
  <div class="gen">
    <p class="gen__eyebrow">正在准备</p>
    <h1 class="gen__title">正在搭课程结构</h1>
    <p class="gen__request">你的需求：{{ domain }}</p>
    <p v-if="!lastError" class="gen__text">
      先把资料和结构准备好，马上就能开始第一节课。
    </p>

    <div class="gen__bar" role="progressbar" :aria-valuenow="percent" aria-valuemin="0" aria-valuemax="100">
      <div class="gen__bar-fill" :style="{ width: `${percent}%` }" />
    </div>

    <ol class="gen__steps">
      <li
        v-for="step in steps"
        :key="step.id"
        class="gen__step"
        :class="`gen__step--${step.status}`"
      >
        <span class="gen__dot" />
        <span class="gen__step-body">
          <span class="gen__step-label">{{ step.label }}</span>
          <span class="gen__step-hint">{{ step.hint }}</span>
        </span>
      </li>
    </ol>

    <div v-if="lastError" class="gen__error">
      <p class="gen__error-text">{{ lastError }}</p>
      <div class="gen__actions">
        <NButton type="primary" @click="emit('retry')">继续生成</NButton>
        <NButton quaternary @click="emit('settings')">修改设置</NButton>
        <NButton quaternary @click="emit('back')">换个说法</NButton>
      </div>
    </div>

    <div v-else-if="running" class="gen__actions">
      <NButton :loading="stopping" quaternary @click="emit('stop')">
        {{ stopping ? "正在停止…" : "停止生成" }}
      </NButton>
      <span class="gen__note">生成期间请保持应用打开</span>
    </div>

    <p v-else class="gen__done">课程准备好了，正在进入第一节课…</p>

    <details v-if="tail.length" class="gen__details">
      <summary class="gen__summary">详情</summary>
      <p v-for="(note, index) in tail" :key="index" class="gen__detail">
        <span class="gen__detail-stage">{{ note.stage }}</span>{{ note.message }}
      </p>
    </details>
  </div>
</template>

<style scoped>
.gen {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}
.gen__eyebrow {
  color: var(--fg-faint);
  font-size: var(--fs-sm);
  margin: 0;
}
.gen__title {
  font-size: var(--fs-xl);
  line-height: var(--lh-tight);
  margin: 0;
}
.gen__request {
  color: var(--fg-dim);
  font-size: var(--fs-sm);
  margin: 0;
  white-space: pre-wrap;
  word-break: break-word;
}
.gen__text {
  color: var(--fg-dim);
  font-size: var(--fs-base);
  margin: 0 0 var(--sp-1);
}
.gen__bar {
  background: var(--bg);
  border: 1px solid var(--line);
  border-radius: var(--radius-xs);
  height: 6px;
  overflow: hidden;
}
.gen__bar-fill {
  background: var(--accent);
  height: 100%;
  transition: width 0.3s ease;
}
.gen__steps {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  list-style: none;
  margin: var(--sp-1) 0 0;
  padding: 0;
}
.gen__step {
  align-items: flex-start;
  display: flex;
  gap: var(--sp-2);
}
.gen__dot {
  background: var(--line);
  border-radius: 50%;
  flex: 0 0 auto;
  height: 0.55rem;
  margin-top: 0.3rem;
  width: 0.55rem;
}
.gen__step--running .gen__dot {
  background: var(--accent);
}
.gen__step--done .gen__dot {
  background: var(--ok);
}
.gen__step-body {
  display: flex;
  flex-direction: column;
  gap: 0.1rem;
}
.gen__step-label {
  color: var(--fg-dim);
  font-size: var(--fs-md);
}
.gen__step--running .gen__step-label,
.gen__step--done .gen__step-label {
  color: var(--fg);
  font-weight: 600;
}
.gen__step-hint {
  color: var(--fg-faint);
  font-size: var(--fs-xs);
}
.gen__actions {
  align-items: center;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  margin-top: var(--sp-1);
}
.gen__note {
  color: var(--fg-faint);
  font-size: var(--fs-xs);
}
.gen__error {
  background: color-mix(in srgb, var(--error) 8%, transparent);
  border: 1px solid color-mix(in srgb, var(--error) 35%, transparent);
  border-radius: var(--radius-md);
  padding: var(--sp-2);
}
.gen__error-text {
  color: var(--error);
  font-size: var(--fs-sm);
  margin: 0 0 var(--sp-2);
  white-space: pre-wrap;
}
.gen__done {
  color: var(--ok);
  font-size: var(--fs-sm);
  margin: 0;
}
.gen__details {
  border-top: 1px solid var(--line);
  margin-top: var(--sp-2);
  padding-top: var(--sp-1);
}
.gen__summary {
  color: var(--fg-faint);
  cursor: pointer;
  font-size: var(--fs-xs);
}
.gen__detail {
  color: var(--fg-faint);
  font-size: var(--fs-xs);
  line-height: var(--lh-base);
  margin: var(--sp-1) 0 0;
  word-break: break-word;
}
.gen__detail-stage {
  color: var(--fg-dim);
  margin-right: var(--sp-1);
}
</style>
