//! 课程修订契约：`submit_course_revision` 的改动清单。
//!
//! 工具层只做**形状 / 词表 / 必填**门槛；改动能不能落到图上（节点数、分支数、
//! 深度、label 唯一、证据门槛、规格前置）由编排层按整张图干跑校验。
//! 所以这里的字段刻意不带 `role` / `order_index` / `prereqs`——它们是图谱算出来的，
//! 不让模型写。

use serde::{Deserialize, Serialize};

use crate::domain::graph::SourceRefSubmission;

/// 单次修订最多加几个节点（够补一个分支的厚度，又不至于整图重排）。
pub const MAX_ADDED_NODES: usize = 24;
/// 单次修订最多移动几个节点。
pub const MAX_MOVED_NODES: usize = 24;
/// 单次修订最多改几个名字。
pub const MAX_RENAMED_NODES: usize = 24;
/// 单次修订最多撤下几个节点。
pub const MAX_RETIRED_NODES: usize = 24;
/// 单次修订最多加几条依赖边。
pub const MAX_ADDED_EDGES: usize = 48;
/// 单次修订最多写几条分章规格（新增节点 + 顺手改的旧规格）。
pub const MAX_SPECS: usize = 48;

/// 节点相对兄弟的位置词表。
pub const PLACEMENTS: [&str; 4] = ["first", "last", "before", "after"];
/// 依赖边类型词表（与图谱校验器同口径）。
pub const EDGE_KINDS: [&str; 2] = ["prereq", "related"];

/// 一份完整的课程修订方案（一个修订轮只收一份）。
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct CourseRevisionSubmission {
    /// 新增节点。
    #[serde(default)]
    pub add_nodes: Vec<NewNode>,
    /// 移动 / 改挂载 / 重排现有节点。
    #[serde(default)]
    pub move_nodes: Vec<MoveNode>,
    /// 重命名现有节点。
    #[serde(default)]
    pub rename_nodes: Vec<RenameNode>,
    /// 撤下（retire，可恢复）现有节点。
    #[serde(default)]
    pub retire_nodes: Vec<RetireNode>,
    /// 新增依赖边。
    #[serde(default)]
    pub add_edges: Vec<NewEdge>,
    /// 写 / 改分章规格。
    #[serde(default)]
    pub specs: Vec<SpecRevision>,
    /// 可选：修订后的建议起点（节点名或 id）；重开课程时用它定位置。
    #[serde(default)]
    pub start_node: Option<String>,
    /// 没有可行改动时，用一句话说明为什么（允许空改动 + notes）。
    #[serde(default)]
    pub notes: String,
}

/// 新增节点。
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct NewNode {
    /// 节点名（全图唯一）。
    pub label: String,
    /// 挂在哪个节点下（节点名或 id）。
    pub parent: String,
    /// 相对兄弟的位置：first / last / before / after（缺省 last）。
    #[serde(default = "default_placement")]
    pub placement: String,
    /// before / after 的参照兄弟（节点名或 id）。
    #[serde(default)]
    pub reference: Option<String>,
    /// 依据等级（三档词表）。
    pub evidence: String,
    /// 一句话概述。
    #[serde(default)]
    pub summary: Option<String>,
    /// 来源引用（只能是图谱里已有的来源 id）。
    #[serde(default)]
    pub sources: Vec<SourceRefSubmission>,
    /// 为什么加它。
    #[serde(default)]
    pub reason: String,
}

/// 移动节点（改挂载 + 排位）。
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct MoveNode {
    /// 要移动的节点（节点名或 id）。
    pub node: String,
    /// 新的父节点（节点名或 id）。
    pub parent: String,
    /// 相对兄弟的位置：first / last / before / after（缺省 last）。
    #[serde(default = "default_placement")]
    pub placement: String,
    /// before / after 的参照兄弟（节点名或 id）。
    #[serde(default)]
    pub reference: Option<String>,
    /// 为什么移它。
    #[serde(default)]
    pub reason: String,
}

/// 重命名节点。
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct RenameNode {
    /// 要改名的节点（节点名或 id）。
    pub node: String,
    /// 新名字（全图唯一）。
    pub label: String,
    /// 为什么改。
    #[serde(default)]
    pub reason: String,
}

/// 撤下节点（retire，可恢复；有子节点时编排层会要求先挪走子节点）。
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct RetireNode {
    /// 要撤下的节点（节点名或 id）。
    pub node: String,
    /// 为什么撤。
    pub reason: String,
}

/// 新增依赖边（前置 → 后继）。
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct NewEdge {
    /// 前置节点（节点名或 id）。
    pub pre: String,
    /// 后继节点（节点名或 id）。
    pub suc: String,
    /// 边类型：prereq / related。
    #[serde(default = "default_edge_kind")]
    pub kind: String,
    /// 为什么加。
    #[serde(default)]
    pub reason: String,
}

/// 写 / 改一条分章规格。
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SpecRevision {
    /// 节点（节点名或 id；新加的节点用它的 label）。
    pub node: String,
    /// 可验证的学习目标。
    pub objectives: Vec<String>,
    /// 讲什么。
    #[serde(default)]
    pub scope_in: Vec<String>,
    /// 不讲什么。
    #[serde(default)]
    pub scope_out: Vec<String>,
    /// 术语名（只能引用术语表里已有的）。
    #[serde(default)]
    pub terms: Vec<String>,
    /// 来源 id（只能引用已抓取 / 已有的来源）。
    #[serde(default)]
    pub evidence_ids: Vec<String>,
    /// 篇幅预算（自由文本，可省）。
    #[serde(default)]
    pub length_budget: Option<String>,
    /// 验收点。
    pub acceptance: Vec<String>,
    /// 为什么这么写。
    #[serde(default)]
    pub reason: String,
}

fn default_placement() -> String {
    "last".to_string()
}

fn default_edge_kind() -> String {
    "prereq".to_string()
}
