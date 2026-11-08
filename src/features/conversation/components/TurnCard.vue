<script setup lang="ts">
/**
 * 会话画布上的一个**轮**节点（ADR-0008）：一张卡 = 一轮对话的内容。
 *
 * 卡片承载的就是这一轮本身——用户那句 + 模型回复——不是摘要，也不是单方摘录。
 * 轮号不显示（决策 5），所以卡上不放「第 N 轮」这类字样；结束状态只在
 * **没正常完成**时出现（正常完成的轮不需要一个标签来证明自己完成了）。
 *
 * 画布上只有这一种卡（分支不落卡片）：一张卡 = 一轮对话。
 */

import { Handle, Position } from "@vue-flow/core";
import { NButton, NTag } from "naive-ui";
import { computed } from "vue";

import { TRUNK_ID } from "../lib/branch";
import type { TurnCardData } from "../lib/turn-card-data";

const props = defineProps<{ id: string; data: TurnCardData }>();

/**
 * 「分支」：**点了就开**（不问名字）——直接切到新支线，问题就在那边的输入框里说。
 */
const emit = defineEmits<{
  branch: [parent: string | null, forkSeq: number];
  retry: [];
}>();

function openBranch(): void {
  if (props.data.seqEnd === null) return;
  const parent = props.data.branch === TRUNK_ID ? null : props.data.branch;
  emit("branch", parent, props.data.seqEnd);
}

/** 「重试本节」：原地续跑失败的那一轮（后端摘掉尾部 turn/end，同一张卡补完）。 */
function retrySection(): void {
  emit("retry");
}

/** 结束原因 → 一个能认出来的中文标签（`completed` 不显示）。 */
const endTag = computed<string | null>(() => {
  // 生成中还没有结束原因——不能按「没有 turn/end」判成「没跑完」；占位卡同理
  if (props.data.generating || props.data.ghost) return null;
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

/**
 * 「2 分 0 秒 · 7 步 · 24 次工具」——中间几步的一行入口（主干轮与支线轮都给）。
 *
 * 卡片上只放这一行，明细在右侧正文流里折着（见 `lib/branch.ts::stepBlock`）；
 * 没有可折的步（纯文字轮）就不显示——没有明细可点，这一行只会占地方。
 */
const stepsHint = computed<string | null>(() => {
  if (props.data.generating || props.data.steps === 0) return null;
  const parts: string[] = [];
  if (props.data.duration) parts.push(props.data.duration);
  parts.push(`${props.data.steps} 步`);
  if (props.data.tools > 0) parts.push(`${props.data.tools} 次工具`);
  return parts.join(" · ");
});
</script>

<template>
  <div
    class="tcard acts-host"
    :class="{
      'tcard--active': data.active,
      'tcard--path': data.onPath,
      'tcard--bad': endTag !== null,
      'tcard--trunk': data.trunk,
      'tcard--generating': data.generating,
      'tcard--ghost': data.ghost,
    }"
  >
    <Handle id="in" type="target" :position="Position.Top" class="tcard__port" />

    <p v-if="data.user" class="tcard__user">{{ data.user }}</p>
    <p class="tcard__reply" :class="{ 'tcard__reply--none': !data.reply }">
      {{ data.reply ?? "（没有正文）" }}
    </p>

    <div v-if="endTag || data.retryable" class="tcard__foot">
      <NTag v-if="endTag" size="tiny" type="warning" :bordered="false" :title="title">{{ endTag }}</NTag>
      <span v-if="data.endDetail" class="tcard__detail">{{ data.endDetail }}</span>
      <!-- 生成失败：唯一一张「最近的主线失败卡」给重试入口（不重收束、不推进节点） -->
      <NButton
        v-if="data.retryable"
        size="tiny"
        type="warning"
        :bordered="false"
        class="tcard__retry"
        title="只重跑这一节的开讲轮：不重收束、不推进节点，沿用已经查到的资料"
        @click.stop="retrySection"
      >
        重试本节
      </NButton>
    </div>

    <!-- 中间几步：一行入口（明细在右侧折着，选中这一轮就能看） -->
    <div v-if="stepsHint" class="tcard__foot">
      <span class="tcard__steps">{{ stepsHint }}</span>
    </div>

    <!-- 生成中：一个会呼吸的点 + 一句状态（这一格马上有内容，不是空白） -->
    <div v-if="data.generating" class="tcard__foot">
      <span class="tcard__live">
        <i class="tcard__dot" />{{ data.status ?? "正在生成" }}
      </span>
    </div>

    <!-- 主干轮的「分支」：点了就开一条支线、直接切过去问（`.stop` 防抢焦点）。
         最近一条主干轮失败期间整列都收起：失败轮后面追加支线事件会让它无法原地重试。 -->
    <div
      v-if="data.branch === 'trunk' && data.seqEnd !== null && !data.active && data.branchable"
      class="tcard__acts"
    >
      <NButton size="tiny" quaternary title="以这一轮为基开一条支线，去那边提问" @click.stop="openBranch">
        分支
      </NButton>
    </div>

    <!-- 链：往下接下一轮；叉：往右（或往左）分出一条支线 -->
    <Handle id="chain" type="source" :position="Position.Bottom" class="tcard__port" />
    <Handle id="fork" type="source" :position="Position.Right" class="tcard__port" />
    <Handle id="fork-l" type="source" :position="Position.Left" class="tcard__port" />
  </div>
</template>

<style>
/* 悬停「宿主」才露出动作区（与 NodeActions 同一约定：非 scoped + 直接子代）。 */
.acts-host:hover > .tcard__acts,
.tcard__acts:focus-within {
  visibility: visible;
}
</style>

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
/* 主线的轮：底色抬一档 + 左沿加粗——主干靠样式区分，不写字 */
.tcard--trunk {
  background: var(--bg-raised);
  border-left-width: 4px;
}
/* 生成中：虚线（还不是一张真卡片），底色退回一档免得抢眼 */
.tcard--generating {
  background: var(--bg-soft);
  border-style: dashed;
}
/* 空会话的占位：虚线 + 透明底 + 压淡（这里还没有东西，但会长出来） */
.tcard--ghost {
  background: transparent;
  border-style: dashed;
  justify-content: center;
  opacity: 0.75;
}
.tcard--ghost .tcard__user {
  color: var(--fg-dim);
  font-weight: 500;
}

/* 生成中的呼吸点：唯一的动效，用来回答「它到底有没有在动」 */
.tcard__live {
  align-items: center;
  color: var(--accent);
  display: inline-flex;
  font-size: var(--fs-xs);
  gap: 0.35em;
}
.tcard__dot {
  animation: tcard-pulse 1.1s ease-in-out infinite;
  background: var(--accent);
  border-radius: 50%;
  height: 0.45em;
  width: 0.45em;
}
@keyframes tcard-pulse {
  0%,
  100% {
    opacity: 0.2;
  }
  50% {
    opacity: 1;
  }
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
/* 重试入口：靠右且不参与压缩（详情再长也别把它挤没） */
.tcard__retry {
  flex-shrink: 0;
  margin-left: auto;
}
/* 中间几步的入口：一行小字，贴着卡片底（不抢正文的两行） */
.tcard__steps {
  color: var(--fg-faint);
  font-size: var(--fs-xs);
  line-height: 1;
}
.tcard__detail {
  color: var(--fg-dim);
  font-size: var(--fs-xs);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* 悬停才显形的动作区（非 scoped 的宿主规则在下方）：
   绝对定位贴右上，不占卡片流（轮卡本来只有 96px 高）。 */
.tcard__acts {
  align-items: center;
  background: var(--bg-soft);
  border-radius: var(--radius-sm);
  display: inline-flex;
  gap: var(--sp-1);
  padding: 0 0.15rem;
  position: absolute;
  right: var(--sp-1);
  top: var(--sp-1);
  visibility: hidden;
}

.tcard__port {
  opacity: 0;
}
</style>
