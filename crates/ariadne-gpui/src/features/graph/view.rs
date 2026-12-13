//! 两级知识地图的状态与载入：全景（章）↔ 章内（节）。
//!
//! 地图只讲结构与位置；按键进资料由壳接线（`NodeSelected`），资料里的
//! 「在地图中查看」反向调用 `reveal`。

use ariadne_pipeline::db::DomainRow;
use gpui::prelude::*;
use gpui::{div, px, ClickEvent, Context, EventEmitter, Render, Window};
use gpui_kit::component::ActiveTheme as _;

use crate::course_map::CourseMap;
use crate::{store, theme};

/// 地图里点了一节：壳据此切到右侧资料抽屉。
#[derive(Debug, Clone)]
pub struct NodeSelected {
    pub node_id: String,
}

/// 地图里点「编辑框架」：壳据此切到生成工作台（编辑只在工作台画布）。
#[derive(Debug, Clone)]
pub struct GraphEditRequested;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MapLevel {
    Overview,
    Chapter(String),
}

pub struct GraphView {
    domain: Option<DomainRow>,
    pub map: CourseMap,
    pub level: MapLevel,
    /// 当前高亮的节（资料抽屉正在看的那节）。
    pub selected: Option<String>,
    /// 资料先于地图载入时，把「在地图中查看」的目标先记着。
    pending_reveal: Option<String>,
    error: Option<String>,
    loading: bool,
}

impl EventEmitter<NodeSelected> for GraphView {}
impl EventEmitter<GraphEditRequested> for GraphView {}

impl GraphView {
    pub fn new() -> Self {
        Self {
            domain: None,
            map: CourseMap::default(),
            level: MapLevel::Overview,
            selected: None,
            pending_reveal: None,
            error: None,
            loading: true,
        }
    }

    /// 壳切课：清两级状态，重读快照。
    pub fn set_domain(&mut self, domain: Option<DomainRow>, cx: &mut Context<Self>) {
        self.domain = domain;
        self.map = CourseMap::default();
        self.level = MapLevel::Overview;
        self.selected = None;
        self.pending_reveal = None;
        self.error = None;
        match self.domain.clone() {
            Some(_) => self.spawn_load(false, cx),
            None => {
                self.loading = false;
                self.error = Some("库中还没有任何课程".into());
            }
        }
        cx.notify();
    }

    /// 重读快照：尽量留在当前章与当前选中；地图已有内容时静默刷新，不闪「读取中」。
    ///
    /// 手动「刷新」、框架改动、学习状态变化都走这里。
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.spawn_load(true, cx);
    }

    /// `preserve` = 保留章节层级与手动选中的节；`false` 用于切课。
    pub fn spawn_load(&mut self, preserve: bool, cx: &mut Context<Self>) {
        let Some(domain) = self.domain.clone() else {
            return;
        };
        let expected = domain.id.clone();
        // 已有图时静默刷新：不把整页换成「读取图谱中…」。
        let silent = preserve && !self.map.chapters.is_empty();
        if !silent {
            self.loading = true;
        }
        let task = cx.background_executor().spawn(async move {
            let db_path = store::state_db_path();
            store::snapshot(&db_path, &domain.id)
        });
        cx.spawn(async move |this, cx| {
            let snapshot = task.await;
            let _ = this.update(cx, |this, cx| {
                // 载入期间又切了课：旧课程的图不能盖回来。
                if this.domain.as_ref().map(|d| d.id.as_str()) != Some(expected.as_str()) {
                    return;
                }
                this.loading = false;
                match snapshot {
                    Ok(snap) => {
                        // 用户是在跟随当前位置，还是手动点了别的节？
                        let following_current = this.selected.as_deref() == this.map.current_id();
                        let new_map = CourseMap::from_snapshot(&snap);
                        let keep_selected = if preserve && !following_current {
                            this.selected
                                .clone()
                                .filter(|id| new_map.locate(id).is_some())
                        } else {
                            None
                        };
                        this.map = new_map;
                        this.selected = keep_selected.or(snap.current_node_id.clone());
                        this.level = if preserve {
                            match &this.level {
                                MapLevel::Chapter(id)
                                    if this.map.chapters.iter().any(|c| &c.id == id) =>
                                {
                                    MapLevel::Chapter(id.clone())
                                }
                                _ => MapLevel::Overview,
                            }
                        } else {
                            MapLevel::Overview
                        };
                        this.error = None;
                        if let Some(node_id) = this.pending_reveal.take() {
                            this.apply_reveal(&node_id);
                        }
                    }
                    Err(e) => {
                        if silent {
                            // 静默刷新失败：保留旧图，别把正在看的页面清空。
                            eprintln!("[graph] 自动刷新失败（保留旧图）: {e}");
                        } else {
                            this.map = CourseMap::default();
                            this.selected = None;
                            this.pending_reveal = None;
                            this.error = Some(e);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn open_chapter(&mut self, chapter_id: String, cx: &mut Context<Self>) {
        let keep = self
            .selected
            .as_deref()
            .and_then(|id| self.map.chapter_of(id))
            .map(|c| c.id == chapter_id)
            .unwrap_or(false);
        if !keep {
            self.selected = None;
        }
        self.level = MapLevel::Chapter(chapter_id);
        cx.notify();
    }

    pub fn go_overview(&mut self, cx: &mut Context<Self>) {
        self.level = MapLevel::Overview;
        cx.notify();
    }

    /// 点节：高亮并通知壳打开资料。
    pub fn select_section(&mut self, node_id: String, cx: &mut Context<Self>) {
        if let Some(chapter) = self.map.chapter_of(&node_id) {
            self.level = MapLevel::Chapter(chapter.id.clone());
        }
        self.selected = Some(node_id.clone());
        cx.emit(NodeSelected { node_id });
        cx.notify();
    }

    /// 点前置 chip：只在地图内跳，不打开资料。
    pub fn focus_node(&mut self, node_id: String, cx: &mut Context<Self>) {
        if let Some(chapter) = self.map.chapter_of(&node_id) {
            self.level = MapLevel::Chapter(chapter.id.clone());
        }
        self.selected = Some(node_id);
        cx.notify();
    }

    /// 从资料抽屉「在地图中查看」进来：进对应章并高亮该节。
    pub fn reveal(&mut self, node_id: &str, cx: &mut Context<Self>) {
        if !self.apply_reveal(node_id) {
            // 地图还没载入好：记下来，载入成功后补定位。
            self.pending_reveal = Some(node_id.to_string());
        }
        cx.notify();
    }

    /// 真正落地一次定位；节点不在当前快照里返回 false。
    fn apply_reveal(&mut self, node_id: &str) -> bool {
        if let Some(chapter) = self.map.chapter_of(node_id) {
            self.level = MapLevel::Chapter(chapter.id.clone());
            self.selected = Some(node_id.to_string());
            true
        } else if self.map.locate(node_id).is_some() {
            // 课程根没有章可进，退回全景并高亮它。
            self.level = MapLevel::Overview;
            self.selected = Some(node_id.to_string());
            true
        } else {
            false
        }
    }

    pub fn edit_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = theme::palette(cx.theme().is_dark());
        div()
            .id("edit-framework")
            .px_2()
            .py_0p5()
            .rounded(px(theme::RADIUS_SM))
            .bg(pal.bg_soft)
            .text_size(theme::fs(theme::FS_XS))
            .text_color(pal.accent)
            .cursor_pointer()
            .child("✎ 编辑框架")
            .on_click(cx.listener(|_, _, _, cx| cx.emit(GraphEditRequested)))
    }

    pub fn refresh_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = theme::palette(cx.theme().is_dark());
        div()
            .id("refresh-graph")
            .px_2()
            .py_0p5()
            .rounded(px(theme::RADIUS_SM))
            .bg(pal.bg_soft)
            .text_size(theme::fs(theme::FS_XS))
            .text_color(pal.accent)
            .cursor_pointer()
            .child("↻ 刷新")
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.reload(cx)))
    }
}

impl Render for GraphView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = theme::palette(cx.theme().is_dark());

        if let Some(err) = self.error.clone() {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(pal.fg_dim)
                .text_size(theme::fs(theme::FS_MD))
                .child(err)
                .into_any_element();
        }
        if self.loading {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(pal.fg_dim)
                .text_size(theme::fs(theme::FS_MD))
                .child("读取图谱中…")
                .into_any_element();
        }

        let level = self.level.clone();
        match level {
            MapLevel::Overview => self.render_overview(cx),
            MapLevel::Chapter(id) => match self.map.chapters.iter().find(|c| c.id == id) {
                Some(chapter) => self.render_chapter(chapter, cx),
                None => {
                    self.level = MapLevel::Overview;
                    self.render_overview(cx)
                }
            },
        }
    }
}
