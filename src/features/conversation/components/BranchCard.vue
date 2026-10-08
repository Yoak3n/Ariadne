<script setup lang="ts">
/**
 * 会话画布上的一个分支节点。
 *
 * 卡片带着**这条分支自己的**轮数与最近一句（来自后端投影，不是前端内存），
 * 扫一眼画布就能看出哪条支线谈得多、最近聊到哪。
 *
 * 轮号与轮次区间**不显示**（ADR-0008 决策 5）：轮号是内部键与排序依据；
 * 轮的内容现在由轮卡片自己承载，不再挤在分支卡上。
 */

import { Handle, Position } from "@vue-flow/core";
import { NTag } from "naive-ui";

/** 画布卡片数据（由 `ConversationCanvas` 组装）。 */
export interface BranchCardData {
  title: string;
  /** 主干（无 forkSeq 可讲）。 */
  trunk: boolean;
  /** 折叠过（摘要已回流主干）。`live` 为真时它只是"折过又续上了"。 */
  closed: boolean;
  /** 还活着（没折叠过，或折叠后又续上）。 */
  live: boolean;
  /** 当前说话所在的支线。 */
  active: boolean;
  forkSeq: number;
  /** 这条分支**自己的**轮数（不含子分支）。 */
  turns: number;
  /** 最近一轮用户那句（卡片上扫读）。 */
  preview: string | null;
  /** 在「根 → 当前」这条路径上（高亮用）。 */
  onPath: boolean;
  /**
   * 占位卡片（「支线会长在这里」）。
   *
   * 不是真分支：不参与业务，点它也不切分支（`onNodeClick` 有守卫）。
   * 用同一套卡片渲染，是为了让它看起来就是"将来那张卡的位置"。
   */
  ghost?: boolean;
}

defineProps<{ id: string; data: BranchCardData }>();
</script>

<template>
  <div
    class="bcard"
    :class="{
      'bcard--trunk': data.trunk,
      'bcard--closed': data.closed && !data.live,
      'bcard--active': data.active,
      'bcard--path': data.onPath && !data.active,
      'bcard--ghost': data.ghost,
    }"
  >
    <Handle type="target" :position="Position.Left" class="bcard__port" />

    <div class="bcard__head">
      <span class="bcard__title">{{ data.title }}</span>
      <NTag v-if="data.active && !data.ghost" size="tiny" type="primary" :bordered="false">
        在这说
      </NTag>
    </div>

    <p v-if="data.preview" class="bcard__preview">{{ data.preview }}</p>
    <p v-else class="bcard__preview bcard__preview--empty">
      {{ data.trunk ? "还没开始聊" : "这条支线还没说过话" }}
    </p>

    <div v-if="!data.ghost" class="bcard__foot">
      <NTag v-if="data.trunk" size="tiny" :bordered="false">根</NTag>
      <NTag v-else size="tiny" :bordered="false" :type="data.live ? 'success' : 'default'">
        {{ data.live ? (data.closed ? "折叠过·又续上" : "进行中") : "已折叠" }}
      </NTag>
      <span class="bcard__meta">{{ data.turns }} 轮</span>
    </div>

    <Handle type="source" :position="Position.Right" class="bcard__port" />
  </div>
</template>

<style scoped>
.bcard {
  background: var(--bg-soft);
  border: 1px solid var(--line);
  border-left: 3px solid var(--line);
  border-radius: var(--radius-md);
  box-shadow: var(--shadow-1);
  box-sizing: border-box;
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  height: 100%;
  padding: var(--sp-2);
  width: 100%;
}
/* 在「根 → 当前」这条路径上：给一点存在感，但别抢选中态 */
.bcard--path {
  border-left-color: var(--accent);
}
.bcard--trunk {
  background: var(--bg-raised);
}
/* 当前说话的分支：描边 + 颜色 + 一点抬起 */
.bcard--active {
  border-color: var(--accent);
  border-left-color: var(--accent);
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 30%, transparent), var(--shadow-1);
}
.bcard--closed {
  opacity: 0.72;
}
/* 占位：虚线 + 压淡。要一眼看出"这里还没有东西，但会长出来" */
.bcard--ghost {
  background: transparent;
  border-style: dashed;
  box-shadow: none;
  justify-content: center;
  opacity: 0.75;
}
.bcard--ghost .bcard__title {
  color: var(--fg-dim);
  font-weight: 500;
}

.bcard__head {
  align-items: center;
  display: flex;
  gap: var(--sp-1);
}
.bcard__title {
  flex: 1;
  font-size: var(--fs-md);
  font-weight: 600;
  line-height: var(--lh-tight);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.bcard__preview {
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  color: var(--fg-dim);
  display: -webkit-box;
  font-size: var(--fs-sm);
  line-height: var(--lh-tight);
  margin: 0;
  overflow: hidden;
}
.bcard__preview--empty {
  color: var(--fg-faint);
  font-style: italic;
}

.bcard__foot {
  align-items: center;
  display: flex;
  gap: var(--sp-1);
  margin-top: auto;
}
.bcard__meta {
  color: var(--fg-dim);
  font-size: var(--fs-xs);
}

.bcard__port {
  opacity: 0;
}
</style>
