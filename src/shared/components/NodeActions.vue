<script setup lang="ts">
/**
 * 节点动作工具栏（总体设计 5.3 的四类轻编辑 + 撤下）。
 *
 * 只发射动作，不自己调 API——写操作统一由 composable 收口。
 * 「挪位」的候选只过滤「显然不该出现」的（自身与后代），深度预算交给 Rust 判定。
 *
 * 平时隐藏、悬停才出现：节点树里节点多，动作按钮常显会把树读成一片按钮。
 */

import { NButton, NInput, NSelect } from "naive-ui";
import { computed, ref } from "vue";

import { nextLifecycle, parentCandidates, siblingPosition } from "../lib/tree";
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
/** 这个节点算不算一节（根不是）：与 Rust `db::SECTION_MIN_DEPTH` 同一口径。 */
const isSection = computed(() => props.node.depth >= 2);
const atTop = computed(() => next.value === props.node.lifecycle);
/** 同级位置：两端各禁一个方向（手排顺序的上/下移）。 */
const pos = computed(() => siblingPosition(props.nodes, props.node.id));
const canUp = computed(() => pos.value.count > 1 && pos.value.index > 0);
const canDown = computed(() => pos.value.count > 1 && pos.value.index < pos.value.count - 1);
const moveOptions = computed(() => [
  { label: "（挂到根）", value: "" },
  ...parentCandidates(props.nodes, props.node.id).map((c) => ({
    label: c.label,
    value: c.id,
  })),
]);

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
  <span class="acts" @dragstart.stop.prevent>
    <template v-if="renaming">
      <NInput
        v-model:value="draft"
        size="tiny"
        style="width: 11rem"
        @keyup.enter="commitRename"
        @keyup.esc="renaming = false"
      />
      <NButton size="tiny" type="primary" @click="commitRename">确定</NButton>
      <NButton size="tiny" quaternary @click="renaming = false">取消</NButton>
    </template>

    <template v-else-if="moving">
      <NSelect
        v-model:value="moveTarget"
        size="tiny"
        style="width: 11rem"
        :options="moveOptions"
      />
      <NButton size="tiny" type="primary" @click="commitMove">确定</NButton>
      <NButton size="tiny" quaternary @click="moving = false">取消</NButton>
    </template>

    <template v-else>
      <!-- 根（depth 1）是领域挂载点，不是一节：不给「开始学习」（与后端课表口径一致） -->
      <NButton
        v-if="isSection"
        size="tiny"
        quaternary
        type="primary"
        title="在主线按分章规格学习这一节"
        @click="emit('action', { kind: 'learn', nodeId: node.id, label: node.label })"
      >
        开始学习
      </NButton>
      <NButton
        size="tiny"
        quaternary
        :disabled="!canUp"
        title="同级上移（手排顺序）"
        @click="emit('action', { kind: 'reorder', nodeId: node.id, direction: 'up' })"
      >
        ↑
      </NButton>
      <NButton
        size="tiny"
        quaternary
        :disabled="!canDown"
        title="同级下移（手排顺序）"
        @click="emit('action', { kind: 'reorder', nodeId: node.id, direction: 'down' })"
      >
        ↓
      </NButton>
      <NButton
        size="tiny"
        quaternary
        :disabled="atTop"
        :title="atTop ? '已是最高档' : `推进到「${next}」`"
        @click="emit('action', { kind: 'lifecycle', nodeId: node.id, lifecycle: next })"
      >
        我懂了
      </NButton>
      <NButton
        size="tiny"
        quaternary
        title="插入「我想搞懂 X」"
        @click="emit('action', { kind: 'mark', nodeId: node.id, label: node.label })"
      >
        +待补
      </NButton>
      <NButton size="tiny" quaternary title="重命名" @click="startRename">改名</NButton>
      <NButton size="tiny" quaternary title="调整挂载位置" @click="startMove">挪位</NButton>
      <NButton
        size="tiny"
        quaternary
        type="error"
        title="撤下（进回收站，可恢复）"
        @click="emit('action', { kind: 'retire', nodeId: node.id })"
      >
        撤下
      </NButton>
    </template>
  </span>
</template>

<style scoped>
/* 脱离行流：绝对定位贴右、悬停才显形。
   留在行内会占约 200px，把节点名挤成一字一行（见 TreeNodeItem 的说明）。 */
.acts {
  align-items: center;
  background: var(--bg-soft);
  border-radius: 4px;
  display: inline-flex;
  gap: 0.15rem;
  padding-left: 0.2rem;
  position: absolute;
  right: 0;
  top: 50%;
  transform: translateY(-50%);
  visibility: hidden;
}
</style>

<style>
/* 悬停「宿主」才露出工具栏。宿主 = **紧邻**承载它的那一行/那张卡片
   （`TreeNodeItem` 的 `.node__row`、`NodeCard` 的 `.card`），两者都自己加 `acts-host`。

   两个都不能省的细节：
   1. **必须是非 scoped 的独立块**：规则要匹配别的组件作用域里的祖先。写在 scoped 块里
      用 `:global(.acts-host:hover) .acts`，Vue 的 scoped 编译器会把后代部分**整段丢掉**，
      编译成 `.acts-host:hover`——菜单再也不出现，而且不报错、不警告（getComputedStyle 实测确认）。
   2. **必须是直接子代 `>`**，不能是后代选择器：`.acts-host` 曾经挂在 `<li>` 上，而节点树的
      `<li>` 是**嵌套**的（父 li 包着所有子 li），于是"悬停任意一行"会让根 li 命中 `:hover`，
      把整棵树的工具栏全点亮。挂在行/卡片上（它们不嵌套）+ 直接子代，才是"只亮这一行"。 */
.acts-host:hover > .acts,
.acts:focus-within {
  visibility: visible;
}
</style>
