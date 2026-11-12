//! 课程切换：列表状态、选中策略（纯函数）与侧栏抬头选择器。
//!
//! 选择策略只在壳装列表时跑一次；切换后的取数由壳推给各视图——这里不碰视图。

use ariadne_pipeline::db::{DomainRow, Overview};
use gpui::prelude::*;
use gpui::{div, px, AnyElement, ClickEvent, Context};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _, Disableable as _};

use crate::app::AppShell;
use crate::theme;

/// 选哪门课：显式偏好（按需求名）→ 当前（按行 id）→ 上次（按行 id）→ 列表第一（最新）。
///
/// 偏好放在最前：生成刚跑完要切到新课程；但用户在刷新途中手动切走的，不该被异步结果拽回来，
/// 所以「当前」排在「上次」前面。
pub(crate) fn pick_domain<'a>(
    domains: &'a [DomainRow],
    preferred_name: Option<&str>,
    current_id: Option<&str>,
    saved_id: Option<&str>,
) -> Option<&'a DomainRow> {
    preferred_name
        .and_then(|name| domains.iter().find(|d| d.name == name))
        .or_else(|| current_id.and_then(|id| domains.iter().find(|d| d.id == id)))
        .or_else(|| saved_id.and_then(|id| domains.iter().find(|d| d.id == id)))
        .or_else(|| domains.first())
}

/// 删除确认框的状态。
pub(crate) struct DeleteCourse {
    pub(crate) open: bool,
    /// 打开时钉住的删除目标：确认期间当前课程被后台切走也不改目标。
    pub(crate) target: Option<DomainRow>,
    /// 删除请求在跑（按钮转圈、框不可关）。
    pub(crate) busy: bool,
    /// 目标课程概览（确认框里的计数）；后台读到才有。
    pub(crate) overview: Option<Overview>,
    /// 删除失败的原因（留在框里）。
    pub(crate) error: Option<String>,
    /// 上课 / 检查 / 生成中删不了的原因。
    pub(crate) blocked: Option<String>,
}

impl DeleteCourse {
    fn new() -> Self {
        Self {
            open: false,
            target: None,
            busy: false,
            overview: None,
            error: None,
            blocked: None,
        }
    }
}

/// 课程列表与当前选中（壳的一部分；视图只收壳推下来的领域）。
pub(crate) struct CourseSwitcher {
    pub(crate) list: Vec<DomainRow>,
    pub(crate) current: Option<DomainRow>,
    /// 展开中的课程列表。
    pub(crate) open: bool,
    /// 读取列表失败的原因（选中器里直接显示）。
    pub(crate) error: Option<String>,
    pub(crate) delete: DeleteCourse,
}

impl CourseSwitcher {
    pub(crate) fn new() -> Self {
        Self {
            list: Vec::new(),
            current: None,
            open: false,
            error: None,
            delete: DeleteCourse::new(),
        }
    }

    /// 列表到位后重选：优先偏好，其次保持当前，再回落上次/最新。
    pub(crate) fn apply(
        &mut self,
        list: Vec<DomainRow>,
        saved_id: Option<&str>,
        preferred_name: Option<&str>,
    ) {
        self.current = pick_domain(
            &list,
            preferred_name,
            self.current.as_ref().map(|d| d.id.as_str()),
            saved_id,
        )
        .cloned();
        self.list = list;
        self.error = None;
    }

    /// 点选一门课；返回是否真的换了（点当前那门 = 只收列表）。
    pub(crate) fn select(&mut self, id: &str) -> bool {
        if self.current.as_ref().is_some_and(|c| c.id == id) {
            return false;
        }
        let Some(found) = self.list.iter().find(|d| d.id == id).cloned() else {
            return false;
        };
        self.current = Some(found);
        true
    }

    /// 侧栏抬头：课程名 + 下拉列表；收起态只留一枚书图标（点一下展开侧栏）。
    pub(crate) fn render(&self, collapsed: bool, cx: &mut Context<AppShell>) -> AnyElement {
        if collapsed {
            return h_flex()
                .w_full()
                .justify_center()
                .child(
                    Button::new("course-expand")
                        .icon(IconName::BookOpen)
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.expand_courses(cx);
                        })),
                )
                .into_any_element();
        }

        let pal = theme::palette(cx.theme().is_dark());
        let t = cx.theme().clone();
        let title = self
            .current
            .as_ref()
            .map(|d| d.title.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "选择课程".to_string());

        v_flex()
            .w_full()
            .min_w_0()
            .gap_1()
            .child(
                div()
                    .px_1()
                    .text_size(theme::fs(theme::FS_LG))
                    .text_color(pal.fg)
                    .child("Ariadne"),
            )
            .child(
                // 行容器只做底/border；点标题区开合、点右侧垃圾桶删课，两者互不吞事件。
                h_flex()
                    .id("course-row")
                    .w_full()
                    .min_w_0()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .py_1()
                    .rounded(px(theme::RADIUS_SM))
                    .bg(pal.bg_soft)
                    .border_1()
                    .border_color(t.border)
                    .child(
                        h_flex()
                            .id("course-toggle")
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .justify_between()
                            .gap_1()
                            .cursor_pointer()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(theme::fs(theme::FS_MD))
                                    .text_color(pal.fg)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_size(theme::fs(theme::FS_XS))
                                    .text_color(pal.fg_dim)
                                    .child(if self.open { "▴" } else { "▾" }),
                            )
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.toggle_courses(cx);
                            })),
                    )
                    .when(self.current.is_some(), |d| {
                        d.child(
                            div()
                                .id("course-delete")
                                .p_1()
                                .rounded(px(theme::RADIUS_SM))
                                .cursor_pointer()
                                .text_size(theme::fs(theme::FS_SM))
                                .text_color(pal.fg_dim)
                                .hover(|d| d.bg(pal.bg_hover).text_color(pal.error))
                                .child(IconName::Trash)
                                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                    this.open_delete(cx);
                                })),
                        )
                    }),
            )
            .when(self.open, |d| {
                d.child(
                    v_flex()
                        .id("course-list")
                        .w_full()
                        .min_h_0()
                        .max_h(px(240.0))
                        .gap_0p5()
                        .overflow_y_scroll()
                        .when_some(self.error.clone(), |d, err| {
                            d.child(
                                div()
                                    .px_2()
                                    .py_1()
                                    .text_size(theme::fs(theme::FS_XS))
                                    .text_color(pal.error)
                                    .child(err),
                            )
                        })
                        .when(self.list.is_empty() && self.error.is_none(), |d| {
                            d.child(
                                div()
                                    .px_2()
                                    .py_1()
                                    .text_size(theme::fs(theme::FS_XS))
                                    .text_color(pal.fg_faint)
                                    .child("还没有课程：去「生成」跑一次"),
                            )
                        })
                        .children(self.list.iter().map(|course| {
                            let id = course.id.clone();
                            let active = self.current.as_ref().is_some_and(|c| c.id == course.id);
                            div()
                                .id(gpui::ElementId::Name(
                                    format!("course-{}", course.id).into(),
                                ))
                                .px_2()
                                .py_1()
                                .rounded(px(theme::RADIUS_SM))
                                .truncate()
                                .text_size(theme::fs(theme::FS_SM))
                                .cursor_pointer()
                                .when(active, |d| d.bg(pal.accent).text_color(pal.bg))
                                .when(!active, |d| {
                                    d.text_color(pal.fg_dim)
                                        .hover(|d| d.bg(pal.bg_hover).text_color(pal.fg))
                                })
                                .child(course.title.clone())
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.switch_course(&id, cx);
                                }))
                        })),
                )
            })
            .into_any_element()
    }

    /// 删除确认框（整窗遮罩 + 居中卡片）；没打开时返回空元素。
    pub(crate) fn render_delete(&self, cx: &mut Context<AppShell>) -> AnyElement {
        let Some(domain) = self.delete.target.as_ref().filter(|_| self.delete.open) else {
            return gpui::Empty.into_any_element();
        };
        let pal = theme::palette(cx.theme().is_dark());
        let t = cx.theme().clone();
        let duplicate_count = self.list.iter().filter(|d| d.name == domain.name).count();

        let mut card = v_flex()
            .id("delete-dialog")
            .w(px(440.))
            .p_4()
            .gap_2()
            .rounded(px(theme::RADIUS_LG))
            .bg(pal.bg_raised)
            .border_1()
            .border_color(t.border)
            .shadow_xl()
            .child(
                div()
                    .text_size(theme::fs(theme::FS_LG))
                    .text_color(pal.fg)
                    .child("删除课程"),
            )
            .child(
                div()
                    .text_size(theme::fs(theme::FS_MD))
                    .text_color(pal.fg)
                    .child(domain.title.clone()),
            );

        if domain.name != domain.title {
            card = card.child(meta(format!("需求：{}", domain.name), pal.fg_dim));
        }
        card = card.child(meta(format!("创建于 {}", domain.created_at), pal.fg_dim));
        if let Some(dir) = domain.course_dir.clone().filter(|s| !s.trim().is_empty()) {
            card = card.child(meta(
                format!("课程目录：{dir}（只删 .ariadne 下的课程资料，源码目录不动）"),
                pal.fg_dim,
            ));
        }
        if let Some(ov) = self.delete.overview.as_ref() {
            card = card.child(meta(
                format!(
                    "{} 节点 · {} 条边 · {} 术语 · {} 来源 · {} 卡片",
                    ov.node, ov.edge, ov.term, ov.source, ov.card
                ),
                pal.fg_dim,
            ));
        }
        if duplicate_count > 1 {
            card = card.child(meta(
                format!(
                    "还有 {} 门同名课程；本次只删这一门，共用文件会保留。",
                    duplicate_count - 1
                ),
                pal.warning,
            ));
        }
        card = card
            .child(meta(
                "将同时删除这门课的会话、资料工作区、阶段日志和费曼检查记录；不可恢复。".into(),
                pal.error,
            ))
            .when_some(self.delete.blocked.clone(), |d, why| {
                d.child(meta(why, pal.warning))
            })
            .when_some(self.delete.error.clone(), |d, err| {
                d.child(meta(err, pal.error))
            })
            .child(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("delete-cancel")
                            .label("取消")
                            .disabled(self.delete.busy)
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.close_delete(cx);
                            })),
                    )
                    .child(
                        Button::new("delete-confirm")
                            .label("删除课程")
                            .danger()
                            .loading(self.delete.busy)
                            .disabled(self.delete.blocked.is_some())
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.confirm_delete(cx);
                            })),
                    ),
            );

        div()
            .id("delete-mask")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(pal.bg.opacity(0.55))
            .occlude()
            .child(card)
            .into_any_element()
    }
}

/// 确认框里的一行说明。
fn meta(text: String, color: gpui::Hsla) -> gpui::Div {
    div()
        .text_size(theme::fs(theme::FS_XS))
        .text_color(color)
        .child(text)
}

#[cfg(test)]
mod tests {
    use super::pick_domain;
    use ariadne_pipeline::db::DomainRow;

    fn row(id: &str, name: &str, title: &str) -> DomainRow {
        DomainRow {
            id: id.into(),
            name: name.into(),
            title: title.into(),
            course_dir: None,
            created_at: String::new(),
        }
    }

    fn rows() -> Vec<DomainRow> {
        vec![
            row("dom_new", "xv6", "xv6 内核"),
            row("dom_old", "python", "Python 异步"),
        ]
    }

    #[test]
    fn preferred_name_wins() {
        let list = rows();
        let picked = pick_domain(&list, Some("python"), Some("dom_new"), Some("dom_new"));
        assert_eq!(picked.map(|d| d.id.as_str()), Some("dom_old"));
    }

    #[test]
    fn keeps_current_when_nothing_preferred() {
        let list = rows();
        let picked = pick_domain(&list, None, Some("dom_old"), Some("dom_new"));
        assert_eq!(picked.map(|d| d.id.as_str()), Some("dom_old"));
    }

    #[test]
    fn falls_back_to_saved_then_latest() {
        let list = rows();
        assert_eq!(
            pick_domain(&list, None, None, Some("dom_old")).map(|d| d.id.as_str()),
            Some("dom_old")
        );
        assert_eq!(
            pick_domain(&list, None, None, None).map(|d| d.id.as_str()),
            Some("dom_new")
        );
        assert!(pick_domain(&[], None, None, None).is_none());
    }

    #[test]
    fn unknown_preferred_falls_through() {
        let list = rows();
        let picked = pick_domain(&list, Some("go"), Some("dom_old"), None);
        assert_eq!(picked.map(|d| d.id.as_str()), Some("dom_old"));
    }
}
