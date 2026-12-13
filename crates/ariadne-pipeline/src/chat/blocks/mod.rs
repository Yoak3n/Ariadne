//! 教学块协议（teaching blocks）：`:::callout` / `:::quiz` / `:::chart`。
//!
//! 正文仍是 Markdown；块是**渲染时的投影**，事实源仍是助手原始文本。
//! 解析在领域层（纯函数），渲染在 `ariadne-gpui`；本模块不碰 gpui / IO / 数据库。

mod parse;
mod plain;
mod scan;
mod types;
mod validate;
mod validate_chart;
mod validate_quiz;

pub use parse::{parse, parse_final};
pub use plain::to_plain_text;
pub use types::{
    quiz_fingerprint, Block, BlockWarning, CalloutTone, ChartKind, ChartSpec, ParsedReply,
    QuizMode, QuizSpec, SourceSpan,
};

#[cfg(test)]
mod tests;
