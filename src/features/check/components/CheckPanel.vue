<script setup lang="ts">
/**
 * 费曼检查（中栏，主视图，线③）。
 *
 * 「你来讲，它挑缺的」：选一个概念 → 用自己的话讲回来 → agent 对着 DAG 的组成部件与
 * 直接前置逐条比对。**缺的每一块会落成待补项**（右栏「待补」里能看到、能勾掉），
 * 有缺有错会记一条行为信号——闭环的落点都在库里，不在这个面板里。
 *
 * 面板只做两件事：收集复述（概念选择 + 输入框）、把判定摊开给用户看。
 * 状态与调用在 `useFeynmanCheck`，这里不碰 IPC。
 */

import { NButton, NEmpty, NSelect, NTag, NText } from "naive-ui";
import { computed, ref, watch } from "vue";

import type { CheckReport, NodeRow } from "../../../shared/types";

const props = defineProps<{
  nodes: NodeRow[];
  /** 左栏选中的节点（带过来当默认要检查的概念）。 */
  initialNode: string | null;
  running: boolean;
  report: CheckReport | null;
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

// 左栏点了哪个概念，就默认检查它（用户仍可在下拉里换）
watch(
  () => props.initialNode,
  (id) => {
    if (id) node.value = id;
  },
  { immediate: true },
);

/** 判定 → 标签类型。 */
const VERDICT_TYPE: Record<string, "success" | "warning" | "error" | "default"> = {
  讲清了: "success",
  差一点: "warning",
  没讲清: "error",
  未提交: "default",
};
const verdictType = computed(
  () => VERDICT_TYPE[props.report?.verdict ?? ""] ?? ("default" as const),
);

function submit(): void {
  const text = draft.value.trim();
  if (!text || props.running || !node.value) return;
  emit("check", node.value, text);
}
</script>

<template>
  <div class="check">
    <div class="check__bar">
      <NText strong>费曼检查</NText>
      <NText depth="3" class="check__tip">
        你来讲，agent 对着图挑缺的；缺的每一块会落成右栏的「待补」项，讲清了会把概念推到「已检查」。
      </NText>
    </div>

    <div class="check__pick">
      <NSelect
        v-model:value="node"
        :options="options"
        filterable
        size="small"
        placeholder="选一个概念（也可以先在左栏点它）"
        style="max-width: 24rem"
      />
      <NText depth="3" class="check__hint">别翻资料：用自己的话讲给一个完全不懂的人。</NText>
    </div>

    <div class="check__body">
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

      <div class="check__result">
        <NEmpty
          v-if="!report"
          description="还没有检查过。选一个概念，用自己的话讲一遍。"
          style="margin-top: 3rem"
        />

        <template v-else>
          <div class="check__verdict">
            <NTag :type="verdictType" :bordered="false" size="small">{{ report.verdict }}</NTag>
            <NText depth="3" class="check__counts">
              讲到 {{ report.covered.length }} / 缺 {{ report.missing.length }} / 错
              {{ report.wrong.length }}
            </NText>
          </div>

          <p v-if="report.error" class="check__error">{{ report.error }}</p>

          <section v-if="report.covered.length" class="check__sec">
            <h4>你讲到了</h4>
            <div class="check__tags">
              <NTag v-for="c in report.covered" :key="c" size="tiny" :bordered="false">
                {{ c }}
              </NTag>
            </div>
          </section>

          <section v-if="report.missing.length" class="check__sec">
            <h4>缺的（已落成待补）</h4>
            <ul class="check__list">
              <li v-for="m in report.missing" :key="m.node">
                <b>{{ m.node }}</b> — {{ m.why }}
              </li>
            </ul>
          </section>

          <section v-if="report.wrong.length" class="check__sec">
            <h4>讲错的</h4>
            <ul class="check__list">
              <li v-for="(w, i) in report.wrong" :key="i">
                <b>{{ w.point }}</b><br />改：{{ w.fix }}
              </li>
            </ul>
          </section>

          <section v-if="report.advice" class="check__sec">
            <h4>下一步</h4>
            <p class="check__advice">{{ report.advice }}</p>
          </section>

          <section v-if="report.reply.trim()" class="check__sec">
            <h4>检查者的话</h4>
            <div class="check__reply">{{ report.reply }}</div>
          </section>

          <footer class="check__foot">
            新待补 {{ report.pending_created }}（重复跳过 {{ report.pending_duplicate }}）· 行为信号
            {{ report.signals }} · 生命周期推进 {{ report.advanced ? "是" : "否" }} · 事实源
            {{ report.log_path }} 第 {{ report.log_seq }} 行
          </footer>
        </template>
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
.check__bar {
  align-items: center;
  border-bottom: 1px solid var(--line);
  display: flex;
  flex-wrap: wrap;
  gap: 0.4rem;
  padding: 0.45rem 0.8rem;
}
.check__tip,
.check__hint {
  font-size: 11px;
}
.check__pick {
  align-items: center;
  display: flex;
  flex-wrap: wrap;
  gap: 0.6rem;
  padding: 0.5rem 0.8rem 0;
}
.check__body {
  display: flex;
  flex: 1;
  gap: 0.8rem;
  min-height: 0;
  padding: 0.6rem 0.8rem 0.8rem;
}
.check__input,
.check__result {
  display: flex;
  flex-direction: column;
  min-height: 0;
}
.check__input {
  flex: 1 1 45%;
  min-width: 0;
}
.check__actions {
  display: flex;
  justify-content: flex-end;
  margin-top: 0.5rem;
}
/* 结果独立滚动：判定可能很长，不该把输入框顶出去 */
.check__result {
  border-left: 1px solid var(--line);
  flex: 1 1 55%;
  min-width: 0;
  overflow-y: auto;
  padding-left: 0.8rem;
}
.check__verdict {
  align-items: center;
  display: flex;
  gap: 0.5rem;
}
.check__counts {
  font-size: 12px;
}
.check__error {
  color: var(--warning);
  font-size: 12px;
  white-space: pre-wrap;
}
.check__sec {
  margin-top: 0.6rem;
}
.check__sec h4 {
  font-size: 12px;
  margin: 0 0 0.25rem;
  opacity: 0.75;
}
.check__tags {
  display: flex;
  flex-wrap: wrap;
  gap: 0.25rem;
}
.check__list {
  font-size: 13px;
  line-height: 1.5;
  margin: 0;
  padding-left: 1.1rem;
}
.check__list li + li {
  margin-top: 0.3rem;
}
.check__advice,
.check__reply {
  font-size: 13px;
  line-height: 1.55;
  margin: 0;
  white-space: pre-wrap;
}
.check__reply {
  border-left: 2px solid var(--line);
  padding-left: 0.6rem;
}
.check__foot {
  border-top: 1px solid var(--line);
  font-size: 11px;
  margin-top: 0.8rem;
  opacity: 0.7;
  padding-top: 0.4rem;
  word-break: break-all;
}
</style>
