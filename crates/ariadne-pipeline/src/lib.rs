//! Ariadne 领域管线：线①生成 / 线②交流 / 线③费曼检查 + 11 张表的读写。
//!
//! 三层分工（见仓库根 `AGENTS.md` 与 `docs/framework.md`）：
//!
//! ```text
//! cos（框架）          契约 / DI / 会话事实源 / 工具管线 / 装配（零插件嵌入）
//!   ↑
//! ariadne-agent（能力层） 通用工具（fs / web）+ 领域工具（落卡 / 待补 / 术语 / 判定 / 看树）
//!   ↑                     + 驱动器（ariadne-loop）+ 画像组装
//! 本 crate（领域层）     三条线的编排 / 11 张表 / 图谱契约 / 提示词
//! ```
//!
//! **装配只有一个入口**：[`assemble::assemble_agent`]——三处装配点（生成 / 交流 / 检查）
//! 曾各写一遍 `anchor + RunConfig + assemble + 建 agent + 替提示词段`，重复且容易漂移。
//! 各线只声明自己的**提示词段与工具面**，接线由那一处统一负责。
//!
//! 交付面在库外：`ariadne-cli`（终端）与 `ariadne-gpui`（桌面端）都是它的消费者。
//! 三条线共用的外围（事件出口 / 收尾报告 / LLM 与检索设置 / 阶段词表）
//! 收在 [`run`]；领域本体是 `research/` `chat/` `check/` `db/` `graph/` `prompts/` `eval/`。
//! 分层纪律：事实源 = SessionEvent JSONL（含 branch/parent 指针）；
//! 11 张表是投影（见 `docs/db-schema.sql`）。

pub mod assemble;
pub mod chat;
pub mod check;
pub mod db;
pub mod eval;
pub mod graph;
pub mod prompts;
pub mod research;
pub mod run;
pub mod term_scan;
