//! CLI 输出与读文件的小工具：多个子命令共用，不属于任何单条流程。

use crate::pipeline::PipelineEvent;

/// 输出一条管线事件（stdout JSON Lines）。
pub(crate) fn emit(event: &PipelineEvent) {
    println!("{}", event.to_line());
}

/// 截断摘要（信号明细用）。
pub(crate) fn brief(text: &str, limit: usize) -> String {
    let t = text.trim();
    if t.chars().count() <= limit {
        t.to_string()
    } else {
        let head: String = t.chars().take(limit).collect();
        format!("{head}…")
    }
}

/// 会话事件流当前行数（行为信号的 `event_seq` 指针；读不到则 None）。
pub(crate) fn session_seq(path: &str) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|s| s.lines().count().to_string())
}
