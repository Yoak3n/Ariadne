//! 课程级删除 IPC：只做路径解析、在途守卫与转调。
//!
//! 硬删除是用户显式动作（ADR-0017）；节点 / 卡片的「撤下」仍走
//! [`super::learning_edit`] 的 retire。生成任务在跑时拒绝——管线正持有
//! 同一个库，且会继续写会话文件。

use crate::commands::research;
use crate::config::paths;
use crate::core::learning_delete;

/// 删除一门课程（库行 + 应用私有文件；不可恢复）。
#[tauri::command]
pub fn learning_delete_course(domain_id: String) -> Result<(), String> {
    if research::is_running() {
        return Err("生成任务正在跑，先停止再删课程".to_string());
    }
    learning_delete::delete_course(&paths::state_db_path(), &domain_id)
}
