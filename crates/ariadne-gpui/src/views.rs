//! 视图词表与切换。五个视图对应 web 版五个 features（conversation / graph / check /
//! state / research），每个功能一目录的纵切在这里同样成立：占位先立骨架，实现逐个长进
//! `features/<名>/`。本文件只管「有哪些视图、标题是什么、当前渲染谁」。

use gpui::prelude::*;
use gpui::{div, AnyElement};
use gpui_kit::component::v_flex;

use crate::theme;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ViewId {
    Conversation,
    Graph,
    Check,
    State,
    Research,
}

impl ViewId {
    pub(crate) const ALL: [ViewId; 5] = [
        ViewId::Conversation,
        ViewId::Graph,
        ViewId::Check,
        ViewId::State,
        ViewId::Research,
    ];

    pub(crate) fn title(self) -> &'static str {
        match self {
            ViewId::Conversation => "会话",
            ViewId::Graph => "知识地图",
            ViewId::Check => "费曼检查",
            ViewId::State => "状态",
            ViewId::Research => "生成",
        }
    }

    /// 占位面板：骨架期给每个视图一块正确的位置与标题，内容随后逐个替换。
    pub(crate) fn render(self) -> AnyElement {
        let pal = theme::dark_warm();
        div()
            .size_full()
            .p_4()
            .text_color(pal.fg_dim)
            .text_size(theme::fs(theme::FS_SM))
            .child(format!("「{}」视图待实装", self.title()))
            .into_any_element()
    }
}

/// 主区骨架：标题条 + 视图内容。标题条由 app.rs 放切换与抽屉按钮，这里只铺视图。
pub(crate) fn render_body(id: ViewId) -> AnyElement {
    v_flex()
        .size_full()
        .flex_1()
        .min_h_0()
        .child(id.render())
        .into_any_element()
}
