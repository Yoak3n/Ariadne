//! 教学块解析：按行扫描 Markdown + `:::` 指令 + 普通代码围栏。
//!
//! 纯函数：输入 `&str`，输出 [`ParsedReply`]；不碰 IO、不落库。
//! 流式时每次增量重新 parse（文本量小，先不做过早缓存）。

use super::scan::{directive, split_lines, Fence, Header, Line};
use super::types::{Block, BlockWarning, ParsedReply, SourceSpan};
use super::validate::{self, ValidBlock, MAX_BLOCKS, MAX_PROTOCOL_BYTES};

/// 实时解析：末尾未闭合的块保留为 [`Block::Partial`]。
pub fn parse(source: &str) -> ParsedReply {
    Parser::new(source).run()
}

/// 轮末解析：未闭合块降级为 [`Block::Invalid`]，原文按 Markdown 展示。
pub fn parse_final(source: &str) -> ParsedReply {
    let mut parsed = parse(source);
    parsed.partial = false;
    let blocks = std::mem::take(&mut parsed.blocks);
    for block in blocks {
        let Block::Partial { kind, raw, span } = block else {
            parsed.blocks.push(block);
            continue;
        };
        parsed.warnings.push(BlockWarning {
            line: span.line,
            kind: kind.clone(),
            detail: "块未闭合，轮末按原文降级".into(),
        });
        parsed.blocks.push(Block::Invalid { kind, raw, span });
    }
    parsed
}

struct Parser<'a> {
    source: &'a str,
    lines: Vec<Line<'a>>,
    parsed: ParsedReply,
    /// 块指令出现次数（含坏块与未闭合块）。
    directives: usize,
    /// 已消耗的块协议字节。
    protocol_bytes: usize,
    /// 总量上限已触发：此后所有指令按 Markdown 降级。
    budget_spent: bool,
}

impl<'a> Parser<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            source,
            lines: split_lines(source),
            parsed: ParsedReply::default(),
            directives: 0,
            protocol_bytes: 0,
            budget_spent: false,
        }
    }

    fn run(mut self) -> ParsedReply {
        let mut markdown_start = 0usize;
        let mut fence: Option<Fence> = None;
        let mut index = 0usize;

        while index < self.lines.len() {
            let content = self.lines[index].content;
            if let Some(open) = fence {
                if open.is_close(content) {
                    fence = None;
                }
                index += 1;
                continue;
            }
            if let Some(open) = Fence::open(content) {
                fence = Some(open);
                index += 1;
                continue;
            }
            let Some(header) = directive(content) else {
                index += 1;
                continue;
            };
            let Header::Open { kind, attr } = header else {
                // 顶层游离的 `:::` 不是指令：留在 Markdown 正文里。
                index += 1;
                continue;
            };

            self.flush_markdown(markdown_start, index);
            let (end_index, closed) = self.find_close(index + 1);
            let block_end = if closed {
                self.lines[end_index].byte_end
            } else {
                self.source.len()
            };
            let span = SourceSpan {
                byte: self.lines[index].byte_start..block_end,
                line: index + 1,
            };
            let raw = &self.source[span.byte.clone()];
            let body = self.lines[index + 1..end_index]
                .iter()
                .map(|line| line.content)
                .collect::<Vec<_>>()
                .join("\n");
            self.emit(kind, attr, &body, raw, span, closed);

            index = if closed {
                end_index + 1
            } else {
                self.lines.len()
            };
            markdown_start = index;
        }

        self.flush_markdown(markdown_start, self.lines.len());
        self.parsed
    }

    /// 从 `start` 起找关闭行；跟踪块内代码围栏，围栏里的 `:::` 不算关闭。
    fn find_close(&self, mut index: usize) -> (usize, bool) {
        let mut fence: Option<Fence> = None;
        while index < self.lines.len() {
            let content = self.lines[index].content;
            if let Some(open) = fence {
                if open.is_close(content) {
                    fence = None;
                }
            } else if let Some(open) = Fence::open(content) {
                fence = Some(open);
            } else if matches!(directive(content), Some(Header::Close)) {
                return (index, true);
            }
            index += 1;
        }
        (self.lines.len(), false)
    }

    fn flush_markdown(&mut self, start: usize, end: usize) {
        if start >= end {
            return;
        }
        let byte_start = self.lines[start].byte_start;
        let byte_end = self.lines[end - 1].byte_end;
        let text = &self.source[byte_start..byte_end];
        if text.trim().is_empty() {
            return;
        }
        self.parsed.blocks.push(Block::Markdown {
            text: text.to_string(),
            span: SourceSpan {
                byte: byte_start..byte_end,
                line: start + 1,
            },
        });
    }

    fn emit(
        &mut self,
        kind: &str,
        attr: Option<&str>,
        body: &str,
        raw: &str,
        span: SourceSpan,
        closed: bool,
    ) {
        self.directives += 1;
        if body.trim().is_empty() {
            // 空块丢弃，不报错；未闭合的空块也不进入「进行中」。
            return;
        }
        if !closed {
            self.parsed.partial = true;
            self.parsed.blocks.push(Block::Partial {
                kind: kind.to_string(),
                raw: raw.to_string(),
                span,
            });
            return;
        }

        let over_count = self.directives > MAX_BLOCKS;
        let over_bytes = self.protocol_bytes.saturating_add(raw.len()) > MAX_PROTOCOL_BYTES;
        if over_count || over_bytes || self.budget_spent {
            self.budget_spent = true;
            let detail = if over_count {
                format!("块数超过上限 {MAX_BLOCKS}")
            } else {
                format!(
                    "块协议总量超过 {} KB，剩余按 Markdown 处理",
                    MAX_PROTOCOL_BYTES / 1024
                )
            };
            self.invalid(kind, raw, span, detail);
            return;
        }
        self.protocol_bytes += raw.len();

        match validate::validate(kind, attr, body) {
            Ok(ValidBlock::Callout { tone, text }) => {
                self.parsed.blocks.push(Block::Callout { tone, text, span })
            }
            Ok(ValidBlock::Quiz(spec)) => self.parsed.blocks.push(Block::Quiz { spec, span }),
            Ok(ValidBlock::Chart(spec)) => self.parsed.blocks.push(Block::Chart { spec, span }),
            Err(detail) => self.invalid(kind, raw, span, detail),
        }
    }

    fn invalid(&mut self, kind: &str, raw: &str, span: SourceSpan, detail: String) {
        self.parsed.warnings.push(BlockWarning {
            line: span.line,
            kind: kind.to_string(),
            detail,
        });
        self.parsed.blocks.push(Block::Invalid {
            kind: kind.to_string(),
            raw: raw.to_string(),
            span,
        });
    }
}
