# Ariadne

借助 agent 快速入门专业领域的**学习状态管理容器**——知识图谱 + 知识卡片 + 费曼检查闭环。名字取自阿里阿德涅的线团：在术语迷宫里不迷路。

## 三层结构

| 层 | 载体 | 职责 |
|---|---|---|
| 事实源 | 应用数据目录下的会话事件流（JSONL） | append-only，含 branch/parent 指针 |
| 投影 | SQLite（`docs/db-schema.sql` 是唯一 schema 来源） | 17 张表：图谱 / 术语 / 路径 / 信号 / 卡片 / 笔记 / 作答 / 研究计划 / 分章规格 |
| 调试台 | `ariadne-cli` CLI | 跑管线（`generate`）、查状态（`inspect`） |
| 桌面端 | gpui（`crates/ariadne-gpui/`） | 四视图（会话 / 知识地图 / 费曼检查 / 生成）+ 设置 + 资料抽屉 |

## 核心能力

- **生成管线**：消歧 → 计划 → 检索 → 构建 → 分章规格 → 交付。阶段输出是**结构化事件**（JSON Lines），不是 token 流水账，UI 可消费同一条流。
- **工具层校验器**：结构硬标准（深度默认 3 层、最多 5 层 / 一级分支 5–8 / 证据词表 / DAG 无环）在**工具层**拦截，违规拒收不落库——不靠提示词自觉；节点总数由内容决定，不设硬限。
- **落卡治理**：三类理由（新概念 / 用户标记 / 可复用结论）才落卡，查重拒绝新增，creator 由系统注入——模型自称不算。
- **行为信号**：问过什么、检查错哪类，落 `behavior_signal` 并用 `event_seq` 指回事件流，作为调提示词与检查策略的依据。
- **来源指纹**：来源分【锚定】【目录级】【参考】三档，每条带 fingerprint，节点可挂多源、冲突显式共存不静默选边。
- **桌面端**：gpui 视图直调 `ariadne-pipeline`（无 IPC），只做事件接线与呈现；
  同一份 `snapshot` / 会话投影口径 CLI 与桌面端共用。

## 下载

桌面端通用包见 [GitHub Releases](https://github.com/Yoak3n/Ariadne/releases/latest)：Linux
（tar.gz）、macOS（zip，内含 `Ariadne.app`）、Windows（NSIS 安装程序）；安装步骤与运行期依赖写在
包内的 `README.md`（源码里是 [packaging/](packaging/)）。macOS / Windows 的包未签名 / 未公证，
首次打开需要手动放行（包内说明）。

## 目录结构

```
├── AGENTS.md                    # 代码组织与维护者约定（改代码前先读）
├── crates/                      # 成员用 glob：crates/*
│   ├── ariadne-agent/           # agent 能力层：驱动 + 通用工具 + 领域工具 + 画像
│   ├── ariadne-gpui/            # 桌面交付面：四视图 + 设置 + 资料抽屉（直调领域层）
│   ├── ariadne-cli/             # 终端交付面：generate / chat / check / inspect / eval
│   ├── ariadne-pipeline/        # 领域层 crate：三条线 + 17 张表 + 校验 + 读侧
│   │   ├── prompts/             # 提示词段（核心段 + 各线阶段段，是数据不是代码）
│   │   └── src/
│   │       ├── assemble/        # ★ 统一装配 assemble_agent（三条线共用）
│   │       ├── research/ chat/ check/   # 三条线的编排（建课 / 学习 / 检查）
│   │       ├── db/              # 17 张表：types / write* / read / util
│   │       ├── graph/           # 图谱契约：types / parse / validate
│   │       ├── run/             # 一次运行的外壳：stage / events / report / llm / search / config
│   │       └── prompts/         # 段常量 / 清单 / 显式段序
│   └── ariadne-tavily/          # Tavily 独立客户端：多 key 轮转负载均衡
├── docs/
│   ├── adr/                     # 架构决策记录（为什么这么定）
│   ├── code-organization.md     # 同类项目代码组织调研 + 分级建议
│   ├── db-schema.sql            # 唯一 schema 来源
│   ├── framework.md             # 数据/领域框架说明（17 张表的职责与接缝）
│   ├── development.md           # 开发指引
│   ├── gpui-port-gaps.md        # gpui 换壳尚未移植的能力清单
│   └── handoff.md               # 换机器交接（依赖 / 进不了库的东西 / 已知坑）
├── fixtures/golden/python.md    # 手写 golden fixture（Python）
├── packaging/linux/             # Linux 包材料：.desktop / 占位图标 / 安装说明
├── packaging/macos/ packaging/windows/   # macOS .app 的 Info.plist、两平台的安装说明
├── runs/                        # 评测跑批产物（gitignore）；状态库 / 会话 / 配置在应用数据目录
└── scripts/                     # 结构检查（Rust 分层 / 依赖方向 / 行数）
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

## 许可证

MIT OR Apache-2.0，见 [LICENSE-MIT](LICENSE-MIT) / [LICENSE-APACHE](LICENSE-APACHE)。
