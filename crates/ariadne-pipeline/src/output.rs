//! 管线事件的 stdout 出口与几个共用小件。
//!
//! 这些原本在 `cli/util.rs` 与 `cli/notes.rs` 里，只有 CLI 子命令用。
//! 线① 的编排（[`crate::research`]）从 `cli/` 搬到领域层后两边都要用，
//! 所以上移到 crate 根——**领域编排不该反向依赖 CLI**。
//!
//! `cli/mod.rs` 仍把 `emit` / `brief` re-export 给子命令，调用处不必改路径。

use crate::pipeline::PipelineEvent;

/// 输出一条管线事件（stdout JSON Lines）。
pub(crate) fn emit(event: &PipelineEvent) {
    println!("{}", event.to_line());
}

/// 输出一条 note 事件。
pub(crate) fn emit_note(stage: &'static str, message: impl Into<String>) {
    emit(&PipelineEvent::Note {
        stage,
        message: message.into(),
    });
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
