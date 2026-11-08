//! 线③ 视图：检查历史（事实源 = `check-<slug>.jsonl`，append-only）。
//! 一条记录一卡：概念 + 判定档位 + 缺/错清单 + 建议。起跑检查的动作随后接。

use gpui::prelude::*;
use gpui::{div, px, Context, Window};
use gpui_kit::component::v_flex;

use ariadne_pipeline::check::CheckLog;

use crate::{store, theme};

pub(crate) struct CheckView {
    history: Vec<CheckLog>,
    error: Option<String>,
    loading: bool,
}

impl CheckView {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            history: Vec::new(),
            error: None,
            loading: true,
        };
        this.spawn_load(cx);
        this
    }

    /// 起一次后台载入（首帧与「刷新」共用）。
    fn spawn_load(&mut self, cx: &mut Context<Self>) {
        self.loading = true;
        let task = cx.background_executor().spawn(async move {
            let db_path = store::state_db_path();
            match store::latest_domain(&db_path) {
                Ok(domain) => {
                    let history = store::check_history(&db_path, &domain.name);
                    (Some(domain), history)
                }
                Err(_) => (None, Vec::new()),
            }
        });
        cx.spawn(async move |this, cx| {
            let (domain, history) = task.await;
            let _ = this.update(cx, |this, cx| {
                this.loading = false;
                this.history = history;
                this.error = domain.is_none().then(|| "库中还没有任何领域".to_string());
                cx.notify();
            });
        })
        .detach();
    }
}

/// 判定档位 → 呈现色。未知档位走灰。
fn verdict_color(verdict: &str, pal: &theme::Palette) -> gpui::Hsla {
    match verdict {
        "讲清了" => pal.ok,
        "差一点" => pal.warning,
        "没讲清" => pal.error,
        _ => pal.fg_dim,
    }
}

impl Render for CheckView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        let pal = theme::dark_warm();

        if self.loading {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(pal.fg_dim)
                .text_size(theme::fs(theme::FS_MD))
                .child("读取检查历史中…")
                .into_any_element();
        }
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
        if self.history.is_empty() {
            return v_flex()
                .size_full()
                .child(
                    div()
                        .id("check-refresh")
                        .px_3()
                        .py_2()
                        .text_size(theme::fs(theme::FS_XS))
                        .text_color(pal.accent)
                        .cursor_pointer()
                        .child("↻ 刷新")
                        .on_click(cx.listener(|this, _, _, cx| this.spawn_load(cx))),
                )
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(pal.fg_dim)
                        .text_size(theme::fs(theme::FS_MD))
                        .child("还没有检查记录：对着一个节点用自己的话讲一遍"),
                )
                .into_any_element();
        }

        let cards = self.history.iter().rev().map(|c| {
            v_flex()
                .mx_3()
                .my_2()
                .p_3()
                .gap_1()
                .rounded(px(theme::RADIUS_MD))
                .bg(pal.bg_soft)
                .border_1()
                .border_color(pal.line)
                .child(
                    // 概念 + 档位 + 时间一行
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_size(theme::fs(theme::FS_LG))
                                .text_color(pal.fg)
                                .child(c.node.clone()),
                        )
                        .child(
                            div()
                                .px_2()
                                .py_0p5()
                                .rounded(px(theme::RADIUS_SM))
                                .bg(pal.bg_raised)
                                .text_size(theme::fs(theme::FS_XS))
                                .text_color(verdict_color(&c.verdict, &pal))
                                .child(c.verdict.clone()),
                        )
                        .child(
                            div()
                                .flex_1()
                                .text_size(theme::fs(theme::FS_XS))
                                .text_color(pal.fg_faint)
                                .child(c.created_at.clone()),
                        ),
                )
                .when(!c.covered.is_empty(), |d| {
                    d.child(
                        div()
                            .text_size(theme::fs(theme::FS_SM))
                            .text_color(pal.ok)
                            .child(format!("讲到了：{}", c.covered.join("、"))),
                    )
                })
                .children(c.missing.iter().map(|m| {
                    div()
                        .text_size(theme::fs(theme::FS_SM))
                        .text_color(pal.warning)
                        .child(format!("缺 {}：{}", m.node, m.why))
                }))
                .children(c.wrong.iter().map(|w| {
                    div()
                        .text_size(theme::fs(theme::FS_SM))
                        .text_color(pal.error)
                        .child(format!("错 {} → {}", w.point, w.fix))
                }))
                .when_some(c.advice.clone(), |d, advice| {
                    d.child(
                        div()
                            .text_size(theme::fs(theme::FS_SM))
                            .text_color(pal.fg_dim)
                            .child(advice),
                    )
                })
        });

        v_flex()
            .id("check-list")
            .size_full()
            .overflow_y_scroll()
            .child(
                div()
                    .id("check-refresh")
                    .px_3()
                    .py_2()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.accent)
                    .cursor_pointer()
                    .child("↻ 刷新")
                    .on_click(cx.listener(|this, _, _, cx| this.spawn_load(cx))),
            )
            .children(cards)
            .into_any_element()
    }
}
