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

pub use card_meta::snippet;
pub use view::ConversationView;

/// 一轮学习结束（开始 / 下一节 / 重试 / 支线）：生命周期、当前位置、卡片与术语可能变了。
///
/// 会话视图只管自己的树；地图 / 资料 / 检查是另一份快照，由壳收到本事件后重读。
#[derive(Debug, Clone, Copy)]
pub struct LearningChanged;
