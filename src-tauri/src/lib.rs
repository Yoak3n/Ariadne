//! Ariadne 桌面端入口：分层装配。
//!
//! 依赖方向（单向）：
//! ```text
//! commands/  →  app/  shell/  core/  →  config/  crates/*
//! ```
//! - `app/`      组装与生命周期（setup / handle / state / tray / timer）
//! - `shell/`    窗口与桌面集成（window / lightweight）
//! - `core/`     可单测业务（不碰 Tauri 句柄；要路径就收 `&Path`）
//! - `config/`   持久化路径（不依赖 app/shell/core/commands）
//! - `commands/` Tauri IPC 薄适配（只做参数转换与调用）
//!
//! 约定见仓库根 [AGENTS.md](../AGENTS.md)。

pub mod app;
pub mod commands;
pub mod config;
pub mod core;
pub mod shell;

pub use shell::window::manager::Manager as WM;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    app::setup::configure(tauri::Builder::default())
        .invoke_handler(commands::generate_handlers())
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(app::setup::app_event_handle);
}
