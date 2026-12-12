//! 右栏实时面：生成中的这一轮（你问的 + 正在发生的过程 + 正在到达的正文）。
//!
//! 等待期右栏读它，轮末由轮详情（`detail.rs`）接手——与 web 版把
//! 「正在跑的那一轮」当作正文流尾部读同一口径（`ConversationCanvas.liveBlocks`）。
//! 状态行与画布占位卡同源（`live::LiveTurn::headline`）。

use gpui::prelude::*;
use gpui::{div, px, ScrollHandle};
use gpui_kit::component::{h_flex, v_flex};

use crate::features::conversation::blocks;
use crate::features::conversation::detail_style::section;
use crate::features::conversation::live::LiveTurn;
use crate::features::conversation::live_activity::{LiveItem, ToolRun};
use crate::theme;

/// 实时面整体（可滚动；贴底跟随由会话视图按滚动位置决定）。
pub(crate) fn render(
    live: &LiveTurn,
    pal: &theme::Palette,
    scroll: &ScrollHandle,
) -> gpui::AnyElement {
    let mut pane = v_flex()
        .id("live-pane")
        .size_full()
        .track_scroll(scroll)
        .overflow_y_scroll()
        .p_3()
        .gap_1()
        .child(
            h_flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_size(theme::fs(theme::FS_MD))
                        .text_color(pal.accent)
                        .child(live.headline()),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .text_size(theme::fs(theme::FS_XS))
                        .text_color(pal.fg_faint)
                        .child("实时输出"),
                ),
        );

    if let Some(user) = &live.user {
        pane = pane.child(section("用户", pal)).child(
            div()
                .text_size(theme::fs(theme::FS_BASE))
                .text_color(pal.fg)
                .line_height(gpui::relative(theme::LH_LOOSE))
                .child(user.clone()),
        );
    }

    if !live.activity.is_empty() {
        pane = pane
            .child(section("过程", pal))
            .child(activity_block(live, pal));
    }

    if !live.reply.trim().is_empty() {
        pane = pane.child(section("回复", pal)).child(
            div()
                .text_size(theme::fs(theme::FS_BASE))
                .text_color(pal.fg)
                .line_height(gpui::relative(theme::LH_BASE))
                .child(blocks::render_live(&live.reply, pal)),
        );
    } else if !live.has_content() {
        // 有活动就不摆占位句：过程块自己会说「正在发生什么」。
        pane = pane.child(
            div()
                .pt_2()
                .text_size(theme::fs(theme::FS_SM))
                .text_color(pal.fg_dim)
                .child(live.waiting_text()),
        );
    }

    pane.into_any_element()
}

/// 过程块：按到达顺序铺思考段与每一次工具往返。
fn activity_block(live: &LiveTurn, pal: &theme::Palette) -> gpui::Div {
    let mut block = v_flex().gap_1();
    for item in &live.activity.items {
        match item {
            LiveItem::Thinking(text) => {
                let text = text.trim();
                if text.is_empty() {
                    continue;
                }
                block = block.child(
                    div()
                        .text_size(theme::fs(theme::FS_SM))
                        .text_color(pal.fg_dim)
                        .line_height(gpui::relative(theme::LH_BASE))
                        .child(text.to_string()),
                );
            }
            LiveItem::Tool(tool) => block = block.child(tool_row(tool, pal)),
        }
    }
    block
}

/// 一次工具往返：优先说模型写的那句人话；没写才退回工具名 + 参数预览。
fn tool_row(tool: &ToolRun, pal: &theme::Palette) -> gpui::Div {
    let (state, color) = match tool.ok {
        None => ("进行中", pal.info),
        Some(true) => ("完成", pal.ok),
        Some(false) => ("失败/被拒", pal.error),
    };
    let human = tool.note.as_deref();
    let mut row = v_flex().gap_0p5().child(
        h_flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .text_size(theme::fs(theme::FS_SM))
                    .text_color(if human.is_some() { pal.fg } else { pal.info })
                    .child(match human {
                        Some(note) => note.to_string(),
                        None => format!("工具 {}", tool.name),
                    }),
            )
            .child(
                div()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(color)
                    .child(state),
            ),
    );
    match human {
        Some(_) => {
            row = row.child(
                div()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.fg_faint)
                    .child(format!("工具 {} · {}", tool.name, state)),
            );
        }
        None => {
            row = row.child(
                div()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.fg_faint)
                    .child(tool.arguments.clone()),
            );
        }
    }
    row
}

/// 分隔条用的细点（与画布占位卡的状态点同一形状）。
pub(crate) fn dot(pal: &theme::Palette) -> gpui::Div {
    div()
        .w(px(6.0))
        .h(px(6.0))
        .flex_shrink_0()
        .rounded_full()
        .bg(pal.accent)
}
