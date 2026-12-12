//! 框架画布：可点选 / 双击改名 / 加子节点 / 移动 / 删除的思维导图。
//!
//! 布局在 `research::draft::layout`（纯函数）；这里只负责平移缩放、画线、卡片与工具栏。

mod canvas;
mod drag;
mod indicator;
mod links;
mod preview;
mod trash;

use gpui::prelude::*;
use gpui::{div, AnyElement, Context, Window};
use gpui_kit::component::button::Button;
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _, Disableable as _};

use super::ResearchView;
use crate::features::research::draft::layout;
use crate::theme;

impl ResearchView {
    pub(super) fn render_framework_pane(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let pal = theme::palette(cx.theme().is_dark());
        let Some(draft) = self.draft.as_ref() else {
            return div().into_any_element();
        };
        let layout = layout(&draft.root);
        let title = draft.title.clone();
        let count = draft.node_count();
        let branches = draft.root.children.len();
        let selected_is_root = self
            .selected
            .as_deref()
            .zip(self.draft.as_ref())
            .is_some_and(|(id, draft)| id == draft.root.id);
        let editable = self.draft.is_some() && !self.busy() && self.completion.is_none();
        let has_selection = self.selected.is_some();

        let toolbar = v_flex()
            .px_3()
            .py_2()
            .gap_1()
            .border_b_1()
            .border_color(pal.line)
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .text_size(theme::fs(theme::FS_MD))
                            .text_color(pal.fg)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(theme::fs(theme::FS_XS))
                            .text_color(pal.fg_faint)
                            .child(format!("{count} 节点 · {branches} 分支")),
                    )
                    .child(div().flex_1())
                    .child(
                        Button::new("framework-fit")
                            .label("适配")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.canvas_fitted = false;
                                this.fit_canvas(cx);
                            })),
                    ),
            )
            .when(!self.draft_editable && self.current.is_some(), |this| {
                this.child(
                    h_flex().child(
                        Button::new("framework-trash")
                            .label(if self.show_trash {
                                "关闭回收站"
                            } else {
                                "回收站"
                            })
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_trash(cx))),
                    ),
                )
            })
            .when(editable, |this| {
                this.child(
                    h_flex()
                        .gap_1()
                        .flex_wrap()
                        .child(
                            Button::new("framework-add-child")
                                .label("+ 子节点")
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.add_child(window, cx)),
                                ),
                        )
                        .child(
                            Button::new("framework-add-sibling")
                                .label("+ 同级")
                                .disabled(!has_selection || selected_is_root)
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.add_sibling(window, cx)),
                                ),
                        )
                        .child(
                            Button::new("framework-rename")
                                .label("改名")
                                .disabled(!has_selection)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    if let Some(id) = this.selected.clone() {
                                        this.begin_rename(id, window, cx);
                                    }
                                })),
                        )
                        .child(
                            Button::new("framework-move")
                                .label("移动")
                                .disabled(!has_selection || selected_is_root)
                                .on_click(cx.listener(|this, _, _, cx| this.start_move(cx))),
                        )
                        .child(
                            Button::new("framework-up")
                                .label("↑")
                                .disabled(!has_selection)
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.move_selected(true, cx)),
                                ),
                        )
                        .child(
                            Button::new("framework-down")
                                .label("↓")
                                .disabled(!has_selection)
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.move_selected(false, cx)),
                                ),
                        )
                        .child(
                            Button::new("framework-delete")
                                .label(if self.confirm_delete.is_some() {
                                    "确认删除"
                                } else {
                                    "删除"
                                })
                                .disabled(!has_selection || selected_is_root)
                                .on_click(cx.listener(|this, _, _, cx| this.delete_selected(cx))),
                        ),
                )
            })
            .when_some(self.move_mode.clone(), |this, _| {
                this.child(
                    div()
                        .text_size(theme::fs(theme::FS_XS))
                        .text_color(pal.info)
                        .child("点目标父节点完成移动；点空白处取消。"),
                )
            })
            .when_some(self.draft_error.clone(), |this, error| {
                this.child(
                    div()
                        .text_size(theme::fs(theme::FS_XS))
                        .text_color(pal.error)
                        .child(error),
                )
            });

        v_flex()
            .size_full()
            .child(toolbar)
            .when(self.show_trash, |this| this.child(self.trash_panel(cx)))
            .child(self.canvas(layout, window, cx))
            .into_any_element()
    }
}
