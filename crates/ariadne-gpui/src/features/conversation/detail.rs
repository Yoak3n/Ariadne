//! 轮详情：会话视图**常驻右栏**里的主阅读面——用户那句全文 + 回复全文（Markdown 渲染）
//! + 过程步明细（思考与工具往返）。点卡由会话视图直接喂节点；它不是可关闭的抽屉。
//!
//! 右栏属于会话视图本身（与 web 版 ThreadPane 同位），不跟「资料」覆盖抽屉共用开关。

use ariadne_pipeline::chat::tree::SessionNode;
use ariadne_pipeline::db::NoteRow;
use gpui::prelude::*;
use gpui::{div, Context, Entity, MouseButton, MouseUpEvent, Point, Render, ScrollHandle};
use gpui_kit::component::input::TextareaState;
use gpui_kit::component::text::TextView;
use gpui_kit::component::{v_flex, ActiveTheme as _};

use crate::features::conversation::blocks::{QuizHistoryMap, TeachingReply};
use crate::features::conversation::card_meta::duration_text;
use crate::features::conversation::detail_process;
use crate::features::conversation::detail_selection::{bar, ReferenceSelected, SelectionDraft};
use crate::features::conversation::detail_style::section;
use crate::theme;

mod notes;

pub struct TurnDetail {
    node: Option<SessionNode>,
    /// 回复的块投影：Markdown 块各自持有可选中视图状态。
    reply: Option<Entity<TeachingReply>>,
    /// 上一份回复文本（状态只在文本变了时更新，避免刷新把选区清掉）。
    reply_text: Option<String>,
    /// 当前选区（点「引用这段」后变成引用块）。
    selection: Option<SelectionDraft>,
    /// 当前课程（笔记 / 作答按课程 + 轮落库）。
    domain_id: Option<String>,
    /// 这一轮的用户笔记。
    notes: Vec<NoteRow>,
    /// 这一轮的选择题作答历史。
    quiz_history: QuizHistoryMap,
    /// 「做笔记」输入框（开着 = 底部显示编辑区）。
    note_draft: Option<Entity<TextareaState>>,
    note_error: Option<String>,
    /// 过程明细默认折叠：轮末要读正文，思考与工具往返只留一行入口，
    /// 点开才铺明细（与 web 版「过程」折叠行同一口径）。
    process_open: bool,
    /// 换一张卡要回到顶部（常驻右栏不会重建成新实体，滚动位置得自己归零）。
    scroll: ScrollHandle,
}

impl gpui::EventEmitter<ReferenceSelected> for TurnDetail {}

impl TurnDetail {
    pub fn new() -> Self {
        Self {
            node: None,
            reply: None,
            reply_text: None,
            selection: None,
            domain_id: None,
            notes: Vec::new(),
            quiz_history: QuizHistoryMap::new(),
            note_draft: None,
            note_error: None,
            process_open: false,
            scroll: ScrollHandle::new(),
        }
    }

    /// 壳切课：换领域；笔记 / 作答按课程 + 轮落库。
    pub fn set_domain(&mut self, domain_id: Option<String>, cx: &mut Context<Self>) {
        self.domain_id = domain_id;
        self.notes.clear();
        self.quiz_history.clear();
        self.note_draft = None;
        self.note_error = None;
        if self.node.is_some() {
            self.load_extras(cx);
            self.sync_extras(cx);
        }
        cx.notify();
    }

    /// 换一张卡：更新内容、收起过程明细、回到顶部。
    pub fn load(&mut self, node: SessionNode, cx: &mut Context<Self>) {
        self.node = Some(node);
        self.reply = None;
        self.reply_text = None;
        self.selection = None;
        self.notes.clear();
        self.quiz_history.clear();
        self.note_draft = None;
        self.note_error = None;
        self.sync_reply(cx);
        self.load_extras(cx);
        // 每张卡重新从折叠态开始，不继承上一轮的展开状态。
        self.process_open = false;
        self.scroll.set_offset(Point::default());
        cx.notify();
    }

    /// 树重载后的静默刷新：同一张卡的内容变了才更新（生成中补全 / 失败改完成），
    /// 不打断用户的折叠状态与滚动位置。
    pub fn refresh(&mut self, node: SessionNode, cx: &mut Context<Self>) {
        if self.node.as_ref() != Some(&node) {
            self.node = Some(node);
            self.selection = None;
            self.notes.clear();
            self.quiz_history.clear();
            self.note_draft = None;
            self.note_error = None;
            self.sync_reply(cx);
            self.load_extras(cx);
            cx.notify();
        }
    }

    /// 清空（切课 / 选中的卡没了）。
    pub fn clear(&mut self, cx: &mut Context<Self>) {
        if self.node.take().is_some() {
            self.reply = None;
            self.reply_text = None;
            self.selection = None;
            self.notes.clear();
            self.quiz_history.clear();
            self.note_draft = None;
            self.note_error = None;
            self.process_open = false;
            self.scroll.set_offset(Point::default());
            cx.notify();
        }
    }

    /// 回复文本变了才更新块投影；新建时给每个 Markdown 块开可选中。
    fn sync_reply(&mut self, cx: &mut Context<Self>) {
        let reply = self.node.as_ref().and_then(|node| node.reply.clone());
        if reply == self.reply_text {
            return;
        }
        self.reply_text = reply.clone();
        let quiz_scope = self.quiz_scope();
        match (reply, self.reply.as_ref()) {
            (Some(text), Some(state)) => state.update(cx, |state, cx| state.set_source(&text, cx)),
            (Some(text), None) => {
                self.reply = Some(cx.new(|cx| TeachingReply::new(&text, quiz_scope, cx)));
            }
            (None, _) => self.reply = None,
        }
        self.sync_extras(cx);
    }

    /// 鼠标松开时读当前选区：有文字就记下原文与全文行号（只在 Markdown 块内）。
    fn capture_selection(&mut self, cx: &mut Context<Self>) {
        let hit = self
            .reply
            .as_ref()
            .and_then(|reply| reply.read(cx).selection(cx));
        let Some(hit) = hit else {
            if self.selection.take().is_some() {
                cx.notify();
            }
            return;
        };
        let next = SelectionDraft {
            text: hit.text,
            span: hit.span,
        };
        if self.selection.as_ref() != Some(&next) {
            self.selection = Some(next);
            cx.notify();
        }
    }

    /// 把当前选区变成引用块，交给会话视图放进输入区。
    pub fn refer_selection(&mut self, cx: &mut Context<Self>) {
        let Some(selection) = self.selection.take() else {
            return;
        };
        if let Some(reply) = &self.reply {
            reply.update(cx, |reply, cx| reply.clear_selection(cx));
        }
        let turn = self.node.as_ref().and_then(|node| node.turn);
        cx.emit(ReferenceSelected {
            block: selection.to_block(turn),
        });
        cx.notify();
    }

    pub fn toggle_process(&mut self, cx: &mut Context<Self>) {
        self.process_open = !self.process_open;
        cx.notify();
    }

    pub fn clear_selection(&mut self, cx: &mut Context<Self>) {
        self.selection = None;
        if let Some(reply) = &self.reply {
            reply.update(cx, |reply, cx| reply.clear_selection(cx));
        }
        cx.notify();
    }
}

impl Render for TurnDetail {
    fn render(&mut self, _: &mut gpui::Window, cx: &mut Context<Self>) -> impl gpui::IntoElement {
        let pal = theme::palette(cx.theme().is_dark());
        let Some(node) = self.node.as_ref() else {
            return div()
                .size_full()
                .p_3()
                .text_size(theme::fs(theme::FS_SM))
                .text_color(pal.fg_dim)
                .child("点一张卡看这一轮的全文与过程")
                .into_any_element();
        };

        let body = v_flex()
            .id("turn-detail-body")
            .flex_1()
            .min_h_0()
            .track_scroll(&self.scroll)
            .overflow_y_scroll()
            .p_3()
            .gap_1()
            .child(
                // 头部：轮号 · 耗时 · 结束原因
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_size(theme::fs(theme::FS_MD))
                            .text_color(pal.accent)
                            .child(format!(
                                "#{}",
                                node.turn.map(|t| t.to_string()).unwrap_or_default()
                            )),
                    )
                    .child(
                        div()
                            .text_size(theme::fs(theme::FS_XS))
                            .text_color(pal.fg_dim)
                            .child(node.duration_ms.map(duration_text).unwrap_or_default()),
                    )
                    .when_some(node.end.clone(), |d, end| {
                        d.child(
                            div()
                                .text_size(theme::fs(theme::FS_XS))
                                .text_color(pal.fg_faint)
                                .child(end),
                        )
                    }),
            )
            .when_some(node.user.clone(), |d, user| {
                d.child(section("用户", &pal)).child(
                    div()
                        .text_size(theme::fs(theme::FS_BASE))
                        .text_color(pal.fg)
                        .line_height(gpui::relative(theme::LH_LOOSE))
                        .child(user),
                )
            })
            .when_some(node.reply.clone(), |d, _| {
                let reply_view: gpui::AnyElement = match self.reply.as_ref() {
                    Some(reply) => div()
                        .on_mouse_up(
                            MouseButton::Left,
                            cx.listener(|this, _: &MouseUpEvent, _window, cx| {
                                this.capture_selection(cx)
                            }),
                        )
                        .child(reply.clone())
                        .into_any_element(),
                    None => div()
                        .child(TextView::markdown(
                            "turn-reply",
                            node.reply.clone().unwrap_or_default(),
                        ))
                        .into_any_element(),
                };
                d.child(section("回复", &pal)).child(
                    div()
                        .text_size(theme::fs(theme::FS_BASE))
                        .text_color(pal.fg)
                        .line_height(gpui::relative(theme::LH_LOOSE))
                        .child(reply_view),
                )
            })
            .when(!node.steps.is_empty(), |d| {
                d.child(detail_process::render(node, self.process_open, &pal, cx))
            })
            .into_any_element();
        let selection = self.selection.clone();
        let mut root = v_flex().size_full().child(body);
        if self.note_draft.is_some() {
            root = root.child(div().p_3().pt_0().child(self.note_composer(cx)));
        } else if let Some(selection) = selection {
            root = root.child(div().p_3().pt_0().child(bar(&selection, &pal, cx)));
        }
        root.into_any_element()
    }
}
