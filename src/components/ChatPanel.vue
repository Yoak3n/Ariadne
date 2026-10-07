<script setup lang="ts">
/**
 * 对话（中栏，**主视图**）：设计 5.10 方案 A「树状文档」。
 *
 * 每轮 = 一个块：头行（角色 / 支线 / 徽标）+ 正文 markdown 完整排版。
 * 布局上它占中栏的**全部高度**：正文是教学内容本体，滚动在它内部发生，
 * 不参与整页滚动（块列表的虚拟化与高度缓存在 [`DocStream`] 里）。
 *
 * 正文里的术语 chip 点击即开支线追问（设计 5.7：侧栏 = 支线车道，主线不动）。
 */

import { NButton, NEmpty, NInput, NTag, NText } from "naive-ui";
import { computed, ref } from "vue";

import DocStream from "./DocStream.vue";
import type { ChatMessage, DocBlock, TermRow } from "../types";

const props = defineProps<{
  messages: ChatMessage[];
  chatting: boolean;
  /** 当前所在位置的显示名（主干 / 支线标签）。 */
  activeLabel: string;
  /** 分支 id → 标签（块头行标归属用）。 */
  branchLabels: Record<string, string>;
  /** 是否在支线里说话。 */
  inBranch: boolean;
  /** 已知术语（正文里据此渲染 chip）。 */
  terms: TermRow[];
}>();

const emit = defineEmits<{ send: [text: string]; ask: [term: string] }>();

const draft = ref("");

/** 消息 → 正文块（方案 A 的排版单位）。 */
const blocks = computed<DocBlock[]>(() =>
  props.messages.map((m, i) => ({
    id: `m-${i}`,
    role: m.role,
    title: m.role === "user" ? `第 ${i + 1} 轮 · 你` : `第 ${i + 1} 轮 · 主干`,
    markdown: m.text,
    branch: m.branch ?? null,
    sediment: m.sediment,
    error: m.error,
  })),
);

function submit(): void {
  const text = draft.value.trim();
  if (!text || props.chatting) return;
  emit("send", text);
  draft.value = "";
}
</script>

<template>
  <div class="chat">
    <div class="chat__bar">
      <NText strong>对话</NText>
      <NTag size="tiny" :type="inBranch ? 'primary' : 'default'" :bordered="false">
        {{ inBranch ? `支线 ${activeLabel}` : "主干" }}
      </NTag>
      <NText depth="3" class="chat__tip">
        <template v-if="inBranch">这里说的话不回流主干；想回流就去折叠那条支线。</template>
        <template v-else>正文里的术语可以点：悬停看解释，点开在支线里追问，不打断主线。</template>
      </NText>
    </div>

    <div class="chat__stream">
      <NEmpty
        v-if="!blocks.length"
        description="问点什么。主干会先看你的图谱、术语表、当前位置和待补项再回答。"
        style="margin-top: 3rem"
      />
      <DocStream
        v-else
        :blocks="blocks"
        :terms="terms"
        :branch-labels="branchLabels"
        follow
        @ask="emit('ask', $event)"
      />
      <NText v-if="chatting" depth="3" class="chat__working">在想…（一轮可能几十秒）</NText>
    </div>

    <div class="chat__compose">
      <NInput
        v-model:value="draft"
        type="textarea"
        :autosize="{ minRows: 2, maxRows: 6 }"
        :disabled="chatting"
        :placeholder="
          inBranch
            ? `在支线「${activeLabel}」里追问…（不会回流主干）`
            : '比如：装饰器到底是什么？我一直没搞明白它和普通函数调用的区别。'
        "
        @keydown.enter.exact.prevent="submit"
      />
      <NButton type="primary" :disabled="chatting || !draft.trim()" @click="submit">
        {{ chatting ? "…" : "发送" }}
      </NButton>
    </div>
  </div>
</template>

<style scoped>
.chat {
  display: flex;
  flex: 1;
  flex-direction: column;
  min-height: 0;
}
.chat__bar {
  align-items: center;
  border-bottom: 1px solid var(--line);
  display: flex;
  flex-wrap: wrap;
  gap: 0.4rem;
  padding: 0.45rem 0.8rem;
}
.chat__tip {
  font-size: var(--fs-xs);
}
.chat__stream {
  border: 1px solid var(--line);
  border-radius: 6px;
  flex: 1;
  margin: 0.6rem 0.8rem 0;
  min-height: 0;
  overflow: hidden;
  position: relative;
}
.chat__working {
  bottom: 0.4rem;
  font-size: var(--fs-sm);
  left: 0.8rem;
  position: absolute;
}
.chat__compose {
  align-items: flex-end;
  display: flex;
  gap: 0.5rem;
  padding: 0.6rem 0.8rem;
}
</style>
