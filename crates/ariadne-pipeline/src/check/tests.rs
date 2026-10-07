//! 线③ 检查闭环的落库路径单测：判定 → 待补 / 信号 / 生命周期。
//!
//! 不走 LLM（那是 [`super::check_turn`] 的装配段），这里直接喂结构化判定，
//! 钉住「缺哪块 → 待补、错哪类 → 信号、讲清了 → 已检查」这条闭环。

use super::persist::{persist, record_rejections};
use super::*;
use crate::db::StateDb;
use ariadne_agent::domain::{MissingItem, Verdict, WrongItem};

/// 根 → 函数 →（参数与返回值、作用域），另有前置「变量与类型」。
const SPEC: &str = r#"{
  "nodes": [
    {"id": "R", "label": "语言核心", "depth": 1, "evidence": "属推断待验"},
    {"id": "T", "label": "函数", "parent": "R", "depth": 2, "evidence": "属推断待验"},
    {"id": "A", "label": "参数与返回值", "parent": "T", "depth": 3, "evidence": "属推断待验"},
    {"id": "B", "label": "作用域", "parent": "T", "depth": 3, "evidence": "属推断待验"},
    {"id": "P", "label": "变量与类型", "parent": "R", "depth": 2, "evidence": "属推断待验"}
  ],
  "edges": [{"pre": "P", "suc": "T"}]
}"#;

fn fixture() -> (StateDb, String) {
    let db = StateDb::open_in_memory().unwrap();
    let domain = db.ensure_domain("Python", "{}").unwrap();
    let spec: crate::graph::GraphSpec = serde_json::from_str(SPEC).unwrap();
    db.insert_graph(&domain, &spec, "gen").unwrap();
    (db, domain)
}

fn failed() -> Verdict {
    Verdict {
        verdict: "差一点".into(),
        covered: vec!["参数与返回值".into()],
        missing: vec![MissingItem {
            node: "作用域".into(),
            why: "没提局部与全局的区别".into(),
        }],
        wrong: vec![WrongItem {
            point: "把参数说成全局变量".into(),
            fix: "参数是函数局部的绑定".into(),
        }],
        advice: Some("下一步讲清局部与全局".into()),
    }
}

/// 缺的一块落成待补项（挂到清单里那个节点），有缺有错落成行为信号。
#[test]
fn missing_becomes_pending_and_issues_become_signals() {
    let (db, domain) = fixture();
    let snap = db.snapshot(&domain).unwrap();
    let target = resolve_node(&snap, "函数").unwrap().clone();
    let scope_id = resolve_node(&snap, "作用域").unwrap().id.clone();

    let report = persist(&db, &domain, &target.id, &failed(), "7").unwrap();
    assert_eq!(report.pending_created, 1);
    assert_eq!(report.pending_duplicate, 0);
    assert_eq!(report.signals, 1);
    assert!(!report.advanced);

    let after = db.snapshot(&domain).unwrap();
    let entry = after
        .path_entries
        .iter()
        .find(|e| e.node_id.as_deref() == Some(scope_id.as_str()))
        .expect("缺的那块要落成待补项");
    assert_eq!(entry.kind, "pending");
    assert_eq!(
        entry.note.as_deref(),
        Some("费曼检查缺：没提局部与全局的区别")
    );
    assert!(entry.resolved_at.is_none(), "新落的待补项应未解决");

    let signal = after
        .signals
        .iter()
        .find(|s| s.category.as_deref() == Some("费曼检查"))
        .expect("检查信号要落库");
    assert_eq!(signal.kind, "check_error");
    assert_eq!(
        signal.event_seq.as_deref(),
        Some("7"),
        "信号要指回事实源那一行"
    );
    assert!(signal.detail.as_deref().unwrap().contains("缺：作用域"));
}

/// 同一条未解决待补不重复落（重复检查同一点不会堆一串）。
#[test]
fn the_same_missing_piece_is_not_piled_up() {
    let (db, domain) = fixture();
    let snap = db.snapshot(&domain).unwrap();
    let target = resolve_node(&snap, "函数").unwrap().clone();

    let first = persist(&db, &domain, &target.id, &failed(), "1").unwrap();
    assert_eq!(first.pending_created, 1);

    let second = persist(&db, &domain, &target.id, &failed(), "2").unwrap();
    assert_eq!(second.pending_created, 0);
    assert_eq!(second.pending_duplicate, 1);
    assert_eq!(db.snapshot(&domain).unwrap().path_entries.len(), 1);
}

/// 讲清了 → 推到「已检查」；已经是「已巩固」的不降级。
#[test]
fn passing_advances_to_checked_but_never_downgrades() {
    let (db, domain) = fixture();
    let snap = db.snapshot(&domain).unwrap();
    let target = resolve_node(&snap, "函数").unwrap().clone();
    let passed = Verdict {
        verdict: "讲清了".into(),
        covered: vec!["作用域".into()],
        missing: vec![],
        wrong: vec![],
        advice: None,
    };

    let report = persist(&db, &domain, &target.id, &passed, "1").unwrap();
    assert!(report.advanced);
    assert_eq!(report.signals, 0, "没有错就不该有 check_error 信号");
    let lifecycle = |db: &StateDb| {
        let snap = db.snapshot(&domain).unwrap();
        resolve_node(&snap, "函数").unwrap().lifecycle.clone()
    };
    assert_eq!(lifecycle(&db), "已检查");

    db.set_node_lifecycle(&target.id, "已巩固").unwrap();
    let report = persist(&db, &domain, &target.id, &passed, "2").unwrap();
    assert!(!report.advanced);
    assert_eq!(
        lifecycle(&db),
        "已巩固",
        "已巩固是更高一档，检查不能把它拉下来"
    );
}

/// 被工具层拒收的提交也要留痕（与落卡门槛同一条审计口径）。
#[test]
fn rejected_submissions_are_recorded_as_signals() {
    let (db, domain) = fixture();
    let n = record_rejections(
        &db,
        &domain,
        &["GATE_VERDICT: 缺的「闭包」不在本次检查的邻域里".to_string()],
        "3",
    )
    .unwrap();
    assert_eq!(n, 1);

    let snap = db.snapshot(&domain).unwrap();
    let signal = snap
        .signals
        .iter()
        .find(|s| s.category.as_deref() == Some("费曼门槛"))
        .expect("拒收要留痕");
    assert_eq!(signal.event_seq.as_deref(), Some("3"));
}

/// 目标概念可以用行 id 或原名指定；找不到就是找不到。
#[test]
fn resolve_node_takes_id_or_label() {
    let (db, domain) = fixture();
    let snap = db.snapshot(&domain).unwrap();
    let by_label = resolve_node(&snap, "函数").unwrap().id.clone();
    assert_eq!(resolve_node(&snap, &by_label).unwrap().label, "函数");
    assert!(resolve_node(&snap, "闭包").is_none());
}
