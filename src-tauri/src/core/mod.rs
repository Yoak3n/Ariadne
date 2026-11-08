//! 可单测业务层：不碰 Tauri 句柄、不摸全局单例；需要路径就收 `&Path`。
//!
//! - [`learning_state`] 读侧：领域 / 快照 / 回收站
//! - [`learning_edit`]  写侧：路径记录 / 节点轻编辑 / 卡片处置
//! - [`learning_delete`] 课程级硬删除（库行 + 应用私有文件，ADR-0017）
//! - [`learning_chat`]  线②：主干对话一轮
//! - [`learning_branch`] 线②：支线（会话树）操作
//! - [`learning_check`] 线③：费曼检查一轮

pub mod learning_branch;
pub mod learning_chat;
pub mod learning_check;
pub mod learning_delete;
pub mod learning_edit;
pub mod learning_section;
pub mod learning_state;
