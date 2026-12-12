//! 状态摘要的单测：段落齐备、预算截断、空快照不崩。

use super::*;
use crate::db::{
    Bucket, CardRow, NodeRow, Overview, PathEntryRow, SignalRow, Snapshot, TermPrereq, TermRow,
};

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

fn fixture() -> Snapshot {
    Snapshot {
        domain_id: "dom_1".into(),
        domain_name: Some("Python".into()),
        current_node_id: Some("n_a".into()),
        overview: Overview {
            domain: 1,
            node: 3,
            edge: 1,
            source: 1,
            node_source: 1,
            term: 1,
            term_prereq: 0,
            path_state: 1,
            path_entry: 1,
            behavior_signal: 1,
            card: 1,
        },
        cards_by_reason: vec![Bucket {
            key: "新概念".into(),
            count: 1,
        }],
        nodes: vec![
            node("n_root", "Python 入门", None, 1),
            node("n_a", "语言基础", Some("n_root"), 2),
            node("n_b", "标准库", Some("n_root"), 2),
        ],
        edges: vec![],
        sources: vec![],
        terms: vec![TermRow {
            id: "t1".into(),
            term: "装饰器".into(),
            aliases: Vec::new(),
            definition: Some("定义期把函数换成返回值".into()),
            familiarity: "没见过".into(),
            node_id: None,
            source_id: None,
            prereqs: vec![TermPrereq {
                term: "闭包".into(),
                familiarity: "没见过".into(),
            }],
        }],
        cards: vec![CardRow {
            id: "c1".into(),
            concept: "推导式".into(),
            one_line: "一行造列表".into(),
            anchor_node_id: None,
            source_grade: "推断".into(),
            reason: "新概念".into(),
            origin: "初始生成".into(),
            doubt_flag: 0,
            creator_role: "gen".into(),
            creator_turn: Some("1".into()),
            creator_branch: None,
        }],
        signals: vec![SignalRow {
            kind: "question_asked".into(),
            category: None,
            detail: None,
            event_seq: None,
            created_at: "t".into(),
        }],
        path_entries: vec![PathEntryRow {
            id: "p1".into(),
            kind: "pending".into(),
            node_id: Some("n_b".into()),
            note: Some("标准库待展开".into()),
            resolved_at: None,
            created_at: "t".into(),
        }],
    }
}

#[test]
fn digest_covers_every_section() {
    let d = state_digest(&fixture(), &[], DEFAULT_BUDGET);
    assert!(d.contains("领域：Python"), "{d}");
    assert!(d.contains("## 图谱骨架"));
    assert!(d.contains("语言基础（属推断待验）："));
    assert!(d.contains("当前位置：语言基础"), "{d}");
    assert!(d.contains("未解决待补：1 项"));
    assert!(d.contains("标准库待展开"));
    assert!(d.contains("## 术语（1 条）"));
    assert!(d.contains("没见过（1）：装饰器"));
    // 解释边界（未接触的前置）与比喻复用材料
    assert!(
        d.contains("前置未接触（讲到这儿为止，先标待补）：装饰器 ← 闭包"),
        "{d}"
    );
    assert!(
        d.contains("已有解释（沿用，别换比喻）：装饰器=定义期把函数换成返回值"),
        "{d}"
    );
    assert!(d.contains("## 知识卡片（1 张）"));
    assert!(d.contains("## 行为信号"));
    assert!(d.contains("question_asked=1"));
    // 每轮简报的收尾要求（放在最靠近用户消息的位置）
    assert!(d.contains("## 本轮要求"), "{d}");
    assert!(d.contains("mark_term"), "{d}");
}

/// 根是领域挂载点、不是一节：它的名字不进摘要。
///
/// 实测教训：根被模型起名「<领域>（全景）」时，摘要里那行名字会让教学把第一节
/// 讲成领域全景（2026-10-12 的第一张卡）。
#[test]
fn digest_keeps_the_root_name_out() {
    let d = state_digest(&fixture(), &[], DEFAULT_BUDGET);
    assert!(!d.contains("Python 入门"), "根的名字不该出现在摘要里：{d}");
    assert!(
        d.contains("根（领域挂载点，不是一节）：2 个一级分支"),
        "{d}"
    );
}

#[test]
fn digest_respects_budget_and_reports_skips() {
    let full = state_digest(&fixture(), &[], DEFAULT_BUDGET);
    let tight = state_digest(&fixture(), &[], 80);
    assert!(tight.chars().count() < full.chars().count());
    assert!(tight.contains("因上下文预算省略"), "{tight}");
    // 预算优先保头部：领域行必须在
    assert!(tight.contains("领域：Python"), "{tight}");
}

#[test]
fn empty_snapshot_is_still_wellformed() {
    let mut snap = fixture();
    snap.nodes.clear();
    snap.terms.clear();
    snap.cards.clear();
    snap.signals.clear();
    snap.path_entries.clear();
    snap.cards_by_reason.clear();
    snap.current_node_id = None;
    let d = state_digest(&snap, &[], DEFAULT_BUDGET);
    assert!(d.contains("领域：Python"));
    assert!(d.contains("当前位置：（未设定）"), "{d}");
    assert!(!d.contains("## 术语")); // 空段不输出
}

/// 已折叠支线的摘要回流主干视野；没有折叠时不输出该段。
#[test]
fn folded_branches_flow_back_into_the_trunk_view() {
    let folded = vec![
        FoldedBranch {
            label: "装饰器".into(),
            summary: "定义期把函数换成返回值".into(),
        },
        FoldedBranch {
            label: "闭包".into(),
            summary: "函数带着定义时的环境".into(),
        },
    ];
    let d = state_digest(&fixture(), &folded, DEFAULT_BUDGET);
    assert!(d.contains("## 已折叠的追问（2 条）"), "{d}");
    assert!(d.contains("- 装饰器：定义期把函数换成返回值"), "{d}");
    assert!(d.contains("- 闭包：函数带着定义时的环境"), "{d}");

    let without = state_digest(&fixture(), &[], DEFAULT_BUDGET);
    assert!(!without.contains("已折叠的追问"), "没有折叠就不该有这一段");
}
