//! `mark_term`：等级词表与长度上限的门槛（解释必填）。

use super::super::*;
use super::fixtures::*;
use cos::core::Context;
use cos::tools::Tool;
use std::sync::Arc;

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
