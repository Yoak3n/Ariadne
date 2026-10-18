/**
 * IPC 传输层：只负责把 Tauri 命令包成 Promise，不做任何状态与渲染。
 *
 * 命令名与参数名必须与 `src-tauri/src/commands/learning*.rs` 一致。
 * 库路径不由前端传：应用只有一份库（`<应用数据目录>/ariadne/state.db`），路径在后端解析。
 */

import { invoke } from "@tauri-apps/api/core";

import type { ChatTurn, CheckReport, DomainRow, SectionTurn, SessionNode, Snapshot, Trash } from "../types";

/** 全部领域。 */
export function fetchDomains(): Promise<DomainRow[]> {
  return invoke<DomainRow[]>("learning_domains");
}

/** 一个领域的快照；`domain` 缺省取最近一次登记的领域。 */
export function fetchSnapshot(domain?: string): Promise<Snapshot> {
  return invoke<Snapshot>("learning_snapshot", { domain: domain ?? null });
}

/** 新增一条路径过程记录（岔路 / 待补）；返回记录 id。 */
export function addPathEntry(
  domain: string | undefined,
  kind: "pending" | "digression",
  nodeId: string | null,
  note: string,
): Promise<string> {
  return invoke<string>("learning_add_path_entry", {
    domain: domain ?? null,
    kind,
    nodeId,
    note,
  });
}

/** 标记一条路径记录已解决；返回是否命中未解决记录。 */
export function resolvePathEntry(entryId: string): Promise<boolean> {
  return invoke<boolean>("learning_resolve_path_entry", { entryId });
}

/** 回收站：已撤下的节点与卡片。 */
export function fetchTrash(domain?: string): Promise<Trash> {
  return invoke<Trash>("learning_trash", { domain: domain ?? null });
}

// ───────────────────────── 节点轻编辑（设计 5.3） ─────────────────────────

/** 重命名节点。 */
export function renameNode(nodeId: string, label: string): Promise<void> {
  return invoke<void>("learning_rename_node", { nodeId, label });
}

/** 改挂载位置（parentId 传 null 即挂到根）。 */
export function reparentNode(nodeId: string, parentId: string | null): Promise<void> {
  return invoke<void>("learning_reparent_node", { nodeId, parentId });
}

/** 同级上移 / 下移（手排顺序）；返回是否真的动了（已在头/尾为 false）。 */
export function moveNode(nodeId: string, direction: "up" | "down"): Promise<boolean> {
  return invoke<boolean>("learning_move_node", { nodeId, direction });
}

/**
 * 同级拖拽落位：把节点挪到兄弟 `beforeId` 前面（null = 同级末尾）。
 * 返回是否真的动了（原地落位为 false）；跨父落点会被拒。
 */
export function moveNodeBefore(nodeId: string, beforeId: string | null): Promise<boolean> {
  return invoke<boolean>("learning_move_sibling_before", { nodeId, beforeId });
}

/** 设置节点生命周期。 */
export function setNodeLifecycle(nodeId: string, lifecycle: string): Promise<void> {
  return invoke<void>("learning_set_node_lifecycle", { nodeId, lifecycle });
}

/** 撤下节点（可恢复）。 */
export function retireNode(nodeId: string, reason: string): Promise<void> {
  return invoke<void>("learning_retire_node", { nodeId, reason });
}

/** 恢复撤下的节点。 */
export function restoreNode(nodeId: string): Promise<boolean> {
  return invoke<boolean>("learning_restore_node", { nodeId });
}

// ───────────────────────── 卡片处置（设计 5.4） ─────────────────────────

/** 改卡片的一句话表述。 */
export function updateCardOneLine(cardId: string, oneLine: string): Promise<void> {
  return invoke<void>("learning_update_card_one_line", { cardId, oneLine });
}

/** 设置卡片疑问标记。 */
export function setCardDoubt(cardId: string, doubt: boolean): Promise<void> {
  return invoke<void>("learning_set_card_doubt", { cardId, doubt });
}

/** 撤下卡片（可恢复）。 */
export function retireCard(cardId: string, reason: string): Promise<void> {
  return invoke<void>("learning_retire_card", { cardId, reason });
}

/** 恢复撤下的卡片。 */
export function restoreCard(cardId: string): Promise<boolean> {
  return invoke<boolean>("learning_restore_card", { cardId });
}

// ───────────────────────── 线②主干对话 ─────────────────────────

/**
 * 主干陪伴 agent 跑一轮。
 *
 * **长耗时**（一次 LLM 往返，可能数十秒）：调用方要按长任务处理，别当普通读操作。
 * `branch` 给出支线 id 时，这一轮说在那条支线里（对话不回流主干）。
 */
export function chat(
  domain: string,
  message: string,
  branch?: string | null,
): Promise<ChatTurn> {
  return invoke<ChatTurn>("learning_chat", {
    domain,
    message,
    branch: branch ?? null,
  });
}

/**
 * 术语追问：在**已经开好**的支线里自动问一句「这个术语是什么」。
 *
 * **长耗时**（与 [`chat`] 同一件事，同样流式）。问题文本与「讲完落一张卡」的要求
 * 都在后端组装（前端只交出术语名与支线 id）——`branch` 由调用方先开，
 * 等待期的占位卡才落得进那一列。
 */
export function askTerm(domain: string, term: string, branch: string): Promise<ChatTurn> {
  return invoke<ChatTurn>("learning_ask_term", { domain, term, branch });
}

// ───────────────────────── 线③费曼检查 ─────────────────────────

/**
 * 费曼检查跑一轮：把你的复述对着 DAG 比对。
 *
 * **长耗时**（一次 LLM 往返，可能数十秒）：调用方按长任务处理。
 * 缺的每一块会落成待补项，有缺有错会记行为信号——调用方结束后应刷新快照。
 */
export function runCheck(domain: string, node: string, explanation: string): Promise<CheckReport> {
  return invoke<CheckReport>("learning_check", { domain, node, explanation });
}

// ───────────────────────── 线②支线（会话树） ─────────────────────────

/**
 * 会话树投影（ADR-0008）：分支与轮两种节点，卡片内容（每轮的用户消息 / 回复 /
 * 结束状态）直接来自这里——所以重启之后正文还在（此前正文只活在前端内存里）。
 */
export function fetchSessionTurns(domain: string): Promise<SessionNode> {
  return invoke<SessionNode>("learning_session_turns", { domain });
}

/**
 * 开一条支线；返回分支 id。
 *
 * `parent` 给出分支 id 时挂在那条支线下面（null = 挂主干）——
 * 在支线里再岔一条就是嵌套。
 */
export function openBranch(
  domain: string,
  label: string,
  parent: string | null,
  forkSeq?: number | null,
): Promise<string> {
  return invoke<string>("learning_branch_open", { domain, label, parent, forkSeq: forkSeq ?? null });
}

/** 开始学习某一节（主线；本节已有互动则先收束）。长耗时。 */
export function sectionStart(domain: string, nodeId: string): Promise<SectionTurn> {
  return invoke<SectionTurn>("learning_section_start", { domain, nodeId });
}

/** 推进到下一节（按阅读序；到末端报「已是最后一节」）。长耗时。 */
export function sectionNext(domain: string): Promise<SectionTurn> {
  return invoke<SectionTurn>("learning_section_next", { domain });
}

/** 折叠一条支线（写摘要并关闭）；摘要随即进入主干的状态摘要。 */
export function closeBranch(domain: string, branch: string, summary: string): Promise<void> {
  return invoke<void>("learning_branch_close", { domain, branch, summary });
}
