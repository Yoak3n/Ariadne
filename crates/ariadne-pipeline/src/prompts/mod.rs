//! 提示词「段 + order」编排：段常量、显式段序刻度、清单校验。
//!
//! - `segments`：`include_str!` 内嵌的段常量 + `manifest.toml` 的读出 +
//!   「阶段 → 段集合」（[`stage_order`]）；
//! - `order`：**显式段序刻度**（[`ORDER_CORE`] 等，10 一档）与装配前自检
//!   （[`validate_line`]）——线②③ 的运行时段与 fan-out 子 agent 共用同一套刻度；
//! - `tests`：清单 ↔ 磁盘文件 ↔ 代码段集合的三方交叉校验。
//!
//! 对外只经本模块 re-export（子模块私有）。

mod order;
mod segments;

pub use order::{
    section, validate_line, ORDER_BLOCKS, ORDER_CORE, ORDER_LEARN, ORDER_ROLE, ORDER_RUNTIME,
    ORDER_RUNTIME_CONVERGE, ORDER_RUNTIME_SPEC, ORDER_STAGE,
};
pub use segments::{
    grill_sections, manifest, revision_sections, stage_order, PromptEntry, BLOCKS, CHECK, CONVERGE,
    CORE, EVAL_GRADE, GEN, LEARN, PROBE, TRUNK,
};

#[cfg(test)]
mod tests;
