//! 材料阅读窗：一份 Markdown 原文铺进抽屉。渲染交给组件库的 `TextView::markdown`；
//! 读盘在后台，主线程只拿结果。domain / course_dir 由选中事件带给壳再传进来。

use gpui::prelude::*;
use gpui::{div, Context, Render};
use gpui_kit::component::text::TextView;
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _};

use crate::{store, theme};

/// 抽屉里点开的材料（SnapshotView 发给壳，壳切到阅读窗并喂 load）。
#[derive(Debug, Clone)]
pub(crate) struct MaterialSelected {
    pub domain: String,
    pub course_dir: Option<String>,
    pub title: String,
    pub source_path: String,
    /// 原始网址（网页来源才有；阅读窗给一个「打开原网页」入口）。
    pub url: Option<String>,
}

pub(crate) struct ReaderView {
    title: Option<String>,
    url: Option<String>,
    /// `Err(空串)` = 载入中。
    content: Result<String, String>,
}

impl ReaderView {
    pub(crate) fn new() -> Self {
        Self {
            title: None,
            url: None,
            content: Err(String::new()),
        }
    }

    pub(crate) fn load(&mut self, picked: MaterialSelected, cx: &mut Context<Self>) {
        self.title = Some(picked.title);
        self.url = picked.url;
        self.content = Err(String::new());
        let task = cx.background_executor().spawn(async move {
            let db_path = store::state_db_path();
            store::material_text(
                &db_path,
                &picked.domain,
                picked.course_dir.as_deref(),
                &picked.source_path,
            )
        });
        cx.spawn(async move |this, cx| {
            let content = task.await;
            let _ = this.update(cx, |this, cx| {
                this.content = content;
                cx.notify();
            });
        })
        .detach();
    }
}

impl Render for ReaderView {
    fn render(&mut self, _: &mut gpui::Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        let pal = theme::palette(cx.theme().is_dark());
        let title = self.title.clone().unwrap_or_default();
        let url = self.url.clone().filter(|url| !url.trim().is_empty());
        v_flex()
            .size_full()
            .child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(theme::fs(theme::FS_MD))
                            .text_color(pal.fg)
                            .child(title),
                    )
                    .when_some(url, |d, url| {
                        d.child(
                            div()
                                .id("reader-open-url")
                                .text_size(theme::fs(theme::FS_XS))
                                .text_color(pal.accent)
                                .cursor_pointer()
                                .child("打开原网页 ↗")
                                .on_click(cx.listener(move |_, _: &gpui::ClickEvent, _, cx| {
                                    cx.open_url(&url);
                                })),
                        )
                    }),
            )
            .child(match &self.content {
                Err(e) if e.is_empty() => div()
                    .p_4()
                    .text_color(pal.fg_dim)
                    .text_size(theme::fs(theme::FS_SM))
                    .child("读取材料中…")
                    .into_any_element(),
                Err(e) => div()
                    .p_4()
                    .text_color(pal.error)
                    .text_size(theme::fs(theme::FS_SM))
                    .child(e.clone())
                    .into_any_element(),
                Ok(text) => div()
                    .id("reader-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_3()
                    .child(TextView::markdown("reader-md", text.clone()))
                    .into_any_element(),
            })
            .into_any_element()
    }
}
