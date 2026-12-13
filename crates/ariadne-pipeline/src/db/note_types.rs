//! 轮详情附属数据的行类型：用户笔记 + 选择题作答历史。
//!
//! 从 `types.rs` 拆出（硬限）：这两张表只服务轮详情，不与图谱 / 卡片快照混住。

/// 一条用户笔记（选段 + 自己的话）。
#[derive(Debug, Clone, serde::Serialize)]
pub struct NoteRow {
    /// 笔记行 id。
    pub id: String,
    /// 会话轮号（空 = 课程级）。
    pub turn: Option<u32>,
    /// 支线 id（主干 / 生成线为空）。
    pub branch: Option<String>,
    /// 选中的原文（用来在正文里重新定位）。
    pub quote: String,
    /// 用户写的理解；可空（只有摘录）。
    pub body: String,
    /// 选段起始行（1 起，可空）。
    pub line_start: Option<usize>,
    /// 选段结束行（1 起，可空）。
    pub line_end: Option<usize>,
    /// 创建时间（ISO-8601 UTC）。
    pub created_at: String,
}

/// 一次选择题作答（历史行；同一题可有多条）。
#[derive(Debug, Clone, serde::Serialize)]
pub struct QuizAttemptRow {
    /// quiz 块在回复里的序号（0 起）。
    pub block_index: usize,
    /// 题目指纹（题干 / 选项 / 答案变了就换）。
    pub question_hash: String,
    /// 用户选的选项（1 起）。
    pub selected: Vec<usize>,
    /// 是否答对。
    pub correct: bool,
    /// 作答时间（ISO-8601 UTC）。
    pub created_at: String,
}
