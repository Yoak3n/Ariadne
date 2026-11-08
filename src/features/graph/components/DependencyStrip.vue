<script setup lang="ts">
/**
 * 依赖清单（画布底部那条）。
 *
 * 图形负责"空间感"，文字负责"不漏信息"——画布上只画焦点那一个概念的依赖线，
 * 这里把它的**前置 / 后继**全部列出来，每条可点（点了把焦点挪过去）。
 *
 * 想看全部依赖时不画 77 条线（实测糊成一片、没有可读性），而是展开这张表。
 * 这也是"术语爆炸靠依赖边治"落地的地方：前置点不出来的人，在这儿一眼看到。
 */

import { computed } from "vue";

/** 清单里的一项。 */
export interface DepItem {
  id: string;
  label: string;
}

const props = defineProps<{
  /** 焦点概念的依赖；null = 当前没焦点。 */
  deps: { id: string; label: string; pre: DepItem[]; suc: DepItem[] } | null;
  /** 全部依赖边（展开表用）。 */
  all: Array<{ preLabel: string; sucLabel: string; preId: string; sucId: string }>;
  /** 是否展开全量表。 */
  showAll: boolean;
}>();

const emit = defineEmits<{
  pick: [id: string];
  toggleAll: [];
}>();

const allCount = computed(() => props.all.length);
</script>

<template>
  <div class="strip">
    <template v-if="deps">
      <span class="strip__focus">{{ deps.label }}</span>

      <span class="strip__group">
        <span class="strip__tag">前置</span>
        <template v-if="deps.pre.length">
          <button
            v-for="d in deps.pre"
            :key="d.id"
            class="strip__item"
            title="点它，看它在谁后面"
            @click="emit('pick', d.id)"
          >
            {{ d.label }}
          </button>
        </template>
        <span v-else class="strip__none">（没有，它是起点）</span>
      </span>

      <span class="strip__group">
        <span class="strip__tag strip__tag--suc">后继</span>
        <template v-if="deps.suc.length">
          <button
            v-for="d in deps.suc"
            :key="d.id"
            class="strip__item strip__item--suc"
            title="点它，看它在谁后面"
            @click="emit('pick', d.id)"
          >
            {{ d.label }}
          </button>
        </template>
        <span v-else class="strip__none">（还没有后继）</span>
      </span>
    </template>

    <template v-else>
      <span class="strip__none">
        点任意卡片看它的「前置 / 后继」（依赖边跨分支，全画会糊，所以一次只讲一个概念）
      </span>
    </template>

    <span class="strip__sp" />
    <button class="strip__toggle" :title="`全部 ${allCount} 条依赖边`" @click="emit('toggleAll')">
      {{ showAll ? "收起全部依赖" : `全部依赖 ${allCount} 条` }}
    </button>
  </div>

  <!-- 全量表：39 条边用文字看是清楚的，用线看不是 -->
  <div v-if="showAll" class="all">
    <div
      v-for="(e, i) in all"
      :key="`${e.preId}-${e.sucId}-${i}`"
      class="all__row"
    >
      <button class="strip__item" @click="emit('pick', e.preId)">{{ e.preLabel }}</button>
      <span class="all__arrow">→ 先学</span>
      <button class="strip__item strip__item--suc" @click="emit('pick', e.sucId)">
        {{ e.sucLabel }}
      </button>
    </div>
    <p v-if="!all.length" class="all__empty">这个领域还没有依赖边。</p>
  </div>
</template>

<style scoped>
.strip {
  align-items: center;
  border-top: 1px solid var(--line);
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1);
  padding: var(--sp-1) var(--sp-2);
}
.strip__focus {
  background: color-mix(in srgb, var(--accent) 18%, transparent);
  border-radius: var(--radius-sm);
  font-size: var(--fs-sm);
  font-weight: 600;
  padding: 0 var(--sp-1);
}
.strip__group {
  align-items: center;
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1);
}
.strip__tag {
  color: var(--fg-dim);
  font-size: var(--fs-xs);
}
.strip__tag--suc {
  color: var(--info);
}
.strip__none {
  color: var(--fg-dim);
  font-size: var(--fs-xs);
}
.strip__sp {
  flex: 1;
}
.strip__item {
  background: color-mix(in srgb, var(--warning) 14%, transparent);
  border: 1px solid color-mix(in srgb, var(--warning) 40%, transparent);
  border-radius: var(--radius-sm);
  color: var(--fg);
  cursor: pointer;
  font-size: var(--fs-sm);
  padding: 0 var(--sp-1);
}
.strip__item--suc {
  background: color-mix(in srgb, var(--info) 14%, transparent);
  border-color: color-mix(in srgb, var(--info) 40%, transparent);
}
.strip__item:hover {
  background: color-mix(in srgb, var(--accent) 22%, transparent);
}
.strip__toggle {
  background: none;
  border: none;
  color: var(--accent);
  cursor: pointer;
  font-size: var(--fs-xs);
}
.all {
  border-top: 1px solid var(--divider);
  display: flex;
  flex-direction: column;
  gap: var(--sp-0);
  max-height: 9rem;
  overflow: auto;
  padding: var(--sp-1) var(--sp-2);
}
.all__row {
  align-items: center;
  display: flex;
  gap: var(--sp-1);
}
.all__arrow {
  color: var(--fg-dim);
  font-size: var(--fs-xs);
}
.all__empty {
  color: var(--fg-dim);
  font-size: var(--fs-xs);
  margin: 0;
}
</style>
