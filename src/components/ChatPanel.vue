<script setup lang="ts">
/**
 * 对话面板（线②）：按设计 5.10 **方案 A「树状文档」**渲染。
 *
 * 每轮 = 一个块：头行（角色 / 支线 / 徽标）+ **正文 markdown 完整排版**。
 * 块列表的虚拟化与高度缓存都在 [`DocStream`] 里——这里只负责把消息映射成块、
 * 收集输入、显示「当前在哪儿」。
 *
 * 正文里的术语 chip 点击即开支线追问（设计 5.7：侧栏 = 支线车道，主线不动）。
 */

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
  <section class="panel">
    <h2>
      对话
      <span class="count">线② · 上下文来自状态库，不靠聊天记录</span>
    </h2>

    <p class="where" :class="{ 'where--branch': inBranch }">
      当前在 <strong>{{ activeLabel }}</strong>
      <template v-if="inBranch">
        —— 这一轮的话只留在支线里，不会回流主干；想让它回流，去折叠那条支线。
      </template>
      <template v-else>—— 主干的一轮会沉淀卡片与待补，并回写左栏。</template>
      <br />
      <span class="where__tip">
        正文里的<span class="chip-demo">术语</span>可以点：悬停看一句话解释，点开就在支线里追问，不打断主线。
      </span>
    </p>

    <div class="log">
      <p v-if="!blocks.length" class="empty">
        问点什么。主干会先看你的图谱、术语表、当前位置和待补项再回答；因问沉淀的卡片与待补会回写到左栏。
      </p>
      <DocStream
        v-else
        :blocks="blocks"
        :terms="terms"
        :branch-labels="branchLabels"
        follow
        @ask="emit('ask', $event)"
      />
      <p v-if="chatting" class="working">在想…（一轮可能几十秒）</p>
    </div>

    <form class="compose" @submit.prevent="submit">
      <textarea
        v-model="draft"
        class="compose__input"
        rows="2"
        spellcheck="false"
        :disabled="chatting"
        :placeholder="
          inBranch
            ? `在支线「${activeLabel}」里追问…（不会回流主干）`
            : '比如：装饰器到底是什么？我一直没搞明白它和普通函数调用的区别。'
        "
        @keydown.enter.exact.prevent="submit"
      />
      <button class="compose__btn" type="submit" :disabled="chatting || !draft.trim()">
        {{ chatting ? "…" : "发送" }}
      </button>
    </form>
  </section>
</template>

<style scoped>
.where {
  background: var(--bg-soft);
  border: 1px solid var(--line);
  border-radius: 6px;
  color: var(--fg-dim);
  font-size: 0.78rem;
  margin: 0 0 0.5rem;
  padding: 0.35rem 0.5rem;
}
.where--branch {
  border-color: var(--accent);
}
.where strong {
  color: var(--accent);
}
.where__tip {
  font-size: 0.74rem;
}
.chip-demo {
  background: color-mix(in srgb, var(--accent) 10%, transparent);
  border: 1px solid color-mix(in srgb, var(--accent) 45%, transparent);
  border-radius: 4px;
  color: var(--accent);
  padding: 0 0.25em;
}
/* 正文流自己滚（虚拟化要一个定高的滚动容器） */
.log {
  border: 1px solid var(--line);
  border-radius: 6px;
  height: 30rem;
  overflow: hidden;
}
.working {
  color: var(--fg-dim);
  font-size: 0.8rem;
  margin: 0.4rem 0.6rem;
}
.empty {
  color: var(--fg-dim);
  font-size: 0.85rem;
  margin: 0.5rem 0.6rem;
}
.compose {
  display: flex;
  gap: 0.4rem;
  margin-top: 0.6rem;
}
.compose__input {
  background: var(--bg-soft);
  border: 1px solid var(--line);
  border-radius: 6px;
  color: inherit;
  flex: 1;
  font-family: inherit;
  font-size: 0.86rem;
  padding: 0.4em 0.6em;
  resize: vertical;
}
.compose__input:disabled {
  opacity: 0.6;
}
.compose__btn {
  background: var(--bg-soft);
  border: 1px solid var(--line);
  border-radius: 6px;
  color: inherit;
  cursor: pointer;
  font-size: 0.82rem;
  padding: 0 0.9em;
}
.compose__btn:hover:not(:disabled) {
  border-color: var(--accent);
  color: var(--accent);
}
.compose__btn:disabled {
  cursor: default;
  opacity: 0.5;
}
.count {
  color: var(--fg-dim);
  font-size: 0.72rem;
  font-weight: 400;
  margin-left: 0.4rem;
}
</style>
