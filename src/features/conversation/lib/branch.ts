/**
 * 纯函数：会话树（ADR-0008）的画布模型。
 *
 * 不碰 Vue、不碰 IPC。注意与 `shared/lib/tree.ts` 的区别：那个是**知识图谱**的节点树
 * （`parent_id` 平铺挂树），这个是**会话**的树（后端投影出的 `SessionNode.children`
 * 嵌套结构）——两棵不同的树，别混用。
 *
 * 投影本身在 Rust（`chat::tree`，可单测）；这里只把它的结果转成画布要的形状：
 * 分支键集合（判「这个键是不是一条分支」）+ 轮信息表（画布卡片与右栏正文取内容）。
 *
 * **分支不落卡片**：一张卡 = 一轮对话，支线就是它的轮卡串成的链——与主干同一种卡。
 * 分支本身（层级、分叉点、折叠状态）不上屏，靠链的位置与分叉的连线表达。
 */

import type { DocBlock, SessionNode, StepCall, TurnStep } from "../../../shared/types";

/** 主干在画布上的键（后端投影里主干节点的 `id` 就是这个）。 */
export const TRUNK_ID = "trunk";


/** 一轮的展示信息。 */
export interface TurnInfo {
  /** 轮卡片键：`br_1#t5`。 */
  id: string;
  /** 所属分支键。 */
  branch: string;
  /** 用户这一轮说的话。 */
  user: string | null;
  /** 模型回复。 */
  reply: string | null;
  /** 结束原因（completed / aborted / …）；没有 turn/end 则 null。 */
  end: string | null;
  /** 结束细节（aborted 的原因、error 的文本）。 */
  endDetail: string | null;
  /** 本轮最后一个事件的 seq（从这一轮分叉时的分叉点）。 */
  seqEnd: number | null;
  /** 步明细（思考 + 工具调用；主干轮与支线轮都给，见 `turnBlocks`）。 */
  steps: TurnStep[];
}

export interface BranchModel {
  /** 分支键集合（主干在内）——只用来判「这个键是不是一条分支」。 */
  branches: Set<string>;
  /** 轮信息：画布卡片与右栏正文都从这里取。 */
  turns: Map<string, TurnInfo>;
}

/** 节点是分支还是轮。 */
function isBranchNode(node: SessionNode): boolean {
  return node.kind === "branch";
}

/** 模型里所有分支节点（深度优先，主干在前）。 */
export function flattenBranches(root: SessionNode | null): SessionNode[] {
  const out: SessionNode[] = [];
  const walk = (node: SessionNode): void => {
    if (isBranchNode(node)) out.push(node);
    for (const child of node.children) walk(child);
  };
  if (root) walk(root);
  return out;
}

/** 按 id 找一条分支；找不到返回 null。 */
function findBranch(root: SessionNode | null, id: string): SessionNode | null {
  return flattenBranches(root).find((node) => node.id === id) ?? null;
}

/**
 * 某条分支的**父分支**键（挂在主干下 → [`TRUNK_ID`]）。
 *
 * 注意父节点可能是**轮**（子分支挂在分叉那一轮下，ADR-0008 决策 3），
 * 所以这里往上找的是最近的**分支**祖先，而不是直接父节点。
 */
export function branchParentId(root: SessionNode | null, id: string): string | null {
  if (!root) return null;
  const walk = (node: SessionNode, enclosing: string | null): string | null => {
    if (node.kind === "branch" && node.id === id) return enclosing;
    const next = node.kind === "branch" ? node.id : enclosing;
    for (const child of node.children) {
      const hit = walk(child, next);
      if (hit !== null) return hit;
    }
    return null;
  };
  return walk(root, null);
}

/** 某个节点所在的分支键（分支节点即自身；轮节点是它所在的分支）。 */
export function branchOfNode(node: SessionNode): string {
  return node.kind === "branch" ? node.id : node.branch;
}

/** 一条分支**自己的**轮（不含子分支的轮）。 */
function turnsOfBranch(root: SessionNode | null, id: string): SessionNode[] {
  const branch = findBranch(root, id);
  if (!branch) return [];
  return branch.children.filter((child) => child.kind === "turn");
}

/** 把后端的会话树转成画布模型。 */
export function buildBranchModel(root: SessionNode | null): BranchModel {
  const branches = new Set<string>();
  const turns = new Map<string, TurnInfo>();
  if (!root) return { branches, turns };

  const walk = (node: SessionNode): void => {
    if (node.kind === "branch") {
      branches.add(node.id);
    } else {
      turns.set(node.id, {
        id: node.id,
        branch: node.branch,
        user: node.user,
        reply: node.reply,
        end: node.end,
        endDetail: node.end_detail,
        seqEnd: node.seq_end,
        steps: node.steps,
      });
    }
    for (const child of node.children) walk(child);
  };
  walk(root);

  return { branches, turns };
}

/** 画布键还原成发送用的分支 id（`trunk` → 主干 `null`）。 */
export function branchToParam(id: string): string | null {
  return id === TRUNK_ID ? null : id;
}

/** 一轮压成一行预览（卡片上扫读）。 */
export function previewOf(text: string | null, limit = 46): string | null {
  if (!text) return null;
  const flat = text.replace(/\s+/g, " ").trim();
  if (!flat) return null;
  return flat.length > limit ? `${flat.slice(0, limit)}…` : flat;
}

/**
 * 正在生成的正文压成一行预览：留**尾部**（给最新的那句，而不是开头）。
 *
 * 与 [`previewOf`] 差在留哪一头：已完成的轮看开头就够（知道这轮谈了什么），
 * 生成中的轮看尾部才知道它「写到哪了」——这正是占位卡要说的那件事。
 */
export function livePreviewOf(text: string, limit = 120): string | null {
  const flat = text.replace(/\s+/g, " ").trim();
  if (!flat) return null;
  return flat.length > limit ? `…${flat.slice(-limit)}` : flat;
}

/**
 * 选中节点的对话内容（右栏正文块）：**永远只给一轮**。
 *
 * - 选中的是**轮** → 就这一轮（用户那句 + 模型回复，外加结束状态不对时的一句说明）；
 * - 选中的是**分支** → 这条分支**最新的一轮**。分支在画布上没有卡，这个键只在
 *   刚开出来的空支线、折叠后回落到父分支这两种时候成为选中项；空支线没有轮，
 *   右栏就是空态。
 *
 * 右栏不铺开整条分支：要看哪一轮，点那一轮的卡片。
 */
export function turnBlocks(root: SessionNode | null, selectedId: string | null): DocBlock[] {
  if (!root || !selectedId) return [];
  const turn = turnOfSelection(root, selectedId);
  return turn ? blocksOfTurn(turn) : [];
}

/** 选中键 → 那一轮：轮键即自身；分支键（含主干）取它最新的一轮；找不到给 null。 */
function turnOfSelection(root: SessionNode, selectedId: string): SessionNode | null {
  if (selectedId !== TRUNK_ID && !findBranch(root, selectedId)) {
    return flattenTurns(root).find((node) => node.id === selectedId) ?? null;
  }
  const own = turnsOfBranch(root, selectedId);
  return own.length ? own[own.length - 1] : null;
}

/** 一轮 → 正文块（用户那句 / 中间几步 / 回复 / 结束状态说明）。 */
function blocksOfTurn(turn: SessionNode): DocBlock[] {
  const branchId = turn.branch;
  // 块的标题只留给「没跑完 / 没有正文」这类状态；谁说的、属于哪条支线都不写文字
  // （分支名与分支 id 都不上屏）。
  const out: DocBlock[] = [];
  if (turn.user) {
    out.push({
      id: `${turn.id}-u`,
      role: "user",
      title: "",
      markdown: turn.user,
      branch: branchId === TRUNK_ID ? null : branchId,
    });
  }
  // 中间那几步（思考 + 工具调用）折在「你问的」与正文之间——主干轮与支线轮一视同仁：
  // 生成期本来就实时显示它们（`chat://activity`），跑完就抹掉会前后不一
  out.push(...stepBlocks(turn));
  if (turn.reply) {
    out.push({
      id: `${turn.id}-a`,
      role: "assistant",
      title: "",
      markdown: turn.reply,
      branch: branchId === TRUNK_ID ? null : branchId,
    });
  }
  // 结束状态不是「正常完成」时说一句——空回复 + 中断/出错最容易被误读成「没反应」
  if (turn.end && turn.end !== "completed") {
    const detail = turn.end_detail ? `（${turn.end_detail}）` : "";
    out.push({
      id: `${turn.id}-end`,
      role: "assistant",
      title: "这一轮没跑完",
      markdown: `结束于 \`${turn.end}\`${detail}`,
      branch: branchId === TRUNK_ID ? null : branchId,
      error: `这一轮结束于 ${turn.end}${detail}`,
    });
  } else if (!turn.reply) {
    out.push({
      id: `${turn.id}-empty`,
      role: "assistant",
      title: "这一轮没有正文",
      markdown: "（模型没有产出正文）",
      branch: branchId === TRUNK_ID ? null : branchId,
      error: "这一轮没有正文",
    });
  }
  return out;
}

/** 模型里所有轮节点（深度优先）。 */
export function flattenTurns(root: SessionNode | null): SessionNode[] {
  const out: SessionNode[] = [];
  const walk = (node: SessionNode): void => {
    if (node.kind === "turn") out.push(node);
    for (const child of node.children) walk(child);
  };
  if (root) walk(root);
  return out;
}

/**
 * 一轮中间那几步的折叠块（思考 / 工具调用）——**主干轮与支线轮一视同仁**。
 *
 * 曾经只给支线轮（「中间的工具往返不是给人读的」）；现在生成期本来就实时显示
 * 思考与工具（`chat://activity`），跑完就抹掉会前后不一——保留，但收着：
 * 折叠态一行一条，不占正文的位置。形态对齐 dsh / zcode：折叠态一行
 * （名字 + 一行摘要），点开就地展开全文。
 */
function stepBlocks(turn: SessionNode): DocBlock[] {
  const out: DocBlock[] = [];
  const branch = turn.branch === TRUNK_ID ? null : turn.branch;
  for (const step of turn.steps) {
    if (step.thinking) {
      out.push({
        id: `${turn.id}-s${step.step}-think`,
        role: "assistant",
        title: "",
        markdown: step.thinking,
        branch,
        fold: { label: "思考", summary: previewOf(step.thinking, 72), raw: true },
      });
    }
    step.calls.forEach((call, index) => {
      out.push({
        id: `${turn.id}-s${step.step}-c${index}`,
        role: "assistant",
        title: "",
        markdown: callText(call),
        branch,
        fold: {
          label: `工具 ${call.name}${call.error ? "（失败）" : ""}`,
          summary: previewOf(call.arguments, 72),
          raw: true,
        },
      });
    });
  }
  return out;
}

/** 展开后的工具块正文：参数 + 结果（纯文本，原样排）。 */
function callText(call: StepCall): string {
  const result = call.result === null ? "（没有回来：这一轮中断了）" : call.result;
  return `参数：${call.arguments || "（空）"}\n\n结果：${result}`;
}
