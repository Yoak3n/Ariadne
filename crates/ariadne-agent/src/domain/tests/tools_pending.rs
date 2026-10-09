//! `mark_pending`：kind 词表与 note 非空的门槛。

use super::super::*;
use super::fixtures::*;
use cos::core::Context;
use cos::tools::Tool;
use std::sync::Arc;

#[tokio::test]
async fn mark_pending_is_gated() {
    let store = Arc::new(PendingStore::new());
    let tool = MarkPendingTool::new(store.clone());
    let ctx = Context::root();

    let bad = tool
        .execute(
            &ctx,
            &run_with(
                "mark_pending",
                serde_json::json!({ "kind": "随便", "note": "x" }),
            ),
        )
        .await
        .unwrap();
    assert!(bad.is_error);
    assert_eq!(bad.error.unwrap().code, "GATE_KIND");

    let empty = tool
        .execute(
            &ctx,
            &run_with(
                "mark_pending",
                serde_json::json!({ "kind": "pending", "note": "  " }),
            ),
        )
        .await
        .unwrap();
    assert!(empty.is_error);
    assert_eq!(empty.error.unwrap().code, "BAD_ARGS");

    let ok = tool
        .execute(
            &ctx,
            &run_with(
                "mark_pending",
                serde_json::json!({ "kind": "pending", "node": "函数", "note": "想搞懂闭包" }),
            ),
        )
        .await
        .unwrap();
    assert!(!ok.is_error);
    let items = store.list();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].node.as_deref(), Some("函数"));
}
