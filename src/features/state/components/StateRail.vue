<script setup lang="ts">
/**
 * 右抽屉内容：竖排分类 + 当前分类的内容。
 *
 * 为什么从「一行七个标签」改成竖排：抽屉里七个标签按默认内边距要 450px 以上，
 * 一定放不下，只能靠滚动箭头找——而这些都是互斥的类别，一次只看一类。
 * 竖排把宽度让给内容，也把每类的计数放在名字右边，不用点进去才知道有多少。
 *
 * 「概览」排第一位：它是**当前进度的总账**（11 表计数）。
 * 清单本身不套卡片外壳：标题由左侧分类提供，避免「卡片里套卡片」。
 */

import { NScrollbar } from "naive-ui";
import { computed, ref } from "vue";

import CardList from "./CardList.vue";
import OverviewStats from "./OverviewStats.vue";
import PathEntryList from "./PathEntryList.vue";
import SignalList from "./SignalList.vue";
import SourceList from "./SourceList.vue";
import TermList from "./TermList.vue";
import TrashPanel from "./TrashPanel.vue";
import type {
  Bucket,
  CardAction,
  CardRow,
  NodeRow,
  Overview,
  PathEntryRow,
  SignalRow,
  SourceRow,
  TermRow,
  Trash,
} from "../../../shared/types";

/** 分类 id。 */
type RailTab = "overview" | "terms" | "cards" | "entries" | "sources" | "signals" | "trash";

const props = defineProps<{
  overview: Overview;
  cardsByReason: Bucket[];
  terms: TermRow[];
  sources: SourceRow[];
  cards: CardRow[];
  signals: SignalRow[];
  entries: PathEntryRow[];
  nodes: NodeRow[];
  trash: Trash;
}>();

const emit = defineEmits<{
  cardAction: [a: CardAction];
  restore: [kind: "node" | "card", id: string];
  resolve: [entryId: string];
  /** 术语表里点了一行（点一下问：没问过就直接问，问过就打开它的卡）。 */
  termPick: [term: string];
}>();

const tab = ref<RailTab>("overview");

/** 待补里未解决的数量；回收站两类合计。 */
const openEntries = computed(() => props.entries.filter((e) => !e.resolved_at).length);
const trashCount = computed(() => props.trash.nodes.length + props.trash.cards.length);

/** 左侧分类：顺序即优先级；计数为 null 的不显示数字。 */
const categories = computed<Array<{ id: RailTab; label: string; count: number | null }>>(() => [
  { id: "overview", label: "概览", count: null },
  { id: "terms", label: "术语", count: props.terms.length },
  { id: "cards", label: "卡片", count: props.cards.length },
  { id: "entries", label: "待补", count: openEntries.value },
  { id: "sources", label: "来源", count: props.sources.length },
  { id: "signals", label: "信号", count: props.signals.length },
  { id: "trash", label: "回收站", count: trashCount.value },
]);
</script>

<template>
  <div class="rail">
    <nav class="rail__nav" aria-label="状态细节分类">
      <button
        v-for="item in categories"
        :key="item.id"
        type="button"
        class="rail__tab"
        :class="{ 'rail__tab--on': tab === item.id }"
        :aria-current="tab === item.id ? 'page' : undefined"
        @click="tab = item.id"
      >
        <span>{{ item.label }}</span>
        <span v-if="item.count !== null" class="rail__count">{{ item.count }}</span>
      </button>
    </nav>

    <NScrollbar class="rail__scroll">
      <div class="rail__pad">
        <OverviewStats
          v-if="tab === 'overview'"
          :overview="overview"
          :cards-by-reason="cardsByReason"
        />
        <TermList
          v-else-if="tab === 'terms'"
          :terms="terms"
          :sources="sources"
          @pick="(t) => emit('termPick', t)"
        />
        <CardList v-else-if="tab === 'cards'" :cards="cards" @action="(a) => emit('cardAction', a)" />
        <PathEntryList
          v-else-if="tab === 'entries'"
          :entries="entries"
          :nodes="nodes"
          @resolve="(id) => emit('resolve', id)"
        />
        <SourceList v-else-if="tab === 'sources'" :sources="sources" />
        <SignalList v-else-if="tab === 'signals'" :signals="signals" />
        <TrashPanel
          v-else
          :trash="trash"
          @restore="(kind, id) => emit('restore', kind, id)"
        />
      </div>
    </NScrollbar>
  </div>
</template>

<style scoped>
.rail {
  display: flex;
  height: 100%;
  min-height: 0;
}

/* 竖排分类：宽度固定、自己滚动（分类不会多到需要滚动，但小窗口兜一下） */
.rail__nav {
  border-right: 1px solid var(--divider);
  display: flex;
  flex: 0 0 6.5rem;
  flex-direction: column;
  gap: var(--sp-0);
  overflow-y: auto;
  padding: var(--sp-2) var(--sp-1);
}
.rail__tab {
  align-items: baseline;
  background: none;
  border: none;
  border-radius: var(--radius-sm);
  color: var(--fg-dim);
  cursor: pointer;
  display: flex;
  font-size: var(--fs-sm);
  gap: var(--sp-1);
  padding: var(--sp-1) var(--sp-2);
  text-align: left;
  width: 100%;
}
.rail__tab:hover {
  background: var(--bg-hover);
  color: var(--fg);
}
.rail__tab--on {
  background: var(--bg-soft);
  color: var(--accent);
  font-weight: 600;
}
.rail__count {
  color: var(--fg-faint);
  font-size: var(--fs-xs);
  margin-left: auto;
}
.rail__tab--on .rail__count {
  color: var(--accent);
}

.rail__scroll {
  flex: 1;
  height: 100%;
  min-width: 0;
}
.rail__pad {
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
  padding: var(--sp-3);
}
</style>
