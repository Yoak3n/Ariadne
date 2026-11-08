<script setup lang="ts">
/**
 * 费曼检查（中栏，主视图，线③）。
 *
 * 「你来讲，它挑缺的」：选一个概念 → 用自己的话讲回来 → agent 对着 DAG 的组成部件与
 * 直接前置逐条比对。**缺的每一块会落成待补项**（右栏「待补」里能看到、能勾掉），
 * 有缺有错会记一条行为信号——闭环的落点都在库里，不在这个面板里。
 *
 * 面板只做三件事：收集复述（概念选择 + 输入框）、分栏、把判定交给 `CheckReport`。
 * 状态与调用在 `useFeynmanCheck`，这里不碰 IPC。
 *
 * 分栏可拖、且比例会记住（与会话视图共用 `shared/composables/useSplitDrag`）；
 * 窄窗口自动改成上下堆叠——并排的两栏在 960px 窗口里连一句完整的话都放不下。
 */

import { NButton, NEmpty, NSelect, NText } from "naive-ui";
import { computed, ref } from "vue";

import CheckReport from "./CheckReport.vue";
import { useSplitDrag } from "../../../shared/composables/useSplitDrag";
import { loadRatio, saveRatio } from "../../../shared/lib/split";
import type { CheckReport as CheckReportData, NodeRow } from "../../../shared/types";

const props = defineProps<{
  nodes: NodeRow[];
  running: boolean;
  report: CheckReportData | null;
}>();
const emit = defineEmits<{ check: [node: string, explanation: string] }>();

const node = ref("");
const draft = ref("");

/** 概念选项：按深度缩进，一眼看出它在树的哪一层。 */
const options = computed(() =>
  props.nodes.map((n) => ({
    value: n.id,
    label: `${"· ".repeat(Math.max(0, n.depth - 1))}${n.label}`,
  })),
);

// 左（复述）: 右（判定）的可拖比例，缺省 45:55。
const SPLIT_KEY = "ariadne.check.split";
const SPLIT_MIN = 0.3;
const SPLIT_MAX = 0.75;
const SPLIT_DEFAULT = 0.45;

const { ratio, dragging, startDrag } = useSplitDrag({
  initial: loadRatio(SPLIT_KEY, SPLIT_DEFAULT, SPLIT_MIN, SPLIT_MAX),
  min: SPLIT_MIN,
  max: SPLIT_MAX,
  onCommit: (value) => saveRatio(SPLIT_KEY, value, SPLIT_MIN, SPLIT_MAX),
});

/** 用 CSS 变量传进样式，媒体查询才能在窄窗里整段改回堆叠。 */
const bodyStyle = computed<Record<string, string>>(() => ({
  "--check-split": `${ratio.value * 100}%`,
}));

function submit(): void {
  const text = draft.value.trim();
  if (!text || props.running || !node.value) return;
  emit("check", node.value, text);
}
</script>

<template>
  <div class="check" :class="{ 'check--dragging': dragging }">
    <div class="check__bar">
      <NText strong>讲回来</NText>
      <NText depth="3" class="check__tip">
        用自己的话讲一遍，agent 对着图挑缺的（费曼检查）。缺的每一块会落成右栏的「待补」项，
        讲清了会把概念推到「已检查」。
      </NText>
    </div>

    <div class="check__pick">
      <NSelect
        v-model:value="node"
        :options="options"
        filterable
        size="small"
        placeholder="选一个概念"
        class="check__select"
      />
      <NText depth="3" class="check__hint">别翻资料：用自己的话讲给一个完全不懂的人。</NText>
    </div>

    <div class="check__body" :style="bodyStyle">
      <div class="check__input">
        <NInput
          v-model:value="draft"
          type="textarea"
          :autosize="{ minRows: 8, maxRows: 20 }"
          :disabled="running"
          placeholder="比如：函数就是一段可以反复调用的代码块，参数是它的输入，返回值是它的输出……"
        />
        <div class="check__actions">
          <NButton
            type="primary"
            :loading="running"
            :disabled="running || !draft.trim() || !node"
            @click="submit"
          >
            {{ running ? "在比对…" : "讲完了，检查" }}
          </NButton>
        </div>
      </div>

      <div
        class="check__split"
        role="separator"
        aria-orientation="vertical"
        title="拖动调整宽度"
        @pointerdown="startDrag"
      />

      <div class="check__result">
        <NEmpty
          v-if="!report"
          class="check__empty"
          description="还没有检查过。选一个概念，用自己的话讲一遍。"
        />
        <CheckReport v-else :report="report" />
      </div>
    </div>
  </div>
</template>

<style scoped>
.check {
  display: flex;
  flex: 1;
  flex-direction: column;
  min-height: 0;
}
.check--dragging {
  cursor: col-resize;
  user-select: none;
}

.check__bar {
  align-items: center;
  border-bottom: 1px solid var(--line);
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1);
  padding: var(--sp-2) var(--sp-3);
}
.check__tip,
.check__hint {
  font-size: var(--fs-xs);
}
.check__pick {
  align-items: center;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  padding: var(--sp-2) var(--sp-3) 0;
}
.check__select {
  max-width: 24rem;
  min-width: 14rem;
}

.check__body {
  --check-split: 45%; /* 内联样式会覆盖；这里兜底，变量始终有值 */
  display: flex;
  flex: 1;
  gap: var(--sp-3);
  min-height: 0;
  padding: var(--sp-2) var(--sp-3) var(--sp-3);
}
.check__input {
  display: flex;
  flex: 0 0 var(--check-split);
  flex-direction: column;
  min-height: 0;
  min-width: 0;
}
.check__actions {
  display: flex;
  justify-content: flex-end;
  margin-top: var(--sp-2);
}

/* 分隔条与视图一致：5px，悬停变主色 */
.check__split {
  background: var(--line);
  cursor: col-resize;
  flex: 0 0 5px;
}
.check__split:hover,
.check--dragging .check__split {
  background: var(--accent);
}

/* 结果独立滚动：判定可能很长，不该把输入框顶出去 */
.check__result {
  border-left: 1px solid var(--line);
  flex: 1;
  min-height: 0;
  min-width: 0;
  overflow-y: auto;
  padding-left: var(--sp-3);
}
.check__empty {
  margin-top: var(--sp-6);
}

/* 窄窗口：并排两栏都读不成句，改成上下堆叠 */
@media (max-width: 1100px) {
  .check__body {
    flex-direction: column;
  }
  .check__input {
    flex: 0 0 auto;
  }
  .check__split {
    display: none;
  }
  .check__result {
    border-left: none;
    border-top: 1px solid var(--line);
    padding-left: 0;
    padding-top: var(--sp-3);
  }
}
</style>
