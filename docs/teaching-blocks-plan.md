# 教学块协议（Teaching Blocks）实施计划

> 状态：已实施（2026-12-09）。写于 2026-12-09。
> 目标分支：`gpui`。本文只覆盖**教学线**，不包含 Tauri 回退或通用 OpenUI 语言。
> **实施偏差（2026-12-09）**：教学块语法已拆成独立提示词段
> `prompts/blocks.md`（manifest `line = "trunk"`，主线与支线都注入）；
> `prompts/learn.md` 只保留主线教学纪律，不再重复块语法。
> 跨线共用的基础段与两处提醒在 `chat/trunk/sections.rs`。
> 结论：不新建通用 UI 引擎；借 OpenUI 的「流式 + 白名单 + 容错」思想，做一个
> 教学专用的小块协议，解析在 `ariadne-pipeline`，渲染在 `ariadne-gpui`。

---

## 1. 目标与非目标

### 1.1 目标

教学线（主干按节推进）的正文除了 Markdown，还能输出少量结构化教学块：

- `callout`：重点、坑、类比、备注
- `quiz`：单选 / 多选 / 填空（选择题优先）
- `chart`：柱状图（线图后续）
- 正文、代码块继续用 Markdown

要求：

1. **旧会话零迁移**：plain Markdown 回复仍然按原样渲染。
2. **单一事实源**：持久化的仍是 assistant 原始文本；块是渲染时的投影，不另存一份。
3. **流式可用**：正文逐字上屏；未闭合的块不崩、不白屏，能显示进行中状态。
4. **坏块不毁整页**：一个块格式错，只降级这一块，其余正文照常渲染。
5. **符合现有架构**：gpui 单栈、无 IPC；解析在领域层，渲染在视图层；不新增 crate。

### 1.2 非目标（本阶段明确不做）

- 不回到 Tauri，不引入 WebView。
- 不做通用 UI 语言、任意布局、任意 HTML/JS。
- 不做模型生成的自定义组件。
- 不做 Query / Mutation / 远程动作运行时。
- 不做跨块文字选区（块内 Markdown 选区保留）。
- 不做公式排版（后续单块评估）、不做任意模拟器。
- 不改数据库表结构；不做块级分析埋点。

---

## 2. 协议

### 2.1 总体语法

正文仍是 Markdown。教学块用行首 `:::` 指令包裹：

```text
:::callout insight
这里有一个容易踩的坑：……
:::
```

规则：

- 指令行必须在行首，格式 `:::type [attr]`。
- 关闭行是单独一行 `:::`。
- 块内不嵌套块；`callout` 的正文可以包含普通 Markdown 代码围栏（``` / ~~~）。
- 普通 Markdown 代码围栏里的 `:::` 不是指令；解析器要跟踪代码围栏状态。
- 未知 `type`：整块降级为普通文本（`Block::Invalid`），不丢内容。
- 未闭合：解析为 `Block::Partial`；实时面显示进行中状态，轮末仍是 Partial 时按坏块降级。
- 空块：丢弃，不报错。

### 2.2 首批块

#### `callout`

```text
:::callout insight
一句话点透。
:::
```

`attr` 取值：`insight` / `pitfall` / `analogy` / `note`。缺省 `note`。
正文是 Markdown，可以包含代码、列表、强调。

#### `quiz`

```text
:::quiz single
question: 下面哪个说法是对的？
options:
- A 选项
- B 选项
- C 选项
answer: 2
explain: 因为……，所以选 B。
:::
```

- `mode`：`single` / `multi`（`blank` 后续）。
- `answer`：1 起的选项序号；多选用逗号分隔，如 `1,3`。
- `explain` 可选；没有就只显示答案。
- `options` 最多 6 项。

#### `chart`

```text
:::chart bar
title: 最近 6 个月营收
labels: 1月 | 2月 | 3月 | 4月 | 5月 | 6月
values: 86 | 92 | 105 | 98 | 114 | 128
unit: 万元
:::
```

- `labels` / `values` 用 `|` 分隔；两列长度必须一致。
- `values` 解析为 `f64`；非有限数视为坏块。
- 点数 2–12；`title` 可省；`unit` 可省。
- 首批只做 `bar`；`line` 在后续阶段加。

### 2.3 一个完整教学回复示例

```text
## 为什么需要缓存

先说一个你马上会碰到的场景：同一个接口在一秒内被调用了 20 次。

:::callout insight
缓存不是“把数据存起来”，而是“让同一份结果在短时间内只算一次”。
:::

## 三种常见策略

| 策略 | 适合 | 代价 |
|---|---|---|
| 内存缓存 | 单机、热点数据 | 重启即丢 |
| Redis | 多实例共享 | 多一次网络往返 |
| CDN | 静态资源 | 更新有延迟 |

:::chart bar
title: 三种策略的命中率（示例）
labels: 内存 | Redis | CDN
values: 92 | 78 | 64
unit: %
:::

:::quiz single
question: 多实例部署时，下面哪种缓存最不合适？
options:
- A 进程内存
- B Redis
- C CDN
answer: 1
explain: 进程内存各实例不共享，命中率会随机漂移。
:::

一句话收束：先判断“共享范围”，再选缓存放在哪一层。
```

---

## 3. 模块与文件

### 3.1 领域层（`ariadne-pipeline`）

新增目录：

```text
crates/ariadne-pipeline/src/chat/blocks/
├── mod.rs        # 只做声明与 re-export
├── types.rs      # Block / ParsedReply / SourceSpan / tone / spec
├── parse.rs      # 行式状态机：Markdown + ::: 块 + 代码围栏
├── validate.rs   # 数量/长度/枚举/数值校验与降级
├── plain.rs      # 块 → 纯文本（摘要、收束、课程修订用）
└── tests.rs      # 解析/降级/行号/纯文本
```

`chat/mod.rs` 增加 `pub mod blocks;`。

关键类型（方向，不是最终签名）：

```rust
pub enum Block {
    Markdown { text: String, span: SourceSpan },
    Callout { tone: CalloutTone, text: String, span: SourceSpan },
    Quiz { spec: QuizSpec, span: SourceSpan },
    Chart { spec: ChartSpec, span: SourceSpan },
    Invalid { kind: String, raw: String, span: SourceSpan },
    Partial { kind: String, raw: String, span: SourceSpan },
}

pub struct ParsedReply {
    pub blocks: Vec<Block>,
    pub warnings: Vec<BlockWarning>,
    pub partial: bool,
}

pub struct SourceSpan {
    pub byte: std::ops::Range<usize>,
    /// 1 起的源码行号；用于选段引用。
    pub line: usize,
}
```

`parse` 必须是纯函数：输入 `&str`，输出 `ParsedReply`；不碰 gpui、不碰 IO、不落库。
每次实时增量都可以重新 parse（文本量小，先不做过早缓存）。

### 3.2 视图层（`ariadne-gpui`）

新增目录：

```text
crates/ariadne-gpui/src/features/conversation/blocks/
├── mod.rs        # 声明与 re-export
├── view.rs       # ParsedReply → AnyElement；Markdown 块用 TextView
├── callout.rs    # 四种 tone 的容器
├── quiz.rs       # 选项、判分/显示答案、解释
├── chart.rs      # 柱状图（div 绘制）
└── tests.rs      # 纯逻辑：tone 映射、数值 → 高度、标签截断
```

接入点：

- `features/conversation/detail.rs`：右栏正文从单一 `TextViewState::markdown` 改为
  「块列表 + 每块自己的视图状态」。Markdown 块保留 `TextViewState`，选区、引用、
  行号都在块内工作；`span.line` 加上块起始行得到全文行号。
- `features/conversation/view/live_pane.rs`：实时回复从 `TextView::markdown` 改为
  `blocks::view::render`。实时面是只读：quiz 不判分，chart 渲染已到达的数据。
- `features/conversation/detail_selection.rs` / `references.rs`：选区从「一个
  TextViewState」改为「在块列表里找有选区的那个」；跨块选区明确不支持。

样式约束：

- 颜色只取 `theme::palette()` 的语义色；字号/间距/圆角只取 `theme.rs` 刻度。
- `callout` 的 tone 映射：`insight` → info，`pitfall` → warning，`analogy` → accent，
  `note` → bg_soft + line。
- `quiz`：正确 → `ok`，错误 → `error`，未选 → 中性。
- `chart`：柱体用 accent 渐变；不引入图表依赖。

### 3.3 提示词

不新增提示词段，避免动 `manifest.toml` / 段序；直接在
`crates/ariadne-pipeline/prompts/learn.md` 追加第 10 条「教学块」：

- 正文仍是 Markdown；只在块比纯文字更能讲清时用。
- 块前一句话引出，块后一句话解释。
- 不要连续堆 3 个以上块；不要用块代替正文。
- 只列首批三种块的语法和限制。

同时，在 `chat/trunk/turn.rs` 的「本轮要求」追加一句短清单（任务消息层，
不放 system 段）：

```text
（本轮在主线学习：按 spec 段的「讲什么」把整节讲完；需要复述时邀请用户到分支。
  可用教学块只有 :::callout / :::quiz / :::chart，格式见 learn 段；
  不用块也能讲清楚就别用。）
```

`prompts/tests.rs` 增加断言：learn 段包含 `:::callout`、`:::quiz`、`:::chart`，
并包含「不要用块代替正文」。

### 3.4 摘要 / 收束 / 课程修订

这些地方现在用 `message.text()` 读原始回复：

- `chat/trunk/summary.rs`
- `chat/converge/run.rs`
- `chat/session.rs::last_trunk_text`
- `chat/tree.rs` 只做投影，保留原始文本即可

改为 `blocks::plain::to_plain_text(&text)`：

- Markdown 块原样保留；
- `callout` 保留正文；
- `quiz` 保留题干、选项、答案、解释（用文字标签）；
- `chart` 保留标题、标签、数值（紧凑一行），不保留绘图；
- `Invalid` / `Partial` 保留原文。

这样模型在下一轮摘要里看到的是可读文字，不是 `:::` 语法。

---

## 4. 流式与容错

### 4.1 解析状态机

按行扫描，维护：

- 是否在普通 Markdown 代码围栏内（``` / ~~~，记录围栏字符与长度）
- 是否在教学块内
- 当前块的 type / attr / 起始字节 / 起始行

规则：

1. 代码围栏内的 `:::` 一律当正文。
2. `:::` 只在行首、且不在代码围栏内时开块。
3. 关闭行 `:::` 只在行首、且不在代码围栏内时闭块。
4. EOF 时仍在块内 → `Partial`。
5. 块与块之间的文本 → `Markdown`。
6. 空行属于哪个块按「当前块未关闭」判断，不要吞掉正文空行。

### 4.2 容错策略

按「丢最小块」处理，不丢整条回复：

| 情况 | 处理 |
|---|---|
| 未知 type | `Invalid`，正文按 Markdown 渲染 |
| `quiz` 缺 question / options / answer | `Invalid`，原文降级 |
| `answer` 越界 / 不是 1 起 | `Invalid` |
| `chart` labels 与 values 长度不一致 | `Invalid` |
| `chart` 非数字 / 非有限数 | `Invalid` |
| 块超过长度/数量上限 | 该块 `Invalid`，其余照常 |
| 未闭合（流式中） | `Partial`，实时面显示进行中 |
| 未闭合（轮末） | 降级为 `Invalid`，原文照常显示 |

`warnings` 只进日志/调试，不弹给用户；用户看到的是降级后的正文。

### 4.3 上限

初版建议（集中放 `validate.rs`，便于调）：

- 单条回复最多 24 个块。
- `callout` 正文 ≤ 4 KB。
- `quiz` 题干 ≤ 500 字，选项 ≤ 6，解释 ≤ 2 KB。
- `chart` 2–12 个点，title ≤ 80 字，unit ≤ 12 字。
- 整条回复块协议总字节 ≤ 32 KB（超出后剩余按 Markdown 处理）。

---

## 5. 渲染

### 5.1 Markdown 块

- 每个 Markdown 块一个 `TextViewState::markdown`，`id` 用块序号保证唯一。
- 保留现有选段 → 引用块能力；`span.line` 用于换算全文行号。
- 代码高亮继续走 gpui-kit 的 Markdown（已有 syntect）。

### 5.2 Callout

- 容器：圆角 + 左侧 2–3px 色条 + 浅背景 + 小标题（「重点」「坑」「类比」「备注」）。
- 正文复用 Markdown 块渲染（嵌套一个 TextView，或直接把正文作为 Markdown 块）。
- 不使用 emoji 图标；用文字标签 + 语义色。

### 5.3 Chart

- 初版只做柱状图：按最大值归一化高度，柱体用 `div` + 圆角；
- 数值标签、单位、标题；
- 数据不完整/非法时不画，走 `Invalid` 降级；
- 不引入图表 crate。

### 5.4 Quiz

- 实时面：只读展示题干与选项，不判分；显示「本节结束后可作答」或不显示答案。
- 详情面：可点选项；点「显示答案」后标出正确/错误并显示解释。
- 初版不做提交、不做记录、不做分支跳转；以后可接检查线。
- 每个 quiz 块一个轻量 entity 保存选中态；文本重解析时按块序号/题干 hash 复用。

### 5.5 右栏与实时面

- `TurnDetail`：`reply_state: Option<TeachingReplyState>`；内部持有 `Vec<BlockView>`。
  - `BlockView { block, markdown_state: Option<Entity<TextViewState>>, quiz_state: Option<Entity<QuizCard>> }`
  - 文本变化时 reparse；块数量/类型变化才重建子 entity，避免流式刷新把选区清掉。
  - 选区只在 Markdown 块内生效；`refer_selection` 使用该块的原文与偏移。
- `live_pane`：`blocks::view::render(&parse(&live.reply), pal, read_only = true)`。
  - `Partial` 块显示「正在生成…」一行，不显示半截图表。
  - 正文 Markdown 继续逐字上屏。

---

## 6. 测试

### 6.1 单元测试（pipeline）

`chat/blocks/tests.rs`：

- 纯 Markdown → 一个 `Markdown` 块。
- callout 四种 tone；正文含代码围栏。
- quiz single/multi；answer 越界；缺字段。
- chart 正常、长度不一致、非数字、空数组。
- 未知 type、未闭合块、空块。
- 代码围栏里的 `:::` 不被当指令。
- CRLF、中文、emoji、行号与字节区间。
- `plain_text` 对五种块的输出。
- 上限：块数量、长度、点数。

`prompts/tests.rs`：learn 段包含三种块语法与「不要用块代替正文」。

`detail` / `references` 测试：块起始行 + 块内选区 → 全文行号。

### 6.2 命令

```bash
cargo test -p ariadne-pipeline -p ariadne-gpui
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt -p ariadne-agent -p ariadne-pipeline -p ariadne-cli -p ariadne-gpui -- --check
node scripts/check-rust-layers.mjs
```

合并 `main` 前再跑一次 `cargo test --workspace`。

### 6.3 真实模型验证

不用假数据当验收。用现有 `ariadne chat` / gpui 教学线，跑至少一节真实课程：

记录：

- 模型是否用了块；用了哪些类型；
- `warnings` 里有哪些坏块；
- 实时面是否逐字、块是否卡住；
- 详情面是否正常、选区是否还能引用；
- 摘要/收束是否把块语法带进下一轮（应为纯文本）。

连续跑 3 节，统计坏块率；如果坏块集中在某一种块，先收紧该块的 prompt 或校验。

---

## 7. 实施顺序

### M1：协议与解析（只动 pipeline）

- 建 `chat/blocks/` 五件套。
- `chat/mod.rs` 挂模块。
- 写 parser / validate / plain / tests。
- **不碰 gpui**；先让 `cargo test -p ariadne-pipeline` 全绿。

### M2：提示词与摘要

- 改 `prompts/learn.md` 第 10 条。
- 改 `chat/trunk/turn.rs` 的本轮要求。
- 改 `prompts/tests.rs`。
- 把 summary / converge / last_trunk_text 换成 `plain_text`，补测试。

### M3：右栏与实时面

- 建 `features/conversation/blocks/`。
- 先接 `live_pane`（只读），再接 `detail`（可交互）。
- 处理 `TurnDetail` 选区/引用；跨块选区明确不支持。
- 更新 `docs/development.md` 的模块结构一节。

### M4：真实模型跑一节

- 用真实课程跑教学线。
- 按坏块率调 prompt / 校验上限。
- 记录一节完整原始回复与渲染截图，作为验收样例。

### M5（可选，另开计划）

- `formula` 块（先评估 gpui 排版 / 局部方案）。
- `line` 图表、`demo`（slider/stepper）。
- 检查线复用 `quiz`。
- quiz 作答记录/掌握度（需要 DB 表，另议）。

---

## 8. 验收标准

- [ ] 旧 plain Markdown 会话渲染与现在一致，无需迁移。
- [ ] 一条含 `callout` + `quiz` + `chart` 的回复在右栏正常渲染。
- [ ] 同一条回复在实时面逐字上屏；未闭合块不崩、不白屏。
- [ ] 坏块只降级该块，其余正文照常；不出现整条回复空白。
- [ ] Markdown 块内选段 → 引用块仍可用；行号正确。
- [ ] 摘要 / 收束 / 课程修订输入里没有 `:::` 语法。
- [ ] `cargo test -p ariadne-pipeline -p ariadne-gpui` 全绿。
- [ ] clippy / fmt / 结构检查全绿。
- [ ] 真实模型连跑 3 节，记录坏块率；无崩溃、无整条空白。

---

## 9. 风险与未决

| 风险 | 处理 |
|---|---|
| 模型过度使用块，正文变碎 | prompt 明确「不用块也能讲清楚就别用」；真实跑 3 节调 |
| 模型偶尔写错块参数 | 校验器降级为原文；不整条丢弃 |
| 解析器把代码里的 `:::` 当指令 | 跟踪代码围栏，单测钉住 |
| 右栏选区回归 | Markdown 块独立 TextViewState；跨块不支持，先保证块内 |
| 实时面每 delta 重 parse | 文本量小；先直接 parse，出现卡顿再按块缓存 |
| 未来想加公式/模拟 | 单块评估，不因此升级成通用 UI 语言 |

未决：

- `quiz` 初版是「显示答案」还是「判分」？计划先做显示答案，判分后续。
- `chart` 是否要线图？先柱状，线图后续。
- 公式块用 gpui 原生排版还是局部方案？M5 再定。
- 检查线是否复用 `quiz`？M5 再定。
- 是否需要块级分析（用了多少例题/检查题）？先不做，避免 DB 迁移。

---

## 10. 新会话启动提示

新会话直接读本文件，然后：

1. 先读 `AGENTS.md`、`docs/framework.md`、`docs/development.md`。
2. 只做 M1：建 `chat/blocks/`，写 parser/validate/plain/tests；不要先动 gpui。
3. M1 测试全绿后再进 M2/M3。
4. 不新建 crate，不回 Tauri，不做通用 UI 语言。
5. 真实模型验证用现有教学线；不要把假数据或本地桩当验收。
6. 完成后更新 `docs/development.md`；如果协议定稿，再补一条 ADR。

