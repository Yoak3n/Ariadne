<script setup lang="ts">
/**
 * 首次使用第 2 步：说想学什么。
 *
 * 输入的是**学习需求提示词**，不是领域名；课程名与范围由生成线结合需求 + 资料推断。
 * 这里只做 trim 与空值拦截，不改写用户输入。
 */

import { NButton, NInput } from "naive-ui";
import { computed, ref } from "vue";

import CourseDirPicker from "../../features/research/components/CourseDirPicker.vue";
import ReferencePicker from "../../features/research/components/ReferencePicker.vue";
import type { ReferenceInput } from "../../features/research/lib/references";
import { COURSE_EXAMPLES } from "../lib/onboarding";

const props = defineProps<{
  references: ReferenceInput[];
  courseDir: string | null;
}>();

const emit = defineEmits<{
  submit: [domain: string, references: ReferenceInput[], courseDir: string | null];
  back: [];
  settings: [];
  "update:references": [references: ReferenceInput[]];
  "update:courseDir": [courseDir: string | null];
}>();

const domain = ref("");
const canSubmit = computed(() => domain.value.trim().length > 0);

function submit(): void {
  if (!canSubmit.value) return;
  emit("submit", domain.value.trim(), props.references, props.courseDir);
}
</script>

<template>
  <div class="create">
    <p class="create__eyebrow">第 2 步 / 2</p>
    <h1 class="create__title">你想学什么？</h1>
    <p class="create__text">
      说说你想学什么、学到什么程度。Ariadne 会结合你给的资料，先总结出课程名和范围，
      再搭好结构、一节一节带你学。
    </p>

    <NInput
      v-model:value="domain"
      size="large"
      placeholder="例如：我想在两周内上手 Python 异步编程，能读懂现有项目"
      @keyup.enter="submit"
    />

    <div class="create__examples">
      <button
        v-for="example in COURSE_EXAMPLES"
        :key="example"
        type="button"
        class="create__example"
        @click="domain = example"
      >
        {{ example }}
      </button>
    </div>

    <ReferencePicker
      :model-value="references"
      @update:model-value="emit('update:references', $event)"
    />

    <CourseDirPicker
      :model-value="courseDir"
      @update:model-value="emit('update:courseDir', $event)"
    />

    <p class="create__hint">生成需要几分钟，期间请保持应用打开。</p>

    <div class="create__actions">
      <NButton type="primary" size="large" :disabled="!canSubmit" @click="submit">
        生成课程
      </NButton>
      <NButton quaternary @click="emit('back')">返回</NButton>
      <button type="button" class="create__link" @click="emit('settings')">模型设置</button>
    </div>
  </div>
</template>

<style scoped>
.create {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}
.create__eyebrow {
  color: var(--fg-faint);
  font-size: var(--fs-sm);
  margin: 0;
}
.create__title {
  font-size: var(--fs-xl);
  line-height: var(--lh-tight);
  margin: 0;
}
.create__text {
  color: var(--fg-dim);
  font-size: var(--fs-base);
  line-height: var(--lh-base);
  margin: 0 0 var(--sp-2);
}
.create__examples {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1);
}
.create__example {
  background: var(--bg);
  border: 1px solid var(--line);
  border-radius: var(--radius-md);
  color: var(--fg-dim);
  cursor: pointer;
  font-size: var(--fs-sm);
  padding: var(--sp-1) var(--sp-2);
}
.create__example:hover {
  border-color: var(--accent);
  color: var(--accent);
}
.create__hint {
  color: var(--fg-faint);
  font-size: var(--fs-xs);
  margin: 0;
}
.create__actions {
  align-items: center;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  margin-top: var(--sp-2);
}
.create__link {
  background: none;
  border: none;
  color: var(--fg-dim);
  cursor: pointer;
  font-size: var(--fs-sm);
  margin-left: auto;
  padding: 0;
}
.create__link:hover {
  color: var(--accent);
}
</style>
