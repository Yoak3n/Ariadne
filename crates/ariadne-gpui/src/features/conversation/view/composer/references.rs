//! 输入区里的引用块与引用面板（从 `composer` 拆出）。

use gpui::prelude::*;
use gpui::{div, px, ClickEvent, Context, Window};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::Input;
use gpui_kit::component::{h_flex, v_flex};

use crate::features::conversation::references;
use crate::features::conversation::ConversationView;
use crate::theme;

impl ConversationView {
    /// 已加的引用块：一排可撤回的 chip。
    pub(super) fn reference_chips(
        &self,
        pal: &theme::Palette,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let chips: Vec<(usize, String)> = self
            .references
            .iter()
            .enumerate()
            .map(|(index, block)| (index, references::block_label(block).to_string()))
            .collect();
        h_flex()
            .id("reference-chips")
            .gap_1()
            .flex_wrap()
            .children(chips.into_iter().map(|(index, label)| {
                h_flex()
                    .id(gpui::ElementId::Name(format!("reference-{index}").into()))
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
                            .child(crate::features::conversation::snippet(&label, 28)),
                    )
                    .child(
                        div()
                            .id(gpui::ElementId::Name(
                                format!("reference-remove-{index}").into(),
                            ))
                            .cursor_pointer()
                            .text_size(theme::fs(theme::FS_XS))
                            .text_color(pal.fg_faint)
                            .child("×")
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                if index < this.references.len() {
                                    this.references.remove(index);
                                    cx.notify();
                                }
                            })),
                    )
                    .into_any_element()
            }))
            .into_any_element()
    }

    /// 「+ 引用」面板：文件 + 行区间 / URL。
    pub(super) fn reference_menu(
        &mut self,
        pal: &theme::Palette,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let file_row = h_flex()
            .gap_1()
            .items_center()
            .child(
                div()
                    .w(px(32.))
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.fg_dim)
                    .child("文件"),
            )
            .child(Input::new(&self.file_path_input).flex_1().min_w(px(120.)))
            .child(Input::new(&self.file_lines_input).w(px(96.)))
            .child(
                Button::new("add-file-reference")
                    .label("加入")
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.add_file_reference(window, cx);
                    })),
            );
        let url_row = h_flex()
            .gap_1()
            .items_center()
            .child(
                div()
                    .w(px(32.))
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.fg_dim)
                    .child("网址"),
            )
            .child(Input::new(&self.url_input).flex_1().min_w(px(120.)))
            .child(
                Button::new("add-url-reference")
                    .label("加入")
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.add_url_reference(window, cx);
                    })),
            );
        v_flex()
            .id("reference-menu")
            .gap_1()
            .p_2()
            .rounded(px(theme::RADIUS_SM))
            .border_1()
            .border_color(pal.line)
            .bg(pal.bg)
            .child(file_row)
            .child(url_row)
            .when_some(self.reference_error.clone(), |d, error| {
                d.child(
                    div()
                        .text_size(theme::fs(theme::FS_XS))
                        .text_color(pal.error)
                        .child(error),
                )
            })
            .child(
                h_flex().justify_end().child(
                    div()
                        .id("close-reference-menu")
                        .cursor_pointer()
                        .text_size(theme::fs(theme::FS_XS))
                        .text_color(pal.fg_dim)
                        .child("收起")
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.reference_menu_open = false;
                            cx.notify();
                        })),
                ),
            )
            .into_any_element()
    }

    pub(super) fn add_file_reference(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.file_path_input.read(cx).value().trim().to_string();
        let lines = self.file_lines_input.read(cx).value().trim().to_string();
        match references::file_reference(&path, &lines) {
            Ok(block) => {
                self.references.push(block);
                self.reference_error = None;
                self.file_path_input
                    .update(cx, |input, cx| input.set_value("", window, cx));
                self.file_lines_input
                    .update(cx, |input, cx| input.set_value("", window, cx));
            }
            Err(error) => self.reference_error = Some(error),
        }
        cx.notify();
    }

    pub(super) fn add_url_reference(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let url = self.url_input.read(cx).value().trim().to_string();
        match references::url_reference(&url) {
            Ok(block) => {
                self.references.push(block);
                self.reference_error = None;
                self.url_input
                    .update(cx, |input, cx| input.set_value("", window, cx));
            }
            Err(error) => self.reference_error = Some(error),
        }
        cx.notify();
    }
}
