//! 收束（换节）：把本节从**叶到支**逐级提炼，最后收束到干。
//!
//! - 本节 = 上一次收束（会话里最近的 `converge` 记录）之后的全部互动；
//! - **收束点 = 有叶的支**（结构选择见 [`plan`]，纯函数）；
//! - 编排（收集 / 提炼 / 折叠 / 写记录）见 [`run`]。

mod plan;
mod run;
mod user_inputs;

pub use run::{converge, latest_text, ConvergeOutcome, SectionRef};
