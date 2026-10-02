<script setup lang="ts">
/**
 * 对话面板（线②）。
 *
 * 一轮是**长耗时**（一次 LLM 往返），所以发送中禁用输入并显示状态。
 * 上下文由后端从状态库现取，前端**不传历史**——这里只负责展示与收集输入。
 *
 * 当前所在位置（主干 / 某条支线）由父组件传入：在支线里说话时那一轮不回流主干。
 * 正文里的已知术语渲染成 chip（[`MessageText`]），点击即开支线追问（设计 5.7）。
 */

import { nextTick, ref, watch } from "vue";

import MessageText from "./MessageText.vue";
import type { ChatMessage, TermRow } from "../types";

const props = defineProps<{
  messages: ChatMessage[];
  chatting: boolean;
  /** 当前所在位置的显示名（主干 / 支线标签）。 */
  activeLabel: string;
  /** 分支 id → 标签（消息上标归属用）。 */
  branchLabels: Record<string, string>;
  /** 是否在支线里说话。 */
  inBranch: boolean;
  /** 已知术语（正文里据此渲染 chip）。 */
  terms: TermRow[];
}>();

const emit = defineEmits<{ send: [text: string]; ask: [term: string] }>();

const draft = ref("");
const listEl = ref<HTMLElement | null>(null);

function submit(): void {
  const text = draft.value.trim();
  if (!text || props.chatting) return;
  emit("send", text);
  draft.value = "";
}

/** 消息的归属标签：主干 / 支线名。 */
function whereOf(m: ChatMessage): string {
  if (!m.branch) return "主干";
  return props.branchLabels[m.branch] ?? m.branch;
}

/** 新消息进来滚到底（否则长回复看不见开头）。 */
watch(
  () => props.messages.length,
  async () => {
    await nextTick();
    listEl.value?.scrollTo({ top: listEl.value.scrollHeight });
  },
);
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

    <div ref="listEl" class="log">
      <p v-if="!messages.length" class="empty">
        问点什么。主干会先看你的图谱、术语表、当前位置和待补项再回答；因问沉淀的卡片与待补会回写到左栏。
      </p>
      <article v-for="(m, i) in messages" :key="i" class="msg" :class="`msg--${m.role}`">
        <div class="msg__head">
          <span class="msg__role">{{ m.role === "user" ? "你" : "主干" }}</span>
          <span v-if="m.branch" class="badge badge--branch">支线 {{ whereOf(m) }}</span>
          <span v-if="m.sediment" class="badge">
            沉淀 卡片 {{ m.sediment.cards }} · 待补 {{ m.sediment.pending }}
            <template v-if="m.sediment.terms">· 术语 {{ m.sediment.terms }}</template>
            <template v-if="m.sediment.rejections">· 门槛拒收 {{ m.sediment.rejections }}</template>
          </span>
          <span v-if="m.error" class="badge badge--warn">{{ m.error }}</span>
        </div>
        <MessageText v-if="m.text" :text="m.text" :terms="terms" @ask="emit('ask', $event)" />
      </article>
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
.log {
  max-height: 22rem;
  overflow-y: auto;
  padding-right: 0.2rem;
}
.msg {
  border-top: 1px solid var(--line);
  padding: 0.5rem 0;
}
.msg:first-child {
  border-top: none;
}
.msg__head {
  align-items: baseline;
  display: flex;
  flex-wrap: wrap;
  gap: 0.4rem;
}
.msg__role {
  font-size: 0.78rem;
  font-weight: 600;
}
.msg--user .msg__role {
  color: var(--accent);
}
.badge {
  border: 1px solid var(--line);
  border-radius: 4px;
  color: var(--fg-dim);
  font-size: 0.68rem;
  padding: 0 0.35em;
}
.badge--warn {
  border-color: #d6a545;
  color: #b8860b;
}
.badge--branch {
  border-color: var(--accent);
  color: var(--accent);
}
.working {
  color: var(--fg-dim);
  font-size: 0.8rem;
  margin: 0.4rem 0 0;
}
.empty {
  color: var(--fg-dim);
  font-size: 0.85rem;
  margin: 0;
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
