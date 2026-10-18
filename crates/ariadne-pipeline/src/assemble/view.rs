//! `Snapshot` → [`DomainView`]：把 11 张表的读侧投影适配成能力层要的形状。
//!
//! 能力层（`ariadne-agent`）不许依赖领域层，所以「看状态」的接缝声明在那边，
//! 实现落在这里。`view_tree` 的渲染逻辑在能力层，取数在这里——两边各自可单测。

use std::sync::Arc;

use ariadne_agent::domain::{CardStore, DomainView, NodeView, PendingStore, SourceView};

use crate::db::{NodeRow, Snapshot};

/// 快照上的领域视图（持有快照，可直接装箱给 `ViewTreeTool`）。
pub struct SnapshotView {
    snap: Snapshot,
}

impl SnapshotView {
    /// 接管一份快照。
    pub fn new(snap: Snapshot) -> Self {
        Self { snap }
    }
}

/// `NodeRow` → 能力层的节点形状。
fn to_view(node: &NodeRow) -> NodeView {
    NodeView {
        id: node.id.clone(),
        label: node.label.clone(),
        depth: node.depth,
        lifecycle: node.lifecycle.clone(),
        evidence_grade: node.evidence_grade.clone(),
    }
}

impl DomainView for SnapshotView {
    fn is_empty(&self) -> bool {
        self.snap.nodes.is_empty()
    }

    fn roots(&self) -> Vec<NodeView> {
        self.snap
            .nodes
            .iter()
            .filter(|n| n.depth == 1)
            .map(to_view)
            .collect()
    }

    fn children(&self, id: &str) -> Vec<NodeView> {
        self.snap
            .nodes
            .iter()
            .filter(|n| n.parent_id.as_deref() == Some(id))
            .map(to_view)
            .collect()
    }

    fn find(&self, key: &str) -> Option<NodeView> {
        self.snap
            .nodes
            .iter()
            .find(|n| n.label == key)
            .or_else(|| self.snap.nodes.iter().find(|n| n.id == key))
            .map(to_view)
    }

    fn sources(&self) -> Vec<SourceView> {
        self.snap
            .sources
            .iter()
            .map(|s| SourceView {
                title: s.title.clone(),
            })
            .collect()
    }

    fn cards_of(&self, node_id: &str) -> Vec<String> {
        self.snap
            .cards
            .iter()
            .filter(|c| c.anchor_node_id.as_deref() == Some(node_id))
            .map(|c| c.concept.clone())
            .collect()
    }

    fn terms_of(&self, node_id: &str) -> Vec<(String, Vec<String>)> {
        self.snap
            .terms
            .iter()
            .filter(|t| t.node_id.as_deref() == Some(node_id))
            .map(|t| {
                let unmet: Vec<String> = t
                    .prereqs
                    .iter()
                    .filter(|p| p.is_unmet())
                    .map(|p| p.term.clone())
                    .collect();
                (t.term.clone(), unmet)
            })
            .collect()
    }

    fn pending_of(&self, node_id: &str) -> Vec<String> {
        self.snap
            .path_entries
            .iter()
            .filter(|e| e.node_id.as_deref() == Some(node_id) && e.resolved_at.is_none())
            .filter_map(|e| e.note.clone())
            .collect()
    }
}

/// 全景图视图：**快照（存量）+ 本轮内存增量（这轮已收集的修改）**的叠加。
///
/// `view_tree` 用它在轮内整体复看：刚落下的卡片、待补还没落库也能看到——
/// 此前只读轮首快照，agent 改完回头一查「还是旧的」，像是没改成功。
/// 术语不进叠加：运行期 `mark_term` 不挂节点（库里也没有归属），按节点归属不了的不硬塞。
pub struct PanoramaView {
    snap: Snapshot,
    cards: Arc<CardStore>,
    pending: Arc<PendingStore>,
}

impl PanoramaView {
    /// 接管一份快照 + 本轮的卡片 / 待补仓储。
    pub fn new(snap: Snapshot, cards: Arc<CardStore>, pending: Arc<PendingStore>) -> Self {
        Self {
            snap,
            cards,
            pending,
        }
    }

    /// 节点行 id → 标签（增量记录的锚是标签，要按它归属）。
    fn label_of(&self, node_id: &str) -> Option<&str> {
        self.snap
            .nodes
            .iter()
            .find(|n| n.id == node_id)
            .map(|n| n.label.as_str())
    }

    /// 标签 → 节点行 id（图上没有的标签返回 `None`——不硬塞）。
    fn id_of_label(&self, label: &str) -> Option<&str> {
        self.snap
            .nodes
            .iter()
            .find(|n| n.label == label)
            .map(|n| n.id.as_str())
    }
}

impl DomainView for PanoramaView {
    fn is_empty(&self) -> bool {
        self.snap.nodes.is_empty()
    }

    fn roots(&self) -> Vec<NodeView> {
        SnapshotView::new(self.snap.clone()).roots()
    }

    fn children(&self, id: &str) -> Vec<NodeView> {
        SnapshotView::new(self.snap.clone()).children(id)
    }

    fn find(&self, key: &str) -> Option<NodeView> {
        SnapshotView::new(self.snap.clone()).find(key)
    }

    fn sources(&self) -> Vec<SourceView> {
        SnapshotView::new(self.snap.clone()).sources()
    }

    fn cards_of(&self, node_id: &str) -> Vec<String> {
        let mut out: Vec<String> = self
            .snap
            .cards
            .iter()
            .filter(|c| c.anchor_node_id.as_deref() == Some(node_id))
            .map(|c| c.concept.clone())
            .collect();
        // 本轮增量：锚（标签）落在这个节点上的、库快照里还没有的
        for card in self.cards.list() {
            if self.id_of_label(&card.anchor_node) == Some(node_id) && !out.contains(&card.concept)
            {
                out.push(card.concept.clone());
            }
        }
        out
    }

    fn terms_of(&self, node_id: &str) -> Vec<(String, Vec<String>)> {
        // 只读快照：运行期术语不挂节点（见结构体说明）
        SnapshotView::new(self.snap.clone()).terms_of(node_id)
    }

    fn pending_of(&self, node_id: &str) -> Vec<String> {
        let mut out = SnapshotView::new(self.snap.clone()).pending_of(node_id);
        let Some(label) = self.label_of(node_id) else {
            return out;
        };
        for item in self.pending.list() {
            if item.node.as_deref() == Some(label) && !out.contains(&item.note) {
                out.push(item.note.clone());
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::StateDb;

    /// 走真实落库路径造快照：夹具图谱 → SQLite（内存库）→ snapshot()。
    ///
    /// 不手搓 `Snapshot`，这样适配器测的是**真实的读侧形状**，
    /// 以后 `Snapshot` 加字段这里不会悄悄失效。
    fn real_snapshot() -> crate::db::Snapshot {
        let db = StateDb::open_in_memory().unwrap();
        let domain_id = db.ensure_domain("Python").unwrap();
        let spec = crate::db::tests_fixture::sample_spec();
        db.insert_graph(&domain_id, &spec, "gen").unwrap();
        db.snapshot(&domain_id).unwrap()
    }

    /// 根 + 二级节点（夹具图谱只有两层有内容）。
    fn nodes_of(view: &SnapshotView) -> Vec<NodeView> {
        let mut all = view.roots();
        for root in view.roots() {
            all.extend(view.children(&root.id));
        }
        all
    }

    /// 视图只经快照取数：根按深度 1、名字与 id 都能查到、找不到给 None。
    #[test]
    fn view_reads_through_the_snapshot() {
        let view = SnapshotView::new(real_snapshot());
        assert!(!view.is_empty());
        let roots = view.roots();
        assert!(!roots.is_empty(), "夹具图谱应有深度 1 的根");
        assert!(roots.iter().all(|n| n.depth == 1));
        for node in nodes_of(&view) {
            assert!(
                view.find(&node.label).is_some(),
                "按名字应能查到 {}",
                node.label
            );
            assert!(view.find(&node.id).is_some(), "按 id 应能查到 {}", node.id);
        }
        assert!(view.find("不存在的节点").is_none());
        assert!(
            nodes_of(&view)
                .iter()
                .any(|n| !view.terms_of(&n.id).is_empty()),
            "夹具里应有带术语的节点"
        );
        assert!(
            !view.sources().is_empty(),
            "夹具里应有来源（供 view_tree 渲染「可用来源」）"
        );
    }

    /// 全景图：本轮落下的卡与待补（还没落库）在叠加视图里立刻可见并归到锚节点；
    /// 锚不到图上的不硬塞。
    #[test]
    fn panorama_overlays_this_turns_sediment() {
        let db = StateDb::open_in_memory().unwrap();
        let domain_id = db.ensure_domain("Python").unwrap();
        db.insert_graph(&domain_id, &crate::db::tests_fixture::sample_spec(), "gen")
            .unwrap();
        let snap = db.snapshot(&domain_id).unwrap();
        let target = snap
            .nodes
            .iter()
            .find(|n| n.label == "语言基础")
            .unwrap()
            .id
            .clone();

        let cards = Arc::new(CardStore::new());
        let pending = Arc::new(PendingStore::new());
        cards.insert(ariadne_agent::domain::CardRecord {
            concept: "事件循环".into(),
            one_line: "循环跑协程".into(),
            anchor_node: "语言基础".into(),
            origin: "提问沉淀".into(),
            reason: "新概念".into(),
            creator_role: "trunk".into(),
            creator_turn: 1,
            creator_branch: None,
        });
        cards.insert(ariadne_agent::domain::CardRecord {
            concept: "锚不到的例子".into(),
            one_line: "".into(),
            anchor_node: "不存在的节点".into(),
            origin: "提问沉淀".into(),
            reason: "新概念".into(),
            creator_role: "trunk".into(),
            creator_turn: 1,
            creator_branch: None,
        });
        pending.add(ariadne_agent::domain::PendingItem {
            kind: "pending".into(),
            node: Some("语言基础".into()),
            note: "待补：事件循环的调度时机".into(),
        });

        let view = PanoramaView::new(snap, cards, pending);
        let cards_of = view.cards_of(&target);
        assert!(
            cards_of.contains(&"事件循环".to_string()),
            "本轮卡应立刻可见"
        );
        assert!(
            !cards_of.contains(&"锚不到的例子".to_string()),
            "锚不到图上的标签不硬塞"
        );
        assert!(
            view.pending_of(&target)
                .iter()
                .any(|n| n.contains("事件循环的调度时机")),
            "本轮待补应立刻可见"
        );
        assert!(
            view.pending_of("nod_没这个").is_empty(),
            "锚不到的节点没有增量"
        );
    }

    /// 术语前置标注：夹具里 pip 的前置 venv 是「没见过」，必须报成未接触。
    #[test]
    fn view_reports_unmet_term_prereqs() {
        let view = SnapshotView::new(real_snapshot());
        let flagged: Vec<(String, Vec<String>)> = nodes_of(&view)
            .iter()
            .flat_map(|n| view.terms_of(&n.id))
            .filter(|(_, unmet)| !unmet.is_empty())
            .collect();
        assert!(
            flagged
                .iter()
                .any(|(term, unmet)| term == "pip" && unmet.iter().any(|u| u == "venv")),
            "pip 的前置 venv 应被标成未接触，实际：{flagged:?}"
        );
    }
}
