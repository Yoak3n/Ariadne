<script setup lang="ts">
/**
 * 换节收束的进度条：**摘要现在收到第几层了**。
 *
 * 收束是从叶往干逐级做的（叶 → 支 → 干），每一级都是一次 LLM 往返、十几秒起。
 * 没有这个条，用户看到的就只是「点了下一节之后卡住」——所以这里把层级画出来：
 * 已完成填实、当前那一格呼吸、还没到的留空。
 *
 * 只在收束阶段出现（生成阶段由正文流自己说话），所以它不是常驻区块。
 */

import { computed } from "vue";

import { phaseTarget, type ConvergePhase } from "../lib/phase";

const props = defineProps<{
  /** 当前收束到的那一层。 */
  phase: ConvergePhase;
}>();

/** 每一格的状态：已完成 / 当前 / 还没到。 */
const cells = computed(() =>
  Array.from({ length: props.phase.total }, (_, index) => {
    if (index < props.phase.level - 1) return "done";
    return index === props.phase.level - 1 ? "now" : "todo";
  }),
);
</script>

<template>
  <section class="cvg">
    <header class="cvg__head">
      <span class="cvg__title">收束摘要</span>
      <span class="cvg__from">叶 → 干</span>
      <span class="cvg__count">第 {{ phase.level }}/{{ phase.total }} 层</span>
    </header>

    <div
      class="cvg__cells"
      role="progressbar"
      :aria-valuenow="phase.level"
      :aria-valuemin="1"
      :aria-valuemax="phase.total"
    >
      <i
        v-for="(cell, index) in cells"
        :key="index"
        class="cvg__cell"
        :class="`cvg__cell--${cell}`"
      />
    </div>

    <p class="cvg__what">正在提炼：{{ phaseTarget(phase) }}</p>
  </section>
</template>

<style scoped>
.cvg {
  background: var(--bg-soft);
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  margin: 0 var(--sp-2) var(--sp-2);
  padding: var(--sp-2);
}

.cvg__head {
  align-items: baseline;
  display: flex;
  gap: var(--sp-2);
}
.cvg__title {
  color: var(--fg);
  font-size: var(--fs-sm);
  font-weight: 600;
}
.cvg__from {
  color: var(--fg-faint);
  font-size: var(--fs-xs);
}
.cvg__count {
  color: var(--accent);
  font-size: var(--fs-xs);
  margin-left: auto;
}

.cvg__cells {
  display: flex;
  gap: var(--sp-1);
}
.cvg__cell {
  border-radius: var(--radius-xs);
  height: 4px;
  /* 等宽：层数变化时格子不跳 */
  flex: 1;
}
.cvg__cell--todo {
  background: var(--bg-hover);
}
.cvg__cell--done {
  background: color-mix(in srgb, var(--accent) 55%, transparent);
}
.cvg__cell--now {
  animation: cvg-pulse 1.1s ease-in-out infinite;
  background: var(--accent);
}
@keyframes cvg-pulse {
  0%,
  100% {
    opacity: 0.35;
  }
  50% {
    opacity: 1;
  }
}

.cvg__what {
  color: var(--fg-dim);
  font-size: var(--fs-xs);
  margin: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>
