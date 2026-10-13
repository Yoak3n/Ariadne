/**
 * 纯函数：会话树（ADR-0008）的画布模型。
 *
 * 不碰 Vue、不碰 IPC。注意与 `shared/lib/tree.ts` 的区别：那个是**知识图谱**的节点树
 * （`parent_id` 平铺挂树），这个是**会话**的树（后端投影出的 `SessionNode.children`
 * 嵌套结构）——两棵不同的树，别混用。
 *
 * 投影本身在 Rust（`chat::tree`，可单测）；这里只把它的结果转成画布要的形状：
 * 一种 `TreeLike`（tidy 布局只认 `id + children`），外加两张表——
 * 分支信息与轮信息，供卡片渲染与右栏取内容。
 */

import type { TreeLike } from "../../../shared/lib/mindmap";
import type { DocBlock, SessionNode, StepCall, TurnStep } from "../../../shared/types";

/** 主干在画布上的键（后端投影里主干节点的 `id` 就是这个）。 */
export const TRUNK_ID = "trunk";


/** 一条分支的展示信息。 */
export interface BranchInfo {
  /** 分支键（主干 = [`TRUNK_ID`]）。 */
  id: string;
  /** 显示名：主干为「主干」，支线为 `br_1 装饰器`。 */
  title: string;
  /** 折叠过（摘要已回流主干）；`live` 为真时它只是「折过又续上了」。 */
  closed: boolean;
  /** 还活着（没折叠过，或折叠后又续上了）。 */
  live: boolean;
  /** 分叉点（父分支 seq 空间）。 */
  forkSeq: number;
  /** 这条分支**自己的**轮数（不含子分支）。 */
  turns: number;
  /** 最近一轮用户那句（卡片上扫读；没有轮时为 null）。 */
  preview: string | null;
}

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
  /** 步明细（思考 + 工具调用；主线轮不展示，见 `threadBlocks`）。 */
  steps: TurnStep[];
}

export interface BranchModel {
  roots: TreeLike[];
  branches: Map<string, BranchInfo>;
  turns: Map<string, TurnInfo>;
}

/** 节点是分支还是轮。 */
function isBranchNode(node: SessionNode): boolean {
  return node.kind === "branch";
}

/** 一条分支是否还活着：没折叠过，或折叠后又续上了。 */
export function isBranchLive(node: SessionNode): boolean {
  return node.closed === null || node.resumed;
}

/**
 * 一条支线的显示名：**只有内容**——有第一句话就用它（截断），没有就留空。
 *
 * 分支名与分支 id 都不上屏（id 只用于索引：`branch` / `branchToParam` 等）；
 * 空支线靠卡片自己的「这条支线还没说过话」说明，不拿 id 充数。
 */
export function branchTitleOf(node: SessionNode): string {
  if (node.id === TRUNK_ID) return "主干";
  if (node.label) return node.label;
  const firstUser = node.children.find((c) => c.kind === "turn" && c.user)?.user ?? null;
  if (!firstUser) return "";
  const flat = firstUser.replace(/\s+/g, " ").trim();
  if (!flat) return "";
  return flat.length > 14 ? `${flat.slice(0, 14)}…` : flat;
}

/** buildBranchModel 内部用（与 [`branchTitleOf`] 同一份规则）。 */
function branchTitle(node: SessionNode): string {
  return branchTitleOf(node);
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

/** 一枝节点树 → 画布用的 `TreeLike`（tidy 布局只认 `id + children`）。 */
function toTreeLike(node: SessionNode): TreeLike {
  return { id: node.id, children: node.children.map(toTreeLike) };
}

/** 把后端的会话树转成画布模型（主干当根）。 */
export function buildBranchModel(root: SessionNode | null): BranchModel {
  const branches = new Map<string, BranchInfo>();
  const turns = new Map<string, TurnInfo>();
  if (!root) return { roots: [], branches, turns };

  const walk = (node: SessionNode): void => {
    if (node.kind === "branch") {
      const own = node.children.filter((child) => child.kind === "turn");
      const last = own.length ? own[own.length - 1] : null;
      branches.set(node.id, {
        id: node.id,
        title: branchTitle(node),
        closed: node.closed !== null,
        live: node.id === TRUNK_ID || isBranchLive(node),
        forkSeq: node.fork_seq,
        turns: own.length,
        preview: last ? (last.user ?? last.reply ?? null) : null,
      });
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

  return { roots: [toTreeLike(root)], branches, turns };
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
 * 选中节点的对话内容（右栏正文块）。
 *
 * - 选中**轮** → 就这一轮（用户那句 + 模型回复，外加结束状态不对时的一句说明）；
 * - 选中**分支** → 这条分支自己的全部轮（不含子分支，子分支各自成卡）。
 */
export function threadBlocks(root: SessionNode | null, selectedId: string | null): DocBlock[] {
  if (!root || !selectedId) return [];
  const blockOf = (turn: SessionNode): DocBlock[] => {
    const branchId = turn.branch;
    // 块的标题只留给「没跑完 / 没有正文」这类状态；谁说的、属于哪条支线都不写文字
    // （分支名与分支 id 不上屏，见 `branchTitleOf`）。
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
    // 中间那几步（思考 + 工具调用）折在「你问的」与正文之间——只给支线轮
    if (branchId !== TRUNK_ID) out.push(...stepBlocks(turn));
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
  };

  if (selectedId !== TRUNK_ID && !findBranch(root, selectedId)) {
    // 选中的是某一轮
    const turn = flattenTurns(root).find((node) => node.id === selectedId);
    return turn ? blockOf(turn) : [];
  }
  return turnsOfBranch(root, selectedId).flatMap(blockOf);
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
 * 一轮中间那几步的折叠块（思考 / 工具调用）——**只给支线轮**。
 *
 * 主线轮是课程正文，中间的工具往返不是给人读的东西，混进去只会盖住要讲的内容；
 * 支线是提问与追查，那几步正是要看的东西。形态对齐 dsh / zcode：折叠态一行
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
