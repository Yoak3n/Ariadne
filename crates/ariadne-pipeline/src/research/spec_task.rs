//! 分章规格的任务材料：节点期望值 + 来源白名单 + 任务消息。
//!
//! 从 `spec.rs` 拆出（文件硬限 500 行）：这里只做「算什么 / 写什么」，
//! 跑轮与落库校验仍在 `spec.rs`。

use std::collections::{HashMap, HashSet};

use crate::db::{SourceRow, StateDb};

pub(super) const PREAMBLE: &str = "执行【分章规格】阶段：为图谱每个节点产出分章规格——\
写作阶段按阅读序逐条取规格起稿，不需要重新决定「讲什么」。字段纪律见本阶段提示词段；\
任务消息逐节点给出角色 / 阅读序 / 前置与可引用的来源、术语。";

/// 节点的期望值（由图谱重算，用于校验提交的规格）。
#[derive(Clone)]
pub(super) struct NodeExpectation {
    /// 节点行 id。
    pub(super) node_id: String,
    /// 节点名。
    pub(super) label: String,
    /// 重算深度。
    pub(super) depth: i64,
    /// 角色（按深度推出）。
    pub(super) role: &'static str,
    /// 阅读序位置（0 起）。
    pub(super) order_index: i64,
    /// 直接前置节点行 id（来自依赖边）。
    pub(super) prereqs: Vec<String>,
    /// 本节材料锚点（标题, 源内定位）——教材模式让规格对着材料位置写。
    pub(super) materials: Vec<(String, Option<String>)>,
}

impl NodeExpectation {
    /// 深度 → 角色（1=章 / 2=节 / 3 及更深=条目；第 4、5 层不新增角色）。
    pub(super) fn role_of(depth: i64) -> &'static str {
        match depth {
            1 => "章",
            2 => "节",
            _ => "条目",
        }
    }
}

pub(super) fn node_expectations(
    db: &StateDb,
    domain_id: &str,
) -> Result<Vec<NodeExpectation>, String> {
    let nodes = db.list_nodes(domain_id)?;
    let mut prereqs_of: HashMap<String, Vec<String>> = HashMap::new();
    for edge in db.list_edges(domain_id)? {
        if edge.kind == "prereq" {
            prereqs_of.entry(edge.suc_id).or_default().push(edge.pre_id);
        }
    }
    let mut out = Vec::with_capacity(nodes.len());
    for (index, node) in nodes.iter().enumerate() {
        let materials = db
            .materials_of_node(&node.id)?
            .into_iter()
            .map(|material| (material.title, material.locator))
            .collect();
        out.push(NodeExpectation {
            node_id: node.id.clone(),
            label: node.label.clone(),
            depth: node.depth,
            role: NodeExpectation::role_of(node.depth),
            order_index: index as i64,
            prereqs: prereqs_of.get(&node.id).cloned().unwrap_or_default(),
            materials,
        });
    }
    Ok(out)
}

/// 来源摘要行（id + 等级 + 是否可引用 + 引入方式）——evidence_ids 的白名单。
pub(super) struct SourceMaterial {
    id: String,
    grade: String,
    fetched: bool,
    imported_by: String,
}

pub(super) fn sources_material(sources: &[SourceRow]) -> Vec<SourceMaterial> {
    sources
        .iter()
        .map(|s| SourceMaterial {
            id: s.id.clone(),
            grade: s.grade.clone(),
            fetched: s.fetched_at.is_some(),
            imported_by: s.imported_by.clone(),
        })
        .collect()
}

/// 组任务消息：逐节点摘要 + 来源/术语白名单 + 自查纪律。
pub(super) fn spec_task(
    expectations: &[NodeExpectation],
    sources: &[SourceMaterial],
    term_names: &HashSet<String>,
    domain: &str,
) -> String {
    let mut text = format!(
        "{PREAMBLE}\n\n领域：{domain}。节点清单（序号 = order_index，角色已按深度给出）：\n"
    );
    for node in expectations {
        let prereqs = if node.prereqs.is_empty() {
            "无".to_string()
        } else {
            node.prereqs.join("、")
        };
        text.push_str(&format!(
            "[{}] {} id={} 《{}》 前置：{}\n",
            node.order_index, node.role, node.node_id, node.label, prereqs
        ));
        if !node.materials.is_empty() {
            let list = node
                .materials
                .iter()
                .map(|(title, locator)| match locator {
                    Some(locator) => format!("《{title}》{locator}"),
                    None => format!("《{title}》未标定位"),
                })
                .collect::<Vec<_>>()
                .join("、");
            text.push_str(&format!("    材料：{list}\n"));
        }
    }
    text.push_str("\n来源清单（evidence_ids 只能引用「已抓取」的 id）：\n");
    if sources.is_empty() {
        text.push_str("（空——本轮没有任何来源，evidence_ids 一律留空）\n");
    } else {
        for source in sources {
            let state = if !source.fetched {
                "未抓取（不可引用）"
            } else if source.imported_by == "user" {
                "用户资料（可引用）"
            } else {
                "已抓取"
            };
            text.push_str(&format!("{} [{}] {}\n", source.id, source.grade, state));
        }
    }
    let mut terms: Vec<&String> = term_names.iter().collect();
    terms.sort();
    text.push_str(&format!(
        "\n术语表（terms 只能引用这些名字）：{}\n",
        if terms.is_empty() {
            "（空——terms 一律留空）".to_string()
        } else {
            terms
                .iter()
                .map(|t| t.as_str())
                .collect::<Vec<_>>()
                .join("、")
        }
    ));
    text.push_str(
        "\n要求：为**上面每个节点**提交一条规格（可批量多次调用）。objectives 可验证、\
         acceptance 是检查项、scope_out 写边界；prereqs 照抄、terms/evidence_ids 只从白名单取。\
         全部节点覆盖完再收尾。",
    );
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spec_task_lists_material_locators() {
        let expectations = vec![NodeExpectation {
            node_id: "nod_1".into(),
            label: "进程".into(),
            depth: 2,
            role: "节",
            order_index: 0,
            prereqs: Vec::new(),
            materials: vec![("xv6 book".into(), Some("第 3 章".into()))],
        }];
        let text = spec_task(&expectations, &[], &HashSet::new(), "xv6");
        assert!(
            text.contains("材料：《xv6 book》第 3 章"),
            "规格任务要带材料位置，实际：{text}"
        );
    }
}
