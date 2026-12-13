//! 检索一节：关闭 / Tavily / SearXNG，端点、key（多 key 轮转）、条数。

use ariadne_pipeline::run::SearchBackend;
use gpui::prelude::*;
use gpui::{AnyElement, ClickEvent, Context};
use gpui_kit::component::button::Button;
use gpui_kit::component::h_flex;

use crate::features::settings::view::common::{chip, field, hint_line, notice_line, section};
use crate::features::settings::SettingsView;

impl SettingsView {
    pub fn search_section(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let current = self.status.as_ref().map(|status| match &status.search {
            Ok(Some(summary)) => format!(
                "当前：{} · {} 个 key · 每次 {} 条",
                summary.backend, summary.key_count, summary.max_results
            ),
            Ok(None) => "当前：未启用（不挂检索工具）".to_string(),
            Err(_) => "当前：配置文件里的 [search] 有误，见下方提示".to_string(),
        });

        let mut card = section(
            "检索",
            "研究线的 web_search 来源；没有配置就不挂这个工具。",
            cx,
        );
        card = card.when_some(current, |card, text| card.child(hint_line(text, cx)));
        card = card.child(
            h_flex()
                .gap_2()
                .child(self.backend_chip(None, "关闭", "search-off", cx))
                .child(self.backend_chip(
                    Some(SearchBackend::Tavily),
                    "Tavily",
                    "search-tavily",
                    cx,
                ))
                .child(self.backend_chip(
                    Some(SearchBackend::Searxng),
                    "SearXNG",
                    "search-searxng",
                    cx,
                )),
        );

        match self.search_backend {
            None => {
                card = card.child(hint_line("未启用：模型不会拿到 web_search。", cx));
            }
            Some(SearchBackend::Tavily) => {
                card = card
                    .child(field(
                        "API Keys（多个用逗号分隔，轮转摊配额）",
                        &self.search_keys,
                        cx,
                    ))
                    .child(field("端点（留空用官方端点）", &self.search_base, cx))
                    .child(field("每次返回条数（1–20）", &self.search_max, cx));
            }
            Some(SearchBackend::Searxng) => {
                card = card
                    .child(field("实例地址（必填）", &self.search_base, cx))
                    .child(field("每次返回条数（1–20）", &self.search_max, cx));
            }
        }

        card.child(
            h_flex()
                .items_center()
                .gap_2()
                .child(Button::new("save-search").label("保存").on_click(
                    cx.listener(|this, _: &ClickEvent, window, cx| this.save_search(window, cx)),
                ))
                .when_some(self.search_notice.clone(), |row, notice| {
                    row.child(notice_line(&notice, cx))
                }),
        )
        .into_any_element()
    }

    fn backend_chip(
        &mut self,
        backend: Option<SearchBackend>,
        label: &'static str,
        id: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        chip(
            id,
            label,
            self.search_backend == backend,
            cx,
            move |this, _window, cx| {
                this.search_backend = backend;
                this.search_notice = None;
                cx.notify();
            },
        )
    }
}
