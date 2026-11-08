//! 线② 画布：结构（谁挂在谁下面）与内容（那轮谈了什么）是同一视图的两面。
//! 一张卡 = 一轮（轮号 + 用户一句 + 回复摘要），支线 chip 钉在分叉行；
//! 布局坐标来自纯函数 `layout`（与 web 版同口径），连线随后补。

use std::collections::HashMap;

use ariadne_pipeline::chat::tree::{NodeKind, SessionNode};
use gpui::prelude::*;
use gpui::{div, px, Context, Render, Window};
use gpui_kit::component::v_flex;

use crate::features::conversation::layout::{self, Layout};
use crate::{store, theme};

const CARD_W: f32 = 240.0;
const CARD_H: f32 = 96.0;
const PAD: f32 = 24.0;

pub(crate) struct ConversationView {
    domain_title: Option<String>,
    tree: Option<SessionNode>,
    layout: Layout,
    error: Option<String>,
    loading: bool,
}

impl ConversationView {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        // 读盘在后台：会话 JSONL 可能不小，主线程只拿结果。
        cx.spawn(async move |this, cx| {
            let loaded = cx
                .background_executor()
                .spawn(async { store::load_conversation() });
            let loaded = loaded.await;
            let _ = this.update(cx, |this, cx| {
                this.apply(loaded);
                cx.notify();
            });
        })
        .detach();

        Self {
            domain_title: None,
            tree: None,
            layout: Layout::default(),
            error: None,
            loading: true,
        }
    }

    fn apply(&mut self, loaded: store::ConversationLoad) {
        self.loading = false;
        self.domain_title = loaded.domain.map(|d| d.title.clone());
        match loaded.tree {
            Ok(tree) => {
                self.layout = layout::conversation_layout(&tree);
                self.tree = Some(tree);
                self.error = None;
            }
            Err(e) => {
                self.tree = None;
                self.layout = Layout::default();
                self.error = Some(e);
            }
        }
    }
}

/// 限长摘要：超出的截成「…」结尾，避免画布排版吃长文本。
fn snippet(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    format!("{}…", s.chars().take(max).collect::<String>())
}

/// 轮 id → 节点：布局给坐标，这里给内容。
fn collect_turns<'a>(node: &'a SessionNode, map: &mut HashMap<String, &'a SessionNode>) {
    if node.kind == NodeKind::Turn {
        map.insert(node.id.clone(), node);
    }
    for child in &node.children {
        collect_turns(child, map);
    }
}

impl Render for ConversationView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let pal = theme::dark_warm();

        if let Some(err) = self.error.clone() {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(pal.error)
                .text_size(theme::fs(theme::FS_MD))
                .child(err)
                .into_any_element();
        }
        if self.loading {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .text_color(pal.fg_dim)
                .text_size(theme::fs(theme::FS_MD))
                .child("读取会话中…")
                .into_any_element();
        }

        let header = v_flex()
            .px_3()
            .py_2()
            .gap_0p5()
            .child(
                div()
                    .text_size(theme::fs(theme::FS_LG))
                    .child(self.domain_title.clone().unwrap_or_default()),
            )
            .child(
                div()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.fg_dim)
                    .child(format!(
                        "{} 轮 · {} 条支线",
                        self.layout.turns.len(),
                        self.layout.branches.len()
                    )),
            );

        let Some(tree) = self.tree.as_ref() else {
            return header.into_any_element();
        };
        if self.layout.turns.is_empty() {
            return v_flex()
                .size_full()
                .child(header)
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(pal.fg_dim)
                        .text_size(theme::fs(theme::FS_MD))
                        .child("还没有轮：主线不开放输入，先在某轮点「分支」开一条支线提问"),
                )
                .into_any_element();
        }

        // 包围盒：列可为负，按最小列补偿；行从 1 起。
        let mut min_col = i32::MAX;
        let mut max_col = i32::MIN;
        let mut max_row = 0u32;
        for p in &self.layout.turns {
            min_col = min_col.min(p.col);
            max_col = max_col.max(p.col);
            max_row = max_row.max(p.row);
        }
        let col_step = CARD_W + layout::COL_GAP;
        let row_step = CARD_H + layout::ROW_GAP;
        let content_w = (max_col - min_col) as f32 * col_step + CARD_W + PAD * 2.0;
        let content_h = max_row as f32 * row_step + CARD_H + PAD * 2.0;

        let mut turns_by_id = HashMap::new();
        collect_turns(tree, &mut turns_by_id);

        let chips = self.layout.branches.iter().map(|b| {
            let x = (b.col - min_col) as f32 * col_step + PAD;
            let y = b.row as f32 * row_step + PAD;
            div()
                .absolute()
                .left(px(x))
                .top(px(y))
                .w(px(CARD_W))
                .rounded(px(theme::RADIUS_SM))
                .bg(pal.bg_raised)
                .border_1()
                .border_color(pal.line)
                .px_2()
                .py_0p5()
                .text_size(theme::fs(theme::FS_XS))
                .text_color(pal.fg_dim)
                .when_some(b.closed.clone(), |d, s| d.child(snippet(&s, 24)))
                .when(b.closed.is_none(), |d| d.child(b.label.clone()))
        });

        let cards = self.layout.turns.iter().map(|p| {
            let node = turns_by_id.get(&p.id);
            let x = (p.col - min_col) as f32 * col_step + PAD;
            let y = p.row as f32 * row_step + PAD;
            div()
                .absolute()
                .left(px(x))
                .top(px(y))
                .w(px(CARD_W))
                .h(px(CARD_H))
                .rounded(px(theme::RADIUS_MD))
                .bg(pal.bg_soft)
                .p_2()
                .flex()
                .flex_col()
                .gap_1()
                .overflow_hidden()
                .child(
                    div()
                        .text_size(theme::fs(theme::FS_XS))
                        .text_color(pal.fg_dim)
                        .child(match node.and_then(|n| n.turn) {
                            Some(t) => format!("#{t}"),
                            None => "#".to_string(),
                        }),
                )
                .child(
                    div()
                        .text_size(theme::fs(theme::FS_SM))
                        .text_color(pal.fg)
                        .truncate()
                        .child(
                            node.and_then(|n| n.user.clone())
                                .map(|u| snippet(&u, 36))
                                .unwrap_or_else(|| "（无用户输入）".into()),
                        ),
                )
                .child(
                    div()
                        .text_size(theme::fs(theme::FS_SM))
                        .text_color(pal.fg_dim)
                        .truncate()
                        .child(
                            node.and_then(|n| n.reply.clone())
                                .map(|r| snippet(&r, 72))
                                .unwrap_or_else(|| "（无回复）".into()),
                        ),
                )
        });

        div()
            .id("conversation-canvas")
            .flex_1()
            .min_h_0()
            .overflow_x_scroll()
            .overflow_y_scroll()
            .child(
                div()
                    .relative()
                    .w(px(content_w))
                    .h(px(content_h))
                    .children(chips)
                    .children(cards),
            )
            .into_any_element()
    }
}
