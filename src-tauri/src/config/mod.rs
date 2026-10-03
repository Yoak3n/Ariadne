//! 持久化路径与配置。
//!
//! 分层约束：本模块**不得**依赖 `app/` `shell/` `core/` `commands/`；
//! 需要路径的地方优先收 `&Path`，便于测试（参考 [`paths::state_db_path_at`]）。

pub mod llm;
pub mod paths;
pub mod settings;
