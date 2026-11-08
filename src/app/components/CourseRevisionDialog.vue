<script setup lang="ts">
/**
 * 调整课程：按用户要求改大纲（节点 + 分章规格），先预览再应用。
 *
 * 规划是长任务：结果走 `revision://finished`，进度走 `research://event` 的 revise note。
 * 应用/重开是短命令；错误留在弹窗里，成功才 emit `done`（App 层负责刷新）。
 * 旧主线卡不在应用时删；只有勾选「重开课程」才归档会话、清学习状态。
 */
import { NButton, NCheckbox, NInput, NModal } from "naive-ui";
import { computed, ref, watch } from "vue";

import { useCourseRevision } from "../../features/research/composables/useCourseRevision";
import CourseRevisionChanges from "./CourseRevisionChanges.vue";
import type { RevisionApplied } from "../../shared/types";

const props = defineProps<{
  show: boolean;
  /** 领域行 id（同名课程靠它定位）。 */
  domainId: string | null;
  /** 学习需求原文（会话目录 / 会话 id 的稳定键）。 */
  domain: string;
  /** 课程显示名。 */
  domainTitle: string | null;
  /** 外部忙碌（上课 / 检查）：规划入口禁用。 */
  busy: boolean;
}>();

const emit = defineEmits<{
  "update:show": [show: boolean];
  done: [];
}>();

const {
  planning,
  applying,
  restarting,
  plan,
  error,
  notes,
  planRevision,
  applyPlan,
  restart,
  reset,
} = useCourseRevision();

const requirement = ref("");
const restartAfter = ref(false);
const applied = ref<RevisionApplied | null>(null);

watch(
  () => props.show,
  (show) => {
    if (!show) return;
    requirement.value = "";
    restartAfter.value = false;
    applied.value = null;
    reset();
  },
);

const busyNow = computed(() => planning.value || applying.value || restarting.value);
const canPlan = computed(
  () =>
    Boolean(props.domainId) &&
    requirement.value.trim().length > 0 &&
    !busyNow.value &&
    !props.busy,
);
const canApply = computed(
  () =>
    Boolean(plan.value?.dry_run.ok) &&
    !applied.value &&
    !busyNow.value,
);

function close(): void {
  if (busyNow.value) return;
  emit("update:show", false);
}

function onUpdateShow(show: boolean): void {
  if (!show) close();
}

async function runPlan(): Promise<void> {
  if (!props.domainId || !canPlan.value) return;
  applied.value = null;
  await planRevision(props.domainId, props.domain, requirement.value.trim());
}

async function runApply(): Promise<void> {
  const domainId = props.domainId;
  if (!domainId || !canApply.value) return;
  const result = await applyPlan(domainId);
  if (!result) return;
  applied.value = result;
  // 应用已经落库：先让父层刷新，再尝试重开；重开失败时错误留在弹窗里。
  emit("done");
  if (restartAfter.value) {
    const report = await restart(domainId, props.domain, result.start_node_id);
    if (!report) return;
  }
  emit("update:show", false);
}
</script>

<template>
  <NModal :show="props.show" :mask-closable="false" @update:show="onUpdateShow">
    <div class="rev">
      <h3 class="rev__title">调整课程</h3>
      <p class="rev__course">{{ props.domainTitle ?? props.domain }}</p>
      <p class="rev__hint">
        只改大纲（节点 + 分章规格）。旧主线卡不会删；只有勾选「应用后重开课程」才归档旧会话、
        把学习状态清回「待补」。
      </p>

      <NInput
        v-model:value="requirement"
        type="textarea"
        :autosize="{ minRows: 3, maxRows: 6 }"
        :disabled="busyNow"
        placeholder="例如：预备太难，先讲发展历史；讲解具体点，别一上来就讲汇编"
      />

      <div class="rev__actions">
        <span class="rev__spacer" />
        <NButton size="small" :disabled="busyNow" @click="close">取消</NButton>
        <NButton size="small" :disabled="!canPlan" :loading="planning" @click="runPlan">
          {{ plan ? "重新生成方案" : "生成修改方案" }}
        </NButton>
      </div>

      <div v-if="planning" class="rev__progress">
        <p class="rev__progress-title">正在读图 / 规格 / 上一节，生成改动方案…</p>
        <p v-for="(note, index) in notes" :key="index" class="rev__note">{{ note }}</p>
      </div>

      <p v-if="error" class="rev__error">{{ error }}</p>

      <section v-if="plan" class="rev__plan">
        <CourseRevisionChanges :plan="plan" />

        <NCheckbox v-model:checked="restartAfter" :disabled="busyNow">
          应用后重开课程（归档旧会话、清空学习进度；图谱 / 规格 / 知识卡 / 术语保留）
        </NCheckbox>

        <div class="rev__actions">
          <NButton size="small" :disabled="busyNow" @click="close">关闭</NButton>
          <NButton
            size="small"
            type="primary"
            :disabled="!canApply"
            :loading="applying || restarting"
            @click="runApply"
          >
            应用修改
          </NButton>
        </div>
      </section>
    </div>
  </NModal>
</template>

<style scoped>
.rev {
  background: var(--bg-soft);
  border: 1px solid var(--line);
  border-radius: var(--radius-lg);
  box-sizing: border-box;
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding: var(--sp-4);
  width: min(42rem, 94vw);
}

.rev__title {
  font-size: var(--fs-md);
  margin: 0;
}

.rev__course {
  font-size: var(--fs-lg);
  font-weight: 600;
  margin: 0;
  overflow-wrap: anywhere;
}

.rev__hint,
.rev__note {
  color: var(--fg-dim);
  font-size: var(--fs-sm);
  margin: 0;
  overflow-wrap: anywhere;
}

.rev__actions {
  display: flex;
  gap: var(--sp-2);
  justify-content: flex-end;
}

.rev__spacer {
  flex: 1;
}

.rev__progress {
  background: var(--bg-raised);
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  max-height: 12rem;
  overflow-y: auto;
  padding: var(--sp-2);
}

.rev__progress-title {
  font-size: var(--fs-sm);
  margin: 0;
}

.rev__error {
  color: var(--error);
  font-size: var(--fs-sm);
  margin: 0;
  overflow-wrap: anywhere;
}

.rev__plan {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}

</style>
