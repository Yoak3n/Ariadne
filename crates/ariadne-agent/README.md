# ariadne-agent

Ariadne 自有的 **agent 能力层**。cos 只做框架（契约 + 装配 + 会话事实源），
这一 crate 实现插件侧：驱动器、通用工具、画像组装。

## 分层

```
cos（框架）                          ariadne-agent（插件侧）
├── core::Context（DI / 事件总线）    ├── driver/    turn/step 驱动（注册为 ariadne-loop）
├── session（JSONL 事实源 / 不变量）   ├── tools/     fs / web / html
├── tools::{Tool, ToolRegistry}       ├── toolbox.rs 按能力产出工具子集
├── agent::{Agent, AgentFactory}      ├── builtin.rs 不同能力的现成画像
├── llm::LlmAdapter                   └── profile.rs 提示词段 + 工具集 + 模式选项 → agent
└── system_prompt::PromptSections
```

## 驱动注册（关键机制）

cos 的 `assemble` 内部固定执行 `agents.set_driver(config.agent_driver 或 "loop")`，
且 `AgentRegistry` 的工厂只能设一次。所以自定义驱动必须在 `assemble` **之前**进
inventory 注册表：

1. `driver` 里用 `cos::agent::agent_factory!("ariadne-loop", build_ariadne_loop)` 静态注册；
2. 调用方在 `assemble` 前调用 `ariadne_agent::anchor()`（引用工厂符号，防止链接器
   丢弃 inventory 静态表）；
3. `RunConfig.agent_driver = Some(ariadne_agent::ARIADNE_LOOP_DRIVER_ID.to_string())`。

`crates/ariadne-pipeline` 的三处装配（`cli/generate.rs`、`chat/trunk/mod.rs`、
`check/mod.rs`）都已切到该驱动。

## 组装不同能力的 agent

```rust
use ariadne_agent::builtin;
use ariadne_agent::toolbox::Toolbox;
use ariadne_agent::tools::fs::Workspace;

let toolbox = Toolbox::new(Workspace::new("/path/to/workspace"));
let profile = builtin::research_agent(&toolbox, "research-1").model("deepseek-v4.1-flash");
let (app, agent) = ariadne_agent::profile::assemble(&profile, adapter, None).await?;
```

现成画像：`file_agent` / `web_agent` / `research_agent` / `full_agent`。
能力 = 工具子集；一个画像 = 一个独立装配的 root（cos 的工具面是 root 级）。

## 工具清单

| 工具 | 参数 | 说明 |
|---|---|---|
| `read_file` | `path`, `offset?`, `limit?` | 工作区内文本文件，带行号 |
| `write_file` | `path`, `content` | 自动建父目录，覆盖写 |
| `list_dir` | `path?`, `recursive?` | 列目录 |
| `glob` | `pattern`, `limit?` | 相对工作区根的 glob |
| `fetch_url` | `url`, `max_bytes?` | 抓单页，HTML 转正文 |
| `crawl` | `url`, `max_pages?`, `max_depth?` | 同域 BFS 多页 |

文件工具的所有路径都经 `Workspace::resolve`，`..` 逃逸与根外绝对路径被拒绝。
