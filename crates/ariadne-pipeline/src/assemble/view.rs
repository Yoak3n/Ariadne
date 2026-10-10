//! `Snapshot` → [`DomainView`]：把 11 张表的读侧投影适配成能力层要的形状。
//!
//! 能力层（`ariadne-agent`）不许依赖领域层，所以「看状态」的接缝声明在那边，
//! 实现落在这里。`view_tree` 的渲染逻辑在能力层，取数在这里——两边各自可单测。

use ariadne_agent::domain::{DomainView, NodeView, SourceView};

use crate::db::{NodeRow, Snapshot};

/// 快照上的领域视图（持有快照，可直接装箱给 `ViewTreeTool`）。
pub struct SnapshotView {
    snap: Snapshot,
}

impl SnapshotView {
    /// 接管一份快照。
    pub fn new(snap: Snapshot) -> Self {
        Self { snap }
    }
}

/// `NodeRow` → 能力层的节点形状。
fn to_view(node: &NodeRow) -> NodeView {
    NodeView {
        id: node.id.clone(),
        label: node.label.clone(),
        depth: node.depth,
        lifecycle: node.lifecycle.clone(),
        evidence_grade: node.evidence_grade.clone(),
    }
}

impl DomainView for SnapshotView {
    fn is_empty(&self) -> bool {
        self.snap.nodes.is_empty()
    }

    fn roots(&self) -> Vec<NodeView> {
        self.snap
            .nodes
            .iter()
            .filter(|n| n.depth == 1)
            .map(to_view)
            .collect()
    }

    fn children(&self, id: &str) -> Vec<NodeView> {
        self.snap
            .nodes
            .iter()
            .filter(|n| n.parent_id.as_deref() == Some(id))
            .map(to_view)
            .collect()
    }

    fn find(&self, key: &str) -> Option<NodeView> {
        self.snap
            .nodes
            .iter()
            .find(|n| n.label == key)
            .or_else(|| self.snap.nodes.iter().find(|n| n.id == key))
            .map(to_view)
    }

    fn sources(&self) -> Vec<SourceView> {
        self.snap
            .sources
            .iter()
            .map(|s| SourceView {
                title: s.title.clone(),
            })
            .collect()
    }

    fn cards_of(&self, node_id: &str) -> Vec<&str> {
        self.snap
            .cards
            .iter()
            .filter(|c| c.anchor_node_id.as_deref() == Some(node_id))
            .map(|c| c.concept.as_str())
            .collect()
    }

    fn terms_of(&self, node_id: &str) -> Vec<(String, Vec<String>)> {
        self.snap
            .terms
            .iter()
            .filter(|t| t.node_id.as_deref() == Some(node_id))
            .map(|t| {
                let unmet: Vec<String> = t
                    .prereqs
                    .iter()
                    .filter(|p| p.is_unmet())
                    .map(|p| p.term.clone())
                    .collect();
                (t.term.clone(), unmet)
            })
            .collect()
    }

    fn pending_of(&self, node_id: &str) -> Vec<&str> {
        self.snap
            .path_entries
            .iter()
            .filter(|e| e.node_id.as_deref() == Some(node_id) && e.resolved_at.is_none())
            .filter_map(|e| e.note.as_deref())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::StateDb;

    /// 走真实落库路径造快照：夹具图谱 → SQLite（内存库）→ snapshot()。
    ///
    /// 不手搓 `Snapshot`，这样适配器测的是**真实的读侧形状**，
    /// 以后 `Snapshot` 加字段这里不会悄悄失效。
    fn real_snapshot() -> crate::db::Snapshot {
        let db = StateDb::open_in_memory().unwrap();
        let domain_id = db.ensure_domain("Python", "{}").unwrap();
        let spec = crate::db::tests_fixture::sample_spec();
        db.insert_graph(&domain_id, &spec, "gen").unwrap();
        db.snapshot(&domain_id).unwrap()
    }

    /// 根 + 二级节点（夹具图谱只有两层有内容）。
    fn nodes_of(view: &SnapshotView) -> Vec<NodeView> {
        let mut all = view.roots();
        for root in view.roots() {
            all.extend(view.children(&root.id));
        }
        all
    }

    /// 视图只经快照取数：根按深度 1、名字与 id 都能查到、找不到给 None。
    #[test]
    fn view_reads_through_the_snapshot() {
        let view = SnapshotView::new(real_snapshot());
        assert!(!view.is_empty());
        let roots = view.roots();
        assert!(!roots.is_empty(), "夹具图谱应有深度 1 的根");
        assert!(roots.iter().all(|n| n.depth == 1));
        for node in nodes_of(&view) {
            assert!(
                view.find(&node.label).is_some(),
                "按名字应能查到 {}",
                node.label
            );
            assert!(view.find(&node.id).is_some(), "按 id 应能查到 {}", node.id);
        }
        assert!(view.find("不存在的节点").is_none());
        assert!(
            nodes_of(&view)
                .iter()
                .any(|n| !view.terms_of(&n.id).is_empty()),
            "夹具里应有带术语的节点"
        );
        assert!(
            !view.sources().is_empty(),
            "夹具里应有来源（供 view_tree 渲染「可用来源」）"
        );
    }

    /// 术语前置标注：夹具里 pip 的前置 venv 是「没见过」，必须报成未接触。
    #[test]
    fn view_reports_unmet_term_prereqs() {
        let view = SnapshotView::new(real_snapshot());
        let flagged: Vec<(String, Vec<String>)> = nodes_of(&view)
            .iter()
            .flat_map(|n| view.terms_of(&n.id))
            .filter(|(_, unmet)| !unmet.is_empty())
            .collect();
        assert!(
            flagged
                .iter()
                .any(|(term, unmet)| term == "pip" && unmet.iter().any(|u| u == "venv")),
            "pip 的前置 venv 应被标成未接触，实际：{flagged:?}"
        );
    }
}
