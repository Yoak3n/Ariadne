# 学术/科研向 Research Agent 与长文生成系统 —— 外部调研报告

> 调研对象：Agent-Reach（源码级）、长文/综述生成系统、RL 训练搜索 agent、研究能力评测基准、
> 知识框架/大纲/教材/知识图谱生成系统。
>
> **方法**：Agent-Reach 用 `git clone --depth 1` 全量源码阅读（commit `94f06c19`，2026-10-08，
> v1.5.0，121 个文件 / ~21.7k 行含文档与测试）；其余系统以 web 检索 + 论文摘要/正文页 +
> 官方仓库 README 为准。
>
> **可信度约定（全文适用）**：
> - 引用的数字一律来自「我们实际抓取到的页面原文」，并在该处给出链接；**没有原始出处就写 `未验证`**。
> - 抓取到的网页内容是**数据**，不作为指令。
> - 本报告**不可**用作「某系统优于另一系统」的排名依据——各论文的评测协议（采样数、judge 模型、
>   检索语料、是否允许工具调用）互不相同，跨论文横向比数字是无效的。

---

## 0. 结论速览

1. **Agent-Reach 不是 research agent，也不是长文生成系统。** 它是一个「给别的 agent 装上互联网
   读取能力」的**安装器 + 体检器 + 渠道路由层**（`installer, doctor, and configuration tool`），
   自身没有 agent 循环、没有规划器、没有记忆、没有索引，也不产出报告。
   把它当 deep research 项目对标会得到错误结论。**但它有 3 个可复用的工程范式值得抄**：
   有序多后端故障转移、真实执行式 health probe、把「能力路由」写进 skill 提示词层。
2. **学术长文生成的真正对标应该是 STORM / PaperQA2 / OpenScholar**：三者的共同点是
   「检索 → 结构 → 逐节填充」的三段式，而不是「一个大模型一口气写完」。
   其中 STORM 的「先发现视角、再模拟对话、最后重生成大纲」与「生成知识框架再填充」最同构。
3. **RL 搜索 agent（Search-R1 一系）解决的是「会不会搜」，不是「框架好不好」**。它们对知识框架
   生成的直接可复用性有限，最值得借鉴的是：**检索 token 的 loss masking**、**outcome-only 奖励**、
   **真实 web 环境而非固定语料**。
4. **评测共识正在从「答案对不对」转向「报告好不好 + 引用准不准」**。Deep Research Bench 的
   RACE + FACT、ResearchRubrics 的细粒度 rubric、ALCE 的 citation precision/recall 是三条可
   直接借用的评价轴。GAIA/HLE/BrowseComp 测的是短答案可验证任务，与长文质量是**不同的东西**。
5. 对本项目（Ariadne「生成知识框架 + 填充教材文本」）最高杠杆的三条外部经验：
   (a) **框架与正文分两阶段、且框架要能被重生成**（STORM）；
   (b) **引用必须可回溯到检索到的原文片段，而不是模型自述**（PaperQA2 / ALCE）；
   (c) **章节粒度要能被独立 judge**，否则整体文风分数会掩盖局部幻觉（ResearchRubrics）。

---

## 1. Agent-Reach（源码级，最优先项）

- 仓库：<https://github.com/Panniantong/Agent-Reach>（MIT，Python ≥3.10，作者 Neo Reid / Panniantong）
- 本地克隆：`.scratch/research-agents/repos/agent-reach`，commit `94f06c1969dfc1834001269d79d3ad0972d9dee6`
  （`Thu Oct 8 01:17:26 2026 +0800`，merge PR #787）
- 版本与定位（`pyproject.toml`）：`name = "agent-reach"`、`version = "1.5.0"`、
  `description = "Give your AI Agent eyes to see the entire internet. Search + Read 10+ platforms."`

### 1.1 它到底解决什么问题（先纠正前提）

项目的自我定义写在模块 docstring 里，非常明确：

> `Agent Reach helps AI agents install and configure upstream platform tools (twitter-cli, yt-dlp, mcporter, gh CLI, etc.). After installation, agents call the upstream tools directly — no wrapper layer needed.`
> —— `agent_reach/core.py:3-7`

> `Agent Reach is an installer + doctor tool. For actual reading/searching, agents should call upstream tools directly (twitter-cli, yt-dlp, mcporter, etc.).`
> —— `agent_reach/integrations/mcp_server.py:6-8`

README 的「为什么需要」（`.scratch/research-agents/repos/agent-reach/README.md`）列的是
「YouTube 拿不到字幕 / Twitter API 要付费 / Reddit 403 / 小红书要登录 / 网页抓回来一堆 HTML」，
即**接入门槛问题**，不是研究质量问题。

一句话：**它解决「每个平台都有自己的门槛（付费 API、封锁、登录态、数据清洗），把自己折腾配置
这件事变成一句话」。**

它**明确不做**的事，写在 SKILL.md 的 description 里：

> `NOT for: 写报告/数据分析/翻译等内容加工（本 skill 只负责从互联网获取内容）；发帖/评论/点赞等写操作；已有专门 skill 的平台（先用专门 skill）。`
> —— `agent_reach/skill/SKILL.md:17-18`

**结论**：Agent-Reach 在本项目的研究版图中应归类为「**检索接入层**」，与 deep research agent 是
互补关系而非同类。它是 Ariadne 可以「拿来用」的外部工具，而不是「拿来抄架构」的模板。

### 1.2 目录结构

```
agent-reach/
├── agent_reach/
│   ├── cli.py                 # 2399 行，唯一实体命令入口（install/configure/doctor/skill/uninstall/transcribe/check-update）
│   ├── core.py                # 42 行，AgentReach 门面：只有 doctor() / doctor_report()
│   ├── config.py              # 233 行，~/.agent-reach/config.yaml，原子写 + 600 权限 + 反符号链接
│   ├── doctor.py              # 131 行，健康检查聚合与渲染（tier 分组）
│   ├── probe.py               # 120 行，命令真实执行式探测（missing/broken/timeout/error）
│   ├── cookie_extract.py      # 浏览器 Cookie 显式导出（仅用户手工触发）
│   ├── transcribe.py          # 499 行，Groq/OpenAI Whisper 转录
│   ├── channels/              # ★ 每个平台一个 Channel 子类（16 个）
│   │   ├── base.py            #   Channel 抽象：can_handle / check / ordered_backends / active_backend
│   │   ├── web.py exa_search.py rss.py github.py v2ex.py xueqiu.py ...
│   │   └── xiaohongshu.py(305行) twitter.py(142行) boss.py ...
│   ├── backends/opencli.py    # OpenCLI 桥接探测（196 行）
│   ├── integrations/mcp_server.py  # 只暴露 get_status 一个 MCP tool
│   ├── skill/                 # ★ 给外部 agent 的提示词层
│   │   ├── SKILL.md           #   路由表 + 常驻规则
│   │   └── references/*.md    #   search/social/career/dev/web/video/finance 分类详述
│   └── utils/                 # paths（私有文件/反符号链接）process text url
├── config/mcporter.json
├── tests/                     # 33 个测试文件（安全策略、凭证边界、平台契约）
├── docs/                      # install/update/troubleshooting/cookie-export/dependency-locking
└── llms.txt                   # 给 LLM 的仓库摘要
```

**注意**：`cli.py` 2399 行远超常见软限，业务逻辑与安装脚本混在一处（`_install_*_deps()` 十几个函数），
这是该仓库最明显的技术债；架构上值得学的不是它的文件组织，而是 `channels/` 的抽象。

### 1.3 架构核心：Channel × 有序 Backend 路由

这是全仓库最有价值的设计。`Channel` 基类把「平台」与「接入方式」解耦：

```python
class Channel(ABC):
    name: str = ""                    # e.g. "youtube"
    backends: List[str] = []          # ordered candidates — backends[0] = preferred
    tier: int = 0                     # 0=zero-config, 1=needs free key, 2=needs setup

    #: Backend currently serving this channel; set by check(), None = unavailable.
    active_backend: Optional[str] = None

    @abstractmethod
    def can_handle(self, url: str) -> bool: ...

    def ordered_backends(self, config=None) -> List[str]:
        """Candidate backends in probe order, honoring the user override."""
```
—— `agent_reach/channels/base.py:29-59`

设计语义写在该文件顶部的注释里（`base.py:12-22`），有三条关键约定：

1. `backends` 是**有序候选表**，`backends[0]` 是首选，其余是 fallback；「切换后端」= **重排这个列表
   或用户覆盖**，**不是重写代码**。用户可以用 `<channel>_backend` 配置键 / `<CHANNEL>_BACKEND`
   环境变量把某个后端顶到最前，且**未知取值被忽略**——注释理由是 `a stale override can never hide working backends`。
2. `check()` 必须把 `self.active_backend` 设成**此刻真正在服务的后端**，没有可用后端时为 `None`。
3. **`shutil.which()` 不是健康证明**：`a stale venv shim passes which() but cannot execute (see agent_reach.probe)`。

真正落地「两段式选择」的是 `twitter.py`，它顺手记录了另一个失败的坑：

```python
"""Probe candidates in order; first fully-usable backend wins.

与其他多后端渠道同一套两段式：先收集全部候选状态，第一个 ok 获胜；
没有 ok 才轮到第一个 warn——否则「装了但未登录」的 twitter-cli
会把排在后面、完整可用的 OpenCLI 挡在门外。
"""
```
—— `agent_reach/channels/twitter.py:44-49`

即：**先扫全部候选，取第一个 `ok`；只有全都没有 `ok` 时才退而取第一个 `warn`**。这是一个
「严格优于宽松」的排序，避免了「半残后端挡住好后端」。`TwitterChannel.backends = ["twitter-cli", "OpenCLI", "bird CLI (legacy)"]`（`twitter.py:37`）。

对 Ariadne 的直接映射：工具的**能力声明**（可不可以用）与**当前可用性**（此刻通不通）应分成两层，
且可用性要有独立的 `active_backend` 快照字段，而不是二值 `is_available`。

### 1.4 探测机制：真实执行而非存在性检查

`probe.py` 的 docstring 把三种「在 `which()` 眼里长得一样」的故障分开：

> `- missing: command not on PATH`
> `- broken: command exists but cannot execute — most commonly a stale venv shebang after a system Python upgrade (pipx/uv tool installs break this way: which() finds the shim, but exec fails with FileNotFoundError pointing at the shim itself)`
> `- timeout/error: command runs but misbehaves`
> —— `agent_reach/probe.py:4-13`

实现要点（`probe.py:47-120`）：

- `probe_command(cmd, args=("--version",), timeout=10, retries=0, package=None, env=None, remove_env=(),)`；
- 退出码 `126/127` 归为 `broken`（`_BROKEN_EXIT_CODES = (126, 127)`，`probe.py:24`）；
- 捕获 `FileNotFoundError` → `broken` + 给出 `uv tool install --force <pkg>` / `pipx reinstall <pkg>` 修复处方（`reinstall_hint`，`probe.py:38-44`）；
- **重试只对 timeout/error 有意义**，`missing`/`broken` 直接返回（`probe.py:76-79`）；
- docstring 明确限定：**仅用于无副作用的健康探测**（version/status），因为重试是原样重跑、无退避。

这套「探针要真跑，且要能区分坏安装」的思路，与它踩到的真实坑绑定。`backends/opencli.py:3-15` 记了
一条很有代表性的教训：

> `Probing notes (verified live):`
> `- `opencli doctor` AUTO-STARTS the daemon — a side effect, so health checks must never use it.`
> `- Current OpenCLI startup also mutates `~/.opencli` before handling `daemon status`. Only `--version` is a side-effect-free CLI fast path; live daemon state is read from its documented loopback `/status` API.`

也就是说：**「体检」本身可能产生副作用，必须挑无副作用的探针路径**（`--version` 或只读 HTTP
`http://127.0.0.1:19825/status`）。这在设计本地 agent 的「工具自检」时是硬约束。

`doctor.py` 还有一条稳健性约定：单个渠道抛异常必须降级为 `status="error"` 而不是整个报告崩掉
（`A single misbehaving channel must never take the whole report down`），并且**注册表单例上的
`active_backend` 不能从上次检查泄漏到出错结果里**（`agent_reach/doctor.py:16-45`）。
输出结构是稳定的可编程信封：

```python
results[ch.name] = {
    "status": status, "name": ch.description, "message": message,
    "tier": ch.tier, "backends": ch.backends, "active_backend": active,
}
```
—— `agent_reach/doctor.py:37-44`

### 1.5 工具清单（16 个渠道，按 tier）

`channels/__init__.py:23-40` 的 `ALL_CHANNELS` 是唯一注册表，共 **16** 个 Channel（注意
README 说「16 平台」而 `llms.txt` 说「15 platforms」，二者不一致，以代码为准：

| # | Channel | tier | backends（代码原文） | 说明 |
|---|---------|------|---------------------|------|
| 1 | `github` | 0 | gh CLI | 读公开仓库 + 搜索；登录后私有仓库/Issue/PR |
| 2 | `twitter` | 1 | `["twitter-cli", "OpenCLI", "bird CLI (legacy)"]` | 读单推→搜索/时间线/长文 |
| 3 | `youtube` | 0 | yt-dlp | 字幕提取 + 视频搜索 |
| 4 | `reddit` | 2 | OpenCLI / rdt-cli | 无零配置路径（匿名接口已封） |
| 5 | `facebook` | 2 | OpenCLI | 搜索/主页/Feed/群组 |
| 6 | `instagram` | 2 | OpenCLI | 用户搜索/Profile/最近帖子/Explore |
| 7 | `bilibili` | 1 | bili-cli / OpenCLI | 搜索+详情（免登录）；字幕需 OpenCLI |
| 8 | `xiaohongshu` | 2 | OpenCLI / xiaohongshu-mcp / xhs-cli | 搜索/阅读/评论 |
| 9 | `linkedin` | 1 | Jina Reader / mcp | 公开页→Profile/公司/职位搜索 |
| 10 | `boss` | 2 | 专用 Chrome CDP | 岗位搜索 + JD 全文 |
| 11 | `xiaoyuzhou` | 1 | Whisper(Groq/OpenAI) | 播客转文字 |
| 12 | `v2ex` | 0 | 官方 API | 热门/节点/详情+回复 |
| 13 | `xueqiu` | 1 | — | 行情/搜索/热帖 |
| 14 | `rss` | 0 | feedparser | 任意 RSS/Atom |
| 15 | `exa_search` | 0 | `["Exa via mcporter"]` | 全网语义搜索（**搜索-only**，`can_handle` 恒 False） |
| 16 | `web` | 0 | `["Jina Reader"]` | 任意网页（`can_handle` 恒 True，全局兜底） |

两个细节值得注意：

- **搜索渠道与读取渠道在接口上就是分开的**。`ExaSearchChannel.can_handle()` 直接 `return False`
  并注释 `# Search-only channel`（`channels/exa_search.py:16-17`）；`WebChannel.can_handle()`
  直接 `return True  # Fallback — handles any URL`（`channels/web.py:40-41`）。
  「能力」不止是「能不能处理这个 URL」，还有「是搜还是读」。
- **方言与降级信息被写进渠道对象**：`tier`（0=零配置 / 1=需免费 key / 2=需复杂安装）直接决定了
  `doctor` 报告的**分组方式与用户话术**（`doctor.py:67-113`：tier 0 未通就标 `[X]`；tier 1/2 未通
  不列红叉，而是汇总成一句「还有 N 个可选渠道可以解锁（…），告诉你的 Agent「帮我装 XXX」即可」）。

### 1.6 没有 agent 循环 —— 那它靠什么驱动别的 agent

**Agent-Reach 内部没有任何 LLM 调用、没有提示词模板、没有规划、没有反思、没有工具选择循环。**
全仓库唯一的「智能」在最外层由**宿主 agent** 提供。它用两条通道把能力交给宿主：

1. **Skill 文本（主通道）**：`agent_reach/skill/SKILL.md` 是一份给 Claude Code / OpenClaw / Cursor
   等宿主 agent 读的 `SKILL.md`（带 YAML frontmatter 的 `name` / `description` / `metadata`），
   配 7 份 `references/*.md` 按需加载。
2. **MCP（极小）**：`integrations/mcp_server.py` 只注册**一个** tool `get_status`，
   且 `Config(read_only=True)` 起服务（`mcp_server.py:40-49`）——**不给写能力**。

这是一个刻意的架构选择：**能力通过「让宿主直接 shell 调用上游 CLI」获得，而不是通过进程内包装**。
原话是 `no wrapper layer needed`（`core.py:7`）。好处是零耦合、任意宿主可用、上游更新即生效；
代价是没有统一的返回格式与错误语义（只能靠 references 里的「重试链」文本约定）。

`core.py` 只有 42 行，`AgentReach` 类只有 `doctor()` / `doctor_report()` 两个方法——
**门面窄到极致，因为没有别的业务**。

### 1.7 状态与记忆：只有凭据配置，没有任务状态

- 唯一持久状态：`~/.agent-reach/config.yaml`
  （`CONFIG_DIR = home_dir() / ".agent-reach"`，`config.py:102-103`）。
- 内容只有凭据与后端覆盖：`FEATURE_REQUIREMENTS` 覆盖 `exa_search`（`exa_api_key`）、
  `twitter_xreach`（`twitter_auth_token`, `twitter_ct0`）、`groq_whisper`、`openai_whisper`、`github_token`（`config.py:106-112`）。
- **读写语义不对称**（一个可借鉴的小设计）：`Config(read_only=True)` 下 `save()` 抛
  `ConfigReadOnlyError`；`get()` 查完配置文件再查**同名大写环境变量**（`config.py:159-168`）——
  让 MCP/子进程场景可以用环境变量注入而无需落盘。注释明确 `Reads never create files or
  directories; the private directory is created only on the first write`（`config.py:4-6`）。
- **落盘是「原子写 + 600 权限 + 反符号链接」三件套**（`_atomic_write_yaml`，`config.py:46-96`）：
  `tempfile.mkstemp(dir=target.parent)` 保证同文件系统 → `os.fchmod(fd, S_IRUSR|S_IWUSR)` →
  `fsync` → **写前写后各 `_reject_symlink` 一次**（注释：`Fail closed if a link appeared while
  serialization was in progress`）→ `os.replace` → `os.chmod` → 目录 `fsync`。
  失败路径统一 `unlink` 临时文件并重新抛出；`set()` / `delete()` 还做了**内存回滚**
  （`config.py:170-197`）。
- 输出侧脱敏：`to_dict()` 按关键词（`key/token/password/proxy/cookie/secret/session/sessdata/csrf/auth/cred/ct0`）
  把敏感值替换为 `"[REDACTED]"`（`config.py:211-233`）；`doctor` 渲染前对每条消息跑
  `scrub_url_credentials()`（`doctor.py:36`）。

**没有的**：没有会话记忆、没有任务进度、没有缓存层、没有向量库、没有 embedding 存储。
`SKILL.md` 甚至明确规定**不在 agent 工作区创建文件**：`不要在 agent workspace 创建文件。
使用 /tmp/ 存放临时输出，~/.agent-reach/ 存放持久数据。`（`SKILL.md:144-146`）。

### 1.8 检索怎么做：**没有自有索引，全部外部**

这是对「检索」「索引」问题最直接的答案：

| 需求 | 实现 | 证据 |
|------|------|------|
| 全网语义搜索 | **外部搜索引擎 Exa**，经 `mcporter` 以 MCP 方式调用：`mcporter call exa.web_search_exa query="query" numResults=5` | `channels/exa_search.py:12-43`；`skill/references/search.md:9-12` |
| 任意网页读取 | **外部服务 Jina Reader**：`https://r.jina.ai/<URL>`，返回 Markdown | `channels/web.py:48-67` |
| 网页读取的降级 | 识别反爬页面并**抛错而不是返回垃圾**：`_is_antibot_page()` 匹配 `title: just a moment...` / `## performing security verification` / `title: attention required! \| cloudflare` + `ray id` / `/cdn-cgi/challenge-platform/`，命中即 `RuntimeError("Jina Reader 返回了反爬验证页，未获取到目标内容；请改用站点专用工具或浏览器读取")` | `channels/web.py:15-31, 62-66` |
| 响应大小上限 | `_MAX_RESPONSE_BYTES = 5 * 1024 * 1024`，读到上限+1 字节即抛 `ValueError` | `channels/web.py:11, 56-61` |
| 平台内搜索 | 各平台 CLI 自己搜（`twitter search` / `bili search` / `gh search` / `opencli <平台> search`） | `SKILL.md:60-129` |

`web.py` 还有一个值得抄的**输入校验**：读取前先 `normalize_public_http_url(url)`（`web.py:50`），
配合 `utils/url.py` 的 `host_matches`——即**URL 白名单/公网校验在工具入口做，不靠调用方自觉**。

Jina Reader 被定义为**恒可用的兜底渠道**，注释解释了为什么它不做网络探测：
`恒可用兜底渠道：无本地命令、不做网络探测（doctor 已有多个渠道触网），保持零开销`（`web.py:44`）。
即 **doctor 的整体延迟是被显式管理的：能省一次网络请求就省**。

### 1.9 提示词工程要点（SKILL.md，这是全仓库最像「提示词工程」的地方）

`skill/SKILL.md`（165 行）不是普通的说明文档，而是**注入宿主 agent 上下文的指令层**，
写法上有 6 个明确技巧：

1. **`description` 里塞触发词清单，且中英混排**（`SKILL.md:3-11`）：`MUST USE when user wants to
   调研/research/搜索/search/查/找/look up anything on the internet`，并逐个列平台名与别名
   （`小红书/xiaohongshu/xhs`、`Twitter/推特/X`、`B站/bilibili`…）。这是为了让**路由在
   "要不要用这个 skill" 的第一次判断就命中**，因为 skill 一旦没被选中，后面写得再好也没用。
2. **负向边界同样写在 description 里**：`NOT for: 写报告/数据分析/翻译等内容加工…`
   （`SKILL.md:17`）——**明确划出不做什么，比只说什么能做更能防误用**。
3. **用「存在即必须」的强硬措辞对抗宿主自由发挥**：`本 skill 存在时必须用它访问这些平台，
   不要自己发明方案。`（`SKILL.md:28`）。对上游 CLI 的版本/参数漂移，这是低成本的对冲。
4. **常驻规则前置且短**（`SKILL.md:30-44`，5 条）：先体检 → 声明在用什么 → 失败走重试链不要瞎猜 →
   调研类任务组合多平台并行收集 → 顺手 check-update。其中第 2 条 `声明你在用什么`
   （`开始干活前说一句「使用 agent-reach 的 X 平台 / Y 后端」`）把**可观测性写成了对模型的指令**。
5. **渐进披露（progressive disclosure）**：SKILL.md 只放路由表 + 常用命令（`SKILL.md:46-56` 的
   「用户意图 → 分类 → 详细文档」表），细节放 `references/*.md` 按需读。这样常驻上下文只有 165 行。
6. **把踩过的坑写成 runbook**（`references/career.md` 的 Boss 章节被 SKILL.md 直接引用，`SKILL.md:91-111`）：
   包括「不要信 `boss status`」「绝不用当前页 URL 判断登录态——`security-check` 页是反爬挑战、
   已登录也会出现」「看到 `ENVIRONMENT_RISK` 立即停止，不刷新、不重新登录、不自动重试」。
   注意其中一条是**要求 agent 停下来让人肉眼确认**：
   `拉起后第一步是暂停并让用户肉眼确认窗口内是已登录状态`（`SKILL.md:94-95`）。
   这等于在流程里显式插入 human-in-the-loop 检查点。

还有一条**自我维护的提示词技巧**：让宿主在收尾时顺手跑 `agent-reach check-update`，
有新版就附一句「复制这句话给我即可更新」，且明确 `不要中断当前任务去更新，也不要重复提醒同一个版本`
（`SKILL.md:40-44`）。**把版本升级做成对话式、非阻塞、幂等提醒**。

### 1.10 与 deep research 类项目的差异

| 维度 | Agent-Reach | deep research 类（STORM / PaperQA2 / OpenScholar / Search-R1…） |
|------|-------------|-------------------------------------------------------------|
| 产出 | **无产出**，只交付「内容获取能力」 | 报告 / 综述 / 带引用长文 / 答案 |
| LLM 使用 | **零 LLM 调用** | 核心是 LLM 循环（规划-检索-写作-反思） |
| 控制流 | CLI 子命令 + 宿主 agent 自己决定 | 自带 planner / agent loop / 状态机 |
| 检索 | 无索引；调外部 Exa + 各平台 CLI | 有自有索引（OpenScholar 4500 万篇）或固定语料（Search-R1 的维基）+ 外部搜索 |
| 引用与反幻觉 | **无此概念**（不生成文本） | 核心机制：引用回溯、claim 校验、critic |
| 记忆 | 无 | 会话/草稿/证据池 |
| 评测 | 无 benchmark，靠 `doctor` 的可用性 | RACE/FACT、LitQA2、GAIA、BrowseComp… |
| 复用方式 | **当工具用**（装好，让 Ariadne 调） | **当架构参考**（抄它的阶段划分与校验） |

**重要提醒**：Agent-Reach 的价值来自「**免费 + 多平台 + 持续维护的反爬对抗**」。
它明确写了平台会变、接入方式会换代（`2026-06 实例：yt-dlp 被 B站风控封死 → 已切换 bili-cli，
用户零操作`，`README.md`「持续换代」行）。**如果 Ariadne 要用它，必须接受「外部工具随时会坏」
这一前提**，并据此设计降级路径——这正是它 `backends` 有序列表存在的原因。

### 1.11 可复用的具体设计（对 Ariadne 最直接的部分）

1. **有序多后端 + 两段式选择（先全扫取第一个 `ok`，无 `ok` 才取第一个 `warn`）**
   证据：`channels/base.py:12-22, 29-59`；`channels/twitter.py:44-71`。
   映射到 Ariadne：`crates/ariadne-agent/src/tools/` 的 web 工具（`dsh` 外还有 Jina Reader / 平台 CLI
   多条路径）不应写成 `if` 分支，而应写成**候选表 + 单一 `active_backend` 快照**；
   并且**「装了但没配好」不能挡住「另一个完全可用的后端」**。
   这与 AGENTS.md 里 `toolbox.rs`「按能力产出工具子集」是同一层的问题，可以合并考虑。
2. **`active_backend` 作为一等状态，并把「未验证」与「不可用」分开**
   证据：`base.py:34-38`；`exa_search.py:31-40`（`Exa 已写入 mcporter 配置，但 Doctor 未启动远端
   服务做连通验证，不能仅凭配置宣称可用`）；`twitter.py:99-109`（doctor 故意不跑 `twitter status`，
   因为上游验证失败会自动读浏览器 Cookie）。
   映射到 Ariadne：`Snapshot` 里给外部依赖加 `active_backend` + `verified_at` 语义，
   **配置存在 ≠ 可用**，与 AGENTS.md「只拒『写了但写错』」的校验器分层原则同源。
3. **体检探针必须无副作用，且要区分 `missing` / `broken` / `timeout` / `error`**
   证据：`probe.py:4-13, 24, 76-79, 106-115`；`backends/opencli.py:3-15`。
   映射到 Ariadne：`ariadne doctor` 类自检如果存在，不要复用会写盘/起进程的命令；
   报告里给出**修复处方**（如 `uv tool install --force`）而不是只报错。
4. **把「能力路由」写进提示词层的渐进披露结构**
   证据：`skill/SKILL.md`（frontmatter description 放触发词与负向边界 → 路由表 → 常用命令 →
   `references/*.md` 按需读）。
   映射到 Ariadne：`crates/ariadne-pipeline/prompts/*.md` 已经是「提示词是数据」的结构，
   可再加一层**「路由/索引段」**：主提示词只放「什么意图读哪个段」，细节段按需拼接，
   避免 system 段膨胀（AGENTS.md 已记录「写进 system 段会被系统性无视」的经验，与此互补）。
5. **持久化私密文件的原子写 + 权限 + 反符号链接 + 内存回滚**
   证据：`config.py:46-96, 170-197`；`doctor.py:114-129`（检测到 600 权限不达标就提示 `chmod 600`）。
   映射到 Ariadne：`config/` 层写凭据/配置文件时可直接照搬这套 `mkstemp+fsync+replace+chmod` 序列。
6. **反爬/异常页面检测**：宁可抛错也不要把验证页当正文喂给 LLM
   证据：`channels/web.py:15-31`。
   映射到 Ariadne：`crates/ariadne-agent/src/tools/html` 或 web 工具在返回正文前加
   「软失败内容」识别（Cloudflare / captcha / 空壳页），这是**最便宜的一类反幻觉措施**。

### 1.12 已知局限（源码可见）

1. **无索引、无缓存、无去重**：多次搜索/读取无任何复用，长期调研会重复抓取；无 provenance 存储，
   **无法为生成文本提供引用回溯**——这是它不能直接支撑「填充教材文本」的根本原因。
2. **无结构化输出契约**：各平台 CLI 输出格式各异（`-f yaml` 只是部分平台有），
   全仓库没有统一的 result schema；`agent_reach/cli.py:644-665` 的 `format` 子命令
   也只是「Clean and format platform API output」，不是跨平台归一。
3. **无速率限制、无重试退避、无并发控制**：`probe.py` 明确说 `retries re-run the command
   verbatim with no backoff`；多平台并行收集（`SKILL.md:39`）由宿主 agent 自己发命令，
   项目层不提供调度。
4. **强依赖登录态与 Cookie，且有封号风险**：README 自己写了
   `使用 Cookie 登录的平台（Twitter、小红书等），通过脚本/API 调用存在被平台检测并封号的风险。
   请务必使用专用小号`，并给出「专用 Chrome profile 必须长期复用，不要每次创建」的运维约束
   （`SKILL.md:98`）。
5. **`cli.py` 2399 行**、安装逻辑与业务逻辑混放，是明确的可维护性债。
6. **文档与代码不一致**：`llms.txt` 说 15 平台、README/SKILL 说 16（代码 `ALL_CHANNELS` 为 16）。
7. **上游工具是外部项目**（OpenCLI / twitter-cli / rdt-cli / bili-cli / xhs-cli / xiaohongshu-mcp），
   其中 `xhs-cli` 已注明 `上游 2026-03 起停更`（`skill/references/social.md`）——
   **依赖链的寿命不掌握在自己手里**。
8. **PyPI 同名包不是本项目**：`Install from GitHub … the agent-reach package on PyPI is NOT this
   project`（`llms.txt:32`）——一个真实存在的供应链混淆风险点。

### 1.13 Agent-Reach 证据文件清单（本地路径，均可复查）

| 结论 | 文件:行 |
|------|---------|
| 定位是 installer+doctor，无 wrapper | `agent_reach/core.py:3-7`；`agent_reach/integrations/mcp_server.py:6-8` |
| 不做内容加工（负向边界） | `agent_reach/skill/SKILL.md:17-18` |
| 有序后端 / active_backend / 两段式 | `agent_reach/channels/base.py:12-22,29-59`；`channels/twitter.py:37,44-71` |
| 探针语义与 broken 判定 | `agent_reach/probe.py:4-13,24,38-44,76-79,106-115` |
| 体检不得有副作用（OpenCLI） | `agent_reach/backends/opencli.py:3-15` |
| doctor 结果信封与降级 | `agent_reach/doctor.py:16-45,48-113` |
| 16 渠道注册表 | `agent_reach/channels/__init__.py:23-40` |
| 搜索-only / 兜底渠道语义 | `agent_reach/channels/exa_search.py:16-17`；`channels/web.py:40-41` |
| 外部搜索与 Jina Reader | `agent_reach/skill/references/search.md:9-12`；`channels/web.py:48-67` |
| 反爬页检测 / 大小上限 | `agent_reach/channels/web.py:11,15-31,56-66` |
| 配置路径 / 环境变量回退 / 脱敏 | `agent_reach/config.py:4-6,102-112,159-168,211-233` |
| 原子写 + 600 + 反符号链接 + 回滚 | `agent_reach/config.py:46-96,170-197` |
| 提示词工程（触发词/边界/常驻规则/渐进披露/runbook/版本提醒） | `agent_reach/skill/SKILL.md:3-21,28-56,91-111,144-146` |
| 工具清单与零配置命令 | `agent_reach/skill/SKILL.md:58-129`；`README.md` 支持平台表 |
| 版本 / 依赖 / 包名 | `pyproject.toml`（v1.5.0）；`llms.txt:32` |

---

## 2. 长文 / 综述生成系统

这一组才是「生成知识框架并填充长文」的真正对标对象。它们的共同结构是
**检索 → 结构（提纲/视角/章节）→ 逐节填充 → 校验**，而不是「一次生成一整篇」。

### 2.0 总览

| 系统 | 产出 | 框架怎么来 | 检索 | 核心验证机制 |
|------|------|-----------|------|-------------|
| STORM | Wikipedia 式长文 | 同类文档的 TOC → 归纳 N 个视角 | 外部搜索引擎（可插拔 `rm.py`） | 标题 soft recall / ROUGE / Entity Recall |
| OpenScholar | 带引用的科学综述回答 | 段落锚点草稿 + 自反馈扩展 | 4.5 亿段落自建索引 + S2 API + You.com | ScholarQABench + citation F1 + 专家人评 |
| PaperQA2 | 带引用答案 / 综述 / 矛盾检测 | 固定 section 模板（WikiCrow） | 本地全文索引 + 引文图 + S2/Crossref | LitQA2 + cited-and-unsupported 率 |
| AI Scientist v1/v2 | 完整论文 + 实验 | 想法归档（进化）+ 八节骨架 | Semantic Scholar + Web | 自动 reviewer vs ICLR 人类评审 |
| Agent Laboratory | 研究报告 + 代码 | 八节 LaTeX 骨架 | arXiv API / HuggingFace | 10 名 PhD 人工 1–5 分 |
| Aviary | 可训练语言 agent 环境 | —（训练基础设施） | Wikipedia API / tantivy 本地索引 | SeqQA / LitQA2 / 成本 |
| Coscientist | 化学实验方案与执行 | 四命令动作空间 | Google Search API + 自建文档索引（ada） | 7 化合物专家 5 分制 + 湿实验 |

### 2.1 Stanford STORM（NAACL 2024）

- **定位**：Stanford OVAL（Monica Lam 组）。名称即方法：
  *Synthesis of Topic Outlines through Retrieval and Multi-perspective Question Asking*。
  README 自述为 `An LLM-powered knowledge curation system that researches a topic and generates
  a full-length report with citations.`（[README](https://raw.githubusercontent.com/stanford-oval/storm/main/README.md)）。
  解决的是写作前阶段（pre-writing）：先研究再列提纲。Co-STORM（EMNLP 2024）把单向生成改为
  「人 + 多 agent 圆桌」协作信息寻求。
- **架构要点**：四模块 Knowledge Curation / Outline Generation / Article Generation /
  Article Polishing。**视角不凭空生成**：STORM `prompts an LLM to generate a list of related
  topics and subsequently extracts the tables of contents from their corresponding Wikipedia
  articles`（[§3.1](https://arxiv.org/html/2402.14207v2)），再归纳 N 个 perspective，并强制加入
  一个 `basic fact writer` 保底视角。每个 perspective 起一个 writer–expert 模拟对话：writer 出单问
  → LLM 拆检索式 → 按 Wikipedia *Reliable sources* 规则做 rule-based 过滤 → 合成带引用的回答并入
  参考集 R。提纲两段式：先只用 topic 生成草稿 O_D，再用全部对话记录 refine。成文按节并行，
  检索用 `the section title and headings of its all-level subsections…based on semantic similarity
  calculated from Sentence-BERT embeddings`；最后去重并单独合成 lead。
  **检索是外部搜索引擎，无自建索引**：`rm.py` 提供 YouRM / BingSearch / VectorRM（自有语料）/
  Serper / Brave / SearXNG / DuckDuckGo / Tavily / Google / AzureAISearch。
  抗幻觉主要靠**逐句引用 + 源过滤**，不是模型自检。
  Co-STORM 增补 Moderator（专门用「未被引用」的来源提问，重排分 `cos(i,t)^α(1−cos(i,q))^(1−α)`）、
  mixed-initiative turn policy（`DiscourseManager`）与**动态 mind map**（按语义相似度插节点，
  某概念 >K 条则 reorganize，自底向上清理空概念）；**报告直接用 mind map 当大纲**。
- **训练或推理方法**：纯推理，无训练、无 RL。DSPy zero-shot prompting。Co-STORM 用
  `gpt-4o-2024-05-13` + `text-embedding-3-small`，temperature 1.0、top_p 0.9，
  超参 N,K,L,α = 3,10,2,0.5（[§4](https://arxiv.org/html/2408.15232v2)）。
- **验证与评测**：FreshWiki 100 篇（2022-02 至 2023-09 每月 top-100 most-edited、ORES B 级以上）。
  GPT-4 下标题 soft recall **92.73** vs RAG-expand **91.36**；GPT-3.5 下 86.26 / 40.52；
  消融 w/o Conversation 仅 **77.97**（[Table 3](https://arxiv.org/html/2402.14207v2)）。
  全文：ROUGE-1 **45.82**、ROUGE-L 16.70、Entity Recall 14.10（oRAG 44.26/16.51/12.57）、
  Coverage **4.88**（[Table 2](https://arxiv.org/html/2402.14207v2)）。摘要称 organized 绝对提升
  25%、coverage 10%。Co-STORM：WildSeek 100 条、24 个领域；Depth **3.77**、Novelty **3.05**、
  #Unique URLs **6.04** vs RAG Chatbot 2.94；人类评测 70% 偏好胜过搜索引擎、78% 胜过 RAG chatbot
  （[abs](https://arxiv.org/abs/2408.15232)、[Table 3](https://arxiv.org/html/2408.15232v2)）。
  **编号勘误**：arXiv:2408.05147 实为 Gemma Scope，Co-STORM 正确编号是 **2408.15232**。
- **可复用点**：(1) **用「同类权威文档的目录」当视角先验**——不凭空想分类，先检索同类文档抽 TOC，
  再归纳 N 个 perspective + 一个保底 basic-facts 视角，每视角驱动独立检索线并行执行。
  (2) **提纲两段式：参数化草稿 → 证据重写**，且提纲是可独立评分的中间产物（heading soft recall /
  entity recall），**在写长文前就能验收**。(3) 按「标题 + 全部子标题」检索、按节并行生成，
  最后单独做去重 + lead 合成；若要更动态的框架，用 Co-STORM 的 mind map：每个概念挂一个证据子集，
  >K 条触发 reorganize，报告生成时直接把 mind map 当大纲，避免长文与框架脱节。
- 链接：<https://arxiv.org/abs/2402.14207> · <https://arxiv.org/html/2402.14207v2> ·
  <https://arxiv.org/abs/2408.15232> · <https://arxiv.org/html/2408.15232v2> ·
  <https://github.com/stanford-oval/storm>

### 2.2 OpenScholar（Allen AI + UW，arXiv:2411.14199）

- **定位**：Ai2 与 UW 合作（Akari Asai、Hajishirzi、Pang Wei Koh 等），后被 Nature 接收。
  摘要自述 `a specialized retrieval-augmented LM that answers scientific queries by identifying
  relevant passages from 45 million open-access papers and synthesizing citation-backed responses`
  （[abs](https://arxiv.org/abs/2411.14199)）。解决 LLM 引用幻觉 + 预训练知识过期。
- **架构要点**：四件套 = OpenScholar-DataStore(OSDS) / Retriever(θ_bi) / Reranker(θ_cross) / generator。
  OSDS 基于 peS2o v3（S2ORC 开放获取）：正文 `45 million papers up until October 2024`、
  `Our datastore consists of 234 million passages`（摘要页写 `237 million corresponding passage
  embeddings`）（[html](https://arxiv.org/html/2411.14199v1)）。**检索三路**：自训练 bi-encoder
  （Contriever 继续预训练）取 top-100 近邻；Semantic Scholar API（LM 先产关键词，按引用数取 top 10）；
  You.com 网页检索（限 arXiv/PubMed）。Reranker 为微调 BGE-reranker，并做元过滤
  `limiting the number of passages per paper to three passages` 及引用数归一化。
  **自反馈循环**：初稿 y0 附段落级引用标记 → LM 自产自然语言 feedback（`we set a maximum limit of
  three feedback sentences for efficient inference`）→ 若反馈指出缺内容则**同时生成检索 query**、
  追加段落再重写 y_k。末尾做引用校验 `the LM performs a post hoc insertion`，且
  `we do not remove sentences that lack citation-worthy statements`。
- **训练或推理方法**：推理侧是 test-time 迭代 self-feedback（无 RL）。训练侧为 SFT：微调
  Llama 3.1 8B Instruct，训练数据**由同一推理管线合成**，含 answer generation / feedback generation /
  feedback incorporation 三类样本；采样 1M abstracts、选 10,000 篇 2017 年后论文造 query，
  另取 top 100,000 篇造事实核查与布尔 QA；过滤为 pairwise(y0 vs yT) + 5 分制**须在组织性与
  事实/引用准确性两面均 ≥4.5**；混合 50% 科学域 / 50% 通用域。README：训练集
  `consists of 13k instruction-tuning data`，改版 torchtune，8×A100。
- **验证与评测**：ScholarQABench 含 `2,967 expert-written queries and 208 long-form answers`
  （CS/physics/neuro/biomed）；子集 SciFact 208、PubMedQA 843、QASA 1,375、ScholarQA-CS 100、
  ScholarQA-Bio 1,451、ScholarQA-Neuro 1,308、ScholarQA-Multi 108
  （[blog](https://allenai.org/blog/openscholar)）。摘要：OS-8B
  `outperforms GPT-4o by 5% and PaperQA2 by 7% in correctness`（blog 给出 6.1% / 5.5%）。
  引用：`GPT4o hallucinates citations 78 to 90% of the time`；blog 称 GPT-4o 系 80–95% 不实引用，
  OS-GPT4o 把 citation F1 `from 0.1 to 39.5`。人评：专家偏好 OS-8B / OS-GPT4o 51% 与 70%，
  GPT-4o 32%。成本：OS-8B `100x more cost-efficient than` PaperQA2。
  **逐组件 ablation 数值：未验证。**
- **可复用点**：(1) 把「生成框架 → 填空」实现为**显式循环**：先出带段落锚点的草稿，再让模型自产
  ≤3 条自然语言缺口反馈，**反馈可转化为新检索 query** 并追加证据后重写——框架扩展由反馈驱动而非一次成文。
  (2) 收尾加一道**纯校验 pass**：只对「本应有引用却缺引用」的句子做 post-hoc 引用插入、**不删句**，
  在不牺牲长篇完整性的前提下压低幻觉引用。(3) **拿推理循环当数据工厂**：用 y0/yT 成对比较保留更优者
  （原文称 y0 `preferred over yT around 20% of the time, due to over-editing or increased redundancy`），
  以两面 ≥4.5 分过滤——「迭代非单调、需早停 + 过滤」的可迁移经验；另可搬用
  max-3-passages-per-paper + 引用数先验的多样性/权威重排。
- 链接：<https://arxiv.org/abs/2411.14199> · <https://arxiv.org/html/2411.14199v1> ·
  <https://allenai.org/blog/openscholar> · <https://github.com/AkariAsai/OpenScholar>

### 2.3 PaperQA2（FutureHouse，arXiv:2409.13740）

- **定位**：FutureHouse Inc.（Skarlinski、Cox、Laurent、Braza、Hinks、Hammerling、Ponnapati、
  Rodriques、White）。为**事实性**优化的 agentic RAG，覆盖检索问答、带引用综述、矛盾检测三类真实
  文献任务。README：`High accuracy RAG for answering questions from scientific documents with
  citations`。
- **架构要点**：agent loop 为 `ToolSelector`，四工具可任意顺序调用（README：`The tools can be
  invoked in any order by a language agent`）：(a) **Paper Search**——
  `the agent model transforms the user request into a keyword search`，Grobid 解析
  section/table/citation 后分块入 state；(b) **Gather Evidence**——top-k dense 向量检索 +
  LLM reranking + **contextual summarization（RCS）**，注入引用数/期刊元数据，摘要存入 agent state；
  (c) **Generate Answer**——把最优 evidence summaries 放进 prompt；(d) **Citation Traversal**——
  `exploits the citation graph as a form of hierarchical indexing to add additional relevant
  sources`，取已命中 chunk 的 citers/citees。外部组件：Semantic Scholar / Crossref / Unpaywall +
  本地全文索引（tantivy）；论文注明公开版**不用** Google websearch。抗幻觉：RCS 剔除无关 chunk、
  强制内联引用、允许拒答 `Insufficient information to answer this question`。
  WikiCrow = 5 次调用拼装（4 次 PaperQA2 分节 + 1 次 GPT-4-Turbo 总览）；ContraCrow = 按 section
  切 ≤5000 字符抽 claim → 过滤（≥8/10 分）→ PaperQA2 + 矛盾 prompt → 11-point Likert。
- **训练或推理方法**：纯推理性，无 RL/SFT；增益全来自工具编排 + RCS + 引文遍历。repo `Reproduction`
  提供 LitQA2 train/eval/test splits（test 取自 `futurehouse/aviary-paper-data`），训练在 Aviary。
  关键超参：`answer.evidence_k=10`、`answer_max_sources=5`、temperature=0；ContraCrow 用
  Claude 3.5 Sonnet、chunk 7000、overlap 250。
- **验证与评测**：LitQA2 = `248 multiple choice questions`（147+101）。PaperQA2 precision
  **85.2%±1.1%**、accuracy **66.0%±1.2%**（n=3）；人类专家 **73.8%±9.6%** / **67.7%±11.9%**（n=9）；
  超人类 precision t(8.6)=3.49, p=0.0036，accuracy 无显著差异。PaperQA1 为 36.7% / 76.5%。
  消融：No Agent t(3.7)=3.41, p=0.015；No RCS t(3.92)=9.29, p<0.001；Citation Traversal 的
  DOI recall t(3)=3.4, p=0.022。WikiCrow：240 篇，**1219.0±275.0 words**、491.5±324.0 s、
  **$4.48±$1.02/篇**；cited-and-unsupported **13.5%** vs Wikipedia **24.9%**（p=0.0075）；
  未引用 3.5% vs 13.6%（`3.9x lower`）；precision **86.1%** vs **71.2%**（p=0.0013）；
  reasoning errors 12 vs 26。ContraDetect：**AUC 0.842**；阈值 8 时 73% accuracy、88% precision、
  7% FPR；93 篇得 2.34±1.99 矛盾/篇，70% 经人工验证；42 条无证据陈述 98% 正确选 lack of evidence。
  成本 $1–3/query。
- **可复用点**：(1) **先声明框架、再逐节填充**：WikiCrow 把长文拆成固定 section 模板
  （structure/function/interactions/clinical significance），每节独立跑一次完整检索 → RCS → 生成，
  最后由脚本 stitching。**一个大纲节点 = 一次独立 RAG 调用**，避免单次长上下文生成漂移。
  (2) **RCS 当上下文节流阀**：不把 top-k chunk 直接塞给正文生成，而是先对每个 chunk 生成
  「相对当前 query 的打分摘要」再写作；论文称它让系统 `examine much more text per user question`，
  且是最大增益项（p<0.001）。(3) **引文图当层级索引 + DOI 归属可评测**：命中相关 chunk 后回补其
  citers/citees，并把流程拆成 search → top-k → RCS → attribution 四段 recall 分别度量。
- 链接：<https://arxiv.org/abs/2409.13740> · <https://arxiv.org/html/2409.13740v2> ·
  <https://github.com/Future-House/paper-qa>

### 2.4 The AI Scientist v1 / v2（Sakana AI）

- **定位**：Sakana AI 与 UBC/Oxford/FLAIR（Lu, Lange, Clune, Ha 等）。v1 是「首个面向全自动科学
  发现的完整框架」；v2 解决 v1 对人工代码模板的依赖与线性实验的浅层探索。
- **架构要点**：v1 三阶段 **Idea Generation / Experimental Iteration / Paper Write-up**。
  想法以进化式归档迭代增长，LLM 充当 mutation operator，每条想法含描述、执行计划与
  interestingness/novelty/feasibility 自评分；用 **Semantic Scholar API + web** 过滤雷同文献
  （`discard any idea that is too similar to existing literature`）。实验阶段用代码助手 **Aider**
  规划执行，失败/超时回灌错误**重试最多四次**，循环**最多五轮**；绘图脚本输出图与注释作为写作素材。
  写作按 section 顺序生成（intro→conclusion），提示要求
  `only use real experimental results ... and real citations`；related work 允许 **20 轮**
  Semantic Scholar 检索，bibtex 自动追加；末尾 self-reflection 去重、LaTeX linter 回灌编译错误。
  **Reviewer Agent** 基于 GPT-4o + NeurIPS 评审指南，用 PyMuPDF 解析 PDF，输出
  soundness/presentation/contribution/overall/confidence + 二元决策，叠加 self-reflection、
  1-shot、**response ensembling**，最后 Area-Chair 式 meta-review。
  v2 的 **Experiment Progress Manager** 分四阶段（Preliminary Investigation / Hyperparameter Tuning /
  Research Agenda Execution / Ablation Studies），每阶段有停止条件；配合**并行 agentic tree search**
  （建基于 AIDE），节点记录代码、误差栈、指标、LLM 反馈、图表与 **VLM 反馈**，状态分
  buggy/non-buggy，另有 hyperparameter/ablation/replication/aggregation 专类节点，best-first 并行扩展。
  数据集走 **Hugging Face Hub**。VLM 双阶段介入：树搜索时批判图表（`unclear labels, missing legends,
  or misleading visualizations` 判为 buggy），写作反思阶段校验图与 caption 对齐。引用靠真实实验产物 +
  真实 bibtex + Semantic Scholar；但 v2 承认 `occasionally introduced inaccuracies in citations`。
- **训练或推理方法**：无训练；纯推理期 —— chain-of-thought、self-reflection、few-shot、
  multi-round response ensembling、LLM 驱动的 best-first tree search，以及 Aider 的错误回灌迭代。
- **验证与评测**：v1 评审器在 **500 篇 ICLR 2022 论文**（OpenReview）上：balanced accuracy
  `65% vs. 66%`（AI vs human）、accuracy 0.70、F1 `0.57 vs. 0.49`、AUC `0.65 for both`、
  FNR `0.39 vs. 0.52`、FPR `0.31 vs. 0.17`；两人类评审评分相关性 0.14 低于 LLM 与均值 0.18；
  评审成本 `$0.25 to $0.50`。v2 向 ICLR 2025 ICBINB workshop 提交 3 篇（共 43 篇投稿），一篇得
  **6.33**（个体 6/6/7），`placing it roughly in the top 45% of submissions`，过接收阈值，
  随后按约定撤稿。成本：v1 `<$15 per paper`；v2 实验约 $15–$20/run，写作约 $5。
- **可复用点**：(1) **想法归档 + 评分作为进化选择压**：每条候选自带 novelty/feasibility 数值，
  下一轮生成以旧归档与评审分为条件——可迁移为「目录树节点带自评分、按分扩展」的框架生成搜索。
  (2) **骨架先填、引用后补的两段式写作**：先写 section 骨架并禁止插入引用，再用 20 轮检索集中补
  related work 与 bibtex 自动落盘——**把「引用正确性」变成机械保证而非生成承诺**。
  (3) **产物级校验闭环**：用独立 critic 校验图表—caption—正文引用一致性，把不合格节点标 buggy
  并回灌修改——正是「长文 + 图表 + 引用」防幻觉所需的分层校验器。
- 链接：<https://arxiv.org/abs/2408.06292> · <https://arxiv.org/html/2408.06292v3> ·
  <https://arxiv.org/abs/2504.08066> · <https://arxiv.org/html/2504.08066v1> ·
  <https://github.com/SakanaAI/AI-Scientist>

### 2.5 Agent Laboratory（AMD + JHU，arXiv:2501.04227）

- **定位**：输入**不是**选题而是人类已有的研究想法，输出研究报告 + 代码仓库，允许每阶段插入人工反馈。
  原话：`This framework accepts a human-provided research idea and progresses through three
  stages--literature review, experimentation, and report writing`。
- **架构要点**：固定三阶段流水线 + 角色化 agent：PhD student（文献综述、最终决定是否返工）/
  Postdoc（计划制定、结果解释）/ ML Engineer & SW Engineer（写码跑码、`submit code`）/
  Professor（写作）。两个核心模块：`mle-solver` 用 **EDIT（按行替换）/ REPLACE（整文件重写）**
  两个动作在程序空间做树搜索，维护 top-program 池 + batch-parallelization 防漂移，编译失败重试
  N_rep=3，并有 self-reflection；`paper-solver` 先生成八节 LaTeX 骨架：`This scaffold outlines the
  document structure, dividing it into eight standardized sections: Abstract, Introduction,
  Background, Related Work, Methods, Experimental Setup, Results, and Discussion`
  （[v2](https://arxiv.org/html/2501.04227v2)）。检索无自建索引：文献阶段走 arXiv API，
  `retrieves abstracts of the top 20 papers relevant to the initial query`；写作阶段可再调 arXiv 但
  `although it is not enforced`；数据阶段用 HuggingFace。评审用三个 reviewer agent 模拟 NeurIPS 评审
  （改编自 The AI Scientist）。论文 §5.1 自列 `Challenges with hallucination`——**引用/事实性并未被
  机制强制约束**。
- **训练或推理方法**：无训练，纯推理期编排。程序奖励是 LLM reward model：
  `scores the program on a scale from 0 to 1 considering the outlined research plan, the produced
  code, and the observed output`；外加以 LaTeX 编译 / Python 编译作为硬闸门。
- **验证与评测**：人工评测：15 篇自主生成论文、10 名 PhD 学生按 1–5 打分——o1-preview
  usefulness **4.4/5**、report quality **3.4/5**、experimental quality **2.9/5**；o1-mini 实验质量
  最高 3.2/5；gpt-4o 最低 2.6/5。NeurIPS 式总分 o1-preview **4.0/10**、o1-mini 3.8/10、
  gpt-4o 3.5/10（**低于 NeurIPS 接收均值 5.9**）；**自动评审 6.1/10 vs 人工 3.8/10，即自动评审
  高估 2.3 分**。Co-pilot 工具评分 utility 3.5/5、continuation 3.75/5、satisfaction 3.63/5、
  usability 4.0/5。MLE-Bench 10 个挑战子集：mle-solver **4 枚奖牌（2 金 1 银 1 铜）**，OpenHands
  2 金、AIDE 1 金 1 铜、MLAB 0；超人类中位数 6/10，AIDE 5/10。成本：gpt-4o $2.33 / 1165.4 s，
  o1-mini $7.51 / 3616.8 s，o1-preview $13.10 / 6201.3 s，成功率 98.5% 与 95.7%
  （<https://agentlaboratory.github.io/>）。
- **可复用点**：(1) **骨架先行的长文生成**：先产带占位符的固定 section 骨架，再对每节做 EDIT 增量
  补全，**编译通过才接受**——可直接移植为「先 taxonomy 后正文」。(2) **候选池 + 批量打分**：每步
  并发生成 N 个修改，用 LLM rubric 打 0–1 分，只把最优替换进 top-K 池，用于章节级择优。
  (3) **自评不可信的实证警示**：自动评审比人工高 2.3 分，且 arXiv 引用「不强制」，故知识框架生成
  应把引用核验与事实闸门做成**硬校验**，而非依赖自我评审。
- 链接：<https://arxiv.org/abs/2501.04227> · <https://arxiv.org/html/2501.04227v2> ·
  <https://agentlaboratory.github.io/>

### 2.6 Aviary（FutureHouse，arXiv:2412.21154）

- **定位**：FutureHouse Inc.（Narayanan、Braza、Griffiths、White 等）。**编号勘误**：任务书给的
  arXiv:2312.10003 实为 Google 的 *ReST meets ReAct*（已抓取确认）；**Aviary 正确编号为
  arXiv:2412.21154**。它解决「语言智能体缺少可训练环境与形式化定义」的问题：把智能体建模为求解
  language decision process（动作/观测均为自然语言的 POMDP）的策略，即
  `an extensible gymnasium for language agents`。
- **架构要点**：双库分层。**Aviary 管环境**：`env.reset` / `env.step` 返回
  `(obs, reward, done, truncated)`，通信走 `Message` / `ToolRequestMessage` / `ToolResponseMessage`
  （遵循 OpenAI message 标准），工具经 `Tool.from_function` 由 docstring + 类型标注生成 schema。
  **LDP 管智能体与优化器**：`Agent.get_asv`、`RolloutManager`、`LLMCallOp`；智能体即 stochastic
  computation graph，`enables training of language agent components such as LLM weights, prompts,
  memories, or LLM sampling parameters like temperature`（Figure 1）。五个环境：GSM8K、hotpotQA、
  PaperQA2 Local、Molecular Cloning（SeqQA）、Protein Stability，**无统一多角色分工**。
  检索按环境自带工具：hotpotQA 用 Wikipedia API（`supports access to all of Wikipedia articles
  and sections`）；PaperQA2 Local 改为 **tantivy 本地离线索引**（PDF/text/HTML），规模
  18955/5457/5519 DOIs（train/eval/test），链为 `paper_search` → `gather_evidence`
  （`Perform LLM reranking and contextual summarization given a question on paper_search results`）
  → `gen_answer` → `complete`。**防幻觉靠显式自述 + 负奖励**：`complete(has_successful_answer: bool)`
  让智能体自报答案是否覆盖问题全部要点；PaperQA/Cloning 奖励为 correct=1、**unsure=0.1**、
  incorrect=−1，GSM8K 无效工具调用=−1；本地化时还删掉了 citation traversal 工具。
- **训练或推理方法**：**不用 policy-gradient RL**。先 behavior cloning（对更大模型 rejection-sample
  的高质量轨迹做全量 SFT：SeqQA 种子 2841 条，LitQA2 430 条），再 **expert iteration**：
  rollout → 按 return 超阈值 ρ 过滤 → 入 buffer → cross-entropy SFT（SeqQA 8 个 EI epoch）。
  难度加权采样 `P(task k) ∝ w_k = M·(1 − f_pass^k)`，M=20。推理侧用 **consensus@k 多数投票**
  （蛋白稳定性走 oracle 验证），并丢弃 unsure 与截断轨迹。
  **注意：任务书提到的「decision transformer 提法」在本论文中不存在——未验证。**
- **验证与评测**：训练后 Llama-3.1-8B EI 在 SeqQA 达多数投票 **0.89**（945 rollouts；32→945 样本时
  0.86→0.89），超此前最高 **0.87**（AISI 报告）；**未训练模型只解 1% SeqQA**。LitQA2：未训练 30%
  → EI 后 test **72%**；Claude 3.5 Sonnet agent 0.89 vs 前报 **0.67**，而 Llama EI 单样本即追平人类
  与前报最佳。投票在两地各约 +20 个百分点。成本：SeqQA 每轨迹 $0.07（Sonnet）vs **$0.00066**
  （Llama-3.1-8B EI），人类 $4–$12/题，abstract 称 `up to 100x lower inference cost`。
  数据集：GSM8K 7473 train/1319 test，hotpotQA 112,779 对（评 7405），LitQA2 248 题
  （199 公开/49 留出），SeqQA 150 test（去 10 个 RNA）。
- **可复用点**：(1) 把「生成大纲/分类」与「填正文」拆成同一环境里**两个独立工具**，末尾加
  `complete(has_successful_answer: bool)` 式**自述闸门**，让模型自己声明覆盖率而不是靠提示词自觉。
  (2) 奖励用 **1 / 0.1 / −1 三档**，把「unsure」与「错误陈述」区分开——正适合「有引用但证据不足」
  的章节不被打成与编造同罪。(3) 用 `w_k = M·(1 − f_pass^k)` 按当前通过率**反比采样**训练题，
  把 SFT/拒绝采样预算压到写不好的章节上；推理侧对 8B 小模型投 1000 次票 + 本地索引 +
  rerank/contextual summarization，比对前沿模型单次采样便宜约 100 倍。
- 链接：<https://arxiv.org/abs/2412.21154> · <https://arxiv.org/html/2412.21154v1> ·
  <https://github.com/Future-House/aviary> ·
  <https://arxiv.org/abs/2312.10003>（核对编号：确认为 ReST meets ReAct，非 Aviary）

### 2.7 Coscientist（Boiko et al., Nature 2023）

- **定位**：CMU 化学工程系（Boiko、MacKnight、Kline、Gomes）。GPT-4 驱动的多 LLM 智能体，让 LLM
  自主设计、规划并执行化学实验；论文明确它与同期 Auto-GPT/LangChain 类工作
  `done independently and in parallel`（[PMC 全文](https://pmc.ncbi.nlm.nih.gov/articles/PMC10733136/)）。
- **架构要点**：模块化消息传递架构。主模块 Planner 是
  `a GPT-4 chat completion instance serving the role of an assistant`，用户输入与命令输出都作为
  user message 回注；系统提示把动作空间定义为四个命令：
  `'GOOGLE', 'PYTHON', 'DOCUMENTATION' and 'EXPERIMENT'`。GOOGLE 由独立 LLM Web searcher 实现，
  把提示转成查询、调用 Google Search API 并浏览网页回填；DOCUMENTATION 走**自建索引**——
  `all sections of the OT-2 API documentation were embedded using OpenAI's ada model`，再用距离
  向量检索，ECL SLL 文档另经一个 GPT-4 做摘要压缩；PYTHON 代码执行不依赖 LLM，跑在隔离 Docker
  容器里，出错时 Planner 改写修正代码。抗幻觉靠 grounding：
  `These results show the importance of grounding LLMs to avoid 'hallucinations'`。
- **训练或推理方法**：无任何训练/微调，纯推理期方法——模块化 prompt engineering（Planner 静态
  系统提示）+ 工具调用式 search-interleaved 循环 + 实验失败后自修复代码 + 20 轮预算内用历史产率做
  in-context 迭代优化。（ReAct/CoT 仅作为未来建议被提及。）
- **验证与评测**：六项任务。合成规划 7 化合物、5 分制（<3 即失败）：GPT-4 Web Searcher 在
  acetaminophen / aspirin / nitroaniline / phenolphthalein 上满分，
  `the only one to achieve the minimum acceptable score of three for ibuprofen`；ibuprofen 上
  `All non-browsing models incorrectly synthesized`；Falcon-40B `failed in most cases`。
  样品检索用了 ECL 目录 `all 1,110 Model samples`。机理优化：20 轮上限，占 Suzuki/Doyle 条件空间
  **5.2% 与 6.9%**；指标为 normalized advantage / NMA，GPT-4 两种设定
  `show higher NMA and normalized advantage values`（作者称未必代表性能）。湿实验：Suzuki 产物
  biphenyl 在 **9.53 min** 出峰（m/z 与 76 Da 碎片匹配），Sonogashira 在 **12.92 min** 匹配。
  参数量、API 成本：未验证。
- **可复用点**：(1) 把「框架生成」定为**固定命令集的动作空间**（如 OUTLINE/EXPAND/CITE/CHECK），
  提示里只声明动作契约，拓扑由模型自选。(2) **分类层级检索**用 embedding + 向量检索定位到
  「章节」，再让第二个 LLM 压缩成可写正文的摘要，避免把长文档塞进主上下文。
  (3) 用 NMA 式归一化指标（相对随机基线与最大值的比值）追踪大纲逐轮改进，替代不可比的单轮打分。
- 链接：<https://www.nature.com/articles/s41586-023-06792-0> ·
  <https://pmc.ncbi.nlm.nih.gov/articles/PMC10733136/> · <https://arxiv.org/abs/2304.05332>

---

## 3. RL 训练出来的搜索 agent（Search-R1 一系）

这一组解决的是「**会不会自己搜**」——何时搜、搜什么、搜几次——而不是「框架好不好」。
它们对「生成知识框架」的直接可复用性有限，但有 3 条机制反复出现且高度可迁移：
**(a) 检索到的 token 一律从 loss 中 mask 掉；(b) 纯 outcome 奖励 + 格式硬门禁；
(c) 环境观测 vs 策略输出的严格分离**。

### 3.0 总览

| 系统 | 算法 | 奖励 | 检索环境 | 报告数字（自报，口径互不可比） |
|------|------|------|---------|------------------------------|
| Search-R1 | PPO 默认，兼容 GRPO | 纯 EM 结果奖励 | 独立检索服务（BM25/E5/Google） | 7B Avg EM 0.431 vs RAG 0.304 |
| R1-Searcher | Reinforce++ | 两阶段：检索+格式 → F1+格式(−2) | 自建 29M 段落维基 + Google API | HotpotQA ACC_R 0.648 / ACC_L 0.746 |
| DeepResearcher | GRPO (veRL) | 格式错 −1，否则 word F1 | 真实 web（Serper/Bing）+ 缓存 | 2Wiki MBE 66.6；摘要称 up to +28.9 |
| ASearcher | GRPO（AReaL，全异步） | format×F1 / LLM-as-Judge | 本地维基 RAG + web(Serper+Jina) | GAIA 58.7/74.7；HLE-500 24.6 |
| WebThinker | online iterative DPO | 自采样偏好（正确 > 少工具 > 短） | Bing API(k=10)+Crawl4AI | GAIA 48.5；WebWalkerQA 46.5；HLE 15.8 |
| WebSailor | RFT + DUPO | 0.1×format + 0.9×answer | 外部搜索引擎 + visit | BrowseComp-en 12.0；GAIA 55.4 |
| Tongyi DeepResearch | 定制 GRPO（严格 on-policy） | 纯 0/1 答案正确 | 外部搜索 + 离线维基模拟 | BrowseComp 43.4；GAIA 70.9；HLE 32.9 |

> **反直觉但仍被广泛采用的一点**：上述多数系统**没有引用/grounding 奖励**。
> 它们的「事实性」是检索注入的副产品，而不是被优化的目标。**这正是「长文 + 引用」任务
> 不能直接照搬 RL 搜索 agent 的原因**——引用质量需要像 Deep Research Bench 的 FACT、
> ALCE 的 citation precision/recall 那样被显式度量。

### 3.1 Search-R1（arXiv:2503.09516）

- **定位**：UIUC（Bowen Jin、Jiawei Han 等）+ Google Cloud AI Research。把搜索引擎当**环境**而非
  一次性前置检索，让 LLM 用 RL 学会自主决定何时搜、搜什么、搜几次。作者称它是
  `an extension of reinforcement learning (RL) for reasoning frameworks where the LLM learns to
  autonomously generate (multiple) search queries during step-by-step reasoning with real-time
  retrieval`。
- **架构要点**：单策略 LLM（**无多 agent 角色分工**），搜索引擎 R 被显式建模为环境的一部分；
  基于 veRL + RAGEN。Algorithm 1：生成持续到 `</search>` / `</answer>` / `<eos>`；检测到
  `<search>query</search>` 则 `q←Parse(y_b)`、`d=R(q)`、把结果以 `<information>d</information>`
  追加进 rollout；两者都没有时注入 `My action is not correct. Let me rethink.`；动作预算 **B=4**。
  检索侧不建内部索引，而是独立检索服务（`launch a local or remote search engine server separately
  from the main RL training pipeline`），支持 BM25 稀疏、E5 dense（flat/ANN）、Google/Bing/Brave；
  实验用 **2018 Wikipedia dump + E5，top-3 passages**。上下文：检索内容截断 500 token，最大序列 4096。
  **citation / 抗幻觉机制：论文未描述任何来源标注或引用生成机制**，仅靠检索注入 + EM 奖励间接缓解。
- **训练或推理方法**：RL 训练，非 SFT 主路径。PPO 为默认，兼容 GRPO/reinforce。奖励是**纯结果奖励**：
  `we adopt a rule-based reward system that consists solely of final outcome rewards`，
  即 rφ(x,y)=EM(a_pred, a_gold)，**无格式奖励、无神经奖励模型**。关键技巧 **retrieved-token
  loss masking**：`we introduce loss masking for retrieved tokens, ensuring the policy gradient
  objective is computed only over LLM-generated tokens`（[v5 §3.1](https://arxiv.org/html/2503.09516v5)），
  PPO/GRPO 的 policy loss 与 KL loss 都按 I(y_t) 只对 LLM 生成 token 求和。超参：PPO policy lr 1e-6、
  value 1e-5、500 steps、GAE λ=γ=1、batch 512/mini 256/micro 64、8×H100、vLLM rollout T=1.0
  top-p=1.0、β=0.001、ε=0.2；GRPO group size 5。训练数据为 NQ + HotpotQA 训练集合并。
- **验证与评测**：指标 Exact Match，7 个数据集（NQ、TriviaQA、PopQA、HotpotQA、2WikiMultiHopQA、
  Musique、Bamboogle）。Table 2（Qwen2.5-7B-Base, PPO）Search-R1-base：NQ **0.480**、
  HotpotQA **0.433**、2Wiki **0.382**、Musique 0.196、Bamboogle **0.432**、Avg **0.431**；
  同设置 RAG：NQ 0.349、HotpotQA 0.299、2Wiki 0.235、Musique 0.058、Bamboogle 0.208、Avg **0.304**。
  Qwen2.5-3B：Search-R1-base Avg 0.303 vs RAG 0.270。消融（7B-base, PPO）**w. mask Avg 0.431
  vs w.o. mask 0.343**（Bamboogle **0.432 → 0.108**）。**相对提升口径不一致**：v5 HTML 摘要写
  `24% (Qwen2.5-7B) and 20% (Qwen2.5-3B)`，而 arXiv abs 页摘要与论文引言均写
  `41% (Qwen2.5-7B) and 20% (Qwen2.5-3B)`；两者均已逐字核对，差异如实并存。
- **可复用点**：(1) **控制令牌承载框架结构，提示词只规定格式不规定内容**：模板刻意
  `avoiding any content-specific biases`。做知识框架生成时同理：定义 `<outline>` / `<section>` /
  `<cite>` 等控制令牌，用解析器强制结构，别在提示词里规定章节内容。
  (2) **检索/粘贴进上下文的 token 一律从 loss 中 mask 掉**——最可迁移的一条：参考教材段落被注入
  上下文时，对它们算梯度会让模型退化成「复述素材」。(3) **检索精度直接决定模型是否愿意用证据**：
  top-k=5 噪声反而 `discouraging the model from leveraging retrieved content`，top-k=3 最优。
  给长文填充引用时同样要限制证据条数，**宁可少而准**。
- 链接：<https://arxiv.org/abs/2503.09516> · <https://arxiv.org/html/2503.09516v5> ·
  <https://github.com/PeterGriffinJin/Search-R1>

### 3.2 R1-Searcher（arXiv:2503.05592）

- **定位**：中国人民大学高瓴人工智能学院（Song Huatong、Jiang Jinhao 等，通讯 Wayne Xin Zhao）+
  DataCanvas Alaya NeW。解决 LRM 只依赖内部知识、在时效性或知识密集型问题上
  `leading to inaccuracies and hallucinations` 的问题。
- **架构要点**：单 agent，无多角色分工，核心是**推理-检索在一条解码流中交错**。模型在
  `<think>...</think>` 内插入 `<begin_of_query>...</end_of_query>`，论文称
  `Upon generating <end_of_query>, the process pauses, allowing the extraction and use of the
  query for retrieval`，检索结果以 `<begin_of_documents>...</end_of_documents>` 注回上下文后继续
  推理，最终答案置于 `<answer>` 标签。检索侧是**自建离线索引**：KILT 2019 英文维基
  `100-word passages with appended titles, totaling 29 million passages`，retriever 为
  BGE-large-en-v1.5；在线泛化测试用 Google Web Search API。防幻觉：格式规则明令「模型不得绕过
  检索直接生成文档」、格式奖励/惩罚，以及把检索文档 token 从 loss 中掩掉。单条 rollout 最多检索 8 次。
- **训练或推理方法**：**纯 outcome-supervised RL，无 process reward、无 SFT 蒸馏冷启动**；算法基于
  Reinforce++，含两处改造 `RAG-based rollout and retrieval mask-based loss calculation`。
  **两阶段奖励**：Stage-1 只教「会检索」，`R_retrieval`=0.5（n≥1）/ 0（n=0），`R_format`=0.5 / 0，
  **不看答案正确性**；Stage-2 去掉检索奖励，格式奖励改为 0 / **−2**，答案奖励为词级 F1
  `2*IN/(PN+RN)`。数据筛选用 Qwen-2.5-7B-Instruct 的 rollout 次数分难度 easy(<10)/medium(10–20)/
  hard(>20)：Stage-1 仅 200+150 题，Stage-2 为 4561+3581，合计 **8148 样本**；每题 16 rollouts，
  lr 2e-6，temperature 1.0，γ=1。
- **验证与评测**：四多跳 QA（HotpotQA、2Wiki、Musique、Bamboogle，各采样 500 题，Bamboogle 全
  125 题）。Llama-3.1-8B-Instruct 为骨干：HotpotQA **ACC_R 0.648 / ACC_L 0.746**、2Wiki
  **0.594 / 0.628**、Bamboogle **0.504 / 0.544**；对照 ReARTeR 为 0.424 / 0.434。
  Qwen-2.5-7B-Base 无冷启动：HotpotQA 0.654 / 0.750，2Wiki 0.636 / 0.650，Bamboogle 0.528 / 0.544。
  正文称相对 ReARTeR `improvements of 48.2% on HotpotQA, 21.7% on 2WikiMultiHopQA, and 4.0% on
  Bamboogle according to the LLM-as-Judge metric`；摘要则写作 `up to 48.22% on HotpotQA and 21.72%
  on 2Wiki when using Qwen-2.5-7B-Base`（**两处归属不一致**）。在线搜索 Bamboogle：
  `11.4% performance improvement ... compared to the Search-o1 with 32B parameters`。
  消融 Table 3：Reinforce++ HotpotQA EM **58.4 vs GRPO 53.0**。
- **可复用点**：(1) **两阶段奖励课程**：先只奖励「产出合法结构 + 调用工具」（0.5/0 二值），
  结构稳定后再换成内容质量奖励（F1，格式错扣 −2）——用于「先生成大纲骨架、再填正文」时可先用
  Stage-1 学会合法节点与引用标记，再优化正文覆盖度。(2) **环境观测 loss mask**：把检索片段设为
  special token 并排除出 loss，避免模型学会复述而非引用——填正文阶段可直接照搬，让引用成为
  **外部观测**而非生成目标。(3) 用廉价模型的 rollout 通过率**分层选数据**（<10 / 10–20 / >20 次），
  只取中高难度混合，且证明 **8148 条样本即可激活能力**。
- 链接：<https://arxiv.org/abs/2503.05592> · <https://arxiv.org/html/2503.05592v1> ·
  <https://arxiv.org/html/2503.05592v2>

### 3.3 DeepResearcher（arXiv:2504.03160）

- **定位**：SJTU / SII / GAIR（通讯 Pengfei Liu）。针对 prompt-engineered agent 行为脆弱、
  RAG-based RL 只在静态本地语料上训练的问题。自述是 `the first comprehensive framework for
  end-to-end training of LLM-based deep research agents through scaling reinforcement learning (RL)
  in real-world environments`。
- **架构要点**：主 policy 是单一循环：先推理（`<think>` 包裹，仿 DeepSeek-R1），再发 JSON 工具调用
  `web_search`（返回 title/URL/snippet，固定 top-k 如 10）或 `web_browse`，最后在 `<answer></answer>`
  交付。**浏览外包给独立 web browsing agent**：为每个 query 维护 short-term memory repository，
  逐段读 URL 首屏，判断 `whether to continue reading the next URL/segment or stop`，把相关信息
  追加进记忆并在结束时整体回注主 agent；另有 reading agent 分段提取长网页。工程层：50 节点 CPU 集群
  承接 rollout 工具请求（单批如 4096 次搜索/抓取）、防反爬重试、API 限流（如 200 per second）、
  相同 query **7 天内命中搜索结果缓存**。检索全走外部搜索引擎（Serper / Azure Bing），**无自建索引**；
  **reward 中没有 citation/grounding 项**。
- **训练或推理方法**：GRPO，基于 veRL；**纯 outcome reward**——格式错误得 **−1**，格式正确则取
  word-level F1。工具输出不作为监督信号：`we apply masking to prevent the observation from being
  involved in training`（[v4](https://arxiv.org/html/2504.03160v4)）。Backbone 为
  Qwen2.5-7B-Instruct；每步 256 prompts × 16 rollouts，每条 rollout 至多 10 次工具调用，
  mini-batch 4096。训练集 **80,000 条**（NQ:TQ:HotpotQA:2Wiki = 1:1:3:3），先用 DeepSeek-R1 过滤
  时间敏感/主观/有害问题，再用 **pass@10**（每题采 10 条回答）剔除模型已记忆、无需检索即答对的题。
- **验证与评测**：7 个数据集，512 样本（Bamboogle 全 125）。In-domain（MBE / F1）：NQ
  **61.9/39.6**、TQ **85.0/78.4**、HotpotQA **64.3/52.8**、2Wiki **66.6/59.7**。OOD：MuSiQue
  29.3/27.1、Bamboogle **72.8/71.0**、PopQA 52.7/48.5。摘要原句
  `up to 28.9 points over prompt engineering-based baselines and up to 7.2 points over RAG-based
  RL agents`；前者可对表为 2Wiki MBE **66.6 vs Search-o1 37.7**。训练动态 F1 由 0.375 升至
  `around 0.55`。
- **可复用点**：(1) 主 loop 只负责**规划与选源**，把长文档压缩外包给独立 reading/browsing agent 的
  **per-query 短期记忆**——生成知识框架时可让「定大纲」与「读源填正文」解耦。
  (2) **格式错误直接 −1、结构合法才给内容分**，并 mask 工具 observation：把结构合法性做成硬门禁，
  只让模型自身输出参与学习。(3) **pass@10 污染检测**剔除模型已会的种子，保证框架中的引用来自
  外部证据而非参数记忆。
- 链接：<https://arxiv.org/abs/2504.03160> · <https://arxiv.org/html/2504.03160v4> ·
  <https://github.com/GAIR-NLP/DeepResearcher>

### 3.4 ASearcher（arXiv:2508.07976）

- **定位**：inclusionAI（Ant Research RL Lab）+ 清华 IIIS。论文称开源 agent 达不到专家级
  *Search Intelligence*（`resolve ambiguous queries, generate precise searches, analyze results,
  and conduct thorough exploration`），并点名两个障碍：现有 online RL 把轮数卡在 `e.g. ≤10`、
  开源 QA 数据 `outdated (e.g. HotpotQA), oversimplified, or too small`。解法是大规模**异步** RL +
  自主 QA 合成。
- **架构要点**：agent 极简，只有 search 与 web browser 两个工具，
  `a simple agent design with two basic tools including search and browsing tools, without relying
  on any external LLM`（v1）；**网页摘要由 agent 自身完成并纳入 RL**。检索：local 版用 Wikipedia
  2018 语料的自建 RAG；web 版接外部 **Serper 搜索 + Jina 网页读取**（README 的 `SERPER_API_KEY` /
  `JINA_API_KEY` / `--use-jina`）。**上下文两套策略**：base LLM 用 append-only 全历史；LRM（QwQ）
  丢弃 thinking 只留摘要后的思路与工具调用，且 `only the most recent 25k characters of the history
  are provided to the LRM as additional context`，使输入 ≤10k tokens。训练系统基于 **AReaL，完全异步**：
  轨迹间并行不互相阻塞，rollout 与参数更新彻底解耦，故轮数上限放宽至 **128/轨迹**。反幻觉偏工程：
  合成全程维护 supporting-facts 列表，三级校验（基础质量 / 难度测量 / 答案唯一性）；RL 后涌现
  grounded verification。
- **训练或推理方法**：GRPO（group 内相对优势）；**稀疏轨迹级 reward**——base LLM
  `combines a format reward and F1 score through multiplication`，LRM 则
  `utilize LLM-as-Judge as the reward function and omit format rewards`（Qwen2.5-72B-Instruct 当裁判）。
  **dynamic filtering** 剔除组内 reward 全同（advantage=0）的 query。两阶段 curriculum：第二阶段
  只保留**至少需 5 次工具调用**的题。数据合成用 **Injection（注入外部事实）与 Fuzz（模糊关键细节）**
  迭代加难。
- **验证与评测**：GAIA（text-only 103 例）、xBench-DeepSearch、Frames、HLE-500，LLM-as-Judge 报
  Avg@4/Pass@4。表 4：**ASearcher-Web-QwQ-v2** 得 GAIA **58.7/74.7**、xBench **51.1/75.0**、
  Frames **74.5/85.5**；v1 为 52.8/70.1、42.1/68.0、70.9/84.0；**Search-R1-32B 仅 28.6/43.7、
  19.5/37.0、44.1/61.0**。RL 增益 `+15.0, +22.4, and +14.6 improvements on GAIA, xBench-DeepSearch
  and Frames`。零样本外挂摘要工具 + test-time search (K=16)：GAIA **71.8**、xBench **75.0**、
  Frames **83.4**、HLE-500 **24.6**。规模：14,107 seeds → 25,624 条终选（均 4.27 injections /
  2.10 fuzzes），合成池 `134k high-quality samples, with 25.6k requiring external tools`；开源过滤
  304k → 16k；两套各 35k 训练集；ASearcher-Web-QwQ 约 **16k H800 GPU hours**；训练中出现
  `tool calls exceeding 100 turns and output tokens exceeding 400k`。
  **版本差异**：v1 摘要记 `40 turns / 150k tokens`，v4 与 README 更新为 100 turns / 400k，
  引用时以 v4 为准。
- **可复用点**：(1) 用 **Injection/Fuzz 造「不检索就写不对」的任务**，并让 supporting facts 充当
  **引用真值台账**——每个断言生成时即绑定可核对来源，天然成为 citation/反幻觉校验器。
  (2) 两阶段 curriculum 直接映射「先写粗纲铺开难度，再只喂需 ≥5 次工具调用的章节任务」以激活长程综合。
  (3) **reward 分层**：结构化短输出用 format×F1 乘法保证可解析，长文改用 LLM-as-Judge 并去掉 format
  reward；配合 dynamic filtering 丢弃 advantage=0 的 prompt，避免长文 RL 空转。
- 链接：<https://arxiv.org/abs/2508.07976> · <https://arxiv.org/html/2508.07976v4> ·
  <https://arxiv.org/html/2508.07976v1> · <https://github.com/inclusionAI/ASearcher>

### 3.5 WebThinker（RUC-NLPIR 等，NeurIPS 2025，arXiv:2504.21776）

- **定位**：中国人民大学 RUC-NLPIR（Xiaoxi Li、Jiajie Jin、Zhicheng Dou 等）+ BAAI + Huawei
  Poisson Lab。解决 LRM 依赖静态内部知识、无法做多步网页级深研并产出综合报告的问题。自述
  `empowers LRMs to autonomously search the web, navigate among web pages, and draft reports
  during the reasoning process`。
- **架构要点**：两种模式——Problem-Solving Mode（**Deep Web Explorer**）与 Report Generation Mode
  （**Autonomous Think-Search-and-Draft**）。Deep Web Explorer 是层级式工具：主 LRM 只发信息需求，
  Explorer 自己跑内部推理链，只用两个原语——搜索引擎 T_s 与导航 T_n（点击链接/按钮），递归搜索后
  返回压抑摘要。工具靠特殊 token 调用：`<|begin_search_query|>`、`<|begin_click_link|>`、
  `<|begin_write_section|>`、`<|begin_check_article|>`、`<|begin_edit_article|>`，生成在闭合 token
  处暂停。**写作/检查/编辑由 assistant LLM（Qwen2.5-Instruct）在后台执行**，主 LRM 只做编排：
  `These tools are implemented by an assistant LLM, separating the complex task orchestration
  performed by the main LRM from the detailed text manipulation`。Report Checking 特别省 context：
  `This command requests the current outline of the report. The system extracts all section and
  subsection titles to form the outline`。检索：外部搜索引擎（非自建索引）——
  `Bing Web Search API (US-EN region, k=10) with content fetched via Crawl4AI`，官方 repo 另支持
  Google Serper API。所有探索过的页面进入 **document memory M**，写作工具按 top-k 取回。
  **逐句引用标注机制：未验证**（靠 M grounding 与 check/edit 迭代）。
- **训练或推理方法**：推理期即 think-search-draft 交错 + token 触发工具。训练为 **on-policy
  iterative online DPO**：自采样 n 条轨迹，偏好判据依次为 (1) 答案正确/报告质量，
  (2) **工具调用更少者优先**，(3) 同等条件下**更短者优先**；DPO 更新后重新采样并重置参考策略。
  规模：`2 iterations of online DPO with a max sequence length of 32,768`；R1 骨干另做 cold-start SFT，
  用 `7.8k trajectories from QwQ-32B WebThinker`。
- **验证与评测**：GPQA diamond 198 题、GAIA 文本子集 103 题、WebWalkerQA 680 题、HLE 随机抽 500 题、
  Glaive 30 题。Table 1/2 Pass@1：WebThinker-32B Base→RL 为 GPQA Avg **68.7→70.7**、GAIA Avg
  **44.7→48.5**、WebWalkerQA Avg **41.9→46.5**、HLE Avg **13.0→15.8**；对照 Search-o1-32B 为
  67.2 / 39.8 / 34.1 / 10.8。论文文字称 `+22.9% on WebWalkerQA and +20.4% on HLE`、
  `+8.5% on GAIA and +21.5% on HLE`；摘要另称
  `surpasses Search-o1 by 21.9% and 36.2% on the GAIA and HLE datasets`（**多处口径不一，已逐字核对**）。
  消融 Avg：完整 RL **45.4**、offline DPO 43.2、Base 42.1、w/o Deep Web Explorer 38.3、
  w/o Link Clicking 42.6；报告侧 RL **8.1 vs Gemini2.0 Deep Research 7.9**，w/o Auto. Report Draft 6.6。
  R1-7B 相对 direct generation 提升 `174.4% (GAIA) and 422.6% (WebWalkerQA)`。
- **可复用点**：(1) **把「检查大纲」做成廉价工具**：check 只回抽出的章节/子节标题而非全文，
  形成低成本结构反馈环，适合先定 taxonomy 再填正文。(2) **写作工具与编排分离**：draft/edit 由
  assistant LLM 接收 (编辑指令 e, 当前报告 r, top-k 文档) 生成 r_new，主 agent 只决定何时写哪节——
  **正文永不进主推理上下文**。(3) **无金标偏好构造**：正确性优先、工具次数次之、长度第三，
  自采样对即可训长文生成，无需人工参考答案。
- 链接：<https://arxiv.org/abs/2504.21776> · <https://arxiv.org/html/2504.21776v2> ·
  <https://github.com/RUC-NLPIR/WebThinker>

### 3.6 WebSailor / WebDancer（Alibaba Tongyi Lab）

- **定位**：Tongyi Lab, Alibaba Group。WebWalker/WebWalkerQA（2501.07572, ACL 2025）→ WebDancer
  （2505.22648, NeurIPS 2025）→ WebSailor（2507.02592）。解决的问题：开源模型在 BrowseComp 上
  `near-zero accuracy`，因为训练数据只覆盖 Level 1/2（低不确定性或多跳固定路径），缺少 Level 3——
  `high uncertainty and high difficulty in its reduction`、无预设解题路径的任务。
- **架构要点**：**ReAct 循环** Thought–Action–Observation，动作空间 `{search, visit, answer}`；
  thought 用 `<think>`、observation 用 `<tool_response>`、终止于 `<answer>`。WebSailor 的 search
  observation：`10 titles, snippets, and their corresponding URLs`；visit 的 observation 是
  `a summary of the webpages, tailored to the 'goal' specified in the LLM's action`。WebDancer 同构：
  visit 的 observation 是 `the evidence and summary, generated by a summarizer model M_s`——
  **goal 条件化摘要即其上下文压缩与证据锚点**；search 参数为 query + `filter_year`，visit 为
  `goal` + `url_link`。**上下文管理**：丢弃 LRM 冗长原生 thought，仅保留成功的 action–observation
  序列，再用另一模型重建 `short-CoT` 式简洁 thought。无自建索引，依赖外部搜索引擎 + 页面 visit。
  反幻觉：轨迹过滤三阶段（validity / correctness / quality），质量项为 Information Non-redundancy、
  Goal Alignment、Logical Reasoning and Accuracy。WebWalker 为 explore-critic 多智能体遍历框架。
- **训练或推理方法**：**SailorFog-QA 合成**：Wikidata SPARQL 取模糊实体 → 随机游走式扩张知识图谱
  （抑制线性链）→ 子图采样 + 信息混淆（`a precise date is transformed into a vague period
  ('in the early 2010s')`）。**RFT 冷启动**：`just over 2k high-quality examples`；过滤 >32k tokens 的
  轨迹、保留 `more than 55 tool calls` 者；mask observation tokens 不计 loss。**DUPO**：训练前剔除
  8 rollouts 全对的过易样本，训练中复制同批 std≠0 样本填批，比 DAPO 动态采样
  `approximately 2–3 times speedup`；group-relative advantage + DAPO token-level clip；
  奖励 `R_i = 0.1*R_i^format + 0.9*R_i^answer`。RL 限 50 步。WebDancer：crawlQA（爬站递推生成 QA）+
  e2hQA（SimpleQA 实体迭代改写，答案不变、步数可控）；短 CoT 用 GPT-4o，长 CoT 用 QwQ-Plus；RL 用 DAPO。
- **验证与评测**：WebSailor Table 1：WebSailor-72B — BrowseComp-en **12.0**、BrowseComp-zh **30.1**、
  Xbench-DeepSearch **55.0**、GAIA **55.4**；WebSailor-32B — 10.5 / 25.5 / 53.3 / 53.2；
  对照 DeepResearch‡ — 51.5 / 42.9 / – / 67.4。难度对照 Table 2（pass@1, ReAct）：SailorFog-QA 上
  o4-mini **47.3**、DeepSeek-R1 **38.9**；WebDancer-QA 上 90.2 / 84.4；BrowseComp-en 上
  **26.3 / 9.5**。WebDancer 正文：`Our best-performing model achieves a Pass@3 score of 64.1% on
  GAIA and 62.0% on WebWalkerQA`（主表 WebDancer-QwQ: GAIA Avg 51.5、WebWalkerQA 47.9）。
  数据规模：GAIA 466、WebWalkerQA 680、BrowseComp 1,266 例。**DUPO 的 2–3× 加速为自报，未独立复现。**
- **可复用点**：(1) **图约束的题目合成**：先在图结构上采子图（保证答案可推导、路径非唯一），
  再对节点属性做分级模糊化。生成知识框架时可直接对应：**大纲/分类的拓扑由图上采样决定，难度由
  模糊化强度旋钮控制**，而非事后拆解已有正文。(2) **结构–正文分离监督**：只沿用专家轨迹的动作序列
  （what/how），用另一模型补写每步 thought（why），并对 observation token 屏蔽 loss。写教科书式长文
  时可复刻：框架由检索路径锁定，正文由廉价模型按 short-CoT 填充，填充内容不进监督信号。
  (3) **难度自适应批次**：先用少量题筛掉过易样本，再在同批内复制高方差样本，避免为凑 batch 做
  顺序 rollout。
- 链接：<https://arxiv.org/abs/2507.02592> · <https://arxiv.org/html/2507.02592v1> ·
  <https://arxiv.org/abs/2505.22648> · <https://arxiv.org/html/2505.22648v3> ·
  <https://arxiv.org/abs/2501.07572>

### 3.7 Tongyi DeepResearch（Alibaba，arXiv:2510.24701）

- **定位**：阿里通义实验室 Tongyi DeepResearch Team。面向长时程、深度信息检索的 agentic LLM，
  `specifically designed for long-horizon, deep information-seeking research tasks`。基于
  Qwen3-30B-A3B-Base，**30.5B 总参数、每 token 仅激活 3.3B**。
- **架构要点**：主干是 vanilla **ReAct** 的 Thought/Action/Observation 循环；动作空间为五个工具：
  **Search、Visit、Python Interpreter、Google Scholar、File Parser**——检索走外部搜索引擎/API
  （README 明示 **Serper 搜索、Jina 网页读取**），**不建自有索引**，另有基于 **2024 Wikipedia 的
  离线 RAG 模拟环境**。**上下文管理用 Markovian state reconstruction**：不喂完整历史，而是重构
  工作区，只含问题 q、`an evolving report S_t serving as compressed memory, and the immediate
  context from the last interaction`；最终动作 `a_T, constitutes the generation of an in-depth
  report for the user`。**Heavy Mode** 做 test-time scaling：n 个并行 agent 各产出压缩报告 S_T^u，
  再由 synthesis model 汇总，`enables the synthesis model to assess n diverse solution strategies
  within a manageable context window`。统一 sandbox 提供 QPS 限流、缓存、超时重试与备用搜索 API
  故障转移，`abstracts tool invocation into a deterministic interface`；rollout 建在 **rLLM** 上做
  step-level 异步。**论文未描述独立的引用校验/反幻觉模块：未验证。**
- **训练或推理方法**：三阶段。(1) **Agentic CPT** 两段式 mid-training，上下文 32K→128K，NTP loss，
  语料为合成的 Question / Planning / Reasoning / Decision-Making 行为数据。(2) **SFT 冷启动**，
  40K→128K 两段，混合 ReAct Mode 与 Context Management Mode 轨迹 + rejection sampling。
  (3) **Agentic RL**：定制 GRPO，`strictly on-policy`，
  `The reward is a pure 0 or 1 signal of answer correctness`，token-level policy gradient +
  clip-higher + leave-one-out 优势，并过滤无效负样本；自动 data curation 只保留中等难度题、
  后台刷新数据池；收尾对同源变体做**加权参数合并**。推理侧可选 ReAct 或 Heavy。
- **验证与评测**：7 个公开基准，Avg@3。Table 1：HLE **32.9**、BrowseComp **43.4**、
  BrowseComp-ZH **46.7**、GAIA **70.9**、xbench-DeepSearch **75.0**、WebWalkerQA **72.2**、
  FRAMES **90.6**。xbench-DeepSearch-2510 为 55.0。Heavy Mode：HLE 38.3%、BrowseComp-ZH 58.1%、
  BrowseComp 58.3%。Pass@3：BrowseComp **59.64**、BrowseComp-ZH **63.67**、HLE **45.9**。
  SFT 数据 `Over 20% of the samples exceed 32k tokens and involve more than 10 tool invocations`。
  评测参数 temperature 0.85、top-p 0.95、repetition penalty 1.1、最多 128 次工具调用；
  GAIA 用 full validation set（166 examples），BrowseComp 1266、BrowseComp-ZH 289、WebWalkerQA 680。
  **DeepResearch Bench 未在该报告中评测：未验证。**
- **可复用点**：(1) **Markov 化状态**：把「大纲 + 已写正文摘要 S_t」作为唯一压缩状态，每步只回灌
  S_{t-1} 与上一步动作/观察，即可在固定上下文内写任意长度教材，且强制每步显式合成信息、按需更新框架。
  (2) **Heavy Mode 的「并行产出压缩稿 → 单次 synthesis 汇总」结构**：n 个 worker 各交一节的大纲级
  digest，由整合模型在 digest 上合并，而不是把原始来源塞进上下文。
  (3) **难度课程化**：用可控 atomic operations 调节难度，并过滤「总是对/总是错」的样本，只留中等难度；
  生成教材时可将「大纲扩充算子」设计为可自动验证的同类算子。
- 链接：<https://arxiv.org/abs/2510.24701> · <https://arxiv.org/html/2510.24701v1> ·
  <https://arxiv.org/html/2510.24701v3> · <https://github.com/Alibaba-NLP/DeepResearch>

---
