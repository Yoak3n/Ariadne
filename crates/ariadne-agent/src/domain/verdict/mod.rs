//! 费曼检查（线③）的判定：契约 + 门槛 + 工具。
//!
//! 拆三块：`contract`（词表 / 类型 / `validate`，纯逻辑）、`store`（本轮判定仓储，
//! 工具写编排层读）、`tool`（`submit_verdict` 本身）。
//!
//! 门槛分层原则与图谱校验器同一条：**只拒「写了但写错」，不拒「没写」**。
//! 空数组一律放行；只有下列情况才拒——判定词表外的档位、引用了邻域之外的节点、
//! 写了条目却把说明留空。这样新增可选字段不会把已经跑通的检查卡死。

mod contract;
mod store;
mod tool;

pub use contract::{validate, MissingItem, Verdict, WrongItem, VERDICTS};
pub use store::VerdictStore;
pub use tool::SubmitVerdictTool;
