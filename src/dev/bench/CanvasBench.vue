<script setup lang="ts">
/**
 * 画布管道基准（设计 5.10 的 spike）：2000 节点 mini-map + 50 展开叶子。
 *
 * 渲染后端按设计取 **Vue Flow**（DOM/SVG）。四层防御里这一层负责的是：
 * 结构性限流（LOD 限层）+ 视口裁剪 + 布局算一次不做物理动画。
 * 业务判断全在 `features/graph/lib/graph-lod.ts`——换后端（WebGL）不用改它。
 *
 * 报「同屏节点数」是重点：它必须**远小于总量**，否则结构性防御就是假的。
 */

import { VueFlow, useVueFlow } from "@vue-flow/core";
import "@vue-flow/core/dist/style.css";
import "@vue-flow/core/dist/theme-default.css";
import { computed, ref, shallowRef, useTemplateRef } from "vue";

import { formatStats, measureFrames } from "./bench";
import { generateGraph, type GraphNode } from "./fixtures";
import { visibleNodes } from "../../features/graph/lib/graph-lod";

const props = defineProps<{ say: (line: string) => void }>();

const { setViewport, viewport: flowViewport } = useVueFlow();

const nodes = shallowRef<GraphNode[]>([]);
const edges = shallowRef<Array<{ id: string; source: string; target: string }>>([]);
/** 用户展开的叶子（设计指标里的 50 个）。 */
const expanded = ref<ReadonlySet<string>>(new Set());
const size = ref({ w: 800, h: 400 });
const stageEl = useTemplateRef<HTMLElement>("stage");

const visible = computed(() =>
  visibleNodes(
    nodes.value,
    { x: flowViewport.value.x, y: flowViewport.value.y, zoom: flowViewport.value.zoom },
    size.value,
    expanded.value,
  ),
);

const flowNodes = computed(() =>
  visible.value.list.map((n) => ({
    id: n.id,
    type: "ariadne",
    position: { x: n.x, y: n.y },
    data: { label: n.label, summary: n.summary, detail: n.detail },
    draggable: false,
    selectable: false,
  })),
);

const flowEdges = computed(() => {
  const ids = new Set(visible.value.list.map((n) => n.id));
  return edges.value
    .filter((e) => ids.has(e.source) && ids.has(e.target))
    .map((e) => ({ id: e.id, source: e.source, target: e.target }));
});

/** 记住当前视口尺寸（裁剪要用真实尺寸）。 */
function syncSize(): void {
  const el = stageEl.value;
  if (el) size.value = { w: el.clientWidth || 800, h: el.clientHeight || 400 };
}

/** 造负载：2000 节点 + 50 个展开叶子。 */
function build(count = 2000, expand = 50): void {
  const g = generateGraph(count);
  nodes.value = g.nodes;
  edges.value = g.edges;
  // 展开：取最深一层的前 N 个（最典型的「点开看细节」）
  const deepest = [...g.nodes].sort((a, b) => b.depth - a.depth).slice(0, expand);
  expanded.value = new Set(deepest.map((n) => n.id));
  props.say(`画布负载：${g.nodes.length} 节点 / ${g.edges.length} 边，展开 ${expanded.value.size} 叶`);
}

/** 布局宽度（`generateGraph` 的默认值）与它的中心：相机要对准内容，不然停在一片空白上。 */
const LAYOUT_WIDTH = 4000;
const CENTER_X = LAYOUT_WIDTH / 2;

/** 等一帧：视口回调是异步的，setViewport 之后必须等它落地再读同屏数。 */
function nextFrame(): Promise<void> {
  return new Promise((resolve) => requestAnimationFrame(() => resolve()));
}

/** 在指定缩放档位上测一段平移（以画布中心为起点，左右各摆一屏）。 */
async function panAt(zoom: number, ms: number, label: string): Promise<void> {
  const w = size.value.w;
  const x0 = w / 2 - CENTER_X * zoom;
  setViewport({ x: x0, y: 0, zoom });
  await nextFrame();
  props.say(
    `平移@zoom=${zoom.toFixed(2)}（${visible.value.level} 档，限层 ${String(visible.value.maxDepth)}）` +
      ` 同屏 ${visible.value.list.length}/${visible.value.total}  视口 ${size.value.w}x${size.value.h}`
  );
  const stats = await measureFrames({
    durationMs: ms,
    onFrame: (t) => {
      // 来回平移一屏宽度
      const phase = (t / 1400) % 2;
      const x = x0 - (phase < 1 ? phase : 2 - phase) * w;
      setViewport({ x, y: 0, zoom });
    },
  });
  props.say(`  ${formatStats(label, stats)}`);
}

/** 跑完整套：三档平移 + 一段缩放动画。 */
async function run(): Promise<void> {
  syncSize();
  if (!nodes.value.length) build();
  const ms = 1800;
  trackPeak();

  await panAt(0.2, ms, "平移·branch");
  await panAt(0.5, ms, "平移·cluster");
  await panAt(1.2, ms, "平移·detail");

  // 缩放动画：0.15 → 1.5，档位会依次跨过去（这是最容易掉帧的一条）
  const seen = new Set<string>();
  const zoomStats = await measureFrames({
    durationMs: 2400,
    onFrame: (t) => {
      const k = Math.min(1, t / 2400);
      const zoom = 0.15 * Math.pow(10, k); // 0.15 → 1.5
      setViewport({ x: size.value.w / 2 - CENTER_X * zoom, y: 0, zoom });
      seen.add(visible.value.level);
    },
  });
  props.say(`  ${formatStats("缩放 0.15→1.5", zoomStats)}  跨档位 ${[...seen].join("→")}`);
  props.say(
    `画布判定：55fps 阈值下 p95 ≤ 18.2ms；同屏峰值 ${peak.value}/${nodes.value.length} 节点` +
      `（结构性防御成立的前提是它远小于总量）`
  );
}

/** 同屏节点数的峰值（用 rAF 采样，不停表）。 */
const peak = ref(0);
let tracking = 0;
function trackPeak(): void {
  cancelAnimationFrame(tracking);
  const tick = (): void => {
    peak.value = Math.max(peak.value, visible.value.list.length);
    tracking = requestAnimationFrame(tick);
  };
  tracking = requestAnimationFrame(tick);
}
defineExpose({ run, build });
</script>

<template>
  <div ref="stage" class="stage">
    <VueFlow
      :nodes="flowNodes"
      :edges="flowEdges"
      :min-zoom="0.1"
      :max-zoom="2.5"
      :nodes-draggable="false"
      :nodes-connectable="false"
      :elements-selectable="false"
      :zoom-on-double-click="false"
      :prevent-scrolling="true"
      class="flow"
    >
      <template #node-ariadne="{ data }">
        <div class="n" :class="{ 'n--detail': data.detail }">
          <span v-if="data.detail" class="n__label">{{ data.label }}</span>
          <span v-if="data.detail" class="n__sum">{{ data.summary }}</span>
        </div>
      </template>
    </VueFlow>
  </div>
</template>

<style scoped>
.stage {
  height: 100%;
  width: 100%;
}
.flow {
  height: 100%;
  width: 100%;
}
.n {
  background: color-mix(in srgb, var(--accent) 45%, transparent);
  border: 1px solid var(--accent);
  border-radius: 3px;
  height: 8px;
  width: 8px;
}
.n--detail {
  background: var(--bg-soft);
  border-radius: 5px;
  height: auto;
  padding: 1px 3px;
  width: auto;
}
.n__label {
  display: block;
  font-size: 9px;
  font-weight: 600;
  white-space: nowrap;
}
.n__sum {
  color: var(--fg-dim);
  display: block;
  font-size: 8px;
  white-space: nowrap;
}
</style>
