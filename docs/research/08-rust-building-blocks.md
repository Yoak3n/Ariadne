# Rust 自建 deep-research agent：现成 crate 选型清单

> 调研日期 **2026-10-08**。所有版本 / 发布日期 / license / 下载量均当日从 crates.io API
> (`https://crates.io/api/v1/crates/<name>`) 与 GitHub API 实拉，**未用记忆中的版本**；
> 未实拉到的字段标 **未验证**。
> 上下文：Ariadne 是 Tauri 桌面应用，能力层 `crates/ariadne-agent`（cos 框架），
> 工作区已用 `reqwest 0.12`、`rusqlite 0.40 (bundled)`、`tokio 1`、`serde_json`。

## 0. 结论先行

**检索、抽取、持久化、可观测四层有成熟 crate；"搜索厂商 SDK"几乎必须自建；
真正贵的是 research 循环本身（计划→检索→阅读→核验→引用绑定→断点恢复），没有现成 crate。**

| 层 | 首选（2026-10-08 实拉版本） |
|---|---|
| HTTP / 重试 | `reqwest` 0.13.5 + `reqwest-middleware` 0.5.2 + `reqwest-retry` 0.9.1 |
| 反爬 HTTP | `wreq` 0.16.1（TLS 指纹仿真，API 兼容 reqwest） |
| 限流 / 缓存 | `governor` 0.10.4 / `http-cache-reqwest` 0.16.0 + `http-cache-semantics` 3.0.0 |
| 正文抽取 / HTML→MD | `dom_smoothie` 0.18.2（或 `trafilatura` 0.3.0 / `legible` 0.5.1）/ `htmd` 0.5.5 |
| 浏览器 | `chromiumoxide` 0.9.1（CDP）；要跨浏览器才上 `playwright-rs` 0.19.0 |
| PDF / Office | `pdf-extract` 0.12.1 → `pdfium-render` 0.9.4 / `calamine` 0.36.1 + `docx-rust` 0.1.11 |
| Markdown AST | `pulldown-cmark` 0.13.4 |
| 持久化 / 向量 | `rusqlite` 0.40.2（已在树）+ `redb` 4.3.0 / `sqlite-vec` 0.1.9 |
| 并发 / 取消 | `tokio` 1.53.2 + `tokio-util` 0.7.19（`CancellationToken`/`TaskTracker`） |
| 结构化输出 / token / SSE | `schemars` 1.2.2 + `jsonschema` 0.58.6 / `tiktoken-rs` 0.12.1 / `eventsource-stream` 0.2.3 |
| 中文 / 嵌入 | `jieba-rs` 0.11.0 + `simhash` 0.3.0 + `strsim` 0.11.1 / `fastembed` 7.1.1 |
| 可观测 | `tracing` 0.1.44 + `tracing-subscriber` 0.3.23 |

---

## 1. 检索与网络

### 1.1 搜索引擎客户端：官方 SDK 的现实

逐厂商实查（crates.io 搜索 + 厂商 GitHub org 全量 repo 语言分布）：

| 厂商 | 官方 Rust SDK | 证据 | 可用替代 |
|---|---|---|---|
| **SerpApi** | ✅ **有，官方** | `serpapi` 1.2.0（2026-10-08 发布），repo `serpapi/serpapi-rust`，MIT，描述自称 "the official wrapper"，当日仍 push | 直接用 |
| **Tavily** | ❌ 无 | `tavily-ai` org 全量 repo：TS 18 / Python 11 / 其余，**Rust 0** | 第三方 `tavily` 2.1.0（MIT，2026-01-27，61k dl，`PierreLouisLetoquart/tavily-rs`）或自建 |
| **Exa** | ❌ 无 | `exa-labs` org 的 Rust repo 只有 `lance`/`zed-exa-mcp-extension`/`milvus-sdk-rust`（fork 或无关）；官方仅 `exa-js`/`exa-py` | 自建（REST 极简） |
| **Brave** | ⚠️ 有官方 **CLI**，无官方**库** | `brave/brave-search-cli`（Rust，pushed 2026-09-30，80★，未归档） | 自建，或抄 CLI 的请求形状 |
| **Serper** | ❌ 无 | 仅第三方 `serper-sdk` 0.1.3（2025-08-11，MIT OR Apache-2.0，1.5k dl） | 自建 |
| **SearXNG** | ❌ 无官方 | 第三方 `searxng` 0.1.0（2025-08-10，Apache-2.0，757 dl，托管 codeberg）、`searxng-client` 0.1.0（2026-02-10，MIT，1.6k dl） | 自建（SearXNG 只是 JSON 端点） |
| **DuckDuckGo** | ❌ | `duckduckgo` 0.3.3（2026-05-20，MIT，13.6k dl，CLI+TUI+SDK） | 自建或该 crate |

**判断**：
- **`serpapi` 1.2.0 用它**——唯一有官方背书 + 当日仍在维护的搜索 SDK；代价是按次计费、要 key。
- **Tavily / Exa / Brave / Serper 全部自建**：都是 `POST + Bearer key + JSON`，
  一个 provider trait + 4 个实现约 300~500 行，比引 4 个低维护第三方 crate 更可控；
  Tavily/Exa 返回体带 `score`/`highlights`，本来就要解析成内部 `Source`。
- **不要用**：`websearch` 0.1.1（2025-09-15，单版本、无后续）、`serpapi-search-rust` 0.1.1
  （2021-12-24，828k dl 但 5 年未更新）、`google-search` 0.1.1（描述是"打开默认浏览器"，
  不是 API 客户端）、`search_with_google` 0.5.0（2020，爬 HTML，必被反爬打死）。
- 可白捡：`arxiv-client` 0.2.0（2026-08-12，MIT OR Apache-2.0，async）、
  `semantic-scholar-rs` 0.2.0（2026-07-17，MIT，第三方）、
  `wikipedia` 0.5.0（2025-02-16，**license 为 non-standard，商用前必须人工确认**）。

### 1.2 HTTP 中间件与重试

- **`reqwest` 0.13.5**（2026-09-08，MIT OR Apache-2.0，780M dl）。**用它**，无争议。
  注意工作区现为 **0.12**，升 0.13 是 breaking；不升则中间件要挑 0.12 兼容线
  （`reqwest-middleware` 0.4.x，本报告**未验证**该矩阵）。
- **`reqwest-middleware` 0.5.2**（2026-05-19，86.8M dl，`TrueLayer/reqwest-middleware`）——
  retry/cache/tracing 三个中间件的公共底座，**必引**。
- **`reqwest-retry` 0.9.1**（2026-02-05）——按 429/5xx + `Retry-After` 重试，省掉自写状态机。
  坑：默认策略对**非幂等 POST** 也重试，搜索 API 需显式限定 `when`。
- **`backoff` 0.4.0（2021-12-14）不要用**（4 年未发版）。
  **替代 `backon` 1.6.0**（2025-10-18，Apache-2.0，92.9M dl）：`fetch.retry(ExponentialBuilder::default()).sleep(tokio::time::sleep).await?`，
  支持 `.when()` / `.notify()`。
- **`tower` 0.5.3（2026-01-12，MIT）/ `tower-http` 0.7.1（2026-08-31，MIT）不要为客户端引**——
  reqwest 不走 `tower::Service`，硬接要 adapter，收益低于 `reqwest-middleware`。
- **`reqwest-tracing` 0.7.1**（2026-05-19，32.6M dl）：推荐，见 §8。
- **反爬：`wreq` 0.16.1**（2026-08-27，Apache-2.0，2.2M dl，`0x676e67/wreq`）——
  `Client::builder().emulation(Emulation::Safari26).build()?`，配 `wreq-util 0.2` 预设。
  **深度调研必须评估**：大量站点对 rustls/native-tls 的 JA3 直接 403。
  同作者旧名 `rquest` 5.2.0（2025-07-11）的 `max_stable_version` 为 `None`（疑似全 yank），用 `wreq`。

### 1.3 限流：`governor` 0.10.4

- **用它**（2025-12-16，MIT，82.8M dl，`boinkor-net/governor`）。
  实测 README：`RateLimiter::direct(Quota::per_second(nonzero!(50u32)))` → `lim.check()`；
  `Quota::with_period(Duration)` 自定义补充速率；`.until_ready()` 是 async，可直接 await。
  按域名 key 限流用 `RateLimiter::keyed(quota)`（**签名未验证**）。
- 坑：`Quota::per_second` 要 `NonZeroU32`，配 `nonzero_ext` 0.3.0（2021-08-21，5 年未更新，
  但只是宏，可接受）或手写 `NonZeroU32::new(n).unwrap()`。

### 1.4 HTTP 缓存

- **`http-cache-reqwest`：用 0.16.0（stable），不要 1.0.0-alpha.9。**
  实拉显示 `max_stable_version=0.16.0`，而 `newest_version=1.0.0-alpha.9`（2026-09-09）——
  1.0 线只有 alpha 且已持续数月，桌面应用不该吃 alpha 的 RFC7234 实现。
- 配套 **`http-cache` 0.21.0**（stable；newest 同样是 1.0.0-alpha.8）+
  **`http-cache-semantics` 3.0.0**（2026-02-04，**BSD-2-Clause**，与项目其余 MIT/Apache 不一致，需登记）。
- API（`http-cache-reqwest` lib.rs 文档实测）：
  `ClientBuilder::new(Client::new()).with(Cache(HttpCache { mode: CacheMode::Default, manager: RedbManager::new("./http-cache.redb")?, options: HttpCacheOptions::default() })).build()`。
  默认后端是 redb，说明 `redb` 已在生产路径被验证。
- **坑（README 明写）**：流式响应只有 `StreamingCache` 支持且需 `streaming` feature；
  `CACacheManager`/`MokaManager` **不支持流式，会整体缓冲**。LLM SSE 请求**不要**挂此缓存。
- 替代：`cacache` 13.1.0（2024-11-26，Apache-2.0，纯内容寻址磁盘缓存，适合按 URL 哈希存原始 HTML）；
  `moka` 0.12.16（2026-08-09，内存 LRU，license 字段 `(MIT OR Apache-2.0) AND Apache-2.0`，需登记）。

**证据**：<https://crates.io/crates/reqwest>、<https://crates.io/crates/reqwest-retry>、
<https://crates.io/crates/backon>、<https://crates.io/crates/governor>、
<https://crates.io/crates/http-cache-reqwest>、<https://crates.io/crates/wreq>、
<https://crates.io/crates/serpapi>、<https://crates.io/crates/tavily>、
<https://github.com/brave/brave-search-cli>、<https://github.com/serpapi/serpapi-rust>。

---

## 2. 网页正文抽取

| crate | 版本 / 日期 | license | 活跃度 | 判断 |
|---|---|---|---|---|
| `dom_smoothie` | 0.18.2 / 2026-09-21 | MIT | 580k dl，持续发版 | **首选** |
| `trafilatura` | 0.3.0 / 2026-03-08 | Apache-2.0 | 60k dl，3 次发版 | **首选之一**（纯函数、无 DOM） |
| `legible` | 0.5.1 / 2026-08-08 | Apache-2.0 | 30k dl，活跃 | 备选 |
| `readabilityrs` | 0.1.4 / 2026-08-10 | Apache-2.0 | 429k dl | 备选（0.1.x，API 未稳） |
| `libreadability` | 0.2.0 / 2026-02-28 | MIT | 74.8k dl | 备选（go-readability 移植） |
| `readability` | 0.3.0 / **2023-12-20** | MIT | 1.58M dl | **不要用**，3 年未更新 |
| `readability-js` | 0.1.6 / 2026-09-17 | **UPL-1.0** | 22.8k dl | **不要用**，需内嵌 JS 引擎 + license 非标准 |
| `article_scraper` | 2.3.1 / 3.0.0-alpha1 / 2026-10-02 | **GPL-3.0-or-later** | 55.8k dl | **不要用**：GPL 传染，桌面分发是雷 |
| `rust-trafilatura` | 2.2.8 / 2026-09-29 | Apache-2.0 AND BSD-3-Clause | 119 dl | 观望（下载量过低） |
| `rs-trafilatura` | 0.2.2 / 2026-04-03 | MIT OR Apache-2.0 | 9k dl | 观望 |
| `readex` | 0.19.2 / 2026-05-26 | MIT OR Apache-2.0 | 342 dl | 观望 |

- **`dom_smoothie` 0.18.2**——Mozilla Readability 忠实移植，带**预算控制**（对超长/恶意页面关键）。
  实测 README：
  ```rust
  let cfg = Config { max_elements_to_parse: 9000, ..Default::default() };
  let mut r = Readability::new(html, Some(document_url), Some(cfg))?;
  let article: Article = r.parse()?;               // title/byline/length/excerpt/site_name/published_time
  let ld: Option<Metadata> = r.parse_json_ld();    // 可只取元数据不抽正文
  ```
  DOM 底座是 `dom_query` 0.28.0（2026-05-18，17.5M dl，**license 未验证**），
  比 `scraper` 的 selectors 系更现代，且能 `Readability::with_document(doc, ..)` 复用已解析 DOM。
- **`trafilatura` 0.3.0**——纯函数、不建 DOM，吞吐最高，适合"先粗筛后精读"：
  `let r = extract(html, &Options::default()).unwrap(); r.content_text; r.metadata.title;`
  README 提到 `markdown` feature 可直接出 MD、`.with_fallback(true)` 可回退 readability。
- **`legible` 0.5.1**——`extract(html, Some(url))` 一行式，或
  `Extractor::builder().max_elements(100_000).structured_data(true).build()`，自带字节/DOM/深度预算。
- **坑**：三者都不做多页拼接与站点规则；`article_scraper` 的价值（fivefilters 站点配置）恰是它
  GPL 的部分 → **必须自建或放弃**。Readability 系对**中文长文/论坛帖**效果显著差于英文博客，
  需自建中文启发式兜底。全部是**同步 CPU 密集**，必须 `spawn_blocking`。

**HTML→Markdown / 纯文本**：
- **`htmd` 0.5.5**（2026-07-27，Apache-2.0，5.9M dl，turndown.js 风格）**首选**：
  `htmd::convert("<h1>Heading</h1>")` 或 `HtmlToMarkdown::builder().skip_tags(vec!["script","style"]).build()`。
  坑：默认不含标题层级上下文，长文要自己按 `#` 切块。
- **`html2text` 0.17.1**（2026-04-19，MIT，6.5M dl）——文本优先：
  `config::plain().string_from_read(&html[..], 20)`，要纯文本选它。
- **`mdka` 3.3.0**（2026-10-06，Apache-2.0，130k dl）——性能备选。
- **DOM 底座**（要自写站点规则时）：`scraper` 0.27.0（2026-05-11，**ISC**，31.6M dl）+
  `selectors` 0.41.0（2026-09-30，**MPL-2.0**，servo/stylo，83.3M dl；MPL 是文件级 copyleft，
  动态链接无碍但**要登记**）；底层 `html5ever` 0.40.1（2026-09-14，MIT OR Apache-2.0）；
  预处理用 `lol_html` 3.0.1（2026-07-29，**BSD-3-Clause**，Cloudflare 流式改写器，
  适合抽正文前不建 DOM 地剔 script/style/nav）。

**证据**：<https://crates.io/crates/dom_smoothie>、<https://crates.io/crates/trafilatura>、
<https://crates.io/crates/legible>、<https://crates.io/crates/article_scraper>、
<https://crates.io/crates/htmd>、<https://crates.io/crates/html2text>、<https://crates.io/crates/scraper>。

---

## 3. 浏览器自动化

前提：Ariadne 是桌面应用，**可复用用户本机已装的 Chrome**，这是相对服务端部署的巨大优势。

| crate | 版本 / 日期 | license | repo 活跃度（实拉） | 无头 Chromium | 登录态复用 |
|---|---|---|---|---|---|
| `chromiumoxide` | 0.9.1 / 2026-02-25 | MIT OR Apache-2.0 | pushed 2026-04-03，1402★，**61 open issues** | ✅ 直连 CDP，headless 默认 | ✅ `user_data_dir` |
| `thirtyfour` | 0.37.7 / **2026-10-08** | MIT OR Apache-2.0 | pushed **2026-10-08**，1435★，**11 issues** | ✅ 经 chromedriver | ✅ capabilities 传 `user-data-dir` |
| `fantoccini` | 0.22.1 / 2026-02-28 | MIT OR Apache-2.0 | pushed 2026-10-01，2025★，31 issues | ✅ 经 WebDriver | ✅ 同上 |
| `headless_chrome` | 1.0.22 / 2026-06-11 | MIT | pushed 2026-06-11，2953★，**144 issues** | ✅ 直连 CDP，**同步 API** | ✅ `LaunchOptions` |
| `playwright-rs` | 0.19.0 / 2026-09-27 | Apache-2.0 | pushed 2026-10-04，154★，5 issues | ✅ + Firefox/WebKit | ✅ `launch_persistent_context()` |
| `chromey` | 2.58.2 / 2026-09-12 | **未验证** | spider-rs 组织 | ✅ CDP | 未验证 |
| `playwright` | 0.0.20 / **2022-08-20** | MIT OR Apache-2.0 | 已死 | — | — |

- **`chromiumoxide` 0.9.1 用它**——原生 async/tokio，直连 CDP 不依赖 chromedriver，开销最小。
  实测 README（注意 handler 必须自己 spawn poll，否则浏览器不工作）：
  ```rust
  let (mut browser, mut handler) = Browser::launch(BrowserConfig::builder().with_head().build()?).await?;
  tokio::spawn(async move { while let Some(h) = handler.next().await { if h.is_err() { break; } } });
  let page = browser.new_page("https://en.wikipedia.org").await?;
  page.find_element(".search-toggle").await?.click().await?;
  ```
  自带 `BrowserFetcher`（`BrowserFetcherOptions::builder().with_path(&dir)`）可下 Chromium，
  桌面应用**建议禁用**，改为 `chrome_executable` 绑用户已有 Chrome。
  坑：61 open issues 且 2026-04-03 后无 push → 维护偏慢，CDP 协议变更要自己打补丁；
  每个 `Page` 一条 websocket，页数多会顶到连接数。
- **`thirtyfour` 0.37.7 备选**——活跃度最好（当日 push、issue 最少），但**必须外挂
  chromedriver/geckodriver 进程**，桌面分发要额外打包驱动。
- **`headless_chrome` 不要用**——**同步阻塞 API**（`tab.navigate_to(...)?` 无 await），
  tokio 里得整层 spawn_blocking；144 open issues。
- **`playwright-rs` 0.19.0 谨慎用**——README 明说是 "thin JSON-RPC client to the same server the
  official bindings use"，即**需 Node.js + Playwright driver**。桌面应用捆 Node 不划算；
  但需要 **Firefox/WebKit 覆盖**或 `Browser::bind()` 把浏览器暴露给外部工具时是唯一选择。
  已知限制（README）：WebKit `launch_persistent_context()` 在原生 Windows 失败
  （upstream microsoft/playwright#36936）。
- **不要用** `playwright` 0.0.20（2022 停更）、`browser-commander` 0.19.0（Unlicense，4k dl，
  每日发版的年轻包）、`headless-engine` 1.1.2（112 dl，宣称 <30MB RAM，**无独立验证**）。
  `chromey` 是废弃 `spider_chrome` 的重命名版，可观察不建议押注。

**资源开销与战术（无 crate 能替你做）**：每 Chromium 进程约 150–400MB，**必须单例复用 browser、
按需 new_page、用完 close_page**。图片/字体/媒体默认加载浪费约 80% 带宽，靠 CDP
`Network.setBlockedURLs` 或 `Fetch.enable` + `Fetch.failRequest` 拦截；`chromiumoxide` 有
`page.execute(params)` 原始 CDP 通道（README 的 `PrintToPdfParams` 例子证明其存在），
但**是否已有现成拦截封装未验证**——大概率要自建一小段 CDP 调用。
等待不要 `sleep`，用元素/导航等待（chromiumoxide 具体方法名**未验证**）。
桌面应用建议默认走"复用用户 Chrome 的 user-data-dir + 人工过一次验证码"，
而非无头 + 反检测：Rust 侧无成熟 stealth 方案，`wreq` 只覆盖 TLS 层，覆盖不到 JS 层指纹。

**证据**：<https://crates.io/crates/chromiumoxide>、<https://github.com/mattsse/chromiumoxide>、
<https://crates.io/crates/thirtyfour>、<https://crates.io/crates/fantoccini>、
<https://crates.io/crates/headless_chrome>、<https://crates.io/crates/playwright-rs>、
<https://github.com/padamson/playwright-rust>、<https://crates.io/crates/chromey>。

---

## 4. 文档解析

### 4.1 PDF

| crate | 版本 / 日期 | license | 依赖 | 判断 |
|---|---|---|---|---|
| `pdf-extract` | 0.12.1 / 2026-09-16 | MIT | 纯 Rust | **首选起步** |
| `lopdf` | 0.45.0 / 2026-09-08 | MIT | 纯 Rust | 底层结构读写用 |
| `pdfium-render` | 0.9.4 / 2026-09-06 | MIT OR Apache-2.0 | **需 libpdfium 二进制** | 质量要求高时上 |
| `mupdf` / `mupdf-sys` | 0.8.0 / 2026-06-22 | **AGPL-3.0** | C 库 | **不要用** |

- **`pdf-extract` 0.12.1 起步**——纯 Rust、零系统依赖、MIT，14 个月内 0.9→0.12 持续迭代。
  坑：纯 Rust 抽取对**双栏排版、表格、无 ToUnicode 的 CJK PDF** 会乱序/乱码；
  必须自建"抽完质量打分（字符熵 + 空白比例），不合格换后端"的降级链。
- **`pdfium-render` 0.9.4 是质量答案**——`Pdfium::default()` 自动找库，或
  `Pdfium::new(Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path("./")))`；
  README 明确支持动态链接系统库 / 静态链接 / 运行时加载三种模式，且
  `load_pdf_from_file(path, password)` **支持加密 PDF**。代价：随应用分发 libpdfium，C++ 库 → spawn_blocking。
- **`mupdf` 0.8.0 不要用**——**AGPL-3.0**，对闭源/商业分发的 Ariadne 是硬阻断（除非买商业授权）。
- **`lopdf` 0.45.0** 不是文本抽取器，是 PDF 结构读写库；用于生成带引用的报告 PDF。

### 4.2 Office

- **`calamine` 0.36.1（2026-07-27，MIT，14.6M dl）用它**——纯 Rust，覆盖 xlsx/xls/ods/xlsb。
  实测 README：`open_workbook(path)` → `workbook.worksheet_range("Sheet1")?` →
  `RangeDeserializerBuilder::new().from_range(&range)?` 直接反序列化成 struct。
  坑：只读不写；`worksheet_range` 整表进内存，大表要分块；同步 → spawn_blocking。
- **`.docx` 两个真选择，名字极易混淆**：
  - **`docx-rust` 0.1.11**（2026-01-22，MIT，`cstkingkey/docx-rs`，2.28M dl）——
    描述即 "parsing and generating docx files"，**读侧首选**。
  - **`docx-rs` 0.4.22**（2026-07-21，MIT，`bokuweb/docx-rs`，3.6M dl）——crates.io 描述仍写
    "writer"，但 README 首行已改为 "Read and write"，且仓库内确有
    `docx-core/src/reader/**` 与 `examples/reader.rs`（实拉文件树确认）。**两者都能读，选一个，不要同时引。**
- **PPTX 无成熟 crate**（本次检索未见可信选项）→ **必须自建**：pptx = zip +
  `ppt/slides/slideN.xml`，用 `zip` 8.6.0（MIT，292M dl）+ `quick-xml` 0.42.0（MIT，456M dl）
  抽 `<a:t>` 文本，约 100 行。
- **判型**：`infer` 0.22.0（2026-07-15，MIT，129M dl）按 magic bytes 判型。**必须用**，
  不要信扩展名（用户拖进来的"报告.pdf"可能是 zip 或 HTML）。

### 4.3 Markdown AST

- **`pulldown-cmark` 0.13.4（2026-05-20，MIT，170M dl）用它**——pull parser，事件流式，
  内存友好，适合边走 AST 边切 chunk，行为可预期。
- **`comrak` 0.56.0（2026-10-06，BSD-2-Clause，8.6M dl）备选**——**GFM 完整**
  （表格/任务列表/删除线/自动链接），有 `comrak::nodes::NodeValue` AST，能 AST→HTML。
  来源是 GitHub/LLM 输出（大量 GFM 表格）时选它更省事。坑：BSD-2-Clause 需登记。
- **两者都不做"语义分段"**——按 `Heading` 事件切 section、打 anchor、维护
  "章节 → chunk → source"三级映射，**必须自建**，这是 RAG/教材生成的核心数据结构。

**证据**：<https://crates.io/crates/pdf-extract>、<https://crates.io/crates/pdfium-render>、
<https://crates.io/crates/mupdf>、<https://crates.io/crates/calamine>、
<https://crates.io/crates/docx-rs>、<https://crates.io/crates/docx-rust>、
<https://crates.io/crates/pulldown-cmark>、<https://crates.io/crates/comrak>。

---

## 5. 长任务与持久化

### 5.1 存储

- **`rusqlite` 0.40.2（2026-08-08，MIT，120M dl）——用它，工作区已有 `0.40 + bundled`。**
  Ariadne 已有 11 张表 + `config::paths::state_db_path_at`，加 research 表是零边际成本。
  坑：同步 API → 查询走 `spawn_blocking`，或**用一个专用 DB 线程 + channel**（推荐，事务边界更清楚）。
- **`sqlx` 0.9.0（2026-05-21，MIT OR Apache-2.0）不要用**——会引入**两套 DB 栈**；
  `query!` 宏需编译期 `DATABASE_URL`/离线缓存，CI 更复杂。项目已押 rusqlite，保持一致。
- **`redb` 4.3.0（2026-09-15，MIT OR Apache-2.0，12.8M dl）做 KV/缓存**。
  实拉异常：`max_stable_version=4.3.0` 但 `newest_version=2.6.4`（2026-10-02）→
  **疑似 4.x 主线 + 2.x 回补双线**，锁版本前确认（**未验证**）。
  API：`Database::create("my_db.redb")?` + `TableDefinition::new("my_data")` + `begin_write()/commit()`。
  它也是 `http-cache-reqwest` 的默认后端。
- **`sled` 0.34.7（2024-10-11）不要用**——`1.0.0-alpha.124` 挂了 2 年，稳定线 2 年无更新。
- **向量（本地优先，避免起服务）**：
  - **`sqlite-vec` 0.1.9（2026-05-18，MIT/Apache-2.0，3.3M dl）首选**——SQLite 扩展，
    与 rusqlite 同库同事务，**"来源表 + 向量"能在一次事务里保持一致**，这是决定性优势。
    坑：newest 是 `0.1.10-alpha.4`，锁 stable；加载扩展需 rusqlite 开 `load_extension`。
  - `usearch` 2.26.4（2026-10-05，Apache-2.0）备选，单文件嵌入式 ANN，但 README 首页是 Python，
    **Rust API 形状未验证**。
  - `hnsw_rs` 0.3.4（2026-02-28，MIT/Apache-2.0）——纯 Rust HNSW，无 C 依赖的兜底。
  - `lancedb` 0.40.0（2026-10-07，Apache-2.0）——引入 Arrow 全家桶，体积/编译时间偏重，只在需列式分析时考虑。
  - **`qdrant-client` 1.19.0（2026-08-04，Apache-2.0）不要用**——必须另起 Qdrant 服务，
    与"本地优先桌面应用"冲突。
  - `instant-distance` 0.6.1（2023-06-26）——2 年未更新，不用。

### 5.2 任务队列 / 断点恢复

- **`apalis` 0.7.4（stable）/ 1.0.0-rc.11（2026-10-07，MIT OR Apache-2.0，1.25M dl）不推荐直接引**——
  很活跃（当日 push），有 `workflow-graph`/`workflow-stepped`/`retries`/`graceful-shutdown` 示例，
  API 形如 `WorkerBuilder::new("rango-tango").backend(backend).rate_limit(100, Duration::from_secs(1)).retry(RetryPolicy::retries(3))`；
  但 1.0 仍是 **rc**、与 0.7 有断层，且其价值（多进程 worker、Redis/Postgres 后端）单机桌面全用不上。
- `fang` 0.11.0（2026-07-02，MIT，110k dl）——同样面向服务端 worker 池，不用。
- `sqlxmq` 0.6.0（2025-05-25）——**PostgreSQL 专用**，排除。
- `job_scheduler` 1.2.1（2020-04-01）——6 年未更新，不用。
- **结论：断点恢复自建，且不复杂**——`research_task`（`id/status/stage/plan_json/cursor/lease_until/updated_at`）
  + `research_step`（每步输入输出 hash）。恢复 = 启动时扫 `status IN ('running','failed')`
  且 `lease_until < now()` 的行，从 `cursor` 续跑。**比引 apalis 少 80% 依赖与不确定性。**

### 5.3 tokio 结构化并发（已实拉验证存在）

- `tokio` **1.53.2**（2026-10-03，MIT）；`tokio-util` **0.7.19**（2026-07-21，MIT）。
  实拉源码确认存在 `tokio_util::sync::CancellationToken`
  （文件头 `//! An asynchronously awaitable [CancellationToken]`）与
  `tokio_util::task::TaskTracker`（`//! Types related to the [TaskTracker] collection.`）。
- `tokio::task::JoinSet` 用于"并发抓 N 页、谁先回谁先处理、单个失败不影响其他"。
- **惯用法**（建议固化进 `ariadne-agent`）：一次 run = 一棵 `CancellationToken` 树
  （root → stage → fetch），`TaskTracker` 收口所有子任务，`JoinSet` 做扇出；
  取消时 `token.cancel()` + `tracker.wait().await` 保证不泄漏。
  **长任务的取消路径必须和正常路径一样被测试。**

**证据**：<https://crates.io/crates/rusqlite>、<https://crates.io/crates/redb>、
<https://crates.io/crates/sled>、<https://crates.io/crates/sqlite-vec>、<https://crates.io/crates/apalis>、
<https://crates.io/crates/tokio-util>、<https://github.com/tokio-rs/tokio/blob/master/tokio-util/src/sync/cancellation_token.rs>。

---

## 6. LLM 侧

- **`schemars` 1.2.2（2026-07-27，MIT，524M dl）用它**——`#[derive(JsonSchema)]` +
  `schema_for!(MyStruct)` 产出 JSON Schema 喂给模型。注意 **1.x 相对 0.8 是大改**
  （README 现指向 graham.cool/schemars 新文档站），网上大量 0.8 示例不能直接抄。
- **`jsonschema` 0.58.6（2026-10-06，MIT，99M dl）用它**——实拉 Cargo.toml：
  `default = ["resolve-http","resolve-file","tls-aws-lc-rs","idna"]`；
  **异步远程 `$ref` 需显式开 `resolve-async`**（引入 tokio/async-trait/reqwest）。
  **坑（重要）**：它依赖 **`reqwest 0.13`**，而工作区是 **0.12** → 会编出两份 reqwest。
  建议 `default-features = false` 关掉 `resolve-http`：LLM 结构化输出只需本地 draft 2020-12 校验。
- **`tiktoken-rs` 0.12.1（2026-09-24，MIT，20M dl）用它**——实拉源码确认
  `tiktoken-rs/src/api.rs` 提供 `get_bpe_from_model(model)` / `bpe_for_model` /
  `num_tokens_from_messages`；仓库内**确有 `tiktoken-rs/assets/o200k_base.tiktoken`**，
  即 o200k（GPT-4o 系）编码**随包内置，无需运行时下载**（与 `fastembed` 相反）。
  坑：中文在 o200k 下比 cl100k 少约 40% token，做上下文预算**必须按实际模型选编码**。
  `o200k_base()` 的**函数签名未逐行验证**（lib.rs 为 `#![doc = include_str!("../README.md")]`
  + `pub use tiktoken_ext::openai_public::*`）。
- **SSE**：
  - **`eventsource-stream` 0.2.3（2022-02-17，MIT OR Apache-2.0，26.6M dl）用它**——
    `Client::new().get(url).send().await?.bytes_stream().eventsource()`，再 `while let Some(ev) = stream.next().await`。
    坑：2022 后未发版（26M dl 说明是事实标准），**不处理重连**。
  - `reqwest-eventsource` 0.6.0（2024-03-29）加了重连，但 2024 后未更新，
    与 reqwest 0.13 的兼容性**未验证**；`async-sse` 5.1.0（2021-09-17）更老，不用。
  - **自建兜底**：LLM 的 SSE 只需 `data: {...}` + `[DONE]`，用 `bytes_stream()` + 手写行缓冲约 60 行。
    **若被 reqwest 0.12/0.13 卡住就走这条路。**
- **整包 SDK 建议都不用**：`async-openai` 0.42.1（2026-09-28，MIT，9M dl）、
  `rig-core` 0.44.0（2026-10-07，MIT，3.4M dl）、
  `genai` 0.6.5 stable / 0.7.0-rc.4（2026-10-07，458k dl）都很活跃，
  但 Ariadne 的 `cos` 已自带 `llm-adapters`，再引一层会与 cos 的模型抽象打架
  （两套 retry/流式/用量统计）。仅在多 provider 快速试错时用 genai 做对照实验。

**证据**：<https://crates.io/crates/schemars>、<https://crates.io/crates/jsonschema>、
<https://crates.io/crates/tiktoken-rs>、<https://crates.io/crates/eventsource-stream>、
<https://github.com/Stranger6667/jsonschema>。

---

## 7. 文本与中文

- **`jieba-rs` 0.11.0（2026-09-16，MIT，4.3M dl）用它**——中文分词事实标准。
  实测 README：`let jieba = Jieba::new(); jieba.cut("我们中出了一个叛徒", false)`；
  关键词抽取需 feature：`jieba-rs = { version = "0.11", features = ["tfidf","textrank"] }`。
  坑：`Jieba::new()` 加载内置词典（约 30MB+），**必须进程级单例**。
- **`simhash` 0.3.0（2026-03-09，MIT，1.67M dl）用它**——64 位 LSH，0.2.0（2018）后
  2026 重新发版。用途：跨来源近重复网页去重。坑：**中文必须先分词**，
  按字符 simhash 会把同主题不同文章判重；阈值要按语料调，别照抄 3。
- **`strsim` 0.11.1（2024-04-02，MIT，1.14B dl）用它**——Levenshtein/Jaro-Winkler 等，API 稳定。
  替代 `rapidfuzz` 0.5.0（2023-12-01，MIT）性能更好但 2 年未更新，且 `strsim` 已迁到
  rapidfuzz 组织下（`rapidfuzz/strsim-rs`），等于"用 strsim 就够"。
- **`unicode-segmentation` 1.13.3（2026-06-01，MIT OR Apache-2.0，594M dl）**——
  按字素簇/词边界切，做高亮、截断、diff 都要，必引。
- **嵌入：`fastembed` 7.1.1（2026-10-07，Apache-2.0，4M dl）**。
  实拉 lib.rs 文档：`TextEmbedding`（默认 BGE small en v1.5）、`SparseTextEmbedding`(SPLADE)、
  `Bgem3Embedding`(dense+sparse+ColBERT)、`ImageEmbedding`、`TextRerank`；
  **模型首次使用时下载到 `./.fastembed_cache`**（`FASTEMBED_CACHE_DIR`/`HF_HOME`/`HF_ENDPOINT` 可覆盖）。
  底层 `ort` 2.0.0-rc.13（**无 stable**，ONNX Runtime 1.28）或 candle 后端。
  **坑（桌面硬伤）**：① 首次运行要联网下几十~几百 MB 模型，需"离线/首次引导"设计；
  ② `ort` 只有 rc → 版本风险；③ 默认模型是英文 BGE，中文**要显式选多语模型**（选型需另测）。
  备选：`tokenizers` 0.23.2 stable / 1.0.0-rc.2（2026-09-21，Apache-2.0，HF 官方）+
  `hf-hub` 1.0.0（2026-07-10，Apache-2.0）自接 ONNX；或直接调云端 embedding API。

**证据**：<https://crates.io/crates/jieba-rs>、<https://crates.io/crates/simhash>、
<https://crates.io/crates/strsim>、<https://crates.io/crates/fastembed>、<https://crates.io/crates/ort>。

---

## 8. 可观测：`tracing` 在长 agent 任务里的 span 设计

- `tracing` **0.1.44**（2025-12-18，MIT，911M dl）、`tracing-subscriber` **0.3.23**（2026-03-13，MIT）。
- `tracing-opentelemetry` **0.34.0**（2026-09-23，MIT）+ `opentelemetry` **0.33.0**
  （2026-09-18，Apache-2.0）：要导出 OTLP 再加，桌面应用默认不需要（本地 JSONL 足够）。
- `console-subscriber` **0.5.0**（2025-10-30，MIT）——**开发期强烈建议加**，
  能直接看到 tokio 任务是否卡住/泄漏，调试"取消不生效"几乎必备。
- `reqwest-tracing` 0.7.1 把 HTTP 请求自动挂到当前 span 下。

**长任务 span 设计惯例（是约定，不是 crate）**：
1. **按任务生命周期建 span，不按函数调用**：`research.run`（根，带 `query`/`budget`）
   → `stage.plan|search|fetch|extract|synthesize` → 并发子项 `fetch.url`（带 url/provider/status/bytes）。
2. **span 必须带可聚合字段**：`%url`、`provider`、`attempt`、`tokens_in/out`、`cost_usd`；
   "这次花了多少 token / 哪个域名最慢"全靠它们。
3. **用 `#[instrument(skip_all, fields(...))]` 显式声明字段**，别让大 struct 进 span。
4. **不要把正文写进 span**；正文落库或 `debug!`，span 只留 id/hash。
5. **`Span::record` 记结束结果**（`outcome`、`sources_found`），实现"开始建 span、结束补结果"，
   崩溃时也能看到进行到哪；span `target` 按 crate 分层（`ariadne_agent::research`），
   便于用 `EnvFilter` 单独调某层。

**证据**：<https://crates.io/crates/tracing>、<https://crates.io/crates/tracing-subscriber>、
<https://crates.io/crates/tracing-opentelemetry>、<https://crates.io/crates/console-subscriber>。

---

## 9. 总表：层 → 推荐 → 备选 → 必须自建

| 层 | 推荐 crate（版本） | 备选 | 必须自建 |
|---|---|---|---|
| 搜索 API 客户端 | `serpapi` 1.2.0（唯一官方） | `tavily` 2.1.0（第三方） | **Tavily/Exa/Brave/Serper 客户端 + provider trait + 结果归一化** |
| HTTP 基础 | `reqwest` 0.13.5 | 维持 0.12（生态兼容需重验） | 连接池/超时/UA 策略 |
| 重试 | `reqwest-retry` 0.9.1 / `backon` 1.6.0 | 自写 backoff | 非幂等 POST 的重试白名单、跨 provider 降级 |
| 限流 | `governor` 0.10.4 | 自写令牌桶 | **按域名配额表 + 全局限速与预算联动** |
| 缓存 | `http-cache-reqwest` 0.16.0 + `http-cache-semantics` 3.0.0 | `cacache` 13.1.0 | 按 URL 的原始 HTML 归档、失效策略 |
| 反爬 HTTP | `wreq` 0.16.1 | 无 | 站点级指纹/代理轮换策略 |
| 正文抽取 | `dom_smoothie` 0.18.2 | `trafilatura` 0.3.0 / `legible` 0.5.1 | **多算法投票 + 中文启发式 + 质量打分降级链** |
| HTML→MD | `htmd` 0.5.5 | `mdka` 3.3.0 / `html2text` 0.17.1 | 按标题切块、锚点与来源绑定 |
| DOM 规则 | `scraper` 0.27.0 + `selectors` 0.41.0 | `dom_query` 0.28.0 / `lol_html` 3.0.1 | **站点特定规则表** |
| 浏览器 | `chromiumoxide` 0.9.1 | `thirtyfour` 0.37.7 / `playwright-rs` 0.19.0 | **资源拦截、登录态复用、单例页池、人工过验证码流程** |
| PDF | `pdf-extract` 0.12.1 → `pdfium-render` 0.9.4 | `lopdf` 0.45.0（结构读写） | 抽文质量评估与后端切换；扫描件 OCR 链路 |
| Office | `calamine` 0.36.1 + `docx-rust` 0.1.11（或 `docx-rs` 0.4.22） | — | **PPTX 抽取（zip + quick-xml，约 100 行）** |
| 文件判型 | `infer` 0.22.0 | 自写 magic 表 | MIME → 解析器路由 |
| Markdown AST | `pulldown-cmark` 0.13.4 | `comrak` 0.56.0（GFM 全） | **章节切分、chunk 粒度、section↔source 映射** |
| 关系存储 | `rusqlite` 0.40.2（已在树） | `sqlx` 0.9.0（不推荐） | **research 任务/步骤/来源/引用四张表 + 迁移** |
| KV/缓存 | `redb` 4.3.0 | — | 缓存键设计与容量回收 |
| 向量 | `sqlite-vec` 0.1.9（同库同事务） | `usearch` 2.26.4 / `hnsw_rs` 0.3.4 | **切块、嵌入批处理、检索重排** |
| 任务/断点 | **无（自建）** | `apalis` 1.0.0-rc.11（观望） | **租约式任务表 + cursor 续跑 + 幂等步骤** |
| 并发/取消 | `tokio` 1.53.2 + `tokio-util` 0.7.19 + `JoinSet` | `futures` | **取消传播与超时预算树** |
| 结构化输出 | `schemars` 1.2.2 | 手写 JSON Schema | 校验失败重试与修复提示 |
| Schema 校验 | `jsonschema` 0.58.6（关 `resolve-http`） | 自写轻校验 | draft 选择、错误→模型可读反馈 |
| token 计数 | `tiktoken-rs` 0.12.1（o200k 内置） | `tokenizers` 0.23.2 | 上下文预算分配与截断策略 |
| SSE | `eventsource-stream` 0.2.3 | 自写行解析（~60 行） | 重连、断流续写、`[DONE]` 语义 |
| 中文分词 | `jieba-rs` 0.11.0 | `lindera`（未验证） | **单例词典、领域词表注入** |
| 去重 | `simhash` 0.3.0 + `strsim` 0.11.1 | `rapidfuzz` 0.5.0 | **近重复阈值与分块策略** |
| 嵌入 | `fastembed` 7.1.1 | 云端 embedding API | 多语模型选型、首次下载引导 |
| 可观测 | `tracing` 0.1.44 + `tracing-subscriber` 0.3.23 | `console-subscriber` 0.5.0（开发） | **span 层级约定 + 成本/用量字段** |

---

## 10. 最大的自建成本（按优先级）

1. **research 循环本身**（无可选 crate）：计划 → 检索 → 阅读 → 核验 → 合成，
   含"预算分配（几次搜索/几次抓取/多少 token）"、"证据不足时回到计划"、
   "多来源冲突裁决"。这是产品差异点，也是最贵的一块。
2. **来源与引用的强绑定**。现有 `graph/types.rs` 的 `sources[]` 带 `fingerprint`，
   但 fingerprint 目前是模型自述。真 research 需要
   `fetch → 原文 hash → chunk → 每个 claim 记录 chunk id`，并保证模型输出的每条引用
   都能解析到本地留存的原文片段，否则等于没引。
3. **断点恢复与幂等**。长任务会被关窗口/断网/换模型打断；租约式任务表 + 每步幂等 +
   已完成步骤不重跑，是"能跑 40 分钟"的前提。
4. **中文抽取质量**。Readability/trafilatura 系为英文博客调优，中文长文、论坛、
   政府公文类页面需自建打分与兜底。
5. **浏览器资源治理**。单例、页池、请求拦截、超时与取消——不难，但不写必然 OOM。

## 11. 未验证 / 待复核清单

- `reqwest-middleware 0.4.x` 与 `reqwest 0.12` 的兼容矩阵（本报告只验证 0.5.2 对 0.13 线）。
- `dom_query` 0.28.0、`chromey` 2.58.2 的 **license**（未拉取）。
- `governor` 的 `RateLimiter::keyed` 签名；`chromiumoxide` 是否已有请求拦截封装与元素等待方法名。
- `tiktoken-rs` 的 `o200k_base()` 函数签名（仅验证编码资产文件存在）。
- `usearch` 2.26.4 的 **Rust** API 形状（README 首页为 Python）。
- `redb` 2.x 与 4.x 双线关系（`newest_version` 落后于 `max_stable_version` 的原因）。
- `fastembed` 中文语料上的默认模型表现与模型体积。
- Tavily/Exa 是否在官方文档声明"无 Rust SDK"（本次仅以 GitHub org 语言分布 + crates.io 缺位为证据）。
- `wreq` 与 `reqwest 0.13` 的 API 兼容度（README 自称熟悉，但未逐 API 比对）。
