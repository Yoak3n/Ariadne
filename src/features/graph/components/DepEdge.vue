<script setup lang="ts">
/**
 * 依赖叠加边（橙色虚线 + 箭头）。
 *
 * 为什么不直接用内置边：
 * - 内置边只能在 `edges` 数组里控制显隐，而数组一变 Vue Flow 会重灌整批边；
 *   这里把边全部注册、由组件自己根据焦点决定画不画，数组永远不动。
 * - 内置边的端口由节点定义固定死（左进右出）。依赖边是跨分支的，固定端口会
 *   把线拉成横穿整列的长对角线。这里按两张卡的相对位置自己算锚点：
 *     · 不同列：从彼此相对的那条竖边进出（左对右 / 右对左）
 *     · 同列且相邻：直接上下连
 *     · 同列但隔了卡片：从列右侧的缝隙绕过去
 *
 * 曲线统一用轻微弧线，箭头保留，文字标签不再画（前置名单在底栏清单里）。
 */

import { BaseEdge, getBezierPath, Position } from "@vue-flow/core";
import { computed, inject, type CSSProperties } from "vue";

import { GRAPH_FOCUS } from "../lib/graph-focus";
import { CARD_H, CARD_W, GAP_Y } from "../lib/graph-geometry";

/** Vue Flow 传进来的节点几何（只用到位置与量出来的尺寸）。 */
interface NodeGeometry {
  position: { x: number; y: number };
  computedPosition?: { x: number; y: number };
  dimensions?: { width: number; height: number };
}

const props = defineProps<{
  id: string;
  source: string;
  target: string;
  sourceX: number;
  sourceY: number;
  targetX: number;
  targetY: number;
  sourceNode?: NodeGeometry;
  targetNode?: NodeGeometry;
  style?: CSSProperties;
  markerEnd?: string;
}>();

const focus = inject(GRAPH_FOCUS, null);

/** 焦点是否落在这条边的任一端。 */
const lit = computed(() => {
  const id = focus?.focusId.value;
  return id != null && (id === props.source || id === props.target);
});

interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** 节点盒子；尺寸还没量出来时退回卡片常量。 */
function boxOf(node: NodeGeometry | undefined, fallbackX: number, fallbackY: number): Box {
  const pos = node?.computedPosition ?? node?.position ?? { x: fallbackX, y: fallbackY };
  return {
    x: pos.x,
    y: pos.y,
    w: node?.dimensions?.width || CARD_W,
    h: node?.dimensions?.height || CARD_H,
  };
}

/**
 * 同列的多条依赖如果都挤在同一条缝隙上会叠在一起。
 * 用边 id 稳定地分三档，落在列间 44px 的缝隙里。
 */
function laneOffset(id: string): number {
  let h = 0;
  for (let i = 0; i < id.length; i++) h = (h * 31 + id.charCodeAt(i)) >>> 0;
  return (h % 3) * 10;
}

const path = computed(() => {
  const s = boxOf(props.sourceNode, props.sourceX, props.sourceY);
  const t = boxOf(props.targetNode, props.targetX, props.targetY);
  const scx = s.x + s.w / 2;
  const scy = s.y + s.h / 2;
  const tcx = t.x + t.w / 2;
  const tcy = t.y + t.h / 2;

  // 不同列：从相对的两条竖边进出。
  if (Math.abs(scx - tcx) >= 1) {
    const toRight = scx < tcx;
    const [d] = getBezierPath({
      sourceX: toRight ? s.x + s.w : s.x,
      sourceY: scy,
      targetX: toRight ? t.x : t.x + t.w,
      targetY: tcy,
      sourcePosition: toRight ? Position.Right : Position.Left,
      targetPosition: toRight ? Position.Left : Position.Right,
      curvature: 0.2,
    });
    return d;
  }

  // 同列且相邻：上下直接连，不绕路。
  if (Math.abs(tcy - scy) <= GAP_Y + 1) {
    const down = tcy > scy;
    const [d] = getBezierPath({
      sourceX: scx,
      sourceY: down ? s.y + s.h : s.y,
      targetX: tcx,
      targetY: down ? t.y : t.y + t.h,
      sourcePosition: down ? Position.Bottom : Position.Top,
      targetPosition: down ? Position.Top : Position.Bottom,
      curvature: 0.5,
    });
    return d;
  }

  // 同列且中间隔了卡片：从右侧缝隙绕过去，横坐标始终在卡片外侧。
  const sRight = s.x + s.w;
  const tRight = t.x + t.w;
  const lane = Math.max(sRight, tRight) + 14 + laneOffset(props.id);
  return `M${sRight},${scy} C${lane},${scy} ${lane},${tcy} ${tRight},${tcy}`;
});
</script>

<template>
  <BaseEdge v-if="lit" :id="id" :path="path" :style="style" :marker-end="markerEnd" />
</template>
