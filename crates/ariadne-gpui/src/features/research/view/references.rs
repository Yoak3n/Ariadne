//! 参考资料输入：本地文件 / 网址 / 粘贴长文本。
//!
//! 只收集用户的选择，抽取与标题由管线生成前完成（`research/references`）。
//! 拆自 `view.rs`（超 300 行软限）；子模块可见父模块私有字段。
//! 纯展示逻辑（类型名 / 显示名 / 网址判定）在 `labels`。

mod labels;

use ariadne_pipeline::research::ReferenceInput;
use gpui::prelude::*;
use gpui::{div, px, AnyElement, ClickEvent, Context, Entity, Window};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _};

use super::ResearchView;
use crate::theme;
use labels::{clip_label, kind_label, looks_like_url, reference_label};

/// 粘贴长文本上限（与桌面端 `MAX_TEXT_INPUT_CHARS` 同口径；后端另有截断兜底）。
const MAX_TEXT_CHARS: usize = 500_000;

/// 参考资料草稿：已选条目 + 网址 / 文本输入框的当前内容。
pub(crate) struct ReferenceDrafts {
    pub(super) items: Vec<ReferenceInput>,
    url: Entity<TextareaState>,
    text: Entity<TextareaState>,
    show_text: bool,
    error: Option<String>,
}

impl ReferenceDrafts {
    pub(super) fn new(window: &mut Window, cx: &mut Context<ResearchView>) -> Self {
        let url = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("网址（http:// 或 https://，一行一个）")
                .auto_grow(1, 3)
        });
        let text = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder("粘贴长文本（笔记 / 摘录 / 需求说明）")
                .auto_grow(3, 8)
        });
        Self {
            items: Vec::new(),
            url,
            text,
            show_text: false,
            error: None,
        }
    }
}

impl ResearchView {
    /// 添加文件资料：rfd 多选对话框（portal；对话框在专用线程开，结果走通道）。
    fn add_files(&mut self, cx: &mut Context<Self>) {
        let (tx, rx) = std::sync::mpsc::channel::<Vec<String>>();
        std::thread::spawn(move || {
            let picked = rfd::FileDialog::new()
                .add_filter(
                    "支持的资料",
                    &[
                        "md", "markdown", "txt", "html", "htm", "pdf", "docx", "pptx", "epub",
                        "png", "jpg", "jpeg", "webp", "gif", "mp4", "mov", "mkv", "webm",
                    ],
                )
                .set_title("选参考资料")
                .pick_files();
            tx.send(
                picked
                    .map(|paths| paths.into_iter().map(|p| p.display().to_string()).collect())
                    .unwrap_or_default(),
            )
            .ok();
        });
        cx.spawn(async move |this, cx| {
            // 对话框是模态交互：等结果，不轮询超时（用户关掉 = 空列表）。
            let files = cx
                .background_executor()
                .spawn(async move { rx.recv().unwrap_or_default() })
                .await;
            let _ = this.update(cx, |this, cx| {
                for file in files {
                    this.push_ref("file", file);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// 加入网址：空白分隔可一次多条；任一条不合法就整批不加入。
    fn add_urls(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.refs.url.read(cx).value().trim().to_string();
        let values: Vec<&str> = raw.split_whitespace().collect();
        if values.is_empty() {
            return;
        }
        if let Some(bad) = values.iter().find(|value| !looks_like_url(value)) {
            self.refs.error = Some(format!("网址要以 http:// 或 https:// 开头：{bad}"));
            cx.notify();
            return;
        }
        self.refs.error = None;
        for value in values {
            self.push_ref("url", value.to_string());
        }
        self.refs
            .url
            .update(cx, |state, cx| state.set_value("", window, cx));
        cx.notify();
    }

    /// 加入粘贴文本：整段作为一份资料，标题由后端取首行。
    fn add_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let value = self.refs.text.read(cx).value().trim().to_string();
        if value.is_empty() {
            return;
        }
        let chars = value.chars().count();
        if chars > MAX_TEXT_CHARS {
            self.refs.error = Some(format!(
                "粘贴的文本太长（{chars} 字，上限 {MAX_TEXT_CHARS} 字），请分成几段"
            ));
            cx.notify();
            return;
        }
        self.refs.error = None;
        self.push_ref("text", value);
        self.refs
            .text
            .update(cx, |state, cx| state.set_value("", window, cx));
        self.refs.show_text = false;
        cx.notify();
    }

    fn toggle_text(&mut self, cx: &mut Context<Self>) {
        self.refs.show_text = !self.refs.show_text;
        cx.notify();
    }

    fn remove_ref(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.refs.items.len() {
            self.refs.items.remove(index);
            cx.notify();
        }
    }

    /// 追加并去重（同类型同内容只留一条，与桌面端同口径）。
    fn push_ref(&mut self, kind: &str, value: String) {
        if self
            .refs
            .items
            .iter()
            .any(|item| item.kind == kind && item.value == value)
        {
            return;
        }
        self.refs.items.push(ReferenceInput {
            kind: kind.to_string(),
            value,
            title: None,
            primary: false,
        });
    }

    /// 参考资料区：网址输入 + 文件选择 + 文本展开 + 已选条目 + 错误提示。
    pub(super) fn reference_controls(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let pal = theme::palette(cx.theme().is_dark());
        let t = cx.theme().clone();

        let mut root = v_flex().px_3().pb_2().gap_1().child(
            h_flex()
                .gap_2()
                .items_center()
                .flex_wrap()
                .child(Textarea::new(&self.refs.url).flex_1().min_w(px(180.)))
                .child(
                    Button::new("add-url")
                        .label("加入网址")
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.add_urls(window, cx);
                        })),
                )
                .child(
                    Button::new("add-files")
                        .label("选择文件")
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.add_files(cx);
                        })),
                )
                .child(
                    Button::new("toggle-text")
                        .label(if self.refs.show_text {
                            "收起文本"
                        } else {
                            "粘贴长文本"
                        })
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                            this.toggle_text(cx);
                        })),
                ),
        );

        if self.refs.show_text {
            root = root.child(
                v_flex()
                    .gap_1()
                    .child(Textarea::new(&self.refs.text))
                    .child(
                        h_flex().justify_end().child(
                            Button::new("add-text")
                                .label("加入文本")
                                .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                    this.add_text(window, cx);
                                })),
                        ),
                    ),
            );
        }

        root = root.child(h_flex().gap_1().flex_wrap().children(
            self.refs.items.iter().enumerate().map(|(idx, reference)| {
                let chip = format!(
                    "{}：{} ×",
                    kind_label(&reference.kind),
                    clip_label(&reference_label(reference))
                );
                div()
                    .id(gpui::ElementId::Name(format!("ref-{idx}").into()))
                    .px_2()
                    .py_0p5()
                    .rounded(px(theme::RADIUS_SM))
                    .bg(pal.bg_soft)
                    .border_1()
                    .border_color(t.border)
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.fg_dim)
                    .cursor_pointer()
                    .child(chip)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.remove_ref(idx, cx);
                    }))
            }),
        ));

        if let Some(error) = self.refs.error.clone() {
            root = root.child(
                div()
                    .text_size(theme::fs(theme::FS_XS))
                    .text_color(pal.error)
                    .child(error),
            );
        }

        root.into_any_element()
    }
}
