//! `TavilyClient`：多 key 轮转 + 按响应状态维护 key 池。见 crate 文档的状态机。

use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::Mutex;

/// 限流（429）后的冷却窗口。
const RATE_LIMIT_COOLDOWN: Duration = Duration::from_secs(60);
/// 服务端错误 / 网络错误后的冷却窗口。
const SERVER_ERROR_COOLDOWN: Duration = Duration::from_secs(30);

/// 一次成功检索的返回：响应体（交给调用方解析）+ 实际服务的 key（掩码）。
pub struct TavilySearch {
    /// 原始 JSON 响应体。
    pub body: String,
    /// 实际服务的 key（掩码形式，可安全进日志）。
    pub key: String,
}

/// 多 key 轮转的 Tavily 客户端（克隆共享同一个 key 池）。
#[derive(Clone)]
pub struct TavilyClient {
    http: reqwest::Client,
    base_url: String,
    pool: Arc<Mutex<KeyPool>>,
}

impl TavilyClient {
    /// 建客户端：key 列表去重；空列表是配置错误（启动即报）。
    ///
    /// `http` 用调用方的共享客户端（连接池/超时与抓取工具同源）。
    pub fn new(http: reqwest::Client, base_url: String, keys: Vec<String>) -> Result<Self, String> {
        let keys = dedupe(keys);
        if keys.is_empty() {
            return Err("Tavily key 列表为空：至少要有一个 api_key".to_string());
        }
        Ok(Self {
            http,
            base_url: base_url.trim_end_matches('/').to_string(),
            pool: Arc::new(Mutex::new(KeyPool::new(keys))),
        })
    }

    /// 发一次检索；key 按池内状态轮转，一个 key 失败自动换下一个。
    pub async fn search(&self, query: &str, max_results: usize) -> Result<TavilySearch, String> {
        let rounds = self.pool.lock().await.len();
        let mut last_error = String::new();
        for _ in 0..rounds {
            let Some(index) = self.pick_ready().await else {
                break;
            };
            match self.attempt(index, query, max_results).await {
                Ok(body) => return Ok(body),
                Err(error) => last_error = error,
            }
        }
        Err(format!(
            "Tavily 检索失败（{}）：{last_error}",
            self.pool_summary().await
        ))
    }

    /// 挑一个就绪 key（游标轮转；冷却到期的 key 惰性复活）。
    async fn pick_ready(&self) -> Option<usize> {
        let mut pool = self.pool.lock().await;
        pool.pick_ready()
    }

    /// 用第 `index` 个 key 发一次请求；按响应状态维护 key 池。
    async fn attempt(
        &self,
        index: usize,
        query: &str,
        max_results: usize,
    ) -> Result<TavilySearch, String> {
        let key = {
            let pool = self.pool.lock().await;
            pool.keys[index].key.clone()
        };
        let payload = serde_json::json!({
            "api_key": key,
            "query": query,
            "max_results": max_results,
            "search_depth": "basic",
        });
        let response = match self
            .http
            .post(format!("{}/search", self.base_url))
            .json(&payload)
            .send()
            .await
        {
            Ok(response) => response,
            Err(error) => {
                let detail = format!("{}：网络错误 {error}", mask(&key));
                self.mark(index, KeyHealth::cooldown(SERVER_ERROR_COOLDOWN, &detail))
                    .await;
                return Err(detail);
            }
        };
        let status = response.status();
        let body = match response.text().await {
            Ok(body) => body,
            Err(error) => {
                let detail = format!("{}：读响应失败 {error}", mask(&key));
                self.mark(index, KeyHealth::cooldown(SERVER_ERROR_COOLDOWN, &detail))
                    .await;
                return Err(detail);
            }
        };
        if status.is_success() {
            self.advance_cursor(index).await;
            return Ok(TavilySearch {
                body,
                key: mask(&key),
            });
        }
        let masked = mask(&key);
        match status.as_u16() {
            // key 无效：作废（冷却到期也不复活）；换下一个 key
            401 | 403 => {
                let detail = format!("{masked}：HTTP {status}（key 无效，已作废）");
                self.mark(index, KeyHealth::dead(&detail)).await;
                Err(detail)
            }
            // 限流：冷却后换 key 立即重试
            429 => {
                let detail = format!(
                    "{masked}：HTTP 429（限流，冷却 {}s）",
                    RATE_LIMIT_COOLDOWN.as_secs()
                );
                self.mark(index, KeyHealth::cooldown(RATE_LIMIT_COOLDOWN, &detail))
                    .await;
                Err(detail)
            }
            // 服务端抖动：短冷却后换 key
            code if code >= 500 => {
                let detail = format!("{masked}：HTTP {code}（服务端错误，冷却重试）");
                self.mark(index, KeyHealth::cooldown(SERVER_ERROR_COOLDOWN, &detail))
                    .await;
                Err(detail)
            }
            // 请求本身被拒（参数错误等）：轮换帮不上忙，直接报
            _ => Err(format!(
                "{masked}：HTTP {status}（请求被拒）：{}",
                truncate(&body, 200)
            )),
        }
    }

    /// 标记 key 状态（锁池内，不跨 await 持锁）。
    async fn mark(&self, index: usize, health: KeyHealth) {
        self.pool.lock().await.keys[index].health = health;
    }

    /// 成功后把游标推到该 key 之后（下次请求换人，均摊配额）。
    async fn advance_cursor(&self, index: usize) {
        let mut pool = self.pool.lock().await;
        pool.cursor = (index + 1) % pool.keys.len();
    }

    /// 各 key 的掩码状态汇总（进错误消息，模型可见）。
    async fn pool_summary(&self) -> String {
        let pool = self.pool.lock().await;
        pool.keys
            .iter()
            .map(|state| match &state.health {
                KeyHealth::Ready => format!("{}（就绪）", mask(&state.key)),
                KeyHealth::Cooldown { reason, .. } => reason.clone(),
                KeyHealth::Dead { reason } => reason.clone(),
            })
            .collect::<Vec<_>>()
            .join("；")
    }
}

fn dedupe(keys: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    keys.into_iter()
        .map(|key| key.trim().to_string())
        .filter(|key| !key.is_empty() && seen.insert(key.clone()))
        .collect()
}

/// key 掩码：头 4 + 尾 4，中间省略；过短整体打码。任何日志/错误都只见掩码。
pub(super) fn mask(key: &str) -> String {
    if key.chars().count() <= 8 {
        return "****".to_string();
    }
    let head: String = key.chars().take(4).collect();
    let tail: String = key.chars().skip(key.chars().count() - 4).collect();
    format!("{head}…{tail}")
}

fn truncate(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let cut: String = text.chars().take(limit).collect();
    format!("{cut}…")
}

struct KeyPool {
    keys: Vec<KeyState>,
    cursor: usize,
}

struct KeyState {
    key: String,
    health: KeyHealth,
}

enum KeyHealth {
    Ready,
    Cooldown { until: Instant, reason: String },
    Dead { reason: String },
}

impl KeyHealth {
    fn cooldown(window: Duration, reason: &str) -> Self {
        KeyHealth::Cooldown {
            until: Instant::now() + window,
            reason: reason.to_string(),
        }
    }

    fn dead(reason: &str) -> Self {
        KeyHealth::Dead {
            reason: reason.to_string(),
        }
    }

    /// 冷却到期的 key 惰性复活为就绪。
    fn ready_or_recovered(&mut self) -> bool {
        match self {
            KeyHealth::Ready => true,
            KeyHealth::Cooldown { until, .. } if *until <= Instant::now() => {
                *self = KeyHealth::Ready;
                true
            }
            _ => false,
        }
    }
}

impl KeyPool {
    fn new(keys: Vec<String>) -> Self {
        Self {
            keys: keys
                .into_iter()
                .map(|key| KeyState {
                    key,
                    health: KeyHealth::Ready,
                })
                .collect(),
            cursor: 0,
        }
    }

    fn len(&self) -> usize {
        self.keys.len()
    }

    /// 从游标开始找第一个就绪 key；游标随每次挑选前进（并发请求自动摊开）。
    fn pick_ready(&mut self) -> Option<usize> {
        let total = self.keys.len();
        for offset in 0..total {
            let index = (self.cursor + offset) % total;
            if self.keys[index].health.ready_or_recovered() {
                self.cursor = (index + 1) % total;
                return Some(index);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn empty_or_blank_keys_are_rejected_and_dupes_removed() {
        let http = reqwest::Client::new();
        assert!(TavilyClient::new(http.clone(), "https://api.tavily.com".into(), vec![]).is_err());
        assert!(TavilyClient::new(
            http.clone(),
            "https://api.tavily.com".into(),
            vec!["  ".into()]
        )
        .is_err());
        let client = TavilyClient::new(
            http,
            "https://api.tavily.com".into(),
            vec!["tvly-a".into(), " tvly-b ".into(), "tvly-a".into()],
        )
        .unwrap();
        assert_eq!(client.pool.lock().await.keys.len(), 2, "重复 key 去重");
    }

    #[test]
    fn masked_key_leaks_nothing() {
        let key = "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";
        let masked = mask(key);
        assert!(!masked.contains(key), "掩码不能包含明文");
        assert_eq!(masked.chars().count(), 9, "头4 + … + 尾4");
        assert_eq!(mask("short"), "****");
    }

    #[tokio::test]
    async fn pool_rotates_and_skips_unhealthy_keys() {
        let mut pool = KeyPool::new(vec!["k1".into(), "k2".into(), "k3".into()]);
        assert_eq!(pool.pick_ready(), Some(0));
        assert_eq!(pool.pick_ready(), Some(1));
        pool.keys[2].health = KeyHealth::dead("k3：作废");
        // 游标停在 2：已作废，应跳回 0
        assert_eq!(pool.pick_ready(), Some(0));
        // 只剩死 key 与冷却中的 key：返回 None
        pool.keys[0].health = KeyHealth::dead("k0：作废");
        pool.keys[1].health = KeyHealth::cooldown(Duration::from_secs(60), "k2：限流");
        assert_eq!(pool.pick_ready(), None);
    }

    #[tokio::test]
    async fn expired_cooldown_recovers_lazily() {
        let mut pool = KeyPool::new(vec!["k1".into(), "k2".into()]);
        pool.keys[0].health = KeyHealth::Cooldown {
            until: Instant::now() - Duration::from_secs(1),
            reason: "已过期".into(),
        };
        assert_eq!(pool.pick_ready(), Some(0), "冷却到期惰性复活");
    }

    /// 联网冒烟（`--ignored` 手动跑，key 从环境变量来、不进代码）：
    /// 真打一次 Tavily，验证 key 有效、响应体含 results。
    #[tokio::test]
    #[ignore = "需要联网 + TAVILY_LIVE_KEY"]
    async fn live_search_hits_tavily() {
        let Ok(key) = std::env::var("TAVILY_LIVE_KEY") else {
            panic!("先设置 TAVILY_LIVE_KEY=tvly-… 再跑本测试");
        };
        let client = TavilyClient::new(
            reqwest::Client::new(),
            "https://api.tavily.com".into(),
            vec![key],
        )
        .unwrap();
        let search = client
            .search("Rust async book", 3)
            .await
            .expect("真检索应成功");
        assert!(search.body.contains("results"), "响应体应是 Tavily JSON");
    }
}
