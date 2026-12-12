//! 段序刻度与段集合自检（与 cos `PromptSection` 的显式 `order` 配套）。
//!
//! 为什么单独一处：**段序是显式数字**，三条线（含运行时段与 fan-out 子 agent）
//! 共用同一套刻度，插段只挑空档；装配前的自检也在这里（[`validate_line`]）。
//! 段序**不取决于谁先调 `section`**——cos 的 `PromptSections::replace` 按 `order`
//! 排序，段名与段序重复即整块拒收。

use cos::system_prompt::{validate, PromptSection};

use super::CORE;

/// 段序刻度（显式数字；10 一档，往中间插段只挑空档）。
///
/// 三条线共用同一套刻度，含义固定：
pub const ORDER_CORE: i32 = 10;
/// 本线角色段（每条线**恰好一段**；`gen` / `trunk` / `check` / `probe` / `eval-grade`）。
pub const ORDER_ROLE: i32 = 20;
/// 线① 的阶段段（同时只应用一个，见 [`super::stage_order`]）。
pub const ORDER_STAGE: i32 = 30;
/// 线② 的教学模式段（主线学习注入；与线① 的阶段段同槽，但两条线的段集合
/// 各自校验，互不冲突）。
pub const ORDER_LEARN: i32 = 30;
/// 线② 的教学块段（主线与支线都注入，紧跟教学模式之后）。
pub const ORDER_BLOCKS: i32 = 31;
/// 运行时生成的段（线② 每轮的 `state`、线③ 每轮的 `neighborhood`）。
pub const ORDER_RUNTIME: i32 = 40;
/// 线② 的规格运行时段（主线学习按当前位置注入，紧跟 `state` 之后，见 `chat/learn.rs`）。
pub const ORDER_RUNTIME_SPEC: i32 = 41;
/// 线② 的收束运行时段（干级收束文本，注入每一轮；见 `chat/converge.rs`）。
pub const ORDER_RUNTIME_CONVERGE: i32 = 42;

/// 静态段 → [`PromptSection`]（段名用段 id，段序显式给）。
pub fn section(segment: (&'static str, &'static str), order: i32) -> PromptSection {
    PromptSection::new(segment.0, order, segment.1)
}

/// 本线段集合的自检：cos 查「段名/段序唯一、名与文本非空」（[`validate`]），
/// 这里再查本项目的约定——**段序最小的必须是 `core`**（跨线纪律段）。
///
/// 装配前调用（见 `assemble::assemble_agent`）：漏给段、丢纪律段、写重段序都在装配时炸，
/// 不会静默生效。
pub fn validate_line(sections: &[PromptSection]) -> Result<(), String> {
    validate(sections).map_err(|error| error.to_string())?;
    match sections.iter().min_by_key(|section| section.order) {
        Some(first) if first.name == CORE.0 => Ok(()),
        Some(first) => Err(format!(
            "段序最小的一段必须是 {}（跨线纪律），收到 {}（order={}）",
            CORE.0, first.name, first.order
        )),
        None => Err("提示词段为空：至少要 core 段".to_string()),
    }
}
