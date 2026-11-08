/**
 * 与 Rust 侧 `ariadne_pipeline::db` 的 IPC 形状一一对应。
 *
 * 这些类型是**手写的镜像**：Rust 端 `Serialize` 派生决定字段名，改那边要同步这里。
 */

/** 领域行。 */
export interface DomainRow {
  id: string;
  /** 用户学习需求（稳定键：续跑 / 前端定位）。 */
  name: string;
  /** 课程名（agent 从需求 + 资料推断；老库回落为 name）。 */
  title: string;
  /** 课程目录（源码 / 实验用；没有则为 null）。 */
  course_dir: string | null;
  created_at: string;
}

/** 模型设置页的只读状态（不含 key 本身）。 */
export interface SettingsStatus {
  configured: boolean;
  base_url: string;
  model: string;
  config_path: string;
  search_configured: boolean;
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
  /** 用户资料的正文路径（相对 research 工作区；网页来源为 null）。 */
  path: string | null;
  fingerprint: string;
  imported_by: string;
  /** 本次运行抓取时间（只有 fetch_source 真抓过的来源才有）。 */
  fetched_at: string | null;
  /** 抓取正文的短指纹（复核用；只有真抓过才有）。 */
  content_hash: string | null;
  /** 正文开头片段（人工眼验用）。 */
  snippet: string | null;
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
  /** 落卡所在的支线（主干与生成线为 null）——术语追问凭它回会话取完整回答。 */
  creator_branch: string | null;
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
  /** 库级拒收触发的自动纠正轮数（0 = 没发生）。 */
  corrections: number;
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
  /** 本轮耗时（毫秒：turn/start → 轮内最后一个事件）；无时间戳或为 0 时为 null。 */
  duration_ms: number | null;
  /** 用户这一轮说的话。 */
  user: string | null;
  /** 模型回复（本轮各 step 的正文按序拼接）。 */
  reply: string | null;
  /** 结束原因（completed / aborted / …）；没有 turn/end 则 null。 */
  end: string | null;
  /** 结束细节（aborted 的原因、error 的文本）。 */
  end_detail: string | null;
  /**
   * 本轮的步明细：思考文本 + 工具调用与结果（只有有东西可折的步；分支节点为空）。
   *
   * 「中间那几轮」在界面上的折叠层——`reply` 只有正文，思考与工具调用在这里。
   * 文本已由后端截断（见 `chat::tree::steps` 的上限）。
   */
  steps: TurnStep[];
  /** 子节点：分支下是「定位不到插点的子分支 + 本分支的轮」，轮下是挂在它身上的子分支。 */
  children: SessionNode[];
}

/**
 * 一步：一次模型调用 + 它发起的工具调用（会话树投影的折叠层）。
 *
 * 与 Rust 端 `ariadne_pipeline::chat::tree::TurnStep` 的 `Serialize` 形状一致。
 */
export interface TurnStep {
  /** 步号（轮内，从 1 起）。 */
  step: number;
  /** 这一步的思考文本（没有则 null）。 */
  thinking: string | null;
  /** 这一步发起的工具调用（按调用顺序）。 */
  calls: StepCall[];
}

/**
 * 一次工具调用（参数与结果都已截断）。
 *
 * 与 Rust 端 `ariadne_pipeline::chat::tree::StepCall` 的 `Serialize` 形状一致。
 */
export interface StepCall {
  /** 调用 id（与结果配对）。 */
  id: string;
  /** 工具名。 */
  name: string;
  /** 模型产出的原始 JSON 参数字符串。 */
  arguments: string;
  /** 结果文本；null = 还没回来（中断 / 崩溃）。 */
  result: string | null;
  /** 这次调用以错误收场（含被中断）。 */
  error: boolean;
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

/** 生成中一次工具调用的状态（右栏等待期显示；事实源是轮末投影的步明细）。 */
export interface ToolRunState {
  /** 调用 id（`tool_start` 建行、`tool_done` 按它配对）。 */
  id: string;
  /** 工具名。 */
  name: string;
  /** 参数预览（后端已截断）。 */
  arguments: string;
  /** 运行中 / 成功 / 失败（失败含被拒与被中断）。 */
  status: "running" | "ok" | "fail";
}

/**
 * 生成中的过程活动（`chat://activity` 累计出来的等待期显示）。
 *
 * 只在生成期存在、轮末清空：留下来的那份是会话投影里的步明细（每一轮卡片上的
 * 「N 步 · M 次工具」折叠行），不从这份内存拼接里取。
 */
export interface LiveActivity {
  /** 推理增量累计的尾巴（见 `lib/activity.ts` 的上限口径）。 */
  thinking: string;
  /** 已经发生的工具调用（按发生顺序）。 */
  tools: ToolRunState[];
}

/** 危险命令的审批提示（`chat://approval` 载荷 / `learning_approve` 参数来源）。 */
export interface ApprovalPrompt {
  /** 工具调用 id。 */
  call_id: string;
  /** 要执行的命令。 */
  command: string;
  /** 工作目录。 */
  cwd: string;
  /** 为什么需要确认。 */
  reason: string;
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
  /** 生成中的过程活动（只有等待期那一块有；正文到达后仍留在它上方）。 */
  activity?: LiveActivity;
  /**
   * 折叠块：默认收起，点标题行就地展开（一轮中间那几步的思考与工具调用）。
   *
   * 折叠态只占一行（`label` + `summary`），所以一屏里能扫完「它做了哪些事」；
   * 要读全文点开就是。
   */
  fold?: {
    /** 折叠行上的名字（如「思考」「工具 view_tree」）。 */
    label: string;
    /** 折叠行上的一行摘要（无则 null）。 */
    summary: string | null;
    /** 正文按原样文本排（不渲染 markdown）：思考与工具输出都是纯文本。 */
    raw: boolean;
  };
}

/**
 * 节点动作：用单一判别式事件穿透递归层，
 * 免得 5 个事件在 NodeCard → NodeActions 之间逐层转发。
 */
export interface NodeAction {
  kind:
    | "learn"
    | "mark"
    | "rename"
    | "reparent"
    | "lifecycle"
    | "retire"
    | "reorder"
    | "reorder_before";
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

/** 一次「开始学习 / 下一节」的结果（Rust `SectionTurn` 的镜像）。 */
export interface SectionTurn {
  /** 本节节点行 id。 */
  node_id: string;
  /** 本节节点名。 */
  label: string;
  /** 本次收束正文（本节没有可收束的内容时为 null）。 */
  converge: string | null;
  /** 本次折叠的支线数。 */
  folded: number;
  /** 教学轮（主线）。 */
  chat: ChatTurn;
}

/** 一个领域的完整读侧快照（与 CLI `inspect` 同源）。 */
export interface Snapshot {
  domain_id: string;
  domain_name: string | null;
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

// ───────────────────────── 课程修订（Rust `research::revise` 的镜像） ─────────────────────────

/** 修订来源引用：简写 id，或带源内定位的完整形状。 */
export type SourceRefSubmission = string | { id: string; locator: string | null };

/** 新增节点（`CourseRevisionSubmission.add_nodes`）。 */
export interface NewNode {
  label: string;
  parent: string;
  placement: string;
  reference: string | null;
  evidence: string;
  summary: string | null;
  sources: SourceRefSubmission[];
  reason: string;
}

/** 移动 / 改挂载 / 重排节点。 */
export interface MoveNode {
  node: string;
  parent: string;
  placement: string;
  reference: string | null;
  reason: string;
}

/** 重命名节点。 */
export interface RenameNode {
  node: string;
  label: string;
  reason: string;
}

/** 撤下节点（retire，可恢复）。 */
export interface RetireNode {
  node: string;
  reason: string;
}

/** 新增依赖边。 */
export interface NewEdge {
  pre: string;
  suc: string;
  kind: string;
  reason: string;
}

/** 写 / 改一条分章规格。 */
export interface SpecRevision {
  node: string;
  objectives: string[];
  scope_in: string[];
  scope_out: string[];
  terms: string[];
  evidence_ids: string[];
  length_budget: string | null;
  acceptance: string[];
  reason: string;
}

/** 一份完整的课程修订方案（`CourseRevisionSubmission` 的镜像）。 */
export interface CourseRevisionSubmission {
  add_nodes: NewNode[];
  move_nodes: MoveNode[];
  rename_nodes: RenameNode[];
  retire_nodes: RetireNode[];
  add_edges: NewEdge[];
  specs: SpecRevision[];
  start_node: string | null;
  notes: string;
}

/** 干跑报告：方案能不能应用、会碰到哪些上限。 */
export interface DryRunReport {
  ok: boolean;
  violations: string[];
  warnings: string[];
  missing_specs: number;
  node_count: number;
  branch_count: number;
}

/** 已应用（或干跑时计划应用）的改动计数。 */
export interface RevisionApplied {
  added: number;
  moved: number;
  renamed: number;
  retired: number;
  edges: number;
  specs: number;
  start_node_id: string | null;
  warnings: string[];
  missing_specs: number;
  backup_path: string | null;
}

/** 修订规划结果：改动清单 + 干跑报告。 */
export interface RevisionPlanResult {
  proposal: CourseRevisionSubmission;
  dry_run: DryRunReport;
}

/** 重开课程的结果。 */
export interface RestartReport {
  archived_session: string | null;
  nodes_reset: number;
  current_node_id: string | null;
}
