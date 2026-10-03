/**
 * 纯函数：会话树（线②支线）的展平与查找。
 *
 * 不碰 Vue、不碰 IPC。注意与 `lib/tree.ts` 的区别：那个是**知识图谱**的节点树
 * （`parent_id` 平铺挂树），这个是**会话**的分支树（`children` 嵌套投影）——
 * 两棵不同的树，别混用。
 */

import type { BranchNode } from "../types";
import type { TreeLike } from "./mindmap";

/** 展平后的一项：节点 + 缩进深度（供列表渲染）。 */
export interface FlatBranch {
  node: BranchNode;
  depth: number;
}

/** 深度优先展平（**不含主干自身**），带缩进深度。 */
export function flattenBranches(root: BranchNode | null): FlatBranch[] {
  const out: FlatBranch[] = [];
  const walk = (node: BranchNode, depth: number): void => {
    for (const child of node.children) {
      out.push({ node: child, depth });
      walk(child, depth + 1);
    }
  };
  if (root) walk(root, 0);
  return out;
}

/** 按 id 找一条支线；找不到返回 null。 */
export function findBranch(root: BranchNode | null, id: string): BranchNode | null {
  return flattenBranches(root).find((x) => x.node.id === id)?.node ?? null;
}

/** 一条支线的父分支 id（挂在主干下为 null）。 */
export function branchParentId(root: BranchNode | null, id: string): string | null {
  return findBranch(root, id)?.parent ?? null;
}

/** 支线总数（不含主干）。 */
export function countBranches(root: BranchNode | null): number {
  return flattenBranches(root).length;
}

/** 一条支线是否还活着：没折叠过，或折叠后又续上了。 */
export function isBranchLive(node: BranchNode): boolean {
  return node.closed === null || node.resumed;
}

/** 仍在进行中的支线条数。 */
export function openBranchCount(root: BranchNode | null): number {
  return flattenBranches(root).filter((x) => isBranchLive(x.node)).length;
}

/** 一条支线的显示名：`br_1 装饰器`。 */
export function branchTitle(node: BranchNode): string {
  return node.id ? `${node.id} ${node.label}` : node.label;
}

/**
 * 主干在画布上的合成 id。
 *
 * `BranchNode.id` 对主干是 `null`（Rust 侧如此），可画布的节点键必须是字符串；
 * 换成 `trunk` 这一个常量，回吐给后端时再还原成 `null`（见 `trunkToNull`）。
 */
export const TRUNK_ID = "trunk";

/** 画布上的会话树卡片。 */
export interface BranchCard {
  /** 画布键（主干 = `TRUNK_ID`）。 */
  id: string;
  /** 显示名。 */
  title: string;
  /** 折叠过（摘要已回流）；`live` 为真时它只是"折过又续上了"。 */
  closed: boolean;
  /** 是否还活着（同 [`isBranchLive`]）。 */
  live: boolean;
  forkSeq: number;
}

/** 会话树画布模型。 */
export interface BranchModel {
  roots: TreeLike[];
  cards: Map<string, BranchCard>;
}

/** 把后端的会话树转成画布模型（主干当根）。 */
export function buildBranchModel(root: BranchNode | null): BranchModel {
  const cards = new Map<string, BranchCard>();
  if (!root) return { roots: [], cards };

  function convert(node: BranchNode, isRoot: boolean): TreeLike {
    const id = isRoot ? TRUNK_ID : (node.id ?? TRUNK_ID);
    cards.set(id, {
      id,
      title: isRoot ? "主干" : branchTitle(node),
      closed: node.closed !== null,
      live: isRoot || isBranchLive(node),
      forkSeq: node.forkSeq,
    });
    return { id, children: node.children.map((c) => convert(c, false)) };
  }

  return { roots: [convert(root, true)], cards };
}

/** 画布键还原成后端 id（`trunk` → 主干 `null`）。 */
export function trunkToNull(id: string): string | null {
  return id === TRUNK_ID ? null : id;
}
