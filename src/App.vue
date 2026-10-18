<script setup lang="ts">
/**
 * 根组件：装配 + **应用外壳**（app shell）。
 *
 * 布局只有两块：**顶栏 + 主区**。
 *
 * 为什么砍掉原来那条最左导航条、也不再让左右栏常驻：
 * 那套「导航条 2.6rem + 左栏 19rem + 右栏 24rem」的固定占用是 **733px**，
 * 1440 窗口下主区只剩 707px——而画布视图要 ≥900px 才看得清，
 * 所以画布**永远**是挤的，正文也动辄折行。现在：
 *
 * 1. 视图切换移到顶栏，用**文字标签**（原来靠「话 / 图 / 树 / 讲」四个单字，
 *    必须悬停才知道是什么）；
 * 2. 左右两栏改成**互斥的覆盖式抽屉**，默认全关：同一时刻最多开一个，
 *    且**浮在主区之上**而不是挤压它——画布不再因为开侧栏而变窄；
 * 3. 主区因此拿到整个窗口宽度（1440 下 ≈1400px）。
 *
 * 信息归属（每类信息只有一个「家」，这是「找不到东西」的解法）：
 * - 顶栏：环境（领域 / 视图切换 / 抽屉与基准开关）
 * - 左抽屉：知识树（定位）
 * - 主区：对话 / 知识图谱 / 会话树 / 费曼检查（四个都不适合挤在侧栏里）
 * - 右抽屉：术语 / 卡片 / 来源 / 待补 / 信号 / 回收站 / 概览 / 可用 agent
 *
 * 取数在 `app/useLearningState.ts`，各功能的状态在 `features/<功能>/composables/`；
 * 这里只做装配与布局，不放业务逻辑。
 */

import {
  NConfigProvider,
  darkTheme,
  dateZhCN,
  useOsTheme,
  zhCN,
} from "naive-ui";
import { computed, defineAsyncComponent, onMounted, onUnmounted, ref, useTemplateRef } from "vue";

import CheckPanel from "./features/check/components/CheckPanel.vue";
import ResearchPanel from "./features/research/components/ResearchPanel.vue";
import AppHeader from "./app/components/AppHeader.vue";
import Drawer from "./app/components/Drawer.vue";
import NavRail from "./features/state/components/NavRail.vue";
import StateRail from "./features/state/components/StateRail.vue";
import { useLearningState } from "./app/useLearningState";
import type { CenterView } from "./app/views";
import type { NodeAction } from "./shared/types";

/**
 * 画布与基准都**异步加载**：它们带着 Vue Flow 与合成负载（2000 块 / 2000 节点），
 * 是重家伙，不该进首屏 chunk（实测剥出去能显著压低冷启动，设计 5.10 的 <2s 预算）。
 */
const BenchPanel = defineAsyncComponent(() => import("./dev/bench/BenchPanel.vue"));
const ConversationCanvas = defineAsyncComponent(
  () => import("./features/conversation/components/ConversationCanvas.vue"),
);
const GraphCanvas = defineAsyncComponent(() => import("./features/graph/components/GraphCanvas.vue"));

const {
  domains,
  current,
  snapshot,
  trash,
  loading,
  error,
  sessionTree,
  selected,
  chatting,
  streaming,
  activity,
  pendingBranch,
  pendingUser,
  phase,
  sediment,
  warning,
  converge,
  nextSection,
  checkRunning,
  checkReport,
  init,
  select,
  runNodeAction,
  runCardAction,
  restore,
  resolveEntry,
  focusNode,
  openBranchAt,
  foldBranch,
  termCard,
  runCheck,
  refresh,
  send,
  askTerm,
} = useLearningState();

onMounted(init);

/** 承载量基准（设计 5.10 的 spike）——顶栏开关，与主视图互斥显示。 */
const showBench = ref(false);

/**
 * 抽屉：`null` = 全关；同一时刻最多开一个（互斥）。
 *
 * 互斥而不是「各自独立开关」，是因为两个都开就回到了挤压主区的老问题；
 * 抽屉是覆盖式的，两个同时开会互相盖住，不如直接互斥。
 */
type DrawerSide = "left" | "right" | null;
const drawer = ref<DrawerSide>(null);

function toggleDrawer(side: Exclude<DrawerSide, null>): void {
  drawer.value = drawer.value === side ? null : side;
}

/** Esc 关抽屉（覆盖式浮层必须能一键退出）。 */
function onKeydown(e: KeyboardEvent): void {
  if (e.key === "Escape" && drawer.value) drawer.value = null;
}
onMounted(() => window.addEventListener("keydown", onKeydown));
onUnmounted(() => window.removeEventListener("keydown", onKeydown));

/** 主区视图。 */
const view = ref<CenterView>("conversation");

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
  // 换视图时收起抽屉：抽屉是「看一眼就走」的，留着会挡住新视图
  drawer.value = null;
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

/** 左抽屉里点节点后收起抽屉，把地方还给主区。 */
function locateFromDrawer(id: string): void {
  locateNode(id);
  drawer.value = null;
}

/**
 * 图谱里双击节点 = 拿这个概念去问（线②的术语追问，与正文 chip 同一个口子）。
 *
 * 先切回对话视图再问：回答长在那边的右栏里，不切过去就是「点了没反应」。
 */
async function askFromCanvas(label: string): Promise<void> {
  showBench.value = false;
  view.value = "conversation";
  await askTerm(label);
}

/** 右抽屉术语表里点一行：收起抽屉（覆盖式浮层挡着主区）再问同一个口子。 */
async function askFromDrawer(term: string): Promise<void> {
  drawer.value = null;
  await askFromCanvas(term);
}

/**
 * 节点动作收口：「开始学习」的支线在对话视图里展开，先切过去再执行；
 * 其余动作留在原地。
 */
async function onNodeAction(a: NodeAction): Promise<void> {
  if (a.kind === "learn") {
    showBench.value = false;
    view.value = "conversation";
  }
  await runNodeAction(a);
}
</script>

<template>
  <NConfigProvider :theme="theme" :locale="zhCN" :date-locale="dateZhCN">
    <div class="app">
      <header class="app__header">
        <AppHeader
          :view="view"
          :domains="domains"
          :current="current"
          :show-bench="showBench"
          :drawer="drawer"
          @pick="pickView"
          @select="select"
          @toggle-bench="showBench = !showBench"
          @toggle-drawer="toggleDrawer"
        />
      </header>

      <div class="app__body">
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
              @action="onNodeAction"
              @ask="askFromCanvas"
            />

            <CheckPanel
              v-else-if="view === 'check'"
              :nodes="snapshot.nodes"
              :initial-node="selectedNode"
              :running="checkRunning"
              :report="checkReport"
              @check="runCheck"
            />

            <ResearchPanel
              v-else-if="view === 'research'"
              :default-domain="current"
              @finished="refresh()"
            />
            <ConversationCanvas
              v-else
              :tree="sessionTree"
              :selected="selected"
              :busy="chatting"
              :streaming="streaming"
              :activity="activity"
              :pending-branch="pendingBranch"
              :pending-user="pendingUser"
              :phase="phase"
              :terms="snapshot.terms"
              :sediment="sediment"
              :warning="warning"
              :converge="converge"
              :term-card="termCard"
              @focus="focusNode"
              @open="openBranchAt"
              @fold="foldBranch"
              @send="send"
              @ask="askTerm"
              @branch="(parent, forkSeq) => openBranchAt(parent, forkSeq)"
              @next="nextSection"
            />
          </template>
        </main>

        <!-- 覆盖式抽屉：浮在主区之上，不挤压它。点遮罩或按 Esc 关闭。 -->
        <Drawer
          v-if="snapshot"
          side="left"
          :open="drawer === 'left'"
          title="知识树"
          @close="drawer = null"
        >
          <NavRail
            :nodes="snapshot.nodes"
            :selected="selectedNode"
            @node-action="onNodeAction"
            @node-select="(id) => (selectedNode = id)"
            @node-locate="locateFromDrawer"
          />
        </Drawer>

        <Drawer
          v-if="snapshot"
          side="right"
          :open="drawer === 'right'"
          title="状态细节"
          @close="drawer = null"
        >
          <StateRail
            :overview="snapshot.overview"
            :cards-by-reason="snapshot.cards_by_reason"
            :terms="snapshot.terms"
            :sources="snapshot.sources"
            :cards="snapshot.cards"
            :signals="snapshot.signals"
            :entries="snapshot.path_entries"
            :nodes="snapshot.nodes"
            :trash="trash"
            @card-action="runCardAction"
            @restore="restore"
            @resolve="resolveEntry"
            @term-pick="askFromDrawer"
          />
        </Drawer>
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
  background: var(--bg-soft);
  border-bottom: 1px solid var(--line);
  flex: 0 0 auto;
}
.app__body {
  display: flex;
  flex: 1;
  min-height: 0;
  /* 抽屉是绝对定位的，锚在这里 */
  position: relative;
}

/* 主区独占宽度——这是这轮重构的全部意义 */
.app__center {
  display: flex;
  flex: 1;
  flex-direction: column;
  min-width: 0;
}

.app__hint,
.app__error {
  color: var(--fg-dim);
  font-size: var(--fs-md);
  margin: var(--sp-4);
}
.app__error {
  color: var(--error);
  white-space: pre-wrap;
}
</style>
