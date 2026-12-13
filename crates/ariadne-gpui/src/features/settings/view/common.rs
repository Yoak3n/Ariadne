//! 设置页共用构件：分节卡片 / 字段 / 提示 / 三选一按钮。
//!
//! 只做呈现，不读写配置；颜色与刻度一律取 `theme`。

use gpui::prelude::*;
use gpui::{div, px, AnyElement, App, ClickEvent, Context, Div, Entity, Window};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{v_flex, ActiveTheme as _};

use crate::features::settings::state::Notice;
use crate::features::settings::SettingsView;
use crate::theme;

/// 一节卡片：标题 + 一句说明 + 内容。
pub fn section(title: &str, hint: &str, cx: &App) -> Div {
    let pal = theme::palette(cx.theme().is_dark());
    v_flex()
        .w_full()
        .gap_2()
        .p_3()
        .rounded(px(theme::RADIUS_LG))
        .bg(pal.bg_soft)
        .border_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .text_size(theme::fs(theme::FS_LG))
                .text_color(pal.fg)
                .child(title.to_string()),
        )
        .when(!hint.is_empty(), |card| card.child(hint_line(hint, cx)))
}

/// 次要说明一行。
pub fn hint_line(text: impl Into<String>, cx: &App) -> AnyElement {
    let pal = theme::palette(cx.theme().is_dark());
    div()
        .text_size(theme::fs(theme::FS_SM))
        .text_color(pal.fg_dim)
        .child(text.into())
        .into_any_element()
}

/// 一行的结果提示（绿 / 红）。
pub fn notice_line(notice: &Notice, cx: &App) -> AnyElement {
    let pal = theme::palette(cx.theme().is_dark());
    let (prefix, color) = if notice.ok {
        ("✓ ", pal.ok)
    } else {
        ("✗ ", pal.error)
    };
    div()
        .text_size(theme::fs(theme::FS_SM))
        .text_color(color)
        .child(format!("{prefix}{}", notice.text))
        .into_any_element()
}

/// 标签 + 输入框。
pub fn field(label: &str, input: &Entity<InputState>, cx: &App) -> AnyElement {
    let pal = theme::palette(cx.theme().is_dark());
    v_flex()
        .w_full()
        .gap_1()
        .child(
            div()
                .text_size(theme::fs(theme::FS_SM))
                .text_color(pal.fg_dim)
                .child(label.to_string()),
        )
        .child(Input::new(input).w_full())
        .into_any_element()
}

/// 三选一 / 开关按钮：选中用主色实底，未选中用弱底描边。
pub fn chip(
    id: &'static str,
    label: &'static str,
    active: bool,
    cx: &mut Context<SettingsView>,
    on_click: impl Fn(&mut SettingsView, &mut Window, &mut Context<SettingsView>) + 'static,
) -> AnyElement {
    let pal = theme::palette(cx.theme().is_dark());
    let border = cx.theme().border;
    div()
        .id(id)
        .px_2()
        .py_1()
        .rounded(px(theme::RADIUS_SM))
        .cursor_pointer()
        .text_size(theme::fs(theme::FS_SM))
        .when(active, |chip| chip.bg(pal.accent).text_color(pal.bg))
        .when(!active, |chip| {
            chip.bg(pal.bg)
                .text_color(pal.fg_dim)
                .border_1()
                .border_color(border)
                .hover(|chip| chip.bg(pal.bg_hover).text_color(pal.fg))
        })
        .child(label)
        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| on_click(this, window, cx)))
        .into_any_element()
}
