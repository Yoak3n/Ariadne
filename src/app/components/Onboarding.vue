<script setup lang="ts">
/**
 * 首次使用：欢迎 → 连接模型 → 选课 → 生成。
 *
 * 只在「库空、没有任何课程」时由 `App` 渲染。每一步只有一个主动作；
 * 生成结束后把领域名交回 `App`，由它 reload 领域并进入课程。
 *
 * 错误分工：设置读取失败在欢迎层显示；生成失败在进度层显示（`run.lastError`）。
 */

import { NButton } from "naive-ui";
import { onMounted, ref } from "vue";

import CourseCreate from "./CourseCreate.vue";
import GenerationProgress from "./GenerationProgress.vue";
import ModelSetup from "./ModelSetup.vue";
import { fetchSettingsStatus } from "../../shared/api/settings";
import { useResearchRun } from "../../features/research/composables/useResearchRun";
import type { ReferenceInput } from "../../features/research/lib/references";
import type { SettingsStatus } from "../../shared/types";

const emit = defineEmits<{ ready: [domain: string]; reload: [] }>();

type Step = "welcome" | "settings" | "create" | "generating";

const step = ref<Step>("welcome");
const checking = ref(true);
const status = ref<SettingsStatus | null>(null);
const bootError = ref<string | null>(null);
const domain = ref("");
const references = ref<ReferenceInput[]>([]);
const courseDir = ref<string | null>(null);
/** 从哪一步进的设置页：保存后回生成（重试）还是去选课。 */
const settingsReturn = ref<"welcome" | "create" | "generating">("welcome");

const { start, stop, stages, running, stopping, lastError, notes } = useResearchRun({
  onFinished: ({ ok, domain: finished }) => {
    if (ok) emit("ready", finished);
    // 失败留在生成层：lastError 已经由 composable 写好
  },
  onError: () => {
    /* 失败已进 lastError；这里不重复展示 */
  },
});

async function loadStatus(): Promise<void> {
  checking.value = true;
  bootError.value = null;
  status.value = null;
  try {
    status.value = await fetchSettingsStatus();
    step.value = status.value.configured ? "welcome" : "settings";
  } catch (e) {
    bootError.value = String(e);
  } finally {
    checking.value = false;
  }
}

onMounted(loadStatus);

/** 配置读取失败时也允许手动填写（文件可能只是格式坏了）。 */
function manualSetup(): void {
  status.value = {
    configured: false,
    base_url: "",
    model: "",
    config_path: "",
    search_configured: false,
  };
  bootError.value = null;
  step.value = "settings";
}

function startGeneration(
  name: string,
  selected: ReferenceInput[],
  dir: string | null,
): void {
  domain.value = name;
  references.value = selected;
  courseDir.value = dir;
  step.value = "generating";
  void start(name, false, selected, dir);
}

function retry(): void {
  if (!domain.value) return;
  step.value = "generating";
  void start(domain.value, true, references.value, courseDir.value);
}

function onSaved(next: SettingsStatus): void {
  status.value = next;
  if (settingsReturn.value === "generating" && domain.value) {
    step.value = "generating";
    void start(domain.value, true, references.value, courseDir.value);
    return;
  }
  step.value = "create";
}

function openSettings(returnTo: "welcome" | "create" | "generating"): void {
  settingsReturn.value = returnTo;
  step.value = "settings";
}

function onSetupBack(): void {
  step.value = settingsReturn.value === "generating" ? "generating" : settingsReturn.value;
}
</script>

<template>
  <div class="onb">
    <div class="onb__card">
      <p v-if="checking" class="onb__hint">读取设置…</p>

      <template v-else-if="bootError && !status">
        <h1 class="onb__title">设置读取失败</h1>
        <p class="onb__error">{{ bootError }}</p>
        <div class="onb__actions">
          <NButton type="primary" @click="manualSetup">手动填写</NButton>
          <NButton quaternary @click="loadStatus">重新读取</NButton>
        </div>
      </template>

      <template v-else-if="step === 'welcome'">
        <p class="onb__eyebrow">Ariadne</p>
        <h1 class="onb__title">把一门知识，变成一条能学完的主线</h1>
        <p class="onb__text">
          先帮你搭好课程结构，再一节一节陪你学。有疑问随时开分支，不打断主线。
        </p>
        <div class="onb__actions">
          <NButton type="primary" size="large" @click="step = 'create'">
            创建我的课程
          </NButton>
          <NButton quaternary @click="openSettings('welcome')">模型设置</NButton>
        </div>
        <p class="onb__foot">
          已经有课程？<button type="button" class="onb__link" @click="emit('reload')">
            重新读取
          </button>
        </p>
      </template>

      <ModelSetup
        v-else-if="step === 'settings'"
        :status="status"
        :can-back="status?.configured ?? false"
        @saved="onSaved"
        @back="onSetupBack"
      />

      <CourseCreate
        v-else-if="step === 'create'"
        v-model:references="references"
        v-model:courseDir="courseDir"
        @submit="startGeneration"
        @back="step = 'welcome'"
        @settings="openSettings('create')"
      />

      <GenerationProgress
        v-else
        :domain="domain"
        :stages="stages"
        :running="running"
        :stopping="stopping"
        :last-error="lastError"
        :notes="notes"
        @stop="stop"
        @retry="retry"
        @settings="openSettings('generating')"
        @back="step = 'create'"
      />
    </div>
  </div>
</template>

<style scoped>
.onb {
  align-items: center;
  display: flex;
  flex: 1;
  justify-content: center;
  min-height: 0;
  overflow-y: auto;
  padding: var(--sp-6);
}
.onb__card {
  background: var(--bg-soft);
  border: 1px solid var(--line);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-1);
  box-sizing: border-box;
  max-width: 36rem;
  padding: var(--sp-6);
  width: 100%;
}
.onb__eyebrow {
  color: var(--accent);
  font-size: var(--fs-sm);
  font-weight: 600;
  letter-spacing: 0.06em;
  margin: 0 0 var(--sp-1);
}
.onb__title {
  font-size: var(--fs-xl);
  line-height: var(--lh-tight);
  margin: 0 0 var(--sp-2);
}
.onb__text {
  color: var(--fg-dim);
  font-size: var(--fs-base);
  line-height: var(--lh-loose);
  margin: 0 0 var(--sp-4);
}
.onb__actions {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}
.onb__foot {
  color: var(--fg-faint);
  font-size: var(--fs-sm);
  margin: var(--sp-3) 0 0;
}
.onb__link {
  background: none;
  border: none;
  color: var(--accent);
  cursor: pointer;
  font: inherit;
  padding: 0;
  text-decoration: underline;
}
.onb__hint {
  color: var(--fg-dim);
  margin: 0;
}
.onb__error {
  color: var(--error);
  font-size: var(--fs-sm);
  margin: 0 0 var(--sp-3);
  white-space: pre-wrap;
}
</style>
