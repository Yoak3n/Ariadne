//! 快照 → 两级地图（课程 / 章 → 节 → 条目）的纯投影。
//!
//! 知识地图只讲「有什么、在哪儿、先学谁」：一级是章的学习顺序，二级是章内的节与
//! 不显然的前置。依赖边不再画成跨图长线——同章相邻顺序本身已经说明，只把
//! 跳章、同章跨节的前置留成文字标注。
//!
//! 纯函数：不碰 gpui、不碰 IO，可 `cargo test`。

use std::collections::{HashMap, HashSet};

use ariadne_pipeline::chat::section_log::TurnSection;
use ariadne_pipeline::db::{NodeRow, Snapshot};

mod build;
mod links;

/// 画布章分隔线用的一章：id + 展示名（`第 1 章 · 环境与工具链`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChapterMark {
    /// 章节点 id。
    pub id: String,
    /// 展示名（带章号）。
    pub label: String,
}

/// 「现在在哪儿 + 每一轮属于哪一章」的投影（会话头部与画布分隔线共用）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Position {
    /// 当前学习位置的面包屑；没有位置 = 还没开始。
    pub label: Option<String>,
    /// 轮号 → 所属章（只含主干教学轮；旧会话没有台账时为空）。
    pub chapters: HashMap<u32, ChapterMark>,
}

/// 一章的状态计数（只算节与条目，不算章节点自己）。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StatusCounts {
    pub pending: usize,
    pub learning: usize,
    pub checked: usize,
    pub solid: usize,
}

impl StatusCounts {
    fn add(&mut self, lifecycle: &str) {
        match lifecycle {
            "待补" => self.pending += 1,
            "学习中" => self.learning += 1,
            "已检查" => self.checked += 1,
            "已巩固" => self.solid += 1,
            _ => {}
        }
    }

    /// 「5 节 · 3 待补 · 1 学习中」里除节数之外的部分（全零就不显示）。
    pub fn hint(self) -> Option<String> {
        let mut parts = Vec::new();
        if self.learning > 0 {
            parts.push(format!("{} 学习中", self.learning));
        }
        if self.pending > 0 {
            parts.push(format!("{} 待补", self.pending));
        }
        if self.checked > 0 {
            parts.push(format!("{} 已检查", self.checked));
        }
        if self.solid > 0 {
            parts.push(format!("{} 已巩固", self.solid));
        }
        (!parts.is_empty()).then(|| parts.join(" · "))
    }
}

/// 一条边上地图的展示投影：前置（prereq）或横向关联（related）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub id: String,
    pub label: String,
    pub chapter_order: Option<usize>,
    pub chapter_label: Option<String>,
    pub external: bool,
    /// 边解释（为什么它是前置 / 相关在哪；可空）。
    pub note: Option<String>,
}

impl Link {
    /// 展示用短名：跨章带「第 N 章 · 章名」，同章只写节名。
    pub fn display(&self) -> String {
        if self.external {
            if let Some(order) = self.chapter_order {
                if self.chapter_label.as_deref() == Some(self.label.as_str()) {
                    return format!("第 {order} 章 · {}", self.label);
                }
                if let Some(label) = &self.chapter_label {
                    return format!("第 {order} 章 · {label} / {}", self.label);
                }
                return format!("第 {order} 章 / {}", self.label);
            }
        }
        self.label.clone()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub label: String,
    pub lifecycle: String,
    pub current: bool,
    /// 绝对深度（4 = 条目；更深的脏数据按缩进继续展开）。
    pub depth: i64,
    pub prereqs: Vec<Link>,
    pub related: Vec<Link>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub id: String,
    pub label: String,
    pub lifecycle: String,
    pub current: bool,
    pub items: Vec<Item>,
    pub prereqs: Vec<Link>,
    pub related: Vec<Link>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chapter {
    pub id: String,
    pub label: String,
    /// 1 起算。
    pub order: usize,
    pub sections: Vec<Section>,
    pub counts: StatusCounts,
    pub current: bool,
    /// 有跨章前置时，来源章的章号（去重、按阅读序）。
    pub cross_from: Vec<usize>,
    pub related: Vec<Link>,
}

impl Chapter {
    pub fn section_count(&self) -> usize {
        self.sections.len()
    }
}

#[derive(Debug, Clone, Default)]
pub struct CourseMap {
    pub chapters: Vec<Chapter>,
    pub prereq_total: usize,
    /// 当前学习位置的节点 id（快照里的 `current_node_id`）。
    current: Option<String>,
    /// 节点行 id → 面包屑（章 / 节 / 条目）。
    paths: HashMap<String, String>,
    /// 节点行 id → 所属章的 0 起下标。
    chapter_of: HashMap<String, usize>,
    /// 节点行 id → 直接孩子（按阅读序），给「本节子树」过滤用。
    children: HashMap<String, Vec<String>>,
}

impl CourseMap {
    pub fn from_snapshot(snap: &Snapshot) -> Self {
        Self::build(&snap.nodes, &snap.edges, snap.current_node_id.as_deref())
    }

    /// 当前学习位置的节点 id（精确到节 / 条目，不是所在章）。
    ///
    /// 刷新快照时用它判断「用户是在跟随当前位置，还是手动选了别的节」。
    pub fn current_id(&self) -> Option<&str> {
        self.current.as_deref()
    }

    /// 面包屑：`第 3 章 · 事件循环与运行器 / 事件循环运行模型`。
    pub fn locate(&self, node_id: &str) -> Option<&str> {
        self.paths.get(node_id).map(String::as_str)
    }

    /// 节点自身 + 全部后代（资料按节过滤卡片/术语用）。
    pub fn subtree_ids(&self, node_id: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut stack = vec![node_id.to_string()];
        let mut seen = HashSet::new();
        while let Some(id) = stack.pop() {
            if !seen.insert(id.clone()) {
                continue;
            }
            out.push(id.clone());
            if let Some(kids) = self.children.get(&id) {
                stack.extend(kids.iter().cloned());
            }
        }
        out
    }

    pub fn chapter_index_of(&self, node_id: &str) -> Option<usize> {
        self.chapter_of.get(node_id).copied()
    }

    /// `reveal(node_id)` 用：节点所在章。
    pub fn chapter_of(&self, node_id: &str) -> Option<&Chapter> {
        self.chapter_index_of(node_id)
            .and_then(|idx| self.chapters.get(idx))
    }

    /// 当前位置面包屑 + 轮号 → 所属章（会话头部 / 画布章分隔线用）。
    pub fn position(&self, current: Option<&str>, turns: &[TurnSection]) -> Position {
        let label = current.and_then(|id| self.locate(id)).map(str::to_string);
        let mut chapters = HashMap::new();
        for record in turns {
            let Some(chapter) = self.chapter_of(&record.node_id) else {
                continue;
            };
            chapters.insert(
                record.turn,
                ChapterMark {
                    id: chapter.id.clone(),
                    label: format!("第 {} 章 · {}", chapter.order, chapter.label),
                },
            );
        }
        Position { label, chapters }
    }
}

fn is_ancestor(ancestor: &NodeRow, node: &NodeRow, by_id: &HashMap<&str, &NodeRow>) -> bool {
    let mut cur = node.parent_id.as_deref().and_then(|p| by_id.get(p));
    let mut guard = 0usize;
    while let Some(parent) = cur {
        if parent.id == ancestor.id {
            return true;
        }
        guard += 1;
        if guard > by_id.len() {
            break;
        }
        cur = parent.parent_id.as_deref().and_then(|p| by_id.get(p));
    }
    false
}

#[cfg(test)]
mod tests;
