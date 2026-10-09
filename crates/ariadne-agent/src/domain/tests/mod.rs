//! 领域工具的单测：各工具的门槛与收集，`view_tree` 的骨架 / 下钻 / 缺失三态。
//!
//! 这些测试**不依赖 pipeline**：`view_tree` 走 [`super::view::DomainView`] 接缝，
//! 这里给一个假视图。夹具在 `fixtures`，按工具族分测试文件。

mod fixtures;
mod tools_card;
mod tools_plan;
mod tools_verdict;
