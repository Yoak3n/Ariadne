<script setup lang="ts">
/**
 * 根组件：只做装配——把状态交给各展示组件，自己不放业务逻辑。
 *
 * 取数在 `composables/useLearningState.ts`，传输在 `api/`，纯逻辑在 `lib/`。
 */

import { onMounted, ref } from "vue";

import CardList from "./components/CardList.vue";
import BenchPanel from "./components/BenchPanel.vue";
import BranchPanel from "./components/BranchPanel.vue";
import ChatPanel from "./components/ChatPanel.vue";
import DbPathInput from "./components/DbPathInput.vue";
import DomainPicker from "./components/DomainPicker.vue";
import NodeTree from "./components/NodeTree.vue";
import OverviewPanel from "./components/OverviewPanel.vue";
import PathEntryList from "./components/PathEntryList.vue";
import SignalList from "./components/SignalList.vue";
import SourceList from "./components/SourceList.vue";
import TermList from "./components/TermList.vue";
import TrashPanel from "./components/TrashPanel.vue";
import { useLearningState } from "./composables/useLearningState";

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
</script>

<template>
  <main class="app">
    <header class="app__bar">
      <h1 class="app__title">Ariadne</h1>
      <DomainPicker :domains="domains" :current="current" @select="select" />
      <DbPathInput :current="effectiveDb" @use="useDb" />
      <button class="app__bench" type="button" @click="showBench = !showBench">
        {{ showBench ? "回工作台" : "承载量基准" }}
      </button>
    </header>

    <BenchPanel v-if="showBench" :terms="snapshot?.terms ?? []" />

    <template v-else>
      <p v-if="loading" class="app__hint">读取中…</p>
      <p v-else-if="error" class="app__error">{{ error }}</p>
      <p v-else-if="!snapshot" class="app__hint">还没有学习状态。</p>

      <template v-if="snapshot">
        <OverviewPanel
          :overview="snapshot.overview"
          :calibration="snapshot.calibration_json"
        :cards-by-reason="snapshot.cards_by_reason"
      />
      <div class="app__grid">
        <div class="app__col">
          <NodeTree :nodes="snapshot.nodes" @action="runNodeAction" />
          <PathEntryList
            :entries="snapshot.path_entries"
            :nodes="snapshot.nodes"
            @resolve="resolveEntry"
          />
          <TrashPanel :trash="trash" @restore="restore" />
        </div>
        <div class="app__col">
          <SourceList :sources="snapshot.sources" />
          <TermList :terms="snapshot.terms" :sources="snapshot.sources" />
          <CardList :cards="snapshot.cards" @action="runCardAction" />
          <SignalList :signals="snapshot.signals" />
        </div>
      </div>
      <div class="app__chatline">
        <BranchPanel
          :tree="branchTree"
          :active="activeBranch"
          :busy="chatting"
          @focus="focusBranch"
          @open="openBranchAt"
          @fold="foldBranch"
        />
        <ChatPanel
          :messages="messages"
          :chatting="chatting"
          :active-label="activeBranchLabel"
          :branch-labels="branchLabels"
          :in-branch="activeBranch !== null"
          :terms="snapshot.terms"
          @send="send"
          @ask="askAboutTerm"
        />
      </div>
      </template>
    </template>
  </main>
</template>

<style>
:root {
  --bg: #f6f6f7;
  --bg-soft: #ffffff;
  --line: #dcdce0;
  --fg: #1c1c1e;
  --fg-dim: #6b6b73;
  --accent: #3b6fd4;
  --mono: ui-monospace, SFMono-Regular, Consolas, monospace;

  color: var(--fg);
  background: var(--bg);
  font-family: Inter, "Segoe UI", "Microsoft YaHei", sans-serif;
  font-size: 15px;
  line-height: 1.6;
  -webkit-font-smoothing: antialiased;
}

@media (prefers-color-scheme: dark) {
  :root {
    --bg: #1e1e21;
    --bg-soft: #26262a;
    --line: #3a3a40;
    --fg: #eaeaea;
    --fg-dim: #9a9aa2;
    --accent: #6f9dea;
  }
}

body {
  margin: 0;
}

h1 {
  font-size: 1.05rem;
  margin: 0;
}

h2 {
  font-size: 0.92rem;
  margin: 0 0 0.6rem;
}

.panel {
  background: var(--bg-soft);
  border: 1px solid var(--line);
  border-radius: 8px;
  padding: 0.85rem 1rem;
}
</style>

<style scoped>
.app {
  display: flex;
  flex-direction: column;
  gap: 0.9rem;
  padding: 1rem 1.2rem 2rem;
}

.app__bar {
  align-items: center;
  border-bottom: 1px solid var(--line);
  display: flex;
  gap: 0.8rem;
  padding-bottom: 0.7rem;
}

.app__title {
  letter-spacing: 0.02em;
}

.app__bench {
  background: var(--bg-soft);
  border: 1px solid var(--line);
  border-radius: 6px;
  color: inherit;
  cursor: pointer;
  font-size: 0.78rem;
  margin-left: auto;
  padding: 0.15em 0.7em;
}
.app__bench:hover {
  border-color: var(--accent);
  color: var(--accent);
}

.app__grid {
  display: grid;
  gap: 0.9rem;
  grid-template-columns: minmax(0, 1.2fr) minmax(0, 1fr);
}

.app__col {
  display: flex;
  flex-direction: column;
  gap: 0.9rem;
}

/* 线②：会话树管「说到哪儿」，对话管「说什么」——两块放一起才看得出关系 */
.app__chatline {
  display: grid;
  gap: 0.9rem;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1.4fr);
}

.app__hint {
  color: var(--fg-dim);
  margin: 0;
}

.app__error {
  background: color-mix(in srgb, #d64545 12%, transparent);
  border: 1px solid color-mix(in srgb, #d64545 40%, transparent);
  border-radius: 8px;
  color: inherit;
  margin: 0;
  padding: 0.7rem 0.9rem;
  white-space: pre-wrap;
}

@media (max-width: 900px) {
  .app__grid,
  .app__chatline {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
