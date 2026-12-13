//! 右栏选段：事件、草稿与引用块构造（纯逻辑，渲染在 `detail`）。

use ariadne_pipeline::chat::reference::ReferenceBlock;
use gpui::prelude::*;
use gpui::{div, px, AnyElement, ClickEvent, Context};
use gpui_kit::component::h_flex;

use super::detail::TurnDetail;
use super::references;
use crate::theme;

/// 用户点了「引用这段」。
#[derive(Debug, Clone)]
pub struct ReferenceSelected {
    pub block: ReferenceBlock,
}

/// 当前选区：原文 + 源码行区间。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionDraft {
    pub text: String,
    pub span: Option<(usize, usize)>,
}

impl SelectionDraft {
    /// 变成引用块；标签用「讲义 · 第 N 轮 · 第 a–b 行」。
    pub fn to_block(&self, turn: Option<u32>) -> ReferenceBlock {
        ReferenceBlock::Selection {
            label: references::selection_label(turn, self.span),
            text: self.text.clone(),
        }
    }
}

/// 选区操作条：选中字数 + 引用 / 取消。
pub fn bar(
    selection: &SelectionDraft,
    pal: &theme::Palette,
    cx: &mut Context<TurnDetail>,
) -> AnyElement {
    h_flex()
        .items_center()
        .gap_2()
        .mb_2()
        .px_2()
        .py_1()
        .rounded(px(theme::RADIUS_SM))
        .border_1()
        .border_color(pal.line)
        .bg(pal.bg_soft)
        .child(
            div()
                .text_size(theme::fs(theme::FS_XS))
                .text_color(pal.fg_dim)
                .child(format!("已选中 {} 字", selection.text.chars().count())),
        )
        .child(div().flex_1())
        .child(
            div()
                .id("refer-selection")
                .cursor_pointer()
                .text_size(theme::fs(theme::FS_XS))
                .text_color(pal.accent)
                .child("引用这段")
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.refer_selection(cx))),
        )
        .child(
            div()
                .id("note-selection")
                .cursor_pointer()
                .text_size(theme::fs(theme::FS_XS))
                .text_color(pal.warning)
                .child("做笔记")
                .on_click(
                    cx.listener(|this, _: &ClickEvent, window, cx| this.start_note(window, cx)),
                ),
        )
        .child(
            div()
                .id("clear-selection")
                .cursor_pointer()
                .text_size(theme::fs(theme::FS_XS))
                .text_color(pal.fg_dim)
                .child("取消")
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.clear_selection(cx))),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_becomes_a_labelled_reference_block() {
        let draft = SelectionDraft {
            text: "极限的定义".into(),
            span: Some((12, 13)),
        };
        let block = draft.to_block(Some(3));
        let ReferenceBlock::Selection { label, text } = block else {
            panic!("应是选段引用");
        };
        assert_eq!(label, "讲义 · 第 3 轮 · 第 12–13 行");
        assert_eq!(text, "极限的定义");
    }
}
