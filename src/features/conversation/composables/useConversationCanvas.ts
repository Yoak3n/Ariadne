/**
 * 会话画布的**几何与视图模型**：把会话树 + 消息算成 Vue Flow 的节点/边。
 *
 * 从 `ConversationCanvas.vue` 拆出来——那个文件曾把「算什么」（树 → 画布模型、
 * 轮次区间、路径高亮）与「画什么」（模板 + 样式）混在一起，533 行超了硬限。
 * 这里只做前一半，不碰模板。
 */

import { computed, type ComputedRef } from "vue";

import type { BranchCardData } from "../components/BranchCard.vue";
import { buildBranchModel, TRUNK_ID, type TurnRange } from "../lib/branch";
import { tidyLayout } from "../../../shared/lib/mindmap";
import type { BranchNode, ChatMessage } from "../../../shared/types";

/** 卡片尺寸（布局与 `fit()` 共用，改一处即可）。 */
export const CARD_W = 208;
export const CARD_H = 96;

/**
 * 「会长出支线的地方」那块占位卡片的 id。
 *
 * 没有任何支线时，画布上只有一个孤零零的主干卡，右边一大片空白什么都不说。
 * 放一块虚线占位卡在主干右边——**正是第一条支线会出现的位置**——空白就变成了
 * 一句说明。它只是占位，不参与任何业务（点它不切分支，见 `onNodeClick` 的守卫）。
 */
export const GHOST_ID = "__ghost__";

/** 后端 id → 画布键（主干为 `trunk`）。 */
export function keyOf(id: string | null): string {
  return id ?? TRUNK_ID;
}

/** 按 id 在会话树里找一条支线（主干不在树里，返回 null）。 */
export function findNode(root: BranchNode | null, id: string | null): BranchNode | null {
  if (!id) return null;
  if (root?.id === id) return root;
  for (const child of root?.children ?? []) {
    const hit = findNode(child, id);
    if (hit) return hit;
  }
  return null;
}

/** 画布节点（Vue Flow 认的结构）。 */
export interface FlowNodeLike {
  id: string;
  type: string;
  position: { x: number; y: number };
  data: BranchCardData;
  draggable: boolean;
  selectable: boolean;
  connectable: boolean;
  style: { width: string; height: string };
}

/** 画布边。 */
export interface FlowEdgeLike {
  id: string;
  source: string;
  target: string;
  type: string;
  style: { stroke: string; strokeWidth: number };
}

export interface ConversationCanvasModel {
  nodes: ComputedRef<FlowNodeLike[]>;
  edges: ComputedRef<FlowEdgeLike[]>;
  /** 树节点总数（含主干）。 */
  count: ComputedRef<number>;
  /** 布局包围盒（`fit()` 用）。 */
  box: ComputedRef<{ width: number; height: number }>;
  /** 选中分支的全局 id（`null` = 主干）。 */
  selectedId: ComputedRef<string | null>;
  /** 选中分支的显示名。 */
  selectedLabel: ComputedRef<string>;
  /** 选中分支的轮数。 */
  selectedTurns: ComputedRef<number>;
}

export interface ConversationCanvasInput {
  tree: BranchNode | null;
  messages: ChatMessage[];
  active: string | null;
  branchLabels: Record<string, string>;
}

/** 由会话树 + 消息算出画布模型（`input` 传 getter，保持响应式）。 */
export function useConversationCanvas(
  input: () => ConversationCanvasInput,
): ConversationCanvasModel {
  const selectedId = computed(() => input().active);
  const selectedKey = computed(() => keyOf(input().active));

  /** 画布键 → 那段对话。 */
  function messagesOf(key: string): ChatMessage[] {
    return input().messages.filter((m) => keyOf(m.branch ?? null) === key);
  }

  /** 分支键 → 全局轮次区间。 */
  const ranges = computed<Map<string, TurnRange>>(() => {
    const out = new Map<string, TurnRange>();
    input().messages.forEach((m, i) => {
      const key = keyOf(m.branch ?? null);
      const cur = out.get(key);
      if (cur) cur.to = i + 1;
      else out.set(key, { from: i + 1, to: i + 1 });
    });
    return out;
  });

  /** 从根到选中分支的路径（高亮：一眼看出当前对话挂在哪儿）。 */
  const pathKeys = computed(() => {
    const keys = new Set<string>([selectedKey.value]);
    let cursor = findNode(input().tree, input().active);
    while (cursor?.parent) {
      keys.add(cursor.parent);
      cursor = findNode(input().tree, cursor.parent);
    }
    keys.add(TRUNK_ID);
    return keys;
  });

  const model = computed(() => buildBranchModel(input().tree));

  const layout = computed(() =>
    tidyLayout(model.value.roots, { gapX: CARD_W + 64, gapY: CARD_H + 26 }),
  );

  const nodes = computed<FlowNodeLike[]>(() => {
    const list: FlowNodeLike[] = layout.value.list.map((p) => {
      const card = model.value.cards.get(p.id);
      const mine = messagesOf(p.id);
      const last = mine.length ? mine[mine.length - 1] : null;
      const text = last?.text.replace(/\s+/g, " ").trim() ?? "";
      const data: BranchCardData = {
        title: card?.title ?? p.id,
        trunk: p.id === TRUNK_ID,
        closed: card?.closed ?? false,
        live: card?.live ?? true,
        active: selectedKey.value === p.id,
        forkSeq: card?.forkSeq ?? 0,
        turns: mine.filter((m) => m.role === "user").length,
        preview: text ? (text.length > 46 ? `${text.slice(0, 46)}…` : text) : null,
        range: ranges.value.get(p.id) ?? null,
        onPath: pathKeys.value.has(p.id),
      };
      return {
        id: p.id,
        type: "branch",
        position: { x: p.x, y: p.y },
        data,
        draggable: false,
        selectable: false,
        connectable: false,
        style: { width: `${CARD_W}px`, height: `${CARD_H}px` },
      };
    });

    // 一条支线都还没有：在主干右侧放虚线占位，说明「支线会长在这里」。
    if (layout.value.count <= 1) {
      list.push({
        id: GHOST_ID,
        type: "branch",
        position: { x: CARD_W + 64, y: 0 },
        data: {
          title: "支线会长在这里",
          trunk: false,
          closed: false,
          live: true,
          active: false,
          forkSeq: 0,
          turns: 0,
          preview: "点上方「新开支线」开一条；支线里说的话不回流主干",
          range: null,
          onPath: false,
          ghost: true,
        },
        draggable: false,
        selectable: false,
        connectable: false,
        style: { width: `${CARD_W}px`, height: `${CARD_H}px` },
      });
    }
    return list;
  });

  const edges = computed<FlowEdgeLike[]>(() =>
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

  const selectedLabel = computed(() => {
    if (selectedKey.value === TRUNK_ID) return "主干";
    return input().branchLabels[selectedKey.value] ?? selectedKey.value;
  });

  const selectedTurns = computed(
    () => messagesOf(selectedKey.value).filter((m) => m.role === "user").length,
  );

  return {
    nodes,
    edges,
    count: computed(() => layout.value.count),
    // 包围盒**从节点算**而不是取布局的 width/height：布局不知道占位卡片，
    // 漏掉它会导致适配时把占位卡挤出可视区。
    box: computed(() => {
      let maxX = 0;
      let maxY = 0;
      for (const n of nodes.value) {
        maxX = Math.max(maxX, n.position.x);
        maxY = Math.max(maxY, n.position.y);
      }
      return { width: maxX, height: maxY };
    }),
    selectedId,
    selectedLabel,
    selectedTurns,
  };
}
