/**
 * 与 Rust 侧 `ariadne_pipeline::db` 的 IPC 形状一一对应。
 *
 * 这些类型是**手写的镜像**：Rust 端 `Serialize` 派生决定字段名，改那边要同步这里。
 */

/** 领域行。 */
export interface DomainRow {
  id: string;
  name: string;
  calibration_json: string;
  created_at: string;
}

/** 11 张表概览。 */
export interface Overview {
  domain: number;
  node: number;
  edge: number;
  source: number;
  node_source: number;
  term: number;
  term_prereq: number;
  path_state: number;
  path_entry: number;
  behavior_signal: number;
  card: number;
}

/** 节点行。 */
export interface NodeRow {
  id: string;
  label: string;
  parent_id: string | null;
  depth: number;
  scope: string;
  lifecycle: string;
  evidence_grade: string;
}

/** 来源行。 */
export interface SourceRow {
  id: string;
  grade: string;
  title: string;
  url: string | null;
  fingerprint: string;
  imported_by: string;
}

/** 卡片行。 */
export interface CardRow {
  concept: string;
  one_line: string;
  anchor_node_id: string | null;
  source_grade: string;
  reason: string;
  origin: string;
  doubt_flag: number;
  creator_role: string;
  creator_turn: string | null;
}

/** 行为信号行。 */
export interface SignalRow {
  kind: string;
  category: string | null;
  detail: string | null;
  event_seq: string | null;
  created_at: string;
}

/** 分布桶。 */
export interface Bucket {
  key: string;
  count: number;
}

/** 一个领域的完整读侧快照（与 CLI `inspect` 同源）。 */
export interface Snapshot {
  domain_id: string;
  domain_name: string | null;
  calibration_json: string | null;
  overview: Overview;
  cards_by_reason: Bucket[];
  nodes: NodeRow[];
  sources: SourceRow[];
  cards: CardRow[];
  signals: SignalRow[];
}
