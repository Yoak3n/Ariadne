//! 主干工具的单测：view_tree 的骨架/下钻/缺失三态，mark_pending 的门槛。

use super::*;
use crate::db::{NodeRow, Overview};
use cos::tools::ToolCaller;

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
