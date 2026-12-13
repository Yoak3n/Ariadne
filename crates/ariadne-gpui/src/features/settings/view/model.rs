//! 模型一节：API key / 端点 / 模型 + 保存 + 连接测试。

use gpui::prelude::*;
use gpui::{AnyElement, ClickEvent, Context};
use gpui_kit::component::button::Button;
use gpui_kit::component::{h_flex, Disableable as _};

use crate::features::settings::view::common::{field, notice_line, section};
use crate::features::settings::SettingsView;

impl SettingsView {
    pub fn model_section(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let configured = self
            .status
            .as_ref()
            .is_some_and(|status| status.llm.configured);
        let hint = if configured {
            "已配置。key 不回显；留空保存表示保持不变。"
        } else {
            "尚未配置：填写 API Key 后保存，或先测试连接。"
        };
        section("模型", hint, cx)
            .child(field("API Key", &self.llm_key, cx))
            .child(field("端点（OpenAI 兼容）", &self.llm_base, cx))
            .child(field("模型", &self.llm_model, cx))
            .child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .child(Button::new("save-llm").label("保存").on_click(
                        cx.listener(|this, _: &ClickEvent, window, cx| this.save_llm(window, cx)),
                    ))
                    .child(
                        Button::new("test-llm")
                            .label(if self.testing {
                                "测试中…"
                            } else {
                                "测试连接"
                            })
                            .loading(self.testing)
                            .disabled(self.testing)
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                this.start_test(window, cx)
                            })),
                    )
                    .when_some(self.llm_notice.clone(), |row, notice| {
                        row.child(notice_line(&notice, cx))
                    }),
            )
            .into_any_element()
    }
}
