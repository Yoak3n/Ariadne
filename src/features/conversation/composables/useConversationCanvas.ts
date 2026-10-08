/**
 * 会话画布的**几何与视图模型**：把会话树（分支 + 轮）算成 Vue Flow 的节点/边。
 *
 * 从 `ConversationCanvas.vue` 拆出来——那个文件曾把「算什么」（树 → 画布模型、
 * 路径高亮）与「画什么」（模板 + 样式）混在一起，533 行超了硬限。
 * 这里只做前一半，不碰模板。
 *
 * 数据来自后端投影（`learning_session_turns`，ADR-0008）：两种节点同一条树，
 * 卡片内容（轮的用户消息 / 模型回复 / 结束状态）也在投影里，不再读前端内存。
 */

import { computed, type ComputedRef } from "vue";

import type { BranchCardData } from "../components/BranchCard.vue";
import type { TurnCardData } from "../components/TurnCard.vue";
import {
  buildBranchModel,
  flattenBranches,
  flattenTurns,
  previewOf,
  TRUNK_ID,
} from "../lib/branch";
import { tidyLayout } from "../../../shared/lib/mindmap";
import type { SessionNode } from "../../../shared/types";

/** 卡片尺寸（布局与 `fit()` 共用，改一处即可）。 */
export const CARD_W = 208;
export const CARD_H = 96;

/**
 * 「会长出第一轮的地方」那块占位卡片的 id。
 *
 * 会话还是空的时候，画布上只有一个孤零零的主干卡，右边一大片空白什么都不说。
 * 放一块虚线占位卡在主干右边——**正是第一轮会出现的位置**——空白就变成了一句说明。
 * 它只是占位，不参与任何业务（点它不切分支，见 `onNodeClick` 的守卫）。
 */
export const GHOST_ID = "__ghost__";

/** 画布节点（Vue Flow 认的结构）。 */
export interface FlowNodeLike {
  id: string;
  type: string;
  position: { x: number; y: number };
  data: BranchCardData | TurnCardData;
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
  /** 画布节点总数（含主干与占位卡）。 */
  count: ComputedRef<number>;
  /** 支线条数（不含主干）。 */
  branchCount: ComputedRef<number>;
  /** 布局包围盒（`fit()` 用）。 */
  box: ComputedRef<{ width: number; height: number }>;
  /** 选中节点所在的分支键（主干 = `trunk`）。 */
  selectedBranch: ComputedRef<string>;
  /** 选中节点所在分支的显示名（主干 / 支线标签）。 */
  selectedLabel: ComputedRef<string>;
  /** 选中分支自己的轮数。 */
  selectedTurns: ComputedRef<number>;
}

export interface ConversationCanvasInput {
  tree: SessionNode | null;
  /** 选中的节点键（分支键或轮键）。 */
  selected: string | null;
  branchLabels: Record<string, string>;
}

/** 由会话树算出画布模型（`input` 传 getter，保持响应式）。 */
export function useConversationCanvas(
  input: () => ConversationCanvasInput,
): ConversationCanvasModel {
  const model = computed(() => buildBranchModel(input().tree));
  const selectedId = computed(() => input().selected ?? TRUNK_ID);

  /** 选中节点所在的分支键（轮归到它的分支）。 */
  const selectedBranch = computed<string>(() => {
    const id = selectedId.value;
    if (model.value.branches.has(id)) return id;
    return model.value.turns.get(id)?.branch ?? TRUNK_ID;
  });

  /** 节点 → 父节点（高亮路径用；投影里是嵌套结构，这里摊平一层索引）。 */
  const parents = computed<Map<string, string>>(() => {
    const out = new Map<string, string>();
    const walk = (node: SessionNode): void => {
      for (const child of node.children) {
        out.set(child.id, node.id);
        walk(child);
      }
    };
    const tree = input().tree;
    if (tree) walk(tree);
    return out;
  });

  /** 从根到选中节点的路径（高亮：一眼看出当前在哪条链上）。 */
  const pathIds = computed(() => {
    const ids = new Set<string>();
    let cursor: string | undefined = selectedId.value;
    while (cursor) {
      ids.add(cursor);
      cursor = parents.value.get(cursor);
    }
    ids.add(TRUNK_ID);
    return ids;
  });

  const layout = computed(() =>
    tidyLayout(model.value.roots, { gapX: CARD_W + 64, gapY: CARD_H + 26 }),
  );

  const nodes = computed<FlowNodeLike[]>(() => {
    const list: FlowNodeLike[] = [];
    for (const p of layout.value.list) {
      const active = selectedId.value === p.id;
      const onPath = pathIds.value.has(p.id) && !active;
      const branch = model.value.branches.get(p.id);
      const turn = model.value.turns.get(p.id);
      if (branch) {
        const data: BranchCardData = {
          title: branch.title,
          trunk: p.id === TRUNK_ID,
          closed: branch.closed,
          live: branch.live,
          active,
          forkSeq: branch.forkSeq,
          turns: branch.turns,
          preview: previewOf(branch.preview),
          onPath,
        };
        list.push(flowNode(p.id, "branch", p.x, p.y, data));
      } else if (turn) {
        const data: TurnCardData = {
          user: previewOf(turn.user, 64),
          reply: previewOf(turn.reply, 64),
          end: turn.end,
          endDetail: turn.endDetail,
          hasUser: turn.user !== null,
          active,
          onPath,
        };
        list.push(flowNode(p.id, "turn", p.x, p.y, data));
      }
    }

    // 一轮都还没有：在主干右侧放虚线占位，说明「第一轮 + 支线会长在这里」。
    if (flattenTurns(input().tree).length === 0) {
      list.push(
        flowNode(GHOST_ID, "branch", CARD_W + 64, 0, {
          title: "第一轮会长在这里",
          trunk: false,
          closed: false,
          live: true,
          active: false,
          forkSeq: 0,
          turns: 0,
          preview: "在下面说一句；之后支线会挂在某一轮下",
          onPath: false,
          ghost: true,
        } satisfies BranchCardData),
      );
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
    const id = selectedBranch.value;
    if (id === TRUNK_ID) return "主干";
    return input().branchLabels[id] ?? model.value.branches.get(id)?.title ?? id;
  });

  const selectedTurns = computed(() => model.value.branches.get(selectedBranch.value)?.turns ?? 0);

  return {
    nodes,
    edges,
    count: computed(() => nodes.value.length),
    branchCount: computed(() => Math.max(0, flattenBranches(input().tree).length - 1)),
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
    selectedBranch,
    selectedLabel,
    selectedTurns,
  };
}

/** 统一的画布节点构造（两种卡只差 `type` 与 `data`）。 */
function flowNode(
  id: string,
  type: "branch" | "turn",
  x: number,
  y: number,
  data: BranchCardData | TurnCardData,
): FlowNodeLike {
  return {
    id,
    type,
    position: { x, y },
    data,
    draggable: false,
    selectable: false,
    connectable: false,
    style: { width: `${CARD_W}px`, height: `${CARD_H}px` },
  };
}
