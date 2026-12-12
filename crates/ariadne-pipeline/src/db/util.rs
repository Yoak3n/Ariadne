//! id 与时间戳生成（行 id 走 ULID 风格前缀 + 毫秒 + 进程内自增，不引额外依赖）。

use std::time::{SystemTime, UNIX_EPOCH};

/// ISO-8601 UTC 秒级时间戳（schema 约定：所有时间戳为 ISO-8601 UTC 文本）。
pub(super) fn now_iso() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// 生成行 id：`<前缀>_<毫秒:13hex><进程内自增:4hex>`。
pub(super) fn new_id(prefix: &str) -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}_{ms:013x}{seq:04x}")
}

/// 边解释的落库口径：trim、空串转 NULL、超长截断（不拒收）。
pub(super) fn normalize_note(note: Option<&str>) -> Option<String> {
    note.map(str::trim)
        .filter(|note| !note.is_empty())
        .map(|note| note.chars().take(crate::graph::MAX_EDGE_NOTE).collect())
}
