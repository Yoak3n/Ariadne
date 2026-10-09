<script setup lang="ts">
/**
 * 研究线（主视图，线①）：起一次生成，阶段进展实时可见。
 *
 * 「消歧 → 校准 → 计划 → 检索 → 构建 → 规格 → 交付」七阶段固定顺序铺开，
 * 每阶段的开始/结束由后端事件流驱动；进展 note 逐条列出（尾部滚动）。
 * 状态与订阅在 `useResearchRun`，这里不碰 IPC。
 */

import { NButton, NCheckbox, NInput, NTag } from "naive-ui";
import { computed, ref, watch } from "vue";

import { useResearchRun } from "../composables/useResearchRun";

const props = defineProps<{
  /** 当前选中的领域（带到输入框当默认值）。 */
  defaultDomain: string | null;
}>();
const emit = defineEmits<{ finished: [] }>();

const domain = ref("");
const resume = ref(false);

watch(
  () => props.defaultDomain,
  (name) => {
    if (name && !domain.value) domain.value = name;
  },
  { immediate: true },
);

const run = useResearchRun({
  onFinished: () => emit("finished"),
  onError: () => {
    /* 失败已进 lastError，面板内展示 */
  },
});

const statusLabel: Record<string, string> = {
  idle: "待跑",
  running: "进行中",
  done: "完成",
};
const statusType: Record<string, "default" | "info" | "success"> = {
  idle: "default",
  running: "info",
  done: "success",
};

const noteTail = computed(() => run.notes.value.slice(-60));

function submit(): void {
  void run.start(domain.value, resume.value);
}

</script>

<template>
  <div class="research">
    <section class="research__form">
      <NInput
        v-model:value="domain"
        class="research__domain"
        placeholder="领域名（如 Python）"
        :disabled="run.running.value"
        @keydown.enter="submit"
      />
      <NCheckbox v-model:checked="resume" :disabled="run.running.value">
        断点续跑（不重做已完成步）
      </NCheckbox>
      <NButton
        type="primary"
        size="small"
        :loading="run.running.value && !run.stopping.value"
        :disabled="!domain.trim() || run.running.value"
        @click="submit"
      >
        {{ run.running.value ? "生成中…" : "开始生成" }}
      </NButton>
      <NButton
        v-if="run.running.value"
        size="small"
        type="warning"
        secondary
        :loading="run.stopping.value"
        @click="run.stop()"
      >
        {{ run.stopping.value ? "停止中…" : "停止" }}
      </NButton>
      <span v-if="run.lastError.value" class="research__error">{{ run.lastError.value }}</span>
    </section>

    <section class="research__stages">
      <div
        v-for="stage in run.stages.value"
        :key="stage.id"
        class="research__stage"
        :class="`research__stage--${stage.status}`"
      >
        <span class="research__stage-label">{{ stage.label }}</span>
        <NTag size="tiny" :type="statusType[stage.status]">
          {{ statusLabel[stage.status] }}
        </NTag>
      </div>
    </section>

    <section class="research__notes">
      <p v-if="noteTail.length === 0" class="research__hint">
        还没有进展。点「开始生成」后，阶段与 note 会实时出现在这里。
      </p>
      <p v-for="(note, index) in noteTail" :key="index" class="research__note">
        <span class="research__note-stage">{{ note.stage }}</span>
        <span class="research__note-text">{{ note.message }}</span>
      </p>
    </section>
  </div>
</template>

<style scoped>
.research {
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
  height: 100%;
  min-height: 0;
  padding: var(--sp-4);
}
.research__form {
  align-items: center;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2) var(--sp-3);
}
.research__domain {
  max-width: 16rem;
}
.research__error {
  color: var(--danger);
  font-size: var(--fs-sm);
}
.research__stages {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}
.research__stage {
  align-items: center;
  background: var(--bg-soft);
  border: 1px solid var(--line);
  border-radius: var(--radius-md);
  display: flex;
  gap: var(--sp-2);
  padding: var(--sp-1) var(--sp-2);
}
.research__stage--running {
  background: var(--bg-hover);
  border-color: var(--accent);
}
.research__stage-label {
  font-size: var(--fs-md);
}
.research__notes {
  background: var(--bg-soft);
  border: 1px solid var(--line);
  border-radius: var(--radius-md);
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: var(--sp-2);
}
.research__hint {
  color: var(--text-dim);
  font-size: var(--fs-sm);
  margin: 0;
}
.research__note {
  display: flex;
  gap: var(--sp-2);
  line-height: var(--lh-base);
  margin: 0 0 var(--sp-1);
}
.research__note-stage {
  color: var(--text-dim);
  flex: 0 0 5.5rem;
  font-size: var(--fs-xs);
  padding-top: 2px;
  text-align: right;
}
.research__note-text {
  font-size: var(--fs-md);
  word-break: break-word;
}
</style>
