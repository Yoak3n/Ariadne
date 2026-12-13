//! `mark_pending`：kind 词表与 note 非空的门槛。

use super::super::*;
use super::fixtures::*;
use crate::tools::narrated::NarratedTool;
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

/// 回归：`mark_pending` 自己就有 `note` 业务字段，旁白包装不能把它剥掉。
#[tokio::test]
async fn narrated_mark_pending_keeps_the_pending_note() {
    let store = Arc::new(PendingStore::new());
    let tool = NarratedTool::new(Arc::new(MarkPendingTool::new(store.clone())));
    let ctx = Context::root();

    let schema = tool.parameters();
    assert_eq!(
        schema["required"],
        serde_json::json!(["kind", "note"]),
        "业务 note 仍必须是必填字段"
    );
    assert!(
        schema["properties"]["note"]["description"]
            .as_str()
            .is_some_and(|text| text.contains("待补")),
        "旁白包装不能改写业务 note 的说明"
    );

    let ok = tool
        .execute(
            &ctx,
            &run_with(
                "mark_pending",
                serde_json::json!({ "kind": "pending", "note": "想搞懂闭包" }),
            ),
        )
        .await
        .unwrap();
    assert!(!ok.is_error, "mark_pending 被拒：{:?}", ok.error);
    assert_eq!(store.list()[0].note, "想搞懂闭包");
}
