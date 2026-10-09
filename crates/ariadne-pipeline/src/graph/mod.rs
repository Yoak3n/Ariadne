//! 构建阶段的**结构化图谱契约** + 工具层结构校验器。
//!
//! 契约：build 回复末尾必须带一个 ```json 围栏块，形状：
//! ```json
//! {"nodes":[{"id":"A1","label":"安装 Python","parent":"A","depth":2,"tier":"指引","evidence":"属推断待验","summary":"…"}],
//!  "edges":[{"pre":"A1","suc":"B1","kind":"prereq"}],
//!  "terms":[{"term":"venv","familiarity":"没见过","node":"A4"}],
//!  "path":["A1","B1"]}
//! ```
//! 校验器执行验收硬标准（结构），不依赖提示词自觉——门槛在工具层。
//!
//! 职责划分：[`types`] 数据形状与词表 · [`parse`] 从自由文本抠块 · [`validate`] 结构硬标准 ·
//! [`evidence_gate`] 证据硬门槛（声称锚定必须带已抓取来源）。

mod evidence_gate;
mod parse;
mod types;
mod validate;

#[cfg(test)]
mod tests;

pub use evidence_gate::evidence_gate;
pub use parse::parse_graph;
pub use types::{
    EdgeSpec, GraphSpec, NodeSpec, PathEntrySpec, SourceRef, SourceSpec, TermSpec, EVIDENCE_GRADES,
    PATH_ENTRY_KINDS, SOURCE_GRADES,
};
pub use validate::validate;
