<script setup lang="ts">
/**
 * 会话输入框：发到**当前选中的分支**里。
 *
 * 从 `ConversationCanvas.vue` 拆出来（那里曾 325 行，略超软限）。
 * 占位文案随所在分支变（主干 / 支线），是因为「在这里说的话会不会回流主干」
 * 是本产品最容易搞混的一件事，输入框上必须一直写着。
 */

import { NButton, NInput } from "naive-ui";
import { computed, ref } from "vue";

const props = defineProps<{
  /** 一轮进行中（长耗时，要禁用输入）。 */
  busy: boolean;
  /** 当前分支显示名（主干 / 支线标签）。 */
  label: string;
  /** 是否在支线里说。 */
  inBranch: boolean;
}>();

const emit = defineEmits<{ send: [text: string] }>();

const draft = ref("");
const canSend = computed(() => !props.busy && draft.value.trim().length > 0);

function submit(): void {
  if (!canSend.value) return;
  emit("send", draft.value.trim());
  draft.value = "";
}
</script>

<template>
  <div class="compose">
    <NInput
      v-model:value="draft"
      type="textarea"
      :autosize="{ minRows: 2, maxRows: 6 }"
      :disabled="props.busy"
      :placeholder="
        props.inBranch
          ? `在支线「${props.label}」里追问…（不会回流主干）`
          : '比如：装饰器到底是什么？我一直没搞明白它和普通函数调用的区别。'
      "
      @keydown.enter.exact.prevent="submit"
    />
    <NButton type="primary" :disabled="!canSend" @click="submit">
      {{ props.busy ? "…" : "发送" }}
    </NButton>
  </div>
</template>

<style scoped>
.compose {
  align-items: flex-end;
  border-top: 1px solid var(--line);
  display: flex;
  flex: 0 0 auto;
  gap: var(--sp-2);
  padding: var(--sp-2) var(--sp-3);
}
</style>
