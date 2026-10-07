<script setup lang="ts">
/**
 * 会话树那一侧的头部与操作区：标题 + 适应窗口 / 新开支线 / 折叠，加两个表单。
 *
 * 从 `ConversationCanvas.vue` 拆出来（那里曾 416 行，超了 300 软限）。
 * 折叠与新开支线是**表单**（折叠要写一句话摘要），塞不进画布卡片，所以留在树顶。
 */

import { NButton, NInput, NText } from "naive-ui";
import { computed, ref } from "vue";

const props = defineProps<{
  /** 支线条数（不含主干）。 */
  branches: number;
  /** 是否有可折叠的当前支线（主干不能折叠）。 */
  canFold: boolean;
}>();

const emit = defineEmits<{
  fit: [];
  open: [label: string];
  fold: [summary: string];
}>();

const newBranchOpen = ref(false);
const newBranchLabel = ref("");
const foldOpen = ref(false);
const foldSummary = ref("");

const canOpen = computed(() => newBranchLabel.value.trim().length > 0);
const canSubmitFold = computed(() => foldSummary.value.trim().length > 0);

function openBranch(): void {
  if (!canOpen.value) return;
  emit("open", newBranchLabel.value.trim());
  newBranchLabel.value = "";
  newBranchOpen.value = false;
}

function foldCurrent(): void {
  if (!canSubmitFold.value) return;
  emit("fold", foldSummary.value.trim());
  foldSummary.value = "";
  foldOpen.value = false;
}
</script>

<template>
  <header class="bar">
    <NText strong>会话树</NText>
    <span class="bar__count">{{ props.branches }} 条支线</span>
    <span class="bar__sp" />
    <button class="bar__btn" @click="emit('fit')">适应窗口</button>
    <button class="bar__btn" @click="newBranchOpen = !newBranchOpen">新开支线</button>
    <button
      class="bar__btn"
      :class="{ 'bar__btn--off': !props.canFold }"
      :disabled="!props.canFold"
      :title="props.canFold ? '折叠当前支线并写摘要' : '主干不能折叠'"
      @click="foldOpen = !foldOpen"
    >
      折叠
    </button>

    <div v-if="newBranchOpen" class="bar__form">
      <NInput
        v-model:value="newBranchLabel"
        size="small"
        placeholder="支线名字（如：装饰器）"
        @keyup.enter="openBranch"
      />
      <NButton size="small" type="primary" :disabled="!canOpen" @click="openBranch">开</NButton>
    </div>

    <div v-if="foldOpen" class="bar__form">
      <NInput
        v-model:value="foldSummary"
        size="small"
        placeholder="一句话摘要（唯一回流主干的东西）"
        @keyup.enter="foldCurrent"
      />
      <NButton size="small" type="primary" :disabled="!canSubmitFold" @click="foldCurrent">
        折叠
      </NButton>
    </div>
  </header>
</template>

<style scoped>
.bar__count {
  color: var(--fg-dim);
  font-size: var(--fs-sm);
}
.bar__sp {
  flex: 1;
}
.bar__btn {
  background: none;
  border: none;
  border-radius: var(--radius-sm);
  color: var(--accent);
  cursor: pointer;
  font-size: var(--fs-sm);
  padding: 2px 6px;
}
.bar__btn:hover {
  background: var(--bg-hover);
}
.bar__btn--off {
  color: var(--fg-faint);
  cursor: not-allowed;
}

/* 表单占满一行：输入框要能放下「一句话摘要」 */
.bar__form {
  align-items: center;
  display: flex;
  flex-basis: 100%;
  gap: var(--sp-2);
}
</style>
