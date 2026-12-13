//! 教学块协议的类型：块、规格、源码位置与警告。
//!
//! 这里只放形状与枚举语义（tone 的中文标签等），解析与校验在
//! [`super::parse`] / [`super::validate`]。

use std::ops::Range;

/// 块在原始回复里的位置。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceSpan {
    /// 字节区间（起止都落在 UTF-8 边界上）。
    pub byte: Range<usize>,
    /// 1 起的源码行号；用于选段引用与坏块定位。
    pub line: usize,
}

/// callout 的语气：决定标题与配色，不参与正文渲染。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CalloutTone {
    /// 重点 / 一句话点透。
    Insight,
    /// 容易踩的坑。
    Pitfall,
    /// 生活类比。
    Analogy,
    /// 普通备注。
    Note,
}

impl CalloutTone {
    /// 指令 attr → tone；缺省 `note`，未知值交给调用方降级。
    pub fn parse(attr: Option<&str>) -> Option<Self> {
        let attr = attr.map(str::trim).filter(|value| !value.is_empty());
        match attr.map(str::to_ascii_lowercase).as_deref() {
            None => Some(Self::Note),
            Some("insight") => Some(Self::Insight),
            Some("pitfall") => Some(Self::Pitfall),
            Some("analogy") => Some(Self::Analogy),
            Some("note") => Some(Self::Note),
            Some(_) => None,
        }
    }

    /// 容器小标题（界面也用这一份，避免两处措辞漂移）。
    pub fn label(self) -> &'static str {
        match self {
            Self::Insight => "重点",
            Self::Pitfall => "坑",
            Self::Analogy => "类比",
            Self::Note => "备注",
        }
    }
}

/// quiz 的作答方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuizMode {
    /// 单选。
    Single,
    /// 多选。
    Multi,
}

impl QuizMode {
    /// 指令 attr → mode；缺省单选。
    pub fn parse(attr: Option<&str>) -> Option<Self> {
        let attr = attr.map(str::trim).filter(|value| !value.is_empty());
        match attr.map(str::to_ascii_lowercase).as_deref() {
            None | Some("single") => Some(Self::Single),
            Some("multi") => Some(Self::Multi),
            Some(_) => None,
        }
    }
}

/// quiz 的完整规格（选项与答案都已是 1 起编号）。
#[derive(Debug, Clone, PartialEq)]
pub struct QuizSpec {
    pub mode: QuizMode,
    pub question: String,
    pub options: Vec<String>,
    /// 正确选项的 1 起序号；单选恰好一个，多选一个以上。
    pub answer: Vec<usize>,
    pub explain: Option<String>,
}

/// 题目指纹：题干 / 选项 / 答案任一变化就换。
///
/// 选择题作答历史用它做键的一部分；正文改动导致块序号漂移时，旧答案不会误配到新题。
pub fn quiz_fingerprint(spec: &QuizSpec) -> String {
    fn feed(hash: &mut u64, bytes: &[u8]) {
        for byte in bytes {
            *hash ^= u64::from(*byte);
            *hash = hash.wrapping_mul(0x100000001b3);
        }
    }

    let mut hash = 0xcbf29ce484222325_u64;
    feed(
        &mut hash,
        match spec.mode {
            QuizMode::Single => b"single",
            QuizMode::Multi => b"multi",
        },
    );
    feed(&mut hash, spec.question.as_bytes());
    for option in &spec.options {
        feed(&mut hash, b"\0");
        feed(&mut hash, option.as_bytes());
    }
    for answer in &spec.answer {
        feed(&mut hash, b"\0");
        feed(&mut hash, answer.to_string().as_bytes());
    }
    if let Some(explain) = &spec.explain {
        feed(&mut hash, b"\0explain\0");
        feed(&mut hash, explain.as_bytes());
    }
    format!("{hash:016x}")
}

/// chart 的图形种类；首批只做柱状图。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartKind {
    Bar,
}

impl ChartKind {
    /// 指令 attr → kind；缺省柱状，其余（含 line）暂不支持。
    pub fn parse(attr: Option<&str>) -> Option<Self> {
        let attr = attr.map(str::trim).filter(|value| !value.is_empty());
        match attr.map(str::to_ascii_lowercase).as_deref() {
            None | Some("bar") => Some(Self::Bar),
            Some(_) => None,
        }
    }
}

/// chart 的完整规格：labels 与 values 等长。
#[derive(Debug, Clone, PartialEq)]
pub struct ChartSpec {
    pub kind: ChartKind,
    pub title: Option<String>,
    pub labels: Vec<String>,
    pub values: Vec<f64>,
    pub unit: Option<String>,
}

/// 一条回复解析后的块。
#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    /// 普通 Markdown 正文（含代码围栏）。
    Markdown { text: String, span: SourceSpan },
    /// 语气容器；`text` 是 Markdown 正文。
    Callout {
        tone: CalloutTone,
        text: String,
        span: SourceSpan,
    },
    /// 单选 / 多选。
    Quiz { spec: QuizSpec, span: SourceSpan },
    /// 柱状图。
    Chart { spec: ChartSpec, span: SourceSpan },
    /// 写了但写错：原文按 Markdown 降级展示。
    Invalid {
        kind: String,
        raw: String,
        span: SourceSpan,
    },
    /// 流式中还没闭合：实时面显示进行中，轮末降级为 [`Block::Invalid`]。
    Partial {
        kind: String,
        raw: String,
        span: SourceSpan,
    },
}

impl Block {
    /// 块的位置。
    pub fn span(&self) -> &SourceSpan {
        match self {
            Self::Markdown { span, .. }
            | Self::Callout { span, .. }
            | Self::Quiz { span, .. }
            | Self::Chart { span, .. }
            | Self::Invalid { span, .. }
            | Self::Partial { span, .. } => span,
        }
    }

    /// 块种类名（用于视图重建判定与调试）。
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Markdown { .. } => "markdown",
            Self::Callout { .. } => "callout",
            Self::Quiz { .. } => "quiz",
            Self::Chart { .. } => "chart",
            Self::Invalid { .. } => "invalid",
            Self::Partial { .. } => "partial",
        }
    }
}

/// 坏块 / 上限警告：只进日志与调试，不弹给用户。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockWarning {
    /// 1 起的源码行号。
    pub line: usize,
    /// 块种类（未知类型就是原文 type）。
    pub kind: String,
    /// 为什么降级。
    pub detail: String,
}

/// 一条回复的解析结果。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ParsedReply {
    pub blocks: Vec<Block>,
    pub warnings: Vec<BlockWarning>,
    /// 末尾还有未闭合的教学块（实时面用；轮末见 [`super::parse_final`]）。
    pub partial: bool,
}

impl ParsedReply {
    /// 没有任何可渲染内容。
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }
}
