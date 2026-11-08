<script setup lang="ts">
/**
 * 重开课程确认：归档旧会话、清当前位置与学习状态；图谱 / 规格 / 卡片 / 术语保留。
 *
 * 与「删除课程」区分：这里不删任何课程产物，旧会话只是归档到文件。
 * 自带 API 调用：成功 emit `done`（父层刷新）并关窗；错误留在弹窗里。
 */
import { NButton, NModal } from "naive-ui";
import { ref, watch } from "vue";

import { restartCourse } from "../../shared/api/learning";

const props = defineProps<{
  show: boolean;
  /** 领域行 id（同名课程靠它定位）。 */
  domainId: string | null;
  /** 学习需求原文（会话目录 / 会话 id 的稳定键）。 */
  domain: string;
  domainTitle: string | null;
  /** 外部忙碌（上课 / 检查）：入口禁用，避免与在途轮次打架。 */
  externalBusy: boolean;
}>();

const emit = defineEmits<{
  "update:show": [show: boolean];
  done: [];
}>();

const busy = ref(false);
const error = ref<string | null>(null);

watch(
  () => props.show,
  (show) => {
    if (!show) return;
    error.value = null;
  },
);

function close(): void {
  if (busy.value) return;
  emit("update:show", false);
}

function onUpdateShow(show: boolean): void {
  if (!show) close();
}

async function confirm(): Promise<void> {
  const domainId = props.domainId;
  if (!domainId || busy.value || props.externalBusy) return;
  busy.value = true;
  error.value = null;
  try {
    await restartCourse(domainId, props.domain, null);
    emit("done");
    emit("update:show", false);
  } catch (e) {
    error.value = String(e);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <NModal :show="props.show" :mask-closable="false" @update:show="onUpdateShow">
    <div class="restart">
      <h3 class="restart__title">重开课程</h3>
      <p class="restart__course">{{ props.domainTitle ?? "当前课程" }}</p>

      <p class="restart__hint">会做这些：</p>
      <ul class="restart__list">
        <li>归档旧会话：<code>session.jsonl</code> → <code>session-&lt;时间&gt;.jsonl</code>（不删）</li>
        <li>所有节点的学习状态回到「待补」</li>
        <li>当前位置回到阅读序第一节</li>
      </ul>
      <p class="restart__keep">
        图谱 / 分章规格 / 知识卡 / 术语 / 待补记录都保留；这和「删除课程」不是一回事。
      </p>
      <p v-if="props.externalBusy" class="restart__error">正在上课或检查，结束之后再重开。</p>
      <p v-if="error" class="restart__error">{{ error }}</p>

      <div class="restart__actions">
        <NButton size="small" :disabled="busy" @click="close">取消</NButton>
        <NButton
          size="small"
          type="warning"
          :disabled="props.externalBusy"
          :loading="busy"
          @click="confirm"
        >
          重开课程
        </NButton>
      </div>
    </div>
  </NModal>
</template>

<style scoped>
.restart {
  background: var(--bg-soft);
  border: 1px solid var(--line);
  border-radius: var(--radius-lg);
  box-sizing: border-box;
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding: var(--sp-4);
  width: min(36rem, 92vw);
}

.restart__title {
  font-size: var(--fs-md);
  margin: 0;
}

.restart__course {
  font-size: var(--fs-lg);
  font-weight: 600;
  margin: 0;
  overflow-wrap: anywhere;
}

.restart__hint,
.restart__keep,
.restart__list {
  color: var(--fg-dim);
  font-size: var(--fs-sm);
  margin: 0;
}

.restart__list {
  padding-left: var(--sp-4);
}

.restart__error {
  color: var(--error);
  font-size: var(--fs-sm);
  margin: 0;
  overflow-wrap: anywhere;
}

.restart__actions {
  display: flex;
  gap: var(--sp-2);
  justify-content: flex-end;
  margin-top: var(--sp-2);
}

code {
  font-family: var(--mono);
}
</style>
