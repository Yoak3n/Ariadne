//! 线② 会话功能纵切：布局纯逻辑 + 画布/输入渲染 + 动作执行 + 视图编排。

mod actions;
mod canvas;
mod detail;
mod layout;
mod view;

pub(crate) use canvas::snippet;
pub(crate) use detail::{TurnDetail, TurnSelected};
pub(crate) use view::ConversationView;
