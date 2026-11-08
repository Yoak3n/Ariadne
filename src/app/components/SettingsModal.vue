<script setup lang="ts">
/**
 * 应用内模型设置（侧栏「设置」入口）。
 *
 * 首次使用走 `Onboarding` 里的同一套表单；这里只多一层弹窗与读取状态。
 * 配置路径与写入规则全在后端，前端不拼 TOML。
 */

import { NButton, NModal } from "naive-ui";
import { ref, watch } from "vue";

import ModelSetup from "./ModelSetup.vue";
import { fetchSettingsStatus } from "../../shared/api/settings";
import type { SettingsStatus } from "../../shared/types";

const props = defineProps<{ show: boolean }>();
const emit = defineEmits<{ "update:show": [show: boolean] }>();

const status = ref<SettingsStatus | null>(null);
const error = ref<string | null>(null);
const loading = ref(false);

async function load(): Promise<void> {
  loading.value = true;
  error.value = null;
  status.value = null;
  try {
    status.value = await fetchSettingsStatus();
  } catch (e) {
    error.value = String(e);
  } finally {
    loading.value = false;
  }
}

watch(
  () => props.show,
  (show) => {
    if (show) void load();
  },
  { immediate: true },
);

function close(): void {
  emit("update:show", false);
}
</script>

<template>
  <NModal
    :show="show"
    :mask-closable="true"
    @update:show="(value: boolean) => emit('update:show', value)"
  >
    <div class="settings">
      <div class="settings__head">
        <NButton quaternary size="small" @click="close">关闭</NButton>
      </div>

      <p v-if="loading" class="settings__hint">读取设置…</p>
      <template v-else-if="error">
        <p class="settings__error">{{ error }}</p>
        <NButton size="small" type="primary" @click="load">重新读取</NButton>
      </template>
      <ModelSetup v-else-if="status" mode="settings" :status="status" />
    </div>
  </NModal>
</template>

<style scoped>
.settings {
  background: var(--bg-soft);
  border: 1px solid var(--line);
  border-radius: var(--radius-lg);
  box-sizing: border-box;
  padding: var(--sp-4);
  width: min(36rem, 92vw);
}
.settings__head {
  display: flex;
  justify-content: flex-end;
  margin-bottom: var(--sp-1);
}
.settings__hint {
  color: var(--fg-dim);
  margin: 0;
}
.settings__error {
  color: var(--error);
  font-size: var(--fs-sm);
  margin: 0 0 var(--sp-2);
  white-space: pre-wrap;
}
</style>
