<script setup lang="ts">
/**
 * 根组件：装配 + **应用外壳**（app shell）。
 *
 * 布局是**左侧可折叠导航栏 + 主区**：
 * - 展开默认 15rem，可拖右边缘在 12–22rem 之间调宽；收起 3.25rem（图标 + 悬停提示）；
 * - 窄窗口（<1200px）默认收起；手动开合记 localStorage；
 * - 右侧「资料」是覆盖式抽屉（缺省 30rem，可拖 20–46rem），只盖主区、不挤压它。
 *
 * 为什么不再是顶栏：顶栏把导航、课程切换、外观、抽屉开关挤在一行；
 * 侧栏能按层分组。知识树抽屉与知识地图是同一份层级数据的两套呈现，
 * 已经删掉——知识地图是唯一的课程全景，检查视图有自己的概念选择。
 *
 * 信息归属（每类信息只有一个「家」）：
 * - 侧栏：导航 / 课程切换 / 资料、外观、设置、更多
 * - 主区：学习 / 知识地图 / 讲回来 / 生成课程（各自带工具条）
 * - 右抽屉：术语 / 卡片 / 来源 / 待补 / 信号 / 回收站 / 概览
 *
 * 取数在 `app/useLearningState.ts`，各功能的状态在 `features/<功能>/composables/`；
 * 这里只做装配与布局，不放业务逻辑。
 */

import {
  NButton,
  NConfigProvider,
  dateZhCN,
  zhCN,
} from "naive-ui";
import { computed, defineAsyncComponent, onMounted, onUnmounted, ref } from "vue";

import ApprovalDialog from "./features/conversation/components/ApprovalDialog.vue";
import CheckPanel from "./features/check/components/CheckPanel.vue";
import ResearchPanel from "./features/research/components/ResearchPanel.vue";
import AppSidebar from "./app/components/AppSidebar.vue";
import CourseDeleteDialog from "./app/components/CourseDeleteDialog.vue";
import CourseDialogs from "./app/components/CourseDialogs.vue";
import Drawer from "./app/components/Drawer.vue";
import Onboarding from "./app/components/Onboarding.vue";
import SettingsModal from "./app/components/SettingsModal.vue";
import StateRail from "./features/state/components/StateRail.vue";
import { useLearningState } from "./app/useLearningState";
import { useAppearance } from "./shared/theme/useAppearance";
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
  booted,
  error,
  deleting,
  sessionTree,
  selected,
  chatting,
  streaming,
  activity,
  pendingBranch,
  pendingUser,
  reviewing,
  retryingTurn,
  phase,
  pendingApproval,
  resolveApproval,
  sediment,
  warning,
  converge,
  nextSection,
  retrySection,
  checkRunning,
  checkReport,
  init,
  select,
  deleteCourse,
  runNodeAction,
  runCardAction,
  restore,
  resolveEntry,
  focusNode,
  followLive,
  openBranchAt,
  foldBranch,
  termCard,
  runCheck,
  reload,
  send,
  askTerm,
} = useLearningState();

/** 当前课程行（删除要用行 id；`current` 只是需求名，同名课程可能有多行）。 */
const currentDomain = computed(
  () => domains.value.find((domain) => domain.name === current.value) ?? null,
);

/** 右栏抬头显示 agent 推断的课程名；`current` 仍是稳定键（需求提示词）。 */
const currentTitle = computed(() => currentDomain.value?.title ?? current.value);

/** 删除入口的忙碌态：上课 / 检查 / 删除中都不让点。 */
const deleteBusy = computed(
  () => chatting.value || checkRunning.value || deleting.value,
);

/** 同名课程总数；>1 时删除只删这一行、保留共用文件。 */
const duplicateCount = computed(() => {
  const domain = currentDomain.value;
  return domain ? domains.value.filter((d) => d.name === domain.name).length : 0;
});

onMounted(init);

/** 承载量基准（设计 5.10 的 spike）——侧栏「更多」里的开发工具。 */
const showBench = ref(false);

/** 应用内模型设置（侧栏「设置」；首次使用走 Onboarding 同一套表单）。 */
const showSettings = ref(false);

/** 删除课程确认弹窗。 */
const showDeleteCourse = ref(false);
const deleteCourseError = ref<string | null>(null);

/** 打开删除确认；忙碌时也打开，让弹窗说清为什么按钮是灰的。 */
function requestDeleteCourse(): void {
  if (!currentDomain.value) return;
  deleteCourseError.value = deleteBusy.value
    ? "正在上课或检查，结束之后再删课程"
    : null;
  showDeleteCourse.value = true;
}

/** 确认删除：错误留在弹窗里，成功才关。 */
async function onDeleteCourse(): Promise<void> {
  const domain = currentDomain.value;
  if (!domain) return;
  deleteCourseError.value = null;
  try {
    await deleteCourse(domain);
    showDeleteCourse.value = false;
  } catch (e) {
    deleteCourseError.value = String(e);
  }
}

/** 课程级弹窗（调整 / 重开）：开关在弹窗组里，App 只负责刷新。 */
const courseDialogs = ref<InstanceType<typeof CourseDialogs> | null>(null);

/** 修订应用 / 重开完成后刷新（会话树可能清空，domain 也可能换）。 */
async function onRevisionDone(): Promise<void> {
  await reload(current.value ?? undefined);
}

/** 右侧「资料」抽屉（覆盖式，只盖主区）。 */
const detailsOpen = ref(false);

function toggleDetails(): void {
  detailsOpen.value = !detailsOpen.value;
}

/** Esc 关抽屉（覆盖式浮层必须能一键退出）。 */
function onKeydown(e: KeyboardEvent): void {
  if (e.key === "Escape" && detailsOpen.value) detailsOpen.value = false;
}

/** 侧栏开合：默认窄窗收起；手动切换后记住，不再跟随窗口。 */
const SIDEBAR_KEY = "ariadne.sidebar.collapsed";

function initialSidebarCollapsed(): boolean {
  try {
    const stored = localStorage.getItem(SIDEBAR_KEY);
    if (stored === "1") return true;
    if (stored === "0") return false;
  } catch {
    // 存储不可用：按窗口宽度给默认值
  }
  return typeof window !== "undefined" && window.innerWidth < 1200;
}

const sidebarCollapsed = ref(initialSidebarCollapsed());

function toggleSidebar(): void {
  sidebarCollapsed.value = !sidebarCollapsed.value;
  try {
    localStorage.setItem(SIDEBAR_KEY, sidebarCollapsed.value ? "1" : "0");
  } catch {
    // 记不住就记不住，不阻塞
  }
}

/** 用户还没手动选过开合时，跟随窗口宽度。 */
function onResize(): void {
  try {
    if (localStorage.getItem(SIDEBAR_KEY) !== null) return;
  } catch {
    return;
  }
  sidebarCollapsed.value = window.innerWidth < 1200;
}

onMounted(() => {
  window.addEventListener("keydown", onKeydown);
  window.addEventListener("resize", onResize);
});
onUnmounted(() => {
  window.removeEventListener("keydown", onKeydown);
  window.removeEventListener("resize", onResize);
});

/** 主区视图。 */
const view = ref<CenterView>("conversation");

/** 首屏空库：没有任何课程时走首次使用流程，而不是显示错误 / 「还没有学习状态」。 */
const firstRun = computed(
  () => booted.value && !error.value && domains.value.length === 0 && !snapshot.value,
);

/** 首次使用生成完成：重新取领域并显式选中新课程。 */
async function onCourseReady(domain: string): Promise<void> {
  await reload(domain);
}

/** 研究线跑完：成功时切到新课程；失败也刷新一次，别让界面停在旧状态。 */
async function onResearchFinished(domain: string, ok: boolean): Promise<void> {
  if (ok) await reload(domain);
  else await reload();
}

/** 跟随应用内选择（跟随系统 / 浅色 / 深色 + 配色），不再是只能跟系统。 */
const { theme, themeOverrides } = useAppearance();

/** 当前章节：路径位置指向的图谱节点（会话右栏抬头用）。 */
const currentSection = computed(() => {
  const snap = snapshot.value;
  if (!snap?.current_node_id) return null;
  return snap.nodes.find((n) => n.id === snap.current_node_id)?.label ?? null;
});

function pickView(v: CenterView): void {
  view.value = v;
  showBench.value = false;
  // 换视图时收起抽屉：抽屉是「看一眼就走」的，留着会挡住新视图
  detailsOpen.value = false;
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
  detailsOpen.value = false;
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
  <NConfigProvider :theme="theme" :theme-overrides="themeOverrides" :locale="zhCN" :date-locale="dateZhCN">
    <div class="app">
      <AppSidebar
        v-if="snapshot"
        :view="view"
        :domains="domains"
        :current="current"
        :details-open="detailsOpen"
        :show-bench="showBench"
        :collapsed="sidebarCollapsed"
        :busy="deleteBusy"
        @pick="pickView"
        @select="select"
        @requestRevise="courseDialogs?.requestRevise()"
        @requestRestart="courseDialogs?.requestRestart()"
        @requestDelete="requestDeleteCourse"
        @toggleDetails="toggleDetails"
        @toggleSettings="showSettings = true"
        @toggleBench="showBench = !showBench"
        @toggleReload="reload()"
        @toggleCollapse="toggleSidebar"
      />

      <div class="app__main">
        <div class="app__body">
          <p v-if="!booted" class="app__placeholder">读取中…</p>
          <Onboarding
            v-else-if="firstRun"
            @ready="onCourseReady"
            @reload="reload()"
          />
          <div v-else-if="error" class="app__error">
            <span class="app__error-text">{{ error }}</span>
            <div class="app__error-actions">
              <NButton size="small" quaternary @click="reload()">重新读取</NButton>
              <NButton size="small" quaternary @click="showSettings = true">模型设置</NButton>
              <NButton
                v-if="!snapshot && currentDomain"
                size="small"
                quaternary
                type="error"
                @click="requestDeleteCourse"
              >
                删除这门课
              </NButton>
            </div>
          </div>
          <p v-else-if="!snapshot" class="app__placeholder">还没有学习状态。</p>

          <main v-else class="app__center">
            <BenchPanel v-if="showBench" :terms="snapshot.terms" />
            <GraphCanvas
              v-else-if="view === 'graph'"
              :nodes="snapshot.nodes"
              :edges="snapshot.edges"
              @action="onNodeAction"
              @ask="askFromCanvas"
            />

            <CheckPanel
              v-else-if="view === 'check'"
              :nodes="snapshot.nodes"
              :running="checkRunning"
              :report="checkReport"
              @check="runCheck"
            />

            <ResearchPanel
              v-else-if="view === 'research'"
              :default-domain="current"
              @finished="onResearchFinished"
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
              :reviewing="reviewing"
              :retrying-turn="retryingTurn"
              :phase="phase"
              :terms="snapshot.terms"
              :sediment="sediment"
              :warning="warning"
              :converge="converge"
              :term-card="termCard"
              :domain="currentTitle"
              :section="currentSection"
              @focus="(id) => focusNode(id, true)"
              @open="openBranchAt"
              @fold="foldBranch"
              @send="send"
              @ask="askTerm"
              @branch="(parent, forkSeq) => openBranchAt(parent, forkSeq)"
              @next="nextSection"
              @retry="retrySection"
              @live="followLive"
            />
          </main>

          <!-- 覆盖式抽屉：浮在主区之上，不挤压它。点遮罩或按 Esc 关闭。 -->
          <Drawer
            v-if="snapshot"
            side="right"
            :open="detailsOpen"
            title="资料"
            @close="detailsOpen = false"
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

      <SettingsModal v-model:show="showSettings" />
      <CourseDialogs
        ref="courseDialogs"
        :current-domain="currentDomain"
        :current="current"
        :current-title="currentTitle"
        :busy="deleteBusy"
        @done="onRevisionDone"
      />
      <CourseDeleteDialog
        v-model:show="showDeleteCourse"
        :domain="currentDomain"
        :overview="snapshot?.overview ?? null"
        :duplicate-count="duplicateCount"
        :busy="deleteBusy"
        :error="deleteCourseError"
        @confirm="onDeleteCourse"
      />
      <ApprovalDialog :prompt="pendingApproval" @resolve="resolveApproval" />
    </div>
  </NConfigProvider>
</template>

<style scoped>
.app {
  display: flex;
  height: 100vh;
}

/* 主区列：侧栏之外的整个宽度 */
.app__main {
  display: flex;
  flex: 1;
  flex-direction: column;
  min-height: 0;
  min-width: 0;
}
.app__body {
  display: flex;
  flex: 1;
  min-height: 0;
  /* 抽屉是绝对定位的，锚在主区（不含侧栏） */
  position: relative;
}

.app__center {
  display: flex;
  flex: 1;
  flex-direction: column;
  min-width: 0;
}

.app__placeholder {
  align-items: center;
  color: var(--fg-dim);
  display: flex;
  flex: 1;
  font-size: var(--fs-md);
  justify-content: center;
  margin: 0;
}

.app__error {
  align-items: flex-start;
  box-sizing: border-box;
  color: var(--error);
  display: flex;
  flex: 1;
  flex-direction: column;
  gap: var(--sp-2);
  justify-content: center;
  margin: 0 auto;
  max-width: 48rem;
  padding: var(--sp-6);
  width: 100%;
}
.app__error-text {
  white-space: pre-wrap;
}
.app__error-actions {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}
</style>
