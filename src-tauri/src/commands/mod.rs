//! Tauri IPC 薄适配：只做参数转换与调用下层，不写业务分支。
//!
//! - [`system`]   脚手架自带的诊断命令（greet / log_example）
//! - [`learning`] 学习状态库读侧（领域列表 / 快照）
//!
//! 命令注册表放这里：`#[tauri::command]` 在**定义模块**里生成 `__cmd__*` 辅助宏，
//! `generate_handler!` 需要在同一作用域看到它们——由本模块统一引入，
//! 上层（`app/setup`）因此不必知道任何命令名。

pub mod learning;
pub mod system;

use tauri::generate_handler;

use learning::*;
use system::*;

/// 注册全部 IPC 命令（新增命令在此登记）。
pub fn generate_handlers() -> impl Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync + 'static
{
    generate_handler![
        greet,
        log_example,
        learning_db_path,
        learning_domains,
        learning_snapshot,
        learning_add_path_entry,
        learning_resolve_path_entry
    ]
}
