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
  branchLabels?: Record<string, string>;
  /** 新块进来时自动滚到底（对话用；基准测量用 false，免得干扰）。 */
  follow?: boolean;
}>();

const emit = defineEmits<{ ask: [term: string] }>();

const scrollEl = ref<HTMLElement | null>(null);
/** 装饰结果缓存：块 id → 装饰后 HTML（来回滚动不重复解析）。 */
let cache = new Map<string, string>();
watch(
  () => props.terms,
  () => {
    cache = new Map();
  },
);

/** 新块进来滚到底（对话体验；基准里关掉）。 */
watch(
  () => props.blocks.length,
  async () => {
    if (!props.follow) return;
    await nextTick();
    const el = scrollEl.value;
    if (el) el.scrollTop = el.scrollHeight;
  },
);

/** 块的正文 HTML（渲染 + 术语装饰，带缓存）。 */
function htmlOf(block: DocBlock): string {
  const hit = cache.get(block.id);
  if (hit !== undefined) return hit;
  const out = decorateTerms(renderMarkdown(block.markdown), props.terms);
  cache.set(block.id, out);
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
        :class="`block--${blocks[vi.index]?.role}`"
        :style="{ transform: `translateY(${vi.start}px)` }"
      >
        <header class="block__head">
          <span class="badge">{{ blocks[vi.index]?.role === "user" ? "你" : "主干" }}</span>
          <span v-if="blocks[vi.index]?.branch" class="badge badge--branch">
            支线
            {{
              branchLabels?.[blocks[vi.index]!.branch!] ?? blocks[vi.index]!.branch
            }}
          </span>
          <span class="block__title">{{ blocks[vi.index]?.title }}</span>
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
        <!-- eslint-disable-next-line vue/no-v-html -- 正文由 markdown-it 渲染，`html:false` 已禁掉 raw HTML -->
        <div class="md" v-html="htmlOf(blocks[vi.index]!)" @click="onClick" />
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
  padding: 0.5rem 0.9rem 0.8rem;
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
.block__head {
  align-items: baseline;
  border-bottom: 1px solid var(--line);
  display: flex;
  gap: 0.4rem;
  padding-bottom: 0.25rem;
}
.block__title {
  flex: 1;
  font-size: var(--fs-md);
  font-weight: 600;
}
.badge {
  border: 1px solid var(--line);
  border-radius: 4px;
  color: var(--fg-dim);
  font-size: var(--fs-xs);
  padding: 0 0.35em;
}
.badge--branch {
  border-color: var(--accent);
  color: var(--accent);
}
.badge--warn {
  border-color: #d6a545;
  color: #b8860b;
}

/* 正文 markdown 的排版（v-html 内容要 :deep） */
.md {
  font-size: var(--fs-base);
  line-height: 1.7;
  word-break: break-word;
}
.md :deep(h1),
.md :deep(h2),
.md :deep(h3) {
  font-size: var(--fs-lg);
  margin: 0.7rem 0 0.35rem;
}
.md :deep(p) {
  margin: 0.35rem 0;
}
.md :deep(ul),
.md :deep(ol) {
  margin: 0.35rem 0;
  padding-left: 1.3rem;
}
.md :deep(li) {
  margin: 0.15rem 0;
}
.md :deep(pre) {
  background: var(--bg);
  border: 1px solid var(--line);
  border-radius: 6px;
  margin: 0.45rem 0;
  overflow-x: auto;
  padding: 0.5rem 0.6rem;
}
.md :deep(code) {
  font-family: var(--mono);
  font-size: var(--fs-md);
}
.md :deep(:not(pre) > code) {
  background: var(--bg);
  border-radius: 3px;
  padding: 0 0.25em;
}
.md :deep(strong) {
  font-weight: 600;
}
/* 术语 chip：inline 排版公民（设计 5.10） */
.md :deep(.term-chip) {
  background: color-mix(in srgb, var(--accent) 10%, transparent);
  border: 1px solid color-mix(in srgb, var(--accent) 45%, transparent);
  border-radius: 4px;
  color: var(--accent);
  cursor: pointer;
  font: inherit;
  font-size: var(--fs-base);
  line-height: inherit;
  padding: 0 0.25em;
}
.md :deep(.term-chip--unmet) {
  border-style: dashed;
}
</style>
