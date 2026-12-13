//! 教学回复的块投影：详情面（可交互 / 可选段）与实时面（只读）。
//!
//! 持久化的仍是助手原始文本；这里只在渲染时解析。Markdown 块各自持有
//! [`TextViewState`]，选区与引用在块内工作，跨块选区不支持。

use std::ops::Range;
use std::time::Duration;

use ariadne_pipeline::chat::blocks::{self, Block, ParsedReply, SourceSpan};
use ariadne_pipeline::db::NoteRow;
use gpui::prelude::*;
use gpui::{div, px, Anchor, AnyElement, App, Context, Entity};
use gpui_kit::component::hover_card::HoverCard;
use gpui_kit::component::text::{RangeHighlight, TextView, TextViewState};
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _};

use super::quiz::{QuizHistory, QuizHistoryMap, QuizScope};
use super::{callout, chart, quiz, quiz_static};
use crate::features::conversation::{references, snippet};
use crate::theme;

/// 详情面的一条回复：块列表 + 每个 Markdown 块自己的视图状态。
pub struct TeachingReply {
    source: String,
    parsed: ParsedReply,
    blocks: Vec<BlockView>,
    /// 这一轮的用户笔记（选段 + 自己的话）。
    notes: Vec<NoteRow>,
    /// 作答落库需要的轮上下文（缺省 = 不落库）。
    quiz_scope: Option<QuizScope>,
    /// 已落库的选择题历史（块序号 + 题目指纹）。
    quiz_history: QuizHistoryMap,
}

struct BlockView {
    kind: &'static str,
    span: SourceSpan,
    markdown: Option<Entity<TextViewState>>,
    quiz: Option<Entity<quiz::QuizCard>>,
}

/// 当前选区命中的 Markdown 块。
pub struct SelectionHit {
    pub text: String,
    /// 全文行区间（1 起，闭区间）。
    pub span: Option<(usize, usize)>,
}

impl TeachingReply {
    pub fn new(source: &str, quiz_scope: Option<QuizScope>, cx: &mut Context<Self>) -> Self {
        let mut reply = Self {
            source: String::new(),
            parsed: ParsedReply::default(),
            blocks: Vec::new(),
            notes: Vec::new(),
            quiz_scope,
            quiz_history: QuizHistoryMap::new(),
        };
        reply.rebuild(source.to_string(), blocks::parse_final(source), cx);
        reply
    }

    /// 换上这一轮的笔记：正文里高亮选段，块上方出现「✎ 笔记」入口。
    pub fn set_notes(&mut self, notes: Vec<NoteRow>, cx: &mut Context<Self>) {
        self.notes = notes;
        self.apply_note_highlights(cx);
        cx.notify();
    }

    /// 换上这一轮的作答历史：恢复选中与判定。
    pub fn set_quiz_history(&mut self, history: QuizHistoryMap, cx: &mut Context<Self>) {
        self.quiz_history = history;
        self.apply_quiz_history(cx);
        cx.notify();
    }

    /// 文本变了才重解析；块数量 / 类型不变时只更新子 entity，保留选区。
    pub fn set_source(&mut self, source: &str, cx: &mut Context<Self>) {
        if source == self.source {
            return;
        }
        let parsed = blocks::parse_final(source);
        let same_shape = self.blocks.len() == parsed.blocks.len()
            && self
                .blocks
                .iter()
                .zip(&parsed.blocks)
                .all(|(view, block)| view.kind == block.kind());
        if same_shape {
            for (view, block) in self.blocks.iter().zip(&parsed.blocks) {
                match (&view.markdown, &view.quiz, block) {
                    (Some(state), _, Block::Markdown { text, .. }) => {
                        state.update(cx, |state, cx| state.set_text(text, cx));
                    }
                    (_, Some(card), Block::Quiz { spec, .. }) => {
                        card.update(cx, |card, cx| {
                            card.sync(spec, cx);
                            let key = card.key();
                            let history = self.quiz_history.get(&key).cloned();
                            card.set_history(history, cx);
                        });
                    }
                    _ => {}
                }
            }
            self.parsed = parsed;
            self.source = source.to_string();
            self.apply_note_highlights(cx);
            cx.notify();
            return;
        }
        self.rebuild(source.to_string(), parsed, cx);
    }

    /// 找有选区的 Markdown 块（跨块不支持，取第一块）。
    pub fn selection(&self, cx: &App) -> Option<SelectionHit> {
        for (index, view) in self.blocks.iter().enumerate() {
            let Some(state) = &view.markdown else {
                continue;
            };
            let state = state.read(cx);
            let text = state.selected_text();
            let text = text.trim();
            if text.is_empty() {
                continue;
            }
            let Some(Block::Markdown {
                text: block_source, ..
            }) = self.parsed.blocks.get(index)
            else {
                continue;
            };
            let span = state
                .selected_source_range()
                .and_then(|range| absolute_selection_span(block_source, view.span.line, range));
            return Some(SelectionHit {
                text: text.to_string(),
                span,
            });
        }
        None
    }

    pub fn clear_selection(&self, cx: &mut Context<Self>) {
        for view in &self.blocks {
            if let Some(state) = &view.markdown {
                state.update(cx, |state, cx| state.clear_selection(cx));
            }
        }
    }

    fn rebuild(&mut self, source: String, parsed: ParsedReply, cx: &mut Context<Self>) {
        // 重建块列表前，把当前卡上的本地作答并回历史，避免文本变形后丢掉刚答的题。
        let snapshots: Vec<((usize, String), Option<QuizHistory>)> = self
            .blocks
            .iter()
            .filter_map(|view| view.quiz.as_ref())
            .map(|card| {
                let card = card.read(cx);
                (card.key(), card.snapshot_history())
            })
            .collect();
        for (key, history) in snapshots {
            if let Some(history) = history {
                self.quiz_history.insert(key, history);
            }
        }
        let quiz_scope = self.quiz_scope.clone();
        let views = parsed
            .blocks
            .iter()
            .enumerate()
            .map(|(index, block)| {
                let markdown = match block {
                    Block::Markdown { text, .. } => {
                        let text = text.clone();
                        Some(cx.new(|cx| {
                            let mut state = TextViewState::markdown(&text, cx);
                            state.set_selectable(true, cx);
                            state
                        }))
                    }
                    _ => None,
                };
                let quiz = match block {
                    Block::Quiz { spec, .. } => Some(cx.new(|_| {
                        quiz::QuizCard::new(
                            format!("quiz-{index}"),
                            spec.clone(),
                            index,
                            quiz_scope.clone(),
                        )
                    })),
                    _ => None,
                };
                BlockView {
                    kind: block.kind(),
                    span: block.span().clone(),
                    markdown,
                    quiz,
                }
            })
            .collect();
        self.source = source;
        self.parsed = parsed;
        self.blocks = views;
        self.apply_note_highlights(cx);
        self.apply_quiz_history(cx);
        cx.notify();
    }

    /// 把笔记的原文高亮到对应的 Markdown 块里。
    fn apply_note_highlights(&self, cx: &mut Context<Self>) {
        let pal = theme::palette(cx.theme().is_dark());
        let color = pal.warning.opacity(0.22);
        for (index, view) in self.blocks.iter().enumerate() {
            let Some(state) = &view.markdown else {
                continue;
            };
            let Some(Block::Markdown { text, .. }) = self.parsed.blocks.get(index) else {
                continue;
            };
            let rendered = state.read(cx).rendered_text();
            let highlights: Vec<RangeHighlight> = self
                .notes
                .iter()
                .filter_map(|note| {
                    if note.quote.trim().is_empty() {
                        return None;
                    }
                    let start = text.find(&note.quote)?;
                    let source = start..start + note.quote.len();
                    let range = rendered.range_for_source(source)?;
                    Some(RangeHighlight::new(range, color))
                })
                .collect();
            state.update(cx, |state, cx| {
                if highlights.is_empty() {
                    state.clear_range_highlights(cx);
                } else {
                    let _ = state.set_range_highlights(highlights, cx);
                }
            });
        }
    }

    /// 把落库的作答历史套到每张 quiz 卡上。
    fn apply_quiz_history(&self, cx: &mut Context<Self>) {
        for view in &self.blocks {
            let Some(card) = &view.quiz else {
                continue;
            };
            let key = card.read(cx).key();
            let history = self.quiz_history.get(&key).cloned();
            card.update(cx, |card, cx| card.set_history(history, cx));
        }
    }
}

impl Render for TeachingReply {
    fn render(&mut self, _: &mut gpui::Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = theme::palette(cx.theme().is_dark());
        let mut column = v_flex().w_full().gap_2();
        let mut used = vec![false; self.notes.len()];
        for (index, (block, view)) in self.parsed.blocks.iter().zip(&self.blocks).enumerate() {
            let element = match block {
                Block::Markdown { text, .. } => match &view.markdown {
                    Some(state) => {
                        let mut attached = Vec::new();
                        for (note_index, note) in self.notes.iter().enumerate() {
                            if !used[note_index] && text.contains(note.quote.as_str()) {
                                used[note_index] = true;
                                attached.push(note.clone());
                            }
                        }
                        let markdown = detail_markdown(state, &pal);
                        if attached.is_empty() {
                            markdown
                        } else {
                            note_markdown(format!("note-{index}"), markdown, attached, &pal)
                        }
                    }
                    None => gpui::Empty.into_any_element(),
                },
                Block::Callout { tone, text, .. } => {
                    callout::render(format!("detail-callout-{index}"), *tone, text, &pal)
                }
                Block::Quiz { .. } => match &view.quiz {
                    Some(card) => card.clone().into_any_element(),
                    None => gpui::Empty.into_any_element(),
                },
                Block::Chart { spec, .. } => chart::render(spec, &pal),
                Block::Invalid { raw, .. } | Block::Partial { raw, .. } => {
                    raw_markdown(format!("detail-raw-{index}"), raw, &pal)
                }
            };
            column = column.child(element);
        }
        let leftovers: Vec<NoteRow> = self
            .notes
            .iter()
            .enumerate()
            .filter(|(index, _)| !used[*index])
            .map(|(_, note)| note.clone())
            .collect();
        if !leftovers.is_empty() {
            column = column.child(v_flex().w_full().gap_1().child(note_chip(
                "note-chip-unmatched".to_string(),
                leftovers,
                &pal,
            )));
        }
        column
    }
}

/// Markdown 块 + 块上方的笔记入口（悬停显示笔记内容）。
fn note_markdown(
    id: String,
    markdown: AnyElement,
    notes: Vec<NoteRow>,
    pal: &theme::Palette,
) -> AnyElement {
    v_flex()
        .w_full()
        .gap_1()
        .child(h_flex().justify_end().child(note_chip(id, notes, pal)))
        .child(markdown)
        .into_any_element()
}

/// 「✎ N 条笔记」入口：鼠标悬停展开这一块的笔记。
fn note_chip(id: String, notes: Vec<NoteRow>, pal: &theme::Palette) -> AnyElement {
    let pal = *pal;
    let count = notes.len();
    HoverCard::new(id)
        .anchor(Anchor::TopRight)
        .open_delay(Duration::from_millis(120))
        .trigger(
            div()
                .px_2()
                .py_0p5()
                .rounded(px(theme::RADIUS_SM))
                .bg(pal.warning.opacity(0.14))
                .text_size(theme::fs(theme::FS_XS))
                .text_color(pal.warning)
                .child(format!("✎ {count} 条笔记")),
        )
        .content(move |_, _, _| note_popover(notes.clone(), pal))
        .into_any_element()
}

/// 悬停卡里的笔记列表。
fn note_popover(notes: Vec<NoteRow>, pal: theme::Palette) -> AnyElement {
    let id = format!(
        "note-popover-{}",
        notes
            .first()
            .map(|note| note.id.as_str())
            .unwrap_or("empty")
    );
    div()
        .id(id)
        .flex()
        .flex_col()
        .w(px(320.0))
        .max_h(px(360.0))
        .overflow_y_scroll()
        .p_2()
        .gap_2()
        .children(notes.into_iter().map(|note| {
            v_flex()
                .gap_1()
                .child(
                    div()
                        .text_size(theme::fs(theme::FS_XS))
                        .text_color(pal.fg_faint)
                        .child(format!("“{}”", snippet(&note.quote, 80))),
                )
                .child(
                    div()
                        .text_size(theme::fs(theme::FS_SM))
                        .text_color(pal.fg)
                        .line_height(gpui::relative(theme::LH_BASE))
                        .child(if note.body.is_empty() {
                            "（只有摘录）".to_string()
                        } else {
                            note.body
                        }),
                )
        }))
        .into_any_element()
}

/// 实时面：解析当前已到达的文本，只读渲染（quiz 不判分，未闭合块显示进行中）。
pub fn render_live(source: &str, pal: &theme::Palette) -> AnyElement {
    let parsed = blocks::parse(source);
    let mut column = v_flex().w_full().gap_2();
    for (index, block) in parsed.blocks.iter().enumerate() {
        let element = match block {
            Block::Markdown { text, .. } => static_markdown(format!("live-md-{index}"), text, pal),
            Block::Callout { tone, text, .. } => {
                callout::render(format!("live-callout-{index}"), *tone, text, pal)
            }
            Block::Quiz { spec, .. } => {
                quiz_static::render_static(&format!("live-quiz-{index}"), spec, pal)
            }
            Block::Chart { spec, .. } => chart::render(spec, pal),
            Block::Invalid { raw, .. } => static_markdown(format!("live-raw-{index}"), raw, pal),
            Block::Partial { kind, .. } => partial_line(kind, pal),
        };
        column = column.child(element);
    }
    column.into_any_element()
}

/// 块内选区 → 全文行号：块内行号 + 块起始行 - 1。
pub fn absolute_selection_span(
    block_source: &str,
    block_line: usize,
    range: Range<usize>,
) -> Option<(usize, usize)> {
    let (start, end) = references::line_span(block_source, range)?;
    let base = block_line.saturating_sub(1);
    Some((start + base, end + base))
}

fn detail_markdown(state: &Entity<TextViewState>, pal: &theme::Palette) -> AnyElement {
    div()
        .w_full()
        .text_size(theme::fs(theme::FS_BASE))
        .text_color(pal.fg)
        .line_height(gpui::relative(theme::LH_LOOSE))
        .child(TextView::new(state).selectable(true))
        .into_any_element()
}

fn static_markdown(id: String, text: &str, pal: &theme::Palette) -> AnyElement {
    div()
        .w_full()
        .text_size(theme::fs(theme::FS_BASE))
        .text_color(pal.fg)
        .line_height(gpui::relative(theme::LH_BASE))
        .child(TextView::markdown(id, text.to_string()))
        .into_any_element()
}

fn raw_markdown(id: String, raw: &str, pal: &theme::Palette) -> AnyElement {
    static_markdown(id, raw, pal)
}

/// 未闭合块：只报「正在生成什么」，不画半截内容。
fn partial_line(kind: &str, pal: &theme::Palette) -> AnyElement {
    let label = match kind.to_ascii_lowercase().as_str() {
        "callout" => "提示框",
        "quiz" => "练习",
        "chart" => "图表",
        _ => "内容",
    };
    div()
        .w_full()
        .px_2()
        .py_1()
        .rounded(px(theme::RADIUS_SM))
        .bg(pal.bg_soft)
        .text_size(theme::fs(theme::FS_XS))
        .text_color(pal.info)
        .child(format!("正在生成{label}…"))
        .into_any_element()
}
