//! 主干工具的单测：view_tree 的骨架/下钻/缺失三态与术语前置标注，
//! mark_pending / mark_term 的门槛。

use std::sync::Arc;

use cos::core::Context;
use cos::tools::{Tool, ToolCaller, ToolRun};

use super::*;
use crate::db::{NodeRow, Overview, Snapshot, TermPrereq, TermRow};

fn snap() -> Arc<Snapshot> {
    Arc::new(Snapshot {
        domain_id: "dom_1".into(),
        domain_name: Some("Python".into()),
        calibration_json: None,
        current_node_id: None,
        overview: Overview::default(),
        cards_by_reason: vec![],
        nodes: vec![
            NodeRow {
                id: "n_root".into(),
                label: "Python 入门".into(),
                parent_id: None,
                depth: 1,
                scope: "全景".into(),
                lifecycle: "待补".into(),
                evidence_grade: "属推断待验".into(),
            },
            NodeRow {
                id: "n_a".into(),
                label: "语言基础".into(),
                parent_id: Some("n_root".into()),
                depth: 2,
                scope: "全景".into(),
                lifecycle: "学习中".into(),
                evidence_grade: "锚定依据".into(),
            },
        ],
        edges: vec![],
        sources: vec![],
        terms: vec![],
        cards: vec![],
        signals: vec![],
        path_entries: vec![],
    })
}

fn run_with(arguments: serde_json::Value) -> ToolRun {
    ToolRun {
        call_id: "c1".into(),
        name: "t".into(),
        arguments,
        turn: 1,
        step: 1,
        caller: ToolCaller {
            role: "trunk".into(),
        },
    }
}

#[tokio::test]
async fn view_tree_lists_outline_then_drills_down() {
    let tool = ViewTreeTool::new(snap());
    let ctx = Context::root();

    let outline = tool
        .execute(&ctx, &run_with(serde_json::json!({})))
        .await
        .unwrap();
    assert!(outline.content.contains("Python 入门"), "{}", outline.content);
    assert!(outline.content.contains("语言基础"));

    let detail = tool
        .execute(&ctx, &run_with(serde_json::json!({ "node": "语言基础" })))
        .await
        .unwrap();
    assert!(detail.content.contains("锚定依据"), "{}", detail.content);
    assert!(detail.content.contains("生命周期 学习中"));

    let missing = tool
        .execute(&ctx, &run_with(serde_json::json!({ "node": "不存在" })))
        .await
        .unwrap();
    assert!(missing.content.contains("图上没有"));
}

#[tokio::test]
async fn mark_pending_is_gated() {
    let store = Arc::new(PendingStore::new());
    let tool = MarkPendingTool::new(store.clone());
    let ctx = Context::root();

    let bad_kind = tool
        .execute(&ctx, &run_with(serde_json::json!({ "kind": "乱写", "note": "x" })))
        .await
        .unwrap();
    assert!(bad_kind.is_error);
    assert_eq!(bad_kind.error.unwrap().code, "GATE_KIND");

    let empty = tool
        .execute(
            &ctx,
            &run_with(serde_json::json!({ "kind": "pending", "note": "  " })),
        )
        .await
        .unwrap();
    assert!(empty.is_error);

    let ok = tool
        .execute(
            &ctx,
            &run_with(
                serde_json::json!({ "kind": "pending", "note": "想搞懂装饰器", "node": "语言基础" }),
            ),
        )
        .await
        .unwrap();
    assert!(!ok.is_error);
    let items = store.list();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].node.as_deref(), Some("语言基础"));
}

/// `mark_term`：等级词表 / 术语名长度 / 解释长度三道门槛，过了才收集。
#[tokio::test]
async fn mark_term_is_gated_and_collects() {
    let store = Arc::new(TermStore::new());
    let tool = MarkTermTool::new(store.clone());
    let ctx = Context::root();

    // 等级必须在词表内
    let bad_level = tool
        .execute(
            &ctx,
            &run_with(serde_json::json!({ "term": "装饰器", "familiarity": "乱写" })),
        )
        .await
        .unwrap();
    assert!(bad_level.is_error);
    assert_eq!(bad_level.error.unwrap().code, "GATE_FAMILIARITY");

    // 术语名不是句子
    let long_term = tool
        .execute(
            &ctx,
            &run_with(serde_json::json!({ "term": "装".repeat(31), "familiarity": "见过" })),
        )
        .await
        .unwrap();
    assert!(long_term.is_error);

    // 解释要一句话
    let long_def = tool
        .execute(
            &ctx,
            &run_with(serde_json::json!({
                "term": "装饰器", "familiarity": "见过", "definition": "长".repeat(41)
            })),
        )
        .await
        .unwrap();
    assert!(long_def.is_error);

    // 空术语名
    let empty = tool
        .execute(
            &ctx,
            &run_with(serde_json::json!({ "term": "  ", "familiarity": "见过", "definition": "x" })),
        )
        .await
        .unwrap();
    assert!(empty.is_error);

    // 解释必填（实测「可省略」= 永远不填，chip 就没 hover 内容了）
    let no_def = tool
        .execute(
            &ctx,
            &run_with(serde_json::json!({ "term": "闭包", "familiarity": "查过" })),
        )
        .await
        .unwrap();
    assert!(no_def.is_error);
    assert_eq!(no_def.error.unwrap().code, "BAD_ARGS");

    // 正常登记
    let ok = tool
        .execute(
            &ctx,
            &run_with(serde_json::json!({
                "term": "装饰器", "familiarity": "没见过", "definition": "定义期把函数换成返回值"
            })),
        )
        .await
        .unwrap();
    assert!(!ok.is_error, "{}", ok.content);
    let up = tool
        .execute(
            &ctx,
            &run_with(serde_json::json!({
                "term": "装饰器", "familiarity": "已掌握", "definition": "定义期把函数换成返回值"
            })),
        )
        .await
        .unwrap();
    assert!(!up.is_error);

    let notes = store.list();
    assert_eq!(notes.len(), 2);
    assert_eq!(notes[0].term, "装饰器");
    assert_eq!(notes[0].definition.as_deref(), Some("定义期把函数换成返回值"));
    assert_eq!(notes[1].familiarity, "已掌握");
}

/// `view_tree` 的节点细节要标出术语**未接触的前置**（解释收敛在哪儿）。
#[tokio::test]
async fn view_tree_marks_unmet_term_prereqs() {
    let mut snap = (*snap()).clone();
    snap.terms = vec![TermRow {
        id: "t1".into(),
        term: "装饰器".into(),
        definition: None,
        familiarity: "没见过".into(),
        node_id: Some("n_a".into()),
        source_id: None,
        prereqs: vec![
            TermPrereq {
                term: "闭包".into(),
                familiarity: "没见过".into(),
            },
            TermPrereq {
                term: "函数".into(),
                familiarity: "已掌握".into(),
            },
        ],
    }];
    let tool = ViewTreeTool::new(Arc::new(snap));
    let ctx = Context::root();

    let detail = tool
        .execute(&ctx, &run_with(serde_json::json!({ "node": "语言基础" })))
        .await
        .unwrap();
    assert!(
        detail.content.contains("装饰器（前置未接触：闭包）"),
        "{}",
        detail.content
    );
    assert!(!detail.content.contains("函数）"), "已掌握的前置不该标出来");
}
