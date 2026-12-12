//! 图谱结构契约的**类型与词表**（build 阶段 ```json 围栏块的形状）。
//!
//! 这里只放数据形状与合法词表；解析见 [`super::parse`]，校验见 [`super::validate`]。

use serde::Deserialize;

/// 全景图深度上限：根 = 1；默认三层，确需细分时最多第 5 层。
///
/// 生成期校验器与运行期改挂载共用这一个上限（`db::tree` 直接 re-export）。
pub const MAX_DEPTH: u32 = 5;

/// 节点。
#[derive(Debug, Clone, Deserialize)]
pub struct NodeSpec {
    /// 图内 id（仅本次输出内唯一；落库时重编号）。
    pub id: String,
    /// 节点名。
    pub label: String,
    /// 一句话概述（可选）。
    #[serde(default)]
    pub summary: Option<String>,
    /// 父节点 id（根为 null/缺省）。
    #[serde(default)]
    pub parent: Option<String>,
    /// 声明深度（校验器另行重算并比对）。
    #[serde(default)]
    pub depth: Option<u32>,
    /// 深浅档（指引 / 仅认识 / 方向指引 / 学习 …）。
    #[serde(default)]
    pub tier: String,
    /// 依据等级（三档词表，硬校验）。
    pub evidence: String,
    /// 来源引用（`sources[].id`；可空）。
    #[serde(default)]
    pub sources: Vec<SourceRef>,
}

/// 依赖边（前置 → 后继）。
#[derive(Debug, Clone, Deserialize)]
pub struct EdgeSpec {
    /// 前置节点 id。
    pub pre: String,
    /// 后继节点 id。
    pub suc: String,
    /// 边类型（prereq / related）。
    #[serde(default = "default_kind")]
    pub kind: String,
    /// 一句为什么：前置理由 / 相关在哪（可选）。
    #[serde(default)]
    pub note: Option<String>,
}

/// 边解释的防御性长度上限；工具层不因超长拒收，落库时截断。
pub const MAX_EDGE_NOTE: usize = 120;

fn default_kind() -> String {
    "prereq".to_string()
}

/// 术语。
#[derive(Debug, Clone, Deserialize)]
pub struct TermSpec {
    /// 术语。
    pub term: String,
    /// 常见叫法（英文名 / 缩写 / 译名；提及扫描用，可选）。
    #[serde(default)]
    pub aliases: Vec<String>,
    /// ≤15 字的一句话解释（chip 的 hover 靠它；可选——老形状没有这个字段）。
    #[serde(default)]
    pub definition: Option<String>,
    /// 认识等级。
    #[serde(default)]
    pub familiarity: String,
    /// 挂图节点 id（可选）。
    #[serde(default)]
    pub node: Option<String>,
    /// 前置术语名（未接触前置 → 标"待补"，不递归展开）。
    #[serde(default)]
    pub prereqs: Vec<String>,
    /// 术语出处（`sources[].id`；可空）。
    #[serde(default)]
    pub source: Option<String>,
}

/// 来源引用：允许只写 id 的简写，或带源内定位的完整形状。
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum SourceRef {
    /// 简写：`"S1"`。
    Id(String),
    /// 完整：`{"id":"S1","locator":"第 3 章"}`。
    Full {
        /// 来源 id。
        id: String,
        /// 源内定位（章节 / 页码 / 段落）。
        #[serde(default)]
        locator: Option<String>,
    },
}

impl SourceRef {
    /// 来源 id。
    pub fn id(&self) -> &str {
        match self {
            SourceRef::Id(id) => id,
            SourceRef::Full { id, .. } => id,
        }
    }

    /// 源内定位（可空）。
    pub fn locator(&self) -> Option<&str> {
        match self {
            SourceRef::Id(_) => None,
            SourceRef::Full { locator, .. } => locator.as_deref(),
        }
    }
}

/// 来源指纹（回溯用）：锚定 > 目录级 > 参考。
#[derive(Debug, Clone, Deserialize)]
pub struct SourceSpec {
    /// 图内短 id（本块内唯一）。
    pub id: String,
    /// 标题。
    pub title: String,
    /// 网址（联网源才有）。
    #[serde(default)]
    pub url: Option<String>,
    /// 等级（三档词表，硬校验）。
    pub grade: String,
    /// 内容指纹（hash / 引用定位）。
    #[serde(default)]
    pub fingerprint: String,
}

/// 路径过程记录（岔路 / 待补节点）。
#[derive(Debug, Clone, Deserialize)]
pub struct PathEntrySpec {
    /// 类型：`digression`（岔路）/ `pending`（待补）。
    pub kind: String,
    /// 关联节点 id（可选）。
    #[serde(default)]
    pub node: Option<String>,
    /// 说明。
    #[serde(default)]
    pub note: String,
}

/// 图谱结构化输出。
#[derive(Debug, Clone, Deserialize)]
pub struct GraphSpec {
    /// 节点。
    pub nodes: Vec<NodeSpec>,
    /// 依赖边。
    #[serde(default)]
    pub edges: Vec<EdgeSpec>,
    /// 术语表。
    #[serde(default)]
    pub terms: Vec<TermSpec>,
    /// 建议路径（节点 id 序列）。
    #[serde(default)]
    pub path: Vec<String>,
    /// 来源清单（检索阶段产出；可空）。
    #[serde(default)]
    pub sources: Vec<SourceSpec>,
    /// 路径过程记录（岔路 / 待补；可空）。
    #[serde(default)]
    pub path_entries: Vec<PathEntrySpec>,
}

/// 依据等级合法词表（与 schema node.evidence_grade 对齐）。
pub const EVIDENCE_GRADES: [&str; 3] = ["锚定依据", "仅联网源", "属推断待验"];

/// 来源等级合法词表（与 schema source.grade 对齐）。
pub const SOURCE_GRADES: [&str; 3] = ["锚定", "目录级", "参考"];

/// 依赖边类型合法词表（与 schema edge.kind 对齐）。
pub const EDGE_KINDS: [&str; 2] = ["prereq", "related"];

/// 路径记录类型合法词表（与 schema path_entry.kind 对齐）。
pub const PATH_ENTRY_KINDS: [&str; 2] = ["digression", "pending"];
