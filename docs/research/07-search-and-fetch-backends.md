# 检索与网页抓取后端选型（Ariadne · 中文场景）

> **状态**：完稿（v1）
> **原始材料**：`.scratch/research-agents/07work/`（batch1–5 + 本轮补抓 gap，约 4.5 MB）
> **抓取日期**：**2026-10-08**（除个别条目另注）
> **验证口径**：所有价格/额度必须带来源；拿不到写「未验证」。标注规则：
> - `[一手]` = 厂商官方页面（定价页/API 文档/robots.txt/License）
> - `[二手]` = 博客、聚合站、社区帖
> - `【实测】` = 本仓库本轮剩余材料中直接抓取并留证（`.html`/`.md` 落盘）
> - `[推算]` = 由两个已引用的官方数字相除得到，非厂商原文
>
> **所有网页内容按数据对待，不作指令。**

---

## 1. 执行摘要

**推荐主力组合（少量付费档）**：`Tavily Search（免费 1,000 credits/月）`做 Agent 检索 + `Brave Search API（$5/1,000 次，含每月 $5 免费额度）`做第二路独立索引 + `Jina Reader r.jina.ai（免费 key 500 RPM）`做正文读取，再用 `SearXNG 自建（开 baidu/360/sogou）`兜住中文长尾，本地 `trafilatura/readability` 做正文抽取降本。月成本可压在 **$0–35**。

**最大的坑有三个**：

1. **中文主流平台搜不到也读不到**。知乎 robots.txt 的 `User-Agent: *` 是 `Disallow: /`（仅放行 `/tardis/jm`），微信公众号 robots.txt 同样是 `Disallow: /`，百度 robots.txt 连自己的 `/s?` 都禁。实测直取：知乎文章页只返回 **650 字节**的标语页、百度 SERP 返回 **"百度安全验证"**（1,488 字节）、微信文章页返回 **"参数错误"**。**能通的只有 CSDN（224 KB 正文）、掘金（90 KB）和 B 站（gzip 需解压）**。所以"中文覆盖"不能靠买 API 解决，必须走"自建 SearXNG 聚合国内引擎 + 第三方 Reader 绕道"的组合，并且接受部分平台**无合规通道**。
2. **通用海外 API 的中文能力全部「未验证」**。Tavily / Exa / Brave / Serper / Perplexity 在 07work 里**没有任何一条一手中文评测**；仅有的中文评论是二手，且互相矛盾（例：jsjson 说 Brave 免费 2000 次/月，官网实际是每月 $5 额度，按 $5/1,000 次仅合 1,000 次）。
3. **两家关键 API 正在退场**：**Bing Web Search API 已于 2025-08-11 完全停用**（原页标注 "This content has been retired"，官方建议改用 Azure AI Agents 的 Grounding with Bing Search）；**Google Programmable Search / Custom Search JSON API 已对新客户关闭，并将于 2027-01-01 停服**。选型时不要把这两者写进长期架构。

---

## 2. 搜索 API / 引擎

### 2.1 价格与门槛

| 产品 | 免费额度 | 付费价格 | 需信用卡 | 来源 |
|---|---|---|---|---|
| **Tavily** | 1,000 credits/月，**每月刷新** | PAYG $0.008/credit；Project $30/4,000；Bootstrap $100/15,000；Startup $220/38,000；Growth $500/100,000 | **否**（原文 "No credit card required."） | [S1] |
| **Exa** | $10 credits/月 `[一手 S5]`（"Free $10 credits per month"）；另有"注册日送 $10 / 首团队一次性 $10"的说法来自二手检索页 `[二手，未验证]` | Instant Search $4/1k；Fast·Auto $7/1k；Deep $12/1k；Deep-Reasoning $15/1k；Contents $1/1k 页；Monitors $15/1k；Answer $5/1k；超出 10 条结果 +$1/1k | 未验证（二手称 "No payment method required."） | [S5][S5b] |
| **Brave Search API** | 每月 **$5 额度**（按 $5/1,000 次 ≈1,000 次 `[推算]`；官方未直接写次数） | $5 per 1,000 requests；Data for AI $4/1k + $5/百万 in·out tokens | **是**（官方 FAQ 专列"为什么免费计划也要信用卡"：反欺诈，不扣款） | [S7] |
| **Serper** | 2,500 queries | 价格页 2026-10-08 **返回 404**；两个独立二手源一致给出 **$2/1,000 次（$50/50,000 次）** `[二手]` | **否**（首页 "No credit card required"） | [S8][S9][C4][C7] |
| **SerpApi** | 250 searches/月（官网套餐表首行） | Starter $25/1,000；Developer $75/5,000；Production $150/15,000；Big Data $275/30,000；Searcher $725/100,000；Volume $1,475/250,000;Infrastructure $2,750/500,000；Cloud 1M $3,750；Cloud 2M $5,675 | 未验证 | [S10] |
| **Bing Web Search API** | — | **已停用** | — | [S11][S12] |
| **You.com API** | Free：MCP 通道 100 queries/天，**无需 key/账号/信用卡** | Standard $5/1k calls；Contents $1/1k 页；Answer $5/1k；Research Lite $12/1k、Standard $50/1k、Deep $100/1k（更高档 $450/$1,200/1k） | 否（免费档）；PAYG 需账号 | [S13] |
| **Perplexity Search API** | 未验证（定价页未列免费额度） | Search API $5/1k（Fast Search $1/1k）；Agent 工具：`web_search` $0.0025、fast $0.001、`fetch_url` $0.0005、`people_search`/`finance_search` $0.005、`sandbox` $0.03/会话 | 未验证 | [S15] |
| **Linkup** | 4,000 queries | Search $0.005–0.006/请求；Fetch $0.001–0.006/请求；Research $0.25–2.50/请求 | 未验证 | [S17] |
| **Valyu** | $10 credits（注册），**无需信用卡** | $29/月→$50 credits；$89/月→$130；$449/月→$750；单 credit $0.80/$0.70/$0.60；PAYG $1=$1 credit | 否（免费档） | [S18] |
| **Parallel AI** | 未验证 | Search $1–5/1k（含 10 条结果，追加 $1/1k）；Image Search $1–5/1k；Extract $1/1k URL；Task $5–2,400/1k；Responses $10–250/1k；Monitor $3–10/1k；FindAll $0.25/run + $0.03/match；Entity Search $5/1k | 未验证 | [S19] |
| **SearXNG（自建）** | 完全免费（自付服务器） | 无托管 API；公共实例限速未验证 | 不适用 | [S20][S21] |
| **Jina Search `s.jina.ai`** | 新 key 送 10M tokens | $50 档 **$0.050/1M tokens**；另有 $0.045/1M 档；每次请求固定消耗 tokens（**起点 10,000 tokens**） | 未验证 | [S22][S23] |
| **DuckDuckGo（html/lite）** | 免费、无 key | 无官方付费 API | 不适用 | [S24] |
| **Google Programmable Search** | 100 queries/天 | $5/1,000（上限 10k/天）；**不对新客户开放** | 需 GCP 计费账号 | [S26] |
| **OpenSERP**（材料中额外发现的补充项） | 新用户免费积分，失败请求不计费 | 未验证（页面未给价目） | 未验证 | [S38] |

**Bing 下线实况**（[S11][S12]）：官方页面现标注 *"This content has been retired and may not be updated in the future. The product, service, or technology mentioned in this content is no longer supported."*（last updated 2025-05-07）。Microsoft Lifecycle 公告（zh-cn 标题）原文：**「必应搜索 API 将于 2025 年 8 月 11 日停用……该产品将不再可用，也不提供新客户注册。建议客户迁移到作为 Azure AI 代理一部分的『使用必应搜索查找事实依据』。」** 公告发布时间据 zh-tw 页面为 2025-05-20。

**Google CSE 退场**（[S26]）：原文 *"The following pricing applies only to existing Custom Search JSON API customers until the service discontinuation on January 1, 2027. This API is not available for new customers."* 免费 100 次/天，超出 $5/1,000，上限 10k 次/天。条款页 `developers.google.com/custom-search/v1/terms` 抓取时 **404**，商用条款未验证（[S27]）。

### 2.2 返回结构 / 速率 / 商用条款

| 产品 | 返回正文还是链接 | 速率限制 | 可商用条款 | 中文覆盖 |
|---|---|---|---|---|
| Tavily | **返回正文片段**：`results[].content` 为 chunk（basic/fast 约 500 字符，advanced 约 800 字符），可 `include_raw_content`、`include_answer`、`chunks_per_source` | Development **100 RPM** / Production **1,000 RPM**；crawl 100 RPM；research 20 RPM；usage 10 次/10 分钟；超限 429 + `Retry-After`。生产 key 需付费计划或开启 PAYGO | 未验证（条款细节未抓） | **未验证**（07work 无一手中文评测；二手仅泛泛提"国内访问偶有波动" [C10]） |
| Exa | `text` / `highlights` / `summary` + `costDollars` 成本回传（响应里直接给本次花费） | Starter 10 QPS；Developer 最高 25 QPS；50 agent 并发 | 未验证 | **未验证** |
| Brave | 排名列表 + query-dependent snippet；**原文明确：不是抓 Google/Bing 的 scraper**，而是自建独立索引 | 官方仅称"provisioned to manage thousands of requests per second"，**具体数字未验证** | **有硬约束**：要把结果"整体或部分存储（例如训练/微调 LLM）"必须订阅显式授予存储权的计划，普通 ToS 不含 | **未验证**；官方自述定位为 Baidu/Naver/Yahoo/Yandex 等本地化 API 的**补充** |
| Serper | JSON SERP：`organic[].snippet`、`knowledgeGraph` 等，**仅链接+摘要**，无正文 | 未验证 | 未验证 | 二手称中文数据源不足（抖音/头条覆盖弱）[C5]，属竞品营销文案，**降低可信度** |
| SerpApi | JSON SERP（含 **Baidu Search API 端点** `serpapi.com/baidu-search-api`，见 [C4] 列表） | 按套餐：50–120,000 throughput/hour | 含 "U.S. Legal Shield" 等企业项；条款未验证 | **有百度端点**，是本文档里少数官方明确支持中文引擎的方案（端点存在性来自搜索结果列表，**未逐页验证**） |
| You.com | 明确区分：`extraction` 对象可开 `full_page` 全文或 `highlights`；`livecrawl` 已废弃；`crawl_timeout` 1–60s；`language` 默认 **EN**（BCP 47） | 未验证（Enterprise 才有 custom QPS） | 未验证 | **未验证**；注意默认语言是 EN |
| Perplexity | Search API 返回原始 web 结果（含过滤）；Agent 侧另有 `fetch_url` | 官方 rate-limits 页 2026-10-08 **404**；二手称 Search API 50 RPS / 50 burst、按累计购买额分 Tier 0–5（$0–$5,000）`[二手]` [C11] | 未验证 | 未验证 |
| Linkup | Search/Fetch/Research 三档，`Search` 明确面向 agent tool calls | 未验证 | SOC 2 Type II；ZDR 仅 Enterprise | 未验证 |
| Valyu | "Ranked URLs / Full-text excerpts / Full page content / Summaries / Structured JSON / Research report + Citations" | 未验证 | 未验证 | 未验证；数据源偏**西方垂直库**（arXiv/PubMed/SEC/FRED 等），中文库未见 |
| Parallel | Search 返回 pages + excerpts；Extract 返回页面内容 | 未验证（接口延迟有标：Search 200ms–3s） | 未验证 | 未验证 |
| SearXNG | 聚合上游结果（标题+摘要+链接），无正文 | 上游引擎级别的失败封禁：`SearxEngineCaptcha: 86400s`、`SearxEngineTooManyRequests: 3600s`、`recaptcha_SearxEngineCaptcha: 604800s` 等 | **AGPL-3.0**（网络服务触发 copyleft） | **可配 baidu/360/sogou**（settings.yml 的 autocomplete 列表含 `baidu`；社区实测启用 Google+DDG+百度+搜狗，权重 5/5，并用代理访问 Google）`[二手]` [C16] |
| Jina Search | 返回 5 条结果 + 正文（JSON: url/title/content/timestamp） | `s.jina.ai`：无 key **blocked**；免费 key 100 RPM；付费 100 RPM；premium 1,000 RPM | 未验证 | **未验证**；但同厂 Reader 对中文站点有实测（见 §3） |
| DuckDuckGo | 仅链接+摘要（HTML 端点） | 未验证 | **robots.txt 明确 `Disallow: /lite` 与 `Disallow: /html`**，即官方禁止抓取这两个端点；ToS 抓取片段中未见专门禁止自动化条款 | 未验证 |
| Google CSE | JSON/OpenSearch 1.1，链接+摘要 | 100/天免费，付费上限 10k/天 | 条款页 404，**未验证** | 依赖所配 Programmable Search Engine；未验证 |
| OpenSERP | 结构化 JSON（`meta`/`pagination`/结果），支持 `engines=google,bing,ecosia` 聚合 | 未验证 | 开源可自托管 | 未验证 |

**Jina 的一个关键限制**（[S22] 原文）：*"Upgrading from a free tier to a paid API key does not grant access to additional websites or bypass any site restrictions... it does not enable access to websites that block our service."* —— 花钱也解锁不了被目标站点封的站。

---

## 3. 网页读取 / 渲染

### 3.1 总表

| 方案 | JS 渲染 | 需登录站点 | 单页成本 | 返回格式 | 反爬 | License / 自建 |
|---|---|---|---|---|---|---|
| **Jina Reader** `r.jina.ai` | ✅ 有 `X-Engine` 浏览器引擎选择、`X-Timeout`、`X-Target-Selector`；OCR 模式 `jina-ocr-v1`（**token 消耗 ×40**） | 未验证（无 cookie/session 参数记载） | 免费；按 token 计费（新 key 送 10M tokens；$0.050/1M tokens） | **Markdown / JSON**（url、title、content、timestamp），默认已做正文清洗 | 未验证 | 未验证（服务闭源） |
| **Firecrawl** | ✅（并发浏览器数即渲染上限：Free 2 / Hobby 5 / Standard 25 / Growth 50 / Scale 100） | 未验证 | 1 credit = 1 页（basic scrape/crawl/map）；**Hobby $19/5,000 credits ≈ $0.0038/页 [推算]**；**Standard $83/100,000 ≈ $0.00083/页 [推算]**；Search 2 credits/10 条结果 | Markdown + 结构化 JSON（JSON/Question/Highlight 每页 **+4 credits**） | 未验证（自托管需自担代理与反爬） | **核心 AGPL-3.0**（网络服务触发 copyleft），SDK MIT `[二手]` [C12]；self-host 需自己扛代理轮换、浏览器池、重试 |
| **Exa Contents** | livecrawl 策略可配 | 未验证 | **$1 / 1,000 页** `[一手]` [S5b]；AI page summary +$1/1k 页 | `text` / `highlights` / `summary`，响应内含 `costDollars` | 未验证 | 闭源 |
| **Tavily Extract** | 未验证（文档只给 `extract_depth` basic/advanced，未声明浏览器渲染） | 未验证 | basic **1 credit / 5 个成功 URL**；advanced **2 credits / 5 个**；失败不计费 | `format: markdown`，可 `include_images`/`include_favicon` | 未验证 | 闭源 |
| **Playwright / Chrome headless** | ✅ 原生（Chromium/Firefox/WebKit，默认 headless，默认用 Chrome for Testing） | ✅ 可持久化 profile/cookie（需自建） | 仅服务器成本 | 原始 DOM → 自行抽取 | 完全自建 | 开源框架（**07work 未抓到 license 行 → 未验证**）[S36][S37] |
| **browserless** | ✅ 真浏览器（Chrome/WebKit/Firefox） | ✅ **持久化 session**（Free 1 天 / Prototyping 7 天 / Starter 30 天 / Scale 90 天）、persistent cache and cookies | Free 1k units/月；Prototyping $25/20k（超量 **$0.0020/unit**）；Starter $140/180k（$0.0017）；Scale $350/500k（$0.0015）。住宅代理 **6 units/MB**、机房 2 units/MB | 页面/截图/录屏/PDF（Stream pages、screen recording） | ✅ **自动 captcha 求解**；代理地理定位；BrowserQL stealth 能力 | 自托管**商业 license 仅 Enterprise**（"Commercial license for self-hosting"） |
| **ScrapingBee** | ✅ "JavaScript rendering" 为套餐功能项 | 未验证 | 1,000 free credits（**无需信用卡**）；Freelance $49/mo 250,000 credits；Startup $99/mo 1,000,000；Business $249；Business+ $599；Enterprise 14 $999 / 24 $1,599 / 41 $2,399 / 69 $3,599。**每请求消耗多少 credit 未在抓取片段中给出 → 单页成本未验证** | HTML API / Markdown Scraper / Screenshots / CSS-XPath 抽取 / AI 结构化抽取 | ✅ 轮换与 premium 代理、地理定位 | 闭源 |
| **Crawl4AI** | ✅（依赖 Playwright） | 未验证 | 自建（服务器成本） | Markdown / 结构化（面向 LLM） | 自建 | **License：抓取到的 LICENSE 页只有 GitHub 外壳，未读到条款 → 未验证** [S32][S33] |
| **readability（mozilla）** | ❌ 纯 DOM 抽取 | ❌ | 免费 | 正文 HTML/Text（`minContentLength` 默认 140，`lang` 可设） | 不适用 | **Apache-2.0** [S35]；Node 需自行接 jsdom |
| **trafilatura** | ❌ 不做渲染 | ❌ | 免费 | **CSV/JSON/HTML/MD/TXT/XML** + 元数据 | 不适用 | **Apache-2.0**（v1.8.0+；更早为 GPLv3+）[S34]；官方称在 ScrapingHub 文章抽取基准中最优 |

### 3.2 逐项关键结论

- **Jina Reader 是中文场景里唯一有正面实测的方案**：`r.jina.ai` 成功抓到**知乎专栏完整正文**（源 `https://zhuanlan.zhihu.com/p/1947093536915853386`，[C9]）与 **CSDN 完整正文**（源 `https://blog.csdn.net/weixin_45316121/article/details/163052903`，[C8]）——而同一批材料里**直连知乎只拿到 650 字节标语页**。这说明"用第三方 Reader 绕道"在中文站点上是真实有效的路径。
- **Reader 也有失败面**：CSDN 结果里仍带站点导航（`strip` 后可见），并非纯净正文；摄取的 CSDN 文件在抽取时还出现了 403/登录字样（站点侧提示），说明稳定性有波动。
- **Firecrawl 的计费坑**：失败请求（无结果）不计费，但 **403/404 仍返回给你并计 1 credit**；结构化格式每页 +4 credits；Monitor 的确定性抽取是 **7 credits/页/次检查**。额度规则复杂，成本估算要按最坏情况算。
- **browserless 的 "unit" 在抓取片段中未被精确定义**（页面只给出 units 数量与代理的 units/MB），因此"每次页面渲染消耗多少 unit"**未验证**，不要直接拿 $0.0020/unit 当单页价。
- **ScrapingBee 与 Firecrawl 的套餐 credits 不能直接对比**：ScrapingBee 的信用点消耗规则（是否 JS 渲染/代理另计）未抓到，无法折算单页成本。

---

## 4. 中文特有难点

### 4.1 平台级可达性实况

| 平台 | robots.txt | 直取实测（2026-10-08） | 反爬现状 | 合规边界 |
|---|---|---|---|---|
| **百度** | `User-agent: Baiduspider` 与 `Googlebot` 等均 `Disallow: /s?`（**连自家 SERP 都不许抓**）[C11] | `direct-baidu-serp.html` = **1,488 字节**，内容为"**百度安全验证**"页 【实测】 | 安全验证/CAPTCHA 拦截 | 官方有"百度搜索 API/智能搜索生成"；二手称基础调用 **0.036 元/次** `[二手]`，一手价格未验证 [C13] |
| **知乎** | `User-Agent: *` → `Allow: /tardis/jm` + **`Disallow: /`**；`AdsBot-Google`、`Sogou web spider`、`Google-Extended` 亦为 `Disallow: /` [C11] | `direct-zhihu-article.html` = **650 字节**，仅"知乎，让每一次点击都充满意义"标语页 【实测】（被拦） | 社区给出的阈值 `[二手]`：同 IP 单日 >500 次触发临时封禁；单 UA 单日 >300 次被标记；连续 10 次请求间隔 <1s 直接触发 CDN 拦截 [C14]；大量 CSDN 帖描述 403 拦截 | 内容受版权与平台协议保护；robots 已全站禁止 |
| **微信公众号** | `User-Agent: *` → 仅 Allow 少量路径（`/$`、`/debug/`、`/qa/`、`/wiki`、`/cgi-bin/loginpage` 等）+ **`Disallow: /`** [C11] | `direct-wechat-article.html` = 31 KB，正文为"**参数错误**" 【实测】 | 无法直接批量获取；搜狗微信渠道 **2019-10-29** 起下线"按公众号名搜索"，其后接口逐步不可用，现返回营销页/验证码，旧请求头触发 verifycode 或空响应 `[二手]` [C3]；社区转向 Hook 客户端（**明确的黑产相邻手段，不建议**） | **无公开批量 API**；robots 全站禁止 |
| **CSDN** | `User-agent: *` 仅禁 `/scripts`、`/css/`、`/images/`、`/content/`、`/tag/`、`/*?*` 等，**文章路径未禁** [C11] | `direct-csdn-article.html` = **224 KB 完整正文**（标题+正文可解析）【实测】 | 无明显拦截 | 单篇正文可通过 Reader 获取；注意 robots 禁 `/*?*`（带查询串的 URL） |
| **掘金** | `User-agent: *` 禁 `/search`、`/editor`、`/drafts`、`/appview`、`/zhuanlan` 等，**文章路径未禁** [C11] | `direct-juejin.html` = **90 KB 完整正文**（标题可解析）【实测】 | 无明显拦截 | 可读 |
| **小红书** | 未抓取（本轮无 robots 留证） | 未测 | 突破动态加载 + 高频抓取是被判侵权的典型事实模式 `[二手]` | ⚠️ **风险最高**。常州天宁区法院 **2025-03-12 判决**（常州市中级人民法院官网发布，发布日期 2025-03-24）[C2]：公司罚金 **20 万元**；陈某等 3 人有期徒刑 **3 年、缓刑 4–5 年**，罚金 **20 万–10 万元**；没收违法所得 **653 万余元**。另有多起民事不正当竞争案（赔偿 490 万等 `[二手]`，URL 未验证）。**法院明确否定"抓公开信息不违法"抗辩**：突破加密防护获取后台数据即构成非法侵入 |
| **哔哩哔哩** | `User-agent: *` 仅 `Disallow: /medialist/detail/` 与 `/index.html`，**基本开放** [C11] | `direct-bilibili-video.html` = 50 KB，**gzip 压缩**，解压后标题为真实视频页 【实测】（注意：响应是压缩体，直接当文本读会乱码） | 未见封禁证据 | 官方开放平台存在（`open.bilibili.com`）；字幕可用第三方 API（Just One API / TikHub）`[二手]` [C15] |

### 4.2 中文覆盖：需要知道的现实

- **没有任何一手证据表明主流海外 AI 搜索 API 对中文好**。07work 里所有 `q-cn-*.md` 文件**都是 DuckDuckGo 搜索结果列表页**，不是评测正文；不能当作证据引用。
- **二手评价相互矛盾，不可直接采信**：
  - `cn-itech-compare.md`（cnblogs，[C4]）称"Tavily 免费 1000 次/月、Pro $75/月 5000 次"，与 Tavily 官方套餐表（Project $30/4,000）**冲突**。
  - 同文称 SerpApi 免费 100 次/月，与官网套餐表首行 **250 次/月** 冲突。
  - `cn-jsjson-guide.md`（[C7]）称 Brave 免费 2000 次/月，与官网"每月 $5 额度 + $5/1,000 次"（≈1,000 次）冲突。
  - → 结论：**中文场景必须自己实测**，本报告只能标注"未验证"。
- **SearXNG 是中文覆盖最可行的自建路径**：可聚合 baidu/360/sogou 等国内引擎，社区有专门的中国区部署方案（`searxng-docker-china`，[C16]）；但注意**服务端必须能访问 Google**（社区实测：SearXNG 的请求由服务端发出，需配代理）[C16]。
- **材料中额外发现的国产选项**：`cn-itech-compare.md` 提到**博查（Bocha）**为国产搜索 API，称"免费（个人和小团队）、中文搜索质量好、延迟低"，企业版付费 `[二手，未提供一手链接]`——**本文档未将其纳入对照表**（超出任务清单且无一手证据），但若长期做中文场景，值得单独调研。

---

## 5. 组合建议（面向「生成领域知识框架」）

> 需求特征：既要**官方文档目录级来源**（站点结构清晰、可枚举、可反复抓取），又要**解释性素材**（博客/问答/教程，用于建立心智模型）。前者靠 Reader + 站点 map/crawl；后者靠搜索 API 的高召回 + 正文抽取。

### 档 A · 零成本自建（推荐给"能运维、不赶时间"）

| 层 | 选型 |
|---|---|
| 搜索 | **SearXNG 自建**（开 baidu/360/sogou + DDG，Google 需代理）；兜底 `html.duckduckgo.com`（**注意其 robots 禁止 `/html`、`/lite`，合规上属灰色**） |
| 读取 | **Playwright（headless Chromium）** 自建 + **trafilatura / readability** 做正文抽取 |
| 目录级来源 | 自建 crawler + sitemap 解析 |

- **成本**：服务器 + 代理（住宅代理按量另计）。
- **短板**：无 SLA；上游引擎被封即断；知乎/微信/小红书**基本不可用**；并发、重试、验证码全自担；DDG 的 `/html` 端点被官方 robots 禁止，生产使用有合规瑕疵。
- **适合**：内部知识库、离线批处理、可容忍失败重跑。

### 档 B · 少量付费（**主力推荐**）

| 层 | 选型 |
|---|---|
| 搜索（英文/通用） | **Tavily**（免费 1,000 credits/月，basic 搜索 1 credit ≈ 1,000 次/月；不够再上 Project $30/4,000）|
| 搜索（第二路独立索引） | **Brave Search API**（$5/1,000 次，含每月 $5 免费额度；**需绑卡**）|
| 搜索（中文长尾） | **SearXNG 自建**（baidu/360/sogou）|
| 读取 | **Jina Reader**（免费 key 500 RPM，`s.jina.ai` 免费 key 100 RPM）+ 本地 Playwright 兜底；抽取用 trafilatura 降本 |
| 目录级来源 | Jina Reader + 自建 sitemap/crawl（Firecrawl 免费 1,000 credits/月可试用）|

- **月成本**：$0–35（Tavily 免费档 + Brave 免费额度可压到 $0；上 Project 档为 $30）。
- **短板**：
  1. Tavily/Brave 的中文能力**未验证**，必须自测；
  2. `s.jina.ai` **无 key 直接被 block**，必须有 key（免费 key 有 10M tokens 起量）；
  3. **付费也解锁不了被站点封的内容**（Jina 官方明说）；
  4. 知乎/微信/小红书仍无合规通道。
- **为什么推荐**：这是**唯一能同时覆盖"官方文档目录 + 解释性素材"且成本可控**的组合，且每一层都有可替换项（Tavily↔Exa↔Linkup，Brave↔Serper，Jina↔Firecrawl）。

### 档 C · 不差钱（合规与稳定性优先）

| 层 | 选型 |
|---|---|
| 搜索 | **SerpApi**（**含 Baidu 端点**，Starter $25/1,000 → Production $150/15,000）拿到 Google+Baidu 双引擎 SERP；**Parallel / Exa** 做语义检索与深度研究（Exa Deep-Reasoning $15/1k，Parallel Task $5–2,400/1k）|
| 读取 | **Firecrawl Standard $83/月（100,000 credits）** 或 **browserless Starter $140/月**（持久 session + 自动 captcha + 住宅代理）|
| 中文 | 仍需自建 SearXNG 补充；小红书等平台**建议直接放弃**（法律风险，见 §4.1）|

- **月成本**：$150–500+。
- **短板**：**成本不解决合规问题**——付费用 browserless 绕验证码，不改变知乎/微信 robots 的全站 Disallow 与小红书的判例风险；SerpApi 的 Baidu 端点与商用条款**本文档未逐页验证**。

### 一句话选择

- 只要**官方文档**：档 A 足够（Playwright + 站点 sitemap）。
- 要**解释性素材 + 中文长尾**：档 B，并把"中文实测"列为上线前必做项。
- 要**SLA 和双引擎 SERP**：档 C，但**不要**把 Bing 或 Google CSE 写进架构。

---

## 6. 「未验证 / 缺口」清单

**价格与额度**
1. **Serper 官方价格**：`serper.dev/pricing` 2026-10-08 返回 **404**（Jina 与直连均 404）。$2/1,000 仅为二手（两源一致）。
2. **ScrapingBee 每请求 credit 消耗规则**：未抓到 → 单页成本未验证。
3. **browserless "unit" 的精确定义**：页面未说明一次页面渲染消耗多少 unit → 单页成本未验证。
4. **Perplexity 免费额度**：定价页未列 → 未验证。
5. **Parallel / Linkup / Serper / SerpApi / Jina 的信用卡要求**：未验证。
6. **Brave 的免费额度精确次数**：官方给的是"每月 $5 额度"，按 $5/1,000 换算 ≈1,000 次（推算），**官方未直接写次数**。
7. **You.com PAYG 各档完整价目**：页面抓到 $5/$1/$5/$12/$50/$100 档，更高档（$450/$1,200/1k 等）归属端点未逐一确认。
8. **Tavily `tavily.com` 官网定价页**：JS 渲染，未抓到数字；价格以 docs.tavily.com 为准。

**能力与条款**
9. **中文覆盖**：Tavily / Exa / Brave / Serper / Perplexity / You.com / Linkup / Valyu / Parallel **全部未验证**（无一手评测）。
10. **Google CSE 商用条款**：`custom-search/v1/terms` **404**。
11. **Crawl4AI License**：抓到的是 GitHub 页面外壳，未读到条款正文。
12. **Playwright License**：抓取文件中未含 license 行。
13. **各 API 的"可商用条款"细节**：除 Brave 的存储权限制外，其余均未抓到条款原文。
14. **DuckDuckGo 是否提供官方搜索 API**：未验证。
15. **SearXNG 公共实例的限速**：未验证（只有上游引擎级的封禁时长）。
16. **小红书民事判决的案号与法院**：490 万赔偿等来自二手，**URL 与案号未验证**；仅常州刑事案有法院官网来源 [C2]。
17. **百度搜索 API 一手价格**：0.036 元/次仅为二手。

---

## 7. 来源索引

| 编号 | 来源 URL | 证据文件（`07work/`） | 类型 | 抓取日期 |
|---|---|---|---|---|
| S1 | https://docs.tavily.com/documentation/api-credits | `tavily-credits.md` | 一手 | 2026-10-08 |
| S2 | https://docs.tavily.com/documentation/api-reference/endpoint/search | `tavily-search.md` | 一手 | 2026-10-08 |
| S3 | https://docs.tavily.com/documentation/api-reference/endpoint/extract | `tavily-extract.md` | 一手 | 2026-10-08 |
| S4 | Tavily Rate Limits（站点路由；证据文件未保留 URL 行） | `t-tavily-rate.txt` | 一手 | 2026-10-08 |
| S5 | https://exa.ai/pricing | `exa-pricing.md` | 一手 | 2026-10-08 |
| S5b | https://exa.ai/pricing（含 Endpoint pricing 表） | `g-exa-pricing2.md` | 一手 | 2026-10-08 |
| S6 | https://exa.ai/docs/reference/get-contents | `exa-contents.md` | 一手 | 2026-10-08 |
| S7 | https://brave.com/search/api/ | `brave-pricing.md`、`g-brave-pricing2.md` | 一手 | 2026-10-08 |
| S8 | https://serper.dev/ | `serper.md`、`g-serper-docs.md` | 一手 | 2026-10-08 |
| S9 | https://serper.dev/pricing → **404** | `serper-pricing.md`、`g-serper-pricing2.md` | 一手（404） | 2026-10-08 |
| S10 | https://serpapi.com/pricing | `serpapi-pricing.md`、`g-serpapi-pricing2.md` | 一手 | 2026-10-08 |
| S11 | https://learn.microsoft.com/en-us/bing/search-apis/bing-web-search/overview | `bing-retire.md` | 一手 | 2026-10-08 |
| S12 | https://learn.microsoft.com/zh-cn/lifecycle/announcements/bing-search-api-retirement | `q-bing-retire.md`（转录） | 一手（经转录） | 2026-10-08 |
| S13 | https://you.com/pricing | `g-you-pricing2.md` | 一手 | 2026-10-08 |
| S14 | https://docs.you.com/api-reference/search | `you-api2.md` | 一手 | 2026-10-08 |
| S15 | https://docs.perplexity.ai/getting-started/pricing | `pplx-pricing2.md`、`pplx-pricing3.md`、`g-pplx-pricing4.md` | 一手 | 2026-10-08 |
| S16 | https://docs.perplexity.ai/getting-started/rate-limits → **404** | `pplx-ratelimits.md` | 一手（404） | 2026-10-08 |
| S17 | https://www.linkup.so/pricing | `linkup-pricing.md` | 一手 | 2026-10-08 |
| S18 | https://www.valyu.ai/pricing | `valyu-pricing.md` | 一手 | 2026-10-08 |
| S19 | https://docs.parallel.ai/resources/pricing | `parallel-pricing.md` | 一手 | 2026-10-08 |
| S20 | https://github.com/searxng/searxng | `searxng-github.md` | 一手 | 2026-10-08 |
| S21 | https://docs.searxng.org/admin/settings/settings_search.html | `searxng-docs.md` | 一手 | 2026-10-08 |
| S22 | https://jina.ai/reader | `jina-reader.md`、`g-jina-reader-ratelimit.md` | 一手 | 2026-10-08 |
| S23 | https://jina.ai/search/ | `jina-search.md` | 一手 | 2026-10-08 |
| S24 | https://duckduckgo.com/robots.txt | `robots-duckduckgo.txt` | 一手 | 2026-10-08 |
| S25 | https://duckduckgo.com/terms | `g-ddg-terms.md` | 一手 | 2026-10-08 |
| S26 | https://developers.google.com/custom-search/v1/overview | `google-cse-overview.md`、`google-cse-pricing.md` | 一手 | 2026-10-08 |
| S27 | https://developers.google.com/custom-search/v1/terms → **404** | `google-cse-terms.md` | 一手（404） | 2026-10-08 |
| S28 | https://www.firecrawl.dev/pricing | `firecrawl-pricing.md`、`g-firecrawl-pricing2.md` | 一手 | 2026-10-08 |
| S29 | https://github.com/firecrawl/firecrawl | `firecrawl-github.md` | 一手 | 2026-10-08 |
| S30 | https://www.browserless.io/pricing | `browserless-pricing.md` | 一手 | 2026-10-08 |
| S31 | https://www.scrapingbee.com/pricing/ | `scrapingbee-pricing.md` | 一手 | 2026-10-08 |
| S32 | https://github.com/unclecode/crawl4ai | `crawl4ai-readme.md` | 一手 | 2026-10-08 |
| S33 | https://github.com/unclecode/crawl4ai/blob/main/LICENSE | `crawl4ai-license.md` | 一手（内容不全） | 2026-10-08 |
| S34 | https://github.com/adbar/trafilatura | `trafilatura-readme.md` | 一手 | 2026-10-08 |
| S35 | https://github.com/mozilla/readability | `readability-readme.md` | 一手 | 2026-10-08 |
| S36 | https://github.com/microsoft/playwright | `g-playwright-github.md` | 一手 | 2026-10-08 |
| S37 | https://playwright.dev/docs/intro | `g-playwright-intro.md` | 一手 | 2026-10-08 |
| S38 | https://openserp.org/zh/ | `openserp.md` | 一手 | 2026-10-08 |
| C2 | http://fy.changzhou.gov.cn/html/czfy/2025/BQBAQCLH_0324/13787.html | `xhs-court.md` | 一手（法院官网） | 2026-10-08 |
| C3 | https://cloud.tencent.com/developer/article/1532828 | `sogou-wechat-down.md` | 二手 | 2026-10-08 |
| C4 | https://www.cnblogs.com/itech/p/19918043 | `cn-itech-compare.md` | 二手 | 2026-10-08 |
| C5 | https://www.volcengine.com/article/39918 | `cn-serper-test.md` | 二手（竞品营销） | 2026-10-08 |
| C7 | https://www.jsjson.com/blog/ai-agent-web-search-integration-guide | `cn-jsjson-guide.md` | 二手 | 2026-10-08 |
| C8 | https://blog.csdn.net/weixin_45316121/article/details/163052903 | `jina-csdn-test.md`、`direct-csdn-article.html` | 一手（实测目标） | 2026-10-08 |
| C9 | https://zhuanlan.zhihu.com/p/1947093536915853386 | `jina-zhihu-test.md` | 一手（实测目标） | 2026-10-08 |
| C10 | https://ugliai.com/ai-tools/tavily/ | `ugli-tavily.md` | 二手 | 2026-10-08 |
| C11 | 各站 `/robots.txt`（文件未保留 URL 行） | `robots-baidu/zhihu/weixin/csdn/juejin/bilibili.txt` | 一手 | 2026-10-08 |
| C12 | https://docs.firecrawl.dev/contributing/open-source-or-cloud 等 | `q-firecrawl-license.md`、`firecrawl-github.md` | 二手 + 一手 | 2026-10-08 |
| C13 | https://developer.baidu.com/article/detail.html?id=4737090 等 | `q-baidu-api.md` | 二手（结果列表） | 2026-10-08 |
| C14 | https://docs.pingcode.com/（知乎反爬阈值） | `q-zhihu-crawl.md` | 二手（结果列表） | 2026-10-08 |
| C15 | https://open.bilibili.com/doc/main、GitHub `inkn/bilibili-API` | `q-bili-api.md` | 二手（结果列表） | 2026-10-08 |
| C16 | https://github.com/He-Xun/searxng-docker-china 等 | `ddg-14203.md`、`ddg-17071.md` | 二手（结果列表） | 2026-10-08 |

### 直接抓取实测留证（本轮之前的同类任务产物）

| 文件 | 结果 |
|---|---|
| `direct-zhihu-article.html`（650 B） | 被拦：仅标语页 |
| `direct-baidu-serp.html`（1,488 B） | 被拦：百度安全验证 |
| `direct-wechat-article.html`（31 KB） | 失败：参数错误 |
| `direct-csdn-article.html`（224 KB） | ✅ 完整正文 |
| `direct-juejin.html`（90 KB） | ✅ 完整正文 |
| `direct-bilibili-video.html`（50 KB，gzip） | ✅ 真实视频页（需解压） |
| `jina-zhihu-test.md` / `jina-csdn-test.md` | ✅ Jina Reader 取到中文站点正文 |

---

## 附录 · 材料盘点（现状）

- **批次清单**：`batch1.lst`（SerpApi/Bing/Google CSE/You/Perplexity/Linkup/Valyu/Parallel 定价）、`batch2.lst`（browserless/ScrapingBee/Jina/Crawl4AI/trafilatura/readability/Tavily/Exa/SearXNG/Serper/Firecrawl）、`batch3.lst`（11 个 DuckDuckGo 中文查询页）、`batch4.lst`（Tavily credits/Perplexity rate/ugliai/小红书判决/搜狗微信/Jina 中文实测/B站API/Firecrawl license/Exa free）、`batch5.lst`（cnblogs 对比/火山引擎/laozhang/OpenSERP/jsjson）。
- **本轮补抓（`gaplist.lst` → `g-*.md`，18 个）**：serper 定价(404)/serper 首页、Perplexity 定价与 llms.txt、You.com 定价×2、Playwright×2、DDG ToS、Jina Reader 限速页、Tavily 官网、Firecrawl/Exa/Brave/SerpApi/Linkup/Parallel/Valyu 复抓（其中 Exa 复抓拿到了关键的 Endpoint pricing 表）。
- **重要提醒**：`ddg-14203.md`、`ddg-17071.md`、全部 `q-cn-*.md`、`q-*.md` **都是搜索引擎结果列表页**，不是正文评测——引用时必须回到被列出的原始 URL，不能把它们当证据。
