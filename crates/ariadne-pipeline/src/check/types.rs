//! 线③ 的输入 / 输出类型（与 IPC 形状一致，桌面端直接 serialize 回前端）。

use std::path::PathBuf;

use ariadne_agent::domain::{MissingItem, WrongItem};

use crate::run::LlmSettings;

/// 一次检查的输入。
pub struct CheckRequest {
    /// 领域名（须已在状态库里登记）。
    pub domain: String,
    /// 学习状态库路径。
    pub db_path: PathBuf,
    /// 事实源路径（`runs/check-<领域>.jsonl`）。
    pub log_path: PathBuf,
    /// 目标概念：节点行 id 或节点原名（先按 id 精确匹配，再按原名）。
    pub node: String,
    /// 用户用自己的话讲的那一段。
    pub explanation: String,
    /// LLM 设置。
    pub llm: LlmSettings,
}

/// 一次检查的结果。
#[derive(Debug, Clone, serde::Serialize)]
pub struct CheckReport {
    /// 判定档位（模型没提交工具时为 `未提交`）。
    pub verdict: String,
    /// 讲到了的部件 / 前置。
    pub covered: Vec<String>,
    /// 没讲到的。
    pub missing: Vec<MissingItem>,
    /// 讲错的。
    pub wrong: Vec<WrongItem>,
    /// 一句建议。
    pub advice: Option<String>,
    /// 模型给用户的短回复。
    pub reply: String,
    /// 新落的待补条数。
    pub pending_created: usize,
    /// 因为已有同一条未解决待补而跳过的条数。
    pub pending_duplicate: usize,
    /// 落下的行为信号条数（含门槛拒收留痕）。
    pub signals: usize,
    /// 目标节点是否被推进到「已检查」。
    pub advanced: bool,
    /// 事实源文件路径。
    pub log_path: String,
    /// 本次记录在事实源里的行号。
    pub log_seq: String,
    /// 工具轨迹（人读）。
    pub tool_trace: Vec<String>,
    /// 会话不变量违规数（正常应为 0）。
    pub violations: usize,
    /// 阶段错误（模型报错 / 没给判定 / 落库失败），无则 None。
    pub error: Option<String>,
}
