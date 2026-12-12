//! 图谱提交契约：`submit_graph` 的批形状（工具层收集，编排层校验落库）。
//!
//! 与 `ariadne-pipeline::graph::types` 的 `GraphSpec` 同形但**独立定义**：
//! 能力层不能反向依赖领域层；转换（`From<GraphSubmission> for GraphSpec`）
//! 留在 pipeline 侧。字段缺省全部可空——允许分批提交。

use serde::{Deserialize, Serialize};

/// 单次最多提交的节点数（分批提交，避免一次吐整图）。
pub const MAX_NODES_PER_CALL: usize = 12;
/// 单次最多提交的依赖边数。
pub const MAX_EDGES_PER_CALL: usize = 20;
/// 单次最多提交的术语数。
pub const MAX_TERMS_PER_CALL: usize = 20;
/// 单次最多提交的来源数。
pub const MAX_SOURCES_PER_CALL: usize = 20;
/// 单次最多提交的路径记录数。
pub const MAX_PATH_ENTRIES_PER_CALL: usize = 20;

/// 依据等级合法词表（与图谱校验器同口径）。
pub const EVIDENCE_GRADES: [&str; 3] = ["锚定依据", "仅联网源", "属推断待验"];
/// 来源等级合法词表。
pub const SOURCE_GRADES: [&str; 3] = ["锚定", "目录级", "参考"];
/// 路径记录类型。
pub const PATH_ENTRY_KINDS: [&str; 2] = ["digression", "pending"];

/// 一批图谱提交（也作为累积后的完整形状）。
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct GraphSubmission {
    /// 节点。
    #[serde(default)]
    pub nodes: Vec<NodeSubmission>,
    /// 依赖边（前置 → 后继）。
    #[serde(default)]
    pub edges: Vec<EdgeSubmission>,
    /// 术语。
    #[serde(default)]
    pub terms: Vec<TermSubmission>,
    /// 来源。
    #[serde(default)]
    pub sources: Vec<SourceSubmission>,
    /// 建议路径（节点 id 序列）。
    #[serde(default)]
    pub path: Vec<String>,
    /// 路径过程记录（岔路 / 待补）。
    #[serde(default)]
    pub path_entries: Vec<PathEntrySubmission>,
}

/// 节点。
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct NodeSubmission {
    /// 图内 id（跨批次唯一）。
    pub id: String,
    /// 节点名。
    pub label: String,
    /// 一句话概述。
    #[serde(default)]
    pub summary: Option<String>,
    /// 父节点 id（根省略）。
    #[serde(default)]
    pub parent: Option<String>,
    /// 声明深度（校验器重算比对）。
    #[serde(default)]
    pub depth: Option<u32>,
    /// 深浅档（学习 / 仅认识 / 指引 …）。
    #[serde(default)]
    pub tier: String,
    /// 依据等级（三档词表）。
    pub evidence: String,
    /// 来源引用（`sources[].id`）。
    #[serde(default)]
    pub sources: Vec<SourceRefSubmission>,
}

/// 依赖边。
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct EdgeSubmission {
    /// 前置节点 id。
    pub pre: String,
    /// 后继节点 id。
    pub suc: String,
    /// 边类型（缺省 prereq）。
    #[serde(default = "default_edge_kind")]
    pub kind: String,
    /// 一句为什么：前置理由 / 相关在哪（可选）。
    #[serde(default)]
    pub note: Option<String>,
}

fn default_edge_kind() -> String {
    "prereq".to_string()
}

/// 术语。
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct TermSubmission {
    /// 术语名。
    pub term: String,
    /// 常见叫法（英文名 / 缩写 / 译名；提及扫描用，可选）。
    #[serde(default)]
    pub aliases: Vec<String>,
    /// ≤15 字的一句话解释。
    #[serde(default)]
    pub definition: Option<String>,
    /// 认识等级。
    #[serde(default)]
    pub familiarity: String,
    /// 挂图节点 id。
    #[serde(default)]
    pub node: Option<String>,
    /// 前置术语名。
    #[serde(default)]
    pub prereqs: Vec<String>,
    /// 术语出处（`sources[].id`）。
    #[serde(default)]
    pub source: Option<String>,
}

/// 来源。
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SourceSubmission {
    /// 图内短 id（跨批次唯一）。
    pub id: String,
    /// 标题。
    pub title: String,
    /// 网址（联网源才有）。
    #[serde(default)]
    pub url: Option<String>,
    /// 等级（锚定 / 目录级 / 参考）。
    pub grade: String,
    /// 内容指纹（回溯用）。
    #[serde(default)]
    pub fingerprint: String,
}

/// 来源引用：只写 id 或带源内定位的完整形状。
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(untagged)]
pub enum SourceRefSubmission {
    /// 简写 `"S1"`。
    Id(String),
    /// 完整 `{"id":"S1","locator":"第 3 章"}`。
    Full {
        /// 来源 id。
        id: String,
        /// 源内定位。
        #[serde(default)]
        locator: Option<String>,
    },
}

/// 路径过程记录。
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PathEntrySubmission {
    /// 类型：`digression` / `pending`。
    pub kind: String,
    /// 关联节点 id。
    #[serde(default)]
    pub node: Option<String>,
    /// 说明。
    #[serde(default)]
    pub note: String,
}

/// 批级校验：数量上限 + 必填字段 + 词表（结构完整性由编排层的图谱校验器负责）。
pub(super) fn validate_batch(batch: &GraphSubmission) -> Result<(), String> {
    if batch.nodes.len() > MAX_NODES_PER_CALL {
        return Err(format!(
            "单次最多提交 {MAX_NODES_PER_CALL} 个节点（收到 {}）；请分批",
            batch.nodes.len()
        ));
    }
    if batch.edges.len() > MAX_EDGES_PER_CALL {
        return Err(format!(
            "单次最多提交 {MAX_EDGES_PER_CALL} 条边（收到 {}）",
            batch.edges.len()
        ));
    }
    if batch.terms.len() > MAX_TERMS_PER_CALL {
        return Err(format!(
            "单次最多提交 {MAX_TERMS_PER_CALL} 个术语（收到 {}）",
            batch.terms.len()
        ));
    }
    if batch.sources.len() > MAX_SOURCES_PER_CALL {
        return Err(format!(
            "单次最多提交 {MAX_SOURCES_PER_CALL} 个来源（收到 {}）",
            batch.sources.len()
        ));
    }
    if batch.path_entries.len() > MAX_PATH_ENTRIES_PER_CALL {
        return Err(format!(
            "单次最多提交 {MAX_PATH_ENTRIES_PER_CALL} 条路径记录（收到 {}）",
            batch.path_entries.len()
        ));
    }
    for node in &batch.nodes {
        if node.id.trim().is_empty() || node.label.trim().is_empty() {
            return Err("节点 id / label 不能为空".to_string());
        }
        if !EVIDENCE_GRADES.contains(&node.evidence.as_str()) {
            return Err(format!(
                "节点「{}」的 evidence 只能是 {:?}",
                node.label, EVIDENCE_GRADES
            ));
        }
    }
    for edge in &batch.edges {
        if edge.pre.trim().is_empty() || edge.suc.trim().is_empty() {
            return Err("边的 pre / suc 不能为空".to_string());
        }
    }
    for term in &batch.terms {
        if term.term.trim().is_empty() {
            return Err("术语名不能为空".to_string());
        }
    }
    for source in &batch.sources {
        if source.id.trim().is_empty() || source.title.trim().is_empty() {
            return Err("来源 id / title 不能为空".to_string());
        }
        if !SOURCE_GRADES.contains(&source.grade.as_str()) {
            return Err(format!(
                "来源「{}」的 grade 只能是 {:?}",
                source.title, SOURCE_GRADES
            ));
        }
    }
    for entry in &batch.path_entries {
        if !PATH_ENTRY_KINDS.contains(&entry.kind.as_str()) {
            return Err(format!(
                "path_entries.kind 只能是 {:?}（收到 {}）",
                PATH_ENTRY_KINDS, entry.kind
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_rejects_unknown_evidence_grade() {
        let batch: GraphSubmission = serde_json::from_value(serde_json::json!({
            "nodes": [{ "id": "n1", "label": "甲", "evidence": "A" }]
        }))
        .unwrap();
        assert!(validate_batch(&batch).is_err());
    }

    #[test]
    fn batch_caps_batch_size() {
        let nodes: Vec<_> = (0..MAX_NODES_PER_CALL + 1)
            .map(|i| serde_json::json!({ "id": format!("n{i}"), "label": "甲", "evidence": "属推断待验" }))
            .collect();
        let batch: GraphSubmission =
            serde_json::from_value(serde_json::json!({ "nodes": nodes })).unwrap();
        assert!(validate_batch(&batch).is_err());
    }

    #[test]
    fn source_ref_accepts_both_shapes() {
        let batch: GraphSubmission = serde_json::from_value(serde_json::json!({
            "nodes": [{
                "id": "n1", "label": "甲", "evidence": "属推断待验",
                "sources": ["S1", { "id": "S2", "locator": "第 3 章" }]
            }]
        }))
        .unwrap();
        assert_eq!(batch.nodes[0].sources.len(), 2);
    }
}
