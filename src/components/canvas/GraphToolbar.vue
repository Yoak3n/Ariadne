<script setup lang="ts">
/**
 * 图谱画布的工具条（视图徽标 / 搜索 / 依赖边开关 / 折叠 / 适应窗口）。
 *
 * 拆出来是因为 `GraphCanvas.vue` 触到软限：工具条与画布本体是两件事，
 * 前者是纯展示 + 抛意图，后者管视口与几何。
 */

import { NButton, NInput, NSwitch, NTag } from "naive-ui";

import { LOD_LABEL } from "../../composables/useGraphCanvas";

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
const showAllDeps = defineModel<boolean>("showAllDeps", { required: true });

defineEmits<{ fit: []; foldAll: [] }>();
</script>

<template>
  <div class="bar">
    <NInput v-model:value="query" size="tiny" clearable placeholder="找概念…" class="bar__q" />
    <NTag v-if="big" size="tiny" :bordered="false">
      {{ LOD_LABEL[level] ?? level }} · 同屏 {{ onScreen }}/{{ total }}
    </NTag>
    <span class="bar__hint">滚轮缩放 · 拖拽平移 · 点卡片收起子概念 · 悬停看前置</span>
    <span class="bar__sp" />
    <label class="bar__dep" title="关：只画悬停那张卡片的前置/后继；开：画全部依赖边">
      <NSwitch v-model:value="showAllDeps" size="small" />
      <span>全部依赖边</span>
    </label>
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
  gap: 0.4rem;
  padding: 0.35rem 0.5rem;
}
.bar__q {
  width: 10rem;
}
.bar__hint {
  color: var(--fg-dim);
  font-size: 0.72rem;
}
.bar__sp {
  flex: 1;
}
.bar__dep {
  align-items: center;
  color: var(--fg-dim);
  display: flex;
  font-size: 0.75rem;
  gap: 0.25rem;
}
</style>
