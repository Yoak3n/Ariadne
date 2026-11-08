<script setup lang="ts">
/**
 * 节点动作工具栏（总体设计 5.3 的四类轻编辑 + 撤下）。
 *
 * 只发射动作，不自己调 API——写操作统一由 composable 收口。
 * 「挪位」的候选只过滤「显然不该出现」的（自身与后代），深度预算交给 Rust 判定。
 *
 * 为什么从「一排按钮」改成「主操作 + ⋯」：
 * 这里最多有 8 个动作，而图谱卡片只有 200px 宽；全排出来会盖住节点名、
 * 甚至溢出到邻卡。现在只留最常用的两个（开始学习 / 我懂了），
 * 其余（排序、待补、改名、挪位、撤下）收进下拉。
 *
 * 平时隐藏、悬停才出现：图谱里卡片多，动作按钮常显会把整张图读成一片按钮。
 * 用 opacity + pointer-events 而不是 visibility，键盘 Tab 仍能进入、聚焦后自动显形。
 */

import { NButton, NDropdown, NInput, NSelect } from "naive-ui";
import type { DropdownOption } from "naive-ui";
import { computed, ref } from "vue";

import { nextLifecycle, parentCandidates, siblingPosition } from "../../../shared/lib/tree";
import type { NodeAction, NodeRow } from "../../../shared/types";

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

/** 「⋯」里的次要动作：常用程度排序，删除类放最后并隔开。 */
const options = computed<DropdownOption[]>(() => [
  { key: "up", label: "同级上移", disabled: !canUp.value },
  { key: "down", label: "同级下移", disabled: !canDown.value },
  { type: "divider", key: "d1" },
  { key: "mark", label: "插入「我想搞懂 X」" },
  { key: "rename", label: "重命名" },
  { key: "move", label: "调整挂载位置" },
  { type: "divider", key: "d2" },
  { key: "retire", label: "撤下（进回收站）" },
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

/** 「⋯」选择：菜单项与动作一一对应，不在这里写业务分支。 */
function onSelect(key: string): void {
  switch (key) {
    case "up":
      emit("action", { kind: "reorder", nodeId: props.node.id, direction: "up" });
      break;
    case "down":
      emit("action", { kind: "reorder", nodeId: props.node.id, direction: "down" });
      break;
    case "mark":
      emit("action", { kind: "mark", nodeId: props.node.id, label: props.node.label });
      break;
    case "rename":
      startRename();
      break;
    case "move":
      startMove();
      break;
    case "retire":
      emit("action", { kind: "retire", nodeId: props.node.id });
      break;
  }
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
        :disabled="atTop"
        :title="atTop ? '已是最高档' : `推进到「${next}」`"
        @click="emit('action', { kind: 'lifecycle', nodeId: node.id, lifecycle: next })"
      >
        我懂了
      </NButton>

      <NDropdown trigger="click" placement="bottom-end" :options="options" @select="onSelect">
        <NButton size="tiny" quaternary title="更多操作（排序 / 待补 / 改名 / 挪位 / 撤下）">
          ⋯
        </NButton>
      </NDropdown>
    </template>
  </span>
</template>

<style scoped>
/* 脱离行流：绝对定位贴右、悬停才显形。
   留在行内会占约 200px，把节点名挤成一字一行（见 NodeCard 的说明）。

   贴**底**而不是垂直居中：卡片只有 56px 高，居中的动作条会横跨标题第二行；
   贴底后只占底栏那一行（底栏说明文字在悬停时让位），标题始终完整可读。 */
.acts {
  align-items: center;
  background: inherit;
  border-radius: var(--radius-sm);
  bottom: 0;
  display: inline-flex;
  gap: var(--sp-0);
  opacity: 0;
  padding: 0 var(--sp-1);
  pointer-events: none;
  position: absolute;
  right: 0;
}
/* size="tiny" 的按钮仍比底栏高，压到 18px 才不会顶到标题第二行 */
.acts :deep(.n-button) {
  font-size: var(--fs-xs);
  height: 18px;
  padding: 0 var(--sp-1);
}
</style>

<style>
/* 悬停「宿主」才露出工具栏。宿主 = **紧邻**承载它的那张卡片
   （`NodeCard` 的 `.card`，自己加 `acts-host`）。

   两个不能省的细节：
   1. **必须是非 scoped 的独立块**：规则要匹配别的组件作用域里的祖先。写在 scoped 块里
      用 `:global(.acts-host:hover) .acts`，Vue 的 scoped 编译器会把后代部分**整段丢掉**，
      编译成 `.acts-host:hover`——菜单再也不出现，而且不报错、不警告（getComputedStyle 实测确认）。
   2. **必须是直接子代 `>`**：只亮当前卡片，不把邻卡一起点亮。
   3. 用 opacity 而不是 visibility：visibility:hidden 的元素无法 Tab 聚焦；
      opacity:0 仍在 Tab 顺序里，`:focus-within` 一聚焦就显形。 */
.acts-host:hover > .acts,
.acts:focus-within {
  opacity: 1;
  pointer-events: auto;
}
</style>
