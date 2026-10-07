<script setup lang="ts">
/**
 * 右栏（状态细节）：标签页切 术语 / 卡片 / 来源 / 待补 / 信号 / 回收站 / 可用 agent。
 *
 * 为什么用标签页而不是竖着堆：这些类互斥（一次只看一类），堆起来只会把
 * 右栏拉成一条长滚动条——原来整页滚动的主因之一就是这种堆叠。
 *
 * 「可用 agent」是能力层面（有哪些现成画像），与上面六类领域状态不同层，
 * 但同属「看当前能做什么」，放同一栏比另开视图更省事。
 */

import { NCard, NScrollbar, NTabPane, NTabs } from "naive-ui";
import { computed, ref } from "vue";

import AgentPanel from "../AgentPanel.vue";
import CardList from "../CardList.vue";
import PathEntryList from "../PathEntryList.vue";
import SignalList from "../SignalList.vue";
import SourceList from "../SourceList.vue";
import TermList from "../TermList.vue";
import TrashPanel from "../TrashPanel.vue";
import type {
  AgentProfileInfo,
  CardAction,
  CardRow,
  NodeRow,
  PathEntryRow,
  SignalRow,
  SourceRow,
  TermRow,
  Trash,
} from "../../types";

const props = defineProps<{
  terms: TermRow[];
  sources: SourceRow[];
  cards: CardRow[];
  signals: SignalRow[];
  entries: PathEntryRow[];
  nodes: NodeRow[];
  trash: Trash;
  /** 能力层内置画像（有哪些现成 agent）。 */
  agents: AgentProfileInfo[];
  /** 画像目录是否在读取中。 */
  agentsLoading: boolean;
}>();

const emit = defineEmits<{
  cardAction: [a: CardAction];
  restore: [kind: "node" | "card", id: string];
  resolve: [entryId: string];
}>();

const tab = ref("terms");
/** 待补里未解决的数量（标签上带出来，免得每次点进去看）。 */
const openEntries = computed(() => props.entries.filter((e) => !e.resolved_at).length);
const trashCount = computed(() => props.trash.nodes.length + props.trash.cards.length);
</script>

<template>
  <div class="rail">
    <NTabs v-model:value="tab" type="line" size="small" class="rail__tabs" pane-class="rail__pane">
      <NTabPane name="terms" :tab="`术语 ${terms.length}`">
        <NScrollbar class="rail__scroll">
          <div class="rail__inner">
            <TermList :terms="terms" :sources="sources" />
          </div>
        </NScrollbar>
      </NTabPane>

      <NTabPane name="cards" :tab="`卡片 ${cards.length}`">
        <NScrollbar class="rail__scroll">
          <div class="rail__inner">
            <CardList :cards="cards" @action="(a) => emit('cardAction', a)" />
          </div>
        </NScrollbar>
      </NTabPane>

      <NTabPane name="entries" :tab="`待补 ${openEntries}`">
        <NScrollbar class="rail__scroll">
          <div class="rail__inner">
            <NCard size="small" title="待补 / 岔路">
              <PathEntryList
                :entries="entries"
                :nodes="nodes"
                @resolve="(id) => emit('resolve', id)"
              />
            </NCard>
          </div>
        </NScrollbar>
      </NTabPane>

      <NTabPane name="sources" :tab="`来源 ${sources.length}`">
        <NScrollbar class="rail__scroll">
          <div class="rail__inner">
            <NCard size="small" :title="`来源 · ${sources.length} 条`">
              <SourceList :sources="sources" />
            </NCard>
          </div>
        </NScrollbar>
      </NTabPane>

      <NTabPane name="signals" :tab="`信号 ${signals.length}`">
        <NScrollbar class="rail__scroll">
          <div class="rail__inner">
            <NCard size="small" :title="`行为信号 · ${signals.length} 条`">
              <SignalList :signals="signals" />
            </NCard>
          </div>
        </NScrollbar>
      </NTabPane>

      <NTabPane name="trash" :tab="`回收站 ${trashCount}`">
        <NScrollbar class="rail__scroll">
          <div class="rail__inner">
            <NCard size="small" :title="`回收站 · ${trashCount} 项`">
              <TrashPanel
                :trash="trash"
                @restore="(kind, id) => emit('restore', kind, id)"
              />
            </NCard>
          </div>
        </NScrollbar>
      </NTabPane>

      <NTabPane name="agents" :tab="`可用 agent ${agents.length}`">
        <NScrollbar class="rail__scroll">
          <div class="rail__inner">
            <NCard size="small" :title="`可用 agent · ${agents.length} 个`">
              <AgentPanel :profiles="agents" :loading="agentsLoading" />
            </NCard>
          </div>
        </NScrollbar>
      </NTabPane>
    </NTabs>
  </div>
</template>

<style scoped>
.rail {
  display: flex;
  flex-direction: column;
  height: 100%;
}
.rail__tabs {
  flex: 1;
  min-height: 0;
}
.rail__scroll {
  height: 100%;
}
.rail__inner {
  padding: 0.5rem;
}
.rail :deep(.rail__pane) {
  height: 100%;
  overflow: hidden;
  padding: 0 0.5rem 0.5rem;
}
</style>
