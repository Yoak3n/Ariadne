//! 步明细（一轮中间那几步：思考 + 工具调用）的单测。
//!
//! 与切轮/插点的测试分家：那边管树长什么样，这边管每轮里折起来的是什么。

use super::tests_fixture::*;
use super::*;

/// 步明细：思考按步收、工具调用与结果按 `callId` 配对、没回来的结果是 `None`。
#[test]
fn steps_carry_thinking_tool_calls_and_results() {
    let events = vec![
        turn_start(1, None, 1),
        ask(2, None, "主干开讲"),
        say(3, None, 1, "主干答"),
        turn_end(4, None, 1),
        open(5, Some("br_1"), "br_1", None, 4, ""),
        turn_start(6, Some("br_1"), 2),
        think(7, Some("br_1"), 2, 1, "先看看图"),
        call(
            8,
            Some("br_1"),
            2,
            1,
            "call_a",
            "view_tree",
            "{\"node\":\"坐标系\"}",
        ),
        result(9, Some("br_1"), 2, 1, "call_a", "节点列表…", false),
        // 第二步：想完就断了（工具没回来）
        think(10, Some("br_1"), 2, 2, "再查一次"),
        call(
            11,
            Some("br_1"),
            2,
            2,
            "call_b",
            "fetch_source",
            "{\"url\":\"https://x\"}",
        ),
        turn_end(12, Some("br_1"), 2),
    ];
    let root = session_tree(&events);
    let t1 = turn_of(&branch_of(&root).children[0]);
    assert!(
        t1.steps.is_empty(),
        "主干那轮只有正文，没有可折的步（所以不该出现步明细）"
    );

    let br1 = branch_of(&t1.children[0]);
    let bt = turn_of(&br1.children[0]);
    assert_eq!(bt.steps.len(), 2);
    assert_eq!(bt.steps[0].step, 1);
    assert_eq!(bt.steps[0].thinking.as_deref(), Some("先看看图"));
    assert_eq!(bt.steps[0].calls.len(), 1, "一次调用一条");
    assert_eq!(bt.steps[0].calls[0].name, "view_tree");
    assert_eq!(bt.steps[0].calls[0].arguments, "{\"node\":\"坐标系\"}");
    assert_eq!(bt.steps[0].calls[0].result.as_deref(), Some("节点列表…"));
    assert!(!bt.steps[0].calls[0].error);
    assert_eq!(bt.steps[1].step, 2, "步号用日志里的真值");
    assert_eq!(bt.steps[1].calls[0].result, None, "没回来就是 None（中断）");
}

/// 被中断的工具调用：结果在，但带错误身份 → `error` 为真。
#[test]
fn interrupted_tool_call_is_marked_as_error() {
    let events = vec![
        turn_start(1, None, 1),
        call(2, None, 1, 1, "c1", "fetch_source", "{}"),
        result(3, None, 1, 1, "c1", "（被中断）", true),
        turn_end(4, None, 1),
    ];
    let root = session_tree(&events);
    let t = turn_of(&branch_of(&root).children[0]);
    assert!(t.steps[0].calls[0].error, "带 ToolError 的结果要标成失败");
}

/// 截断按**字符**做（中文字节切会切碎），截了给省略号。
#[test]
fn steps_are_clipped_by_chars() {
    let events = vec![
        turn_start(1, None, 1),
        think(2, None, 1, 1, &"思".repeat(2_000)),
        call(3, None, 1, 1, "c1", "fetch_source", &"a".repeat(1_000)),
        result(4, None, 1, 1, "c1", &"答".repeat(2_000), false),
        turn_end(5, None, 1),
    ];
    let root = session_tree(&events);
    let t = turn_of(&branch_of(&root).children[0]);
    let step = &t.steps[0];
    let thinking = step.thinking.as_deref().unwrap();
    assert_eq!(thinking.chars().count(), super::steps::THINKING_CAP + 1);
    assert!(thinking.ends_with('…'));
    assert_eq!(
        step.calls[0].arguments.chars().count(),
        super::steps::ARGUMENT_CAP + 1
    );
    let out = step.calls[0].result.as_deref().unwrap();
    assert_eq!(out.chars().count(), super::steps::RESULT_CAP + 1);
    assert!(out.ends_with('…'));
}

/// 工具调用里模型写的人话进 StepCall；没写就是 None。
#[test]
fn step_calls_carry_the_model_note() {
    let events = vec![
        turn_start(1, None, 1),
        call(
            2,
            None,
            1,
            1,
            "c1",
            "read_file",
            "{\"path\":\"src/main.rs\",\"note\":\"正在读入口文件\"}",
        ),
        call(3, None, 1, 1, "c2", "view_tree", "{}"),
        turn_end(4, None, 1),
    ];
    let root = session_tree(&events);
    let t = turn_of(&branch_of(&root).children[0]);
    assert_eq!(t.steps[0].calls[0].note.as_deref(), Some("正在读入口文件"));
    assert_eq!(t.steps[0].calls[1].note, None);
}
