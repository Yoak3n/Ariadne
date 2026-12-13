//! 右栏：澄清对话 / 提问卡 / 输入区 / 复核摘要。

use gpui::prelude::*;
use gpui::{div, px, AnyElement, Context, Window};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::Textarea;
use gpui_kit::component::text::TextView;
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _, Disableable as _};

use super::shimmer::shimmer;
use super::ResearchView;
use crate::features::research::state::{ChatRole, Phase};
use crate::theme;

impl ResearchView {
    pub fn render_conversation(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let pal = theme::palette(cx.theme().is_dark());
        let entries = self.chat.iter().enumerate().map(|(index, entry)| {
            let (label, color) = match entry.role {
                ChatRole::User => ("你", pal.accent),
                ChatRole::Assistant => ("agent", pal.ok),
                ChatRole::System => ("进展", pal.fg_faint),
            };
            v_flex()
                .id(gpui::ElementId::Name(format!("chat-{index}").into()))
                .gap_1()
                .child(
                    div()
                        .text_size(theme::fs(theme::FS_XS))
                        .text_color(color)
                        .child(label),
                )
                .child(
                    div()
                        .text_size(theme::fs(theme::FS_BASE))
                        .text_color(if entry.role == ChatRole::System {
                            pal.fg_dim
                        } else {
                            pal.fg
                        })
                        .line_height(gpui::relative(theme::LH_BASE))
                        .child(if entry.role == ChatRole::Assistant {
                            TextView::markdown(format!("chat-md-{index}"), entry.text.clone())
                                .into_any_element()
                        } else {
                            div().child(entry.text.clone()).into_any_element()
                        }),
                )
        });

        let transcript = div()
            .id("workspace-chat-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.chat_scroll)
            .px_4()
            .py_3()
            .child(v_flex().gap_3().children(entries));

        let mut footer = v_flex().gap_2().px_4().pb_4().pt_2();
        if self.question.is_some() {
            // 表单自己带提交/跳过；页脚聊天输入先收起来，避免「打字被当成答案」。
            footer = footer.child(self.render_question_form(window, cx));
        } else {
            let can_send = !self.running
                && !self.grill_running
                && !self.completion_running
                && !(self.phase == Phase::Review && self.completion.is_some());
            footer =
                footer
                    .child(Textarea::new(&self.chat_input).min_h(px(38.0)))
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(
                                Button::new("workspace-send")
                                    .label("发送")
                                    .disabled(!can_send)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.send_message(window, cx)
                                    })),
                            )
                            .when(self.grill_running, |this| {
                                this.child(
                                    shimmer(
                                        "workspace-grill-shimmer",
                                        "澄清中…",
                                        theme::fs(theme::FS_XS),
                                        pal.accent,
                                    )
                                    .flex_shrink_0(),
                                )
                            })
                            .when(self.completion_running, |this| {
                                this.child(
                                    shimmer(
                                        "workspace-completion-shimmer",
                                        "修改方案生成中…",
                                        theme::fs(theme::FS_XS),
                                        pal.accent,
                                    )
                                    .flex_shrink_0(),
                                )
                            })
                            .child(div().flex_1())
                            .when(
                                self.phase == Phase::Grill && !self.grill_running && !self.running,
                                |this| {
                                    this.child(
                                        Button::new("workspace-start-generate")
                                            .label("开始生成")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.begin_generate(cx)
                                            })),
                                    )
                                },
                            ),
                    );
        }

        v_flex()
            .size_full()
            .child(transcript)
            .child(footer)
            .into_any_element()
    }
}
