//! 种子图入口：打开库 → 校验/写入 → 报告。

use std::path::PathBuf;

use ariadne_agent::domain::FrameworkDraft;

use crate::db::{SeedReport, StateDb};

/// 一次种子落库的输入。
pub struct SeedParams {
    /// 用户需求原文（领域稳定键）。
    pub domain: String,
    /// 课程显示名；空则用草稿标题。
    pub title: String,
    /// 已解析/已编辑的框架。
    pub draft: FrameworkDraft,
    /// 状态库路径。
    pub db_path: PathBuf,
}

/// 把框架写成新课程的种子图；已有节点时拒绝。
pub fn seed_framework(params: SeedParams) -> Result<SeedReport, String> {
    let db = StateDb::open(&params.db_path)?;
    db.seed_framework(&params.domain, &params.title, &params.draft)
}
