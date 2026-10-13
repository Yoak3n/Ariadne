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
  livePreviewOf,
  previewOf,
  TRUNK_ID,
} from "../lib/branch";
import type { SessionNode, TurnStep } from "../../../shared/types";
import { phaseTarget, phaseText, type SectionPhase } from "../lib/phase";
import { conversationLayout, ROW_GAP, type Placed } from "../lib/conversation-layout";

/** 卡片尺寸（布局与 `fit()` 共用，改一处即可）。 */
export const CARD_W = 208;
export const CARD_H = 96;

/**
 * 画布上那块**占位卡**的 id：空树时说明「第一轮长在这里」，生成中时就是那张
 * 「正在生成」的虚线卡。
 *
 * 会话还是空的时候，画布上只有一个孤零零的主干卡，右边一大片空白什么都不说。
 * 放一块虚线卡在主干右边——**正是第一轮会出现的位置**——空白就变成了一句说明。
 * 它只是占位，不参与任何业务（点它不切分支，见 `onNodeClick` 的守卫）。
 */
export const GHOST_ID = "__ghost__";

/** 画布节点（Vue Flow 认的结构）。 */
export interface FlowNodeLike {
  id: string;
  type: "branch" | "turn";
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
  /** 出口手柄（`chain` = 往下接下一轮；`fork` = 往右分出支线）。 */
  sourceHandle: string;
  /** 入口手柄（轮从顶入、支线从左入）。 */
  targetHandle: string;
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
  /** 选中项是否是某一轮（不是整条分支）。 */
  selectedIsTurn: ComputedRef<boolean>;
  /** 选中分支自己的轮数。 */
  selectedTurns: ComputedRef<number>;
}

export interface ConversationCanvasInput {
  tree: SessionNode | null;
  /** 选中的节点键（分支键或轮键）。 */
  selected: string | null;
  /** 正在生成一轮（长耗时）：画布上放一张虚线占位卡，说明卡长在哪儿。 */
  busy: boolean;
  /** 正在到达的正文（占位卡上给最新一段）。 */
  streaming: string;
  /** 换节阶段（收束到第几层 / 开始生成）——占位卡的状态行与右栏同源。 */
  phase: SectionPhase | null;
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

  /** 竖向树干布局（主干竖着长、支线往右岔）；知识图谱才用 XMind 式横向布局。 */
  const layout = computed<Placed[]>(() =>
    conversationLayout(input().tree, { cardW: CARD_W, cardH: CARD_H }),
  );

  const nodes = computed<FlowNodeLike[]>(() => {
    const list: FlowNodeLike[] = [];
    for (const p of layout.value) {
      const active = selectedId.value === p.id;
      const onPath = pathIds.value.has(p.id) && !active;
      // 主干不落卡片：它靠主线轮卡片自己的样式区分（见 TurnCard.vue 的 `tcard--trunk`），
      // 也不再有「主干」字样——第一张卡就是第一轮
      if (p.id === TRUNK_ID) continue;
      const branch = model.value.branches.get(p.id);
      const turn = model.value.turns.get(p.id);
      if (branch) {
        const data: BranchCardData = {
          title: branch.title,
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
          active,
          onPath,
          branch: turn.branch,
          seqEnd: turn.seqEnd,
          trunk: turn.branch === TRUNK_ID,
          // 中间几步的入口（支线轮才显示，见 TurnCard 的 stepsHint）
          steps: turn.steps.length,
          tools: toolCount(turn.steps),
        };
        list.push(flowNode(p.id, "turn", p.x, p.y, data));
      }
    }

    // 一轮都还没有：在主干下面放虚线占位，说明「第一节 + 支线会长在这里」。
    // 正在生成第一轮时换成**生成中**的占位：这一格马上就有内容，不能再是一片空白。
    const turns = flattenTurns(input().tree);
    if (input().busy) {
      const spot = nextTurnSpot(layout.value, turns);
      list.push(
        flowNode(
          GHOST_ID,
          "turn",
          spot.x,
          spot.y,
          generatingTurn(input().streaming, input().phase),
        ),
      );
    } else if (turns.length === 0) {
      list.push(
        flowNode(GHOST_ID, "branch", 0, CARD_H + ROW_GAP, {
          title: "第一节会长在这里",
          closed: false,
          live: true,
          active: false,
          forkSeq: 0,
          turns: 0,
          preview: "当前这一节会自动开讲；之后分支会挂在某一轮下",
          onPath: false,
          ghost: true,
        } satisfies BranchCardData),
      );
    }
    return list;
  });

  /**
   * 画布的边：
   * - **链**：一条分支（含主干）的轮按轮号往下连成一条线（主干竖着长的样子）；
   *   分支节点（含主干卡）先连自己的第一轮；
   * - **叉**：某一轮岔出的支线从那一轮横着出去（未定位的支线从分支节点出去）。
   */
  const edges = computed<FlowEdgeLike[]>(() => {
    const out: FlowEdgeLike[] = [];
    const push = (source: string, target: string, handle: "chain" | "fork"): void => {
      out.push({
        id: `be-${source}-${target}`,
        source,
        target,
        sourceHandle: handle,
        targetHandle: "in",
        type: "smoothstep",
        style: { stroke: "var(--line)", strokeWidth: 1.4 },
      });
    };
    const walk = (node: SessionNode): void => {
      if (node.kind === "branch") {
        const turns = node.children.filter((c) => c.kind === "turn");
        // 主干不落卡片：它的第一轮就是线的起点，不再有「主干 → 第一轮」这条边
        if (turns[0] && node.id !== TRUNK_ID) push(node.id, turns[0].id, "chain");
        for (let i = 1; i < turns.length; i += 1) push(turns[i - 1].id, turns[i].id, "chain");
        for (const child of node.children) {
          if (child.kind === "branch") push(node.id, child.id, "fork");
        }
      } else {
        for (const child of node.children) push(node.id, child.id, "fork");
      }
      for (const child of node.children) walk(child);
    };
    const tree = input().tree;
    if (tree) walk(tree);
    // 生成中的占位卡也接在链上：让人看见「下一张卡就从这里往下长」
    const trunkTurns = flattenTurns(tree).filter((turn) => turn.branch === TRUNK_ID);
    const last = trunkTurns[trunkTurns.length - 1];
    if (input().busy && last) push(last.id, GHOST_ID, "chain");
    return out;
  });

  const selectedTurns = computed(() => model.value.branches.get(selectedBranch.value)?.turns ?? 0);

  /** 选中的是不是**某一轮**（而不是整条分支/主干）——右栏据此显示「只看这一轮」。 */
  const selectedIsTurn = computed(() => {
    const id = selectedId.value;
    return id !== TRUNK_ID && !model.value.branches.has(id) && model.value.turns.has(id);
  });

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
    selectedTurns,
    selectedIsTurn,
  };
}

/** 一轮的工具调用总数（入口行「N 步 · M 次工具」的 M）。 */
function toolCount(steps: TurnStep[]): number {
  return steps.reduce((count, step) => count + step.calls.length, 0);
}

/** 统一的画布节点构造（两种卡只差 `type` 与 `data`）。 */function flowNode(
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

/**
 * 下一张主干轮卡片的位置：**就是占位卡该坐的那一格**。
 *
 * 没有轮时是主干预留位（第一轮的行），有轮时接在最后一张主干轮的下方——
 * 与 `conversationLayout` 的「行 = 轮号」同一口径，所以卡片真出现时占位卡原地换人，
 * 不会跳一格。
 */
function nextTurnSpot(placed: Placed[], turns: SessionNode[]): { x: number; y: number } {
  const trunkTurns = turns.filter((turn) => turn.branch === TRUNK_ID);
  const last = trunkTurns[trunkTurns.length - 1];
  const at = last ? placed.find((item) => item.id === last.id) : undefined;
  return at ? { x: at.x, y: at.y + CARD_H + ROW_GAP } : { x: 0, y: CARD_H + ROW_GAP };
}

/**
 * 生成中的占位轮卡片。
 *
 * 收束阶段没有正文可给（它产的是摘要不是教学正文），所以卡上给的是
 * 「在收哪一层」——与右栏进度条同一份措辞（[`phaseText`] / [`phaseTarget`]）。
 */
function generatingTurn(streaming: string, phase: SectionPhase | null): TurnCardData {
  const body =
    phase?.stage === "converge"
      ? `正在收束：${phaseTarget(phase)}`
      : (livePreviewOf(streaming) ?? "正在准备本节…");
  return {
    user: null,
    reply: body,
    status: phaseText(phase),
    end: null,
    endDetail: null,
    active: false,
    onPath: false,
    branch: TRUNK_ID,
    seqEnd: null,
    trunk: true,
    // 生成中还没有步明细可数（它正是要产生步明细的那一轮）
    steps: 0,
    tools: 0,
    generating: true,
  };
}
