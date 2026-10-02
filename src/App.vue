<script setup lang="ts">
/**
 * 根组件：装配 + **应用外壳**（app shell）。
 *
 * 外壳按「对话是主视图」排：固定顶栏 + 三栏，各栏独立滚动，**整页不滚**。
 * - 左栏（导航）：全景图 / 会话树 / 概览——管「说到哪儿、图长什么样」
 * - 中栏（主视图）：对话正文流——每轮正文是教学内容本体，给它最宽的位置
 * - 右栏（状态细节）：标签页切 术语 / 卡片 / 来源 / 待补 / 信号 / 回收站
 *
 * 取数在 `composables/useLearningState.ts`，传输在 `api/`，纯逻辑在 `lib/`；
 * 这里只做装配与布局，不放业务逻辑。
 */

import {
  NConfigProvider,
  NLayout,
  NLayoutContent,
  NLayoutHeader,
  NLayoutSider,
  darkTheme,
  dateZhCN,
  useOsTheme,
  zhCN,
} from "naive-ui";
import { computed, defineAsyncComponent, onMounted, ref } from "vue";

import ChatPanel from "./components/ChatPanel.vue";
import AppHeader from "./components/shell/AppHeader.vue";
import NavRail from "./components/shell/NavRail.vue";
import StateRail from "./components/shell/StateRail.vue";
import { useLearningState } from "./composables/useLearningState";

/**
 * 承载量基准**异步加载**：它带着 Vue Flow + 合成负载（2000 块 / 2000 节点），
 * 是测量工具而不是工作台的一部分——不该进首屏的 chunk。
 * 实测把它剥出去能显著压低冷启动（设计 5.10 的 <2s 预算）。
 */
const BenchPanel = defineAsyncComponent(() => import("./components/BenchPanel.vue"));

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
  send,
} = useLearningState();

onMounted(init);

/** 承载量基准（设计 5.10 的 spike）——顶栏开关，与工作台互斥显示。 */
const showBench = ref(false);

/** 跟随系统的暗色主题。 */
const osTheme = useOsTheme();
const theme = computed(() => (osTheme.value === "dark" ? darkTheme : null));
</script>

<template>
  <NConfigProvider :theme="theme" :locale="zhCN" :date-locale="dateZhCN">
    <div class="app">
      <NLayout position="absolute">
        <NLayoutHeader bordered class="app__header">
          <AppHeader
            :domains="domains"
            :current="current"
            :db-path="effectiveDb"
            :show-bench="showBench"
            @select="select"
            @use-db="useDb"
            @toggle-bench="showBench = !showBench"
          />
        </NLayoutHeader>

        <NLayout position="absolute" class="app__body" has-sider>
          <NLayoutSider bordered :width="304" :native-scrollbar="false">
            <NavRail
              v-if="snapshot"
              :overview="snapshot.overview"
              :calibration="snapshot.calibration_json"
              :cards-by-reason="snapshot.cards_by_reason"
              :nodes="snapshot.nodes"
              :entries="snapshot.path_entries"
              :tree="branchTree"
              :active-branch="activeBranch"
              :busy="chatting"
              @node-action="runNodeAction"
              @resolve="resolveEntry"
              @focus-branch="focusBranch"
              @open-branch="openBranchAt"
              @fold-branch="foldBranch"
            />
          </NLayoutSider>

          <NLayoutContent class="app__center">
            <p v-if="loading" class="app__hint">读取中…</p>
            <p v-else-if="error" class="app__error">{{ error }}</p>
            <p v-else-if="!snapshot" class="app__hint">还没有学习状态。</p>
            <template v-else>
              <BenchPanel v-if="showBench" :terms="snapshot.terms" />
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
          </NLayoutContent>

          <NLayoutSider bordered :width="392" :native-scrollbar="false">
            <StateRail
              v-if="snapshot"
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
            />
          </NLayoutSider>
        </NLayout>
      </NLayout>
    </div>
  </NConfigProvider>
</template>

<style>
/* 全局只留最必要的东西：满高、字体、等宽字体变量。

   **配色不自己维护**：下面这五个语义名一律别名到 Naive UI 的主题变量（--n-*）。
   自定义属性是惰性替换——`var(--line)` 在用到它的元素上下文里才去解析
   `var(--n-border-color)`，所以旧组件里那堆 `var(--fg-dim)` / `var(--line)` 不用改一行，
   自动跟着 NConfigProvider 的主题（含暗色）走。 */
:root {
  --mono: ui-monospace, SFMono-Regular, Consolas, "Courier New", monospace;
  --line: var(--n-border-color);
  --fg-dim: var(--n-text-color-3);
  --accent: var(--n-primary-color);
  --bg: var(--n-color-embedded);
  --bg-soft: var(--n-color);
}

html,
body {
  height: 100%;
  margin: 0;
}

body {
  font-family: Inter, "Segoe UI", "Microsoft YaHei", sans-serif;
  font-size: 14px;
  overflow: hidden; /* 整页不滚：滚动交给各栏 */
}

#app {
  height: 100%;
}
</style>

<style scoped>
.app {
  height: 100vh;
  position: relative;
}

.app__header {
  align-items: center;
  display: flex;
  height: 3.2rem;
  padding: 0 0.9rem;
}

/* 顶栏高度与它对齐（NLayoutHeader 高度是内容撑的，这里显式给） */
.app__body {
  bottom: 0;
  top: 3.2rem;
}

.app__center {
  display: flex;
  flex-direction: column;
  min-width: 0;
}

.app__hint,
.app__error {
  margin: 1rem;
}
.app__error {
  white-space: pre-wrap;
}
</style>
