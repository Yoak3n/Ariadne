//! 摘要的各个段落：按优先级依次往 [`Budgeted`] 里写。
//!
//! 段落顺序即**优先级**（图谱骨架 > 当前位置与待补 > 术语 > 卡片 > 行为信号 > 本轮要求）：
//! 超预算时后写的段落整行被跳过，所以先保证主干能回答「我在哪、学过什么、下一步学什么」。

use std::collections::{BTreeMap, HashMap};

use super::digest::{Budgeted, MAX_LINES};
use super::FoldedBranch;
use crate::db::{NodeRow, Snapshot, FAMILIARITIES, LIFECYCLES};

/// 领域与规模。
pub(super) fn header(b: &mut Budgeted, snap: &Snapshot) {
    b.push("# 学习状态（主干上下文）");
    b.push(format!(
        "领域：{}",
        snap.domain_name.as_deref().unwrap_or("（未命名）")
    ));
    let o = &snap.overview;
    b.push(format!(
        "规模：节点 {} / 边 {} / 来源 {} / 术语 {} / 卡片 {}",
        o.node, o.edge, o.source, o.term, o.card
    ));
}

/// 图谱骨架：根 + 一级分支及其叶子 + 生命周期分布。
pub(super) fn graph_section(b: &mut Budgeted, snap: &Snapshot) {
    b.push("");
    b.push("## 图谱骨架");

    let mut children: HashMap<&str, Vec<&NodeRow>> = HashMap::new();
    for n in &snap.nodes {
        if let Some(p) = n.parent_id.as_deref() {
            children.entry(p).or_default().push(n);
        }
    }

    // 根不写它的名字：根是领域挂载点、不是一节，写出名字（例如模型起过的
    // 「<领域>（全景）」）会让教学把它当成一节的题目。
    for root in snap.nodes.iter().filter(|n| n.depth == 1) {
        let branches = children.get(root.id.as_str()).map_or(0, Vec::len);
        b.push(format!(
            "- 根（领域挂载点，不是一节）：{branches} 个一级分支"
        ));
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
                    .join("；")
            })
            .unwrap_or_default();
        b.push(format!(
            "- {}（{}）：{}",
            branch.label, branch.evidence_grade, kids
        ));
    }
}

/// 当前位置与未解决待补（主干引导用户的依据）。
pub(super) fn path_section(b: &mut Budgeted, snap: &Snapshot) {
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
        let kind = if e.kind == "digression" {
            "岔路"
        } else {
            "待补"
        };
        b.push(format!(
            "- [{kind}] {}（挂在 {node}）",
            e.note.as_deref().unwrap_or("")
        ));
    }
}

/// 已折叠的追问：支线沉淀下来的结论（主干靠这段记得追问过什么）。
pub(super) fn folded_section(b: &mut Budgeted, folded: &[FoldedBranch]) {
    if folded.is_empty() {
        return;
    }
    b.push("");
    b.push(format!("## 已折叠的追问（{} 条）", folded.len()));
    for f in folded.iter().take(MAX_LINES) {
        // 未命名支线（开分支不问名字）不落空标签，直接给摘要
        if f.label.trim().is_empty() {
            b.push(format!("- {}", f.summary));
        } else {
            b.push(format!("- {}：{}", f.label, f.summary));
        }
    }
}

/// 术语表：按认识等级分组 + 未接触的前置 + 已有解释。
///
/// 三块各有用处（设计 5.7）：等级决定**解释深度**；未接触的前置划出**解释边界**
/// （解释到这儿为止，先标待补，不递归展开）；已有解释供**比喻复用**
/// （同一个词别换着比喻说，零基础用户靠比喻认词）。
pub(super) fn term_section(b: &mut Budgeted, snap: &Snapshot) {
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
    for level in FAMILIARITIES {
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

    // 未接触的前置：解释边界由依赖图决定，不由模型倾诉欲决定
    let unmet: Vec<String> = snap
        .terms
        .iter()
        .filter_map(|t| {
            let missing: Vec<&str> = t
                .prereqs
                .iter()
                .filter(|p| p.is_unmet())
                .map(|p| p.term.as_str())
                .collect();
            if missing.is_empty() {
                None
            } else {
                Some(format!("{} ← {}", t.term, missing.join("、")))
            }
        })
        .collect();
    if !unmet.is_empty() {
        b.push(format!(
            "- 前置未接触（讲到这儿为止，先标待补）：{}",
            capped(&unmet)
        ));
    }

    // 已有解释：沿用同一套说法，别换比喻
    let defined: Vec<String> = snap
        .terms
        .iter()
        .filter_map(|t| t.definition.as_ref().map(|d| format!("{}={d}", t.term)))
        .collect();
    if !defined.is_empty() {
        b.push(format!(
            "- 已有解释（沿用，别换比喻）：{}",
            capped(&defined)
        ));
    }
}

/// 一行里最多铺几条（超了给省略号，别让一段吃掉整个预算）。
fn capped(items: &[String]) -> String {
    let head = items
        .iter()
        .take(MAX_LINES)
        .cloned()
        .collect::<Vec<_>>()
        .join("；");
    if items.len() > MAX_LINES {
        format!("{head}…（共 {}）", items.len())
    } else {
        head
    }
}

/// 卡片：理由分布 + 明细（存疑的标出来）。
pub(super) fn card_section(b: &mut Budgeted, snap: &Snapshot) {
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
        let doubt = if c.doubt_flag != 0 {
            "（存疑）"
        } else {
            ""
        };
        b.push(format!(
            "- [{}] {}{doubt} — {}",
            c.reason, c.concept, c.one_line
        ));
    }
}

/// 行为信号：问过什么、检查错哪类（调解释策略的依据）。
pub(super) fn signal_section(b: &mut Budgeted, snap: &Snapshot) {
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

/// 本轮要求：把「随手维护状态」压成两行，放在**末尾**（最靠近用户消息的位置）。
///
/// 为什么放这儿而不是角色段：静态 system 清单对这类模型基本无效，而摘要是每轮现算的、
/// 紧邻用户消息——「解释术语」这件事本身不改变任何可见状态，不提醒就不会去登记。
/// 实测（2026-10-02）：加上这段之后模型开始稳定调用 `mark_term` 登记解释与新词。
pub(super) fn ask_section(b: &mut Budgeted) {
    b.push("");
    b.push("## 本轮要求");
    b.push("- 解释到的术语，用 `mark_term` 记下「认识等级 + ≤15 字解释」（界面上 hover 靠它）。");
    b.push("- 依赖用户还没接触的前置时，用 `mark_pending` 记下，不要顺手展开。");
}
