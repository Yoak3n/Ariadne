//! 框架草稿的契约与工具层门槛（纯逻辑，可单测）。
//!
//! 澄清阶段可以先把「知识框架」画出来：一棵嵌套树，根是课程，子节点是章/节/条目。
//! 这里只校验形状（标题、深度、节点数、label 唯一）；落库与规格生成由编排层做。

use serde::{Deserialize, Serialize};

use crate::domain::course_title::validate_course_title;

/// 框架深度上限（与图谱契约一致：根 = 1，最多第 5 层）。
pub const MAX_DRAFT_DEPTH: u32 = 5;
/// 单份草稿最多节点数（UI 与模型都别无限展开；不是业务硬上限）。
pub const MAX_DRAFT_NODES: usize = 500;
/// 单个节点名最长字数。
pub const MAX_LABEL_CHARS: usize = 80;

/// 草稿树的一个节点。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftNode {
    /// 节点名（全树唯一）。
    pub label: String,
    /// 子节点。
    #[serde(default)]
    pub children: Vec<DraftNode>,
}

/// 一份框架草稿（根 + 子树）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameworkDraft {
    /// 课程名（2–24 字）。
    pub title: String,
    /// 根节点。
    pub root: DraftNode,
    /// 取舍说明（可省）。
    #[serde(default)]
    pub notes: String,
}

impl FrameworkDraft {
    /// 节点总数（含根）。
    pub fn node_count(&self) -> usize {
        count_nodes(&self.root)
    }

    /// 最大深度（根 = 1）。
    pub fn depth(&self) -> u32 {
        depth_of(&self.root, 1)
    }

    /// 一级分支数（根的直接孩子）。
    pub fn branch_count(&self) -> usize {
        self.root.children.len()
    }

    /// 缩进大纲（写文件 / 注入任务消息）。
    pub fn to_outline_text(&self) -> String {
        let mut out = String::new();
        render_node(&self.root, 1, &mut out);
        out
    }
}

fn count_nodes(node: &DraftNode) -> usize {
    1 + node.children.iter().map(count_nodes).sum::<usize>()
}

fn depth_of(node: &DraftNode, depth: u32) -> u32 {
    node.children
        .iter()
        .map(|child| depth_of(child, depth + 1))
        .max()
        .unwrap_or(depth)
}

fn render_node(node: &DraftNode, depth: u32, out: &mut String) {
    for _ in 1..depth {
        out.push_str("  ");
    }
    out.push_str(node.label.trim());
    out.push('\n');
    for child in &node.children {
        render_node(child, depth + 1, out);
    }
}

/// 工具层门槛：标题合法、树非空、深度/节点数受限、label 唯一。
///
/// 返回**规范化后的草稿**（label 去首尾空白）；违规整份拒收。
pub fn validate_draft(mut draft: FrameworkDraft) -> Result<FrameworkDraft, String> {
    draft.title = validate_course_title(&draft.title)?;
    draft.notes = draft.notes.trim().to_string();
    if draft.notes.chars().count() > 400 {
        return Err("notes 太长（最多 400 字）".to_string());
    }
    draft.root.label = draft.root.label.trim().to_string();
    if draft.root.label.is_empty() {
        return Err("框架根节点不能为空".to_string());
    }
    let mut seen: Vec<(String, String)> = Vec::new();
    normalize_node(&mut draft.root, 1, &mut seen)?;
    let count = draft.node_count();
    if count > MAX_DRAFT_NODES {
        return Err(format!(
            "框架节点太多（{count}；单份最多 {MAX_DRAFT_NODES}）"
        ));
    }
    Ok(draft)
}

fn normalize_node(
    node: &mut DraftNode,
    depth: u32,
    seen: &mut Vec<(String, String)>,
) -> Result<(), String> {
    node.label = node.label.trim().to_string();
    if node.label.is_empty() {
        return Err(format!("第 {depth} 层有空节点名"));
    }
    if node.label.chars().count() > MAX_LABEL_CHARS {
        return Err(format!(
            "节点名太长（最多 {MAX_LABEL_CHARS} 字）：{}",
            node.label
        ));
    }
    if depth > MAX_DRAFT_DEPTH {
        return Err(format!(
            "框架深度 {depth} 超过上限 {MAX_DRAFT_DEPTH} 层（节点：{}）",
            node.label
        ));
    }
    if let Some((_, path)) = seen.iter().find(|(label, _)| label == &node.label) {
        return Err(format!(
            "节点名重复：「{}」（已在 {path} 出现；节点名是唯一锚点键）",
            node.label
        ));
    }
    let path = format!("第 {depth} 层《{}》", node.label);
    seen.push((node.label.clone(), path));
    for child in &mut node.children {
        normalize_node(child, depth + 1, seen)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn leaf(label: &str) -> DraftNode {
        DraftNode {
            label: label.into(),
            children: vec![],
        }
    }

    fn draft() -> FrameworkDraft {
        FrameworkDraft {
            title: "异步编程".into(),
            root: DraftNode {
                label: "异步编程".into(),
                children: vec![
                    leaf("事件循环"),
                    DraftNode {
                        label: "协程".into(),
                        children: vec![leaf("async/await")],
                    },
                ],
            },
            notes: String::new(),
        }
    }

    #[test]
    fn counts_depth_and_branches() {
        let draft = validate_draft(draft()).unwrap();
        assert_eq!(draft.node_count(), 4);
        assert_eq!(draft.depth(), 3);
        assert_eq!(draft.branch_count(), 2);
    }

    #[test]
    fn duplicate_labels_are_rejected_with_path() {
        let mut bad = draft();
        bad.root.children.push(leaf("事件循环"));
        let error = validate_draft(bad).unwrap_err();
        assert!(error.contains("重复"));
        assert!(error.contains("事件循环"));
    }

    #[test]
    fn depth_over_limit_is_rejected() {
        let mut node = leaf("第六层");
        for label in ["第五层", "第四层", "第三层", "第二层"] {
            node = DraftNode {
                label: label.into(),
                children: vec![node],
            };
        }
        let bad = FrameworkDraft {
            title: "深树".into(),
            root: DraftNode {
                label: "根".into(),
                children: vec![node],
            },
            notes: String::new(),
        };
        assert!(validate_draft(bad).is_err());
    }

    #[test]
    fn empty_root_and_bad_title_are_rejected() {
        let mut empty = draft();
        empty.root.label = "  ".into();
        assert!(validate_draft(empty).is_err());

        let mut bad_title = draft();
        bad_title.title = "".into();
        assert!(validate_draft(bad_title).is_err());
    }

    #[test]
    fn outline_text_is_indented() {
        let text = validate_draft(draft()).unwrap().to_outline_text();
        assert_eq!(text, "异步编程\n  事件循环\n  协程\n    async/await\n");
    }
}
