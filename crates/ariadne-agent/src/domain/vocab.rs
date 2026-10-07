//! 领域词表：工具层门槛用的枚举与长度上限。
//!
//! 这些常量**同时**是 schema 里列的取值域（认识等级、判定档位、待补类型），
//! 也是提示词里承诺给模型的词表。放在一处，改一处三边同步。
//! （DB 侧的兜底映射在 pipeline 的 `db/types.rs`，那里的词表必须与这里一致。）

/// 术语认识等级（设计 5.7；与 `term.familiarity` 取值域一致）。
pub const FAMILIARITIES: [&str; 4] = ["没见过", "见过", "查过", "已掌握"];

/// 一句话解释的长度上限（字符）。
pub const MAX_DEFINITION: usize = 40;

/// 术语名长度上限（挡住「整句话被当成术语名登记进来」）。
pub const MAX_TERM: usize = 30;
