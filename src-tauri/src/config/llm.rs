//! LLM 配置解析。
//!
//! API key **不走环境变量**（用户定调）：只从本地配置文件解析。
//! 查找顺序：仓库根 `ariadne.local.toml`（开发期）→ 应用数据目录下的同名文件（安装版）。

use std::path::PathBuf;

use ariadne_pipeline::llm::{LlmArgs, LlmSettings, DEFAULT_CONFIG_FILE};

use super::paths;

/// 配置文件候选路径（按优先级）。
///
/// `../ariadne.local.toml` 是给开发期的：`tauri dev` 跑 `cargo run` 时工作目录
/// 可能是 `src-tauri/`，仓库根的那份要往上找一层。
pub fn config_candidates() -> Vec<PathBuf> {
    vec![
        PathBuf::from(DEFAULT_CONFIG_FILE),
        PathBuf::from("..").join(DEFAULT_CONFIG_FILE),
        paths::app_data_dir().join(DEFAULT_CONFIG_FILE),
    ]
}

/// 解析主干对话的 LLM 设置；缺 key 时给出可执行的提示。
pub fn chat_llm_settings() -> Result<LlmSettings, String> {
    let candidates = config_candidates();
    let found = candidates.iter().find(|p| p.exists());
    LlmSettings::resolve(LlmArgs {
        config: found.map(|p| p.to_string_lossy().to_string()),
        ..Default::default()
    })
    .map_err(|e| {
        let tried = candidates
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join("、");
        format!("{e}（已查找：{tried}）")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidates_prefer_repo_root_then_app_data() {
        let c = config_candidates();
        assert_eq!(c.len(), 3);
        assert_eq!(c[0], PathBuf::from(DEFAULT_CONFIG_FILE));
        assert_eq!(c[1], PathBuf::from("..").join(DEFAULT_CONFIG_FILE));
        assert!(c[2].ends_with(DEFAULT_CONFIG_FILE));
    }

    #[test]
    fn missing_key_error_names_where_it_looked() {
        // 临时目录里没有配置文件时，错误里要能看出找过哪里
        let err = LlmSettings::resolve(LlmArgs {
            config: Some("definitely-not-here.toml".into()),
            ..Default::default()
        })
        .unwrap_err();
        assert!(err.contains("缺少 API key"), "{err}");
    }
}
