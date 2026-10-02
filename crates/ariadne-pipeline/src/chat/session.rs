//! 主干会话的落盘：**每领域一个** `session.jsonl`，每轮「读出 → 续跑 → 写回」。
//!
//! 原先是每轮一个文件（`turn-NNNN.jsonl`），但支线要有多轮上下文，
//! 会话就必须跨轮活着——所以改成一份会话、整体重写。
//! 事实源仍是追加流：既有事件逐字节不变，只有尾部增长。

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use cos::session::{SESSION_FORMAT_VERSION, Session, SessionHeader, load_jsonl, save_jsonl};

/// 会话文件名。
pub const SESSION_FILE: &str = "session.jsonl";

/// 会话 id（`CreateAgentOptions.session_id` 与 JSONL header 共用同一个）。
pub fn session_id(domain: &str) -> String {
    format!("chat-{domain}")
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
    let (_, events) =
        load_jsonl(&path).map_err(|e| format!("会话日志读不动（{}）: {e}", path.display()))?;
    Ok(Session::from_events(session_id(domain), events))
}

/// 写回会话（保留原 header 的创建时间——重写不该改历史）。
pub fn save_session(session: &Session, dir: &Path, domain: &str) -> Result<(), String> {
    let path = session_path(dir);
    let created_at_ms = load_jsonl(&path)
        .map(|(header, _)| header.created_at_ms)
        .unwrap_or_else(|_| now_ms());
    let header = SessionHeader {
        version: SESSION_FORMAT_VERSION,
        id: session_id(domain),
        created_at_ms,
        cwd: None,
    };
    save_jsonl(session, &header, &path).map_err(|e| format!("会话落盘失败: {e}"))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cos::session::SessionEventData;
    use cos::UserMessage;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ariadne-sess-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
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
