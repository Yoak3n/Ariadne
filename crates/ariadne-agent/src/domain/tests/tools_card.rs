//! `write_card`：落卡门槛（理由 / 来源 / 查重）、creator 由系统注入、拒收留痕。

use super::super::*;
use super::fixtures::*;
use cos::core::Context;
use cos::tools::Tool;
use std::sync::Arc;

#[tokio::test]
async fn write_card_gate_rejects_bad_reason() {
    let store = Arc::new(CardStore::new());
    let tool = WriteCardTool::new(store.clone());
    let mut args = good_card();
    args["reason"] = serde_json::json!("我觉得重要");
    let outcome = tool
        .execute(&Context::root(), &run_with("write_card", args))
        .await
        .unwrap();
    assert!(outcome.is_error);
    assert_eq!(outcome.error.unwrap().code, "GATE_REASON");
    assert!(store.is_empty());
}

#[tokio::test]
async fn write_card_gate_rejects_duplicate_concept() {
    let store = Arc::new(CardStore::new());
    let tool = WriteCardTool::new(store.clone());
    let ctx = Context::root();
    let first = tool
        .execute(&ctx, &run_with("write_card", good_card()))
        .await
        .unwrap();
    assert!(!first.is_error);
    let second = tool
        .execute(&ctx, &run_with("write_card", good_card()))
        .await
        .unwrap();
    assert!(second.is_error);
    assert_eq!(second.error.unwrap().code, "GATE_DUPLICATE");
    assert_eq!(store.len(), 1);
}

#[tokio::test]
async fn write_card_creator_comes_from_system_caller() {
    let store = Arc::new(CardStore::new());
    let tool = WriteCardTool::new(store.clone());
    let outcome = tool
        .execute(&Context::root(), &run_with("write_card", good_card()))
        .await
        .unwrap();
    assert!(!outcome.is_error);
    assert!(
        outcome.content.contains("trunk#turn1"),
        "{}",
        outcome.content
    );
}

/// 被拒的落卡尝试要留痕——否则事后分不清「没想落」与「想落被拦」。
#[tokio::test]
async fn write_card_rejection_is_recorded_for_audit() {
    let store = Arc::new(CardStore::new());
    let tool = WriteCardTool::new(store.clone());
    let mut args = good_card();
    args["reason"] = serde_json::json!("我觉得重要");
    let _ = tool
        .execute(&Context::root(), &run_with("write_card", args))
        .await
        .unwrap();

    let rejected = store.rejections();
    assert_eq!(rejected.len(), 1);
    assert_eq!(rejected[0].code, "GATE_REASON");
    assert_eq!(rejected[0].creator_role, "trunk");
    assert_eq!(rejected[0].creator_turn, 1);
    assert!(store.is_empty(), "被拒的卡不应落进仓储");
}

fn good_card() -> serde_json::Value {
    serde_json::json!({
        "concept": "装饰器",
        "one_line": "给函数套壳的语法糖",
        "anchor_node": "函数",
        "source": "提问沉淀",
        "reason": "用户标记"
    })
}
