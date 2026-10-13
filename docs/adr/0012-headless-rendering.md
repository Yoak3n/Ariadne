# ADR-0012：无头浏览器渲染——配置门控 + 渲染失败显式回退

- 状态：已采纳（2026-10-11）
- 相关：[docs/research/07](../research/07-search-and-fetch-backends.md)（反爬页识别的前置调研）
  · `crates/ariadne-agent/src/tools/web/{render,client,html}.rs`
  · `crates/ariadne-pipeline/src/run/browser.rs`

## 背景

抓取管线是纯 HTTP + 标签剥离：SPA 文档（正文客户端渲染）抓回来只剩空壳，
且空壳不命中反爬标记、会被当正常页喂给模型；懒加载页面（正文在滚动后才注入）
只能拿到首屏。调研了 bladebro（自建 CDP 的 agentic browser driver，其 `collect`
即「滚动收集去重」）、Playwright / Crawl4AI（networkidle + auto-scroll 的通用做法）
与 chromiumoxide（Rust 侧 CDP 客户端的事实标准，0.9 仍在活跃维护）。

## 决策

1. **依赖选 chromiumoxide（CDP）而不是 WebDriver / 外部服务**：tokio 原生、
   与 reqwest 栈同构、无 Node/驱动进程依赖；渲染能力接在 `WebClient::fetch_page`
   这一个缝上，`fetch_source` / `fetch_url` / `crawl` 三个工具零感知。
   bladebro 的定位是交互式 agent 开浏览器（5 个工具、会话常驻），不适合做
   「渲染这个 URL 然后给我 HTML」的批处理原语；借鉴其**技术**（滚动收敛触发懒加载、
   UA 归一、以后再做 CDP 指纹层），不引入其运行时。
2. **配置门控**：`[browser]` 表存在才启用，口径与 `[search]` 一致——
   没配置就没有这个能力（纯 HTTP，现状不变）；配了但浏览器不在场**启动即报错**
   （`Renderer::new` 解析时就查，不等到第一次抓取）。
3. **进程模型：一次 run 一个浏览器**：`Renderer` 内部 `OnceCell` 懒启动共享
   `Arc<Browser>`，fan-out 的父与 ≤4 个 probe 克隆共享同一实例（否则一次派发
   起五个 Chromium，内存爆炸）；chromiumoxide 的子进程 `kill_on_drop`，
   run 结束 Renderer 丢弃即回收；单页标签即用即关。
4. **懒加载：分轮滚动到高度收敛**（bladebro `collect` 语义）：滚动到底 →
   400ms 让 IntersectionObserver 出货 → 高度不再增长即停（≤12 轮兜底无限流），
   再留 800ms 网络收尾。不用 networkidle——CDP 没有一等公民的空闲事件，
   高度收敛是更便宜且足够鲁棒的近似。
5. **渲染失败显式回退**：浏览器崩了/超时 → 回退纯 HTTP，并在正文里注明
   「未经渲染，JS 页面可能只有空壳」——降级可以，静默降级不行（否则模型拿着
   空壳页当正文）。UA 归一（去掉 `HeadlessChrome` 特征）随渲染一起做，
   是 bladebro 六层 stealth 里最便宜的一条；其余 stealth 层（CDP 指纹、
   ClientHints、`Runtime.enable` 回避）留独立课题。

## 后果

- 本机需要 Chromium 系浏览器（`chromium` / `google-chrome-stable` / …，
  `CHROME` 环境变量或 `[browser]` executable 可指定）；Firefox 不支持（CDP 系）。
- 渲染路径的单页开销显著高于纯 HTTP（秒级 vs 百毫秒级），由 `[browser]` 门控 +
  45s 超时 + 2MiB 截断兜住；抓取台账口径不变（只有 `fetch_source` 记账）。
- CI 无浏览器：渲染集成测试 `#[ignore]` 门控（`cargo test -p ariadne-agent
  -- --ignored` 手动跑），离线测试全绿不含真实渲染。
