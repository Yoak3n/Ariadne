//! 领域工具的单测：各工具的门槛与收集，`view_tree` 的骨架 / 下钻 / 缺失三态，
//! `fetch_source` 的离线抓取三态（本地 HTTP 服务）。
//!
//! 这些测试**不依赖 pipeline**：`view_tree` 走 [`super::view::DomainView`] 接缝，
//! 这里给一个假视图。夹具在 `fixtures`，按工具族分测试文件。

mod fixtures;
mod tools_card;
mod tools_course_revision;
mod tools_evidence;
mod tools_pending;
mod tools_plan;
mod tools_term;
mod tools_verdict;
mod tools_view_tree;
