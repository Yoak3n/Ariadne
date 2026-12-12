//! 提问卡：契约 + 宿主通道 + `ask_user` 工具。
//!
//! 一张卡是一次**表单**：多题、一次提交、按题回填。

mod contract;
mod parse;
mod render;
mod sink;
mod tool;

pub use contract::{
    validate_answer, validate_form, validate_question, AskAnswer, AskForm, AskItemAnswer,
    AskQuestion, AskQuestionKind, MAX_ANSWER_TEXT_CHARS, MAX_ASK_OPTIONS, MAX_ASK_QUESTIONS,
    MAX_OPTION_CHARS, MAX_QUESTION_CHARS,
};
pub use sink::AskSink;
pub use tool::{AskUserTool, DEFAULT_ASK_TIMEOUT};
