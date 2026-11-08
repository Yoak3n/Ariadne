<script setup lang="ts">
/**
 * 正文流（阅读管道，设计 5.10 方案 A「树状文档」）。
 *
 * 每轮 = 一个块：头行（角色 / 摘要 / 徽标）+ **正文 markdown 完整排版**。
 * 块列表走虚拟化 + 高度测量缓存——**只排视口内那几块**，所以排版成本与历史总量无关。
 *
 * chip 由 `shared/reading/markdown.ts` 在 HTML 层装饰（inline 元素），这里用事件委托接点击。
 */

import { useVirtualizer } from "@tanstack/vue-virtual";
import { computed, nextTick, ref, watch } from "vue";

import { decorateTerms, renderMarkdown } from "./markdown";
import type { DocBlock, TermRow } from "../types";

const props = defineProps<{
  blocks: DocBlock[];
  /** 已知术语（正文里据此包 chip）。 */
  terms: TermRow[];
  /** 分支 id → 标签（头行徽标用）。 */
  /** 新块进来时自动滚到底（对话用；基准测量用 false，免得干扰）。 */
  follow?: boolean;
  /** 每次加一都强制贴底一次（从别的卡片切回实时输出时用）。 */
  followSignal?: number;
}>();

const emit = defineEmits<{ ask: [term: string] }>();

const scrollEl = ref<HTMLElement | null>(null);
/** 装饰结果缓存：块 id + 正文 → 装饰后 HTML（来回滚动不重复解析）。
 *
 * 键里必须带正文本身，不能只带长度：流式块会长，两个不同的等待句可能一样长；
 * 只按长度做键会把上一句的 HTML 当成这一句（切卡片时标题变了、正文没变）。
 */
let cache = new Map<string, string>();
watch(
  () => props.terms,
  () => {
    cache = new Map();
  },
);

/**
 * 贴底跟随的边界（px）：离底部这么近就仍算「在底部」，继续跟随。
 *
 * 判据必须在**内容长高之前**量（watch 回调跑在组件重渲染前），否则新长出来的
 * 那一段会把「与底部的距离」撑大，跟随会在第一帧就误判成「用户翻上去了」而停住。
 */
const NEAR_BOTTOM_PX = 32;

/** 现在是否贴在底部附近（用户往上翻看时就不是）。 */
function nearBottom(el: HTMLElement): boolean {
  return el.scrollHeight - el.scrollTop - el.clientHeight <= NEAR_BOTTOM_PX;
}

/**
 * 贴底跟随：新内容进来时滚到底——**但用户往上翻看时不抢他的位置**。
 *
 * 以前是无条件滚底：一边流式一边把往上读的人拽回去。现在只有本来就在底部
 * （离底 ≤ [`NEAR_BOTTOM_PX`]）才跟；翻回底部后，下一帧的增长会自然恢复跟随。
 * 基准（`follow=false`）不做这件事。
 */
async function followBottom(): Promise<void> {
  if (!props.follow) return;
  const el = scrollEl.value;
  const sticky = el ? nearBottom(el) : false;
  await nextTick();
  if (!el || !sticky) return;
  el.scrollTop = el.scrollHeight;
}

/** 新块进来滚到底（对话体验；基准里关掉）。 */
watch(() => props.blocks.length, followBottom);

/**
 * 强制贴底一次（不看用户当前滚动位置）。
 *
 * 切回实时输出时不能复用「离底才跟随」的判据：滚动位置还停在上一张卡的
 * 正文里，按那条规则会被当成「用户翻上去了」而不跟。等 DOM 更新完再滚。
 */
watch(
  () => props.followSignal,
  () => {
    void nextTick(() => {
      const el = scrollEl.value;
      if (el) el.scrollTop = el.scrollHeight;
    });
  },
);

/**
 * 最后一块的**长度签名**（正文 + 过程活动）：任一增长都滚到底。
 *
 * 流式正文与活动都是在同一块里长出来的，不重挂载；所以看长度就够了。
 */
const liveTail = computed(() => {
  const last = props.blocks[props.blocks.length - 1];
  if (!last) return 0;
  const activity = last.activity;
  const grown = activity ? activity.thinking.length + activity.tools.length : 0;
  return last.markdown.length + grown;
});
watch(liveTail, followBottom);

/**
 * 折叠块的展开态（按块 id 记）。
 *
 * 展开态**不进缓存、也不清**：重投影后同一轮的块 id 一样（`trunk#t5-s2-c0`），
 * 所以刷新一轮不会把用户已经点开的思考重新折上。
 */
const open = ref<Set<string>>(new Set());

/** 折叠块是否展开。 */
function isOpen(id: string): boolean {
  return open.value.has(id);
}

/** 点标题行：收起 / 展开（换新 Set 才会触发视图更新）。 */
function toggle(id: string): void {
  const next = new Set(open.value);
  if (!next.delete(id)) next.add(id);
  open.value = next;
}

/** 块的正文 HTML（渲染 + 术语装饰，带缓存）。 */
function htmlOf(block: DocBlock): string {
  const key = `${block.id}\u0000${block.markdown}`;
  const hit = cache.get(key);
  if (hit !== undefined) return hit;
  const out = decorateTerms(renderMarkdown(block.markdown), props.terms);
  cache.set(key, out);
  return out;
}

const virtualizer = useVirtualizer(
  computed(() => ({
    count: props.blocks.length,
    getScrollElement: () => scrollEl.value,
    // 初值只用于首屏估算，真实高度由 measureElement 量出来（变量高度文本块）
    estimateSize: () => 520,
    overscan: 4,
    getItemKey: (index: number) => props.blocks[index]?.id ?? index,
  })),
);

const items = computed(() => virtualizer.value.getVirtualItems());
const totalSize = computed(() => virtualizer.value.getTotalSize());

const measure = (el: unknown): void => {
  if (el) virtualizer.value.measureElement(el as Element);
};

/** chip 点击：事件委托（chip 是 v-html 里的裸 button）。 */
function onClick(ev: MouseEvent): void {
  const el = (ev.target as HTMLElement | null)?.closest("[data-term]");
  const term = el?.getAttribute("data-term");
  if (term) emit("ask", term);
}

/** 工具行的状态标记（运行中 / 成功 / 失败）。 */
function statusMark(status: "running" | "ok" | "fail"): string {
  return status === "ok" ? "✓" : status === "fail" ? "✗" : "…";
}

/** 状态标记的悬停说明。 */
function statusTitle(status: "running" | "ok" | "fail"): string {
  return status === "ok" ? "已完成" : status === "fail" ? "失败" : "执行中";
}

/** 供基准脚本驱动滚动（每帧调一次，模拟连续滚动）。 */
function scrollBy(dy: number): void {
  const el = scrollEl.value;
  if (el) el.scrollTop += dy;
}
/** 回到顶部（基准的每次跑用同一个起点）。 */
function scrollToTop(): void {
  if (scrollEl.value) scrollEl.value.scrollTop = 0;
}
/** 已挂载的块数（看虚拟化到底排了几块）。 */
function mountedCount(): number {
  return items.value.length;
}
defineExpose({ scrollBy, scrollToTop, mountedCount });
</script>

<template>
  <div ref="scrollEl" class="stream">
    <div class="stream__inner" :style="{ height: `${totalSize}px` }">
      <article
        v-for="vi in items"
        :key="String(vi.key)"
        :ref="measure"
        :data-index="vi.index"
        class="block"
        :class="[blocks[vi.index]?.fold ? 'block--fold' : `block--${blocks[vi.index]?.role}`]"
        :style="{ transform: `translateY(${vi.start}px)` }"
      >
        <!-- 折叠块（一轮中间那几步的思考 / 工具调用）：折叠态一行，点开就地展开 -->
        <template v-if="blocks[vi.index]?.fold">
          <button
            class="fold"
            type="button"
            :aria-expanded="isOpen(blocks[vi.index]!.id)"
            @click="toggle(blocks[vi.index]!.id)"
          >
            <span class="fold__caret">{{ isOpen(blocks[vi.index]!.id) ? "▾" : "▸" }}</span>
            <span class="fold__label">{{ blocks[vi.index]!.fold!.label }}</span>
            <span v-if="blocks[vi.index]!.fold!.summary" class="fold__summary">
              {{ blocks[vi.index]!.fold!.summary }}
            </span>
          </button>
          <pre v-if="isOpen(blocks[vi.index]!.id)" class="fold__body">{{ blocks[vi.index]!.markdown }}</pre>
        </template>

        <template v-else>
          <header class="block__head">
            <span v-if="blocks[vi.index]?.role === 'user'" class="badge">你</span>
            <span v-if="blocks[vi.index]?.title" class="block__title">
              {{ blocks[vi.index]?.title }}
            </span>
            <span v-if="blocks[vi.index]?.sediment" class="badge">
              沉淀 卡片 {{ blocks[vi.index]!.sediment!.cards }} · 待补
              {{ blocks[vi.index]!.sediment!.pending }}
              <template v-if="blocks[vi.index]!.sediment!.terms">
                · 术语 {{ blocks[vi.index]!.sediment!.terms }}
              </template>
            </span>
            <span v-if="blocks[vi.index]?.error" class="badge badge--warn">
              {{ blocks[vi.index]!.error }}
            </span>
          </header>
          <!-- 生成中的过程（等待期填的静默）：思考一段灰字 + 工具行清单，轮末随本块退场 -->
          <div v-if="blocks[vi.index]?.activity" class="act">
            <div v-if="blocks[vi.index]!.activity!.thinking" class="act__think">
              <pre class="act__think-body">{{ blocks[vi.index]!.activity!.thinking }}</pre>
            </div>
            <ul v-if="blocks[vi.index]!.activity!.tools.length" class="act__tools">
              <li
                v-for="tool in blocks[vi.index]!.activity!.tools"
                :key="tool.id"
                class="act__tool"
                :class="`act__tool--${tool.status}`"
                :title="statusTitle(tool.status)"
              >
                <span class="act__mark">{{ statusMark(tool.status) }}</span>
                <span class="act__name">{{ tool.name }}</span>
                <span v-if="tool.arguments" class="act__args">{{ tool.arguments }}</span>
              </li>
            </ul>
          </div>
          <!-- eslint-disable-next-line vue/no-v-html -- 正文由 markdown-it 渲染，`html:false` 已禁掉 raw HTML -->
          <div class="md" v-html="htmlOf(blocks[vi.index]!)" @click="onClick" />
        </template>
      </article>
    </div>
  </div>
</template>

<style scoped>
.stream {
  height: 100%;
  overflow-y: auto;
}
.stream__inner {
  position: relative;
  width: 100%;
}
.block {
  left: 0;
  padding: var(--sp-2) var(--sp-4) var(--sp-3);
  position: absolute;
  right: 0;
  top: 0;
}
.block--assistant {
  background: var(--bg-soft);
}
.block--user {
  background: color-mix(in srgb, var(--accent) 6%, transparent);
}

/* 折叠块：一行一条（▸ 思考 · 一行摘要），比正文块轻 */
.block--fold {
  padding-bottom: var(--sp-2);
  padding-top: var(--sp-2);
}
.fold {
  align-items: baseline;
  /* 小块的样子：底色 + 边框 + 圆角——一条灰字贴在面板边上会「融进边框」，
     看不出它是个能点开的东西（2026-10-18 用户实机反馈） */
  background: var(--bg-soft);
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  color: var(--fg-dim);
  cursor: pointer;
  display: flex;
  font-size: var(--fs-sm);
  gap: var(--sp-1);
  padding: var(--sp-1) var(--sp-2);
  text-align: left;
  width: 100%;
}
.fold:hover {
  border-color: color-mix(in srgb, var(--accent) 45%, transparent);
}
.fold:hover .fold__label {
  color: var(--accent);
}
.fold__caret {
  color: var(--fg-faint);
  font-size: var(--fs-xs);
}
.fold__label {
  flex: 0 0 auto;
  font-weight: 600;
}
/* 折叠态的一行摘要：挤在一行里，多了给省略号（要读全文点开） */
.fold__summary {
  color: var(--fg-faint);
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
/* 展开的正文：原样文本（工具参数 / 结果），限高滚动，别把流撑爆 */
.fold__body {
  background: var(--bg);
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  color: var(--fg-dim);
  font-family: var(--mono);
  font-size: var(--fs-xs);
  line-height: var(--lh-base);
  margin: var(--sp-1) 0 var(--sp-0);
  max-height: 22rem;
  overflow: auto;
  padding: var(--sp-2);
  white-space: pre-wrap;
  word-break: break-word;
}
/* 生成中的过程（等待期）：思考一段灰字（底部对齐、超出裁顶）+ 工具行清单 */
.act {
  margin: var(--sp-1) 0 var(--sp-2);
}
.act__think {
  color: var(--fg-faint);
  display: flex;
  flex-direction: column;
  /* 底部对齐 + 顶部裁：永远看得到最新一段（CSS 版「跟尾巴」，不滚不抖） */
  justify-content: flex-end;
  max-height: 11rem;
  overflow: hidden;
}
.act__think-body {
  font-family: var(--mono);
  font-size: var(--fs-xs);
  line-height: var(--lh-base);
  margin: 0;
  white-space: pre-wrap;
  word-break: break-word;
}
.act__tools {
  list-style: none;
  margin: var(--sp-2) 0 0;
  padding: 0;
}
.act__tool {
  align-items: baseline;
  display: flex;
  font-size: var(--fs-xs);
  gap: var(--sp-1);
}
.act__mark {
  color: var(--fg-faint);
  flex: 0 0 auto;
}
.act__tool--ok .act__mark {
  color: var(--ok);
}
.act__tool--fail .act__mark {
  color: var(--warning);
}
.act__name {
  color: var(--fg-dim);
  flex: 0 0 auto;
  font-family: var(--mono);
}
.act__args {
  color: var(--fg-faint);
  flex: 1;
  font-family: var(--mono);
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.block__head {
  align-items: baseline;
  border-bottom: 1px solid var(--line);
  display: flex;
  gap: var(--sp-1);
  padding-bottom: 0.25rem;
}
.block__title {
  flex: 1;
  font-size: var(--fs-md);
  font-weight: 600;
}
.badge {
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  color: var(--fg-dim);
  font-size: var(--fs-xs);
  padding: 0 0.35em;
}
.badge--branch {
  border-color: var(--accent);
  color: var(--accent);
}
.badge--warn {
  border-color: color-mix(in srgb, var(--warning) 55%, transparent);
  color: var(--warning);
}

/* 正文 markdown 的排版（v-html 内容要 :deep） */
.md {
  font-size: var(--fs-lg);
  line-height: var(--lh-loose);
  word-break: break-word;
}
/* 标题两级：h1/h2 上 20px，h3 与正文同大但加重——只靠字号分不出层级 */
.md :deep(h1),
.md :deep(h2) {
  font-size: var(--fs-xl);
  font-weight: 700;
  line-height: var(--lh-tight);
  margin: var(--sp-6) 0 var(--sp-2);
}
.md :deep(h3),
.md :deep(h4) {
  font-size: var(--fs-lg);
  font-weight: 700;
  margin: var(--sp-4) 0 var(--sp-2);
}
.md :deep(h1:first-child),
.md :deep(h2:first-child),
.md :deep(h3:first-child),
.md :deep(h4:first-child) {
  margin-top: 0;
}
.md :deep(p) {
  margin: var(--sp-3) 0;
}
.md :deep(ul),
.md :deep(ol) {
  margin: var(--sp-3) 0;
  padding-left: 1.3rem;
}
.md :deep(li) {
  margin: var(--sp-1) 0;
}
.md :deep(pre) {
  background: var(--bg);
  border: 1px solid var(--line);
  border-radius: var(--radius-md);
  margin: var(--sp-3) 0;
  overflow-x: auto;
  padding: var(--sp-2) var(--sp-3);
}
.md :deep(code) {
  font-family: var(--mono);
  font-size: var(--fs-base);
}
.md :deep(:not(pre) > code) {
  background: var(--bg);
  border-radius: var(--radius-xs);
  padding: 0 0.25em;
}
.md :deep(strong) {
  font-weight: 600;
}
/* 术语 chip：inline 排版公民（设计 5.10） */
.md :deep(.term-chip) {
  background: color-mix(in srgb, var(--accent) 10%, transparent);
  border: 1px solid color-mix(in srgb, var(--accent) 45%, transparent);
  border-radius: var(--radius-sm);
  color: var(--accent);
  cursor: pointer;
  font: inherit;
  line-height: inherit;
  padding: 0 0.25em;
}
.md :deep(.term-chip--unmet) {
  border-style: dashed;
}
</style>
