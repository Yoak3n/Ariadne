<script setup lang="ts">
/**
 * 课程目录：源码 / 实验所在目录（可选）。
 *
 * Ariadne 只在里面建 `.ariadne/`（资料、笔记、抓取缓存、shell 日志），源码原样不动；
 * agent 的文件工具与命令都以这个目录为根。没有课程目录时只用参考资料讲。
 */
import { open } from "@tauri-apps/plugin-dialog";
import { NButton, NInput } from "naive-ui";
import { ref } from "vue";

const props = withDefaults(
  defineProps<{
    modelValue: string | null;
    disabled?: boolean;
  }>(),
  { disabled: false },
);
const emit = defineEmits<{ "update:modelValue": [value: string | null] }>();

const error = ref<string | null>(null);

async function pick(): Promise<void> {
  if (props.disabled) return;
  error.value = null;
  try {
    const picked = await open({ directory: true, multiple: false });
    const path = Array.isArray(picked) ? picked[0] : picked;
    if (typeof path === "string" && path) emit("update:modelValue", path);
  } catch (cause) {
    error.value = `打开目录选择框失败：${String(cause)}`;
  }
}

function clear(): void {
  if (props.disabled) return;
  emit("update:modelValue", null);
}
</script>

<template>
  <div class="course-dir">
    <div class="course-dir__row">
      <span class="course-dir__label">课程目录（可选）</span>
      <NInput
        :value="modelValue ?? ''"
        readonly
        size="small"
        placeholder="源码 / 实验目录（例如 xv6 checkout）"
      />
      <NButton size="small" secondary :disabled="disabled" @click="pick">选择目录</NButton>
      <NButton v-if="modelValue" size="small" quaternary :disabled="disabled" @click="clear">
        清除
      </NButton>
    </div>
    <p class="course-dir__hint">
      Ariadne 会在里面建 <code>.ariadne/</code>（资料与笔记），源码原样不动；
      讲课时 agent 的文件读写和命令都以这个目录为根。续跑时请沿用同一目录
      （资料索引在 <code>.ariadne/</code> 里）。
    </p>
    <p v-if="error" class="course-dir__error">{{ error }}</p>
  </div>
</template>

<style scoped>
.course-dir {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
}
.course-dir__row {
  align-items: center;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}
.course-dir__label {
  color: var(--fg-dim);
  font-size: var(--fs-sm);
  white-space: nowrap;
}
.course-dir__row :deep(.n-input) {
  flex: 1;
  min-width: 18rem;
}
.course-dir__hint {
  color: var(--fg-faint);
  font-size: var(--fs-xs);
  margin: 0;
}
.course-dir__error {
  color: var(--error);
  font-size: var(--fs-sm);
  margin: 0;
}
</style>
