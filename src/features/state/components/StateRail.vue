<script setup lang="ts">
/**
 * 右抽屉内容：标签页切 概览 / 术语 / 卡片 / 来源 / 待补 / 信号 / 回收站 / 可用 agent。
 *
 * 为什么用标签页而不是竖着堆：这些类互斥（一次只看一类），堆起来只会拉成
 * 一条长滚动条——原来整页滚动的主因之一就是这种堆叠。
 *
 * 「概览」排第一位：它是**当前进度的总账**（11 表计数）。
 * 早先塞在左抽屉底部一个默认折叠的区块里，等于藏起来了；现在它是这一栏的入口。
 *
 * 清单本身不再各自套一层卡片外壳：标题由标签页提供，避免「卡片里套卡片」。
 */

import { NScrollbar, NTabPane, NTabs } from "naive-ui";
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

const tab = ref("overview");
/** 待补里未解决的数量（标签上带出来，免得每次点进去看）。 */
const openEntries = computed(() => props.entries.filter((e) => !e.resolved_at).length);
const trashCount = computed(() => props.trash.nodes.length + props.trash.cards.length);
</script>

<template>
  <NTabs
    v-model:value="tab"
    type="line"
    size="small"
    class="rail"
    pane-class="rail__pane"
    pane-wrapper-class="rail__panes"
  >
    <NTabPane name="overview" tab="概览">
      <NScrollbar class="rail__scroll">
        <div class="rail__pad">
          <OverviewStats :overview="overview" :cards-by-reason="cardsByReason" />
        </div>
      </NScrollbar>
    </NTabPane>

    <NTabPane name="terms" :tab="`术语 ${terms.length}`">
      <NScrollbar class="rail__scroll">
        <div class="rail__pad">
          <TermList :terms="terms" :sources="sources" @pick="(t) => emit('termPick', t)" />
        </div>
      </NScrollbar>
    </NTabPane>

    <NTabPane name="cards" :tab="`卡片 ${cards.length}`">
      <NScrollbar class="rail__scroll">
        <div class="rail__pad">
          <CardList :cards="cards" @action="(a) => emit('cardAction', a)" />
        </div>
      </NScrollbar>
    </NTabPane>

    <NTabPane name="entries" :tab="`待补 ${openEntries}`">
      <NScrollbar class="rail__scroll">
        <div class="rail__pad">
          <PathEntryList :entries="entries" :nodes="nodes" @resolve="(id) => emit('resolve', id)" />
        </div>
      </NScrollbar>
    </NTabPane>

    <NTabPane name="sources" :tab="`来源 ${sources.length}`">
      <NScrollbar class="rail__scroll">
        <div class="rail__pad">
          <SourceList :sources="sources" />
        </div>
      </NScrollbar>
    </NTabPane>

    <NTabPane name="signals" :tab="`信号 ${signals.length}`">
      <NScrollbar class="rail__scroll">
        <div class="rail__pad">
          <SignalList :signals="signals" />
        </div>
      </NScrollbar>
    </NTabPane>

    <NTabPane name="trash" :tab="`回收站 ${trashCount}`">
      <NScrollbar class="rail__scroll">
        <div class="rail__pad">
          <TrashPanel :trash="trash" @restore="(kind, id) => emit('restore', kind, id)" />
        </div>
      </NScrollbar>
    </NTabPane>
  </NTabs>
</template>

<style scoped>
.rail {
  display: flex;
  flex-direction: column;
  height: 100%;
  padding: 0 var(--sp-3);
}
/*
 * 高度链要一路接到 NScrollbar（rail → pane-wrapper → pane → scrollbar）：
 * 断一节，`height: 100%` 就退化成 auto——NScrollbar 跟着内容长高，永远不滚；
 * 而 pane-wrapper 自带 overflow: hidden，会把超出的内容裁在抽屉底边。
 * pane-wrapper 的 div 由 NTabs 渲染（不在本模板里），scoped 样式得用 :deep。
 */
.rail :deep(.rail__panes) {
  flex: 1;
  min-height: 0;
}
.rail__pane {
  height: 100%;
}
.rail__scroll {
  height: 100%;
}
.rail__pad {
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
  padding: var(--sp-3) 0;
}
</style>
