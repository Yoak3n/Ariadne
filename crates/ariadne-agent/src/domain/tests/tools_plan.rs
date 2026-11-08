//! 研究计划工具：`submit_plan` / `close_step` 的门槛、收集与拒收留痕（P2）。

use super::super::*;
use super::fixtures::*;
use cos::core::Context;
use cos::tools::Tool;
use std::sync::Arc;

fn good_plan() -> serde_json::Value {
    serde_json::json!({
        "steps": [
            { "question": "官方文档的目录结构是什么", "search_hint": "site:docs.python.org", "target_grade": "目录级" },
            { "question": "哪些概念是常见困惑", "target_grade": "参考" },
            { "question": "依赖关系的权威表述在哪" }
        ]
    })
}

#[tokio::test]
async fn submit_plan_accepts_well_formed_and_collects() {
    let store = Arc::new(PlanStore::new());
    let tool = SubmitPlanTool::new(store.clone());
    let outcome = tool
        .execute(&Context::root(), &run_with("submit_plan", good_plan()))
        .await
        .unwrap();
    assert!(!outcome.is_error, "{outcome:?}");
    let plan = store.take_submission().expect("应收集到计划");
    assert_eq!(plan.steps.len(), 3);
    assert_eq!(plan.steps[0].target_grade.as_deref(), Some("目录级"));
    assert!(store.rejections().is_empty());
}

#[tokio::test]
async fn submit_plan_rejects_and_records() {
    let store = Arc::new(PlanStore::new());
    let tool = SubmitPlanTool::new(store.clone());
    let too_short = serde_json::json!({ "steps": [{ "question": "只有一条" }] });
    let outcome = tool
        .execute(&Context::root(), &run_with("submit_plan", too_short))
        .await
        .unwrap();
    assert!(outcome.is_error);
    assert!(store.take_submission().is_none());
    assert_eq!(store.rejections().len(), 1, "被拦的尝试要可见");
}

#[tokio::test]
async fn close_step_accepts_and_collects() {
    let store = Arc::new(PlanStore::new());
    let tool = CloseStepTool::new(store.clone());
    let args = serde_json::json!({
        "step_id": "stp_1",
        "status": "completed",
        "result": "官方文档第 3 章给出目录级骨架（https://docs.python.org/3/，已抓）"
    });
    let outcome = tool
        .execute(&Context::root(), &run_with("close_step", args))
        .await
        .unwrap();
    assert!(!outcome.is_error, "{outcome:?}");
    let closes = store.take_closes();
    assert_eq!(closes.len(), 1);
    assert_eq!(closes[0].status, "completed");
}

#[tokio::test]
async fn close_step_rejects_a_different_step_and_names_the_current_one() {
    let store = Arc::new(PlanStore::new());
    store.set_current_step("stp_now");
    let tool = CloseStepTool::new(store.clone());
    let args = serde_json::json!({
        "step_id": "stp_other",
        "status": "completed",
        "result": "做了点事"
    });
    let outcome = tool
        .execute(&Context::root(), &run_with("close_step", args))
        .await
        .unwrap();
    assert!(outcome.is_error);
    assert!(
        outcome.content.contains("stp_now"),
        "拒收信息要给出当前 step：{}",
        outcome.content
    );
    assert!(store.take_closes().is_empty());
    assert_eq!(store.rejections().len(), 1);
}

#[tokio::test]
async fn close_step_rejects_non_terminal_and_empty_result() {
    let store = Arc::new(PlanStore::new());
    let tool = CloseStepTool::new(store.clone());
    let pending = serde_json::json!({ "step_id": "stp_1", "status": "running", "result": "x" });
    let outcome = tool
        .execute(&Context::root(), &run_with("close_step", pending))
        .await
        .unwrap();
    assert!(outcome.is_error);

    let no_result = serde_json::json!({ "step_id": "stp_1", "status": "completed", "result": " " });
    let outcome = tool
        .execute(&Context::root(), &run_with("close_step", no_result))
        .await
        .unwrap();
    assert!(outcome.is_error);

    assert!(store.take_closes().is_empty());
    assert_eq!(store.rejections().len(), 2);
}
