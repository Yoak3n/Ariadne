<script setup lang="ts">
/**
 * 画布卡片（图谱视图的自定义节点）——XMind / Obsidian 白板那种卡片。
 *
 * **定高**是刻意的：布局用均匀 `gapY` 排卡片，卡片一变高就得预量文字，
 * 不然一定重叠。所以标题限两行截断，卡片高度恒定，几何可预测。
 *
 * `compact` 是结构性限流的那一档（缩得远时只留名字）：**几何不变、内容变少**，
 * 于是低缩放下同屏 DOM 数与排版成本都掉一个数量级，而树形不会变形。
 *
 * 卡片可拖拽（HTML5 DnD）换同级顺序，落点判定在 `features/graph/lib/reorder.ts`。两个必需的类名：
 * `nopan` 让 Vue Flow 的 d3-zoom **不接管**卡片上的 mousedown（否则它 `preventDefault`
 * 会掐死原生拖拽）；`acts-host` 让悬停工具栏显形。拖拽只改顺序，不改坐标——
 * 坐标是 `tidyLayout` 算出来的，拖完本来就会弹回去。
 */

import { Handle, Position } from "@vue-flow/core";
import { NTag } from "naive-ui";
import { computed, inject } from "vue";

import NodeActions from "./NodeActions.vue";
import type { NodeDrag } from "../composables/useNodeDrag";
import { GRAPH_FOCUS } from "../lib/graph-focus";
import type { NodeAction, NodeRow } from "../../../shared/types";

/** 画布卡片数据（由 `GraphCanvas` 组装）。 */
export interface CardData {
  row: NodeRow;
  all: NodeRow[];
  childCount: number;
  collapsed: boolean;
  /** 依赖叠加层里指进来的前置（「建立在 X 上」）。 */
  prereqs: string[];
  onToggle: (id: string) => void;
  /** 点卡片 = 钉住/取消钉住（看它的依赖）。 */
  onPin: (id: string) => void;
  onAction: (a: NodeAction) => void;
}

const props = defineProps<{ id: string; data: CardData; drag: NodeDrag }>();

/** 展示状态走上下文，不进 `data`——否则悬停/缩放会重建整张图的卡片。 */
const focus = inject(GRAPH_FOCUS, null);
const compact = computed(() => focus?.compact.value ?? false);
const dim = computed(() => {
  const lit = focus?.litSet.value;
  return lit != null && !lit.has(props.id);
});
const focused = computed(() => focus?.pinnedId.value === props.id);

/** 正在被拖 / 是当前落点（落点指示条画在上还是下）。 */
const dragging = computed(() => props.drag.isDragging(props.id));
const indicator = computed(() => props.drag.indicatorAt(props.id));

/**
 * 生命周期 → 样式键。
 *
 * 不直接把中文当类名：CSS 标识符虽然允许非 ASCII，但选择器、工具链、
 * 以及以后可能的原子化 CSS 都对它不友好。这里做一层显式映射。
 */
const STYLE_KEY: Record<string, string> = {
  待补: "todo",
  学习中: "learning",
  已检查: "checked",
  已巩固: "solid",
};
function styleKey(lifecycle: string): string {
  return STYLE_KEY[lifecycle] ?? "todo";
}

/** 动作按钮上的点击/双击不冒泡到卡片（不然点两下「我懂了」会顺手触发追问）。 */
const swallow = (): void => {};

/** 稳定的适配函数：NodeActions 的 props 不随卡片重绘而变，子组件因此可以跳过更新。 */
const onAction = (a: NodeAction): void => props.data.onAction(a);
</script>

<template>
  <div
    class="card acts-host nopan"
    :class="[
      `card--${styleKey(data.row.lifecycle)}`,
      {
        'card--folded': data.collapsed,
        'card--compact': compact,
        'card--dim': dim,
        'card--focus': focused,
        'card--dragging': dragging,
        'card--drop-before': indicator === 'before',
        'card--drop-after': indicator === 'after',
      },
    ]"
    :title="data.childCount ? '点一下看它的前置/后继；▾ 收起子概念；拖动可换同级顺序' : '点一下看它的前置/后继；拖动可换同级顺序'"
    draggable="true"
    @dragstart="drag.onStart(id, $event)"
    @dragover="drag.onOver(id, $event)"
    @drop="drag.onDrop(id, $event)"
    @dragend="drag.onEnd()"
    @click="data.onPin(id)"
  >
    <Handle type="target" :position="Position.Left" class="card__port" />

    <div class="card__head">
      <span class="card__label">{{ data.row.label }}</span>
      <NTag v-if="!compact" size="tiny" :bordered="false">{{ data.row.lifecycle }}</NTag>
    </div>

    <div v-if="!compact" class="card__foot">
      <button
        v-if="data.childCount"
        class="card__fold"
        :title="data.collapsed ? `展开 ${data.childCount} 个子概念` : '收起子概念'"
        @click.stop="data.onToggle(id)"
        @dragstart.stop.prevent
      >
        {{ data.collapsed ? `▸ ${data.childCount}` : "▾" }}
      </button>
      <span class="card__grade">{{ data.row.evidence_grade }}</span>
      <span v-if="data.prereqs.length" class="card__pre" :title="`前置：${data.prereqs.join('、')}`">
        前置 {{ data.prereqs.length }}
      </span>
    </div>

    <NodeActions
      v-if="!compact"
      :node="data.row"
      :nodes="data.all"
      @click.stop="swallow"
      @dblclick.stop="swallow"
      @action="onAction"
    />

    <Handle type="source" :position="Position.Right" class="card__port" />
  </div>
</template>

<style scoped>
.card {
  background: var(--bg-soft);
  border: 1px solid var(--line);
  border-left: 3px solid var(--fg-dim);
  border-radius: var(--radius-md);
  box-shadow: var(--shadow-card);
  box-sizing: border-box;
  cursor: pointer;
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  height: 56px;
  justify-content: center;
  padding: var(--sp-1) var(--sp-2);
  position: relative;
  width: 200px;
}
/* 生命周期决定左边那道色条：一眼看出哪儿还没检查过 */
.card--todo {
  border-left-color: var(--fg-dim);
}
.card--learning {
  border-left-color: var(--info);
}
.card--checked {
  border-left-color: var(--ok);
}
.card--solid {
  border-left-color: var(--warning);
}
.card--folded {
  background: color-mix(in srgb, var(--accent) 7%, var(--bg-soft));
}
/* 有焦点时，无关卡片退到背景：可读性来自"同时讲几件事" */
.card--dim {
  opacity: 0.3;
}
.card--dim:hover {
  opacity: 1;
}
/* 参考点：环 + 提亮，一眼找到"我现在在看谁" */
.card--focus {
  border-color: var(--accent);
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 55%, transparent);
}
/* 紧凑档：高度砍到一半，只留标题一行——几何仍是 200px 宽，树形不变 */
.card--compact {
  height: 30px;
  padding: var(--sp-0) var(--sp-2);
}
.card--compact .card__label {
  -webkit-line-clamp: 1;
  font-size: var(--fs-sm);
}
/* 拖拽排序：被拖的卡片压暗；落点用一根横条表示「插到这儿」。
   横条比卡片宽出去一点，于是"插到两个兄弟之间"看起来是插在**缝**里。 */
.card--dragging {
  opacity: 0.45;
}
.card--drop-before::before,
.card--drop-after::after {
  background: var(--accent);
  border-radius: var(--radius-xs);
  content: "";
  height: 3px;
  left: -6px;
  position: absolute;
  right: -6px;
}
.card--drop-before::before {
  top: -5px;
}
.card--drop-after::after {
  bottom: -5px;
}
.card__head {
  align-items: center;
  display: flex;
  gap: var(--sp-1);
}
.card__label {
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  display: -webkit-box;
  flex: 1;
  font-size: var(--fs-base);
  font-weight: 600;
  line-height: 1.15; /* 定高卡片专用：1.3 会顶出 56px 的卡片 */
  overflow: hidden;
}
.card__foot {
  align-items: center;
  color: var(--fg-dim);
  display: flex;
  font-size: var(--fs-xs);
  gap: var(--sp-1);
}
/* 悬停时动作条占用底栏：说明文字让位，折叠按钮留在最左，不被动作条盖住。
   标题行必须始终可读——这正是动作条从「垂直居中」改到「贴底」的原因。 */
.card:hover .card__grade,
.card:hover .card__pre {
  display: none;
}
.card__grade {
  font-family: var(--mono);
}
.card__fold,
.card__pre {
  background: none;
  border: none;
  color: var(--accent);
  cursor: pointer;
  font-size: var(--fs-xs);
  padding: 0;
}
.card__pre {
  color: var(--warning);
  cursor: help;
}
/* 端口画小一点：连线本来就够密了 */
.card__port {
  background: var(--line);
  height: 6px;
  width: 6px;
}
</style>
