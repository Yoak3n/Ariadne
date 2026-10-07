<script setup lang="ts">
/**
 * 可用 agent（右栏标签页，只读）。
 *
 * 列的是**能力层**（`ariadne-agent`）内置的现成画像：文件 / 网络 / 研究 / 通用。
 * 每条把工具名摊开——「能力 = 工具子集」，所以差别在界面上直接看得见，
 * 不用靠一句话说明去猜。领域三条线（生成 / 交流 / 检查）用的是领域工具切面，
 * 不在这里列，避免把两套东西混成一张表。
 */

import { NTag, NText } from "naive-ui";

import type { AgentProfileInfo } from "../../../shared/types";

defineProps<{
  profiles: AgentProfileInfo[];
  loading: boolean;
}>();
</script>

<template>
  <div class="agents">
    <NText depth="3" class="agents__lead">
      能力层内置画像：能力 = 工具子集。领域三条线（生成 / 交流 / 检查）另挂领域工具。
    </NText>
    <NText v-if="loading" depth="3">读取中…</NText>
    <NText v-else-if="profiles.length === 0" depth="3">没有可用画像。</NText>
    <div v-for="profile in profiles" :key="profile.name" class="agents__row">
      <div class="agents__head">
        <span class="agents__name">{{ profile.name }}</span>
        <span class="agents__summary">{{ profile.summary }}</span>
      </div>
      <div class="agents__tools">
        <NTag v-for="tool in profile.tools" :key="tool" size="small" :bordered="false">
          {{ tool }}
        </NTag>
      </div>
    </div>
  </div>
</template>

<style scoped>
.agents {
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.agents__lead {
  font-size: 12px;
  line-height: 1.5;
}
.agents__row {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding-bottom: 8px;
  border-bottom: 1px solid var(--line);
}
.agents__head {
  display: flex;
  align-items: baseline;
  gap: 8px;
}
.agents__name {
  font-weight: 600;
}
.agents__summary {
  font-size: 12px;
  color: var(--fg-dim);
}
.agents__tools {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
}
</style>
