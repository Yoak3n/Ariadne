//! 费曼检查的「概念邻域」：检查清单从哪来（纯函数，可单测）。
//!
//! 「对着 DAG 比对缺哪块」里那个 DAG，取值口径就是这里：目标概念的
//! **组成部件**（`parent_id` 挂在它下面）+ **直接前置**（依赖边 `pre → 目标`）
//! + 挂在它们上的卡片一句话。
//!
//! 只取**直接**邻域、不递归：检查的单位是「这一个概念讲没讲清」，
//! 不是「整棵树讲没讲全」——递归展开会把清单变成第二个全景图，判不出重点。

use std::collections::HashSet;

use crate::db::{EdgeRow, NodeRow, Snapshot};

/// 邻域里的一个节点。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Neighbor {
    /// 节点行 id。
    pub id: String,
    /// 节点原名（模型引用时必须照抄）。
    pub label: String,
    /// 依据等级（决定检查者能说多硬）。
    pub grade: String,
}

/// 一次检查的邻域（= 检查清单）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Neighborhood {
    /// 目标概念。
    pub target: Neighbor,
    /// 从根到目标的路径（`语言核心 / 函数`，人读）。
    pub path: String,
    /// 组成部件（子节点）。
    pub parts: Vec<Neighbor>,
    /// 直接前置（依赖边指进来的）。
    pub prereqs: Vec<Neighbor>,
    /// 挂在目标 / 部件上的卡片（概念, 一句话）。
    pub cards: Vec<(String, String)>,
}

impl Neighborhood {
    /// 清单里出现过的节点原名集合——工具层门槛用的就是它。
    pub fn known_labels(&self) -> HashSet<String> {
        self.parts
            .iter()
            .chain(self.prereqs.iter())
            .map(|n| n.label.clone())
            .collect()
    }

    /// 标签 → 节点行 id（落待补项时要把名字解析回行 id）。
    pub fn label_ids(&self) -> Vec<(String, String)> {
        self.parts
            .iter()
            .chain(self.prereqs.iter())
            .map(|n| (n.label.clone(), n.id.clone()))
            .collect()
    }

    /// 渲染成 system 段（模型读的清单）。
    pub fn render(&self) -> String {
        let mut out = String::from("# 概念邻域（检查清单）\n\n");
        out.push_str(&format!(
            "目标概念：{}\n路径：{}\n依据等级：{}\n",
            self.target.label, self.path, self.target.grade
        ));
        push_list(
            &mut out,
            "组成部件（讲全 = 一个都别落下）",
            &self.parts,
            "（图上是叶子，没有下钻部件）",
        );
        push_list(
            &mut out,
            "直接前置（讲之前应当先知道）",
            &self.prereqs,
            "（没有记录在案的直接前置）",
        );
        out.push_str("\n## 卡片一句话（用户自己沉淀过的说法，可作参照）\n");
        if self.cards.is_empty() {
            out.push_str("（这个概念上还没有卡片）\n");
        } else {
            for (concept, one_line) in &self.cards {
                out.push_str(&format!("- {concept}：{one_line}\n"));
            }
        }
        out
    }
}

/// 追加一段节点清单（空清单给占位说明，免得模型以为段落缺失）。
fn push_list(out: &mut String, title: &str, items: &[Neighbor], empty: &str) {
    out.push_str(&format!("\n## {title}\n"));
    if items.is_empty() {
        out.push_str(empty);
        out.push('\n');
        return;
    }
    for item in items {
        out.push_str(&format!("- {}（依据：{}）\n", item.label, item.grade));
    }
}

/// 按目标节点行 id 建邻域；节点不在快照里返回 `None`。
pub fn build(snap: &Snapshot, node_id: &str) -> Option<Neighborhood> {
    let target = snap.nodes.iter().find(|n| n.id == node_id)?;
    let neighbor = |n: &NodeRow| Neighbor {
        id: n.id.clone(),
        label: n.label.clone(),
        grade: n.evidence_grade.clone(),
    };

    let parts: Vec<Neighbor> = snap
        .nodes
        .iter()
        .filter(|n| n.parent_id.as_deref() == Some(node_id))
        .map(neighbor)
        .collect();

    let mut seen = HashSet::new();
    let prereqs: Vec<Neighbor> = edges_into(snap, node_id)
        .into_iter()
        .filter(|id| seen.insert(id.clone()))
        .filter_map(|id| snap.nodes.iter().find(|n| n.id == id))
        .map(neighbor)
        .collect();

    let anchors: HashSet<&str> = std::iter::once(node_id)
        .chain(parts.iter().map(|n| n.id.as_str()))
        .collect();
    let cards: Vec<(String, String)> = snap
        .cards
        .iter()
        .filter(|c| {
            c.anchor_node_id
                .as_deref()
                .is_some_and(|a| anchors.contains(a))
        })
        .take(CARD_LIMIT)
        .map(|c| (c.concept.clone(), c.one_line.clone()))
        .collect();

    Some(Neighborhood {
        path: path_of(snap, target),
        target: neighbor(target),
        parts,
        prereqs,
        cards,
    })
}

/// 卡片最多带几条进清单（清单太长会把「重点是哪几块」淹掉）。
const CARD_LIMIT: usize = 8;

/// 前置边指进 `node_id` 的前置行 id（只认 prereq；related 是横向关联，不是前置）。
fn edges_into(snap: &Snapshot, node_id: &str) -> Vec<String> {
    snap.edges
        .iter()
        .filter(|e: &&EdgeRow| e.suc_id == node_id && e.kind == "prereq")
        .map(|e| e.pre_id.clone())
        .collect()
}

/// 从根到该节点的标签路径（父链断裂时就此打住，不猜）。
fn path_of(snap: &Snapshot, node: &NodeRow) -> String {
    let mut labels = vec![node.label.clone()];
    let mut cur = node.parent_id.clone();
    let mut guard = 0usize;
    while let Some(id) = cur {
        guard += 1;
        if guard > snap.nodes.len() {
            break;
        }
        let Some(parent) = snap.nodes.iter().find(|n| n.id == id) else {
            break;
        };
        labels.push(parent.label.clone());
        cur = parent.parent_id.clone();
    }
    labels.reverse();
    labels.join(" / ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{CardRow, Overview};

    fn node(id: &str, label: &str, parent: Option<&str>) -> NodeRow {
        NodeRow {
            id: id.into(),
            label: label.into(),
            parent_id: parent.map(str::to_string),
            depth: if parent.is_some() { 2 } else { 1 },
            scope: "全景".into(),
            lifecycle: "待补".into(),
            evidence_grade: "属推断待验".into(),
        }
    }

    fn card(concept: &str, one_line: &str, anchor: Option<&str>) -> CardRow {
        CardRow {
            id: format!("card_{concept}"),
            concept: concept.into(),
            one_line: one_line.into(),
            anchor_node_id: anchor.map(str::to_string),
            source_grade: "推断".into(),
            reason: "新概念".into(),
            origin: "初始生成".into(),
            doubt_flag: 0,
            creator_role: "gen".into(),
            creator_turn: Some("1".into()),
            creator_branch: None,
        }
    }

    fn snap(nodes: Vec<NodeRow>, edges: Vec<EdgeRow>, cards: Vec<CardRow>) -> Snapshot {
        Snapshot {
            domain_id: "dom_1".into(),
            domain_name: Some("Python".into()),
            current_node_id: None,
            overview: Overview::default(),
            cards_by_reason: vec![],
            nodes,
            edges,
            sources: vec![],
            terms: vec![],
            cards,
            signals: vec![],
            path_entries: vec![],
        }
    }

    fn edge(pre: &str, suc: &str) -> EdgeRow {
        EdgeRow {
            id: format!("e_{pre}_{suc}"),
            pre_id: pre.into(),
            suc_id: suc.into(),
            kind: "prereq".into(),
            note: None,
        }
    }

    fn fixture() -> Snapshot {
        snap(
            vec![
                node("R", "语言核心", None),
                node("T", "函数", Some("R")),
                node("A", "参数与返回值", Some("T")),
                node("B", "作用域", Some("T")),
                node("P", "变量与类型", Some("R")),
                // 别人的孩子：不该进清单
                node("X", "类", Some("R")),
            ],
            vec![edge("P", "T"), edge("P", "X")],
            vec![
                card("装饰器", "给函数套壳的语法糖", Some("T")),
                card("闭包", "函数带着定义环境", Some("X")),
            ],
        )
    }

    #[test]
    fn builds_the_direct_neighborhood_only() {
        let nb = build(&fixture(), "T").unwrap();
        assert_eq!(nb.target.label, "函数");
        assert_eq!(nb.path, "语言核心 / 函数");
        let parts: Vec<&str> = nb.parts.iter().map(|n| n.label.as_str()).collect();
        assert_eq!(parts, ["参数与返回值", "作用域"]);
        let prereqs: Vec<&str> = nb.prereqs.iter().map(|n| n.label.as_str()).collect();
        assert_eq!(prereqs, ["变量与类型"]);
        // 卡片按挂载点筛：挂到 X（别人的孩子）的那张不进清单
        assert_eq!(
            nb.cards,
            vec![("装饰器".to_string(), "给函数套壳的语法糖".to_string())]
        );
    }

    #[test]
    fn related_edges_are_not_counted_as_prereqs() {
        let mut snap = fixture();
        snap.edges.push(EdgeRow {
            id: "e_x_t".into(),
            pre_id: "X".into(),
            suc_id: "T".into(),
            kind: "related".into(),
            note: None,
        });
        let nb = build(&snap, "T").unwrap();
        let prereqs: Vec<&str> = nb.prereqs.iter().map(|n| n.label.as_str()).collect();
        assert_eq!(prereqs, ["变量与类型"], "related 不该被当成前置");
    }

    #[test]
    fn known_labels_are_exactly_parts_and_prereqs() {
        let nb = build(&fixture(), "T").unwrap();
        let known = nb.known_labels();
        assert!(known.contains("作用域") && known.contains("变量与类型"));
        assert!(
            !known.contains("函数"),
            "目标自身不进清单：要判的是部件讲没讲到"
        );
        assert!(!known.contains("类"));
    }

    #[test]
    fn renders_placeholders_for_a_leaf_and_unknown_id_is_none() {
        let nb = build(&fixture(), "B").unwrap();
        let text = nb.render();
        assert!(text.contains("目标概念：作用域"));
        assert!(text.contains("（图上是叶子，没有下钻部件）"), "{text}");
        assert!(text.contains("（没有记录在案的直接前置）"), "{text}");
        assert!(text.contains("（这个概念上还没有卡片）"), "{text}");
        assert!(build(&fixture(), "没有这个节点").is_none());
    }
}
