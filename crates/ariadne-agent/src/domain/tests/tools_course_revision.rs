//! 课程修订工具：`submit_course_revision` 的门槛、收集与一轮一份。

use super::super::*;
use super::fixtures::*;
use cos::core::Context;
use cos::tools::Tool;
use std::sync::Arc;

fn good_revision() -> serde_json::Value {
    serde_json::json!({
        "add_nodes": [
            {
                "label": "操作系统的发展与 xv6 的位置",
                "parent": "预备与环境（指引）",
                "placement": "first",
                "evidence": "属推断待验",
                "summary": "从批处理到分时，再到 xv6 的教学取舍",
                "reason": "用户要求先讲发展历史作为导论"
            }
        ],
        "specs": [
            {
                "node": "操作系统的发展与 xv6 的位置",
                "objectives": ["能说出操作系统从批处理到分时的三次变化"],
                "scope_in": ["批处理", "分时", "xv6 为什么保留最小接口"],
                "scope_out": ["不展开具体调度算法"],
                "acceptance": ["能用自己的话讲清为什么需要操作系统"],
                "reason": "导论只铺背景，不抢后面章节的内容"
            }
        ],
        "start_node": "操作系统的发展与 xv6 的位置"
    })
}

#[tokio::test]
async fn submit_course_revision_accepts_and_collects() {
    let store = Arc::new(CourseRevisionStore::new());
    let tool = SubmitCourseRevisionTool::new(store.clone());
    let outcome = tool
        .execute(
            &Context::root(),
            &run_with("submit_course_revision", good_revision()),
        )
        .await
        .unwrap();
    assert!(!outcome.is_error, "{outcome:?}");
    let revision = store.take().expect("应收集到改动清单");
    assert_eq!(revision.add_nodes.len(), 1);
    assert_eq!(revision.specs.len(), 1);
    assert_eq!(
        revision.start_node.as_deref(),
        Some("操作系统的发展与 xv6 的位置")
    );
    assert!(store.take_rejections().is_empty());
}

#[tokio::test]
async fn submit_course_revision_rejects_empty_and_records() {
    let store = Arc::new(CourseRevisionStore::new());
    let tool = SubmitCourseRevisionTool::new(store.clone());
    let outcome = tool
        .execute(
            &Context::root(),
            &run_with("submit_course_revision", serde_json::json!({})),
        )
        .await
        .unwrap();
    assert!(outcome.is_error);
    assert!(store.take().is_none());
    assert_eq!(store.take_rejections().len(), 1, "被拦的尝试要可见");
}

#[tokio::test]
async fn submit_course_revision_is_one_per_round() {
    let store = Arc::new(CourseRevisionStore::new());
    let tool = SubmitCourseRevisionTool::new(store.clone());
    tool.execute(
        &Context::root(),
        &run_with("submit_course_revision", good_revision()),
    )
    .await
    .unwrap();
    let second = tool
        .execute(
            &Context::root(),
            &run_with("submit_course_revision", good_revision()),
        )
        .await
        .unwrap();
    assert!(second.is_error, "一轮只收一份");
    assert!(store.has_submission());
}
