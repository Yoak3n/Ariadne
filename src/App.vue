<script setup lang="ts">
/**
 * 根组件：装配 + **应用外壳**（app shell）。
 *
 * 外壳按笔记类软件（Obsidian）的手感排：
 * 最左一条**导航条**（换主视图 / 开关侧栏）+ 左右两个**可收起的侧栏** + 中间主视图。
 * 全部用 flex 分配高度，**整页不滚**——滚动只发生在各栏自己内部。
 *
 * 三块内容的归属按「是什么」分，不按「有什么」堆：
 * - 左栏：知识树 + 概览（定位信息，常驻）
 * - 主区：对话 / 知识图谱 / 会话树（三个都要地方，所以是三个视图）
 * - 右栏：术语 / 卡片 / 来源 / 待补 / 信号 / 回收站（状态细节，标签页互斥）
 *
 * 取数在 `composables/useLearningState.ts`，传输在 `api/`，纯逻辑在 `lib/`；
 * 这里只做装配与布局，不放业务逻辑。
 */

import {
  NConfigProvider,
  darkTheme,
  dateZhCN,
  useOsTheme,
  zhCN,
} from "naive-ui";
import { computed, defineAsyncComponent, onMounted, ref, useTemplateRef } from "vue";

import ChatPanel from "./components/ChatPanel.vue";
import CheckPanel from "./components/CheckPanel.vue";
import AppHeader from "./components/shell/AppHeader.vue";
import NavRail from "./components/shell/NavRail.vue";
import Ribbon from "./components/shell/Ribbon.vue";
import StateRail from "./components/shell/StateRail.vue";
import { useLearningState } from "./composables/useLearningState";
import type { CenterView } from "./lib/views";

/**
 * 画布与基准都**异步加载**：它们带着 Vue Flow 与合成负载（2000 块 / 2000 节点），
 * 是重家伙，不该进首屏 chunk（实测剥出去能显著压低冷启动，设计 5.10 的 <2s 预算）。
 */
const BenchPanel = defineAsyncComponent(() => import("./components/BenchPanel.vue"));
const GraphCanvas = defineAsyncComponent(() => import("./components/canvas/GraphCanvas.vue"));
const BranchCanvas = defineAsyncComponent(() => import("./components/canvas/BranchCanvas.vue"));

const {
  effectiveDb,
  domains,
  current,
  snapshot,
  trash,
  loading,
  error,
  messages,
  chatting,
  branchTree,
  activeBranch,
  branchLabels,
  activeBranchLabel,
  calibration,
  calibrationSaving,
  checkRunning,
  checkReport,
  agentProfiles,
  agentsLoading,
  init,
  select,
  useDb,
  runNodeAction,
  runCardAction,
  restore,
  resolveEntry,
  focusBranch,
  openBranchAt,
  foldBranch,
  askAboutTerm,
  runCheck,
  saveCalibration,
  send,
} = useLearningState();

onMounted(init);

/** 承载量基准（设计 5.10 的 spike）——顶栏开关，与主视图互斥显示。 */
const showBench = ref(false);

/** 主视图 + 两个侧栏的开合（导航条控制）。 */
const view = ref<CenterView>("chat");
const leftOpen = ref(true);
const rightOpen = ref(true);

/** 左栏树里选中的节点（只影响高亮）。 */
const selectedNode = ref<string | null>(null);
/** 要图谱居中显示的概念（变化即触发）。 */
const graphFocus = ref<string | null>(null);
const graph = useTemplateRef<{ reveal: (id: string) => Promise<void> }>("graph");

/** 跟随系统的暗色主题。 */
const osTheme = useOsTheme();
const theme = computed(() => (osTheme.value === "dark" ? darkTheme : null));

function pickView(v: CenterView): void {
  view.value = v;
  showBench.value = false;
}

/**
 * 在图谱里定位一个概念：切到图谱视图并把视野挪过去。
 *
 * 先 `showBench = false` 再切视图：基准面板占着主区，不关掉就会「点了没反应」。
 */
function locateNode(id: string): void {
  selectedNode.value = id;
  showBench.value = false;
  view.value = "graph";
  if (graphFocus.value === id) void graph.value?.reveal(id);
  else graphFocus.value = id;
}

/** 画布上双击卡片 = 就这个概念开一条支线追问，然后回到对话看它。 */
async function askFromCanvas(label: string): Promise<void> {
  showBench.value = false;
  view.value = "chat";
  await askAboutTerm(label);
}
</script>

<template>
  <NConfigProvider :theme="theme" :locale="zhCN" :date-locale="dateZhCN">
    <div class="app">
      <header class="app__header">
        <AppHeader
          :domains="domains"
          :current="current"
          :db-path="effectiveDb"
          :show-bench="showBench"
          @select="select"
          @use-db="useDb"
          @toggle-bench="showBench = !showBench"
        />
      </header>

      <div class="app__body">
        <Ribbon
          :view="view"
          :left-open="leftOpen"
          :right-open="rightOpen"
          @pick="pickView"
          @toggle-left="leftOpen = !leftOpen"
          @toggle-right="rightOpen = !rightOpen"
        />

        <!-- 收起只动外框宽度，内层保持固定宽度：内容不会被挤成一条缝 -->
        <aside class="pane" :class="{ 'pane--off': !leftOpen }" style="--pane-w: 19rem">
          <div class="pane__in">
            <NavRail
              v-if="snapshot"
              :overview="snapshot.overview"
              :calibration="calibration"
              :calibration-saving="calibrationSaving"
              :cards-by-reason="snapshot.cards_by_reason"
              :nodes="snapshot.nodes"
              :selected="selectedNode"
              @node-action="runNodeAction"
              @node-select="(id) => (selectedNode = id)"
              @node-locate="locateNode"
              @calibration-save="saveCalibration"
            />
          </div>
        </aside>

        <main class="app__center">
          <p v-if="loading" class="app__hint">读取中…</p>
          <p v-else-if="error" class="app__error">{{ error }}</p>
          <p v-else-if="!snapshot" class="app__hint">还没有学习状态。</p>
          <template v-else>
            <BenchPanel v-if="showBench" :terms="snapshot.terms" />
            <GraphCanvas
              v-else-if="view === 'graph'"
              ref="graph"
              :nodes="snapshot.nodes"
              :edges="snapshot.edges"
              :focus="graphFocus"
              @action="runNodeAction"
              @ask="askFromCanvas"
            />
            <BranchCanvas
              v-else-if="view === 'tree'"
              :tree="branchTree"
              :active="activeBranch"
              :busy="chatting"
              :active-label="activeBranchLabel"
              @focus="focusBranch"
              @open="openBranchAt"
              @fold="foldBranch"
            />
            <CheckPanel
              v-else-if="view === 'check'"
              :nodes="snapshot.nodes"
              :initial-node="selectedNode"
              :running="checkRunning"
              :report="checkReport"
              @check="runCheck"
            />
            <ChatPanel
              v-else
              :messages="messages"
              :chatting="chatting"
              :active-label="activeBranchLabel"
              :branch-labels="branchLabels"
              :in-branch="activeBranch !== null"
              :terms="snapshot.terms"
              @send="send"
              @ask="askAboutTerm"
            />
          </template>
        </main>

        <aside class="pane pane--right" :class="{ 'pane--off': !rightOpen }" style="--pane-w: 24rem">
          <div class="pane__in">
            <StateRail
              v-if="snapshot"
              :terms="snapshot.terms"
              :sources="snapshot.sources"
              :cards="snapshot.cards"
              :signals="snapshot.signals"
              :entries="snapshot.path_entries"
              :nodes="snapshot.nodes"
              :trash="trash"
              :agents="agentProfiles"
              :agents-loading="agentsLoading"
              @card-action="runCardAction"
              @restore="restore"
              @resolve="resolveEntry"
            />
          </div>
        </aside>
      </div>
    </div>
  </NConfigProvider>
</template>

<style scoped>
.app {
  display: flex;
  flex-direction: column;
  height: 100vh;
}
.app__header {
  border-bottom: 1px solid var(--line);
  flex: 0 0 auto;
  min-height: 3.2rem;
  padding: 0 0.9rem;
}
.app__body {
  display: flex;
  flex: 1;
  min-height: 0;
}

.app__center {
  display: flex;
  flex: 1;
  flex-direction: column;
  min-width: 0;
}

/* 侧栏：外框宽度做动画，内层固定宽度（内容不被挤压） */
.pane {
  border-right: 1px solid var(--line);
  flex: 0 0 auto;
  min-width: 0;
  overflow: hidden;
  transition: width 0.16s ease;
  width: var(--pane-w);
}
.pane--right {
  border-left: 1px solid var(--line);
  border-right: none;
}
.pane--off {
  border-color: transparent;
  width: 0;
}
.pane__in {
  height: 100%;
  width: var(--pane-w);
}

.app__hint,
.app__error {
  margin: 1rem;
}
.app__error {
  white-space: pre-wrap;
}
</style>
