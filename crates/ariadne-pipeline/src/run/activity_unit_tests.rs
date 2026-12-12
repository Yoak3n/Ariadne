use std::sync::{Arc, Mutex};

use cos::core::{Context, ScopeKey, ScopeTarget};
use cos::tools::{ToolCaller, ToolResultPayload, ToolRun};

use super::*;

/// 收集型 sink：每条活动拍成一行 JSON（断言看线形状）。
fn collector() -> (ActivitySink, Arc<Mutex<Vec<String>>>) {
    let seen: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let sink_seen = seen.clone();
    let sink: ActivitySink = Arc::new(move |activity: &Activity| {
        sink_seen.lock().unwrap().push(activity.to_line());
    });
    (sink, seen)
}

fn tool_run(name: &str, arguments: serde_json::Value) -> ToolRun {
    ToolRun {
        call_id: "call-1".to_string(),
        name: name.to_string(),
        arguments,
        turn: 1,
        step: 1,
        caller: ToolCaller {
            role: "agent".to_string(),
        },
    }
}

/// 派发一次工具往返（与 cos-tools 的调用方式一致：waterfall 走 All、结果定向到 agent key）。
async fn fire_round_trip(root: &Context, arguments: serde_json::Value) -> PreDecision {
    let decision = root
        .waterfall("tools/pre-execute", tool_run("view_tree", arguments), |d| {
            Box::pin(async move {
                let _ = d.value();
                PreDecision::Allow
            })
        })
        .await
        .unwrap();
    root.target(ScopeTarget::Key(ScopeKey::new("agent:chat")))
        .emit(
            "tools/result",
            Arc::new(ToolResultPayload {
                call_id: "call-1".to_string(),
                name: "view_tree".to_string(),
                content: "{}".to_string(),
                is_error: false,
            }),
        );
    decision
}

/// 开始与结束都到 sink；旁听不改决策（链尾仍 Allow）。
#[tokio::test]
async fn tool_round_trip_reaches_the_sink_and_passes_through() {
    let root = Context::root();
    let (sink, seen) = collector();
    let _face = attach_tool_activity(&root, sink).unwrap();

    let decision = fire_round_trip(&root, serde_json::json!({"depth": 2})).await;
    assert!(matches!(decision, PreDecision::Allow), "旁听不得改变决策");

    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 2, "开始与结束各一条：{seen:?}");
    assert!(
        seen[0].contains("\"kind\":\"tool_start\"")
                && seen[0].contains("\"name\":\"view_tree\"")
                // 参数以截断后的原文进载荷（JSON 里再转义一层，所以只查关键字）
                && seen[0].contains("depth"),
        "开始那行的线形状：{}",
        seen[0]
    );
    assert!(
        seen[1].contains("\"kind\":\"tool_done\"") && seen[1].contains("\"ok\":true"),
        "结束那行的线形状：{}",
        seen[1]
    );
}

/// 开始那行带上模型写的人话；没写就不出这个键。
#[tokio::test]
async fn tool_start_carries_the_model_note() {
    let root = Context::root();
    let (sink, seen) = collector();
    let _face = attach_tool_activity(&root, sink).unwrap();

    let _ = fire_round_trip(
        &root,
        serde_json::json!({"depth": 2, "note": "在读知识树，看看下一层"}),
    )
    .await;
    let seen = seen.lock().unwrap();
    assert!(
        seen[0].contains("\"note\":\"在读知识树，看看下一层\""),
        "note 应进开始那行：{}",
        seen[0]
    );
}

/// 没写 note 时线形状不多一个空键（旧消费端不受影响）。
#[test]
fn tool_start_without_note_keeps_the_old_shape() {
    let line = Activity::ToolStart {
        id: "c1".into(),
        name: "view_tree".into(),
        arguments: "{}".into(),
        note: None,
    }
    .to_line();
    assert!(!line.contains("\"note\""), "{line}");
}

/// 句柄一放监听器就卸载（寿命载体语义）。
#[tokio::test]
async fn face_drop_unregisters() {
    let root = Context::root();
    let (sink, seen) = collector();
    let face = attach_tool_activity(&root, sink).unwrap();
    drop(face);

    let _ = fire_round_trip(&root, serde_json::json!({})).await;
    assert!(
        seen.lock().unwrap().is_empty(),
        "drop 之后不该再收到：{:?}",
        seen.lock().unwrap()
    );
}

/// 线形状防漂移：前端 `lib/activity.ts::parseActivity` 就按这几个键解析。
#[test]
fn activity_line_keeps_the_wire_shape() {
    let thinking = Activity::Thinking {
        text: "想".to_string(),
    }
    .to_line();
    assert_eq!(thinking, "{\"kind\":\"thinking\",\"text\":\"想\"}");

    let done = Activity::ToolDone {
        id: "call-1".to_string(),
        ok: false,
    }
    .to_line();
    assert!(done.contains("\"kind\":\"tool_done\"") && done.contains("\"ok\":false"));
}

/// 参数预览按字符截断，不劈半个中文。
#[test]
fn argument_preview_caps_by_chars() {
    let short = "{\"term\":\"终端\"}";
    assert_eq!(argument_preview(short), short, "短参数原样");

    let long = "汉".repeat(ARGUMENT_CAP + 10);
    let preview = argument_preview(&long);
    assert_eq!(preview.chars().count(), ARGUMENT_CAP + 1, "截断 + 省略号");
    assert!(preview.ends_with('…'));
}

/// 人话也按字符截；空白 note 当作没写。
#[test]
fn note_is_trimmed_and_capped() {
    assert_eq!(
        note_of(&serde_json::json!({"note": "  做事  "})).as_deref(),
        Some("做事")
    );
    assert_eq!(note_of(&serde_json::json!({"note": "   "})), None);
    assert_eq!(note_of(&serde_json::json!({})), None);
    let long = "汉".repeat(NOTE_CAP + 10);
    let note = note_of(&serde_json::json!({ "note": long })).unwrap();
    assert_eq!(note.chars().count(), NOTE_CAP + 1);
    assert!(note.ends_with('…'));
}
