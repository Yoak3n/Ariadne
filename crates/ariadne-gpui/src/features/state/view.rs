//! 「资料」抽屉：当前选中节的卡片 / 术语 / 材料。
//!
//! 结构归知识地图；这里不列全部节点，只把选中那一节（及它的条目）的内容摊开。
//! 没有选中节时退到「全部」，避免抽屉空着。

use std::collections::HashSet;

use ariadne_pipeline::db::{DomainRow, MaterialRow, Snapshot, TermMentionRow};
use gpui::prelude::*;
use gpui::{Context, EventEmitter, Render};
use gpui_kit::component::ActiveTheme as _;

use crate::course_map::CourseMap;
use crate::features::state::reader::MaterialSelected;
use crate::{store, theme};

/// 抽屉里点开的术语（壳切会话并自动追问）。
#[derive(Debug, Clone)]
pub struct TermAsked {
    pub term: String,
}

/// 抽屉里点「在地图中查看」：壳切到知识地图并定位这一节。
#[derive(Debug, Clone)]
pub struct ShowInMap {
    pub node_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Section,
    All,
}

pub struct SnapshotView {
    domain: Option<DomainRow>,
    pub snapshot: Option<Snapshot>,
    pub map: CourseMap,
    pub selected_node: Option<String>,
    pub subtree: Vec<String>,
    pub materials: Vec<MaterialRow>,
    pub materials_loading: bool,
    /// 术语在结构文本里的出现位置（派生数据，随快照重算）。
    pub mentions: Vec<TermMentionRow>,
    pub scope: Scope,
    error: Option<String>,
    loading: bool,
}

impl EventEmitter<MaterialSelected> for SnapshotView {}
impl EventEmitter<TermAsked> for SnapshotView {}
impl EventEmitter<ShowInMap> for SnapshotView {}

impl SnapshotView {
    pub fn new() -> Self {
        Self {
            domain: None,
            snapshot: None,
            map: CourseMap::default(),
            selected_node: None,
            subtree: Vec::new(),
            materials: Vec::new(),
            materials_loading: false,
            mentions: Vec::new(),
            scope: Scope::Section,
            error: None,
            loading: true,
        }
    }

    /// 壳切课：换领域并重读快照。`None` = 库里还没有课程。
    pub fn set_domain(&mut self, domain: Option<DomainRow>, cx: &mut Context<Self>) {
        self.domain = domain;
        self.snapshot = None;
        self.map = CourseMap::default();
        self.selected_node = None;
        self.subtree.clear();
        self.materials.clear();
        self.materials_loading = false;
        self.mentions.clear();
        self.scope = Scope::Section;
        self.error = None;
        match self.domain.clone() {
            Some(_) => self.spawn_load(cx),
            None => {
                self.loading = false;
                self.error = Some("库中还没有任何课程".into());
            }
        }
        cx.notify();
    }

    /// 起一次后台载入（切课与「刷新」共用）。选中节能留住就留住。
    /// 壳在框架改动后重读资料快照。
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.spawn_load(cx);
    }

    pub fn spawn_load(&mut self, cx: &mut Context<Self>) {
        let Some(domain) = self.domain.clone() else {
            return;
        };
        let expected = domain.id.clone();
        let keep = self.selected_node.clone();
        // 已有快照时静默刷新：一轮结束后的自动重读不该把抽屉换成「读取中」。
        let silent = self.snapshot.is_some();
        if !silent {
            self.loading = true;
        }
        let task = cx.background_executor().spawn(async move {
            let db_path = store::state_db_path();
            store::state_view_data(&db_path, &domain.id)
        });
        cx.spawn(async move |this, cx| {
            let data = task.await;
            let _ = this.update(cx, |this, cx| {
                // 载入期间又切了课：旧课程的快照不能盖回来
                if this.domain.as_ref().map(|d| d.id.as_str()) != Some(expected.as_str()) {
                    return;
                }
                this.loading = false;
                match data {
                    Ok(data) => {
                        let store::StateViewData { snapshot, mentions } = data;
                        let keep = keep
                            .filter(|id| snapshot.nodes.iter().any(|n| n.id == *id))
                            .or_else(|| snapshot.current_node_id.clone());
                        this.map = CourseMap::from_snapshot(&snapshot);
                        this.subtree = keep
                            .as_deref()
                            .map(|id| this.map.subtree_ids(id))
                            .unwrap_or_default();
                        this.scope = if keep.is_some() {
                            this.scope
                        } else {
                            Scope::All
                        };
                        this.selected_node = keep;
                        this.snapshot = Some(snapshot);
                        this.mentions = mentions;
                        this.error = None;
                        this.spawn_materials(cx);
                    }
                    Err(e) => {
                        if silent {
                            // 静默刷新失败：保留旧快照，别把正在看的抽屉清空。
                            eprintln!("[state] 自动刷新失败（保留旧快照）: {e}");
                        } else {
                            this.snapshot = None;
                            this.map = CourseMap::default();
                            this.selected_node = None;
                            this.subtree.clear();
                            this.materials.clear();
                            this.materials_loading = false;
                            this.mentions.clear();
                            this.error = Some(e);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// 选一节（地图点节 / 壳推过来）：只重读这一节的材料，卡片术语即时过滤。
    pub fn select_node(&mut self, node_id: String, cx: &mut Context<Self>) {
        if self.snapshot.is_none() || self.map.locate(&node_id).is_none() {
            return;
        }
        if self.selected_node.as_deref() == Some(node_id.as_str()) {
            cx.notify();
            return;
        }
        self.subtree = self.map.subtree_ids(&node_id);
        self.selected_node = Some(node_id);
        self.scope = Scope::Section;
        self.spawn_materials(cx);
        cx.notify();
    }

    fn spawn_materials(&mut self, cx: &mut Context<Self>) {
        let Some(domain) = self.domain.clone() else {
            return;
        };
        let Some(selected) = self.selected_node.clone() else {
            self.materials.clear();
            self.materials_loading = false;
            return;
        };
        let subtree = self.subtree.clone();
        let expected_domain = domain.id.clone();
        let expected_node = selected.clone();
        self.materials.clear();
        self.materials_loading = true;
        let task = cx.background_executor().spawn(async move {
            let db_path = store::state_db_path();
            let mut out: Vec<MaterialRow> = Vec::new();
            let mut seen: HashSet<(String, Option<String>)> = HashSet::new();
            for node_id in subtree {
                let Ok(rows) = store::materials_of_node(&db_path, &domain.id, &node_id) else {
                    continue;
                };
                for row in rows {
                    let key = (row.source_id.clone(), row.locator.clone());
                    if seen.insert(key) {
                        out.push(row);
                    }
                }
            }
            out
        });
        cx.spawn(async move |this, cx| {
            let materials = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.domain.as_ref().map(|d| d.id.as_str()) != Some(expected_domain.as_str()) {
                    return;
                }
                if this.selected_node.as_deref() != Some(expected_node.as_str()) {
                    return;
                }
                this.materials_loading = false;
                this.materials = materials;
                cx.notify();
            });
        })
        .detach();
    }

    /// 术语 chip 点击：发事件让壳切会话并自动追问（壳接线）。
    pub fn ask_term(&mut self, term: String, cx: &mut Context<Self>) {
        cx.emit(TermAsked { term });
    }

    pub fn set_scope(&mut self, scope: Scope, cx: &mut Context<Self>) {
        if self.scope != scope {
            self.scope = scope;
            cx.notify();
        }
    }

    pub fn open_material(
        &mut self,
        title: String,
        source_path: String,
        url: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let Some(domain) = self.domain.as_ref() else {
            return;
        };
        let Some(snap) = self.snapshot.as_ref() else {
            return;
        };
        cx.emit(MaterialSelected {
            domain: snap
                .domain_name
                .clone()
                .unwrap_or_else(|| domain.name.clone()),
            course_dir: domain.course_dir.clone(),
            title,
            source_path,
            url,
        });
    }
}

impl Render for SnapshotView {
    fn render(&mut self, _: &mut gpui::Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        let pal = theme::palette(cx.theme().is_dark());

        if let Some(err) = self.error.clone() {
            return gpui::div()
                .size_full()
                .p_4()
                .text_color(pal.error)
                .text_size(theme::fs(theme::FS_SM))
                .child(err)
                .into_any_element();
        }
        if self.loading {
            return gpui::div()
                .size_full()
                .p_4()
                .text_color(pal.fg_dim)
                .text_size(theme::fs(theme::FS_SM))
                .child("读取状态库中…")
                .into_any_element();
        }
        if self.snapshot.is_none() {
            return gpui::Empty.into_any_element();
        }

        gpui_kit::component::v_flex()
            .id("snapshot-view")
            .size_full()
            .overflow_y_scroll()
            .child(self.render_header(&pal, cx))
            .child(self.render_stats(&pal, cx))
            .child(self.render_scope(&pal, cx))
            .child(self.render_cards(&pal))
            .child(self.render_terms(&pal, cx))
            .child(self.render_materials(&pal, cx))
            .into_any_element()
    }
}
