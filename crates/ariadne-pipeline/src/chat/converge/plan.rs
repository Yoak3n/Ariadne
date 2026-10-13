//! 收束的结构侧（纯函数）：会话树事实 → 收束点选择 → 折叠判定。
//!
//! **收束点 = 有叶的支**：有子支线的支线（主干是最后一级收束点，不在本模块）。
//! 自底向上处理顺序由 [`converge_points`] 给出（深 → 浅，同深度按开枝顺序）。

use std::collections::{HashMap, HashSet};

use cos::session::{BranchNode, SessionEvent, SessionEventData};

/// 会话树的结构事实（从 `BranchOpen` 事件读出）。
#[derive(Default)]
pub(super) struct BranchFacts {
    /// 分支 → 父分支（主干为 `None`）。
    parent: HashMap<String, Option<String>>,
    /// 分支 → 标签（未命名支线为空串）。
    label: HashMap<String, String>,
    /// 分支 → 第一句用户消息（未命名支线拿它当标签；已截断）。
    first_user: HashMap<String, String>,
    /// 开枝顺序（`BranchOpen` 的 seq，用于稳定排序）。
    open_seq: HashMap<String, u64>,
}

impl BranchFacts {
    /// 收束输入里给这条支线的名字：标签 → 第一句话 → 分支 id
    /// （「开分支不问名字」的配套，见前端 `lib/branch.ts::branchTitleOf`）。
    pub(super) fn label(&self, branch: &str) -> String {
        if let Some(label) = self.label.get(branch) {
            if !label.trim().is_empty() {
                return label.clone();
            }
        }
        if let Some(first) = self.first_user.get(branch) {
            return format!("（第一句：{first}）");
        }
        branch.to_string()
    }

    /// 距主干的层数（顶层的支 = 0）。
    fn depth(&self, branch: &str) -> usize {
        let mut depth = 0;
        let mut cursor = self.parent.get(branch).cloned().flatten();
        while let Some(parent) = cursor {
            depth += 1;
            cursor = self.parent.get(&parent).cloned().flatten();
        }
        depth
    }
}

/// 读结构事实（分支骨架 + 未命名支线要用的第一句话）。
pub(super) fn branch_facts(events: &[SessionEvent]) -> BranchFacts {
    let mut facts = BranchFacts::default();
    for event in events {
        match &event.data {
            SessionEventData::BranchOpen {
                branch_id,
                parent_branch,
                label,
                ..
            } => {
                facts
                    .parent
                    .insert(branch_id.clone(), parent_branch.clone());
                facts.label.insert(branch_id.clone(), label.clone());
                facts.open_seq.insert(branch_id.clone(), event.seq);
            }
            // 未命名支线（开分支不问名字）拿第一句用户消息兜底当标签
            SessionEventData::UserMessage(message) => {
                if let Some(branch) = &event.branch {
                    let text = message.content.trim();
                    if !text.is_empty() {
                        facts
                            .first_user
                            .entry(branch.clone())
                            .or_insert_with(|| excerpt(text, 24));
                    }
                }
            }
            _ => {}
        }
    }
    facts
}

/// 字符级截断（收束输入里的短标签用）。
fn excerpt(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        text.to_string()
    } else {
        format!("{}…", text.chars().take(limit).collect::<String>())
    }
}

/// 相关分支 = 本节有活动的分支 + 它们的祖先链。
pub(super) fn relevant_branches(facts: &BranchFacts, active: &HashSet<String>) -> HashSet<String> {
    let mut relevant = HashSet::new();
    for branch in active {
        let mut cursor = Some(branch.clone());
        while let Some(id) = cursor {
            if !relevant.insert(id.clone()) {
                break;
            }
            cursor = facts.parent.get(&id).cloned().flatten();
        }
    }
    relevant
}

/// 相关子支线（按开枝顺序）。
pub(super) fn relevant_children_of(
    facts: &BranchFacts,
    relevant: &HashSet<String>,
    branch: Option<&str>,
) -> Vec<String> {
    let mut children: Vec<String> = relevant
        .iter()
        .filter(|c| facts.parent.get(*c).map(|p| p.as_deref()) == Some(branch))
        .cloned()
        .collect();
    children.sort_by_key(|c| facts.open_seq.get(c).copied().unwrap_or(u64::MAX));
    children
}

/// 收束点选择：**有叶的支**（其下有相关子支线的支线），按深度从深到浅；
/// 同深度按开枝顺序——次序必须确定（这里迭代的是哈希集）。
pub(super) fn converge_points(facts: &BranchFacts, relevant: &HashSet<String>) -> Vec<String> {
    let mut points: Vec<String> = relevant
        .iter()
        .filter(|b| !relevant_children_of(facts, relevant, Some(b)).is_empty())
        .cloned()
        .collect();
    points.sort_by_key(|b| {
        (
            std::cmp::Reverse(facts.depth(b)),
            facts.open_seq.get(b).copied().unwrap_or(u64::MAX),
        )
    });
    points
}

/// 会话树上各分支是否「活」（没折过，或折了又续上）——决定该不该折叠。
pub(super) fn live_branches(tree: &BranchNode) -> HashMap<String, bool> {
    fn walk(node: &BranchNode, out: &mut HashMap<String, bool>) {
        if let Some(id) = &node.id {
            out.insert(id.clone(), node.closed.is_none() || node.resumed);
        }
        for child in &node.children {
            walk(child, out);
        }
    }
    let mut out = HashMap::new();
    walk(tree, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(seq: u64, id: &str, parent: Option<&str>, label: &str) -> SessionEvent {
        SessionEvent {
            seq,
            time: 0,
            branch: Some(id.to_string()),
            data: SessionEventData::BranchOpen {
                branch_id: id.to_string(),
                parent_branch: parent.map(str::to_string),
                parent_seq: 0,
                label: label.to_string(),
            },
        }
    }

    #[test]
    fn points_are_branches_with_leaves_deepest_first() {
        let events = vec![
            open(1, "br_1", None, "追问一"),
            open(2, "br_2", Some("br_1"), "追问一二"),
            open(3, "br_3", None, "追问三"),
            open(4, "br_4", None, "追问四"),
            open(5, "br_5", Some("br_4"), "追问四五"),
            open(6, "br_6", Some("br_5"), "追问四五六"),
        ];
        let facts = branch_facts(&events);
        let active: HashSet<String> = ["br_1", "br_2", "br_3", "br_4", "br_5", "br_6"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let relevant = relevant_branches(&facts, &active);
        let points = converge_points(&facts, &relevant);

        // br_1（有叶 br_2）、br_4（有叶 br_5）、br_5（有叶 br_6）是收束点；
        // br_2 / br_3 是叶，不是收束点。深 = 层数大，先处理。
        assert_eq!(points, vec!["br_5", "br_1", "br_4"]);
    }

    /// 未命名支线（开分支不问名字）：标签回退到第一句用户消息。
    #[test]
    fn unnamed_branch_falls_back_to_first_user_message() {
        let events = vec![
            open(1, "br_1", None, ""),
            SessionEvent {
                seq: 2,
                time: 0,
                branch: Some("br_1".into()),
                data: SessionEventData::UserMessage(cos::UserMessage::new("await 到底在等什么？")),
            },
            SessionEvent {
                seq: 3,
                time: 0,
                branch: Some("br_1".into()),
                data: SessionEventData::UserMessage(cos::UserMessage::new("再举一个例子")),
            },
        ];
        let facts = branch_facts(&events);
        assert_eq!(
            facts.label("br_1"),
            "（第一句：await 到底在等什么？）",
            "空标签用第一句话兜底，不是第二句"
        );
        assert_eq!(facts.label("br_9"), "br_9", "指不到的分支回退到 id");
    }

    #[test]
    fn ancestors_of_active_branches_are_relevant() {
        let events = vec![
            open(1, "br_1", None, "外层"),
            open(2, "br_2", Some("br_1"), "内层"),
        ];
        let facts = branch_facts(&events);
        let active: HashSet<String> = ["br_2".to_string()].into_iter().collect();
        let relevant = relevant_branches(&facts, &active);
        assert_eq!(
            relevant,
            ["br_1".to_string(), "br_2".to_string()]
                .into_iter()
                .collect::<HashSet<_>>()
        );
        // 内层是叶（无子支线），外层是收束点。
        assert_eq!(converge_points(&facts, &relevant), vec!["br_1"]);
    }

    #[test]
    fn live_map_distinguishes_active_branches() {
        let tree = BranchNode {
            id: None,
            label: String::new(),
            parent: None,
            fork_seq: 0,
            closed: None,
            resumed: false,
            children: vec![
                BranchNode {
                    id: Some("br_1".into()),
                    label: "活的".into(),
                    parent: None,
                    fork_seq: 1,
                    closed: None,
                    resumed: false,
                    children: Vec::new(),
                },
                BranchNode {
                    id: Some("br_2".into()),
                    label: "折过没动".into(),
                    parent: None,
                    fork_seq: 2,
                    closed: Some("摘要".into()),
                    resumed: false,
                    children: Vec::new(),
                },
                BranchNode {
                    id: Some("br_3".into()),
                    label: "折了又续上".into(),
                    parent: None,
                    fork_seq: 3,
                    closed: Some("摘要".into()),
                    resumed: true,
                    children: Vec::new(),
                },
            ],
        };
        let live = live_branches(&tree);
        assert_eq!(live.get("br_1"), Some(&true));
        assert_eq!(live.get("br_2"), Some(&false));
        assert_eq!(live.get("br_3"), Some(&true));
    }
}
