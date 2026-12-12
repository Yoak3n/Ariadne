//! 教学回复的块投影：详情面（可交互 / 可选段）与实时面（只读）。
//!
//! 持久化的仍是助手原始文本；这里只在渲染时解析。Markdown 块各自持有
//! [`TextViewState`]，选区与引用在块内工作，跨块选区不支持。

use std::ops::Range;

use ariadne_pipeline::chat::blocks::{self, Block, ParsedReply, SourceSpan};
use gpui::prelude::*;
use gpui::{div, px, AnyElement, App, Context, Entity};
use gpui_kit::component::text::{TextView, TextViewState};
use gpui_kit::component::{v_flex, ActiveTheme as _};

use super::{callout, chart, quiz, quiz_static};
use crate::features::conversation::references;
use crate::theme;

/// 详情面的一条回复：块列表 + 每个 Markdown 块自己的视图状态。
pub(crate) struct TeachingReply {
    source: String,
    parsed: ParsedReply,
    blocks: Vec<BlockView>,
}

struct BlockView {
    kind: &'static str,
    span: SourceSpan,
    markdown: Option<Entity<TextViewState>>,
    quiz: Option<Entity<quiz::QuizCard>>,
}

/// 当前选区命中的 Markdown 块。
pub(crate) struct SelectionHit {
    pub text: String,
    /// 全文行区间（1 起，闭区间）。
    pub span: Option<(usize, usize)>,
}

impl TeachingReply {
    pub(crate) fn new(source: &str, cx: &mut Context<Self>) -> Self {
        let mut reply = Self {
            source: String::new(),
            parsed: ParsedReply::default(),
            blocks: Vec::new(),
        };
        reply.rebuild(source.to_string(), blocks::parse_final(source), cx);
        reply
    }

    /// 文本变了才重解析；块数量 / 类型不变时只更新子 entity，保留选区。
    pub(crate) fn set_source(&mut self, source: &str, cx: &mut Context<Self>) {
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
                        card.update(cx, |card, cx| card.sync(spec, cx));
                    }
                    _ => {}
                }
            }
            self.parsed = parsed;
            self.source = source.to_string();
            cx.notify();
            return;
        }
        self.rebuild(source.to_string(), parsed, cx);
    }

    /// 找有选区的 Markdown 块（跨块不支持，取第一块）。
    pub(crate) fn selection(&self, cx: &App) -> Option<SelectionHit> {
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

    pub(crate) fn clear_selection(&self, cx: &mut Context<Self>) {
        for view in &self.blocks {
            if let Some(state) = &view.markdown {
                state.update(cx, |state, cx| state.clear_selection(cx));
            }
        }
    }

    fn rebuild(&mut self, source: String, parsed: ParsedReply, cx: &mut Context<Self>) {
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
                    Block::Quiz { spec, .. } => {
                        Some(cx.new(|_| quiz::QuizCard::new(format!("quiz-{index}"), spec.clone())))
                    }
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
        cx.notify();
    }
}

impl Render for TeachingReply {
    fn render(&mut self, _: &mut gpui::Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = theme::palette(cx.theme().is_dark());
        let mut column = v_flex().w_full().gap_2();
        for (index, (block, view)) in self.parsed.blocks.iter().zip(&self.blocks).enumerate() {
            let element = match block {
                Block::Markdown { .. } => match &view.markdown {
                    Some(state) => detail_markdown(state, &pal),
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
        column
    }
}

/// 实时面：解析当前已到达的文本，只读渲染（quiz 不判分，未闭合块显示进行中）。
pub(crate) fn render_live(source: &str, pal: &theme::Palette) -> AnyElement {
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
pub(crate) fn absolute_selection_span(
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
