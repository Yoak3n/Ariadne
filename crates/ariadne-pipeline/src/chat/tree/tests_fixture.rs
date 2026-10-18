//! 会话树投影测试的**事件夹具**：按真实日志形状造事件。
//!
//! 切轮与插点的测试（`tests`）与步明细的测试（`tests_steps`）共用这一份——
//! 两边的日志形状必须一致，各造一份必然漂移。

use super::*;
use cos::llm::{AssistantMessage, ContentBlock, ToolResultMessage};
use cos::session::{SessionEventData, ToolError, TurnEndReason};
use cos::UserMessage;

pub(super) fn ev(seq: u64, branch: Option<&str>, data: SessionEventData) -> SessionEvent {
    ev_at(seq, 0, branch, data)
}

/// 带时间戳的事件（时长统计的测试用；`time` 是 Unix epoch 毫秒）。
pub(super) fn ev_at(
    seq: u64,
    time: u64,
    branch: Option<&str>,
    data: SessionEventData,
) -> SessionEvent {
    SessionEvent {
        seq,
        time,
        branch: branch.map(str::to_string),
        data,
    }
}

pub(super) fn turn_start(seq: u64, branch: Option<&str>, turn: u32) -> SessionEvent {
    ev(seq, branch, SessionEventData::TurnStart { turn })
}

/// 带时间戳的 `turn/start`（时长统计的测试用）。
pub(super) fn turn_start_at(seq: u64, time: u64, branch: Option<&str>, turn: u32) -> SessionEvent {
    ev_at(seq, time, branch, SessionEventData::TurnStart { turn })
}

/// 带时间戳的 `turn/end`（时长统计的测试用）。
pub(super) fn turn_end_at(seq: u64, time: u64, branch: Option<&str>, turn: u32) -> SessionEvent {
    ev_at(
        seq,
        time,
        branch,
        SessionEventData::TurnEnd {
            turn,
            reason: TurnEndReason::Completed,
        },
    )
}

pub(super) fn step_start(seq: u64, branch: Option<&str>, turn: u32) -> SessionEvent {
    ev(seq, branch, SessionEventData::StepStart { turn, step: 1 })
}

pub(super) fn turn_end(seq: u64, branch: Option<&str>, turn: u32) -> SessionEvent {
    ev(
        seq,
        branch,
        SessionEventData::TurnEnd {
            turn,
            reason: TurnEndReason::Completed,
        },
    )
}

pub(super) fn ask(seq: u64, branch: Option<&str>, text: &str) -> SessionEvent {
    ev(
        seq,
        branch,
        SessionEventData::UserMessage(UserMessage::new(text)),
    )
}

pub(super) fn say(seq: u64, branch: Option<&str>, turn: u32, text: &str) -> SessionEvent {
    ev(
        seq,
        branch,
        SessionEventData::AssistantMessage {
            turn,
            step: 1,
            message: AssistantMessage::new(vec![ContentBlock::Text { text: text.into() }]),
            usage: None,
        },
    )
}

/// 开支线事件（`parent_seq` 即 `BranchNode.fork_seq`）。
pub(super) fn open(
    seq: u64,
    branch: Option<&str>,
    id: &str,
    parent: Option<&str>,
    parent_seq: u64,
    label: &str,
) -> SessionEvent {
    ev(
        seq,
        branch,
        SessionEventData::BranchOpen {
            branch_id: id.into(),
            parent_branch: parent.map(str::to_string),
            parent_seq,
            label: label.into(),
        },
    )
}

/// 一步里的思考文本（`assistant/message` 的 thinking 块）。
pub(super) fn think(
    seq: u64,
    branch: Option<&str>,
    turn: u32,
    step: u32,
    text: &str,
) -> SessionEvent {
    ev(
        seq,
        branch,
        SessionEventData::AssistantMessage {
            turn,
            step,
            message: AssistantMessage::new(vec![ContentBlock::Thinking { text: text.into() }]),
            usage: None,
        },
    )
}

/// 一次工具调用（参数是模型产出的原始 JSON 串）。
pub(super) fn call(
    seq: u64,
    branch: Option<&str>,
    turn: u32,
    step: u32,
    id: &str,
    name: &str,
    arguments: &str,
) -> SessionEvent {
    ev(
        seq,
        branch,
        SessionEventData::ToolCall {
            turn,
            step,
            call_id: id.into(),
            name: name.into(),
            arguments: arguments.into(),
        },
    )
}

/// 一次工具结果（`error` 给错误身份，正常为 `None`）。
pub(super) fn result(
    seq: u64,
    branch: Option<&str>,
    turn: u32,
    step: u32,
    id: &str,
    content: &str,
    error: bool,
) -> SessionEvent {
    ev(
        seq,
        branch,
        SessionEventData::ToolResult {
            turn,
            step,
            call_id: id.into(),
            message: ToolResultMessage::new(content),
            error: error.then(|| ToolError {
                name: "Interrupted".into(),
                code: "INTERRUPTED".into(),
            }),
        },
    )
}

pub(super) fn branch_of(node: &SessionNode) -> &SessionNode {
    assert_eq!(node.kind, NodeKind::Branch, "期望分支节点");
    node
}

pub(super) fn turn_of(node: &SessionNode) -> &SessionNode {
    assert_eq!(node.kind, NodeKind::Turn, "期望轮节点");
    node
}
