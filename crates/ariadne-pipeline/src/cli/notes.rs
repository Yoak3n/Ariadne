//! CLI 输出小件：note 事件。
//!
//! 生成线的三个文件（`generate` / `generate_stages` / `generate_build`）都要发 note，
//! 放这里避免其中两个反向依赖第三个。

use crate::pipeline::PipelineEvent;

use super::emit;

/// 输出一条 note 事件。
pub(super) fn emit_note(stage: &'static str, message: impl Into<String>) {
    emit(&PipelineEvent::Note {
        stage,
        message: message.into(),
    });
}
