//! Tauri IPC 薄适配：只做参数转换与调用下层，不写业务分支。
//!
//! - [`system`]         脚手架自带的诊断命令（greet / log_example）
//! - [`learning`]       学习状态读侧（领域 / 快照 / 回收站）
//! - [`learning_edit`]  学习状态写侧（路径记录 / 节点轻编辑 / 卡片处置）
//! - [`learning_delete`] 课程级删除（库行 + 应用私有文件；不可恢复）
//! - [`learning_chat`]  线②主干对话与术语追问（长耗时）
//! - [`learning_approval`] 线②危险命令审批（弹窗回决议）
//! - [`learning_branch`] 线②支线（会话树）
//! - [`learning_section`] 线②主线学习（开始某节 / 下一节 / 重试本节；长耗时）
//! - [`learning_check`] 线③费曼检查（长耗时）
//! - [`agent`]          能力层画像目录（只读）
//! - [`research`]       线① 研究管线（长耗时；阶段进展投影为 `research://event`）
//! - [`chat_stream`]    线② 正文增量出口（旁路事件 `chat://delta`；无命令）
//!
//! 命令注册表放这里：`#[tauri::command]` 在**定义模块**里生成 `__cmd__*` 辅助宏，
//! `generate_handler!` 需要在同一作用域看到它们——由本模块统一引入，
//! 上层（`app/setup`）因此不必知道任何命令名。

pub mod chat_stream;
pub mod learning;
pub mod learning_approval;
pub mod learning_branch;
pub mod learning_chat;
pub mod learning_check;
pub mod learning_delete;
pub mod learning_edit;
pub mod learning_section;
pub mod research;
pub mod settings;
pub mod system;

use tauri::generate_handler;

use learning::*;
use learning_approval::*;
use learning_branch::*;
use learning_chat::*;
use learning_check::*;
use learning_delete::*;
use learning_edit::*;
use learning_section::*;
use research::*;
use settings::*;
use system::*;

/// 注册全部 IPC 命令（新增命令在此登记）。
pub fn generate_handlers() -> impl Fn(tauri::ipc::Invoke<tauri::Wry>) -> bool + Send + Sync + 'static
{
    generate_handler![
        greet,
        log_example,
        learning_domains,
        learning_snapshot,
        learning_trash,
        learning_add_path_entry,
        learning_resolve_path_entry,
        learning_rename_node,
        learning_reparent_node,
        learning_move_node,
        learning_move_sibling_before,
        learning_set_node_lifecycle,
        learning_retire_node,
        learning_restore_node,
        learning_update_card_one_line,
        learning_set_card_doubt,
        learning_retire_card,
        learning_restore_card,
        learning_delete_course,
        learning_chat,
        learning_ask_term,
        learning_approve,
        learning_check,
        learning_session_turns,
        learning_branch_open,
        learning_branch_close,
        learning_section_start,
        learning_section_next,
        learning_section_retry,
        research_generate,
        research_cancel,
        course_revision_plan,
        course_revision_apply,
        course_restart,
        settings_status,
        settings_save,
        settings_test
    ]
}
