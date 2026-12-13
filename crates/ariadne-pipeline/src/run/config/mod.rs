//! 本地配置文件（`ariadne.local.toml`）的读取状态与写回。
//!
//! 设置页与 CLI 共用同一份文件：顶层 LLM 三项 + 可选 `[search]` / `[browser]` 表。
//! 读侧给界面「不含 key」的状态；写侧用 `toml_edit` 保留注释与其他表。
//!
//! 路径规则：第一个存在的候选（`./` → `../` → 应用数据目录）；都不存在时，
//! 设置页写到应用数据目录。这样从仓库根启动时改的就是仓库里那份配置，保存后
//! 生成 / 对话能立刻读到，不会出现「改了另一份、运行仍用旧的」。
//!
//! 本模块只做声明与 re-export（AGENTS.md「`mod.rs` 不写业务」）。

mod browser;
mod doc;
mod llm;
mod paths;
mod search;
mod status;

#[cfg(test)]
mod tests;

pub use browser::save_browser_settings;
pub use llm::save_llm_settings;
pub use paths::{active_config_path, config_candidates};
pub use search::save_search_settings;
pub use status::{
    settings_status, settings_status_at, BrowserSummary, LlmStatus, SearchSummary, SettingsStatus,
};
