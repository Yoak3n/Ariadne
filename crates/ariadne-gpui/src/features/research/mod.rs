//! 线① 功能纵切：交互工作台（框架画布 + 澄清对话 + 生成/补齐进度）。
//!
//! 视图只做适配与呈现；编排入口全在 `ariadne-pipeline`。跨功能刷新走 `AppShell` 事件。

mod actions;
mod draft;
mod state;
mod view;

pub(crate) use view::{GraphChanged, ResearchFinished, ResearchView};
