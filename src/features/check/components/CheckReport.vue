<script setup lang="ts">
/**
 * 费曼检查的判定结果：判定标签 + 讲到 / 缺的 / 讲错的 / 下一步 / 检查者的话。
 *
 * 从 `CheckPanel` 拆出来：面板负责「收集复述 + 分栏」，这里只负责把后端报告摊开。
 * 纯展示，不碰 IPC，也不改库（缺的落成待补等副作用在后端完成）。
 */

import { NTag, NText } from "naive-ui";
import { computed } from "vue";

import type { CheckReport } from "../../../shared/types";

const props = defineProps<{ report: CheckReport }>();

/** 判定 → 标签类型。 */
const VERDICT_TYPE: Record<string, "success" | "warning" | "error" | "default"> = {
  讲清了: "success",
  差一点: "warning",
  没讲清: "error",
  未提交: "default",
};

const verdictType = computed(
  () => VERDICT_TYPE[props.report.verdict] ?? ("default" as const),
);
</script>

<template>
  <div class="report">
    <div class="report__verdict">
      <NTag :type="verdictType" :bordered="false" size="small">{{ report.verdict }}</NTag>
      <NText depth="3" class="report__counts">
        讲到 {{ report.covered.length }} / 缺 {{ report.missing.length }} / 错
        {{ report.wrong.length }}
      </NText>
    </div>

    <p v-if="report.error" class="report__error">{{ report.error }}</p>

    <section v-if="report.covered.length" class="report__sec">
      <h4>你讲到了</h4>
      <div class="report__tags">
        <NTag v-for="c in report.covered" :key="c" size="tiny" :bordered="false">
          {{ c }}
        </NTag>
      </div>
    </section>

    <section v-if="report.missing.length" class="report__sec">
      <h4>缺的（已落成待补）</h4>
      <ul class="report__list">
        <li v-for="m in report.missing" :key="m.node">
          <b>{{ m.node }}</b> — {{ m.why }}
        </li>
      </ul>
    </section>

    <section v-if="report.wrong.length" class="report__sec">
      <h4>讲错的</h4>
      <ul class="report__list">
        <li v-for="(w, i) in report.wrong" :key="i">
          <b>{{ w.point }}</b><br />改：{{ w.fix }}
        </li>
      </ul>
    </section>

    <section v-if="report.advice" class="report__sec">
      <h4>下一步</h4>
      <p class="report__advice">{{ report.advice }}</p>
    </section>

    <section v-if="report.reply.trim()" class="report__sec">
      <h4>检查者的话</h4>
      <div class="report__reply">{{ report.reply }}</div>
    </section>

    <footer class="report__foot">
      新待补 {{ report.pending_created }}（重复跳过 {{ report.pending_duplicate }}）· 行为信号
      {{ report.signals }} · 生命周期推进 {{ report.advanced ? "是" : "否" }} · 事实源
      {{ report.log_path }} 第 {{ report.log_seq }} 行
    </footer>
  </div>
</template>

<style scoped>
.report {
  display: flex;
  flex-direction: column;
}
.report__verdict {
  align-items: center;
  display: flex;
  gap: var(--sp-2);
}
.report__counts {
  font-size: var(--fs-sm);
}
.report__error {
  color: var(--error);
  font-size: var(--fs-sm);
  white-space: pre-wrap;
}
.report__sec {
  margin-top: var(--sp-3);
}
.report__sec h4 {
  font-size: var(--fs-sm);
  font-weight: 600;
  margin: 0 0 var(--sp-1);
  opacity: 0.75;
}
.report__tags {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-0);
}
.report__list {
  font-size: var(--fs-md);
  line-height: var(--lh-base);
  margin: 0;
  padding-left: 1.1rem;
}
.report__list li + li {
  margin-top: var(--sp-1);
}
.report__advice,
.report__reply {
  font-size: var(--fs-md);
  line-height: var(--lh-base);
  margin: 0;
  white-space: pre-wrap;
}
.report__reply {
  border-left: 2px solid var(--line);
  padding-left: var(--sp-2);
}
.report__foot {
  border-top: 1px solid var(--line);
  font-size: var(--fs-xs);
  margin-top: var(--sp-3);
  opacity: 0.7;
  padding-top: var(--sp-1);
  word-break: break-all;
}
</style>
