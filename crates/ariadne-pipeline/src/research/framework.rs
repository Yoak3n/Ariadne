//! 用户框架摘要：把库里的树投影成任务消息里的一段紧凑大纲。
//!
//! Plan 阶段据此知道「哪些节点必须被覆盖」；Investigate 的步骤任务只看精简版。
//! 纯渲染与读库分开，渲染可单测。

use crate::db::{NodeRow, StateDb};

/// 摘要最大字符数（超出截断；正常几十个节点远小于它）。
const MAX_DIGEST_CHARS: usize = 6000;

/// 从库里取框架摘要；空图返回 `None`。
pub fn framework_digest(db: &StateDb, domain_id: &str) -> Result<Option<String>, String> {
    let nodes = db.list_nodes(domain_id)?;
    if nodes.is_empty() {
        return Ok(None);
    }
    Ok(Some(render_framework(&nodes)))
}

/// 渲染树（阅读序；同级按 `list_nodes` 的顺序）。
pub fn render_framework(nodes: &[NodeRow]) -> String {
    let roots: Vec<&NodeRow> = nodes
        .iter()
        .filter(|node| {
            node.parent_id
                .as_deref()
                .is_none_or(|parent| !nodes.iter().any(|n| n.id == parent))
        })
        .collect();
    let mut visited = std::collections::HashSet::new();
    let mut out = String::new();
    for root in &roots {
        render_node(nodes, root, 1, &mut visited, &mut out);
    }
    // 环/断裂父链兜底：没走到的节点按原序补在末尾（与 syllabus 同口径）。
    for node in nodes {
        if !visited.contains(node.id.as_str()) {
            render_node(nodes, node, 1, &mut visited, &mut out);
        }
    }
    let branches = roots
        .first()
        .map(|root| {
            nodes
                .iter()
                .filter(|n| n.parent_id.as_deref() == Some(root.id.as_str()))
                .count()
        })
        .unwrap_or(0);
    let depth = nodes.iter().map(|node| node.depth).max().unwrap_or(1);
    let mut text = format!(
        "用户框架（{} 个节点 / {} 个一级分支 / 最大深度 {}；**必须保留这棵树，计划覆盖每个节点，不要另起结构**）：\n",
        nodes.len(),
        branches,
        depth
    );
    text.push_str(&out);
    if text.chars().count() > MAX_DIGEST_CHARS {
        let cut: String = text.chars().take(MAX_DIGEST_CHARS).collect();
        text = format!("{cut}\n…（框架较长，已截断）");
    }
    text
}

fn render_node(
    nodes: &[NodeRow],
    node: &NodeRow,
    depth: usize,
    visited: &mut std::collections::HashSet<String>,
    out: &mut String,
) {
    if !visited.insert(node.id.clone()) {
        return;
    }
    for _ in 1..depth {
        out.push_str("  ");
    }
    out.push_str("- ");
    out.push_str(&node.label);
    if node.lifecycle != "待补" {
        out.push_str(&format!("（{}）", node.lifecycle));
    }
    out.push('\n');
    for child in nodes
        .iter()
        .filter(|child| child.parent_id.as_deref() == Some(node.id.as_str()))
    {
        render_node(nodes, child, depth + 1, visited, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: &str, label: &str, parent: Option<&str>, depth: i64) -> NodeRow {
        NodeRow {
            id: id.into(),
            label: label.into(),
            parent_id: parent.map(str::to_string),
            depth,
            scope: "全景".into(),
            lifecycle: "待补".into(),
            evidence_grade: "属推断待验".into(),
        }
    }

    #[test]
    fn renders_preorder_with_branch_and_depth_counts() {
        let nodes = vec![
            node("r", "根", None, 1),
            node("a", "章一", Some("r"), 2),
            node("a1", "节一", Some("a"), 3),
            node("b", "章二", Some("r"), 2),
        ];
        let text = render_framework(&nodes);
        assert!(text.contains("4 个节点 / 2 个一级分支 / 最大深度 3"));
        let a = text.find("章一").unwrap();
        let a1 = text.find("节一").unwrap();
        let b = text.find("章二").unwrap();
        assert!(a < a1 && a1 < b, "前序：章一 → 节一 → 章二");
    }

    #[test]
    fn orphan_nodes_are_appended() {
        let nodes = vec![
            node("r", "根", None, 1),
            node("x", "孤儿", Some("missing"), 2),
        ];
        let text = render_framework(&nodes);
        assert!(text.contains("孤儿"));
    }
}
