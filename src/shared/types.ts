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

/**
 * 校准三参数（`ariadne_pipeline::calibration`）。
 *
 * 与 `CalibrationView` 对齐：三项分开给（要分别显示与编辑），并标出哪几项还是代填假设——
 * 回填是「只覆盖给了值的项」，所以前端必须知道哪些还没填，不能拿默认值糊过去。
 */
export interface CalibrationView {
  purpose: string;
  level: string;
  budget: string;
  /** 仍是代填假设的字段名（用途 / 基础 / 预算）。 */
  pending: string[];
  /** 三项是否都还是代填假设。 */
  placeholder: boolean;
}

/**
 * 能力层的一条 agent 画像（与 `AgentProfileInfo` 对齐）。
 *
 * 「能力 = 工具子集」：`tools` 是这个 agent 实际挂到的工具名，
 * 所以两个画像的差别在界面上是看得见的，不是一句说明。
 */
export interface AgentProfileInfo {
  /** 画像名（也是角色标签）。 */
  name: string;
  /** 一句话能力说明。 */
  summary: string;
  /** 该画像挂的工具名。 */
  tools: string[];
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

/** 依赖边（画布连线用）。 */
export interface EdgeRow {
  id: string;
  pre_id: string;
  suc_id: string;
  kind: string;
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
  id: string;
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

/** 术语行。 */
/** 术语的前置依赖（前置术语名 + 它自己的认识等级）。 */
export interface TermPrereq {
  term: string;
  familiarity: string;
}

/** 术语行（读侧投影）。 */
export interface TermRow {
  id: string;
  term: string;
  /** ≤15 字的一句话解释（chip hover 用；未登记为 null）。 */
  definition: string | null;
  familiarity: string;
  node_id: string | null;
  source_id: string | null;
  /** 前置依赖（含各自的认识等级；`没见过` = 未接触，解释该停在这儿）。 */
  prereqs: TermPrereq[];
}

/** 路径过程记录行（岔路 / 待补）。 */
export interface PathEntryRow {
  id: string;
  kind: string;
  node_id: string | null;
  note: string | null;
  resolved_at: string | null;
  created_at: string;
}

/** 分布桶。 */
export interface Bucket {
  key: string;
  count: number;
}

/** 已撤下的节点（回收站）。 */
export interface RetiredNode {
  id: string;
  label: string;
  retired_at: string | null;
  retire_reason: string | null;
}

/** 已撤下的卡片（回收站）。 */
export interface RetiredCard {
  id: string;
  concept: string;
  retired_at: string | null;
  retire_reason: string | null;
}

/** 回收站。 */
export interface Trash {
  nodes: RetiredNode[];
  cards: RetiredCard[];
}

/** 主干一轮的结果（线②）。 */
export interface ChatTurn {
  reply: string;
  cards: number;
  rejections: number;
  pending: number;
  /** 本轮登记/更新的术语数（设计 5.7）。 */
  terms: number;
  tool_trace: string[];
  digest: string;
  session_path: string;
  /** 这一轮写在哪个分支（null = 主干）。 */
  branch: string | null;
  /** 进本轮视野的已折叠支线摘要条数。 */
  folded: number;
  violations: number;
  /** 本轮轮号（会话内全局单调；读不回会话日志时为 null）。 */
  turn: number | null;
  /** 会话日志读不动时的降级说明（此时从空会话开始）；正常为 null。 */
  session_warning: string | null;
  error: string | null;
}

/**
 * 会话树节点（ADR-0008）：**分支与轮两种，用 `kind` 判别**。
 *
 * 与 Rust 端 `ariadne_pipeline::chat::tree::SessionNode` 的 `Serialize` 形状一致。
 * 事实源是 `session.jsonl`——投影不新增表、不改写入路径。
 *
 * 轮号（`turn`）是**内部键与排序依据**，不在界面上显示；`id` 已把它编进去
 * （`br_1#t5` / `trunk#t2`）。
 */
export interface SessionNode {
  kind: "branch" | "turn";
  /** 节点自己的键：分支是分支 id（主干为 "trunk"），轮是 "br_1#t5"。 */
  id: string;
  /** 所属分支 id（分支节点即自身；轮节点是它所在的支线）。 */
  branch: string;
  /** 人读标签（分支才有；轮节点为空串）。 */
  label: string;
  /** 分叉点（父分支 seq 空间；主干与轮节点为 0）。 */
  fork_seq: number;
  /** 折叠摘要（未折叠为 null）。 */
  closed: string | null;
  /** 折叠之后又续上了（「已折叠」不等于「已完结」）。 */
  resumed: boolean;
  /** 轮号（全局单调；支线里会跳号）。 */
  turn: number | null;
  /** 本轮起始 seq；分支节点为 null。 */
  seq_start: number | null;
  /** 本轮最后一个事件的 seq（含）；没有 turn/end 时就是轮内最后一个事件。 */
  seq_end: number | null;
  /** 用户这一轮说的话。 */
  user: string | null;
  /** 模型回复（本轮各 step 的正文按序拼接）。 */
  reply: string | null;
  /** 结束原因（completed / aborted / …）；没有 turn/end 则 null。 */
  end: string | null;
  /** 结束细节（aborted 的原因、error 的文本）。 */
  end_detail: string | null;
  /** 子节点：分支下是「定位不到插点的子分支 + 本分支的轮」，轮下是挂在它身上的子分支。 */
  children: SessionNode[];
}

/**
 * 会话树节点（线②支线的投影；事实源是 `session.jsonl`）。
 *
 * 与 Rust 端 `cos::session::BranchNode` 的 `Serialize` 形状一致。
 */
export interface BranchNode {
  /** 分支 id（null = 主干）。 */
  id: string | null;
  /** 标签（人读，如术语名）。 */
  label: string;
  /** 父分支（主干为 null）。 */
  parent: string | null;
  /** 分叉点：父分支中此 seq 之后开岔（主干为 0）。 */
  forkSeq: number;
  /** 折叠摘要（未折叠为 null）。 */
  closed: string | null;
  /**
   * 折叠之后又续上了（续聊 / 在其下再开支线）。
   *
   * 「已折叠」≠「已完结」：折叠只是当时把摘要回流主干，之后这一支再动就是活的。
   * 判活支线要用 `closed === null || resumed`，别只看 `closed`。
   */
  resumed: boolean;
  /** 子分支（按开岔顺序）。 */
  children: BranchNode[];
}

/**
 * 费曼检查的判定（线③）：与 Rust `ariadne_pipeline::check::CheckReport` 对齐。
 *
 * 判定是模型通过 `submit_verdict` 给的**结构化结论**；`reply` 只是给用户看的短回复。
 * `missing` / `wrong` 的引用都在本次「概念邻域」内（工具层把关，写到清单外会被拒收）。
 */
export interface CheckMissing {
  /** 清单里的节点原名。 */
  node: string;
  /** 缺什么（一句话）。 */
  why: string;
}

/** 讲错的一处。 */
export interface CheckWrong {
  point: string;
  fix: string;
}

/** 一次费曼检查的结果。 */
export interface CheckReport {
  /** 判定档位（`讲清了` / `差一点` / `没讲清`；模型没提交时为 `未提交`）。 */
  verdict: string;
  /** 讲到了的部件 / 前置（节点原名）。 */
  covered: string[];
  /** 没讲到的。 */
  missing: CheckMissing[];
  /** 讲错的。 */
  wrong: CheckWrong[];
  /** 一句建议。 */
  advice: string | null;
  /** 模型给用户的短回复。 */
  reply: string;
  /** 新落的待补条数（右栏「待补」里能看到）。 */
  pending_created: number;
  /** 因为已有同一条未解决待补而跳过的条数。 */
  pending_duplicate: number;
  /** 落下的行为信号条数（含门槛拒收留痕）。 */
  signals: number;
  /** 目标节点是否被推进到「已检查」。 */
  advanced: boolean;
  /** 事实源文件路径与本次行号。 */
  log_path: string;
  log_seq: string;
  /** 工具轨迹（人读）。 */
  tool_trace: string[];
  /** 会话不变量违规数（正常 0）。 */
  violations: number;
  /** 阶段错误（模型没给判定 / 落库失败），无则 null。 */
  error: string | null;
}

/** 聊天面板里的一条消息（前端内存态；事实源是会话 JSONL）。 */
export interface ChatMessage {
  role: "user" | "assistant";
  text: string;
  /** 这条消息说在哪个分支（null / 缺省 = 主干）。 */
  branch?: string | null;
  /** 本轮沉淀（只有 assistant 消息有）。 */
  sediment?: { cards: number; pending: number; terms: number; rejections: number };
  /** 阶段错误（空正文、模型报错等）。 */
  error?: string | null;
}

/**
 * 正文流里的一个块（设计 5.10 方案 A「树状文档」的排版单位：每轮 = 一个块）。
 *
 * 头行是「角色 + 摘要 + 徽标」，正文是 markdown 完整排版。
 */
export interface DocBlock {
  id: string;
  role: "user" | "assistant";
  /** 头行摘要（折叠时显示的就是它）。 */
  title: string;
  /** 正文 markdown（教学本体）。 */
  markdown: string;
  /** 说在哪条支线（null / 缺省 = 主干）。 */
  branch?: string | null;
  /** 本轮沉淀（assistant 有）。 */
  sediment?: { cards: number; pending: number; terms: number; rejections: number };
  /** 阶段错误。 */
  error?: string | null;
}

/**
 * 节点动作：用单一判别式事件穿透递归层，
 * 免得 5 个事件在 NodeTree → TreeNodeItem → NodeActions 之间逐层转发。
 */
export interface NodeAction {
  kind: "mark" | "rename" | "reparent" | "lifecycle" | "retire" | "reorder" | "reorder_before";
  nodeId: string;
  label?: string;
  parentId?: string | null;
  lifecycle?: string;
  /** 手排顺序的方向（`kind: "reorder"` 时用）。 */
  direction?: "up" | "down";
  /** 拖拽落位：插到这个兄弟前面（null = 同级末尾；`kind: "reorder_before"` 时用）。 */
  beforeId?: string | null;
}

/** 卡片动作。 */
export interface CardAction {
  kind: "edit" | "doubt" | "retire";
  cardId: string;
  oneLine?: string;
  doubt?: boolean;
}

/** 一个领域的完整读侧快照（与 CLI `inspect` 同源）。 */
export interface Snapshot {
  domain_id: string;
  domain_name: string | null;
  calibration_json: string | null;
  /** 路径当前位置（节点行 id；无则 null）。 */
  current_node_id: string | null;
  overview: Overview;
  cards_by_reason: Bucket[];
  nodes: NodeRow[];
  edges: EdgeRow[];
  sources: SourceRow[];
  terms: TermRow[];
  cards: CardRow[];
  signals: SignalRow[];
  path_entries: PathEntryRow[];
}
