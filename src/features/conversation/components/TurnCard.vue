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
import { NButton, NTag } from "naive-ui";
import { computed } from "vue";

import { TRUNK_ID } from "../lib/branch";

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
  /** 当前选中。 */
  active: boolean;
  /** 在「根 → 当前」这条路径上（高亮用）。 */
  onPath: boolean;
  /** 所属分支键（主干 = `trunk`）；「分支」以它为父。 */
  branch: string;
  /** 本轮最后一个事件的 seq；「分支」以它为分叉点（以这段对话为基）。 */
  seqEnd: number | null;
  /** 主线（主干）上的轮：卡片样式与支线的轮区分（主干不靠文字标注）。 */
  trunk: boolean;
  /**
   * 中间几步：步数与工具调用次数（支线轮才有；主线轮是 0）。
   *
   * 卡片只放一行入口——明细（思考 / 工具调用与结果）在右侧正文流里折着，
   * 选中这一轮就能看到。
   */
  steps: number;
  tools: number;
  /**
   * 生成中占位：这张卡还没落库，`reply` 是**正在到达的增量**（尾部一段）。
   *
   * 它占的就是真卡片将要出现的那一格，所以真卡片一到就原地换人（见
   * `useConversationCanvas.nextTurnSpot`）。
   */
  generating?: boolean;
  /** 生成中的状态行（收束到第几层 / 正在生成）；缺省即「正在生成」。 */
  status?: string;
}

const props = defineProps<{ id: string; data: TurnCardData }>();

/**
 * 「分支」：**点了就开**（不问名字）——直接切到新支线，问题就在那边的输入框里说；
 * 支线卡片的标题用它的第一句话（见 `lib/branch.ts::branchTitleOf`）。
 */
const emit = defineEmits<{ branch: [parent: string | null, forkSeq: number] }>();

function openBranch(): void {
  if (props.data.seqEnd === null) return;
  const parent = props.data.branch === TRUNK_ID ? null : props.data.branch;
  emit("branch", parent, props.data.seqEnd);
}

/** 结束原因 → 一个能认出来的中文标签（`completed` 不显示）。 */
const endTag = computed<string | null>(() => {
  // 生成中还没有结束原因——不能按「没有 turn/end」判成「没跑完」
  if (props.data.generating) return null;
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
 * 「N 步 · M 次工具」——支线轮的中间几步入口（主线轮不给：课程正文里不做这件事）。
 *
 * 卡片上只放这一行，明细在右侧正文流里折着（见 `lib/branch.ts::stepBlocks`）。
 */
const stepsHint = computed<string | null>(() => {
  if (props.data.trunk || props.data.generating || props.data.steps === 0) return null;
  const tools = props.data.tools > 0 ? ` · ${props.data.tools} 次工具` : "";
  return `${props.data.steps} 步${tools}`;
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
    }"
  >
    <Handle id="in" type="target" :position="Position.Top" class="tcard__port" />

    <p v-if="data.user" class="tcard__user">{{ data.user }}</p>
    <p class="tcard__reply" :class="{ 'tcard__reply--none': !data.reply }">
      {{ data.reply ?? "（没有正文）" }}
    </p>

    <div v-if="endTag" class="tcard__foot">
      <NTag size="tiny" type="warning" :bordered="false" :title="title">{{ endTag }}</NTag>
      <span v-if="data.endDetail" class="tcard__detail">{{ data.endDetail }}</span>
    </div>

    <!-- 支线轮的中间几步：一行入口（明细在右侧折着，选中这一轮就能看） -->
    <div v-if="stepsHint" class="tcard__foot">
      <span class="tcard__steps">{{ stepsHint }}</span>
    </div>

    <!-- 生成中：一个会呼吸的点 + 一句状态（这一格马上有内容，不是空白） -->
    <div v-if="data.generating" class="tcard__foot">
      <span class="tcard__live">
        <i class="tcard__dot" />{{ data.status ?? "正在生成" }}
      </span>
    </div>

    <!-- 主干轮的「分支」：点了就开一条支线、直接切过去问（`.stop` 防抢焦点） -->
    <div v-if="data.branch === 'trunk' && data.seqEnd !== null && !data.active" class="tcard__acts">
      <NButton size="tiny" quaternary title="以这一轮为基开一条支线，去那边提问" @click.stop="openBranch">
        分支
      </NButton>
    </div>

    <!-- 链：往下接下一轮；叉：往右分出一条支线 -->
    <Handle id="chain" type="source" :position="Position.Bottom" class="tcard__port" />
    <Handle id="fork" type="source" :position="Position.Right" class="tcard__port" />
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
