<script setup lang="ts">
/**
 * 会话树内容（线②支线，设计 5.9 的岔路物理隔离）。
 *
 * 支线的意义是「追问不污染主干」：对话留在支线里，**折叠后的摘要才回流主干**。
 * 所以这里的两件事就是开一条、折叠一条；切进切出只是前端的当前游标。
 */

import { NButton, NEmpty, NInput, NSpace, NTag, NText } from "naive-ui";
import { computed, ref } from "vue";

import { branchTitle, flattenBranches, isBranchLive, openBranchCount } from "../lib/branch";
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

/**
 * 一条支线的状态文案。
 *
 * 「已折叠」只在真的静止时才说：折叠后又续上的支线是活的，
 * 显示成"已续上"才不会让人以为它完结了（摘要仍停在最后一次折叠）。
 */
function branchStateLabel(node: BranchNode): string {
  if (node.closed === null) return "进行中";
  return node.resumed ? "已折叠·又续上" : "已折叠";
}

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
  <div>
    <NText depth="3" style="display: block; font-size: 11px; margin-bottom: 0.35rem">
      支线里问的话不回流主干；折叠时写的一句话摘要才进主干视野（{{ openCount }} 条进行中）。
    </NText>

    <ul class="tree">
      <li class="row" :class="{ 'row--active': active === null }" @click="emit('focus', null)">
        <span class="row__title">主干</span>
        <NTag v-if="active === null" size="tiny" type="primary" :bordered="false">在此说话</NTag>
      </li>

      <li
        v-for="item in flat"
        :key="item.node.id ?? item.node.label"
        class="row"
        :class="{
          'row--active': active === item.node.id,
          'row--folded': item.node.closed !== null && !isBranchLive(item.node),
        }"
        :style="{ paddingLeft: `${0.3 + item.depth * 0.9}rem` }"
        @click="emit('focus', item.node.id)"
      >
        <span class="row__title">{{ branchTitle(item.node) }}</span>
        <NTag size="tiny" :bordered="false" :type="isBranchLive(item.node) ? 'success' : 'default'">
          {{ branchStateLabel(item.node) }}
        </NTag>
        <NTag v-if="active === item.node.id" size="tiny" type="primary" :bordered="false">
          在此说话
        </NTag>
        <NButton
          v-if="isBranchLive(item.node) && item.node.id"
          size="tiny"
          quaternary
          :disabled="busy"
          @click.stop="startFold(item.node.id)"
        >
          {{ item.node.closed ? "重新折叠…" : "折叠…" }}
        </NButton>
      </li>
    </ul>

    <NEmpty
      v-if="!flat.length"
      size="small"
      description="还没有支线——追问跑偏时开一条，主干就不会被带跑"
    />

    <!-- 折叠：写一句话结论，摘要随即进主干视野 -->
    <div v-if="folding" class="sub">
      <NText depth="3" style="font-size: 11px">
        折叠 {{ folding }} 的一句话结论（会进主干视野）
      </NText>
      <NInput
        v-model:value="summary"
        type="textarea"
        size="small"
        :autosize="{ minRows: 2, maxRows: 4 }"
        placeholder="比如：装饰器在定义期执行，@deco 等价于 f = deco(f)。"
        @keydown.enter.exact.prevent="submitFold"
      />
      <NSpace :size="4">
        <NButton size="tiny" type="primary" :disabled="busy || !summary.trim()" @click="submitFold">
          折叠
        </NButton>
        <NButton size="tiny" quaternary @click="folding = null">取消</NButton>
      </NSpace>
    </div>

    <!-- 开支线：挂在当前所在的分支下 -->
    <div class="sub">
      <NText depth="3" style="font-size: 11px">
        开一条支线（挂在 {{ active ?? "主干" }} 下）
      </NText>
      <NInput
        v-model:value="label"
        size="small"
        placeholder="给个标签，比如：装饰器"
        @keyup.enter="submitOpen"
      />
      <NSpace :size="4">
        <NButton size="tiny" type="primary" :disabled="busy || !label.trim()" @click="submitOpen">
          开支线
        </NButton>
      </NSpace>
    </div>
  </div>
</template>

<style scoped>
.tree {
  font-size: 0.84rem;
  list-style: none;
  margin: 0 0 0.4rem;
  padding: 0;
}
.row {
  align-items: center;
  border-radius: 4px;
  cursor: pointer;
  display: flex;
  flex-wrap: wrap;
  gap: 0.3rem;
  padding: 0.15rem 0.3rem;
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
.sub {
  border-top: 1px solid var(--line);
  display: flex;
  flex-direction: column;
  gap: 0.3rem;
  margin-top: 0.5rem;
  padding-top: 0.5rem;
}
</style>
