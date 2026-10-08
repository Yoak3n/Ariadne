//! 主干一轮的单测：验收口径、锚点标签解析、行为信号措辞。

use super::turn::{label_index, truncate};
use super::*;
use crate::db::{NodeRow, Overview};

#[test]
fn has_sediment_follows_design_acceptance() {
    let base = ChatTurn {
        reply: String::new(),
        cards: 0,
        rejections: 0,
        pending: 0,
        terms: 0,
        tool_trace: vec![],
        digest: String::new(),
        session_path: String::new(),
        branch: None,
        folded: 0,
        violations: 0,
        turn: None,
        session_warning: None,
        error: None,
    };
    assert!(!base.has_sediment(), "什么都没沉淀 = 噪音");
    assert!(ChatTurn {
        cards: 1,
        ..base.clone()
    }
    .has_sediment());
    assert!(ChatTurn {
        pending: 1,
        ..base.clone()
    }
    .has_sediment());
    assert!(ChatTurn { terms: 1, ..base }.has_sediment());
}

#[test]
fn truncate_keeps_it_short() {
    assert_eq!(truncate("abc", 5), "abc");
    assert_eq!(truncate("abcdef", 3), "abc…");
}

/// 模型把 anchor_node 写成路径时也要能挂上（实测踩过）。
#[test]
fn label_index_accepts_parent_slash_child() {
    let snap = crate::db::Snapshot {
        domain_id: "d".into(),
        domain_name: None,
        calibration_json: None,
        current_node_id: None,
        overview: Overview::default(),
        cards_by_reason: vec![],
        nodes: vec![
            NodeRow {
                id: "n_root".into(),
                label: "Python".into(),
                parent_id: None,
                depth: 1,
                scope: "全景".into(),
                lifecycle: "待补".into(),
                evidence_grade: "属推断待验".into(),
            },
            NodeRow {
                id: "n_a".into(),
                label: "语言核心".into(),
                parent_id: Some("n_root".into()),
                depth: 2,
                scope: "全景".into(),
                lifecycle: "待补".into(),
                evidence_grade: "锚定依据".into(),
            },
        ],
        edges: vec![],
        sources: vec![],
        terms: vec![],
        cards: vec![],
        signals: vec![],
        path_entries: vec![],
    };
    let index = label_index(&snap);
    assert_eq!(index.get("语言核心").map(String::as_str), Some("n_a"));
    assert_eq!(
        index.get("Python/语言核心").map(String::as_str),
        Some("n_a")
    );
    assert!(!index.contains_key("语言核心/函数"), "图上没有的不许猜");
}
