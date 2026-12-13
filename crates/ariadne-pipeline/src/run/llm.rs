//! 真实 LLM 接入：OpenAI 兼容端点（opencode go / 火山方舟等，端点由配置决定），
//! 模型缺省 `deepseek-v4.1-flash`。
//!
//! API key **不走环境变量**（用户定调）：只从 CLI 参数 `--llm-api-key` 或本地配置文件
//! `ariadne.local.toml`（gitignore，不进 shell 历史 / 进程环境）解析。

use std::sync::Arc;

use cos::llm::{InputContent, LlmAdapter, OpenAiAdapter, OpenAiConfig, RetryAdapter, RetryPolicy};
use serde::Deserialize;

use super::activity::ActivitySink;
use super::stream::{DeltaSink, TeeAdapter};

/// OpenAI 兼容端点缺省值（opencode go 网关；用户当前订阅）。
pub const DEFAULT_BASE_URL: &str = "https://opencode.ai/zen/go/v1";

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

/// LLM 的**原始输入**（CLI 参数 / 宿主传入；与 [`LlmSettings`] 是一件事的两半：
/// 这里是「给了什么」，解析后的有效设置在那里）。
///
/// 归这里而不是各线的参数结构里：`eval` 与线① 都要它，谁先要它就跟谁走会漂。
#[derive(Debug, Default, Clone)]
pub struct LlmArgs {
    /// 本地配置文件路径（缺省 `./ariadne.local.toml`）。
    pub config: Option<String>,
    /// API key。
    pub api_key: Option<String>,
    /// 端点。
    pub base_url: Option<String>,
    /// 模型。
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
    pub fn resolve(args: LlmArgs) -> Result<Self, String> {
        let LlmArgs {
            config,
            api_key,
            base_url,
            model,
        } = args;
        let path = config.unwrap_or_else(|| DEFAULT_CONFIG_FILE.to_string());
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

    /// 构建 OpenAI 兼容适配器。
    ///
    /// `session_id` 走 `x-opencode-session`（opencode go 网关的会话路由要求，
    /// 每次对话一个稳定 id；发往不认识它的端点无害）。UA 自报家门——网关
    /// 拦截匿名客户端 UA（Cloudflare 1010）。
    ///
    /// **`streaming: true`**：SSE 让正文逐段到达——桌面端据此逐字上屏（见
    /// [`Self::build_streaming_adapter`]），驱动器也照旧逐条入会话账（相邻文本块
    /// 由它合并，结果与非流式一致）。适配器自带「首片未出且错误可重试」时退回
    /// 非流式的兜底，所以开流不是单点。
    pub fn build_adapter(&self, session_id: &str) -> OpenAiAdapter {
        OpenAiAdapter::new(OpenAiConfig {
            base_url: self.base_url.clone(),
            api_key: self.api_key.clone(),
            model: self.model.clone(),
            streaming: true,
            // 输出预算：build 阶段一次要吐完整图谱 JSON（首跑 19K 字符被 16K tokens
            // 截断、JSON 围栏未闭合而整块拒收）；推理 token 也占预算，给足。
            max_tokens: Some(65536),
            input_content: vec![InputContent::Text],
            extra_headers: vec![
                ("User-Agent".to_string(), "ariadne-agent/0.1".to_string()),
                ("x-opencode-session".to_string(), session_id.to_string()),
            ],
        })
    }

    /// 构建适配器；给了出口就顺手把正文 / 推理增量转出去（见 [`super::stream`]）。
    ///
    /// 三条线共用这一处口子：CLI 与线① 传 `None`（行为与从前一致），
    /// 桌面端线② 传 sink，把正文与过程增量转出去实时上屏（见 `super::stream` / `super::activity`）。
    pub fn build_streaming_adapter(
        &self,
        session_id: &str,
        sink: Option<DeltaSink>,
        activity: Option<ActivitySink>,
    ) -> Arc<dyn LlmAdapter> {
        let inner = self.build_resilient_adapter(session_id);
        if sink.is_none() && activity.is_none() {
            return inner;
        }
        Arc::new(TeeAdapter::new(inner, sink, activity))
    }

    /// 带**指数退避**的适配器：首片未出且错误可重试时退避重发。
    ///
    /// 机制在 cos-llm 的 `RetryAdapter`（请求层；三线共用），这里只决定默认策略。
    ///
    /// 三条线都走这个入口；`build_adapter` 只留给「测试连接」这类要快速失败的场景。
    pub fn build_resilient_adapter(&self, session_id: &str) -> Arc<dyn LlmAdapter> {
        Arc::new(RetryAdapter::new(
            Arc::new(self.build_adapter(session_id)),
            RetryPolicy::default(),
        ))
    }
}

/// 最小连接测试：发一句「只回复 OK」，收到第一个分片即成功。
///
/// 设置页用；不落会话、不写库。第一个分片就是错误时原样返回（鉴权 / 端点 / 模型
/// 都会在这一步暴露），比等到生成阶段才失败便宜得多。
pub async fn test_connection(settings: &LlmSettings) -> Result<(), String> {
    use cos::llm::{LlmAdapter, LlmRequest, Message, UserMessage};
    use futures::StreamExt;

    let adapter = settings.build_adapter("ariadne-settings-test");
    let request = LlmRequest {
        system: None,
        messages: vec![Message::User(UserMessage::new("只回复 OK"))],
        tools: Vec::new(),
    };
    let mut stream = adapter.stream(&request);
    match stream.next().await {
        Some(Ok(_)) => Ok(()),
        Some(Err(error)) => Err(format!("连接失败：{error}")),
        None => Err("连接失败：没有收到响应".to_string()),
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
        let settings = LlmSettings::resolve(LlmArgs {
            config: Some(path),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(settings.api_key, "sk-test-123");
        assert_eq!(settings.model, "m-test");
        assert_eq!(settings.base_url, DEFAULT_BASE_URL);
    }

    #[test]
    fn flag_overrides_file() {
        let path = write_temp_config("override", "api_key = \"sk-file\"\n");
        let settings = LlmSettings::resolve(LlmArgs {
            config: Some(path),
            api_key: Some("sk-flag".into()),
            base_url: Some("http://override".into()),
            ..Default::default()
        })
        .unwrap();
        assert_eq!(settings.api_key, "sk-flag");
        assert_eq!(settings.base_url, "http://override");
    }

    #[test]
    fn missing_key_is_error() {
        let path = write_temp_config("missing", "model = \"m\"\n");
        let err = LlmSettings::resolve(LlmArgs {
            config: Some(path),
            ..Default::default()
        })
        .unwrap_err();
        assert!(err.contains("缺少 API key"));
    }

    /// 联网回归（`--ignored` 手动跑）：用**真实本地配置**走一遍 adapter 全链路——
    /// 网关可达、key 有效、`x-opencode-session` / UA 被网关接受。
    #[tokio::test]
    #[ignore = "需要联网 + ariadne.local.toml 里的真实 key"]
    async fn live_gateway_chat() {
        use cos::llm::LlmAdapter;
        // cargo test 的工作目录是 crate 根，配置文件在工作区根
        let config = concat!(env!("CARGO_MANIFEST_DIR"), "/../../ariadne.local.toml");
        let settings = LlmSettings::resolve(LlmArgs {
            config: Some(config.to_string()),
            ..Default::default()
        })
        .expect("本地配置应可解析");
        let adapter = settings.build_adapter("ariadne-live-regression");
        let request = cos::llm::LlmRequest {
            system: None,
            messages: vec![cos::llm::Message::User(cos::llm::UserMessage::new(
                "只回复两个字母：OK",
            ))],
            tools: Vec::new(),
        };
        use futures::StreamExt;
        let mut stream = adapter.stream(&request);
        let mut saw_finish = false;
        while let Some(chunk) = stream.next().await {
            match chunk {
                Ok(c) => {
                    if matches!(c.delta, cos::llm::ChunkDelta::Finish { .. }) {
                        saw_finish = true;
                    }
                }
                Err(e) => panic!("网关请求失败：{e}"),
            }
        }
        assert!(saw_finish, "应有终结分片");
    }

    /// 设置页「测试连接」的联网回归（与上面同一条真实配置）。
    #[tokio::test]
    #[ignore = "需要联网 + ariadne.local.toml 里的真实 key"]
    async fn live_connection_test() {
        let config = concat!(env!("CARGO_MANIFEST_DIR"), "/../../ariadne.local.toml");
        let settings = LlmSettings::resolve(LlmArgs {
            config: Some(config.to_string()),
            ..Default::default()
        })
        .expect("本地配置应可解析");
        test_connection(&settings).await.expect("连接应成功");
    }
}
