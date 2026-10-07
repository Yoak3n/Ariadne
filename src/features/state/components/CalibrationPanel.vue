<script setup lang="ts">
/**
 * 校准三参数的回填表单（**纯内容**，外壳由所在栏提供）。
 *
 * 三项独立可编辑：只把**改过的**项交上去，没答的项继续留作假设——所以每项都标出
 * 它当前是不是「待回填」。留空视同「这次不动它」（后端就是这么合并的，不会把值写空）。
 *
 * 回填后的复验口径：拿这三项重跑生成线，比对图谱深浅与路径长度——校准只决定
 * 深浅与先后次序，**不砍分支**。
 */

import { NButton, NInput, NTag, NText } from "naive-ui";
import { computed, reactive, watch } from "vue";

import type { CalibrationView } from "../../../shared/types";

const props = defineProps<{
  view: CalibrationView | null;
  saving: boolean;
}>();
const emit = defineEmits<{
  save: [values: { purpose?: string; level?: string; budget?: string }];
}>();

/** 字段名（与后端 `pending_fields` 的中文口径一致）。 */
const FIELDS: Array<{
  key: "purpose" | "level" | "budget";
  label: string;
  pending: string;
  hint: string;
}> = [
  { key: "purpose", label: "用途", pending: "用途", hint: "这次学来干什么" },
  { key: "level", label: "基础", pending: "基础", hint: "已有的底子" },
  { key: "budget", label: "预算", pending: "预算", hint: "能投入多少时间" },
];

const draft = reactive({ purpose: "", level: "", budget: "" });

// 视图换了（换领域 / 别人回填过）就以库里为准重填草稿
watch(
  () => props.view,
  (v) => {
    draft.purpose = v?.purpose ?? "";
    draft.level = v?.level ?? "";
    draft.budget = v?.budget ?? "";
  },
  { immediate: true },
);

/** 是否还是代填假设（没读过就是未知，按假设显示）。 */
function isPending(field: string): boolean {
  return props.view ? props.view.pending.includes(field) : true;
}

/** 有真正改动才让保存可点——没改就别写一次库。 */
const dirty = computed(() => {
  const v = props.view;
  if (!v) return false;
  return (
    draft.purpose.trim() !== v.purpose.trim() ||
    draft.level.trim() !== v.level.trim() ||
    draft.budget.trim() !== v.budget.trim()
  );
});

/** 只把改过的项交上去（值 trim 过；清空 = 不改，见文件头）。 */
function save(): void {
  const v = props.view;
  if (!v || !dirty.value) return;
  const diff = (next: string, old: string): string | undefined =>
    next.trim() === old.trim() ? undefined : next.trim();
  emit("save", {
    purpose: diff(draft.purpose, v.purpose),
    level: diff(draft.level, v.level),
    budget: diff(draft.budget, v.budget),
  });
}
</script>

<template>
  <div class="calib">
    <NText depth="3" class="calib__lead">
      校准只决定图的深浅与先后次序，不砍分支。回填后可以带上这三项重跑生成线复验。
    </NText>

    <div v-for="f in FIELDS" :key="f.key" class="calib__row">
      <span class="calib__label">
        {{ f.label }}
        <NTag v-if="isPending(f.pending)" size="tiny" :bordered="false" type="warning">待回填</NTag>
      </span>
      <NInput
        v-model:value="draft[f.key]"
        size="small"
        :placeholder="f.hint"
        :disabled="saving || !view"
      />
    </div>

    <div class="calib__foot">
      <NButton
        size="small"
        type="primary"
        :loading="saving"
        :disabled="saving || !dirty || !view"
        @click="save"
      >
        回填
      </NButton>
      <NText v-if="view && !view.pending.length" depth="3" class="calib__ok">
        三项都是真实值了
      </NText>
      <NText v-else depth="3" class="calib__ok">留空 = 这次不动它</NText>
    </div>
  </div>
</template>

<style scoped>
.calib__lead {
  display: block;
  font-size: 11px;
  line-height: 1.5;
  margin-bottom: 0.4rem;
}
.calib__row {
  align-items: center;
  display: grid;
  gap: 0.3rem 0.4rem;
  grid-template-columns: 4.2rem 1fr;
  margin-bottom: 0.3rem;
}
.calib__label {
  font-size: 12px;
  white-space: nowrap;
}
.calib__foot {
  align-items: center;
  display: flex;
  gap: 0.5rem;
  margin-top: 0.5rem;
}
.calib__ok {
  font-size: 11px;
}
</style>
