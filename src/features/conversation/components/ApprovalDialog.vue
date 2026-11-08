<script setup lang="ts">
/**
 * 危险命令确认：`run_command` 走到 Confirm 档时，后端发 `chat://approval`，
 * 这里让用户决定「允许这次 / 拒绝」。没有「总是允许」——每条单独确认。
 *
 * 命令以用户权限运行；工作区围栏只约束起始目录，弹窗是真正的闸门。
 */
import { NButton, NModal } from "naive-ui";

import type { ApprovalPrompt } from "../../../shared/types";

defineProps<{ prompt: ApprovalPrompt | null }>();
const emit = defineEmits<{ resolve: [allow: boolean] }>();

function decide(allow: boolean): void {
  emit("resolve", allow);
}
</script>

<template>
  <NModal
    :show="Boolean(prompt)"
    :mask-closable="false"
    @update:show="(show: boolean) => { if (!show) decide(false); }"
  >
    <div class="approval">
      <h3 class="approval__title">需要确认这条命令</h3>
      <pre class="approval__command">{{ prompt?.command }}</pre>
      <p class="approval__meta">目录：{{ prompt?.cwd }}</p>
      <p class="approval__meta">原因：{{ prompt?.reason }}</p>
      <p class="approval__warn">命令以你的用户权限运行；不确定就拒绝。</p>
      <div class="approval__actions">
        <NButton size="small" @click="decide(false)">拒绝</NButton>
        <NButton size="small" type="warning" @click="decide(true)">允许这次</NButton>
      </div>
    </div>
  </NModal>
</template>

<style scoped>
.approval {
  background: var(--bg-soft);
  border: 1px solid var(--line);
  border-radius: var(--radius-lg);
  box-sizing: border-box;
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding: var(--sp-4);
  width: min(40rem, 92vw);
}

.approval__title {
  font-size: var(--fs-md);
  margin: 0;
}

.approval__command {
  background: var(--bg-raised);
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  font-family: var(--mono);
  font-size: var(--fs-sm);
  margin: 0;
  max-height: 12rem;
  overflow: auto;
  padding: var(--sp-2);
  white-space: pre-wrap;
}

.approval__meta {
  color: var(--fg-dim);
  font-size: var(--fs-sm);
  margin: 0;
  overflow-wrap: anywhere;
}

.approval__warn {
  color: var(--warning);
  font-size: var(--fs-sm);
  margin: 0;
}

.approval__actions {
  display: flex;
  gap: var(--sp-2);
  justify-content: flex-end;
  margin-top: var(--sp-2);
}
</style>
