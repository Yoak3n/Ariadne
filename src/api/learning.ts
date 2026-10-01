/**
 * IPC 传输层：只负责把 Tauri 命令包成 Promise，不做任何状态与渲染。
 *
 * 命令名与参数名必须与 `src-tauri/src/commands/learning.rs` 一致。
 */

import { invoke } from "@tauri-apps/api/core";

import type { ChatTurn, DomainRow, Snapshot, Trash } from "../types";

/** 当前默认学习状态库路径（缺省走应用数据目录）。 */
export function fetchDbPath(): Promise<string> {
  return invoke<string>("learning_db_path");
}

/** 全部领域。 */
export function fetchDomains(db?: string): Promise<DomainRow[]> {
  return invoke<DomainRow[]>("learning_domains", { db: db ?? null });
}

/** 一个领域的快照；`domain` 缺省取最近一次登记的领域。 */
export function fetchSnapshot(db?: string, domain?: string): Promise<Snapshot> {
  return invoke<Snapshot>("learning_snapshot", {
    db: db ?? null,
    domain: domain ?? null,
  });
}

/** 新增一条路径过程记录（岔路 / 待补）；返回记录 id。 */
export function addPathEntry(
  db: string | undefined,
  domain: string | undefined,
  kind: "pending" | "digression",
  nodeId: string | null,
  note: string,
): Promise<string> {
  return invoke<string>("learning_add_path_entry", {
    db: db ?? null,
    domain: domain ?? null,
    kind,
    nodeId,
    note,
  });
}

/** 标记一条路径记录已解决；返回是否命中未解决记录。 */
export function resolvePathEntry(db: string | undefined, entryId: string): Promise<boolean> {
  return invoke<boolean>("learning_resolve_path_entry", {
    db: db ?? null,
    entryId,
  });
}

/** 回收站：已撤下的节点与卡片。 */
export function fetchTrash(db?: string, domain?: string): Promise<Trash> {
  return invoke<Trash>("learning_trash", { db: db ?? null, domain: domain ?? null });
}

// ───────────────────────── 节点轻编辑（设计 5.3） ─────────────────────────

/** 重命名节点。 */
export function renameNode(db: string | undefined, nodeId: string, label: string): Promise<void> {
  return invoke<void>("learning_rename_node", { db: db ?? null, nodeId, label });
}

/** 改挂载位置（parentId 传 null 即挂到根）。 */
export function reparentNode(
  db: string | undefined,
  nodeId: string,
  parentId: string | null,
): Promise<void> {
  return invoke<void>("learning_reparent_node", { db: db ?? null, nodeId, parentId });
}

/** 设置节点生命周期。 */
export function setNodeLifecycle(
  db: string | undefined,
  nodeId: string,
  lifecycle: string,
): Promise<void> {
  return invoke<void>("learning_set_node_lifecycle", { db: db ?? null, nodeId, lifecycle });
}

/** 撤下节点（可恢复）。 */
export function retireNode(db: string | undefined, nodeId: string, reason: string): Promise<void> {
  return invoke<void>("learning_retire_node", { db: db ?? null, nodeId, reason });
}

/** 恢复撤下的节点。 */
export function restoreNode(db: string | undefined, nodeId: string): Promise<boolean> {
  return invoke<boolean>("learning_restore_node", { db: db ?? null, nodeId });
}

// ───────────────────────── 卡片处置（设计 5.4） ─────────────────────────

/** 改卡片的一句话表述。 */
export function updateCardOneLine(
  db: string | undefined,
  cardId: string,
  oneLine: string,
): Promise<void> {
  return invoke<void>("learning_update_card_one_line", { db: db ?? null, cardId, oneLine });
}

/** 设置卡片疑问标记。 */
export function setCardDoubt(
  db: string | undefined,
  cardId: string,
  doubt: boolean,
): Promise<void> {
  return invoke<void>("learning_set_card_doubt", { db: db ?? null, cardId, doubt });
}

/** 撤下卡片（可恢复）。 */
export function retireCard(db: string | undefined, cardId: string, reason: string): Promise<void> {
  return invoke<void>("learning_retire_card", { db: db ?? null, cardId, reason });
}

/** 恢复撤下的卡片。 */
export function restoreCard(db: string | undefined, cardId: string): Promise<boolean> {
  return invoke<boolean>("learning_restore_card", { db: db ?? null, cardId });
}

// ───────────────────────── 线②主干对话 ─────────────────────────

/**
 * 主干陪伴 agent 跑一轮。
 *
 * **长耗时**（一次 LLM 往返，可能数十秒）：调用方要按长任务处理，别当普通读操作。
 */
export function chat(
  db: string | undefined,
  domain: string,
  message: string,
): Promise<ChatTurn> {
  return invoke<ChatTurn>("learning_chat", { db: db ?? null, domain, message });
}
