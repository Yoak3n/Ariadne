# Ariadne

借助 agent 快速入门专业领域的**学习状态管理容器**——知识图谱 + 知识卡片 + 费曼检查闭环。名字取自阿里阿德涅的线团：在术语迷宫里不迷路。

## 三层结构

| 层 | 载体 | 职责 |
|---|---|---|
| 事实源 | `runs/session-<领域>.jsonl` | 会话事件流，append-only，含 branch/parent 指针 |
| 投影 | SQLite（`docs/db-schema.sql` 是唯一 schema 来源） | 11 张表：图谱 / 术语 / 路径 / 信号 / 卡片 |
| 调试台 | `ariadne` CLI | 跑管线（`generate`）、查状态（`inspect`） |
| 桌面端 | Tauri 2 + Vue 3（`src-tauri/` + `src/`） | 读侧可视化：概览 / 节点树 / 来源 / 卡片 / 信号 |

## 核心能力

- **五阶段管线**：消歧 → 校准 → 检索 → 构建 → 交付。阶段输出是**结构化事件**（JSON Lines），不是 token 流水账，UI 可消费同一条流。
- **工具层校验器**：结构硬标准（节点 20–40 / 深度 ≤3 / 一级分支 5–8 / 证据词表 / 环境指引组五条 / DAG 无环）在**工具层**拦截，违规拒收不落库——不靠提示词自觉。
- **校准三参数**：用途 / 基础 / 预算只决定深浅与先后次序，**不砍分支**；代填假设会显式标注来源，生成后可回填（CLI `calibrate` 或左栏表单），便于复验。
- **落卡治理**：三类理由（新概念 / 用户标记 / 可复用结论）才落卡，查重拒绝新增，creator 由系统注入——模型自称不算。
- **行为信号**：问过什么、检查错哪类，落 `behavior_signal` 并用 `event_seq` 指回事件流，作为调提示词与检查策略的依据。
- **来源指纹**：来源分【锚定】【目录级】【参考】三档，每条带 fingerprint，节点可挂多源、冲突显式共存不静默选边。
- **桌面端读侧**：Tauri 命令层只做薄适配（`commands/`），投影逻辑放可单测的 `core/`，
  前端按类型 / 传输 / 状态 / UI 分文件；同一份 `snapshot` 聚合口径 CLI 与 GUI 共用。

## 目录结构

```
├── AGENTS.md                    # 代码组织与维护者约定（改代码前先读）
├── crates/                      # 成员用 glob：crates/* + src-tauri
│   ├── ariadne-agent/           # agent 能力层：驱动 + 通用工具 + 领域工具 + 画像
│   └── ariadne-pipeline/        # 领域层 crate：三条线 + 11 张表 + 校验 + 读侧 + CLI
│       ├── prompts/             # 提示词段（core + s1–s5，是数据不是代码）
│       └── src/
│           ├── agent/           # ★ 统一装配 assemble_agent（三条线共用）
│           ├── bin/ariadne.rs   # CLI 入口（薄壳）
│           ├── cli/             # 调试台：task / generate / report / inspect
│           ├── db/              # 11 张表：types / write* / read / util
│           ├── graph/           # 图谱契约：types / parse / validate
│           ├── run/             # 一次运行的外壳：stage / events / report / llm / search / calibration
│           └── prompts/         # 段常量 / 清单 / 显式段序
├── docs/
│   ├── adr/                     # 架构决策记录（为什么这么定）
│   ├── code-organization.md     # 同类项目代码组织调研 + 分级建议
│   ├── db-schema.sql            # 唯一 schema 来源
│   ├── framework.md             # 数据/领域框架说明（11 表接缝）
│   ├── development.md           # 开发指引
│   └── handoff.md               # 换机器交接（依赖 / 进不了库的东西 / 已知坑）
├── fixtures/golden/python.md    # 手写 golden fixture（Python）
├── runs/                        # 运行档案：事件流 / 状态库 / 日志（gitignore）
├── scripts/                     # 结构检查（分层 / Rust / 类型镜像）+ 抓界面（cdp.mjs）
├── src/                         # Vue 前端：types / api / composables / lib / components
└── src-tauri/                   # Tauri 后端：app / shell / core / config / commands
```

## 理念对照

| 理念 | 落地方式 |
|---|---|
| 硬约束不靠提示词 | 提示词只引导；结构标准 enforce 在工具层校验器，违规拒收 |
| 幻觉可见 | 每条结论标依据等级三档，节点级强制、禁止自造等级词 |
| 术语不爆炸 | 术语前置未接触即标「待补」，不递归展开 |
| 历史不覆盖 | 事件流 append-only；SQLite 是投影，重跑 = 新 domain 行 |
| 环境不代装 | 环境与工具以【指引】级入图，只给获取与上手步骤，不作验收对象 |

## 开发指引

环境要求、快速开始、日常开发入口见 [docs/development.md](docs/development.md)；
**换一台机器开发**（依赖仓库放哪、哪些东西进不了库、已知的坑）见 [docs/handoff.md](docs/handoff.md)。
