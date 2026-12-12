//! 框架草稿树：可编辑的思维导图数据（纯逻辑，可单测）。
//!
//! 与 `FrameworkDraft` 的分工：契约是「提交给编排层的嵌套树」；这里给每个节点一个
//! 稳定 id，供画布选中/改名/移动/删除。落库前再转回契约并校验。

mod drop;
mod layout;
mod preview;

pub(crate) use drop::{apply_move, offset as drop_offset};
pub(crate) use layout::{drop_at_excluding, layout, DropZone, Layout, CARD_H, CARD_W, GAP_Y};
pub(crate) use preview::{subtree_preview, PreviewGhost, SubtreePreview};

use ariadne_pipeline::db::{NodeRow, Snapshot, MAX_DEPTH};
use ariadne_pipeline::research::{validate_draft, FrameworkDraft, FrameworkNode};

/// 画布上的一个节点。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DraftNode {
    /// 稳定 id（草稿内唯一；从快照来的是数据库行 id）。
    pub id: String,
    /// 节点名。
    pub label: String,
    /// 子节点。
    pub children: Vec<DraftNode>,
}

/// 一棵可编辑框架。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DraftTree {
    /// 课程名。
    pub title: String,
    /// 根节点。
    pub root: DraftNode,
    /// 下一个草稿 id 序号。
    next_id: u64,
}

impl DraftTree {
    /// 从 agent/解析器提交的草稿建树。
    pub(crate) fn from_framework(draft: &FrameworkDraft) -> Self {
        let mut next_id = 0u64;
        let root = from_spec_node(&draft.root, &mut next_id);
        Self {
            title: draft.title.clone(),
            root,
            next_id,
        }
    }

    /// 空白手搭：只有根（课程名）；标题非法时返回 `None`。
    pub(crate) fn from_title(title: &str) -> Option<Self> {
        let draft = FrameworkDraft {
            title: title.trim().to_string(),
            root: FrameworkNode {
                label: title.trim().to_string(),
                children: Vec::new(),
            },
            notes: String::new(),
        };
        validate_draft(draft.clone())
            .ok()
            .map(|draft| Self::from_framework(&draft))
    }

    /// 从数据库快照建树（已有课程只读展示用）。
    ///
    /// 多个根时补一个虚拟根（课程名），保证画布只有一个起点。
    pub(crate) fn from_snapshot(snap: &Snapshot) -> Option<Self> {
        if snap.nodes.is_empty() {
            return None;
        }
        let roots: Vec<&NodeRow> = snap
            .nodes
            .iter()
            .filter(|node| {
                node.parent_id
                    .as_deref()
                    .is_none_or(|parent| !snap.nodes.iter().any(|n| n.id == parent))
            })
            .collect();
        let children = |parent: &str| -> Vec<DraftNode> {
            snap.nodes
                .iter()
                .filter(|node| node.parent_id.as_deref() == Some(parent))
                .map(|node| from_row(node, snap))
                .collect()
        };
        let root = if roots.len() == 1 {
            let root = roots[0];
            DraftNode {
                id: root.id.clone(),
                label: root.label.clone(),
                children: children(&root.id),
            }
        } else {
            DraftNode {
                id: "__root__".to_string(),
                label: snap
                    .domain_name
                    .clone()
                    .unwrap_or_else(|| "课程".to_string()),
                children: roots
                    .iter()
                    .map(|root| DraftNode {
                        id: root.id.clone(),
                        label: root.label.clone(),
                        children: children(&root.id),
                    })
                    .collect(),
            }
        };
        Some(Self {
            title: snap
                .domain_name
                .clone()
                .unwrap_or_else(|| "课程".to_string()),
            root,
            next_id: 0,
        })
    }

    /// 转回契约并跑校验（深度/重名/标题）。
    pub(crate) fn to_framework(&self) -> Result<FrameworkDraft, String> {
        let draft = FrameworkDraft {
            title: self.title.clone(),
            root: to_spec_node(&self.root),
            notes: String::new(),
        };
        validate_draft(draft)
    }

    /// 缩进大纲（注入 grill / brief）。
    pub(crate) fn to_outline_text(&self) -> String {
        let mut out = String::new();
        render_node(&self.root, 1, &mut out);
        out
    }

    /// 节点总数。
    pub(crate) fn node_count(&self) -> usize {
        count(&self.root)
    }

    /// 按 id 找节点。
    pub(crate) fn find(&self, id: &str) -> Option<&DraftNode> {
        find(&self.root, id)
    }

    /// 按 id 找父节点。
    pub(crate) fn parent_of(&self, id: &str) -> Option<&DraftNode> {
        parent_of(&self.root, id)
    }

    /// 节点深度（根 = 1）。
    pub(crate) fn depth_of(&self, id: &str) -> Option<u32> {
        depth_of(&self.root, id, 1)
    }

    /// 同级里的下一个节点（用于「加到当前节点后面」）。
    pub(crate) fn next_sibling(&self, id: &str) -> Option<String> {
        let parent = self.parent_of(id)?;
        let index = parent.children.iter().position(|child| child.id == id)?;
        parent.children.get(index + 1).map(|node| node.id.clone())
    }

    /// 加一个子节点；返回新 id。
    pub(crate) fn add_child(&mut self, parent_id: &str, label: &str) -> Result<String, String> {
        let id = self.new_id();
        let node = DraftNode {
            id: id.clone(),
            label: label.trim().to_string(),
            children: Vec::new(),
        };
        let parent = find_mut(&mut self.root, parent_id)
            .ok_or_else(|| format!("找不到父节点：{parent_id}"))?;
        parent.children.push(node);
        Ok(id)
    }

    /// 加一个同级节点；根没有同级。
    pub(crate) fn add_sibling(&mut self, id: &str, label: &str) -> Result<String, String> {
        if id == self.root.id {
            return Err("根节点没有同级；请加子节点".to_string());
        }
        let parent_id = self
            .parent_of(id)
            .map(|parent| parent.id.clone())
            .ok_or_else(|| format!("找不到节点：{id}"))?;
        let new_id = self.new_id();
        let node = DraftNode {
            id: new_id.clone(),
            label: label.trim().to_string(),
            children: Vec::new(),
        };
        let parent = find_mut(&mut self.root, &parent_id).expect("parent exists");
        let index = parent
            .children
            .iter()
            .position(|child| child.id == id)
            .map(|index| index + 1)
            .unwrap_or(parent.children.len());
        parent.children.insert(index, node);
        Ok(new_id)
    }

    /// 改名。
    pub(crate) fn rename(&mut self, id: &str, label: &str) -> Result<(), String> {
        let label = label.trim();
        if label.is_empty() {
            return Err("节点名不能为空".to_string());
        }
        let node = find_mut(&mut self.root, id).ok_or_else(|| format!("找不到节点：{id}"))?;
        node.label = label.to_string();
        Ok(())
    }

    /// 删除节点（连同子树）；根不可删。
    pub(crate) fn remove(&mut self, id: &str) -> Result<(), String> {
        if id == self.root.id {
            return Err("根节点不能删除（可以改名）".to_string());
        }
        remove(&mut self.root, id).ok_or_else(|| format!("找不到节点：{id}"))?;
        Ok(())
    }

    /// 换父节点；拒绝成环与超过层数上限。
    pub(crate) fn reparent(&mut self, id: &str, new_parent_id: &str) -> Result<(), String> {
        if id == self.root.id {
            return Err("根节点不能移动".to_string());
        }
        if id == new_parent_id {
            return Err("不能挂到自己下面".to_string());
        }
        if self
            .find(id)
            .map(|node| contains(node, new_parent_id))
            .unwrap_or(false)
        {
            return Err("不能挂到自己的后代下面（会成环）".to_string());
        }
        let subtree_depth = self
            .find(id)
            .map(subtree_depth)
            .ok_or_else(|| format!("找不到节点：{id}"))?;
        let parent_depth = self
            .depth_of(new_parent_id)
            .ok_or_else(|| format!("找不到父节点：{new_parent_id}"))?;
        if parent_depth + subtree_depth > MAX_DEPTH {
            return Err(format!(
                "移动后子树最深 {} 层，超过上限 {MAX_DEPTH} 层——挪到更浅的位置",
                parent_depth + subtree_depth
            ));
        }
        let node = take(&mut self.root, id).ok_or_else(|| format!("找不到节点：{id}"))?;
        let parent = find_mut(&mut self.root, new_parent_id).expect("parent checked");
        parent.children.push(node);
        Ok(())
    }

    /// 把节点挪到同级 `before` 前面；跨父拒绝（跨父先 `reparent`）。
    pub(crate) fn move_before(&mut self, id: &str, before: &str) -> Result<(), String> {
        if id == before {
            return Ok(());
        }
        let parent_id = self
            .parent_of(id)
            .map(|parent| parent.id.clone())
            .ok_or_else(|| format!("找不到节点：{id}"))?;
        let before_parent = self
            .parent_of(before)
            .map(|parent| parent.id.clone())
            .ok_or_else(|| format!("找不到节点：{before}"))?;
        if parent_id != before_parent {
            return Err("两个节点不在同一父节点下".to_string());
        }
        let parent = find_mut(&mut self.root, &parent_id).expect("parent exists");
        let index = parent
            .children
            .iter()
            .position(|child| child.id == id)
            .ok_or_else(|| format!("找不到节点：{id}"))?;
        let node = parent.children.remove(index);
        let target = parent
            .children
            .iter()
            .position(|child| child.id == before)
            .ok_or_else(|| format!("找不到节点：{before}"))?;
        parent.children.insert(target, node);
        Ok(())
    }

    /// 把节点挪到同级末尾。
    pub(crate) fn move_to_end(&mut self, id: &str) -> Result<(), String> {
        let parent_id = self
            .parent_of(id)
            .map(|parent| parent.id.clone())
            .ok_or_else(|| format!("找不到节点：{id}"))?;
        let parent = find_mut(&mut self.root, &parent_id).expect("parent exists");
        let index = parent
            .children
            .iter()
            .position(|child| child.id == id)
            .ok_or_else(|| format!("找不到节点：{id}"))?;
        let node = parent.children.remove(index);
        parent.children.push(node);
        Ok(())
    }

    /// 同级上移 / 下移；返回是否真的动了。
    pub(crate) fn move_sibling(&mut self, id: &str, up: bool) -> bool {
        let Some(parent_id) = self.parent_of(id).map(|parent| parent.id.clone()) else {
            return false;
        };
        let Some(parent) = find_mut(&mut self.root, &parent_id) else {
            return false;
        };
        let Some(index) = parent.children.iter().position(|child| child.id == id) else {
            return false;
        };
        let target = if up {
            index.checked_sub(1)
        } else if index + 1 < parent.children.len() {
            Some(index + 1)
        } else {
            None
        };
        let Some(target) = target else {
            return false;
        };
        parent.children.swap(index, target);
        true
    }

    fn new_id(&mut self) -> String {
        self.next_id += 1;
        format!("draft-{}", self.next_id)
    }
}

fn from_spec_node(node: &FrameworkNode, next_id: &mut u64) -> DraftNode {
    *next_id += 1;
    DraftNode {
        id: format!("draft-{}", *next_id),
        label: node.label.clone(),
        children: node
            .children
            .iter()
            .map(|child| from_spec_node(child, next_id))
            .collect(),
    }
}

fn to_spec_node(node: &DraftNode) -> FrameworkNode {
    FrameworkNode {
        label: node.label.clone(),
        children: node.children.iter().map(to_spec_node).collect(),
    }
}

fn from_row(row: &NodeRow, snap: &Snapshot) -> DraftNode {
    DraftNode {
        id: row.id.clone(),
        label: row.label.clone(),
        children: snap
            .nodes
            .iter()
            .filter(|child| child.parent_id.as_deref() == Some(row.id.as_str()))
            .map(|child| from_row(child, snap))
            .collect(),
    }
}

fn find<'a>(node: &'a DraftNode, id: &str) -> Option<&'a DraftNode> {
    if node.id == id {
        return Some(node);
    }
    node.children.iter().find_map(|child| find(child, id))
}

fn find_mut<'a>(node: &'a mut DraftNode, id: &str) -> Option<&'a mut DraftNode> {
    if node.id == id {
        return Some(node);
    }
    node.children
        .iter_mut()
        .find_map(|child| find_mut(child, id))
}

fn parent_of<'a>(node: &'a DraftNode, id: &str) -> Option<&'a DraftNode> {
    if node.children.iter().any(|child| child.id == id) {
        return Some(node);
    }
    node.children.iter().find_map(|child| parent_of(child, id))
}

fn depth_of(node: &DraftNode, id: &str, depth: u32) -> Option<u32> {
    if node.id == id {
        return Some(depth);
    }
    node.children
        .iter()
        .find_map(|child| depth_of(child, id, depth + 1))
}

fn contains(node: &DraftNode, id: &str) -> bool {
    find(node, id).is_some()
}

fn subtree_depth(node: &DraftNode) -> u32 {
    1 + node.children.iter().map(subtree_depth).max().unwrap_or(0)
}

fn take(node: &mut DraftNode, id: &str) -> Option<DraftNode> {
    if let Some(index) = node.children.iter().position(|child| child.id == id) {
        return Some(node.children.remove(index));
    }
    node.children.iter_mut().find_map(|child| take(child, id))
}

fn remove(node: &mut DraftNode, id: &str) -> Option<()> {
    if let Some(index) = node.children.iter().position(|child| child.id == id) {
        node.children.remove(index);
        return Some(());
    }
    node.children.iter_mut().find_map(|child| remove(child, id))
}

fn count(node: &DraftNode) -> usize {
    1 + node.children.iter().map(count).sum::<usize>()
}

fn render_node(node: &DraftNode, depth: usize, out: &mut String) {
    for _ in 1..depth {
        out.push_str("  ");
    }
    out.push_str("- ");
    out.push_str(&node.label);
    out.push('\n');
    for child in &node.children {
        render_node(child, depth + 1, out);
    }
}

#[cfg(test)]
mod tests;
