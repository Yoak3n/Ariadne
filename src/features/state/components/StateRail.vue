<script setup lang="ts">
/**
 * 右抽屉内容：标签页切 概览 / 术语 / 卡片 / 来源 / 待补 / 信号 / 回收站 / 可用 agent。
 *
 * 为什么用标签页而不是竖着堆：这些类互斥（一次只看一类），堆起来只会拉成
 * 一条长滚动条——原来整页滚动的主因之一就是这种堆叠。
 *
 * 「概览」排第一位：它是**当前进度的总账**（11 表计数 + 校准三参数回填），
 * 早先塞在左抽屉底部一个默认折叠的区块里，等于藏起来了。现在它是这一栏的入口；
 * 校准回填也从左栏搬来，跟着概览走——同一类信息只有一个入口，是这轮治
 * 「找不到东西」的主要手段。
 *
 * 清单本身不再各自套一层卡片外壳：标题由标签页提供，避免「卡片里套卡片」。
 */

import { NScrollbar, NTabPane, NTabs } from "naive-ui";
import { computed, ref } from "vue";

import AgentPanel from "./AgentPanel.vue";
import CalibrationPanel from "./CalibrationPanel.vue";
import CardList from "./CardList.vue";
import OverviewStats from "./OverviewStats.vue";
import PathEntryList from "./PathEntryList.vue";
import SignalList from "./SignalList.vue";
import SourceList from "./SourceList.vue";
import TermList from "./TermList.vue";
import TrashPanel from "./TrashPanel.vue";
import type {
  AgentProfileInfo,
  Bucket,
  CalibrationView,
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
  calibration: CalibrationView | null;
  calibrationSaving: boolean;
  cardsByReason: Bucket[];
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
  calibrationSave: [values: { purpose?: string; level?: string; budget?: string }];
}>();

const tab = ref("overview");
/** 待补里未解决的数量（标签上带出来，免得每次点进去看）。 */
const openEntries = computed(() => props.entries.filter((e) => !e.resolved_at).length);
const trashCount = computed(() => props.trash.nodes.length + props.trash.cards.length);
/** 校准里还没回填的项数（概览标签上也带出来，提醒它还没填完）。 */
const pendingCalibration = computed(() => props.calibration?.pending.length ?? 0);
</script>

<template>
  <NTabs v-model:value="tab" type="line" size="small" class="rail" pane-class="rail__pane">
    <NTabPane
      name="overview"
      :tab="pendingCalibration ? `概览 · ${pendingCalibration} 待填` : '概览'"
    >
      <NScrollbar class="rail__scroll">
        <div class="rail__pad">
          <OverviewStats :overview="overview" :cards-by-reason="cardsByReason" />
          <CalibrationPanel
            :view="calibration"
            :saving="calibrationSaving"
            @save="(v) => emit('calibrationSave', v)"
          />
        </div>
      </NScrollbar>
    </NTabPane>

    <NTabPane name="terms" :tab="`术语 ${terms.length}`">
      <NScrollbar class="rail__scroll">
        <div class="rail__pad">
          <TermList :terms="terms" :sources="sources" />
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

    <NTabPane name="agents" :tab="`可用 agent ${agents.length}`">
      <NScrollbar class="rail__scroll">
        <div class="rail__pad">
          <AgentPanel :profiles="agents" :loading="agentsLoading" />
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
.rail__pane {
  min-height: 0;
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
