//! 线③ 费曼检查闭环：**用户讲回来** → 对着 DAG 比对 → 缺的落成待补、错的记为信号。
//!
//! 闭环的每一步都可指认（硬约束在工具层，不靠提示词自觉）：
//! 1. **取邻域**：目标概念的组成部件 + 直接前置 + 卡片一句话（[`neighborhood`]，纯函数）；
//! 2. **跑一轮**：角色 `check`，唯一工具 `submit_verdict`；判定由
//!    `ariadne_agent::domain::validate`
//!    把关——只拒「写了但写错」，不拒「没写」；
//! 3. **落库**：缺的每块 → `path_entry(pending)`（线②那套待补机制，用户能勾掉）；
//!    有缺有错 → `behavior_signal(check_error, 费曼检查)`；判定「讲清了」→ 节点推到 `已检查`
//!    （[`persist`]，零 schema 变更——复用现有 11 张表）；
//! 4. **留痕**：一次检查一行，追加进与库同目录的 `check-<slug>.jsonl`（事实源，`event_seq` 指它）。
//!
//! 与线②的分工：线② 讲给你听，线③ 听你讲。所以检查 agent **只比对、不补课**——
//! 一补课，「没讲到」就变成「被讲过了」，闭环失效。检查也**每次自足**：不沿用上一次的
//! 讲解做上下文，判定只对这一次的口述负责。
//!
//! 本模块只做声明与 re-export（AGENTS.md「`mod.rs` 不写业务」）：
//! 类型在 [`types`]，一轮实现在 [`turn`]，事实源在 [`log`]，邻域与落库各自成文件。

mod log;
mod materials;
mod neighborhood;
mod persist;
mod turn;
mod types;

#[cfg(test)]
mod tests;

pub use log::{read_all, CheckLog, CHECK_LOG_VERSION};
pub use neighborhood::{build, Neighborhood};
pub use persist::PersistReport;
pub use turn::{check_turn, resolve_node};
pub use types::{CheckReport, CheckRequest};
