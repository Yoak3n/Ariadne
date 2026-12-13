//! 布局测试共用的小树构造器（只在 `cfg(test)` 下编译）。

use ariadne_pipeline::chat::tree::{NodeKind, SessionNode};

use super::{conversation_layout, Layout, LayoutOptions};

pub fn branch(id: &str, label: &str, children: Vec<SessionNode>) -> SessionNode {
    SessionNode {
        kind: NodeKind::Branch,
        id: id.into(),
        branch: id.into(),
        label: label.into(),
        fork_seq: 0,
        closed: None,
        resumed: false,
        turn: None,
        seq_start: None,
        seq_end: None,
        duration_ms: None,
        user: None,
        reply: None,
        end: None,
        end_detail: None,
        steps: Vec::new(),
        children,
    }
}

pub fn closed_branch(id: &str, summary: &str, children: Vec<SessionNode>) -> SessionNode {
    SessionNode {
        closed: Some(summary.into()),
        ..branch(id, "", children)
    }
}

pub fn turn(id: &str) -> SessionNode {
    SessionNode {
        kind: NodeKind::Turn,
        id: id.into(),
        branch: "trunk".into(),
        label: String::new(),
        fork_seq: 0,
        closed: None,
        resumed: false,
        turn: Some(1),
        seq_start: None,
        seq_end: None,
        duration_ms: None,
        user: None,
        reply: None,
        end: None,
        end_detail: None,
        steps: Vec::new(),
        children: Vec::new(),
    }
}

pub fn with_children(node: SessionNode, children: Vec<SessionNode>) -> SessionNode {
    SessionNode { children, ..node }
}

pub fn layout_of(tree: &SessionNode) -> Layout {
    conversation_layout(tree, LayoutOptions::default())
}

pub fn placed<'a>(layout: &'a Layout, id: &str) -> &'a super::Placed {
    layout
        .turns
        .iter()
        .find(|placed| placed.id == id)
        .unwrap_or_else(|| panic!("{id} 不在可见轮卡里"))
}
