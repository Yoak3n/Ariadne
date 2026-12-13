//! 线③ 功能纵切：起跑检查动作 + 检查历史读侧。

mod actions;
mod view;

pub use view::CheckView;

/// 一次检查结束：判定已落库（生命周期 / 待补 / 行为信号可能变了）。
#[derive(Debug, Clone, Copy)]
pub struct CheckFinished;

impl gpui::EventEmitter<CheckFinished> for CheckView {}
