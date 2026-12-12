//! 主干会话的落盘：**每领域一个** `session.jsonl`，每轮「读出 → 续跑 → 写回」。
//!
//! 原先是每轮一个文件（`turn-NNNN.jsonl`），但支线要有多轮上下文，
//! 会话就必须跨轮活着——所以改成一份会话、整体重写。
//! 事实源仍是追加流：既有事件逐字节不变，只有尾部增长。
//!
//! 唯一的例外是**失败轮的同轮续跑**（[`prepare_resume`]）：摘掉日志尾部那一条
//! `turn/end`，让驱动器按同一个轮号继续 step——被摘的只有这一条，之前的字节不变。

use std::path::{Path, PathBuf};

use cos::session::{
    load_jsonl, save_jsonl, Session, SessionEventData, SessionHeader, TurnEndReason,
    SESSION_FORMAT_VERSION,
};

use crate::run::slugify_domain;

/// 会话文件名。
pub const SESSION_FILE: &str = "session.jsonl";

/// 会话 id（`CreateAgentOptions.session_id` 与 JSONL header 共用同一个）。
///
/// 课程键现在是**学习需求提示词**，可能很长；slug 截断 + 指纹，避免超长 header。
pub fn session_id(domain: &str) -> String {
    format!("chat-{}", slugify_domain(domain))
}

/// 会话文件路径。
pub fn session_path(dir: &Path) -> PathBuf {
    dir.join(SESSION_FILE)
}

/// 读出既有会话。
///
/// `Err` 表示日志读不动（损坏/版本不符）——由调用方决定是否从空会话开始，
/// 本层不替它吞掉。
pub fn load_session(dir: &Path, domain: &str) -> Result<Session, String> {
    let path = session_path(dir);
    if !path.exists() {
        return Ok(Session::new(session_id(domain)));
    }
    let (header, events) =
        load_jsonl(&path).map_err(|e| format!("会话日志读不动（{}）: {e}", path.display()))?;
    // 创建时间随会话带回：收尾落盘是覆盖式重写，不带回来就会被冲掉
    Ok(Session::from_events_at(
        session_id(domain),
        events,
        header.created_at_ms,
    ))
}

/// 写回会话（创建时间取自会话本身——重写不该改历史）。
pub fn save_session(session: &Session, dir: &Path, domain: &str) -> Result<(), String> {
    let header = SessionHeader {
        version: SESSION_FORMAT_VERSION,
        id: session_id(domain),
        created_at_ms: session.created_at_ms(),
        cwd: None,
    };
    save_jsonl(session, &header, session_path(dir)).map_err(|e| format!("会话落盘失败: {e}"))
}

/// 最近一条主干轮能否**原地续跑**：`Some(turn)` = 它就在日志尾部。
///
/// 只认尾部：这一轮之后若还有别的分支事件，摘掉 `turn/end` 会让主干轮跨分支
/// 一直开着（turn/start ↔ turn/end 配对不变量不允许），所以返回 `None`。
/// 失败轮之后不允许开分支（[`crate::chat::branch::open_branch`]），因此失败轮
/// 正常都在尾部；`None` 只会出现在规则生效前的旧日志里，调用方直接报错。
///
/// 两种可续形态：尾部就是它的 `turn/end`（失败收口），或根本没有 `turn/end`
/// （中断 / 进程崩溃）——后者本来就没收口，驱动器补完即可。
pub fn resumable_turn(session: &Session) -> Option<u32> {
    let events = session.events();
    let start = events.iter().rposition(|event| {
        event.branch.is_none() && matches!(event.data, SessionEventData::TurnStart { .. })
    })?;
    let turn = match &events[start].data {
        SessionEventData::TurnStart { turn } => *turn,
        _ => return None,
    };
    let tail = &events[start + 1..];
    // 这一轮之后混进了支线事件：摘 turn/end 会让主干轮跨分支开着 → 不能原地续
    if tail.iter().any(|event| event.branch.is_some()) {
        return None;
    }
    let end = tail.iter().position(|event| {
        event.branch.is_none()
            && matches!(&event.data, SessionEventData::TurnEnd { turn: t, .. } if *t == turn)
    });
    match end {
        // 有 turn/end，而且它就是日志最后一条：可以摘掉
        Some(index) if index + 1 == tail.len() => Some(turn),
        // 有 turn/end 但后面还有事件：这一轮已经收口，不能再续
        Some(_) => None,
        // 没有 turn/end（崩溃 / 中断）：这一轮本来就开着，直接续
        None => Some(turn),
    }
}

/// 为原地续跑准备会话：摘掉尾部 `turn/end` 并落盘；返回被续跑的轮号。
///
/// 不可续（见 [`resumable_turn`]，只可能是旧日志）返回 `Ok(None)`——调用方报错，
/// 不另起一轮。
pub fn prepare_resume(session: &Session, dir: &Path, domain: &str) -> Result<Option<u32>, String> {
    let Some(turn) = resumable_turn(session) else {
        return Ok(None);
    };
    let mut events = session.events();
    let drop_tail = events.last().is_some_and(|event| {
        event.branch.is_none()
            && matches!(&event.data, SessionEventData::TurnEnd { turn: t, .. } if *t == turn)
    });
    if drop_tail {
        events.pop();
    }
    // Session 只有追加口，摘尾部事件要重建后再落盘
    let prepared = Session::from_events_at(session.id(), events, session.created_at_ms());
    save_session(&prepared, dir, domain)?;
    Ok(Some(turn))
}

/// 最近一条主干轮的轮号（还没跑过主干轮时为 `None`）。
pub fn last_trunk_turn(session: &Session) -> Option<u32> {
    session
        .events()
        .iter()
        .rev()
        .find_map(|event| match &event.data {
            SessionEventData::TurnStart { turn } if event.branch.is_none() => Some(*turn),
            _ => None,
        })
}

/// 最近一条主干轮的正文（课程修订的输入：用户是看了这一节才发现大纲问题）。
///
/// 只取这一轮的主线 `AssistantMessage`，按事件序拼接；没有正文返回 `None`。
pub fn last_trunk_text(dir: &Path, domain: &str) -> Result<Option<String>, String> {
    let session = load_session(dir, domain)?;
    let Some(turn) = last_trunk_turn(&session) else {
        return Ok(None);
    };
    let text: String = session
        .events()
        .iter()
        .filter(|event| event.branch.is_none())
        .filter_map(|event| match &event.data {
            SessionEventData::AssistantMessage {
                turn: t, message, ..
            } if *t == turn => Some(message.text()),
            _ => None,
        })
        .collect();
    let text = text.trim();
    Ok((!text.is_empty()).then(|| {
        // 课程修订读的是人话：块语法折成纯文本。
        crate::chat::blocks::to_plain_text(text)
    }))
}

/// 归档当前会话：`session.jsonl` → `session-<毫秒>.jsonl`（同目录，不删）。
///
/// 「重开课程」用它：旧会话留在磁盘，界面从空会话重新开始；图谱 / 规格 /
/// 知识卡 / 术语都不动。
pub fn archive_session(dir: &Path) -> Result<Option<PathBuf>, String> {
    let path = session_path(dir);
    if !path.exists() {
        return Ok(None);
    }
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let archive = dir.join(format!("session-{millis}.jsonl"));
    std::fs::rename(&path, &archive).map_err(|e| {
        format!(
            "归档会话失败（{} → {}）: {e}",
            path.display(),
            archive.display()
        )
    })?;
    Ok(Some(archive))
}

/// 最近一条主干轮的生成是否失败：没写完（无正文 / 非 completed / 没有 turn/end）。
///
/// 失败轮之后不允许再开分支（[`crate::chat::branch::open_branch`] 的门槛）：
/// 只要失败轮后面追加了支线事件，[`resumable_turn`] 就不能摘 `turn/end`，
/// 「重试本节」只能另起一张卡——失败卡不接受分支正是为了让重试始终原地。
pub fn last_trunk_turn_failed(session: &Session) -> bool {
    let Some(turn) = last_trunk_turn(session) else {
        return false;
    };
    let events = session.events();
    let end = events.iter().rev().find_map(|event| match &event.data {
        SessionEventData::TurnEnd { turn: t, reason } if *t == turn && event.branch.is_none() => {
            Some(reason)
        }
        _ => None,
    });
    match end {
        Some(TurnEndReason::Completed) => {
            let text: String = events
                .iter()
                .filter(|event| event.branch.is_none())
                .filter_map(|event| match &event.data {
                    SessionEventData::AssistantMessage {
                        turn: t, message, ..
                    } if *t == turn => Some(message.text()),
                    _ => None,
                })
                .collect();
            text.trim().is_empty()
        }
        // 出错 / 中断 / 阻塞 / 没有 turn/end（进程死了）：都算失败
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cos::llm::{AssistantMessage, ContentBlock};
    use cos::session::{SessionEventData, TurnEndReason};
    use cos::UserMessage;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ariadne-sess-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 一轮失败的会话：turn/start → 一步 → turn/end(error)。
    fn failed_turn(turn: u32) -> Session {
        let session = Session::new("chat-test");
        session.append(SessionEventData::TurnStart { turn });
        session.append(SessionEventData::UserMessage(UserMessage::new("开始本节")));
        session.append(SessionEventData::StepStart { turn, step: 1 });
        session.append(SessionEventData::StepEnd { turn, step: 1 });
        session.append(SessionEventData::TurnEnd {
            turn,
            reason: TurnEndReason::Error {
                message: "llm: 请求失败".to_string(),
            },
        });
        session
    }

    #[test]
    fn failed_trunk_tail_is_resumable() {
        let session = failed_turn(1);
        assert_eq!(resumable_turn(&session), Some(1));
    }

    /// 一轮带正文与收口原因的会话（失败判定的夹具）。
    fn turn_with(text: Option<&str>, end: Option<TurnEndReason>) -> Session {
        let session = Session::new("test");
        session.append(SessionEventData::TurnStart { turn: 1 });
        let blocks = text
            .map(|text| {
                vec![ContentBlock::Text {
                    text: text.to_string(),
                }]
            })
            .unwrap_or_default();
        session.append(SessionEventData::AssistantMessage {
            turn: 1,
            step: 1,
            message: AssistantMessage::new(blocks),
            usage: None,
        });
        if let Some(reason) = end {
            session.append(SessionEventData::TurnEnd { turn: 1, reason });
        }
        session
    }

    #[test]
    fn branch_events_after_the_failed_turn_block_in_place_resume() {
        let session = failed_turn(1);
        let last = session.last_seq();
        session.open_branch("术语", last).unwrap();
        assert_eq!(
            resumable_turn(&session),
            None,
            "失败后开过支线 → 无法原地续跑"
        );
    }

    #[test]
    fn trunk_events_after_the_turn_end_block_resume() {
        let session = failed_turn(1);
        session.append(SessionEventData::UserMessage(UserMessage::new(
            "别的主干动作",
        )));
        assert_eq!(resumable_turn(&session), None);
    }

    #[test]
    fn completed_with_text_is_not_failed() {
        let session = turn_with(Some("正文"), Some(TurnEndReason::Completed));
        assert!(!last_trunk_turn_failed(&session));
    }

    #[test]
    fn completed_without_text_is_failed() {
        let session = turn_with(None, Some(TurnEndReason::Completed));
        assert!(last_trunk_turn_failed(&session));
    }

    #[test]
    fn error_and_missing_turn_end_are_failed() {
        let errored = turn_with(
            Some("半截"),
            Some(TurnEndReason::Error {
                message: "空响应".to_string(),
            }),
        );
        assert!(last_trunk_turn_failed(&errored));

        let crashed = turn_with(None, None);
        assert!(last_trunk_turn_failed(&crashed));
    }

    #[test]
    fn open_turn_without_turn_end_is_resumable() {
        let session = Session::new("chat-test");
        session.append(SessionEventData::TurnStart { turn: 3 });
        session.append(SessionEventData::StepStart { turn: 3, step: 1 });
        assert_eq!(resumable_turn(&session), Some(3));
    }

    #[test]
    fn prepare_resume_drops_only_the_trailing_turn_end() {
        let dir = temp_dir("prepare");
        let session = failed_turn(2);
        let before = session.events().len();

        let resumed = prepare_resume(&session, &dir, "Python").unwrap();
        assert_eq!(resumed, Some(2));

        let saved = load_session(&dir, "Python").unwrap();
        assert_eq!(saved.events().len(), before - 1);
        assert_eq!(saved.last_turn(), 2, "轮号还要能续：turn/start 不能删");
        assert!(
            !saved
                .events()
                .iter()
                .any(|event| matches!(event.data, SessionEventData::TurnEnd { .. })),
            "尾部的 turn/end 应被摘掉（驱动器补完后再写）"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn prepare_resume_leaves_an_open_turn_untouched() {
        let dir = temp_dir("open");
        let session = Session::new("chat-test");
        session.append(SessionEventData::TurnStart { turn: 1 });
        session.append(SessionEventData::StepStart { turn: 1, step: 1 });
        let before = session.events().len();

        let resumed = prepare_resume(&session, &dir, "Python").unwrap();
        assert_eq!(resumed, Some(1));
        assert_eq!(
            load_session(&dir, "Python").unwrap().events().len(),
            before,
            "没收口的一轮没有 turn/end 可摘"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn last_trunk_text_folds_teaching_blocks_to_plain_text() {
        let dir = temp_dir("plain");
        let session = Session::new("chat-test");
        session.append(SessionEventData::TurnStart { turn: 1 });
        session.append(SessionEventData::AssistantMessage {
            turn: 1,
            step: 1,
            message: AssistantMessage::new(vec![ContentBlock::Text {
                text: "正文。\n\n:::callout insight\n一句话点透。\n:::".to_string(),
            }]),
            usage: None,
        });
        session.append(SessionEventData::TurnEnd {
            turn: 1,
            reason: TurnEndReason::Completed,
        });
        save_session(&session, &dir, "Blocks").unwrap();

        let text = last_trunk_text(&dir, "Blocks").unwrap().unwrap();
        assert!(!text.contains(":::"), "{text}");
        assert!(text.contains("一句话点透。"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_log_yields_a_fresh_session() {
        let dir = temp_dir("fresh");
        let session = load_session(&dir, "Python").unwrap();
        assert_eq!(session.id(), "chat-Python");
        assert!(session.events().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn round_trip_keeps_events_and_creation_time() {
        let dir = temp_dir("roundtrip");
        let session = load_session(&dir, "Python").unwrap();
        session.append(SessionEventData::UserMessage(UserMessage::new("问")));
        save_session(&session, &dir, "Python").unwrap();

        let again = load_session(&dir, "Python").unwrap();
        assert_eq!(again.events(), session.events());

        // 再写一次：创建时间保持，事件不变
        let first_header = load_jsonl(session_path(&dir)).unwrap().0;
        again.append(SessionEventData::UserMessage(UserMessage::new("又问")));
        save_session(&again, &dir, "Python").unwrap();
        let second_header = load_jsonl(session_path(&dir)).unwrap().0;
        assert_eq!(second_header.created_at_ms, first_header.created_at_ms);
        assert_eq!(load_session(&dir, "Python").unwrap().events().len(), 2);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_log_reports_instead_of_silently_resetting() {
        let dir = temp_dir("corrupt");
        std::fs::write(session_path(&dir), "这不是 JSONL\n").unwrap();
        // Session 没实现 Debug，不能 unwrap_err()
        let Err(err) = load_session(&dir, "Python") else {
            panic!("损坏日志应当报错");
        };
        assert!(err.contains("会话日志读不动"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
