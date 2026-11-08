//! 模型视野的「收束地板」：最近一条收束 / 压缩检查点之前的原文不进模型视野。
//!
//! 主线学习每换一节就写一条收束记录（`custom` 事件，`name = "converge"`；写者见
//! `ariadne-pipeline` 的 `chat/converge.rs`）。它是**模型视野的地板**——收束点之前
//! 的会话原文不再重放（会话文件保持全量，只是不喂给模型），收束文本由编排层以
//! 运行时段注入。这样「主线的新对话」接的是收束（提炼），而不是把整段聊天记录搬过去。
//!
//! 生成线的自动压缩（`name = "compaction"`，见 [`super::compact`]）共用同一套地板，
//! 但**保留最近若干轮原文**：检查点事件本身进视野（它是摘要），地板前最近
//! [`super::compact::KEEP_TURNS`] 轮按原样跟随——否则压缩后模型会丢掉刚发生的事。
//!
//! 裁剪只作用于派生口径（[`derive_messages_with_floor`]）：没有收束/检查点的会话
//! （未收束过的主线 / 检查线）与 [`Session::derive_messages`] 完全一致。

use cos::llm::Message;
use cos::session::{Session, SessionEvent, SessionEventData};

/// 收束记录的事件名（`custom` 事件的 `name`；见 `chat/converge.rs`）。
pub const CONVERGE_EVENT: &str = "converge";

/// 自动压缩检查点的事件名（`custom` 事件的 `name`；见 [`super::compact`]）。
pub(super) const COMPACT_EVENT: &str = "compaction";

/// 最近的收束记录 seq（无则 `None`）。
///
/// 对编排层公开：收束时用它划定「本节」的范围（地板之后的事件）。
pub fn converge_floor(events: &[SessionEvent]) -> Option<u64> {
    events
        .iter()
        .filter_map(|event| match &event.data {
            SessionEventData::Custom { name, .. } if name == CONVERGE_EVENT => Some(event.seq),
            _ => None,
        })
        .max()
}

/// 最近一条视野地板事件（收束或压缩检查点）及其是否为压缩检查点。
fn view_floor(events: &[SessionEvent]) -> Option<(&SessionEvent, bool)> {
    events
        .iter()
        .filter_map(|event| match &event.data {
            SessionEventData::Custom { name, .. } if name == CONVERGE_EVENT => Some((event, false)),
            SessionEventData::Custom { name, .. } if name == COMPACT_EVENT => Some((event, true)),
            _ => None,
        })
        .max_by_key(|(event, _)| event.seq)
}

/// 按收束点裁剪后的事件子集（派生的取样范围）。
///
/// - 主干轮：只保留收束点之后的事件；
/// - 支线轮：收束点之后的事件 + **当前支线自己的全部事件**——收束后自行续聊的
///   老支线，自己的历史不丢；收束后新开支线的 `BranchOpen` 也在自己的事件里，
///   祖先链照常走通（收束前的祖先原文则按地板裁掉）。
fn events_with_floor(
    events: &[SessionEvent],
    current: Option<&str>,
    floor: u64,
) -> Vec<SessionEvent> {
    events
        .iter()
        .filter(|event| match current {
            Some(branch) => event.seq > floor || event.branch.as_deref() == Some(branch),
            None => event.seq > floor,
        })
        .cloned()
        .collect()
}

/// 派生模型可见消息：按最近的收束/压缩检查点裁剪视野。
pub fn derive_messages_with_floor(session: &Session) -> Vec<Message> {
    let current = session.current_branch();
    let events = session.events();
    let Some((marker, compaction)) = view_floor(&events) else {
        return session.derive_messages();
    };
    let floor = marker.seq;
    // 收束（聊天线）与支线保持旧口径：收束文本由编排层以提示词段注入；
    // 只有生成线的压缩检查点需要「摘要 + 最近轮原文」。
    if !compaction || current.is_some() {
        let kept = events_with_floor(&events, current.as_deref(), floor);
        return cos::session::derive_messages(&kept, current.as_deref());
    }
    let tail = compaction_tail_start(&events, floor, super::compact::KEEP_TURNS);
    let mut kept: Vec<SessionEvent> = Vec::with_capacity(events.len());
    // 顺序即视野顺序：摘要（检查点事件）在前，最近轮原文随后，地板之后的照常。
    kept.push(marker.clone());
    kept.extend(
        events
            .iter()
            .filter(|event| event.seq >= tail && event.seq < floor)
            .cloned(),
    );
    kept.extend(events.iter().filter(|event| event.seq > floor).cloned());
    cos::session::derive_messages(&kept, None)
}

/// 压缩检查点之前、最近 `keep` 个 user 轮的第一条 seq（边界落在 user 消息上）。
fn compaction_tail_start(events: &[SessionEvent], floor: u64, keep: usize) -> u64 {
    let starts: Vec<u64> = events
        .iter()
        .filter(|event| event.seq < floor && event.branch.is_none())
        .filter(|event| matches!(event.data, SessionEventData::UserMessage(_)))
        .map(|event| event.seq)
        .collect();
    if starts.len() <= keep {
        return 1;
    }
    starts[starts.len() - keep]
}

#[cfg(test)]
mod tests {
    use super::*;
    use cos::llm::{AssistantMessage, ContentBlock};
    use cos::UserMessage;

    fn event(seq: u64, branch: Option<&str>, data: SessionEventData) -> SessionEvent {
        SessionEvent {
            seq,
            time: 0,
            branch: branch.map(str::to_string),
            data,
        }
    }

    fn user(text: &str) -> SessionEventData {
        SessionEventData::UserMessage(UserMessage::new(text))
    }

    /// 收束记录（真实载荷形状与 `chat/converge.rs` 一致）。
    fn converge(seq: u64) -> SessionEvent {
        event(
            seq,
            None,
            SessionEventData::Custom {
                name: CONVERGE_EVENT.into(),
                data: serde_json::json!({ "node_id": "nod_x", "label": "本节", "text": "收束文本" }),
            },
        )
    }

    fn assistant(turn: u32, text: &str) -> SessionEventData {
        SessionEventData::AssistantMessage {
            turn,
            step: 1,
            message: AssistantMessage::new(vec![ContentBlock::Text {
                text: text.to_string(),
            }]),
            usage: None,
        }
    }

    fn compaction(seq: u64) -> SessionEvent {
        event(
            seq,
            None,
            SessionEventData::Custom {
                name: COMPACT_EVENT.into(),
                data: serde_json::json!({ "kind": "compaction", "text": "旧历史摘要" }),
            },
        )
    }

    fn texts(messages: &[Message]) -> Vec<String> {
        messages
            .iter()
            .filter_map(|message| match message {
                Message::User(user) => Some(user.content.clone()),
                _ => None,
            })
            .collect()
    }

    /// 主干轮：收束点之前的原文不再进视野，之后的内容照常。
    #[test]
    fn trunk_view_starts_at_the_floor() {
        let events = vec![
            event(1, None, user("旧的提问")),
            event(2, None, user("旧的追问")),
            converge(3),
            event(4, None, user("收束之后的新轮")),
        ];
        let session = Session::from_events_at("t".to_string(), events, 0);
        assert_eq!(
            texts(&derive_messages_with_floor(&session)),
            ["收束之后的新轮"]
        );
    }

    /// 无收束记录时与普通派生完全一致（研究线 / 检查线不受影响）。
    #[test]
    fn no_converge_means_no_trimming() {
        let events = vec![
            event(1, None, user("第一轮")),
            event(2, None, user("第二轮")),
        ];
        let session = Session::from_events_at("t".to_string(), events, 0);
        assert_eq!(
            texts(&derive_messages_with_floor(&session)),
            ["第一轮", "第二轮"]
        );
    }

    /// 收紧后的支线视野：自己的事件不受地板裁剪，收束前的祖先原文按地板裁掉。
    #[test]
    fn branch_view_keeps_its_own_events() {
        let events = vec![
            event(1, None, user("主干旧轮")),
            event(
                2,
                Some("br_1"),
                SessionEventData::BranchOpen {
                    branch_id: "br_1".into(),
                    parent_branch: None,
                    parent_seq: 1,
                    label: "追问".into(),
                },
            ),
            event(3, Some("br_1"), user("支线自己的旧轮")),
            converge(4),
            event(5, Some("br_1"), user("收束后继续问")),
        ];
        let session = Session::from_events_at("t".to_string(), events, 0);
        session.enter_branch(Some("br_1")).unwrap();

        assert_eq!(
            texts(&derive_messages_with_floor(&session)),
            ["支线自己的旧轮", "收束后继续问"]
        );
    }

    /// 压缩检查点：摘要（检查点事件）进视野，地板前最近 KEEP_TURNS 轮保留原文。
    #[test]
    fn compaction_view_keeps_summary_and_recent_turns() {
        let mut events = Vec::new();
        let mut seq = 0;
        for turn in 1..=8 {
            seq += 1;
            events.push(event(seq, None, user(&format!("u{turn}"))));
            seq += 1;
            events.push(event(seq, None, assistant(turn, &format!("a{turn}"))));
        }
        seq += 1;
        events.push(compaction(seq));
        seq += 1;
        events.push(event(seq, None, user("u9")));

        let session = Session::from_events_at("t".to_string(), events, 0);
        let messages = derive_messages_with_floor(&session);
        match &messages[0] {
            Message::Custom { name, .. } => assert_eq!(name, COMPACT_EVENT),
            other => panic!("第一条应是压缩检查点，实际 {other:?}"),
        }
        assert_eq!(
            texts(&messages),
            ["u3", "u4", "u5", "u6", "u7", "u8", "u9"],
            "检查点后应保留最近 6 轮 + 地板之后的新轮"
        );
    }
}
