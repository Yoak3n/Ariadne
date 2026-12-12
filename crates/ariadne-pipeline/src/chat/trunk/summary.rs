//! 轮摘要：按**给定轮号**从会话日志取助手正文 / 工具轨迹 / 失败原因。
//!
//! cos 的 `run_turn` 只总结「会话最后一轮 + 1」；同轮续跑没有新开轮，用它会总结
//! 到一个不存在的轮号上（正文空、错误丢失）。本模块只做这一件事，和
//! `run_resumed_turn` 配套。

use cos::session::{Session, SessionEventData, TurnEndReason};
use cos::TurnSummary;

/// 总结某一轮：助手文本（多步拼接，空行分隔）+ 工具轨迹 + `turn/end` 的失败原因。
pub(super) fn summarize(session: &Session, turn: u32) -> TurnSummary {
    let mut reply = String::new();
    let mut calls: Vec<(String, String)> = Vec::new();
    let mut results: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut error = None;
    for event in session.events() {
        match &event.data {
            SessionEventData::ToolCall {
                turn: t,
                call_id,
                name,
                arguments,
                ..
            } if *t == turn => {
                calls.push((call_id.clone(), format!("{name} {arguments}")));
            }
            SessionEventData::ToolResult {
                turn: t,
                call_id,
                message,
                ..
            } if *t == turn => {
                results.insert(call_id.clone(), message.content.clone());
            }
            SessionEventData::AssistantMessage {
                turn: t, message, ..
            } if *t == turn => {
                let text = message.text();
                if !text.is_empty() {
                    if !reply.is_empty() {
                        reply.push('\n');
                    }
                    reply.push_str(&text);
                }
            }
            SessionEventData::TurnEnd {
                turn: t,
                reason: TurnEndReason::Error { message },
            } if *t == turn => {
                error = Some(message.clone());
            }
            _ => {}
        }
    }
    let tool_trace: Vec<String> = calls
        .into_iter()
        .map(|(call_id, display)| match results.get(&call_id) {
            Some(result) => format!("{display} → {result}"),
            None => display,
        })
        .collect();
    TurnSummary {
        turn,
        // 摘要读的是人话：教学块语法在这里折成纯文本，不带给下一轮。
        reply: crate::chat::blocks::to_plain_text(&reply),
        tool_trace,
        cancelled: false,
        error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cos::llm::{AssistantMessage, ContentBlock};
    use cos::session::SessionEventData;
    use cos::session::TurnEndReason;
    use cos::UserMessage;

    fn message(text: &str) -> AssistantMessage {
        AssistantMessage {
            content: vec![ContentBlock::Text {
                text: text.to_string(),
            }],
        }
    }

    #[test]
    fn summarizes_the_named_turn_only() {
        let session = Session::new("test");
        session.append(SessionEventData::TurnStart { turn: 4 });
        session.append(SessionEventData::UserMessage(UserMessage::new("继续")));
        session.append(SessionEventData::AssistantMessage {
            turn: 4,
            step: 2,
            message: message("补上了正文"),
            usage: None,
        });
        session.append(SessionEventData::TurnStart { turn: 5 });
        session.append(SessionEventData::AssistantMessage {
            turn: 5,
            step: 1,
            message: message("下一轮的"),
            usage: None,
        });

        let summary = summarize(&session, 4);
        assert_eq!(summary.turn, 4);
        assert_eq!(summary.reply, "补上了正文");
        assert_eq!(summary.error, None);
    }

    #[test]
    fn surfaces_the_error_of_the_named_turn() {
        let session = Session::new("test");
        session.append(SessionEventData::TurnStart { turn: 1 });
        session.append(SessionEventData::TurnEnd {
            turn: 1,
            reason: TurnEndReason::Error {
                message: "llm: 请求失败".to_string(),
            },
        });
        assert_eq!(
            summarize(&session, 1).error.as_deref(),
            Some("llm: 请求失败")
        );
    }

    /// 摘要输入读纯文本：教学块语法不能带进下一轮。
    #[test]
    fn blocks_are_summarized_as_plain_text() {
        let session = Session::new("test");
        session.append(SessionEventData::TurnStart { turn: 1 });
        session.append(SessionEventData::AssistantMessage {
            turn: 1,
            step: 1,
            message: message(
                "正文。\n\n:::callout insight\n一句话点透。\n:::\n\n:::quiz single\n\
                 question: 选哪个？\noptions:\n- A\n- B\nanswer: 1\n:::",
            ),
            usage: None,
        });
        let summary = summarize(&session, 1);
        assert!(!summary.reply.contains(":::"), "{}", summary.reply);
        assert!(summary.reply.contains("一句话点透。"));
        assert!(summary.reply.contains("【答案】1. A"));
    }
}
