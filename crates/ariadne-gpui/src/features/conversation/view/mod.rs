//! 线② 会话视图：状态与生命周期（`state`）/ 一轮的收发（`turn`）/ 动作（`actions`）/
//! 输入区（`composer`）/ 其他交互件（`controls`）/ 右栏实时面（`live_pane`）/ 这一帧的界面（`render`）。
//!
//! 画布渲染在 `canvas.rs`，布局纯函数在 `layout.rs`。

mod actions;
mod composer;
mod controls;
mod dispatch;
mod live_pane;
mod render;
mod state;
mod state_ops;
mod turn;

pub use state::ConversationView;

impl gpui::EventEmitter<super::LearningChanged> for ConversationView {}
