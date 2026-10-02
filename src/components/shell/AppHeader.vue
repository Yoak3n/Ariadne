<script setup lang="ts">
/**
 * 顶栏：标题 + 领域选择 + 库路径 + 基准开关。
 *
 * 领域选择与库路径输入原先各自是一个组件，现在合到这里——它们的全部内容就是
 * 两个 Naive UI 控件，为了两个控件各留一个文件反而更难追踪（原组件已删）。
 */

import { NButton, NInput, NSelect, NSpace, NText } from "naive-ui";
import { computed, ref, watch } from "vue";

import type { DomainRow } from "../../types";

const props = defineProps<{
  domains: DomainRow[];
  current: string | null;
  /** 当前生效的库路径（展示与兜底）。 */
  dbPath: string;
  showBench: boolean;
}>();

const emit = defineEmits<{
  select: [name: string];
  useDb: [path: string];
  toggleBench: [];
}>();

const dbDraft = ref(props.dbPath);
watch(
  () => props.dbPath,
  (v) => {
    dbDraft.value = v;
  },
);

const domainOptions = computed(() =>
  props.domains.map((d) => ({ label: d.name, value: d.name })),
);

/** NSelect 的选中值（无领域时为 null）。 */
const selected = computed(() => props.current ?? null);
</script>

<template>
  <NSpace align="center" :wrap="false" style="width: 100%">
    <NText strong style="font-size: 15px; letter-spacing: 0.02em">Ariadne</NText>

    <NSelect
      v-if="domains.length"
      :value="selected"
      :options="domainOptions"
      size="small"
      style="width: 12rem"
      placeholder="选择领域"
      @update:value="(v: string) => emit('select', v)"
    />

    <NInput
      v-model:value="dbDraft"
      size="small"
      placeholder="学习状态库路径（如 runs/state-Python.db）"
      style="width: 22rem; margin-left: auto"
      @keyup.enter="emit('useDb', dbDraft)"
    />
    <NButton size="small" @click="emit('useDb', dbDraft)">载入</NButton>

    <NButton size="small" :type="showBench ? 'primary' : 'default'" @click="emit('toggleBench')">
      {{ showBench ? "回工作台" : "承载量基准" }}
    </NButton>
  </NSpace>
</template>
