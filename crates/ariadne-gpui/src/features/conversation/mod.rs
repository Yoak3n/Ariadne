//! 线② 会话功能纵切：布局纯逻辑 + 画布/输入渲染 + 动作执行 + 视图编排。

mod actions;
mod blocks;
mod canvas;
mod card_meta;
mod detail;
mod detail_process;
mod detail_selection;
mod detail_style;
mod layout;
mod live;
mod live_activity;
mod pending_spot;
mod queue;
mod references;
mod view;

pub(crate) use card_meta::snippet;
pub(crate) use view::ConversationView;
