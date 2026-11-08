<script setup lang="ts">
/**
 * 删除课程确认：课程级硬删除（ADR-0017），不可恢复。
 *
 * 只负责确认，不直接调 API：`confirm` 交给 App 层（它拿得到当前课程与删除动作）。
 * 计数来自当前快照；同名课程会明确写「本次只删这一门」——文件是按需求名共用的。
 */
import { NButton, NModal } from "naive-ui";

import type { DomainRow, Overview } from "../../shared/types";

const props = defineProps<{
  show: boolean;
  domain: DomainRow | null;
  overview: Overview | null;
  /** 同名课程总数（含当前这门）；>1 时只删这一行、保留共用文件。 */
  duplicateCount: number;
  busy: boolean;
  error: string | null;
}>();

const emit = defineEmits<{
  "update:show": [show: boolean];
  confirm: [];
}>();

function close(): void {
  emit("update:show", false);
}

function onUpdateShow(show: boolean): void {
  if (!show) close();
}
</script>

<template>
  <NModal :show="props.show" :mask-closable="false" @update:show="onUpdateShow">
    <div v-if="props.domain" class="del">
      <h3 class="del__title">删除课程</h3>
      <p class="del__course">{{ props.domain.title }}</p>
      <p v-if="props.domain.name !== props.domain.title" class="del__meta">
        需求：{{ props.domain.name }}
      </p>
      <p class="del__meta">创建于 {{ props.domain.created_at }}</p>
      <p v-if="props.domain.course_dir" class="del__meta">
        课程目录：{{ props.domain.course_dir }}<br />
        只删 <code>.ariadne</code> 下的课程资料，你的源码目录不动。
      </p>

      <p v-if="props.overview" class="del__counts">
        {{ props.overview.node }} 节点 · {{ props.overview.edge }} 条边 ·
        {{ props.overview.term }} 术语 · {{ props.overview.source }} 来源 ·
        {{ props.overview.card }} 卡片
      </p>

      <p v-if="props.duplicateCount > 1" class="del__warn">
        还有 {{ props.duplicateCount - 1 }} 门同名课程；本次只删这一门，共用文件会保留。
      </p>
      <p class="del__danger">
        将同时删除这门课的会话、资料工作区、阶段日志和费曼检查记录；不可恢复。
      </p>
      <p v-if="props.error" class="del__error">{{ props.error }}</p>

      <div class="del__actions">
        <NButton size="small" :disabled="props.busy" @click="close">取消</NButton>
        <NButton size="small" type="error" :loading="props.busy" @click="emit('confirm')">
          删除课程
        </NButton>
      </div>
    </div>
  </NModal>
</template>

<style scoped>
.del {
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

.del__title {
  font-size: var(--fs-md);
  margin: 0;
}

.del__course {
  font-size: var(--fs-lg);
  font-weight: 600;
  margin: 0;
  overflow-wrap: anywhere;
}

.del__meta {
  color: var(--fg-dim);
  font-size: var(--fs-sm);
  margin: 0;
  overflow-wrap: anywhere;
}

.del__counts {
  background: var(--bg-raised);
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  font-size: var(--fs-sm);
  margin: 0;
  padding: var(--sp-2);
}

.del__warn {
  color: var(--warning);
  font-size: var(--fs-sm);
  margin: 0;
}

.del__danger {
  color: var(--error);
  font-size: var(--fs-sm);
  margin: 0;
}

.del__error {
  color: var(--error);
  font-size: var(--fs-sm);
  margin: 0;
  overflow-wrap: anywhere;
}

.del__actions {
  display: flex;
  gap: var(--sp-2);
  justify-content: flex-end;
  margin-top: var(--sp-2);
}

code {
  font-family: var(--mono);
}
</style>
