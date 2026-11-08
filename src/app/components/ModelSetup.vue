<script setup lang="ts">
/**
 * 首次使用第 1 步：连接模型。
 *
 * 只收 API Key；端点和模型放「高级」里（缺省值已经够用）。保存与测试都走后端：
 * 配置文件路径、TOML 形状、key 权限都不在前端碰。
 *
 * 旧 key 不回显：输入框留空 = 保持现有 key（后端按这个口径处理）。
 */

import { NButton, NInput } from "naive-ui";
import { computed, ref } from "vue";

import { saveSettings, testSettings } from "../../shared/api/settings";
import type { SettingsStatus } from "../../shared/types";

const props = defineProps<{
  status: SettingsStatus | null;
  canBack?: boolean;
  /** 首次使用的第 1 步，或应用内的设置面板（只换文案与主按钮行为）。 */
  mode?: "onboarding" | "settings";
}>();
const emit = defineEmits<{ saved: [status: SettingsStatus]; back: [] }>();

/** 保存/测试后的最新状态（父组件拿到的是同一份）。 */
const current = ref<SettingsStatus | null>(props.status);
const apiKey = ref("");
const baseUrl = ref(props.status?.base_url ?? "");
const model = ref(props.status?.model ?? "");
const busy = ref(false);
const error = ref<string | null>(null);
const message = ref<string | null>(null);

const configured = computed(() => current.value?.configured ?? false);
const onboarding = computed(() => props.mode !== "settings");
const keyPlaceholder = computed(() =>
  configured.value ? "已保存，留空保持不变" : "粘贴你的 API Key",
);
const configPath = computed(() => current.value?.config_path ?? "");

/** 保存一次；`advance` 时把状态交给父组件进入下一步。 */
async function save(advance: boolean): Promise<void> {
  if (busy.value) return;
  busy.value = true;
  error.value = null;
  message.value = null;
  try {
    const next = await saveSettings(apiKey.value, baseUrl.value, model.value);
    current.value = next;
    apiKey.value = "";
    message.value = "已保存";
    if (advance) emit("saved", next);
  } catch (e) {
    error.value = String(e);
  } finally {
    busy.value = false;
  }
}

/** 保存后发一句最小请求：端点 / key / 模型任一不对都会在这里暴露。 */
async function test(): Promise<void> {
  if (busy.value) return;
  busy.value = true;
  error.value = null;
  message.value = null;
  let saved = false;
  try {
    const next = await saveSettings(apiKey.value, baseUrl.value, model.value);
    current.value = next;
    apiKey.value = "";
    saved = true;
    await testSettings();
    message.value = "连接成功";
  } catch (e) {
    error.value = saved ? `已保存，但${e}` : String(e);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <div class="setup">
    <p v-if="onboarding" class="setup__eyebrow">第 1 步 / 2</p>
    <p v-else class="setup__eyebrow">模型设置</p>
    <h1 class="setup__title">{{ onboarding ? "连接你的模型" : "模型设置" }}</h1>
    <p class="setup__text">
      {{
        onboarding
          ? "Ariadne 用你自己的 API Key 生成课程和讲课。Key 只保存在本机，不会上传。"
          : "更新 API Key、端点或模型。Key 只保存在本机，不会上传。"
      }}
    </p>

    <label class="setup__field">
      <span class="setup__label">API Key</span>
      <NInput
        v-model:value="apiKey"
        type="password"
        show-password-on="click"
        :placeholder="keyPlaceholder"
        :disabled="busy"
      />
    </label>

    <details class="setup__advanced">
      <summary class="setup__summary">高级：端点与模型</summary>
      <label class="setup__field">
        <span class="setup__label">端点</span>
        <NInput
          v-model:value="baseUrl"
          placeholder="留空使用默认端点"
          :disabled="busy"
        />
      </label>
      <label class="setup__field">
        <span class="setup__label">模型</span>
        <NInput v-model:value="model" placeholder="留空使用默认模型" :disabled="busy" />
      </label>
    </details>

    <p v-if="configPath" class="setup__path">配置文件：{{ configPath }}</p>
    <p v-if="current?.search_configured" class="setup__hint">已配置联网检索。</p>
    <p v-else class="setup__hint">
      联网检索未启用（可选）：不配置也能生成，资料会标注待核验。
    </p>

    <p v-if="error" class="setup__error">{{ error }}</p>
    <p v-else-if="message" class="setup__ok">{{ message }}</p>

    <div class="setup__actions">
      <NButton type="primary" :loading="busy" @click="save(onboarding)">
        {{ onboarding ? "保存并继续" : "保存" }}
      </NButton>
      <NButton quaternary :disabled="busy" @click="test">测试连接</NButton>
      <NButton v-if="onboarding && canBack" quaternary :disabled="busy" @click="emit('back')">
        返回
      </NButton>
    </div>
  </div>
</template>

<style scoped>
.setup {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}
.setup__eyebrow {
  color: var(--fg-faint);
  font-size: var(--fs-sm);
  margin: 0;
}
.setup__title {
  font-size: var(--fs-xl);
  line-height: var(--lh-tight);
  margin: 0;
}
.setup__text {
  color: var(--fg-dim);
  font-size: var(--fs-base);
  line-height: var(--lh-base);
  margin: 0 0 var(--sp-2);
}
.setup__field {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
}
.setup__label {
  color: var(--fg-dim);
  font-size: var(--fs-sm);
}
.setup__advanced {
  border: 1px solid var(--line);
  border-radius: var(--radius-md);
  padding: var(--sp-2);
}
.setup__summary {
  color: var(--fg-dim);
  cursor: pointer;
  font-size: var(--fs-sm);
}
.setup__advanced .setup__field {
  margin-top: var(--sp-2);
}
.setup__path,
.setup__hint {
  color: var(--fg-faint);
  font-size: var(--fs-xs);
  margin: 0;
  word-break: break-all;
}
.setup__error {
  color: var(--error);
  font-size: var(--fs-sm);
  margin: 0;
  white-space: pre-wrap;
}
.setup__ok {
  color: var(--ok);
  font-size: var(--fs-sm);
  margin: 0;
}
.setup__actions {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  margin-top: var(--sp-2);
}
</style>
