//! 状态摘要：把四张表快照压成主干 agent 的上下文（总体设计 5.9）。
//!
//! 「主干上下文不靠原始聊天记录：靠四张表快照 + 记忆层 digest 喂——主干长寿靠
//! 记住状态，不是记住每句话。」这里就是那个 digest：纯函数、预算内截断、可单测。
//!
//! 预算按**段落优先级**花：图谱骨架 > 当前位置与待补 > 术语 > 卡片 > 行为信号。
//! 超预算就整行跳过（不截半行），并在末尾记账——先保证主干能回答
//! 「我在哪、学过什么、下一步学什么」。

use std::collections::{BTreeMap, HashMap};

use crate::db::{NodeRow, Snapshot, LIFECYCLES};

#[cfg(test)]
mod tests;

/// 摘要预算（字符）。中文按 1 字 ≈ 1 token 量级估，给对话与工具调用留足余量。
pub const DEFAULT_BUDGET: usize = 4000;

/// 每段最多列多少条明细（超了只给计数，避免某一段吃掉整个预算）。
const MAX_LINES: usize = 24;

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
pub fn state_digest(snap: &Snapshot, folded: &[FoldedBranch], budget: usize) -> String {
    let mut b = Budgeted::new(budget);
    header(&mut b, snap);
    graph_section(&mut b, snap);
    path_section(&mut b, snap);
    folded_section(&mut b, folded);
    term_section(&mut b, snap);
    card_section(&mut b, snap);
    signal_section(&mut b, snap);
    b.finish()
}

/// 逐行累积的预算写入器。
struct Budgeted {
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
    fn push(&mut self, line: impl AsRef<str>) {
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

/// 领域与规模。
fn header(b: &mut Budgeted, snap: &Snapshot) {
    b.push("# 学习状态（主干上下文）");
    b.push(format!(
        "领域：{}",
        snap.domain_name.as_deref().unwrap_or("（未命名）")
    ));
    if let Some(cal) = &snap.calibration_json {
        b.push(format!("校准：{cal}"));
    }
    let o = &snap.overview;
    b.push(format!(
        "规模：节点 {} / 边 {} / 来源 {} / 术语 {} / 卡片 {}",
        o.node, o.edge, o.source, o.term, o.card
    ));
}

/// 图谱骨架：根 + 一级分支及其叶子 + 生命周期分布。
fn graph_section(b: &mut Budgeted, snap: &Snapshot) {
    b.push("");
    b.push("## 图谱骨架");

    let mut children: HashMap<&str, Vec<&NodeRow>> = HashMap::new();
    for n in &snap.nodes {
        if let Some(p) = n.parent_id.as_deref() {
            children.entry(p).or_default().push(n);
        }
    }

    for root in snap.nodes.iter().filter(|n| n.depth == 1) {
        let branches = children.get(root.id.as_str()).map_or(0, Vec::len);
        b.push(format!("- {}（根，{} 个一级分支）", root.label, branches));
    }

    let mut life: BTreeMap<&str, usize> = BTreeMap::new();
    for n in &snap.nodes {
        *life.entry(n.lifecycle.as_str()).or_default() += 1;
    }
    let life_text = LIFECYCLES
        .iter()
        .map(|k| format!("{k}={}", life.get(k).copied().unwrap_or(0)))
        .collect::<Vec<_>>()
        .join(" ");
    b.push(format!("- 生命周期：{life_text}"));

    for branch in snap.nodes.iter().filter(|n| n.depth == 2).take(MAX_LINES) {
        let kids = children
            .get(branch.id.as_str())
            .map(|v| {
                v.iter()
                    .map(|n| n.label.as_str())
                    .collect::<Vec<_>>()
                    .join("、")
            })
            .unwrap_or_default();
        b.push(format!(
            "- {}（{}）：{}",
            branch.label, branch.evidence_grade, kids
        ));
    }
}

/// 当前位置与未解决待补（主干引导用户的依据）。
fn path_section(b: &mut Budgeted, snap: &Snapshot) {
    b.push("");
    b.push("## 当前位置与待补");
    let label_of = |id: &str| {
        snap.nodes
            .iter()
            .find(|n| n.id == id)
            .map(|n| n.label.as_str())
            .unwrap_or("（已不在图上）")
    };
    let current = snap
        .current_node_id
        .as_deref()
        .map(label_of)
        .unwrap_or("（未设定）");
    b.push(format!("当前位置：{current}"));

    let open: Vec<_> = snap
        .path_entries
        .iter()
        .filter(|e| e.resolved_at.is_none())
        .collect();
    b.push(format!("未解决待补：{} 项", open.len()));
    for e in open.iter().take(MAX_LINES) {
        let node = e.node_id.as_deref().map(label_of).unwrap_or("-");
        let kind = if e.kind == "digression" { "岔路" } else { "待补" };
        b.push(format!(
            "- [{kind}] {}（挂在 {node}）",
            e.note.as_deref().unwrap_or("")
        ));
    }
}

/// 已折叠的追问：支线沉淀下来的结论（主干靠这段记得追问过什么）。
fn folded_section(b: &mut Budgeted, folded: &[FoldedBranch]) {
    if folded.is_empty() {
        return;
    }
    b.push("");
    b.push(format!("## 已折叠的追问（{} 条）", folded.len()));
    for f in folded.iter().take(MAX_LINES) {
        b.push(format!("- {}：{}", f.label, f.summary));
    }
}

/// 术语表：按认识等级分组（决定解释深度与比喻复用）。
fn term_section(b: &mut Budgeted, snap: &Snapshot) {
    if snap.terms.is_empty() {
        return;
    }
    b.push("");
    b.push(format!("## 术语（{} 条）", snap.terms.len()));

    let mut by: HashMap<&str, Vec<&str>> = HashMap::new();
    for t in &snap.terms {
        by.entry(t.familiarity.as_str())
            .or_default()
            .push(t.term.as_str());
    }
    for level in ["没见过", "见过", "查过", "已掌握"] {
        let Some(list) = by.get(level) else { continue };
        let names = list
            .iter()
            .take(MAX_LINES)
            .copied()
            .collect::<Vec<_>>()
            .join("、");
        let more = if list.len() > MAX_LINES {
            format!("…（共 {}）", list.len())
        } else {
            String::new()
        };
        b.push(format!("- {level}（{}）：{names}{more}", list.len()));
    }
}

/// 卡片：理由分布 + 明细（存疑的标出来）。
fn card_section(b: &mut Budgeted, snap: &Snapshot) {
    if snap.cards.is_empty() {
        return;
    }
    b.push("");
    b.push(format!("## 知识卡片（{} 张）", snap.cards.len()));
    let reason_text = snap
        .cards_by_reason
        .iter()
        .map(|x| format!("{}={}", x.key, x.count))
        .collect::<Vec<_>>()
        .join(" ");
    b.push(format!("落卡理由分布：{reason_text}"));
    for c in snap.cards.iter().take(MAX_LINES) {
        let doubt = if c.doubt_flag != 0 { "（存疑）" } else { "" };
        b.push(format!(
            "- [{}] {}{doubt} — {}",
            c.reason, c.concept, c.one_line
        ));
    }
}

/// 行为信号：问过什么、检查错哪类（调解释策略的依据）。
fn signal_section(b: &mut Budgeted, snap: &Snapshot) {
    if snap.signals.is_empty() {
        return;
    }
    let mut by: BTreeMap<&str, usize> = BTreeMap::new();
    for s in &snap.signals {
        *by.entry(s.kind.as_str()).or_default() += 1;
    }
    b.push("");
    b.push("## 行为信号");
    b.push(
        by.iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(" "),
    );
}
