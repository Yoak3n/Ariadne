<script setup lang="ts">
/**
 * 承载量基准面板（设计 5.10 的 spike）。
 *
 * 为什么做成应用里的一块而不是外部脚本：指标（≥55fps、冷启动、内存）只在
 * **真实 WebView2** 里有意义。结果直接渲染成文本行——UIA 无障碍树能读出来，
 * 不必为了取数往生产代码里塞 IPC 导出。
 *
 * 数据可信的前提是窗口在前台：rAF 在后台会被节流到 ~1fps，所以每轮都记 focused。
 */

import { nextTick, ref, shallowRef, useTemplateRef } from "vue";

import CanvasBench from "./CanvasBench.vue";
import DocStream from "../../shared/reading/DocStream.vue";
import { bootMs, formatStats, heapMb, measureFrames, runEnv } from "./bench";
import { generateBlocks } from "./fixtures";
import type { DocBlock, TermRow } from "../../shared/types";

const props = defineProps<{ terms: TermRow[] }>();

const blocks = shallowRef<DocBlock[]>([]);
const lines = ref<string[]>([]);
const busy = ref(false);
/** 舞台当前演哪条管道。 */
const stage = ref<"doc" | "canvas">("doc");
const stream = useTemplateRef<InstanceType<typeof DocStream>>("stream");
const canvas = useTemplateRef<InstanceType<typeof CanvasBench>>("canvas");

/** 负载参数（默认即设计的验收指标）。 */
const blockCount = ref(2000);
const charsEach = ref(500);
/** 每帧滚多少像素（24 ≈ 1440px/s，正常阅读速度的几倍）。 */
const pxPerFrame = ref(24);
const durationMs = ref(3000);

function say(line: string): void {
  lines.value.push(line);
}

/** 等一帧，让浏览器真的完成排版（否则量到的是「赋完值」不是「画出来」）。 */
function nextFrame(): Promise<void> {
  return new Promise((resolve) => requestAnimationFrame(() => resolve()));
}

/** 按设计的负载跑一轮文档管道基准。 */
async function runDoc(): Promise<void> {
  if (busy.value) return;
  busy.value = true;
  stage.value = "doc";
  lines.value = [];
  try {
    const env = runEnv();
    const boot = bootMs();
    say(`环境：focused=${env.focused} visibility=${env.visibility} dpr=${env.dpr} viewport=${env.viewport}`);
    say(`启动：fcp=${boot.fcp ?? "?"}ms domReady=${boot.domReady ?? "?"}ms（页面存活 ${boot.now}ms）`);
    say(`负载：${blockCount.value} 块 × 约 ${charsEach.value} 字 markdown（含代码块），术语 ${props.terms.length} 条`);
    if (!env.focused) say("!! 窗口不在前台：rAF 被节流，以下数据无效");

    // ── 首屏：生成 + 挂载 + 真排版一帧 ──
    const t0 = performance.now();
    blocks.value = [];
    await nextTick();
    blocks.value = generateBlocks(blockCount.value, charsEach.value);
    await nextTick();
    await nextFrame();
    const firstPaint = performance.now() - t0;
    const streamRef = stream.value;
    say(`首屏：挂载 ${streamRef?.mountedCount() ?? "?"} 块，耗时 ${firstPaint.toFixed(1)}ms`);

    // ── 滚动一（冷）：从顶往下，每块都是第一次渲染 + 装饰 ──
    streamRef?.scrollToTop();
    await nextTick();
    const cold = await measureFrames({
      durationMs: durationMs.value,
      onFrame: () => streamRef?.scrollBy(pxPerFrame.value),
    });
    say(formatStats("滚动·冷（首次渲染）", cold));
    say(`  挂载块数 ${streamRef?.mountedCount() ?? "?"}`);

    // ── 滚动二（热）：回顶部重走同一段（装饰结果已缓存）──
    streamRef?.scrollToTop();
    await nextTick();
    const warm = await measureFrames({
      durationMs: durationMs.value,
      onFrame: () => streamRef?.scrollBy(pxPerFrame.value),
    });
    say(formatStats("滚动·热（装饰已缓存）", warm));

    const heap = heapMb();
    say(`内存：JS 堆 ${heap === null ? "不可用" : `${heap.toFixed(1)}MB`}`);
    say(
      `判定：55fps 阈值下 p95 ≤ 18.2ms 才算过 —— 冷 p95=${cold.p95.toFixed(1)}ms，热 p95=${warm.p95.toFixed(1)}ms`
    );
  } finally {
    busy.value = false;
  }
}

/** 跑画布管道基准（2000 节点 + 50 展开叶子）。 */
async function runCanvas(): Promise<void> {
  if (busy.value) return;
  busy.value = true;
  stage.value = "canvas";
  lines.value = [];
  try {
    const env = runEnv();
    say(`环境：focused=${env.focused} visibility=${env.visibility} dpr=${env.dpr} viewport=${env.viewport}`);
    if (!env.focused) say("!! 窗口不在前台：rAF 被节流，以下数据无效");
    await nextTick();
    await canvas.value?.run();
    const heap = heapMb();
    say(`内存：JS 堆 ${heap === null ? "不可用" : `${heap.toFixed(1)}MB`}`);
  } finally {
    busy.value = false;
  }
}

/** 清空负载（回到轻状态，便于下一轮从同一条件开始）。 */
async function reset(): Promise<void> {
  blocks.value = [];
  lines.value = [];
  await nextTick();
}
</script>

<template>
  <section class="bench">
    <header class="bench__bar">
      <strong>承载量基准</strong>
      <span class="hint">设计 5.10 的 spike · 指标：滚动 ≥55fps、冷启动 &lt;2s、内存 &lt;300MB</span>
      <button class="btn" type="button" :disabled="busy" @click="runDoc">
        {{ busy ? "跑…" : "跑文档管道" }}
      </button>
      <button class="btn" type="button" :disabled="busy" @click="runCanvas">
        {{ busy ? "跑…" : "跑画布管道" }}
      </button>
      <button class="btn" type="button" :disabled="busy" @click="reset">清空</button>
    </header>

    <div class="bench__params">
      <label>块数 <input v-model.number="blockCount" type="number" min="1" max="20000" /></label>
      <label>每块字数 <input v-model.number="charsEach" type="number" min="50" max="5000" /></label>
      <label>每帧滚动 px <input v-model.number="pxPerFrame" type="number" min="1" max="200" /></label>
      <label>时长 ms <input v-model.number="durationMs" type="number" min="500" max="20000" /></label>
    </div>

    <div class="bench__body">
      <div class="bench__out">
        <p v-for="(l, i) in lines" :key="i" class="line">{{ l }}</p>
        <p v-if="!lines.length" class="hint">点「跑文档管道」开始。</p>
      </div>
      <div class="bench__stage">
        <DocStream
          v-if="stage === 'doc' && blocks.length"
          ref="stream"
          :blocks="blocks"
          :terms="terms"
          @ask="() => {}"
        />
        <CanvasBench v-else-if="stage === 'canvas'" ref="canvas" :say="say" />
        <p v-else class="hint">（负载还没生成）</p>
      </div>
    </div>
  </section>
</template>

<style scoped>
.bench {
  background: var(--bg-soft);
  border: 1px solid var(--line);
  border-radius: 8px;
  display: flex;
  flex: 1;
  flex-direction: column;
  gap: 0.5rem;
  margin: 0.6rem 0.8rem;
  min-height: 0;
  padding: 0.7rem 0.9rem;
}
.bench__bar {
  align-items: center;
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}
.bench__params {
  display: flex;
  flex-wrap: wrap;
  gap: 0.8rem;
  font-size: 0.8rem;
}
.bench__params input {
  background: var(--bg);
  border: 1px solid var(--line);
  border-radius: 4px;
  color: inherit;
  font: inherit;
  padding: 0.1em 0.3em;
  width: 6rem;
}
.bench__body {
  display: grid;
  flex: 1;
  gap: 0.6rem;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1.3fr);
  min-height: 0;
}
.bench__out {
  border: 1px solid var(--line);
  border-radius: 6px;
  overflow-y: auto;
  padding: 0.4rem 0.5rem;
}
.bench__stage {
  border: 1px solid var(--line);
  border-radius: 6px;
  min-height: 0;
  overflow: hidden;
}
.line {
  font-family: var(--mono);
  font-size: 0.76rem;
  margin: 0.15rem 0;
  white-space: pre-wrap;
  word-break: break-word;
}
.hint {
  color: var(--fg-dim);
  font-size: 0.76rem;
}
.btn {
  background: var(--bg-soft);
  border: 1px solid var(--line);
  border-radius: 6px;
  color: inherit;
  cursor: pointer;
  font-size: 0.8rem;
  padding: 0 0.7em;
}
.btn:hover:not(:disabled) {
  border-color: var(--accent);
  color: var(--accent);
}
</style>
