//! 轮详情的笔记与选择题作答：落库、恢复、底部编辑区。
//!
//! 子模块可访问 `TurnDetail` 的私有字段（同文件语义），`detail.rs` 只留阅读面与生命周期。

use ariadne_pipeline::db::QuizAttemptRow;
use gpui::prelude::*;
use gpui::{div, px, AnyElement, AppContext, Context, Window};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _};

use super::TurnDetail;
use crate::features::conversation::blocks::{QuizHistory, QuizHistoryMap, QuizScope};
use crate::features::conversation::snippet;
use crate::{store, theme};

impl TurnDetail {
    /// 当前轮的作答上下文（没有课程 / 轮号就不落库）。
    pub fn quiz_scope(&self) -> Option<QuizScope> {
        let domain_id = self.domain_id.clone()?;
        let turn = self.node.as_ref().and_then(|node| node.turn)?;
        Some(QuizScope { domain_id, turn })
    }

    /// 读这一轮的笔记与作答历史。
    pub fn load_extras(&mut self, cx: &mut Context<Self>) {
        let Some(domain_id) = self.domain_id.clone() else {
            self.notes.clear();
            self.quiz_history.clear();
            self.sync_extras(cx);
            return;
        };
        let Some(turn) = self.node.as_ref().and_then(|node| node.turn) else {
            self.notes.clear();
            self.quiz_history.clear();
            self.sync_extras(cx);
            return;
        };
        let expected_domain = domain_id.clone();
        let db_path = store::state_db_path();
        let task = cx
            .background_executor()
            .spawn(async move { store::turn_extras(&db_path, &domain_id, turn) });
        cx.spawn(async move |this, cx| {
            let data = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.domain_id.as_deref() != Some(expected_domain.as_str())
                    || this.node.as_ref().and_then(|node| node.turn) != Some(turn)
                {
                    return;
                }
                match data {
                    Ok(extras) => {
                        this.notes = extras.notes;
                        this.quiz_history = quiz_history_map(extras.quiz);
                    }
                    Err(error) => {
                        eprintln!("[detail] 读笔记 / 作答失败: {error}");
                    }
                }
                this.sync_extras(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// 把笔记与作答历史推给块投影。
    pub fn sync_extras(&mut self, cx: &mut Context<Self>) {
        let notes = self.notes.clone();
        let quiz = self.quiz_history.clone();
        if let Some(reply) = &self.reply {
            reply.update(cx, |reply, cx| {
                reply.set_notes(notes, cx);
                reply.set_quiz_history(quiz, cx);
            });
        }
    }

    /// 选中正文后点「做笔记」：在底部开一个编辑区。
    pub fn start_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.selection.is_none() {
            return;
        }
        self.note_error = None;
        let draft = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("写点自己的理解…（可空）")
                .auto_grow(2, 6)
        });
        draft.update(cx, |draft, cx| draft.focus(window, cx));
        self.note_draft = Some(draft);
        cx.notify();
    }

    /// 保存笔记：选段 + 自己的话落库；正文里高亮这段，块上方出现笔记入口。
    pub fn save_note(&mut self, cx: &mut Context<Self>) {
        let Some(selection) = self.selection.clone() else {
            return;
        };
        let Some(domain_id) = self.domain_id.clone() else {
            self.note_error = Some("没有当前课程，不能保存笔记".to_string());
            cx.notify();
            return;
        };
        let Some(node) = self.node.as_ref() else {
            return;
        };
        let Some(turn) = node.turn else {
            self.note_error = Some("这一轮没有轮号，不能保存笔记".to_string());
            cx.notify();
            return;
        };
        let branch = node.branch.clone();
        let body = self
            .note_draft
            .as_ref()
            .map(|draft| draft.read(cx).value().trim().to_string())
            .unwrap_or_default();
        let (line_start, line_end) = selection
            .span
            .map(|(start, end)| (Some(start), Some(end)))
            .unwrap_or((None, None));
        match store::add_note(
            &store::state_db_path(),
            &domain_id,
            Some(turn),
            Some(branch.as_str()),
            &selection.text,
            &body,
            line_start,
            line_end,
        ) {
            Ok(note) => {
                self.notes.push(note);
                self.note_draft = None;
                self.note_error = None;
                self.selection = None;
                if let Some(reply) = &self.reply {
                    reply.update(cx, |reply, cx| reply.clear_selection(cx));
                }
                self.sync_extras(cx);
                cx.notify();
            }
            Err(error) => {
                self.note_error = Some(error);
                cx.notify();
            }
        }
    }

    pub fn cancel_note(&mut self, cx: &mut Context<Self>) {
        self.note_draft = None;
        self.note_error = None;
        cx.notify();
    }

    /// 底部的笔记编辑区：选中原文 + 输入框 + 保存 / 取消。
    pub fn note_composer(&self, cx: &mut Context<Self>) -> AnyElement {
        let pal = theme::palette(cx.theme().is_dark());
        let selection = self.selection.clone();
        let draft = self.note_draft.clone();
        let error = self.note_error.clone();
        let mut composer = v_flex().p_3().pt_0().gap_2();
        if let Some(selection) = selection {
            composer = composer.child(
                div()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.fg_faint)
                    .child(format!("“{}”", snippet(&selection.text, 80))),
            );
        }
        if let Some(draft) = draft {
            composer = composer.child(Textarea::new(&draft).min_h(px(60.0)));
        }
        if let Some(error) = error {
            composer = composer.child(
                div()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.error)
                    .child(error),
            );
        }
        composer
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("save-note")
                            .label("保存笔记")
                            .on_click(cx.listener(|this, _, _, cx| this.save_note(cx))),
                    )
                    .child(
                        Button::new("cancel-note")
                            .label("取消")
                            .on_click(cx.listener(|this, _, _, cx| this.cancel_note(cx))),
                    ),
            )
            .into_any_element()
    }
}

/// 把作答历史行折成「同题最新一次 + 次数」。
fn quiz_history_map(rows: Vec<QuizAttemptRow>) -> QuizHistoryMap {
    let mut map = QuizHistoryMap::new();
    for row in rows {
        let entry = map
            .entry((row.block_index, row.question_hash))
            .or_insert(QuizHistory {
                selected: Vec::new(),
                attempts: 0,
            });
        entry.selected = row.selected;
        entry.attempts += 1;
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(block: usize, hash: &str, selected: Vec<usize>) -> QuizAttemptRow {
        QuizAttemptRow {
            block_index: block,
            question_hash: hash.into(),
            selected,
            correct: false,
            created_at: String::new(),
        }
    }

    #[test]
    fn history_map_keeps_latest_answer_and_attempt_count() {
        let map = quiz_history_map(vec![
            row(0, "h", vec![1]),
            row(0, "h", vec![2]),
            row(1, "x", vec![1]),
        ]);
        let first = map.get(&(0, "h".to_string())).unwrap();
        assert_eq!(first.selected, vec![2], "最新一次作答生效");
        assert_eq!(first.attempts, 2);
        assert_eq!(map.get(&(1, "x".to_string())).unwrap().attempts, 1);
    }
}
