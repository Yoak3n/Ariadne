//! 无头浏览器渲染：JS 页面先经真实 Chromium 渲染，再进正文管线。
//!
//! 接缝在 [`WebClient::fetch_page`]：渲染拿到的 HTML 与纯 HTTP 响应走同一份
//! 正文抽取 / 链接清单 / 反爬识别，fetch_source / fetch_url / crawl 三个工具
//! 不感知差别。懒加载用**分轮滚动到收敛**触发——bladebro 的 `collect` 与
//! Playwright / Crawl4AI 的 auto-scroll 同一套语义：滚动到底 → 等内容长出来
//! → 高度不再增长即停。stealth 是独立课题（这里只做 UA 归一这一条最便宜的），
//! CDP 指纹、ClientHints 伪装等留后续（见 docs/adr/0011）。
//!
//! 进程模型：一次 run 一个浏览器进程，[`Renderer`] 克隆共享、首次渲染时懒启动
//! （fan-out 的父与 ≤4 个 probe 全体复用同一个实例），`Browser` 丢弃时
//! chromiumoxide 会 kill 子进程；单页标签即用即关。

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use chromiumoxide::browser::Browser;
use chromiumoxide::cdp::browser_protocol::network::SetUserAgentOverrideParams;
use chromiumoxide::{BrowserConfig, Page};
use futures::StreamExt;
use tokio::sync::OnceCell;

/// 渲染配置（来自 `[browser]` 表）。
#[derive(Debug, Clone)]
pub struct RenderConfig {
    /// 浏览器可执行文件路径；`None` = 自动探测（`CHROME` 环境变量 → PATH 常见名）。
    pub executable: Option<PathBuf>,
    /// 单页渲染总超时（秒）。
    pub timeout_secs: u64,
}

/// 单页渲染总超时缺省值。
pub const DEFAULT_TIMEOUT_SECS: u64 = 45;
/// 超时夹取下限（再小就是配置错误）。
pub const MIN_TIMEOUT_SECS: u64 = 5;
/// 超时夹取上限。
pub const MAX_TIMEOUT_SECS: u64 = 300;

/// 自动探测候选名（顺序即优先级；与 chromiumoxide 自家 detection 的 PATH 口径一致）。
pub const BROWSER_NAMES: &[&str] = &[
    "chromium",
    "chromium-browser",
    "google-chrome",
    "google-chrome-stable",
    "chrome",
    "brave-browser",
    "microsoft-edge-stable",
];

impl RenderConfig {
    /// 落到具体二进制：显式路径必须存在；缺省走自动探测。
    /// 在 `Renderer::new` 就查——**配置写错启动即报错**，不等到第一次抓取。
    pub fn resolve_executable(&self) -> Result<PathBuf, String> {
        match &self.executable {
            Some(path) => {
                if Path::new(path).is_file() {
                    Ok(path.clone())
                } else {
                    Err(format!("浏览器路径不存在或不是文件：{}", path.display()))
                }
            }
            None => discover_browser().ok_or_else(|| {
                format!(
                    "没找到浏览器二进制：PATH 上没有 {} 中的任何一个，\
                     也不存在 CHROME 环境变量；可在 ariadne.local.toml 的 [browser] 表写 executable",
                    BROWSER_NAMES.join(" / ")
                )
            }),
        }
    }
}

/// `CHROME` 环境变量 → PATH 上的候选名。
fn discover_browser() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("CHROME") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
    }
    let paths = std::env::var("PATH").ok()?;
    let dirs: Vec<PathBuf> = std::env::split_paths(&paths).collect();
    find_in_paths(&dirs, BROWSER_NAMES)
}

/// 在若干目录里找候选名（纯函数，测试友好；不动环境变量）。
fn find_in_paths(dirs: &[PathBuf], names: &[&str]) -> Option<PathBuf> {
    for dir in dirs {
        for name in names {
            let candidate = dir.join(name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

/// 一次渲染的结果：渲染后的最终 URL + 完整 DOM。
pub struct RenderedPage {
    /// 渲染后的最终 URL（SPA 路由跳转后可能与请求不同）。
    pub url: String,
    /// 渲染后的 HTML（含懒加载已触发的内容）。
    pub html: String,
}

/// 共享的无头浏览器会话：克隆共享一个进程，首次渲染懒启动。
#[derive(Clone)]
pub struct Renderer {
    inner: Arc<RendererInner>,
}

struct RendererInner {
    executable: PathBuf,
    timeout: Duration,
    browser: OnceCell<Arc<Browser>>,
}

impl Renderer {
    /// 解析配置并检查浏览器二进制在场（不启动进程——懒启动在首次渲染时）。
    pub fn new(config: &RenderConfig) -> Result<Self, String> {
        let executable = config.resolve_executable()?;
        let timeout = Duration::from_secs(
            config
                .timeout_secs
                .clamp(MIN_TIMEOUT_SECS, MAX_TIMEOUT_SECS),
        );
        Ok(Self {
            inner: Arc::new(RendererInner {
                executable,
                timeout,
                browser: OnceCell::new(),
            }),
        })
    }

    /// 渲染一个页面：导航 → 等首屏 → 分轮滚动触发懒加载 → 取 DOM。
    pub async fn render(&self, url: &str) -> Result<RenderedPage, String> {
        let browser = match self.browser().await {
            Ok(browser) => browser,
            Err(error) => return Err(error),
        };
        let page = browser
            .new_page("about:blank")
            .await
            .map_err(|e| format!("打开标签页失败：{e}"))?;
        let rendered = match tokio::time::timeout(self.inner.timeout, render_page(&page, url)).await
        {
            Ok(inner) => inner,
            Err(_) => Err(format!(
                "渲染超时（{} 秒）：{url}",
                self.inner.timeout.as_secs()
            )),
        };
        // 标签页即用即关，长任务不泄漏
        let _ = page.close().await;
        rendered
    }

    /// 懒启动共享浏览器；启动失败不缓存，下一次抓取会重试。
    async fn browser(&self) -> Result<Arc<Browser>, String> {
        let executable = self.inner.executable.clone();
        self.inner
            .browser
            .get_or_try_init(|| async move { launch(&executable).await })
            .await
            .cloned()
    }
}

/// 启动浏览器进程并接上事件泵（handler 必须有人持续取事件，连接才活着）。
async fn launch(executable: &Path) -> Result<Arc<Browser>, String> {
    let config = BrowserConfig::builder()
        .chrome_executable(executable)
        .window_size(1280, 800)
        .arg("--disable-dev-shm-usage")
        .build()
        .map_err(|e| format!("浏览器配置无效：{e}"))?;
    let (browser, mut handler) = Browser::launch(config)
        .await
        .map_err(|e| format!("启动浏览器失败（{executable:?}）：{e}"))?;
    tokio::spawn(async move { while handler.next().await.is_some() {} });
    Ok(Arc::new(browser))
}

/// 单页渲染的时序参数（bladebro/Playwright 的经验值：懒加载触发要给
/// IntersectionObserver 数百毫秒；无限流靠高度收敛兜底，不靠轮数）。
const INITIAL_SETTLE: Duration = Duration::from_millis(600);
const SCROLL_SETTLE: Duration = Duration::from_millis(400);
const FINAL_SETTLE: Duration = Duration::from_millis(800);
const MAX_SCROLL_ROUNDS: u32 = 12;

/// headless UA 带 `HeadlessChrome`，是最常被拦的特征——归一成普通 Chrome UA
/// （bladebro 六层 stealth 里最便宜的一条，先还这一债）。
const BROWSER_UA: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

const SCROLL_TO_BOTTOM: &str =
    "window.scrollTo(0, document.scrollingElement ? document.scrollingElement.scrollHeight : 0)";
const SCROLL_HEIGHT: &str =
    "document.scrollingElement ? document.scrollingElement.scrollHeight : 0";

async fn render_page(page: &Page, url: &str) -> Result<RenderedPage, String> {
    page.set_user_agent(SetUserAgentOverrideParams::new(BROWSER_UA))
        .await
        .map_err(|e| format!("设置 UA 失败：{e}"))?;
    page.goto(url).await.map_err(|e| format!("导航失败：{e}"))?;
    // 首屏收尾：给 load 事件一个窗口；SPA 不触发导航事件也不碍事（超时即过）
    let _ = tokio::time::timeout(INITIAL_SETTLE, page.wait_for_navigation()).await;
    let _ = tokio::time::sleep(INITIAL_SETTLE).await;
    // 懒加载：分轮滚到底，高度不再增长即收敛
    let mut previous = 0.0f64;
    for round in 0..MAX_SCROLL_ROUNDS {
        page.evaluate(SCROLL_TO_BOTTOM)
            .await
            .map_err(|e| format!("滚动失败：{e}"))?;
        tokio::time::sleep(SCROLL_SETTLE).await;
        let height = scroll_height(page).await?;
        if round > 0 && height <= previous + 1.0 {
            break;
        }
        previous = height;
    }
    // 最后一轮滚动触发的请求留个收尾窗口
    tokio::time::sleep(FINAL_SETTLE).await;
    let html = page
        .content()
        .await
        .map_err(|e| format!("读取渲染后 DOM 失败：{e}"))?;
    let final_url = page
        .url()
        .await
        .ok()
        .flatten()
        .unwrap_or_else(|| url.to_string());
    Ok(RenderedPage {
        url: final_url,
        html,
    })
}

async fn scroll_height(page: &Page) -> Result<f64, String> {
    let result = page
        .evaluate(SCROLL_HEIGHT)
        .await
        .map_err(|e| format!("读取页面高度失败：{e}"))?;
    Ok(result.value().and_then(|v| v.as_f64()).unwrap_or(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("ariadne-render-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn explicit_missing_path_is_an_error() {
        let config = RenderConfig {
            executable: Some("/definitely/not/a/browser".into()),
            timeout_secs: DEFAULT_TIMEOUT_SECS,
        };
        let error = config.resolve_executable().unwrap_err();
        assert!(error.contains("浏览器路径不存在"), "{error}");
    }

    #[test]
    fn explicit_existing_path_passes_through() {
        let dir = temp_dir("explicit");
        let path = dir.join("my-chrome");
        std::fs::write(&path, b"").unwrap();
        let config = RenderConfig {
            executable: Some(path.clone()),
            timeout_secs: DEFAULT_TIMEOUT_SECS,
        };
        assert_eq!(config.resolve_executable().unwrap(), path);
    }

    #[test]
    fn discovery_scans_dirs_in_order() {
        let dir = temp_dir("discover");
        std::fs::write(dir.join("chromium"), b"").unwrap();
        let found = find_in_paths(&[dir.clone(), std::env::temp_dir()], BROWSER_NAMES);
        assert_eq!(found, Some(dir.join("chromium")));

        let empty = temp_dir("discover-empty");
        assert!(find_in_paths(&[empty], BROWSER_NAMES).is_none());
    }

    /// 联网冒烟（需本机有 Chromium 系浏览器；CI 无浏览器，`--ignored` 手动跑）：
    /// JS 追加内容 + scroll 触发的懒加载块都必须出现在渲染后 DOM 里。
    #[tokio::test]
    #[ignore = "需要本机 Chromium 系浏览器"]
    async fn renders_js_and_lazy_content() {
        let config = RenderConfig {
            executable: None,
            timeout_secs: DEFAULT_TIMEOUT_SECS,
        };
        let renderer = Renderer::new(&config).expect("本机应有浏览器");
        let html = concat!(
            "<html><body><div id=base>static-base</div><script>",
            "document.body.insertAdjacentHTML('beforeend','<div id=immediate>js-now</div>');",
            "window.addEventListener('scroll',()=>{",
            "document.body.insertAdjacentHTML('beforeend','<div id=lazy>lazy-loaded</div>');});",
            "</script></body></html>"
        );
        let page = renderer
            .render(&format!("data:text/html,{}", url_escape(html)))
            .await
            .unwrap();
        assert!(page.html.contains("static-base"));
        assert!(page.html.contains("js-now"), "JS 立即执行的内容应在");
        assert!(
            page.html.contains("lazy-loaded"),
            "scroll 触发的懒加载块应在"
        );
    }

    /// 极简 percent-encode（测试用，只覆盖 data URL 场景）。
    fn url_escape(input: &str) -> String {
        let mut out = String::new();
        for byte in input.bytes() {
            match byte {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                    out.push(byte as char)
                }
                _ => out.push_str(&format!("%{byte:02X}")),
            }
        }
        out
    }
}
