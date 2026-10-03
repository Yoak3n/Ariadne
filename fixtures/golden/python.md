# Python · Golden Fixture（用户手写基准）

> **用途**：0.1.0 初始图谱生成管线的对照基准（ground truth）。
> **立档**：2026-09-30，用户手写（mermaid 原文照存，先于任何管线输出完成）。

## 原文（用户手写，mermaid）

```mermaid
graph TD
  A[Python 入门] --> B[环境与工具]
  A --> C[语言核心]
  A --> D[标准库]
  A --> E[工程化]
  A --> F[应用方向]

  B --> B1[安装 Python 3.11+]
  B --> B2[VS Code / PyCharm]
  B --> B3[终端基础]
  B --> B4[venv 虚拟环境]
  B --> B5[pip 包管理]
  B --> B6[Git 基础]

  C --> C1[变量与类型]
  C1 --> C2[运算符 / 输入输出]
  C2 --> C3[条件与循环]
  C3 --> C4[容器 list/tuple/dict/set/str]
  C4 --> C5[函数]
  C5 --> C6[模块与包]
  C6 --> C7[异常与文件]
  C7 --> C8[面向对象]
  C8 --> C9[进阶：生成器/装饰器/类型注解]

  D --> D1[pathlib/json/csv]
  D --> D2[datetime/re/random]
  D --> D3[collections/itertools]
  D --> D4[logging/subprocess]

  E --> E1[项目结构]
  E --> E2[Git 工作流]
  E --> E3[pytest]
  E --> E4[ruff/black/mypy]
  E --> E5[README/依赖管理]

  F --> F1[Web：FastAPI/Django/Flask]
  F --> F2[数据：pandas/numpy]
  F --> F3[自动化/爬虫：requests/bs4]
  F --> F4[AI：后续数学+框架]
```

## 规范化读法（用于对照；待用户确认一处）

- **树挂载**：`A Python 入门` = 根；`B 环境与工具 / C 语言核心 / D 标准库 / E 工程化 / F 应用方向` = 一级分支（5 个）
- 二级叶子：B1–B6（6）、C1–C9（9）、D1–D4（4）、E1–E5（5）、F1–F4（4）
- **规模**：总节点 34，深度 ≤3（根=1，分支=2，叶子=3）——符合 20–40 / depth≤3 预算
- **依赖边 8 条**（语言核心学习链）：`C1→C2→C3→C4→C5→C6→C7→C8→C9`（先学左后学右）
- B / D / E / F 内部无箭头 → 并列兄弟，不设依赖边
- ⚠️ **已确认**（2026-10-03）：C 链的箭头按"依赖边"读（叶子都在第 3 层，不是更深的树层级）——本骨架已就地入库，见下

## 机器形态（入库用）

`python.graph.json` 是本文 mermaid 的**机器形态**（管线 `GraphSpec` 形状），由 `ariadne import` 直接落库：

```
cargo run -p ariadne-pipeline -- import Python --graph fixtures/golden/python.graph.json
```

改本文件的人请注意：**能入库的是那份 JSON**，mermaid 仅供人读，两者改动要同步。

## 管线输入参数（模拟导读校准答案，跑管线固定用这套）

- 学习用途：（待补）
- 已有基础：（待补）
- 时间预算：（待补）

## 备注（可选）

- 你当年入门时最重要 / 最有收获的分支：（待补）
- 初学者最容易卡住的点：（待补）

---

### 对照说明（写 fixture 的人不用管）

- 验收"结构"时，管线输出图谱与本骨架对照：主干分支是否齐全、依赖边方向是否正确、有无凭空造出的分支
- 本文件只做对照基准，**不进管线输入**（管线的输入只有领域名 + 上面三行校准参数）
