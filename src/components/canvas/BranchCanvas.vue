<script setup lang="ts">
/**
 * 会话树画布（线②支线）：支线是**岔路**，岔路就该是画布上的树。
 *
 * 列表能表达「有哪些支线」，表达不了「谁挂在谁下面、在第几轮分岔」——
 * 而这正是支线机制的全部意义（追问不污染主干）。所以这里用导图：
 * 主干在左，支线往右长，嵌套支线继续往右。
 *
 * 侧栏保留开/折叠两个表单：折叠要写一句话摘要（唯一回流主干的东西），
 * 表单塞不进卡片。点卡片 = 切成「下一轮说在哪儿」。
 */

import { VueFlow, useVueFlow } from "@vue-flow/core";
import "@vue-flow/core/dist/style.css";
import "@vue-flow/core/dist/theme-default.css";
import { NTag } from "naive-ui";
import { computed, nextTick, onBeforeUnmount, onMounted, useTemplateRef, watch } from "vue";

import BranchCard, { type BranchCardData } from "./BranchCard.vue";
import BranchPanel from "../BranchPanel.vue";
import { buildBranchModel, trunkToNull, TRUNK_ID } from "../../lib/branch";
import { tidyLayout } from "../../lib/mindmap";
import type { BranchNode } from "../../types";

const props = defineProps<{
  tree: BranchNode | null;
  /** 下一轮说在哪条支线（null = 主干）。 */
  active: string | null;
  busy: boolean;
  /** 当前正在说的支线标签（顶栏显示用）。 */
  activeLabel?: string | null;
}>();

const emit = defineEmits<{
  focus: [id: string | null];
  open: [label: string, parent: string | null];
  fold: [id: string, summary: string];
}>();

const CARD_W = 200;
const { setViewport } = useVueFlow();
const stageEl = useTemplateRef<HTMLElement>("stage");

const layout = computed(() =>
  tidyLayout(
    buildBranchModel(props.tree).roots,
    { gapX: CARD_W + 56, gapY: 78 },
  ),
);
const cards = computed(() => buildBranchModel(props.tree).cards);

const flowNodes = computed(() =>
  layout.value.list.map((p) => {
    const card = cards.value.get(p.id);
    const data: BranchCardData = {
      title: card?.title ?? p.id,
      trunk: p.id === TRUNK_ID,
      closed: card?.closed ?? false,
      live: card?.live ?? true,
      active: props.active === trunkToNull(p.id),
      forkSeq: card?.forkSeq ?? 0,
    };
    return {
      id: p.id,
      type: "branch",
      position: { x: p.x, y: p.y },
      data,
      draggable: false,
      selectable: false,
      connectable: false,
    };
  }),
);

/** 主干 → 支线的连线（呈现树骨架，始终实线）。 */
const flowEdges = computed(() =>
  layout.value.list
    .filter((p) => p.parent)
    .map((p) => ({
      id: `be-${p.parent}-${p.id}`,
      source: p.parent as string,
      target: p.id,
      type: "smoothstep",
      style: { stroke: "var(--line)", strokeWidth: 1.4 },
    })),
);

/** 布局包围盒 → 视口（同 `GraphCanvas`：纯几何，不依赖渲染出来的节点）。 */
function fit(): void {
  const el = stageEl.value;
  const l = layout.value;
  if (!el || !l.count) return;
  const w = el.clientWidth || 800;
  const h = el.clientHeight || 400;
  const pad = 40;
  const zoom = Math.max(0.2, Math.min(w / (l.width + CARD_W + pad * 2), h / (l.height + pad * 2), 1.1));
  setViewport({
    zoom,
    x: w / 2 - ((l.width + CARD_W) / 2) * zoom,
    y: h / 2 - (l.height / 2) * zoom,
  });
}

function pick(id: string): void {
  emit("focus", trunkToNull(id));
}

let ro: ResizeObserver | null = null;
/** 是否已经自动适配过一次窗口。 */
let fitted = false;

/**
 * 会话树是异步读的：挂载那刻 `tree` 还是 null，`fit()` 会因 `count === 0` 返回。
 * 不在这里补一次，画布就永远停在默认视口——实测后果是卡片被留在左上角，
 * 看上去像"卡片被压扁了"（其实只是没适配）。
 */
watch(
  () => layout.value.count,
  (n) => {
    if (n > 0 && !fitted) {
      fitted = true;
      void nextTick(fit);
    }
  },
);

onMounted(() => {
  if (stageEl.value && typeof ResizeObserver !== "undefined") {
    ro = new ResizeObserver(fit);
    ro.observe(stageEl.value);
  }
  requestAnimationFrame(() => {
    if (layout.value.count) {
      fitted = true;
      fit();
    }
  });
});
onBeforeUnmount(() => ro?.disconnect());

defineExpose({ fit });
</script>

<template>
  <div class="wrap">
    <div class="wrap__col">
      <div class="bar">
        <NTag size="tiny" :bordered="false">
          {{ props.active === null ? "下一轮说在主干" : `下一轮说在 ${props.activeLabel ?? props.active}` }}
        </NTag>
        <span class="bar__hint">
          支线 {{ Math.max(0, layout.count - 1) }} 条 · 点卡片切换在哪儿说话，折叠要写摘要（摘要才回流主干）
        </span>
        <span class="bar__sp" />
        <button class="bar__btn" @click="fit">适应窗口</button>
      </div>

      <div ref="stage" class="stage">
        <VueFlow
          :nodes="flowNodes"
          :edges="flowEdges"
          :min-zoom="0.2"
          :max-zoom="2"
          :nodes-draggable="false"
          :nodes-connectable="false"
          :elements-selectable="false"
          :zoom-on-double-click="false"
          :prevent-scrolling="true"
          class="flow"
          @node-click="(e) => pick(String(e.node.id))"
        >
          <template #node-branch="cardProps">
            <BranchCard v-bind="cardProps" />
          </template>
        </VueFlow>

        <p v-if="layout.count <= 1" class="empty">
          还没有支线。追问跑偏时开一条，主干就不会被带跑——
          对话留在支线里，只有折叠时写的一句话摘要回流主干。
        </p>
      </div>
    </div>

    <aside class="side">
      <BranchPanel
        :tree="tree"
        :active="active"
        :busy="busy"
        @focus="(id) => emit('focus', id)"
        @open="(label, parent) => emit('open', label, parent)"
        @fold="(id, summary) => emit('fold', id, summary)"
      />
    </aside>
  </div>
</template>

<style scoped>
.wrap {
  display: flex;
  flex: 1;
  min-height: 0;
}
.wrap__col {
  display: flex;
  flex: 1;
  flex-direction: column;
  min-width: 0;
}
.bar {
  align-items: center;
  border-bottom: 1px solid var(--line);
  display: flex;
  gap: 0.4rem;
  padding: 0.35rem 0.5rem;
}
.bar__hint {
  color: var(--fg-dim);
  font-size: 0.72rem;
}
.bar__sp {
  flex: 1;
}
.bar__btn {
  background: none;
  border: none;
  color: var(--accent);
  cursor: pointer;
  font-size: 0.75rem;
}
.stage {
  background: var(--bg);
  flex: 1;
  min-height: 0;
  position: relative;
}
.flow {
  height: 100%;
  width: 100%;
}
.empty {
  color: var(--fg-dim);
  font-size: 0.76rem;
  left: 1rem;
  margin: 0;
  max-width: 22rem;
  position: absolute;
  top: 3rem;
}
.side {
  border-left: 1px solid var(--line);
  overflow: auto;
  padding: 0.5rem;
  width: 300px;
}
</style>
