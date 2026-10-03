<script setup lang="ts">
/**
 * 会话树卡片（画布上的一个分支）——对应 Obsidian 白板卡片 / XMind 节点。
 *
 * 卡片只显示「这条支线是什么、什么状态、在哪分岔」；开/折叠的动作仍在侧栏，
 * 因为折叠要写一句话摘要，那是个表单，塞进卡片里会把画布变成对话框。
 */

import { Handle, Position } from "@vue-flow/core";
import { NTag } from "naive-ui";

/** 画布卡片数据（由 `BranchCanvas` 组装）。 */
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
    }"
  >
    <Handle type="target" :position="Position.Left" class="bcard__port" />
    <span class="bcard__title">{{ data.title }}</span>
    <div class="bcard__foot">
      <NTag v-if="data.trunk" size="tiny" :bordered="false">根</NTag>
      <NTag v-else size="tiny" :bordered="false" :type="data.live ? 'success' : 'default'">
        {{ data.live ? (data.closed ? "已折叠·又续上" : "进行中") : "已折叠" }}
      </NTag>
      <span v-if="!data.trunk" class="bcard__seq" :title="`分岔点：会话日志第 ${data.forkSeq} 条`">
        {{ data.live ? "可折叠回收摘要" : "摘要已回流" }}
      </span>
    </div>
    <Handle type="source" :position="Position.Right" class="bcard__port" />
  </div>
</template>

<style scoped>
.bcard {
  background: var(--bg-soft);
  border: 1px solid var(--line);
  border-left: 3px solid var(--accent);
  border-radius: 6px;
  box-shadow: 0 1px 2px rgb(0 0 0 / 8%);
  box-sizing: border-box;
  cursor: pointer;
  display: flex;
  flex-direction: column;
  gap: 0.2rem;
  height: 56px;
  justify-content: center;
  padding: 0.3rem 0.5rem;
  width: 200px;
}
.bcard--trunk {
  border-left-color: var(--info);
}
.bcard--closed {
  border-left-color: var(--fg-dim);
  opacity: 0.85;
}
.bcard--active {
  box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 55%, transparent);
}
.bcard__title {
  font-size: 0.86rem;
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.bcard__foot {
  align-items: center;
  color: var(--fg-dim);
  display: flex;
  font-size: 0.7rem;
  gap: 0.3rem;
}
.bcard__seq {
  font-family: var(--mono);
}
.bcard__port {
  background: var(--line);
  height: 6px;
  width: 6px;
}
</style>
