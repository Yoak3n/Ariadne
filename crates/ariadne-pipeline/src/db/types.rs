//! 学习状态库的行类型与聚合快照（对外 IPC / CLI 共用的形状）。
//!
//! 全部派生 `Serialize`：CLI 的 `--json` 与 Tauri 的 IPC 直接复用同一形状，
//! 避免在两端各写一份 DTO 造成漂移。

/// 行为信号类型词表（与 schema behavior_signal.kind 对齐）。
pub const SIGNAL_KINDS: [&str; 4] = ["question_asked", "check_error", "digression", "user_mark"];

/// 术语认识等级词表（与 schema `term.familiarity` 的 CHECK 对齐）。
///
/// 顺序即深浅：登记、升级、digest 分组都按这个次序。
pub const FAMILIARITIES: [&str; 4] = ["没见过", "见过", "查过", "已掌握"];

/// 术语一句话解释的长度上限（设计 5.7 要求 ≤15 字，留余量给贴身比喻）。
///
/// 工具层超了**拒收**（模型可以改短重来）；生成期落库超了**截断**
/// （一个装饰性字段不该让整块图谱落不了库）。
pub const MAX_DEFINITION: usize = 40;

/// 术语别名的长度上限（别名只做提及匹配，不参与 `term` 的唯一键）。
pub const MAX_ALIAS: usize = 30;

/// 图谱落库报告（含标签 → 行 id 映射，供卡片挂载解析）。
#[derive(Debug, Clone, Default)]
pub struct GraphInsert {
    /// 节点行数。
    pub node_count: usize,
    /// 边行数。
    pub edge_count: usize,
    /// 术语行数。
    pub term_count: usize,
    /// 来源行数。
    pub source_count: usize,
    /// 其中**带抓取指纹**（`fetch_source` 真抓过）的来源条数。
    pub fetched_source_count: usize,
    /// 节点 ↔ 来源链接数。
    pub link_count: usize,
    /// 术语前置依赖数。
    pub prereq_count: usize,
    /// 路径过程记录数。
    pub path_entry_count: usize,
    /// label → node.id（落库行 id）。
    pub label_ids: std::collections::HashMap<String, String>,
    /// 根节点行 id。
    pub root_id: String,
}

/// 一轮落卡的结果（落卡是**幂等**的：同域同概念的活跃卡只留一张）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CardFlush {
    /// 真正写进去的卡片数。
    pub inserted: usize,
    /// 被库级去重跳过的概念（同域已有活跃同概念卡）——不是错误，但**要留痕**：
    /// 事后能分清「没想落」与「想落被库拦下」。
    pub skipped: Vec<String>,
}

/// 领域行（读侧：领域选择器用）。
#[derive(Debug, Clone, serde::Serialize)]
pub struct DomainRow {
    /// 领域行 id。
    pub id: String,
    /// 用户学习需求（稳定键：续跑 / 前端定位）。
    pub name: String,
    /// 课程名（agent 从需求 + 资料推断；老库为空时已回落为 `name`）。
    pub title: String,
    /// 课程目录（源码/实验用；没有则为空）。
    pub course_dir: Option<String>,
    /// 创建时间。
    pub created_at: String,
}

/// 领域概览（读侧：11 张表行数一次取齐）。
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct Overview {
    /// domain 行数（恒为 1）。
    pub domain: i64,
    /// 节点数。
    pub node: i64,
    /// 依赖边数。
    pub edge: i64,
    /// 来源数。
    pub source: i64,
    /// 节点↔来源链接数。
    pub node_source: i64,
    /// 术语数。
    pub term: i64,
    /// 术语前置依赖数。
    pub term_prereq: i64,
    /// 路径状态行数。
    pub path_state: i64,
    /// 路径过程记录数。
    pub path_entry: i64,
    /// 行为信号数。
    pub behavior_signal: i64,
    /// 卡片数。
    pub card: i64,
}

/// 边行（读侧投影：依赖关系）。
///
/// 画布要连线、还要按 `kind` 区分「依赖」（prereq，可开关的叠加层）与「相关」。
#[derive(Debug, Clone, serde::Serialize)]
pub struct EdgeRow {
    /// 边行 id。
    pub id: String,
    /// 前置节点行 id（先学 pre）。
    pub pre_id: String,
    /// 后继节点行 id（后学 suc）。
    pub suc_id: String,
    /// 边类型（`prereq` / `related`）。
    pub kind: String,
    /// 一句为什么：前置理由 / 相关在哪（可空）。
    pub note: Option<String>,
}

/// 节点行（读侧投影）。
#[derive(Debug, Clone, serde::Serialize)]
pub struct NodeRow {
    /// 节点行 id。
    pub id: String,
    /// 节点名。
    pub label: String,
    /// 呈现树父节点行 id。
    pub parent_id: Option<String>,
    /// 重算深度。
    pub depth: i64,
    /// 深度计数域（全景 / 子图）。
    pub scope: String,
    /// 生命周期。
    pub lifecycle: String,
    /// 依据等级。
    pub evidence_grade: String,
}

/// 来源行（读侧投影）。
#[derive(Debug, Clone, serde::Serialize)]
pub struct SourceRow {
    /// 来源行 id。
    pub id: String,
    /// 等级（锚定 / 目录级 / 参考）。
    pub grade: String,
    /// 标题。
    pub title: String,
    /// 网址（联网源才有）。
    pub url: Option<String>,
    /// 用户资料的正文路径（相对 research 工作区；网页来源为空）。
    pub path: Option<String>,
    /// 内容指纹。
    pub fingerprint: String,
    /// 引入方式（user / web）。
    pub imported_by: String,
    /// 本次运行抓取时间（只有 `fetch_source` 真抓过的来源才有）。
    pub fetched_at: Option<String>,
    /// 抓取正文的短指纹（复核用；同上，只有真抓过才有）。
    pub content_hash: Option<String>,
    /// 正文开头片段（人工眼验用）。
    pub snippet: Option<String>,
}

/// 一个节点挂的材料锚点（教学 / 检查读侧）。
///
/// `locator` 是 build 阶段写在 `node_source` 里的源内定位；`path` 是用户资料的
/// 正文路径（相对 research 工作区）。两者一直有列，这一层是把它们读出来。
#[derive(Debug, Clone, serde::Serialize)]
pub struct MaterialRow {
    /// 来源行 id。
    pub source_id: String,
    /// 来源标题。
    pub title: String,
    /// 依据等级（锚定 / 目录级 / 参考）。
    pub grade: String,
    /// 网址（联网源才有）。
    pub url: Option<String>,
    /// 用户资料的正文路径（相对 research 工作区；网页来源为空）。
    pub path: Option<String>,
    /// 源内定位（章节 / 页码 / 段落）。
    pub locator: Option<String>,
    /// 抓取正文的指纹（16 位；网页来源的回读文件名即完整指纹，见 `spill_file_name`）。
    pub content_hash: Option<String>,
    /// 正文开头片段。
    pub snippet: Option<String>,
}

/// 术语的前置依赖（读侧投影：前置术语名 + 它自己的认识等级）。
///
/// 带上等级是为了让调用方能标出「**未接触**的前置」——设计 5.7 的递归爆炸治理：
/// 解释边界由依赖图决定，不由模型倾诉欲决定。
#[derive(Debug, Clone, serde::Serialize)]
pub struct TermPrereq {
    /// 前置术语名。
    pub term: String,
    /// 前置术语的认识等级。
    pub familiarity: String,
}

impl TermPrereq {
    /// 是否属于「用户还没接触」的前置（没见过 = 需要先补，别展开）。
    pub fn is_unmet(&self) -> bool {
        self.familiarity == "没见过"
    }
}

/// 术语行（读侧投影）。
#[derive(Debug, Clone, serde::Serialize)]
pub struct TermRow {
    /// 术语行 id。
    pub id: String,
    /// 术语。
    pub term: String,
    /// 常见叫法（英文名 / 缩写 / 译名；生成期写入，提及扫描用）。
    pub aliases: Vec<String>,
    /// ≤15 字的一句话解释（chip hover 用；未登记为 NULL）。
    pub definition: Option<String>,
    /// 认识等级。
    pub familiarity: String,
    /// 挂图节点行 id（没挂上为 NULL）。
    pub node_id: Option<String>,
    /// 出处来源行 id（无出处为 NULL）。
    pub source_id: Option<String>,
    /// 前置依赖（含各自的认识等级）。
    pub prereqs: Vec<TermPrereq>,
}

/// 一处术语提及（读侧派生投影：术语在哪个结构文本里被提到）。
///
/// 不落库：正文/规格/卡片一改，下一次读侧重算即可，避免维护一套会过期的
/// 提及状态机。`host_kind` / `field` 是给人看的来源分类，不是数据库枚举。
#[derive(Debug, Clone, serde::Serialize)]
pub struct TermMentionRow {
    /// 术语行 id。
    pub term_id: String,
    /// 术语名（展示用）。
    pub term: String,
    /// 宿主类型：`node`（节点概述）/ `spec`（分章规格）/ `card`（卡片）。
    pub host_kind: String,
    /// 宿主行 id（node_id 或 card_id）。
    pub host_id: String,
    /// 可跳转的节点行 id（节点概述 / 规格节点 / 卡片锚点）。
    pub node_id: Option<String>,
    /// 宿主展示名（节点名 / 卡片 concept）。
    pub host_label: String,
    /// 命中字段（概述 / 学习目标 / 讲什么 / 不讲什么 / 验收点 / 一句话）。
    pub field: String,
    /// 命中处的短句（给人眼验）。
    pub snippet: String,
}

/// 卡片行（读侧投影）。
#[derive(Debug, Clone, serde::Serialize)]
pub struct CardRow {
    /// 卡片行 id（处置操作要用）。
    pub id: String,
    /// 概念名。
    pub concept: String,
    /// 一句话表述。
    pub one_line: String,
    /// 挂载节点行 id。
    pub anchor_node_id: Option<String>,
    /// 依据等级。
    pub source_grade: String,
    /// 落卡理由（三类之一）。
    pub reason: String,
    /// 沉淀来源（三类之一）。
    pub origin: String,
    /// 疑问标记。
    pub doubt_flag: i64,
    /// creator 角色（系统写入）。
    pub creator_role: String,
    /// creator turn。
    pub creator_turn: Option<String>,
    /// 落卡所在的支线（主干与生成线为 NULL）——术语追问凭它回会话取完整回答。
    pub creator_branch: Option<String>,
}

/// 行为信号行（读侧投影）。
#[derive(Debug, Clone, serde::Serialize)]
pub struct SignalRow {
    /// 信号类型。
    pub kind: String,
    /// 分类（错在哪类）。
    pub category: Option<String>,
    /// 明细。
    pub detail: Option<String>,
    /// 指回事件流。
    pub event_seq: Option<String>,
    /// 记录时间。
    pub created_at: String,
}

/// 路径过程记录行（读侧投影：岔路 / 待补）。
#[derive(Debug, Clone, serde::Serialize)]
pub struct PathEntryRow {
    /// 记录行 id。
    pub id: String,
    /// 类型：`digression`（岔路）/ `pending`（待补）。
    pub kind: String,
    /// 关联节点行 id（可空）。
    pub node_id: Option<String>,
    /// 说明。
    pub note: Option<String>,
    /// 解决时间（未解决为 NULL）。
    pub resolved_at: Option<String>,
    /// 创建时间。
    pub created_at: String,
}

/// 已撤下的节点（回收站）。
#[derive(Debug, Clone, serde::Serialize)]
pub struct RetiredNode {
    /// 节点行 id。
    pub id: String,
    /// 节点名。
    pub label: String,
    /// 撤下时间。
    pub retired_at: Option<String>,
    /// 撤下理由。
    pub retire_reason: Option<String>,
}

/// 已撤下的卡片（回收站）。
#[derive(Debug, Clone, serde::Serialize)]
pub struct RetiredCard {
    /// 卡片行 id。
    pub id: String,
    /// 概念名。
    pub concept: String,
    /// 撤下时间。
    pub retired_at: Option<String>,
    /// 撤下理由。
    pub retire_reason: Option<String>,
}

/// 回收站（可恢复的撤下物）。
#[derive(Debug, Clone, serde::Serialize)]
pub struct Trash {
    /// 已撤下的节点。
    pub nodes: Vec<RetiredNode>,
    /// 已撤下的卡片。
    pub cards: Vec<RetiredCard>,
}

/// 研究计划行（读侧投影；计划即状态）。
#[derive(Debug, Clone, serde::Serialize)]
pub struct ResearchPlanRow {
    /// 计划行 id。
    pub id: String,
    /// 领域行 id。
    pub domain_id: String,
    /// 创建时间。
    pub created_at: String,
}

/// 研究步骤行（读侧投影；四态：pending / running / completed / blocked）。
#[derive(Debug, Clone, serde::Serialize)]
pub struct ResearchStepRow {
    /// 步骤行 id（`close_step` 的引用键）。
    pub id: String,
    /// 所属计划行 id。
    pub plan_id: String,
    /// 计划内顺序（1 起）。
    pub seq: i64,
    /// 子问题。
    pub question: String,
    /// 检索式 / 目标来源等级（模型给的提示；无则 None）。
    pub search_hint: Option<String>,
    /// 状态（四态）。
    pub status: String,
    /// 执行结果摘要（`close_step` 写下；未收尾为 None）。
    pub execution_res: Option<String>,
    /// 创建时间。
    pub created_at: String,
    /// 更新时间。
    pub updated_at: String,
}

/// 分章规格行（读侧投影；P3 提纲活文档的分章规格）。
///
/// 与图谱同形（1:1 节点）、有序（`order_index` 与阅读序同源）、层级分明
/// （`role` 由深度推出）；父子关系不重复存——层级看 `node.parent_id`。
#[derive(Debug, Clone, serde::Serialize)]
pub struct ChapterSpecRow {
    /// 规格行 id。
    pub id: String,
    /// 对应节点行 id。
    pub node_id: String,
    /// 角色（章 / 节 / 条目，由深度推出）。
    pub role: String,
    /// 阅读序位置（0 起；与 `list_nodes` 同序）。
    pub order_index: i64,
    /// 可验证的学习目标。
    pub objectives: Vec<String>,
    /// 讲什么。
    pub scope_in: Vec<String>,
    /// 不讲什么。
    pub scope_out: Vec<String>,
    /// 前置节点行 id（来自依赖边）。
    pub prereqs: Vec<String>,
    /// 术语名（可在 term 表解析）。
    pub terms: Vec<String>,
    /// 证据来源行 id（必须是已抓取过的 source）。
    pub evidence_ids: Vec<String>,
    /// 篇幅预算（自由文本，可省）。
    pub length_budget: Option<String>,
    /// 验收点（写作阶段的检查项）。
    pub acceptance: Vec<String>,
    /// 状态（draft / ready）。
    pub status: String,
}

/// 计划落库报告（编排层留痕用）。
#[derive(Debug, Clone)]
pub struct PlanInsert {
    /// 计划行 id。
    pub plan_id: String,
    /// 步骤数。
    pub step_count: usize,
}

/// 计划执行概览（收尾报告用）。
#[derive(Debug, Clone, Default)]
pub struct PlanSummary {
    /// 步骤总数。
    pub total: i64,
    /// 已完成数。
    pub completed: i64,
    /// 受阻数。
    pub blocked: i64,
    /// 未覆盖数（pending + running）。
    pub uncovered: i64,
}

/// 分布项（枚举值 → 计数）。
#[derive(Debug, Clone, serde::Serialize)]
pub struct Bucket {
    /// 枚举值。
    pub key: String,
    /// 计数。
    pub count: i64,
}

/// 一个领域的完整读侧快照（CLI `inspect` 与前端首屏共用）。
#[derive(Debug, Clone, serde::Serialize)]
pub struct Snapshot {
    /// 领域行 id。
    pub domain_id: String,
    /// 领域名。
    pub domain_name: Option<String>,
    /// 路径当前位置（节点行 id；无则 None）。
    pub current_node_id: Option<String>,
    /// 11 表概览。
    pub overview: Overview,
    /// 落卡理由分布。
    pub cards_by_reason: Vec<Bucket>,
    /// 节点列表（按深度、标签排序）。
    pub nodes: Vec<NodeRow>,
    /// 依赖边列表（画布连线用；`kind` 区分依赖与相关）。
    pub edges: Vec<EdgeRow>,
    /// 来源清单。
    pub sources: Vec<SourceRow>,
    /// 术语表。
    pub terms: Vec<TermRow>,
    /// 卡片列表。
    pub cards: Vec<CardRow>,
    /// 行为信号列表。
    pub signals: Vec<SignalRow>,
    /// 路径过程记录（岔路 / 待补）。
    pub path_entries: Vec<PathEntryRow>,
}
