//! 修订应用的辅助件：排位、规格重算、整图结构视图、写前备份。

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use ariadne_agent::domain::{ChapterSpec, SpecRevision};
use rusqlite::Connection;

use crate::db::StateDb;
use crate::graph::{EdgeSpec, GraphSpec, NodeSpec};

/// 把 placement 翻成「挪到哪个兄弟前面」；`None` = 同级末尾。
pub(super) fn placement_before(
    db: &StateDb,
    tx: &Connection,
    domain_id: &str,
    parent_id: &str,
    node_id: &str,
    placement: &str,
    reference: Option<&str>,
) -> Result<Option<String>, String> {
    let siblings: Vec<(String, String)> = db
        .list_nodes(domain_id)?
        .into_iter()
        .filter(|node| node.parent_id.as_deref() == Some(parent_id) && node.id != node_id)
        .map(|node| (node.id, node.label))
        .collect();
    match placement {
        "first" => Ok(siblings.first().map(|(id, _)| id.clone())),
        "last" => Ok(None),
        "before" | "after" => {
            let key = reference.unwrap_or_default();
            let target = resolve(tx, domain_id, &HashMap::new(), key)?;
            if target == node_id {
                return Err("placement 的参照不能是节点自己".to_string());
            }
            let Some(index) = siblings.iter().position(|(id, _)| *id == target) else {
                return Err(format!(
                    "参照节点《{key}》不是《{parent_id}》下的兄弟，没法按 {placement} 排位"
                ));
            };
            let before = if placement == "before" {
                siblings.get(index).map(|(id, _)| id.clone())
            } else {
                siblings.get(index + 1).map(|(id, _)| id.clone())
            };
            Ok(before)
        }
        other => Err(format!(
            "placement 只能是 first/last/before/after，收到 {other}"
        )),
    }
}

pub(super) fn resolve(
    tx: &Connection,
    domain_id: &str,
    new_ids: &HashMap<String, String>,
    key: &str,
) -> Result<String, String> {
    match new_ids.get(key) {
        Some(id) => Ok(id.clone()),
        None => StateDb::resolve_node_on(tx, domain_id, key),
    }
}

pub(super) fn chapter_spec(
    db: &StateDb,
    domain_id: &str,
    node_id: &str,
    spec: &SpecRevision,
) -> Result<ChapterSpec, String> {
    let nodes = db.list_nodes(domain_id)?;
    let Some((index, node)) = nodes
        .iter()
        .enumerate()
        .find(|(_, node)| node.id == node_id)
    else {
        return Err(format!("规格的节点 {node_id} 不在图上"));
    };
    let role = match node.depth {
        1 => "章",
        2 => "节",
        _ => "条目",
    };
    let prereqs: Vec<String> = db
        .list_edges(domain_id)?
        .into_iter()
        .filter(|edge| edge.kind == "prereq" && edge.suc_id == node_id)
        .map(|edge| edge.pre_id)
        .collect();
    Ok(ChapterSpec {
        node_id: node_id.to_string(),
        role: role.to_string(),
        order_index: index as i64,
        objectives: spec.objectives.clone(),
        scope_in: spec.scope_in.clone(),
        scope_out: spec.scope_out.clone(),
        prereqs,
        terms: spec.terms.clone(),
        evidence_ids: spec.evidence_ids.clone(),
        length_budget: spec.length_budget.clone(),
        acceptance: spec.acceptance.clone(),
        status: "ready".to_string(),
    })
}

/// 只带节点 / 边的结构视图：够跑 `graph::validate`，不碰来源 / 术语的 IO。
pub(super) fn structural_spec(db: &StateDb, domain_id: &str) -> Result<GraphSpec, String> {
    let nodes = db.list_nodes(domain_id)?;
    let edges = db.list_edges(domain_id)?;
    Ok(GraphSpec {
        nodes: nodes
            .iter()
            .map(|node| NodeSpec {
                id: node.id.clone(),
                label: node.label.clone(),
                summary: None,
                parent: node.parent_id.clone(),
                depth: Some(node.depth as u32),
                tier: String::new(),
                evidence: node.evidence_grade.clone(),
                sources: Vec::new(),
            })
            .collect(),
        edges: edges
            .iter()
            .map(|edge| EdgeSpec {
                pre: edge.pre_id.clone(),
                suc: edge.suc_id.clone(),
                kind: edge.kind.clone(),
                note: None,
            })
            .collect(),
        terms: Vec::new(),
        path: Vec::new(),
        sources: Vec::new(),
        path_entries: Vec::new(),
    })
}

pub(super) fn write_backup(
    db: &StateDb,
    domain_id: &str,
    backup_dir: &Path,
) -> Result<PathBuf, String> {
    std::fs::create_dir_all(backup_dir)
        .map_err(|e| format!("创建修订备份目录失败（{}）: {e}", backup_dir.display()))?;
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let path = backup_dir.join(format!("course-revision-{millis}.json"));
    let backup = serde_json::json!({
        "domain_id": domain_id,
        "nodes": db.list_nodes(domain_id)?,
        "edges": db.list_edges(domain_id)?,
        "chapter_specs": db.list_chapter_specs(domain_id)?,
    });
    let text =
        serde_json::to_string_pretty(&backup).map_err(|e| format!("序列化修订备份失败: {e}"))?;
    std::fs::write(&path, text)
        .map_err(|e| format!("写修订备份失败（{}）: {e}", path.display()))?;
    Ok(path)
}
