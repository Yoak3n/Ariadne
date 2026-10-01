<script setup lang="ts">
/**
 * 节点动作工具栏（总体设计 5.3 的四类轻编辑 + 撤下）。
 *
 * 只发射动作，不自己调 API——写操作统一由 composable 收口。
 * 「挪位」的候选只过滤「显然不该出现」的（自身与后代），深度预算交给 Rust 判定。
 */

import { computed, ref } from "vue";

import { nextLifecycle, parentCandidates } from "../lib/tree";
import type { NodeAction, NodeRow } from "../types";

const props = defineProps<{
  node: NodeRow;
  nodes: NodeRow[];
}>();

const emit = defineEmits<{ action: [a: NodeAction] }>();

const renaming = ref(false);
const draft = ref("");
const moving = ref(false);
const moveTarget = ref("");

const next = computed(() => nextLifecycle(props.node.lifecycle));
const atTop = computed(() => next.value === props.node.lifecycle);
const candidates = computed(() => parentCandidates(props.nodes, props.node.id));

function startRename(): void {
  draft.value = props.node.label;
  renaming.value = true;
}

function commitRename(): void {
  const v = draft.value.trim();
  renaming.value = false;
  if (v && v !== props.node.label) {
    emit("action", { kind: "rename", nodeId: props.node.id, label: v });
  }
}

function startMove(): void {
  moveTarget.value = "";
  moving.value = true;
}

function commitMove(): void {
  moving.value = false;
  emit("action", {
    kind: "reparent",
    nodeId: props.node.id,
    parentId: moveTarget.value || null,
  });
}
</script>

<template>
  <span class="acts">
    <template v-if="renaming">
      <input
        v-model="draft"
        class="acts__input"
        spellcheck="false"
        @keyup.enter="commitRename"
        @keyup.esc="renaming = false"
      />
      <button class="acts__btn" type="button" @click="commitRename">确定</button>
      <button class="acts__btn" type="button" @click="renaming = false">取消</button>
    </template>

    <template v-else-if="moving">
      <select v-model="moveTarget" class="acts__select">
        <option value="">（挂到根）</option>
        <option v-for="c in candidates" :key="c.id" :value="c.id">{{ c.label }}</option>
      </select>
      <button class="acts__btn" type="button" @click="commitMove">确定</button>
      <button class="acts__btn" type="button" @click="moving = false">取消</button>
    </template>

    <template v-else>
      <button
        class="acts__btn"
        type="button"
        :disabled="atTop"
        :title="atTop ? '已是最高档' : `推进到「${next}」`"
        @click="emit('action', { kind: 'lifecycle', nodeId: node.id, lifecycle: next })"
      >
        我懂了
      </button>
      <button
        class="acts__btn"
        type="button"
        title="插入「我想搞懂 X」"
        @click="emit('action', { kind: 'mark', nodeId: node.id, label: node.label })"
      >
        +待补
      </button>
      <button class="acts__btn" type="button" title="重命名" @click="startRename">改名</button>
      <button class="acts__btn" type="button" title="调整挂载位置" @click="startMove">挪位</button>
      <button
        class="acts__btn acts__btn--danger"
        type="button"
        title="撤下（进回收站，可恢复）"
        @click="emit('action', { kind: 'retire', nodeId: node.id })"
      >
        撤下
      </button>
    </template>
  </span>
</template>

<style scoped>
.acts {
  display: inline-flex;
  gap: 0.2rem;
  margin-left: 0.4rem;
  vertical-align: baseline;
}
.acts__btn {
  background: var(--bg-soft);
  border: 1px solid var(--line);
  border-radius: 4px;
  color: var(--fg-dim);
  cursor: pointer;
  font-size: 0.68rem;
  padding: 0 0.35em;
  visibility: hidden;
}
.acts__btn:disabled {
  cursor: default;
  opacity: 0.4;
}
.node:hover .acts__btn {
  visibility: visible;
}
.acts__btn:hover:not(:disabled) {
  border-color: var(--accent);
  color: var(--accent);
}
.acts__btn--danger:hover:not(:disabled) {
  border-color: #d64545;
  color: #d64545;
}
.acts__input {
  background: var(--bg-soft);
  border: 1px solid var(--accent);
  border-radius: 4px;
  color: inherit;
  font-size: 0.78rem;
  padding: 0 0.3em;
  width: 12rem;
}
.acts__select {
  background: var(--bg-soft);
  border: 1px solid var(--accent);
  border-radius: 4px;
  color: inherit;
  font-size: 0.72rem;
  max-width: 14rem;
  padding: 0 0.2em;
}
</style>
