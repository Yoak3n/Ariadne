//! 课程修订的工具层门槛：数量 / 必填 / 词表 / placements。
//!
//! 图结构合法性（节点数、分支数、深度、label 唯一、证据门槛）留给编排层的整图校验。

use crate::domain::graph::EVIDENCE_GRADES;

use super::contract::{
    CourseRevisionSubmission, EDGE_KINDS, MAX_ADDED_EDGES, MAX_ADDED_NODES, MAX_MOVED_NODES,
    MAX_RENAMED_NODES, MAX_RETIRED_NODES, MAX_SPECS, PLACEMENTS,
};

/// 工具层门槛：数量、必填、词表、placements；图结构合法性留给编排层。
pub fn validate_submission(s: &CourseRevisionSubmission) -> Result<(), String> {
    if s.add_nodes.is_empty()
        && s.move_nodes.is_empty()
        && s.rename_nodes.is_empty()
        && s.retire_nodes.is_empty()
        && s.add_edges.is_empty()
        && s.specs.is_empty()
        && s.start_node.is_none()
        && s.notes.trim().is_empty()
    {
        return Err(
            "改动清单为空：至少给一条改动（加节点 / 移节点 / 改名 / 撤下 / 加边 / 写规格），\
             或写 notes 说明为什么不能改"
                .to_string(),
        );
    }
    check_cap("加节点", s.add_nodes.len(), MAX_ADDED_NODES)?;
    check_cap("移节点", s.move_nodes.len(), MAX_MOVED_NODES)?;
    check_cap("改名", s.rename_nodes.len(), MAX_RENAMED_NODES)?;
    check_cap("撤下", s.retire_nodes.len(), MAX_RETIRED_NODES)?;
    check_cap("加边", s.add_edges.len(), MAX_ADDED_EDGES)?;
    check_cap("写规格", s.specs.len(), MAX_SPECS)?;

    let mut labels: Vec<&str> = Vec::new();
    for node in &s.add_nodes {
        if node.label.trim().is_empty() || node.parent.trim().is_empty() {
            return Err("新增节点的 label / parent 不能为空".to_string());
        }
        if labels.iter().any(|label| *label == node.label.trim()) {
            return Err(format!("新增节点名重复：{}", node.label));
        }
        labels.push(node.label.trim());
        if !EVIDENCE_GRADES.contains(&node.evidence.as_str()) {
            return Err(format!(
                "新增节点「{}」的 evidence 只能是 {:?}",
                node.label, EVIDENCE_GRADES
            ));
        }
        if node.reason.trim().is_empty() {
            return Err(format!(
                "新增节点「{}」缺 reason（每条改动都要给理由）",
                node.label
            ));
        }
        validate_placement(&node.placement, node.reference.as_deref(), &node.label)?;
    }

    for node in &s.move_nodes {
        if node.node.trim().is_empty() || node.parent.trim().is_empty() {
            return Err("移动节点的 node / parent 不能为空".to_string());
        }
        if node.reason.trim().is_empty() {
            return Err(format!("移动节点「{}」缺 reason", node.node));
        }
        validate_placement(&node.placement, node.reference.as_deref(), &node.node)?;
    }

    for node in &s.rename_nodes {
        if node.node.trim().is_empty() || node.label.trim().is_empty() {
            return Err("改名节点的 node / label 不能为空".to_string());
        }
        if node.reason.trim().is_empty() {
            return Err(format!("改名节点「{}」缺 reason", node.node));
        }
    }

    for node in &s.retire_nodes {
        if node.node.trim().is_empty() {
            return Err("撤下节点的 node 不能为空".to_string());
        }
        if node.reason.trim().is_empty() {
            return Err(format!("撤下节点「{}」缺 reason", node.node));
        }
    }

    for edge in &s.add_edges {
        if edge.pre.trim().is_empty() || edge.suc.trim().is_empty() {
            return Err("新增边的 pre / suc 不能为空".to_string());
        }
        if edge.pre.trim() == edge.suc.trim() {
            return Err(format!("新增边不能自环：{}", edge.pre));
        }
        if !EDGE_KINDS.contains(&edge.kind.as_str()) {
            return Err(format!(
                "新增边「{} → {}」的 kind 只能是 {:?}",
                edge.pre, edge.suc, EDGE_KINDS
            ));
        }
        if edge.reason.trim().is_empty() {
            return Err(format!("新增边「{} → {}」缺 reason", edge.pre, edge.suc));
        }
    }

    for spec in &s.specs {
        if spec.node.trim().is_empty() {
            return Err("规格的 node 不能为空".to_string());
        }
        if spec.objectives.is_empty() || spec.acceptance.is_empty() {
            return Err(format!(
                "规格「{}」的 objectives / acceptance 不能为空",
                spec.node
            ));
        }
        if spec.reason.trim().is_empty() {
            return Err(format!("规格「{}」缺 reason", spec.node));
        }
    }

    if let Some(start) = &s.start_node {
        if start.trim().is_empty() {
            return Err("start_node 给了就不能是空字符串".to_string());
        }
    }
    Ok(())
}

fn check_cap(name: &str, count: usize, max: usize) -> Result<(), String> {
    if count > max {
        return Err(format!("单次修订最多{name} {max} 条（收到 {count}）"));
    }
    Ok(())
}

fn validate_placement(placement: &str, reference: Option<&str>, who: &str) -> Result<(), String> {
    if !PLACEMENTS.contains(&placement) {
        return Err(format!(
            "「{who}」的 placement 只能是 {:?}（收到 {placement}）",
            PLACEMENTS
        ));
    }
    if matches!(placement, "before" | "after") && reference.map(str::trim).unwrap_or("").is_empty()
    {
        return Err(format!(
            "「{who}」的 placement 是 {placement}，必须给 reference（参照兄弟）"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::contract::*;
    use super::*;

    fn node(label: &str) -> NewNode {
        NewNode {
            label: label.into(),
            parent: "根".into(),
            placement: "last".into(),
            reference: None,
            evidence: "属推断待验".into(),
            summary: None,
            sources: Vec::new(),
            reason: "测试".into(),
        }
    }

    #[test]
    fn empty_revision_needs_notes() {
        assert!(validate_submission(&CourseRevisionSubmission::default()).is_err());
        let s = CourseRevisionSubmission {
            notes: "现有图已经够了".into(),
            ..Default::default()
        };
        assert!(validate_submission(&s).is_ok());
    }

    #[test]
    fn added_node_cap_is_24() {
        let mut s = CourseRevisionSubmission::default();
        for i in 0..MAX_ADDED_NODES {
            s.add_nodes.push(node(&format!("节点{i}")));
        }
        assert!(validate_submission(&s).is_ok(), "24 个新节点应放行");
        s.add_nodes.push(node("再来一个"));
        assert!(validate_submission(&s).is_err(), "超过 24 个要拦");
    }

    #[test]
    fn rejects_unknown_evidence_and_duplicate_new_labels() {
        let mut s = CourseRevisionSubmission {
            add_nodes: vec![node("导论")],
            ..Default::default()
        };
        assert!(validate_submission(&s).is_ok());

        s.add_nodes.push(node("导论"));
        assert!(validate_submission(&s).is_err(), "新节点名必须唯一");

        let mut bad = CourseRevisionSubmission::default();
        let mut n = node("导论");
        n.evidence = "A".into();
        bad.add_nodes.push(n);
        assert!(validate_submission(&bad).is_err());
    }

    #[test]
    fn before_needs_a_reference() {
        let mut s = CourseRevisionSubmission::default();
        let mut n = node("导论");
        n.placement = "before".into();
        s.add_nodes.push(n);
        assert!(validate_submission(&s).is_err());

        s.add_nodes[0].reference = Some("预备".into());
        assert!(validate_submission(&s).is_ok());
    }

    #[test]
    fn specs_need_objectives_and_acceptance() {
        let mut s = CourseRevisionSubmission::default();
        s.specs.push(SpecRevision {
            node: "导论".into(),
            objectives: Vec::new(),
            scope_in: Vec::new(),
            scope_out: Vec::new(),
            terms: Vec::new(),
            evidence_ids: Vec::new(),
            length_budget: None,
            acceptance: vec!["能说出".into()],
            reason: "测试".into(),
        });
        assert!(validate_submission(&s).is_err());
    }

    #[test]
    fn edge_cannot_self_loop() {
        let mut s = CourseRevisionSubmission::default();
        s.add_edges.push(NewEdge {
            pre: "甲".into(),
            suc: "甲".into(),
            kind: "prereq".into(),
            reason: "测试".into(),
        });
        assert!(validate_submission(&s).is_err());
    }
}
