<script setup lang="ts">
/**
 * 课程级弹窗组：调整课程 / 重开课程。
 *
 * 抽出来是因为 `App.vue` 已经接近 500 行硬限：这里只放「哪个弹窗开着」与
 * 对外暴露的两个入口；弹窗自己的 API 调用与状态各自在组件里。
 */
import { ref } from "vue";

import CourseRestartDialog from "./CourseRestartDialog.vue";
import CourseRevisionDialog from "./CourseRevisionDialog.vue";
import type { DomainRow } from "../../shared/types";

const props = defineProps<{
  currentDomain: DomainRow | null;
  /** 需求原文（会话键）。 */
  current: string | null;
  currentTitle: string | null;
  /** 上课 / 检查 / 删除中：两个入口都禁用。 */
  busy: boolean;
}>();

const emit = defineEmits<{ done: [] }>();

const showRevision = ref(false);
const showRestart = ref(false);

function requestRevise(): void {
  if (props.currentDomain) showRevision.value = true;
}

function requestRestart(): void {
  if (props.currentDomain) showRestart.value = true;
}

defineExpose({ requestRevise, requestRestart });
</script>

<template>
  <CourseRevisionDialog
    v-model:show="showRevision"
    :domain-id="props.currentDomain?.id ?? null"
    :domain="props.current ?? ''"
    :domain-title="props.currentTitle"
    :busy="props.busy"
    @done="emit('done')"
  />
  <CourseRestartDialog
    v-model:show="showRestart"
    :domain-id="props.currentDomain?.id ?? null"
    :domain="props.current ?? ''"
    :domain-title="props.currentTitle"
    :external-busy="props.busy"
    @done="emit('done')"
  />
</template>
