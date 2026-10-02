<script setup lang="ts">
/**
 * 会话树面板（线②支线，设计 5.9 的岔路物理隔离）。
 *
 * 支线的意义是「追问不污染主干」：对话留在支线里，**折叠后的摘要才回流主干**。
 * 所以这里的两件事就是开一条、折叠一条；切进切出只是前端的当前游标。
 */

import { computed, ref } from "vue";

import { branchTitle, flattenBranches, openBranchCount } from "../lib/branch";
import type { BranchNode } from "../types";

const props = defineProps<{
  tree: BranchNode | null;
  /** 下一轮说在哪条支线（null = 主干）。 */
  active: string | null;
  /** 有一轮在进行中（开/折叠也跟着禁用，免得会话写到一半被改结构）。 */
  busy: boolean;
}>();

const emit = defineEmits<{
  focus: [id: string | null];
  open: [label: string, parent: string | null];
  fold: [id: string, summary: string];
}>();

const flat = computed(() => flattenBranches(props.tree));
const openCount = computed(() => openBranchCount(props.tree));

const label = ref("");
const summary = ref("");
/** 正在填摘要的那条支线（null = 没在折叠）。 */
const folding = ref<string | null>(null);

/** 新支线挂在当前所在的分支下（在支线里再岔一条就是嵌套）。 */
const attachTo = computed(() => props.active);

function submitOpen(): void {
  const text = label.value.trim();
  if (!text || props.busy) return;
  emit("open", text, attachTo.value);
  label.value = "";
}

function startFold(id: string): void {
  folding.value = id;
  summary.value = "";
}

function submitFold(): void {
  const id = folding.value;
  const text = summary.value.trim();
  if (!id || !text) return;
  emit("fold", id, text);
  folding.value = null;
  summary.value = "";
}
</script>

<template>
  <section class="panel">
    <h2>
      会话树
      <span class="count">
        线② · {{ flat.length }} 条支线（{{ openCount }} 条进行中）
      </span>
    </h2>

    <p class="hint">
      支线里问的话不会回流主干；折叠时写的一句话摘要才会进主干的视野。
    </p>

    <ul class="tree">
      <li
        class="row"
        :class="{ 'row--active': active === null }"
        @click="emit('focus', null)"
      >
        <span class="row__title">主干</span>
        <span v-if="active === null" class="tag tag--now">在此说话</span>
      </li>

      <li
        v-for="item in flat"
        :key="item.node.id ?? item.node.label"
        class="row"
        :class="{ 'row--active': active === item.node.id, 'row--folded': item.node.closed !== null }"
        :style="{ paddingLeft: `${0.6 + item.depth * 1.1}rem` }"
        @click="emit('focus', item.node.id)"
      >
        <span class="row__title">{{ branchTitle(item.node) }}</span>
        <span v-if="item.node.closed" class="tag">已折叠</span>
        <span v-else class="tag">进行中</span>
        <span v-if="active === item.node.id" class="tag tag--now">在此说话</span>
        <button
          v-if="!item.node.closed && item.node.id"
          class="btn"
          type="button"
          :disabled="busy"
          @click.stop="startFold(item.node.id)"
        >
          折叠…
        </button>
      </li>
    </ul>

    <p v-if="!flat.length" class="empty">
      （还没有支线）— 追问跑偏时开一条，主干就不会被带跑。
    </p>

    <!-- 折叠：写一句话结论，摘要随即进主干视野 -->
    <form v-if="folding" class="sub" @submit.prevent="submitFold">
      <label class="sub__label">
        折叠 {{ folding }} 的一句话结论（会进主干视野）
        <textarea
          v-model="summary"
          class="sub__input"
          rows="2"
          spellcheck="false"
          placeholder="比如：装饰器在定义期执行，@deco 等价于 f = deco(f)，不是调用时多绕一层。"
          @keydown.enter.exact.prevent="submitFold"
        />
      </label>
      <div class="sub__btns">
        <button class="btn btn--primary" type="submit" :disabled="busy || !summary.trim()">
          折叠
        </button>
        <button class="btn" type="button" @click="folding = null">取消</button>
      </div>
    </form>

    <!-- 开支线：挂在当前所在的分支下 -->
    <form class="sub" @submit.prevent="submitOpen">
      <label class="sub__label">
        开一条支线（挂在 {{ active ?? "主干" }} 下）
        <input
          v-model="label"
          class="sub__input sub__input--line"
          spellcheck="false"
          placeholder="给个标签，比如：装饰器"
        />
      </label>
      <div class="sub__btns">
        <button class="btn btn--primary" type="submit" :disabled="busy || !label.trim()">
          开支线
        </button>
      </div>
    </form>
  </section>
</template>

<style scoped>
.hint {
  color: var(--fg-dim);
  font-size: 0.78rem;
  margin: 0 0 0.5rem;
}
.tree {
  list-style: none;
  margin: 0;
  padding: 0;
  font-size: 0.85rem;
}
.row {
  align-items: baseline;
  border-radius: 5px;
  cursor: pointer;
  display: flex;
  flex-wrap: wrap;
  gap: 0.35rem;
  padding: 0.25rem 0.4rem;
}
.row:hover {
  background: color-mix(in srgb, var(--accent) 8%, transparent);
}
.row--active {
  background: color-mix(in srgb, var(--accent) 14%, transparent);
}
.row--folded .row__title {
  color: var(--fg-dim);
}
.row__title {
  font-weight: 600;
}
.tag {
  border: 1px solid var(--line);
  border-radius: 4px;
  color: var(--fg-dim);
  font-size: 0.68rem;
  padding: 0 0.35em;
}
.tag--now {
  border-color: var(--accent);
  color: var(--accent);
}
.btn {
  background: var(--bg-soft);
  border: 1px solid var(--line);
  border-radius: 6px;
  color: inherit;
  cursor: pointer;
  font-size: 0.78rem;
  padding: 0 0.7em;
}
.btn:hover:not(:disabled) {
  border-color: var(--accent);
  color: var(--accent);
}
.btn:disabled {
  cursor: default;
  opacity: 0.5;
}
.btn--primary {
  border-color: var(--accent);
  color: var(--accent);
}
.sub {
  border-top: 1px solid var(--line);
  display: flex;
  flex-direction: column;
  gap: 0.35rem;
  margin-top: 0.6rem;
  padding-top: 0.6rem;
}
.sub__label {
  color: var(--fg-dim);
  display: flex;
  flex-direction: column;
  font-size: 0.78rem;
  gap: 0.3rem;
}
.sub__input {
  background: var(--bg-soft);
  border: 1px solid var(--line);
  border-radius: 6px;
  color: inherit;
  font-family: inherit;
  font-size: 0.85rem;
  padding: 0.35em 0.5em;
  resize: vertical;
}
.sub__input--line {
  resize: none;
}
.sub__btns {
  display: flex;
  gap: 0.4rem;
}
.empty {
  color: var(--fg-dim);
  font-size: 0.82rem;
  margin: 0.4rem 0 0;
}
.count {
  color: var(--fg-dim);
  font-size: 0.72rem;
  font-weight: 400;
  margin-left: 0.4rem;
}
</style>
