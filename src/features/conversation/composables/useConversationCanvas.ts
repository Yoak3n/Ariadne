/**
 * 会话画布的**几何与视图模型**：把会话树（分支 + 轮）算成 Vue Flow 的节点/边。
 *
 * 从 `ConversationCanvas.vue` 拆出来——那个文件曾把「算什么」（树 → 画布模型、
 * 路径高亮）与「画什么」（模板 + 样式）混在一起，533 行超了硬限。
 * 这里只做前一半，不碰模板。
 *
 * 数据来自后端投影（`learning_session_turns`，ADR-0008）：两种节点同一条树，
 * 卡片内容（轮的用户消息 / 模型回复 / 结束状态）也在投影里，不再读前端内存。
 *
 * **画布上只有一种卡：轮卡**（一张卡 = 一轮对话）。分支不落卡片——支线就是它的
 * 轮卡串成的链，层级靠列的位置与「从某一轮岔出去」的连线表达。
 */

import { computed, type ComputedRef } from "vue";

import type { TurnCardData } from "../lib/turn-card-data";
import {
  buildBranchModel,
  durationText,
  flattenBranches,
  flattenTurns,
  livePreviewOf,
  previewOf,
  TRUNK_ID,
} from "../lib/branch";
import type { SessionNode, TurnStep } from "../../../shared/types";
import { phaseTarget, phaseText, type SectionPhase } from "../lib/phase";
import {
  COL_GAP,
  conversationLayout,
  hasTurns,
  nextBranchCol,
  ROW_GAP,
  type Placed,
} from "../lib/conversation-layout";

/** 卡片尺寸（布局与 `fit()` 共用，改一处即可）。 */
export const CARD_W = 208;
export const CARD_H = 96;

/**
 * 画布上那块**占位卡**的 id：空树时说明「第一节长在这里」，生成中时就是那张
 * 「正在生成」的虚线卡。
 *
 * 它占的就是下一轮会出现的那一格——空会话时这一格是「第一节」，生成中时是
 * 「正在到达的那一轮」。它只是占位，不参与任何业务（点它不切分支，见
 * `onNodeClick` 的守卫）。
 */
export const GHOST_ID = "__ghost__";

/** 画布节点（Vue Flow 认的结构）。 */
export interface FlowNodeLike {
  id: string;
  type: "turn";
  position: { x: number; y: number };
  data: TurnCardData;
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
  /** 出口手柄（`chain` = 往下接下一轮；`fork`/`fork-l` = 往右/往左分出支线）。 */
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
  /**
   * 布局包围盒（`fit()` 用）：宽高是**跨度**（max − min），最小坐标单列——
   * 左侧支线的 x 是负的，适配时要把位移补给它们（见 `useCanvasViewport`）。
   */
  box: ComputedRef<{ minX: number; minY: number; width: number; height: number }>;
  /** 选中节点所在的分支键（主干 = `trunk`）。 */
  selectedBranch: ComputedRef<string>;
  /** 这条分支在会话树里存不存在（卡上的 `creator_branch` 可能是老库留下的悬空引用）。 */
  hasBranch: (id: string) => boolean;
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
  /** 正在跑的那一轮落在哪条支线（null = 主干）：占位卡要落在这一条上。 */
  pendingBranch: string | null;
  /** 正在跑的那一轮里你问的那句（主干的学习轮没有）。 */
  pendingUser: string | null;
  /** 正在生成期间用户在翻看别的卡片（右栏不跟实时输出，选中照常生效）。 */
  reviewing: boolean;
  /**
   * 正在**原地重试**的那张主干轮卡 id（null = 没有）。
   *
   * 与 `busy` 一起用：这张卡就地显示成生成中，不再额外放一张占位卡——
   * 重试续跑的是同一轮，画布上不该多出一格。
   */
  retryingTurn: string | null;
}

/** 由会话树算出画布模型（`input` 传 getter，保持响应式）。 */
export function useConversationCanvas(
  input: () => ConversationCanvasInput,
): ConversationCanvasModel {
  const model = computed(() => buildBranchModel(input().tree));
  const selectedId = computed(() => input().selected ?? TRUNK_ID);

  /**
   * 最近一条主干轮 + 它是否失败。
   *
   * 「重试本节」只给这一张卡：重试跑的是当前这一节，历史失败卡不能把别节的
   * 生成再跑一遍（后端也会再验一次「最近一条主干轮是否失败」）。
   */
  const lastTrunkTurn = computed<{ id: string; failed: boolean } | null>(() => {
    let last: { id: string; failed: boolean } | null = null;
    for (const turn of model.value.turns.values()) {
      if (turn.branch !== TRUNK_ID) continue;
      last = { id: turn.id, failed: turnFailed(turn) };
    }
    return last;
  });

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
    // 最近一条主干轮失败期间，所有卡都收起「分支」入口（不只失败卡自己）：
    // 失败轮后面只要追加支线事件，那一轮就无法原地续跑。
    const trunkFailed = lastTrunkTurn.value?.failed ?? false;
    // 布局只给轮定位（分支不落卡片），这里 1:1 出轮卡
    for (const p of layout.value) {
      const turn = model.value.turns.get(p.id);
      if (!turn) continue;
      // 跟着实时输出时：已在画布上的卡退成路径态；用户在翻看别的卡时，
      // 选中照常落在被点的那张上（生成继续在后台跑）
      const liveVisible = input().busy && !input().reviewing;
      const active = selectedId.value === p.id && !liveVisible;
      // 原地重试：失败卡就地变成生成中（同一轮续跑），不新占一格
      const data: TurnCardData =
        p.id === input().retryingTurn
          ? generatingTurn(
              input().streaming,
              input().phase,
              null,
              null,
              !input().reviewing,
            )
          : {
              user: previewOf(turn.user, 64),
              reply: previewOf(turn.reply, 64),
              end: turn.end,
              endDetail: turn.endDetail,
              active,
              onPath: pathIds.value.has(p.id) && !active,
              branch: turn.branch,
              seqEnd: turn.seqEnd,
              duration: turn.durationMs !== null ? durationText(turn.durationMs) : null,
              trunk: turn.branch === TRUNK_ID,
              // 中间几步的入口（主干轮与支线轮都给，见 TurnCard 的 stepsHint）
              steps: turn.steps.length,
              tools: toolCount(turn.steps),
              retryable:
                !input().busy &&
                turn.branch === TRUNK_ID &&
                lastTrunkTurn.value?.id === p.id &&
                lastTrunkTurn.value.failed,
              branchable: !input().busy && !trunkFailed,
            };
      list.push(flowNode(p.id, p.x, p.y, data));
    }

    // 一轮都还没有：在下一格放虚线占位，说明「第一节会长在这里」。
    // 正在生成一轮时换成**生成中**的占位：新卡片从发出去那一刻就存在，
    // 就落在它将来落库的那一格（支线里问的，就落在支线那一列）。
    // 原地重试不占新格：那一格就是失败卡自己。
    const turns = flattenTurns(input().tree);
    if (!input().retryingTurn && (input().busy || turns.length === 0)) {
      const spot = pendingSpot.value;
      const data = input().busy
        ? generatingTurn(
            input().streaming,
            input().phase,
            input().pendingBranch,
            input().pendingUser,
            !input().reviewing,
          )
        : emptyTurn();
      list.push(flowNode(GHOST_ID, spot.x, spot.y, data));
    }
    return list;
  });

  /**
   * 生成中的占位卡挂在谁下面：这条支线的最后一轮（链），或它分叉那一轮（叉）。
   *
   * 空会话（一轮都没有）没有可挂的——占位卡自己站在主干第一格。
   */
  const pendingAnchor = computed<{ from: string; handle: "chain" | "fork" } | null>(() => {
    const branch = input().pendingBranch ?? TRUNK_ID;
    const node = flattenBranches(input().tree).find((b) => b.id === branch);
    const own = node?.children.filter((c) => c.kind === "turn") ?? [];
    const last = own[own.length - 1];
    if (last) return { from: last.id, handle: "chain" };
    // 还没有轮（空支线）：从它分叉的那一轮横着出来
    const parentId = parents.value.get(branch);
    if (parentId && model.value.turns.has(parentId)) return { from: parentId, handle: "fork" };
    return null;
  });

  /**
   * 占位卡落在哪一格：**就是新卡片将要落库的那一格**。
   *
   * 行 = 这条链的**下一个链内序号**（与 `conversationLayout` 同一口径，不用全局轮号）：
   * 有轮的支线接在最后一轮下一行，空支线从分叉行的下一行开始。
   * 列 = 在跑的那条支线：有轮就与最后一轮同列；空支线按布局的同一规则先算出它占哪一列
   * （主干交替 / 支线外扩 + 就近空列）——卡片一到原地换人，不搬家。
   */
  const pendingSpot = computed<{ x: number; y: number }>(() => {
    const anchor = pendingAnchor.value;
    const at = anchor ? layout.value.find((p) => p.id === anchor.from) : undefined;
    // 空会话没有锚：第一轮会长在第 1 行（主干从 1 起排）
    if (!anchor || !at) return { x: 0, y: CARD_H + ROW_GAP };
    const y = (at.row + 1) * (CARD_H + ROW_GAP);
    if (anchor.handle === "chain") return { x: at.x, y };
    // 空支线：它将是那个分叉轮的**下一条**支线（顺序 = 已有「有轮的」兄弟数）
    const siblings =
      flattenTurns(input().tree)
        .find((turn) => turn.id === anchor.from)
        ?.children.filter((child) => child.kind === "branch" && hasTurns(child)).length ?? 0;
    const used = new Set<number>([0, ...layout.value.map((p) => p.col)]);
    const lane = nextBranchCol(at.col, siblings, used);
    return { x: lane * (CARD_W + COL_GAP), y };
  });

  /**
   * 画布的边（两种节点都在链上，分支节点不参与——它没有卡）：
   * - **链**：一条分支（含主干）的轮按轮号往下连成一条线（主干竖着长的样子）；
   * - **叉**：某一轮岔出的支线，从那一轮横着连到支线的**第一张轮卡**。
   *
   * 空支线（还没有轮）连不出来，也就不占画布；「空会话就岔出去」的支线（挂在
   * 分支节点下，见 ADR-0008 决策 3）没有可连的起点，同样先不画线。
   */
  const edges = computed<FlowEdgeLike[]>(() => {
    const out: FlowEdgeLike[] = [];
    const push = (
      source: string,
      target: string,
      handle: "chain" | "fork" | "fork-l",
    ): void => {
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
    /** 支线在父轮的左边还是右边（按同一份坐标判，左支线用左边的出手柄）。 */
    const forkHandle = (fromId: string, toId: string): "fork" | "fork-l" => {
      const from = layout.value.find((p) => p.id === fromId);
      const to = layout.value.find((p) => p.id === toId);
      return from && to && to.x < from.x ? "fork-l" : "fork";
    };
    const walk = (node: SessionNode): void => {
      if (node.kind === "branch") {
        const turns = node.children.filter((c) => c.kind === "turn");
        for (let i = 1; i < turns.length; i += 1) push(turns[i - 1].id, turns[i].id, "chain");
      } else {
        for (const child of node.children) {
          const first = child.children.find((c) => c.kind === "turn");
          if (first) push(node.id, first.id, forkHandle(node.id, first.id));
        }
      }
      for (const child of node.children) walk(child);
    };
    const tree = input().tree;
    if (tree) walk(tree);
    // 生成中的占位卡接在它将来落库的位置上：从锚点（这条支线的最后一轮 / 分叉那一轮）
    // 连到占位卡——卡片一到就原地换人，链与叉都不变
    const anchor = pendingAnchor.value;
    if (input().busy && anchor) {
      const handle =
        anchor.handle === "chain"
          ? "chain"
          : forkHandle(anchor.from, GHOST_ID) === "fork-l"
            ? "fork-l"
            : "fork";
      push(anchor.from, GHOST_ID, handle);
    }
    return out;
  });

  return {
    nodes,
    edges,
    count: computed(() => nodes.value.length),
    branchCount: computed(() => Math.max(0, flattenBranches(input().tree).length - 1)),
    // 包围盒**从节点算**而不是取布局的 width/height：布局不知道占位卡片，
    // 漏掉它会导致适配时把占位卡挤出可视区。最小坐标单列：左支线的 x 是负的。
    hasBranch: (id: string) => model.value.branches.has(id),
    box: computed(() => {
      let minX = 0;
      let minY = 0;
      let maxX = 0;
      let maxY = 0;
      for (const n of nodes.value) {
        minX = Math.min(minX, n.position.x);
        minY = Math.min(minY, n.position.y);
        maxX = Math.max(maxX, n.position.x);
        maxY = Math.max(maxY, n.position.y);
      }
      return { minX, minY, width: maxX - minX, height: maxY - minY };
    }),
    selectedBranch,
  };
}

/** 一轮的工具调用总数（入口行「N 步 · M 次工具」的 M）。 */
function toolCount(steps: TurnStep[]): number {
  return steps.reduce((count, step) => count + step.calls.length, 0);
}

/** 统一的画布节点构造（只有轮卡一种）。 */
function flowNode(id: string, x: number, y: number, data: TurnCardData): FlowNodeLike {
  return {
    id,
    type: "turn",
    position: { x, y },
    data,
    draggable: false,
    selectable: false,
    connectable: false,
    style: { width: `${CARD_W}px`, height: `${CARD_H}px` },
  };
}

/**
 * 生成中的占位轮卡片：**新卡片从发出去那一刻就存在**。
 *
 * - 收束阶段没有正文可给（它产的是摘要不是教学正文），卡上给「在收哪一层」——
 *   与右栏进度条同一份措辞（[`phaseText`] / [`phaseTarget`]）；
 * - 支线里问的，`user` 就是你问的那句，`reply` 是正在到达的正文（尾部一段）。
 */
function generatingTurn(
  streaming: string,
  phase: SectionPhase | null,
  branch: string | null,
  user: string | null,
  active: boolean,
): TurnCardData {
  const body =
    phase?.stage === "converge"
      ? `正在收束：${phaseTarget(phase)}`
      : (livePreviewOf(streaming) ?? "正在准备本节…");
  const key = branch ?? TRUNK_ID;
  return {
    user: previewOf(user, 64),
    reply: body,
    status: phaseText(phase),
    end: null,
    endDetail: null,
    // 正读着实时输出时就是这一张；用户翻看别的卡时它只保留「生成中」的样式
    active,
    onPath: false,
    branch: key,
    seqEnd: null,
    // 时长要等这一轮结束（投影带回来）才有，生成中不给
    duration: null,
    trunk: key === TRUNK_ID,
    // 生成中还没有步明细可数（它正是要产生步明细的那一轮）
    steps: 0,
    tools: 0,
    retryable: false,
    branchable: false,
    generating: true,
  };
}

/** 空会话的占位轮卡：这一格就是第一节将出现的位置（虚线，不参与业务）。 */
function emptyTurn(): TurnCardData {
  return {
    user: "第一节会长在这里",
    reply: "当前这一节会自动开讲；之后分支会挂在某一轮下",
    end: null,
    endDetail: null,
    active: false,
    onPath: false,
    branch: TRUNK_ID,
    seqEnd: null,
    duration: null,
    trunk: true,
    steps: 0,
    tools: 0,
    retryable: false,
    branchable: false,
    ghost: true,
  };
}

/**
 * 一轮是否生成失败：没正常完成，或完成了却没有一个字正文。
 *
 * 与后端 `last_trunk_turn_failed` 同一口径；前端只用来决定按钮出不出现，
 * 真正的放行/拒绝在后端。
 */
function turnFailed(turn: { end: string | null; reply: string | null }): boolean {
  if (turn.end === null) return true;
  if (turn.end !== "completed") return true;
  return !(turn.reply ?? "").trim();
}
