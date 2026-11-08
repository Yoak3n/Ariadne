//! 模型设置：读写 `ariadne.local.toml`，给设置页一个**不含 key** 的状态。
//!
//! 配置格式与管线侧的 [`FileConfig`] 一致：顶层 `api_key` / `base_url` / `model`，
//! 另有可选的 `[search]` 表（本模块只读、不改它）。
//!
//! 写回用 `toml_edit` 而不是 `toml::Value`：保留用户文件里的注释与 `[search]` 表。
//! 路径规则与读取完全一致（[`llm::config_candidates`] 的第一个存在项；
//! 都不存在时写应用数据目录），所以设置页保存后，生成/对话能立刻读到。

use std::path::{Path, PathBuf};

use ariadne_pipeline::run::{
    load_search, FileConfig, DEFAULT_BASE_URL, DEFAULT_CONFIG_FILE, DEFAULT_MODEL,
};

use super::{llm, paths};

/// 设置页需要的只读状态。**不包含 API key 本身**。
#[derive(Debug, Clone, serde::Serialize)]
pub struct SettingsStatus {
    /// 是否已经有可用的 API key。
    pub configured: bool,
    /// 有效端点（缺省值已填入）。
    pub base_url: String,
    /// 有效模型（缺省值已填入）。
    pub model: String,
    /// 实际查找 / 写入的配置文件路径。
    pub config_path: String,
    /// 是否配置了联网检索（`[search]` 表有效）。
    pub search_configured: bool,
}

/// 当前生效的配置文件路径：第一个存在的候选；都不存在就用应用数据目录。
pub fn active_config_path() -> PathBuf {
    llm::config_candidates()
        .into_iter()
        .find(|p| p.exists())
        .unwrap_or_else(|| paths::app_data_dir().join(DEFAULT_CONFIG_FILE))
}

/// 读当前生效配置的状态。
pub fn status() -> Result<SettingsStatus, String> {
    status_at(&active_config_path())
}

/// 读指定路径的状态（测试用；不碰 Tauri）。
pub fn status_at(path: &Path) -> Result<SettingsStatus, String> {
    let file = read(path)?;
    let configured = file
        .api_key
        .as_deref()
        .is_some_and(|key| !key.trim().is_empty());
    let path_text = path.to_string_lossy();
    let search_configured = load_search(Some(path_text.as_ref()))
        .map(|search| search.is_some())
        .unwrap_or(false);
    Ok(SettingsStatus {
        configured,
        base_url: non_empty(file.base_url).unwrap_or_else(|| DEFAULT_BASE_URL.to_string()),
        model: non_empty(file.model).unwrap_or_else(|| DEFAULT_MODEL.to_string()),
        config_path: path.display().to_string(),
        search_configured,
    })
}

/// 保存 LLM 三项；空 `api_key` 表示「保持现有 key」（设置页不展示旧 key）。
pub fn save(api_key: &str, base_url: &str, model: &str) -> Result<SettingsStatus, String> {
    save_at(&active_config_path(), api_key, base_url, model)
}

/// 保存到指定路径（测试用；不碰 Tauri）。
pub fn save_at(
    path: &Path,
    api_key: &str,
    base_url: &str,
    model: &str,
) -> Result<SettingsStatus, String> {
    let key = api_key.trim();

    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("创建配置目录 {} 失败: {e}", parent.display()))?;
        }
    }

    let text = if path.exists() {
        std::fs::read_to_string(path)
            .map_err(|e| format!("读取配置文件 {} 失败: {e}", path.display()))?
    } else {
        String::new()
    };
    let mut doc = match text.parse::<toml_edit::Document>() {
        Ok(doc) => doc,
        Err(error) => {
            // 文件坏了：填了 key 就备份后重写；没填就报错（没有 key 可保留）
            if key.is_empty() {
                return Err(format!(
                    "配置文件 {} 无法解析（{error}）；请填写 API Key 后再保存",
                    path.display()
                ));
            }
            let backup = path.with_extension("toml.bak");
            let _ = std::fs::rename(path, &backup);
            toml_edit::Document::new()
        }
    };

    let has_existing = doc
        .get("api_key")
        .and_then(|item| item.as_str())
        .is_some_and(|value| !value.trim().is_empty());
    if key.is_empty() && !has_existing {
        return Err("API Key 不能为空".to_string());
    }

    // 空值 = 用缺省；显式删掉旧字段，避免「改了又清不掉」。
    if !key.is_empty() {
        doc["api_key"] = toml_edit::value(key);
    }
    if base_url.trim().is_empty() {
        doc.remove("base_url");
    } else {
        doc["base_url"] = toml_edit::value(base_url.trim());
    }
    if model.trim().is_empty() {
        doc.remove("model");
    } else {
        doc["model"] = toml_edit::value(model.trim());
    }

    std::fs::write(path, doc.to_string())
        .map_err(|e| format!("写入配置文件 {} 失败: {e}", path.display()))?;
    restrict_permissions(path);
    status_at(path)
}

/// 读配置文件；不存在 = 全空（不是错误）。
fn read(path: &Path) -> Result<FileConfig, String> {
    if !path.exists() {
        return Ok(FileConfig::default());
    }
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("读取配置文件 {} 失败: {e}", path.display()))?;
    toml::from_str(&text).map_err(|e| format!("解析配置文件 {} 失败: {e}", path.display()))
}

fn non_empty(value: Option<String>) -> Option<String> {
    value.filter(|s| !s.trim().is_empty())
}

/// key 只给当前用户读写（Windows 的 ACL 语义不同，跳过）。
fn restrict_permissions(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = path;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "ariadne-settings-{}-{name}.toml",
            std::process::id()
        ))
    }

    #[test]
    fn missing_file_is_not_configured() {
        let path = temp_path("missing");
        let _ = std::fs::remove_file(&path);
        let status = status_at(&path).unwrap();
        assert!(!status.configured);
        assert_eq!(status.base_url, DEFAULT_BASE_URL);
        assert_eq!(status.model, DEFAULT_MODEL);
        assert!(!status.search_configured);
    }

    #[test]
    fn save_creates_file_from_scratch() {
        let path = temp_path("create");
        let _ = std::fs::remove_file(&path);
        let status = save_at(&path, "sk-new", "", "").unwrap();
        assert!(status.configured);
        assert_eq!(status.base_url, DEFAULT_BASE_URL);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("sk-new"), "{text}");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn save_writes_key_and_preserves_search_table() {
        let path = temp_path("save");
        std::fs::write(
            &path,
            "# 用户注释\n[search]\nbackend = \"tavily\"\napi_key = \"tvly-test\"\n",
        )
        .unwrap();
        let status = save_at(&path, "sk-test", "https://example.test/v1", "m-test").unwrap();
        assert!(status.configured);
        assert_eq!(status.base_url, "https://example.test/v1");
        assert_eq!(status.model, "m-test");
        assert!(status.search_configured);

        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("用户注释"), "注释应保留：{text}");
        assert!(text.contains("[search]"), "检索表应保留：{text}");
        assert!(text.contains("sk-test"));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn blank_key_keeps_existing_key() {
        let path = temp_path("keep");
        std::fs::write(&path, "api_key = \"sk-old\"\nmodel = \"m-old\"\n").unwrap();
        let status = save_at(&path, "", "", "").unwrap();
        assert!(status.configured);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("sk-old"));
        assert!(!text.contains("m-old"), "空 model 应回落到缺省");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn blank_key_without_existing_key_is_error() {
        let path = temp_path("no-key");
        let _ = std::fs::remove_file(&path);
        let err = save_at(&path, "", "", "").unwrap_err();
        assert!(err.contains("API Key 不能为空"));
    }

    #[test]
    fn save_repairs_invalid_file_after_backup() {
        let path = temp_path("repair");
        std::fs::write(&path, "api_key = [unterminated").unwrap();
        let status = save_at(&path, "sk-new", "", "").unwrap();
        assert!(status.configured);
        let backup = path.with_extension("toml.bak");
        assert!(backup.exists(), "原文件应先备份");
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&backup);
    }

    #[test]
    fn invalid_toml_is_reported() {
        let path = temp_path("invalid");
        std::fs::write(&path, "api_key = [unterminated").unwrap();
        let err = status_at(&path).unwrap_err();
        assert!(err.contains("解析配置文件"), "{err}");
        let _ = std::fs::remove_file(&path);
    }
}
