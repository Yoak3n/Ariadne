//! 设置：模型 / 检索 / 渲染 / 外观 / 路径。
//!
//! 视图只做表单接线，配置读写与校验在 `ariadne-pipeline::run` 的配置模块。

mod actions;
mod state;
mod view;

pub use view::SettingsView;
