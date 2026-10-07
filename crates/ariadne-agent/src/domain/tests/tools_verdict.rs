//! 线③判定工具：`submit_verdict` 的门槛、一轮一次、越界引用留痕。

use super::super::*;
use super::fixtures::*;
use cos::core::Context;
use cos::tools::Tool;
use std::collections::HashSet;
use std::sync::Arc;

// ---- submit_verdict（线③） ----

fn known() -> Arc<HashSet<String>> {
    Arc::new(
        ["参数与返回值", "作用域"]
            .iter()
            .map(|s| s.to_string())
            .collect(),
    )
}

fn good_verdict() -> serde_json::Value {
    serde_json::json!({
        "verdict": "差一点",
        "covered": ["参数与返回值"],
        "missing": [{ "node": "作用域", "why": "没提局部与全局的区别" }],
        "wrong": []
    })
}

#[tokio::test]
async fn submit_verdict_accepts_well_formed() {
    let store = Arc::new(VerdictStore::new());
    let tool = SubmitVerdictTool::new(known(), store.clone());
    let outcome = tool
        .execute(
            &Context::root(),
            &run_with("submit_verdict", good_verdict()),
        )
        .await
        .unwrap();
    assert!(!outcome.is_error, "{outcome:?}");
    assert_eq!(store.take().unwrap().missing.len(), 1);
    assert!(store.rejections().is_empty());
}

#[tokio::test]
async fn submit_verdict_rejects_out_of_neighborhood_and_records_it() {
    let store = Arc::new(VerdictStore::new());
    let tool = SubmitVerdictTool::new(known(), store.clone());
    let mut args = good_verdict();
    args["missing"] = serde_json::json!([{ "node": "闭包", "why": "没提" }]);
    let outcome = tool
        .execute(&Context::root(), &run_with("submit_verdict", args))
        .await
        .unwrap();
    assert!(outcome.is_error);
    assert_eq!(outcome.error.unwrap().code, "GATE_VERDICT");
    // 拒收信息要把清单摆出来，模型才能一次改对
    assert!(
        outcome.content.contains("参数与返回值"),
        "{}",
        outcome.content
    );
    assert!(store.take().is_none(), "被拒的判定不应入库");
    assert_eq!(store.rejections().len(), 1);
}

#[tokio::test]
async fn submit_verdict_second_submission_is_rejected() {
    let store = Arc::new(VerdictStore::new());
    let tool = SubmitVerdictTool::new(known(), store.clone());
    let ctx = Context::root();
    assert!(
        !tool
            .execute(&ctx, &run_with("submit_verdict", good_verdict()))
            .await
            .unwrap()
            .is_error
    );
    let second = tool
        .execute(&ctx, &run_with("submit_verdict", good_verdict()))
        .await
        .unwrap();
    assert!(second.is_error);
    assert_eq!(second.error.unwrap().code, "GATE_JOIN");
}

#[test]
fn verdict_gate_only_rejects_written_but_wrong() {
    let known = known();
    // 只拒「写了但写错」：没写的一律放行
    let passed = Verdict {
        verdict: "讲清了".into(),
        covered: vec![],
        missing: vec![],
        wrong: vec![],
        advice: None,
    };
    assert_eq!(validate(&passed, &known), Ok(()));
    assert!(passed.passed());

    let outside = Verdict {
        verdict: "差一点".into(),
        covered: vec!["闭包".into()],
        missing: vec![],
        wrong: vec![WrongItem {
            point: "说作用域是全局的".into(),
            fix: "改成局部优先".into(),
        }],
        advice: None,
    };
    assert!(validate(&outside, &known)
        .unwrap_err()
        .contains("不在本次检查的邻域里"));

    let word = Verdict {
        verdict: "还行吧".into(),
        ..passed
    };
    assert!(validate(&word, &known).unwrap_err().contains("判定必须是"));
}
