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
import type { DocBlock, SessionNode } from "../../../shared/types";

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

/** 一条支线的显示名：`br_1 装饰器`；主干就叫「主干」。 */
function branchTitle(node: SessionNode): string {
  if (node.id === TRUNK_ID) return "主干";
  return node.label ? `${node.id} ${node.label}` : node.id;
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
 * 选中节点的对话内容（右栏正文块）。
 *
 * - 选中**轮** → 就这一轮（用户那句 + 模型回复，外加结束状态不对时的一句说明）；
 * - 选中**分支** → 这条分支自己的全部轮（不含子分支，子分支各自成卡）。
 */
export function threadBlocks(
  root: SessionNode | null,
  selectedId: string | null,
  titleOfBranch: (id: string) => string,
): DocBlock[] {
  if (!root || !selectedId) return [];
  const blockOf = (turn: SessionNode): DocBlock[] => {
    const branchId = turn.branch;
    const title = titleOfBranch(branchId);
    const out: DocBlock[] = [];
    if (turn.user) {
      out.push({
        id: `${turn.id}-u`,
        role: "user",
        title: "你",
        markdown: turn.user,
        branch: branchId === TRUNK_ID ? null : branchId,
      });
    }
    if (turn.reply) {
      out.push({
        id: `${turn.id}-a`,
        role: "assistant",
        title,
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
