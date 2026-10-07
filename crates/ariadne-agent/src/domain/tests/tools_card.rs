//! 看图与收集类工具：`view_tree` / `mark_pending` / `mark_term` / `write_card`。

use super::super::*;
use super::fixtures::*;
use cos::core::Context;
use cos::tools::Tool;
use std::sync::Arc;

#[tokio::test]
async fn view_tree_lists_outline_then_drills_down() {
    let tool = ViewTreeTool::new(view());
    let ctx = Context::root();

    // 无参数 → 骨架：根 + 一级分支
    let outline = tool
        .execute(&ctx, &run_with("view_tree", serde_json::json!({})))
        .await
        .unwrap();
    assert!(outline.content.contains("图谱骨架"));
    assert!(outline.content.contains("Python 入门"));
    assert!(outline.content.contains("函数"), "{}", outline.content);

    // 带 node → 细节：子节点、来源、卡片、术语（含未接触前置）、待补
    let detail = tool
        .execute(
            &ctx,
            &run_with("view_tree", serde_json::json!({ "node": "函数" })),
        )
        .await
        .unwrap();
    assert!(
        detail.content.contains("子节点：作用域"),
        "{}",
        detail.content
    );
    assert!(detail.content.contains("可用来源：流畅的 Python"));
    assert!(detail.content.contains("关联卡片：装饰器"));
    assert!(
        detail.content.contains("闭包（前置未接触：作用域）"),
        "{}",
        detail.content
    );
    assert!(detail.content.contains("未解决待补：想搞懂闭包"));

    // 找不到 → 明确说没有，并给下一条指令
    let missing = tool
        .execute(
            &ctx,
            &run_with("view_tree", serde_json::json!({ "node": "协程" })),
        )
        .await
        .unwrap();
    assert!(missing.content.contains("图上没有「协程」"));
}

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

#[tokio::test]
async fn mark_term_is_gated_and_collects() {
    let store = Arc::new(TermStore::new());
    let tool = MarkTermTool::new(store.clone());
    let ctx = Context::root();

    let bad_level = tool
        .execute(
            &ctx,
            &run_with(
                "mark_term",
                serde_json::json!({ "term": "闭包", "familiarity": "懂了", "definition": "带环境的函数" }),
            ),
        )
        .await
        .unwrap();
    assert_eq!(bad_level.error.unwrap().code, "GATE_FAMILIARITY");

    // 解释必填：chip 的 hover 全靠它
    let no_def = tool
        .execute(
            &ctx,
            &run_with(
                "mark_term",
                serde_json::json!({ "term": "闭包", "familiarity": "见过" }),
            ),
        )
        .await
        .unwrap();
    assert_eq!(no_def.error.unwrap().code, "BAD_ARGS");

    let long_term = tool
        .execute(
            &ctx,
            &run_with(
                "mark_term",
                serde_json::json!({
                    "term": "闭包就是函数加上它定义时的环境这一整套东西，说白了就是把变量裹进去",
                    "familiarity": "见过",
                    "definition": "带环境的函数"
                }),
            ),
        )
        .await
        .unwrap();
    assert_eq!(long_term.error.unwrap().code, "BAD_ARGS");

    let ok = tool
        .execute(
            &ctx,
            &run_with(
                "mark_term",
                serde_json::json!({ "term": "闭包", "familiarity": "见过", "definition": "带环境的函数" }),
            ),
        )
        .await
        .unwrap();
    assert!(!ok.is_error);
    assert_eq!(store.list().len(), 1);
}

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
