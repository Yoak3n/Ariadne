<script setup lang="ts">
/**
 * 图谱画布的工具条（视图徽标 / 搜索 / 依赖边开关 / 折叠 / 适应窗口）。
 *
 * 拆出来是因为 `GraphCanvas.vue` 触到软限：工具条与画布本体是两件事，
 * 前者是纯展示 + 抛意图，后者管视口与几何。
 */

import { NButton, NInput, NTag } from "naive-ui";

import { LOD_LABEL } from "../composables/useGraphCanvas";

defineProps<{
  /** 大图才显示 LOD 与同屏数（小图全画，报出来是噪声）。 */
  big: boolean;
  level: string;
  /** 同屏渲染的卡片数。 */
  onScreen: number;
  total: number;
  collapsedCount: number;
}>();

const query = defineModel<string>("query", { required: true });

defineEmits<{ fit: []; foldAll: [] }>();
</script>

<template>
  <div class="bar">
    <NInput v-model:value="query" size="tiny" clearable placeholder="找概念…" class="bar__q" />
    <NTag v-if="big" size="tiny" :bordered="false">
      {{ LOD_LABEL[level] ?? level }} · 同屏 {{ onScreen }}/{{ total }}
    </NTag>
    <span class="bar__hint">滚轮缩放 · 拖拽平移 · 点卡片看它的前置/后继</span>
    <span class="bar__sp" />
    <NButton size="tiny" quaternary @click="$emit('foldAll')">
      {{ collapsedCount ? "全部展开" : "全部折叠" }}
    </NButton>
    <NButton size="tiny" quaternary @click="$emit('fit')">适应窗口</NButton>
  </div>
</template>

<style scoped>
.bar {
  align-items: center;
  border-bottom: 1px solid var(--line);
  display: flex;
  gap: var(--sp-1);
  padding: var(--sp-1) var(--sp-2);
}
.bar__q {
  width: 10rem;
}
.bar__hint {
  color: var(--fg-dim);
  font-size: var(--fs-xs);
}
.bar__sp {
  flex: 1;
}
</style>
