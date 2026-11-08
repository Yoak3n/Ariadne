<script setup lang="ts">
/**
 * 研究线（主视图，线①）：起一次生成，阶段进展实时可见。
 *
 * 「消歧 → 计划 → 检索 → 构建 → 规格 → 交付」六阶段固定顺序铺开，
 * 每阶段的开始/结束由后端事件流驱动；进展 note 逐条列出（尾部滚动）。
 * 状态与订阅在 `useResearchRun`，这里不碰 IPC。
 */

import { NButton, NCheckbox, NInput, NTag } from "naive-ui";
import { computed, ref } from "vue";

import { useResearchRun } from "../composables/useResearchRun";
import type { ReferenceInput } from "../lib/references";
import CourseDirPicker from "./CourseDirPicker.vue";
import ReferencePicker from "./ReferencePicker.vue";

const props = defineProps<{
  /** 当前选中的领域（带到输入框当默认值）。 */
  defaultDomain: string | null;
}>();
const emit = defineEmits<{ finished: [domain: string, ok: boolean] }>();

const domain = ref("");
const resume = ref(false);
const references = ref<ReferenceInput[]>([]);
const courseDir = ref<string | null>(null);

/**
 * 这次要跑的目标：
 * - 新课程：输入框里的**学习需求**（不预填当前域名——预填后用户接着往后写会把两个需求拼在一起，
 *   实测出现过「学习 xv6…主线Python 异步编程」这种脏键）；
 * - 续跑：输入框空着就用当前课程（断点续跑本来就不需要重写需求）。
 */
const targetDomain = computed(
  () => domain.value.trim() || (resume.value ? (props.defaultDomain ?? "") : ""),
);

const run = useResearchRun({
  onFinished: ({ ok, domain }) => emit("finished", domain, ok),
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
  if (!targetDomain.value) return;
  void run.start(targetDomain.value, resume.value, references.value, courseDir.value);
}

</script>

<template>
  <div class="research">
    <section class="research__form">
      <NInput
        v-model:value="domain"
        class="research__domain"
        placeholder="学习需求（如：我想通过 xv6 book 和源码系统学一遍 xv6 内核）"
        :disabled="run.running.value"
        @keydown.enter="submit"
      />
      <NCheckbox v-model:checked="resume" :disabled="run.running.value">
        断点续跑（沿用上次的参考资料，不重做已完成步）
      </NCheckbox>
      <span v-if="resume && defaultDomain" class="research__resume-target">
        续跑：{{ defaultDomain }}
      </span>
      <NButton
        type="primary"
        size="small"
        :loading="run.running.value && !run.stopping.value"
        :disabled="!targetDomain || run.running.value"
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

    <p class="research__request-hint">
      这里写学习需求，不是领域名；课程名会由 Ariadne 结合需求和资料总结。
    </p>

    <section class="research__refs">
      <ReferencePicker
        v-model="references"
        :disabled="run.running.value"
      />
      <CourseDirPicker
        v-model="courseDir"
        :disabled="run.running.value"
      />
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
  min-width: 26rem;
  flex: 1;
  max-width: 46rem;
}
.research__request-hint {
  color: var(--fg-faint);
  font-size: var(--fs-xs);
  margin: 0;
}
.research__resume-target {
  color: var(--fg-dim);
  font-size: var(--fs-xs);
  max-width: 20rem;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.research__refs {
  background: var(--bg-soft);
  border: 1px solid var(--line);
  border-radius: var(--radius-md);
  padding: var(--sp-2) var(--sp-3);
}
.research__error {
  color: var(--error);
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
  color: var(--fg-dim);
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
  color: var(--fg-dim);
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
