//! 生成线的自动上下文压缩（视图层）：超阈值时把旧历史压成一条检查点事件。
//!
//! 与 dsh 的 compaction 同思路，但落在**模型视野**而不是会话日志：
//! - 会话日志全量保留（事实源不丢，可回放）；
//! - 检查点写成 `custom { name = "compaction", data = { kind, text } }`；
//! - [`super::context::derive_messages_with_floor`] 以它为地板：摘要 + 地板前最近
//!   [`KEEP_TURNS`] 轮原文 + 地板之后的新事件。
//!
//! 触发在每次 step 请求前（只对 `role = "gen"` 的生成线）：估算当前视野的 token，
//! 超过 [`TRIGGER_TOKENS`] 就调用一次摘要模型；摘要失败不阻断本轮（按全量历史继续）。
//!
//! 为什么不用 cos 的 plugin-memory：那条线是「超阈值 → 摘要 + 尾部窗口」的通用实现，
//! 挂在插件层；生成线是零插件装配，而且我们需要把检查点写进会话事实源（续跑/回溯），
//! 所以放在驱动层做一份薄的。

use std::sync::Arc;

use cos::llm::{ChunkDelta, LlmAdapter, LlmRequest, Message};
use cos::session::{Session, SessionEventData};
use futures::StreamExt;

use super::context::{derive_messages_with_floor, COMPACT_EVENT};
use super::core::{AgentCore, LoopError};

/// 生成线请求前的压缩钩子：只对 `role = "gen"` 生效；失败不阻断本轮。
pub(super) async fn compact_before_request(core: &AgentCore) -> Result<(), LoopError> {
    if core.options.role.as_deref() != Some("gen") {
        return Ok(());
    }
    let result = tokio::select! {
        result = compact_if_needed(&core.session, &core.adapter) => result,
        _ = core.wait_cancelled() => return Err(LoopError::Aborted),
    };
    if let Err(error) = result {
        eprintln!("[driver] 上下文压缩失败（本轮按全量历史继续）：{error}");
    }
    Ok(())
}

/// 触发压缩的视野 token 估算（≈ 字符数 / 3，CJK 偏保守）。
pub(super) const TRIGGER_TOKENS: usize = 20_000;

/// 压缩时保留的最近轮数（按 user 消息计；一轮 = 一条任务消息及其后续工具轮）。
pub(super) const KEEP_TURNS: usize = 6;

/// 头部至少要有这么多条消息才值得压缩（否则只是尾巴超了，压了也没用）。
const MIN_HEAD_MESSAGES: usize = 4;

/// 摘要正文上限（字符）；超出截断，避免检查点本身撑大视野。
const MAX_SUMMARY_CHARS: usize = 2000;

/// 摘要调用是独立的一次模型请求（不落会话、不进 request/header）。
const SUMMARY_PROMPT: &str = "你是生成线的上下文压缩器：把上面的对话历史压成一份交接摘要，\
供同一阶段继续工作。必须保留：本阶段目标与进度、已完成的动作与结论、产物路径\
（sources/ 文件、notes-*.md、已落库结果）、证据来源 URL、被拒收的原因、未决问题与下一步。\
不要复述工具原始输出；不要调用工具；只输出摘要正文（≤800 字），直接给结果，不要展开推理。";

/// 视野 token 估算：消息 JSON 的字符数 / 3（结构化开销与 CJK 都算在内，偏保守）。
pub(super) fn estimate_tokens(messages: &[Message]) -> usize {
    let chars: usize = messages
        .iter()
        .map(|message| {
            serde_json::to_string(message)
                .map(|text| text.chars().count())
                .unwrap_or(0)
        })
        .sum();
    chars / 3
}

/// 尾巴从哪条消息开始：保留最近 `keep` 个 user 轮（返回值 = 消息下标）。
///
/// 边界落在 user 消息上，工具调用/结果对不会被切开。
pub(super) fn tail_split(messages: &[Message], keep: usize) -> usize {
    let starts: Vec<usize> = messages
        .iter()
        .enumerate()
        .filter(|(_, message)| matches!(message, Message::User(_)))
        .map(|(index, _)| index)
        .collect();
    if starts.len() <= keep {
        return 0;
    }
    starts[starts.len() - keep]
}

/// 超阈值就压一次；返回 `Some(摘要)` = 已写检查点，`None` = 不需要/没压。
///
/// 摘要是独立模型调用：失败原样返回错误，调用方决定是否继续（生成线选择继续）。
pub(super) async fn compact_if_needed(
    session: &Session,
    adapter: &Arc<dyn LlmAdapter>,
) -> Result<Option<String>, String> {
    let messages = derive_messages_with_floor(session);
    if estimate_tokens(&messages) < TRIGGER_TOKENS {
        return Ok(None);
    }
    let split = tail_split(&messages, KEEP_TURNS);
    if split < MIN_HEAD_MESSAGES {
        return Ok(None);
    }
    let head: Vec<Message> = messages[..split].to_vec();
    let request = LlmRequest {
        system: Some(SUMMARY_PROMPT.to_string()),
        messages: head,
        tools: Vec::new(),
    };
    let mut stream = adapter.stream(&request);
    let mut summary = String::new();
    while let Some(item) = stream.next().await {
        match item {
            Ok(chunk) => {
                if let ChunkDelta::Text { text } = chunk.delta {
                    summary.push_str(&text);
                }
            }
            Err(error) => return Err(format!("摘要调用失败：{error}")),
        }
    }
    let summary = summary.trim();
    if summary.is_empty() {
        return Err("摘要为空（模型只推演未落正文）".to_string());
    }
    let text: String = summary.chars().take(MAX_SUMMARY_CHARS).collect();
    session.append(SessionEventData::Custom {
        name: COMPACT_EVENT.into(),
        data: serde_json::json!({ "kind": "compaction", "text": text }),
    });
    Ok(Some(text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use cos::llm::{AssistantMessage, ContentBlock};
    use cos::{session::Session, UserMessage};
    use cos_test_support::{MockAdapter, MockReply};

    fn text_block(text: &str) -> AssistantMessage {
        AssistantMessage::new(vec![ContentBlock::Text {
            text: text.to_string(),
        }])
    }

    fn user(text: &str) -> Message {
        Message::User(UserMessage::new(text))
    }

    #[test]
    fn estimate_counts_chars_over_three() {
        let messages = vec![user(&"字".repeat(3000))];
        assert!(
            estimate_tokens(&messages) >= 1000,
            "3000 字应估成至少 1000 tokens"
        );
    }

    #[test]
    fn tail_split_lands_on_a_user_turn() {
        let messages = vec![
            user("u1"),
            Message::Assistant(text_block("a1")),
            Message::Tool(cos::llm::ToolResultMessage {
                content: "r1".into(),
                call_id: Some("c1".into()),
            }),
            user("u2"),
            Message::Assistant(text_block("a2")),
            user("u3"),
            Message::Assistant(text_block("a3")),
        ];
        // 保留最近 2 轮 → 从 u2 开始；工具结果不会被切在头里
        assert_eq!(tail_split(&messages, 2), 3);
    }

    /// 超阈值 → 追加检查点；视野变成「摘要 + 最近 KEEP_TURNS 轮」。
    #[tokio::test(flavor = "multi_thread")]
    async fn compaction_writes_checkpoint_and_keeps_recent_turns() {
        let session = Session::new("compact-test");
        for turn in 1..=8 {
            session.append(SessionEventData::UserMessage(UserMessage::new(format!(
                "turn-{turn}-{}",
                "长".repeat(8000)
            ))));
            session.append(SessionEventData::AssistantMessage {
                turn,
                step: 1,
                message: text_block(&format!("answer-{turn}")),
                usage: None,
            });
        }
        let adapter: Arc<dyn LlmAdapter> = Arc::new(MockAdapter::new(
            "mock",
            vec![MockReply::text("交接摘要：前八轮的目标与结论……")],
        ));
        let summary = compact_if_needed(&session, &adapter)
            .await
            .expect("压缩应成功")
            .expect("应产生摘要");
        assert!(summary.contains("交接摘要"));

        let after = derive_messages_with_floor(&session);
        match &after[0] {
            Message::Custom { name, .. } => assert_eq!(name, COMPACT_EVENT),
            other => panic!("第一条应是压缩检查点，实际 {other:?}"),
        }
        let users: Vec<String> = after
            .iter()
            .filter_map(|message| match message {
                Message::User(user) => Some(user.content.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(users.len(), KEEP_TURNS, "压缩后只保留最近 KEEP_TURNS 轮");
        assert!(
            users[0].starts_with("turn-3-"),
            "应从第 3 轮开始：{users:?}"
        );
        assert!(users.last().unwrap().starts_with("turn-8-"));
    }

    /// 低于阈值不压、不写事件。
    #[tokio::test(flavor = "multi_thread")]
    async fn below_threshold_is_a_noop() {
        let session = Session::new("compact-small");
        session.append(SessionEventData::UserMessage(UserMessage::new("短问题")));
        let adapter: Arc<dyn LlmAdapter> = Arc::new(MockAdapter::new(
            "mock",
            vec![MockReply::text("不该被调用")],
        ));
        let result = compact_if_needed(&session, &adapter).await.unwrap();
        assert!(result.is_none());
        assert_eq!(session.events().len(), 1);
    }
}
