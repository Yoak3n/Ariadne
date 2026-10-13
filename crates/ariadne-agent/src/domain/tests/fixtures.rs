//! 共享夹具：覆盖 `view_tree` 全部渲染分支的假视图 + 调用小件。

use std::sync::Arc;

use cos::tools::{ToolCaller, ToolRun};

use super::super::*;

/// 假视图：两张表就能覆盖 view_tree 的全部渲染分支。
#[derive(Default)]
pub(super) struct FakeView {
    nodes: Vec<NodeView>,
    children: Vec<(String, String)>,
    sources: Vec<SourceView>,
    cards: Vec<(String, String)>,
    terms: Vec<(String, String, Vec<String>)>,
    pending: Vec<(String, String)>,
}

impl DomainView for FakeView {
    fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
    fn roots(&self) -> Vec<NodeView> {
        self.nodes
            .iter()
            .filter(|n| n.depth == 1)
            .map(clone_node)
            .collect()
    }
    fn children(&self, id: &str) -> Vec<NodeView> {
        self.children
            .iter()
            .filter(|(parent, _)| parent == id)
            .filter_map(|(_, child)| self.nodes.iter().find(|n| &n.id == child))
            .map(clone_node)
            .collect()
    }
    fn find(&self, key: &str) -> Option<NodeView> {
        self.nodes
            .iter()
            .find(|n| n.label == key || n.id == key)
            .map(clone_node)
    }
    fn sources(&self) -> Vec<SourceView> {
        self.sources
            .iter()
            .map(|s| SourceView {
                title: s.title.clone(),
            })
            .collect()
    }
    fn cards_of(&self, node_id: &str) -> Vec<String> {
        self.cards
            .iter()
            .filter(|(node, _)| node == node_id)
            .map(|(_, concept)| concept.clone())
            .collect()
    }
    fn terms_of(&self, node_id: &str) -> Vec<(String, Vec<String>)> {
        self.terms
            .iter()
            .filter(|(node, _, _)| node == node_id)
            .map(|(_, term, unmet)| (term.clone(), unmet.clone()))
            .collect()
    }
    fn pending_of(&self, node_id: &str) -> Vec<String> {
        self.pending
            .iter()
            .filter(|(node, _)| node == node_id)
            .map(|(_, note)| note.clone())
            .collect()
    }
}

/// `NodeView` 没有 `Clone`（它是给渲染用的短暂值），测试里手工复制。
pub(super) fn clone_node(node: &NodeView) -> NodeView {
    NodeView {
        id: node.id.clone(),
        label: node.label.clone(),
        depth: node.depth,
        lifecycle: node.lifecycle.clone(),
        evidence_grade: node.evidence_grade.clone(),
    }
}

pub(super) fn node(id: &str, label: &str, depth: i64) -> NodeView {
    NodeView {
        id: id.into(),
        label: label.into(),
        depth,
        lifecycle: "待补".into(),
        evidence_grade: "属推断待验".into(),
    }
}

pub(super) fn view() -> Arc<dyn DomainView> {
    Arc::new(FakeView {
        nodes: vec![
            node("n_root", "Python 入门", 1),
            node("n_fn", "函数", 2),
            node("n_scope", "作用域", 3),
        ],
        children: vec![
            ("n_root".into(), "n_fn".into()),
            ("n_fn".into(), "n_scope".into()),
        ],
        sources: vec![SourceView {
            title: "流畅的 Python".into(),
        }],
        cards: vec![("n_fn".into(), "装饰器".into())],
        terms: vec![
            ("n_fn".into(), "闭包".into(), vec!["作用域".into()]),
            ("n_fn".into(), "装饰器".into(), vec![]),
        ],
        pending: vec![("n_fn".into(), "想搞懂闭包".into())],
    })
}

pub(super) fn run_with(name: &str, arguments: serde_json::Value) -> ToolRun {
    ToolRun {
        call_id: "c1".into(),
        name: name.into(),
        arguments,
        turn: 1,
        step: 1,
        caller: ToolCaller {
            role: "trunk".into(),
        },
    }
}
