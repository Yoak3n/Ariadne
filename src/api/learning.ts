/**
 * IPC 传输层：只负责把 Tauri 命令包成 Promise，不做任何状态与渲染。
 *
 * 命令名与参数名必须与 `src-tauri/src/commands/learning.rs` 一致。
 */

import { invoke } from "@tauri-apps/api/core";

import type { DomainRow, Snapshot } from "../types";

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
