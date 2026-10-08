//! 状态摘要的入口与预算写入器：把四张表快照压成主干 agent 的上下文（总体设计 5.9）。
//!
//! 「主干上下文不靠原始聊天记录：靠四张表快照 + 记忆层 digest 喂——主干长寿靠
//! 记住状态，不是记住每句话。」这里就是那个 digest：纯函数、预算内截断、可单测。
//!
//! 段落内容与优先级在 [`super::sections`]。

use crate::db::Snapshot;

use super::sections;

/// 摘要预算（字符）。中文按 1 字 ≈ 1 token 量级估，给对话与工具调用留足余量。
pub const DEFAULT_BUDGET: usize = 4000;

/// 每段最多列多少条明细（超了只给计数，避免某一段吃掉整个预算）。
pub(super) const MAX_LINES: usize = 24;

/// 已折叠支线的摘要（回流主干视野的那一段，设计 5.9）。
///
/// 支线的对话不回流主干，**只有这段摘要回流**——主干因此记得「追问过什么、结论是什么」，
/// 却不必背下整段追问。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoldedBranch {
    /// 支线标签（如术语名）。
    pub label: String,
    /// 折叠摘要。
    pub summary: String,
}

/// 把领域快照 + 已折叠支线压成 Markdown 摘要。
///
/// 调用顺序即**段落优先级**（超预算时后面的段落整行被跳过）。
pub fn state_digest(snap: &Snapshot, folded: &[FoldedBranch], budget: usize) -> String {
    let mut b = Budgeted::new(budget);
    sections::header(&mut b, snap);
    sections::graph_section(&mut b, snap);
    sections::path_section(&mut b, snap);
    sections::folded_section(&mut b, folded);
    sections::term_section(&mut b, snap);
    sections::card_section(&mut b, snap);
    sections::signal_section(&mut b, snap);
    sections::ask_section(&mut b);
    b.finish()
}

/// 逐行累积的预算写入器（段落函数在 [`super::sections`] 里用它）。
pub(super) struct Budgeted {
    out: String,
    budget: usize,
    skipped: usize,
}

impl Budgeted {
    fn new(budget: usize) -> Self {
        Self {
            out: String::new(),
            budget,
            skipped: 0,
        }
    }

    /// 追加一行；写不下就跳过并记账。
    pub(super) fn push(&mut self, line: impl AsRef<str>) {
        let line = line.as_ref();
        let need = line.chars().count() + 1;
        if self.out.chars().count() + need <= self.budget {
            self.out.push_str(line);
            self.out.push('\n');
        } else {
            self.skipped += 1;
        }
    }

    fn finish(mut self) -> String {
        if self.skipped > 0 {
            self.out
                .push_str(&format!("\n（另有 {} 行因上下文预算省略）", self.skipped));
        }
        self.out
    }
}
