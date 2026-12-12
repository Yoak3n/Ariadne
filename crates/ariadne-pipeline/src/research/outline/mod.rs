//! 用户框架入口：文本大纲解析 + 种子图落库。
//!
//! 生成线的第二种起点：用户已经有一份（部分）思维导图。这里只负责把它变成
//! 一门课的种子图；取材、补规格、扩展由后续阶段与补齐步骤完成。

mod parse;
mod seed;
mod xmind;

pub use parse::{parse_outline, parse_outline_document, parse_outline_file};
pub use seed::{seed_framework, SeedParams};
