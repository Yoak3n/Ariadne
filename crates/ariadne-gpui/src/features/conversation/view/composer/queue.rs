//! 输入区里的排队行（从 `composer` 拆出）。

use gpui::prelude::*;
use gpui::{div, px, ClickEvent, Context};
use gpui_kit::component::button::Button;
use gpui_kit::component::h_flex;

use crate::features::conversation::ConversationView;
use crate::theme;

impl ConversationView {
    /// 排队行：条数 + 每条的撤回；停止/失败后显示「继续发送」。
    pub(super) fn queue_row(
        &self,
        pal: &theme::Palette,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let chips: Vec<(usize, String)> = self
            .queue
            .items()
            .enumerate()
            .map(|(index, item)| (index, item.label.clone()))
            .collect();
        let paused = self.queue.paused();
        h_flex()
            .id("queue-row")
            .gap_1()
            .items_center()
            .flex_wrap()
            .child(
                div()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(if paused { pal.warning } else { pal.fg_dim })
                    .child(if paused {
                        format!("排队 {} 条（已暂停）", self.queue.len())
                    } else {
                        format!("排队 {} 条", self.queue.len())
                    }),
            )
            .children(chips.into_iter().map(|(index, label)| {
                h_flex()
                    .id(gpui::ElementId::Name(format!("queue-{index}").into()))
                    .items_center()
                    .gap_1()
                    .px_2()
                    .py_0p5()
                    .rounded(px(theme::RADIUS_SM))
                    .bg(pal.bg_soft)
                    .border_1()
                    .border_color(pal.line)
                    .child(
                        div()
                            .text_size(theme::fs(theme::FS_XS))
                            .text_color(pal.fg_dim)
                            .child(crate::features::conversation::snippet(&label, 22)),
                    )
                    .child(
                        div()
                            .id(gpui::ElementId::Name(
                                format!("queue-remove-{index}").into(),
                            ))
                            .cursor_pointer()
                            .text_size(theme::fs(theme::FS_XS))
                            .text_color(pal.fg_faint)
                            .child("×")
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.queue.remove(index);
                                cx.notify();
                            })),
                    )
                    .into_any_element()
            }))
            .when(paused, |d| {
                d.child(
                    Button::new("resume-queue")
                        .label("继续发送")
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.resume_queue(cx);
                        })),
                )
            })
            .into_any_element()
    }

    /// 继续发送队列（停止/失败后由用户点）。
    pub(super) fn resume_queue(&mut self, cx: &mut Context<Self>) {
        self.queue.resume();
        self.flush_queue(cx);
        cx.notify();
    }
}
