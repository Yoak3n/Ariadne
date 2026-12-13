//! 渲染一节：无头浏览器开关、可执行文件、单页超时。
//!
//! 启用后 `fetch_source` / `fetch_url` / `crawl` 先经浏览器渲染，失败回退纯 HTTP。

use gpui::prelude::*;
use gpui::{AnyElement, ClickEvent, Context};
use gpui_kit::component::button::Button;
use gpui_kit::component::h_flex;

use crate::features::settings::view::common::{chip, field, hint_line, notice_line, section};
use crate::features::settings::SettingsView;

impl SettingsView {
    pub fn browser_section(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let current = self.status.as_ref().map(|status| match &status.browser {
            Ok(Some(summary)) => match summary.executable.as_deref() {
                Some(path) => format!("当前：启用 · {path}"),
                None => "当前：启用 · 自动探测浏览器".to_string(),
            },
            Ok(None) => "当前：关闭（纯 HTTP 抓取）".to_string(),
            Err(_) => "当前：配置文件里的 [browser] 有误，见下方提示".to_string(),
        });

        let mut card = section(
            "渲染",
            "需要 JS 的站点（文档 / 社区）用无头浏览器取正文；关闭时只走纯 HTTP。",
            cx,
        );
        card = card.when_some(current, |card, text| card.child(hint_line(text, cx)));
        card = card.child(
            h_flex()
                .gap_2()
                .child(self.browser_chip(false, "关闭", "browser-off", cx))
                .child(self.browser_chip(true, "启用", "browser-on", cx)),
        );

        if self.browser_on {
            card = card
                .child(field(
                    "浏览器可执行文件（留空自动探测）",
                    &self.browser_exec,
                    cx,
                ))
                .child(field("单页超时（5–300 秒）", &self.browser_timeout, cx));
        }

        card.child(
            h_flex()
                .items_center()
                .gap_2()
                .child(Button::new("save-browser").label("保存").on_click(
                    cx.listener(|this, _: &ClickEvent, window, cx| this.save_browser(window, cx)),
                ))
                .when_some(self.browser_notice.clone(), |row, notice| {
                    row.child(notice_line(&notice, cx))
                }),
        )
        .into_any_element()
    }

    fn browser_chip(
        &mut self,
        on: bool,
        label: &'static str,
        id: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        chip(
            id,
            label,
            self.browser_on == on,
            cx,
            move |this, _window, cx| {
                this.browser_on = on;
                this.browser_notice = None;
                cx.notify();
            },
        )
    }
}
