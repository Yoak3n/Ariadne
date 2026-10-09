//! 线① 的迷你评测集（P5）：跑一批 query → 指标采样 → rubric 评分 → 报告 + 对照。
//!
//! docs 口径（`docs/research-agents.md` §6.9）：~20 条迷你集；plan 层单独评；
//! rubric grader **独立上下文 + 强制产证**；**三态计引用**（无 / 有 / 支持）；
//! 端到端 + 阶段 checkpoint 双轨；**自建留出题**防检索污染。
//!
//! 与「单 agent 基线」的可比数字：`--no-fanout` 跑基线 → 正式跑带
//! `--baseline <report.json>` 出每条差值。**联网实跑留给用户**（评测要真 LLM 与检索）。

mod grade;
mod metrics;
mod run;
mod set;

pub use grade::{AxisScore, GradeReport};
pub use metrics::QueryMetrics;
pub use run::{run, EvalParams, EvalReport, QueryReport};
pub use set::{QueryKind, QuerySet};
