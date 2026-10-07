//! 真实 LLM 接入：火山方舟 Agent Plan（OpenAI 兼容），模型缺省 `deepseek-v4.1-flash`。
//!
//! API key **不走环境变量**（用户定调）：只从 CLI 参数 `--llm-api-key` 或本地配置文件
//! `ariadne.local.toml`（gitignore，不进 shell 历史 / 进程环境）解析。

use cos::llm::{InputContent, OpenAiAdapter, OpenAiConfig};
use serde::Deserialize;

/// 火山方舟 Agent Plan 缺省端点（用户指定）。
pub const DEFAULT_BASE_URL: &str = "https://ark.cn-beijing.volces.com/api/plan/v3";

/// 缺省模型（用户指定）。
pub const DEFAULT_MODEL: &str = "deepseek-v4.1-flash";

/// 缺省本地配置文件（gitignore）。
pub const DEFAULT_CONFIG_FILE: &str = "ariadne.local.toml";

/// 本地配置文件内容（三项均可省略）。
#[derive(Debug, Default, Deserialize)]
pub struct FileConfig {
    /// API key。
    pub api_key: Option<String>,
    /// OpenAI 兼容端点。
    pub base_url: Option<String>,
    /// 模型 id。
    pub model: Option<String>,
}

/// LLM 设置（CLI 参数 > 配置文件 > 缺省值；key 无缺省，缺了就报错）。
pub struct LlmSettings {
    /// OpenAI 兼容端点（adapter 拼 `/chat/completions`）。
    pub base_url: String,
    /// 模型 id。
    pub model: String,
    /// API key（不落日志）。
    pub api_key: String,
}

impl std::fmt::Debug for LlmSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LlmSettings")
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("api_key", &"<redacted>")
            .finish()
    }
}

impl LlmSettings {
    /// 解析：参数优先于 `ariadne.local.toml`；base_url/model 有缺省，api_key 没有。
    pub fn resolve(
        config_path: Option<String>,
        api_key: Option<String>,
        base_url: Option<String>,
        model: Option<String>,
    ) -> Result<Self, String> {
        let path = config_path.unwrap_or_else(|| DEFAULT_CONFIG_FILE.to_string());
        let file: FileConfig = if std::path::Path::new(&path).exists() {
            let text = std::fs::read_to_string(&path)
                .map_err(|e| format!("读取配置文件 {path} 失败: {e}"))?;
            toml::from_str(&text).map_err(|e| format!("解析配置文件 {path} 失败: {e}"))?
        } else {
            FileConfig::default()
        };

        let api_key = api_key
            .filter(|s| !s.is_empty())
            .or(file.api_key)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                format!("缺少 API key：请用 --llm-api-key 或在配置文件 {path} 写入 api_key")
            })?;
        Ok(Self {
            base_url: base_url
                .filter(|s| !s.is_empty())
                .or(file.base_url)
                .unwrap_or_else(|| DEFAULT_BASE_URL.to_string()),
            model: model
                .filter(|s| !s.is_empty())
                .or(file.model)
                .unwrap_or_else(|| DEFAULT_MODEL.to_string()),
            api_key,
        })
    }

    /// 构建 OpenAI 兼容适配器（火山方舟 Agent Plan）。
    pub fn build_adapter(&self) -> OpenAiAdapter {
        OpenAiAdapter::new(OpenAiConfig {
            base_url: self.base_url.clone(),
            api_key: self.api_key.clone(),
            model: self.model.clone(),
            streaming: false,
            max_tokens: Some(16384),
            input_content: vec![InputContent::Text],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_temp_config(name: &str, body: &str) -> String {
        let path =
            std::env::temp_dir().join(format!("ariadne-test-{}-{name}.toml", std::process::id()));
        std::fs::write(&path, body).unwrap();
        path.to_string_lossy().to_string()
    }

    #[test]
    fn resolves_key_from_config_file() {
        let path = write_temp_config(
            "resolves",
            "api_key = \"sk-test-123\"\nmodel = \"m-test\"\n",
        );
        let settings = LlmSettings::resolve(Some(path), None, None, None).unwrap();
        assert_eq!(settings.api_key, "sk-test-123");
        assert_eq!(settings.model, "m-test");
        assert_eq!(settings.base_url, DEFAULT_BASE_URL);
    }

    #[test]
    fn flag_overrides_file() {
        let path = write_temp_config("override", "api_key = \"sk-file\"\n");
        let settings = LlmSettings::resolve(
            Some(path),
            Some("sk-flag".into()),
            Some("http://override".into()),
            None,
        )
        .unwrap();
        assert_eq!(settings.api_key, "sk-flag");
        assert_eq!(settings.base_url, "http://override");
    }

    #[test]
    fn missing_key_is_error() {
        let path = write_temp_config("missing", "model = \"m\"\n");
        let err = LlmSettings::resolve(Some(path), None, None, None).unwrap_err();
        assert!(err.contains("缺少 API key"));
    }
}
