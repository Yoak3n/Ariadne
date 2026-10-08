<script setup lang="ts">
/**
 * 会话画布上的一个**轮**节点（ADR-0008）：一张卡 = 一轮对话的内容。
 *
 * 卡片承载的就是这一轮本身——用户那句 + 模型回复——不是摘要，也不是单方摘录。
 * 轮号不显示（决策 5），所以卡上不放「第 N 轮」这类字样；结束状态只在
 * **没正常完成**时出现（正常完成的轮不需要一个标签来证明自己完成了）。
 *
 * 视觉上刻意比分支卡轻：分支是结构，轮是内容，两者不该看起来一样重。
 */

import { Handle, Position } from "@vue-flow/core";
import { NTag } from "naive-ui";
import { computed } from "vue";

/** 画布轮卡片数据（由 `ConversationCanvas` 组装，预览文本已截断）。 */
export interface TurnCardData {
  /** 用户那句（预览）。 */
  user: string | null;
  /** 模型回复（预览）。 */
  reply: string | null;
  /** 结束原因；没有 `turn/end` 时为 null（中断 / 崩溃）。 */
  end: string | null;
  /** 结束细节（中断原因 / 错误文本）。 */
  endDetail: string | null;
  /** 本轮有用户消息（没有的话说明这一轮是工具或系统触发的）。 */
  hasUser: boolean;
  /** 当前选中。 */
  active: boolean;
  /** 在「根 → 当前」这条路径上（高亮用）。 */
  onPath: boolean;
}

const props = defineProps<{ id: string; data: TurnCardData }>();

/** 结束原因 → 一个能认出来的中文标签（`completed` 不显示）。 */
const endTag = computed<string | null>(() => {
  switch (props.data.end) {
    case "completed":
      return null;
    case null:
      return "没跑完";
    case "aborted":
      return "被中断";
    case "error":
      return "出错";
    case "max-tokens":
      return "触顶";
    case "blocked":
      return "被阻塞";
    case "disposed":
      return "已卸载";
    default:
      return props.data.end;
  }
});

const title = computed(() =>
  props.data.endDetail ? `${endTag.value}：${props.data.endDetail}` : (endTag.value ?? ""),
);
</script>

<template>
  <div
    class="tcard"
    :class="{
      'tcard--active': data.active,
      'tcard--path': data.onPath,
      'tcard--bad': endTag !== null,
    }"
  >
    <Handle type="target" :position="Position.Left" class="tcard__port" />

    <p class="tcard__user" :class="{ 'tcard__user--none': !data.hasUser }">
      {{ data.user ?? "（这一轮没有你的话）" }}
    </p>
    <p class="tcard__reply" :class="{ 'tcard__reply--none': !data.reply }">
      {{ data.reply ?? "（没有正文）" }}
    </p>

    <div v-if="endTag" class="tcard__foot">
      <NTag size="tiny" type="warning" :bordered="false" :title="title">{{ endTag }}</NTag>
      <span v-if="data.endDetail" class="tcard__detail">{{ data.endDetail }}</span>
    </div>

    <Handle type="source" :position="Position.Right" class="tcard__port" />
  </div>
</template>

<style scoped>
.tcard {
  background: var(--bg);
  border: 1px solid var(--line);
  border-left: 3px solid var(--line);
  border-radius: var(--radius-md);
  box-sizing: border-box;
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  height: 100%;
  padding: var(--sp-2);
  width: 100%;
}
/* 在「根 → 当前」这条路径上：给一点存在感，但别抢选中态 */
.tcard--path {
  border-left-color: var(--accent);
}
.tcard--active {
  border-color: var(--accent);
  border-left-color: var(--accent);
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 30%, transparent);
}
.tcard--bad {
  border-left-color: var(--warning);
}

.tcard__user {
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  color: var(--fg);
  display: -webkit-box;
  font-size: var(--fs-sm);
  font-weight: 600;
  line-height: var(--lh-tight);
  margin: 0;
  overflow: hidden;
}
.tcard__user--none {
  color: var(--fg-faint);
  font-style: italic;
  font-weight: 400;
}

.tcard__reply {
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  color: var(--fg-dim);
  display: -webkit-box;
  font-size: var(--fs-xs);
  line-height: var(--lh-tight);
  margin: 0;
  overflow: hidden;
}
.tcard__reply--none {
  color: var(--fg-faint);
  font-style: italic;
}

.tcard__foot {
  align-items: center;
  display: flex;
  gap: var(--sp-1);
  margin-top: auto;
  min-width: 0;
}
.tcard__detail {
  color: var(--fg-dim);
  font-size: var(--fs-xs);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.tcard__port {
  opacity: 0;
}
</style>
