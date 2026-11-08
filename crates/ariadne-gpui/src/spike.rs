//! spike：开窗三件套的生死验证——中文输入（IME）、CJK 文本渲染、流式逐字上屏。
//! 三项都过，gpui 换壳才成立；任何一项不过就死心。面板本身是临时的，
//! 刻度与色板（theme.rs）是长久件，进壳时原样带走。

use std::time::Duration;

use gpui::prelude::*;
use gpui::{div, px, relative, AppContext, Context, Entity, Render, Window};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::v_flex;

use crate::theme;

/// 假流式源：一句中文正文，逐字上屏，顺便验证 CJK 整形与行高刻度。
const STREAM_TEXT: &str = "学习不是把新东西硬塞进去，而是把它和你已经知道的东西缝在一起。\
这张知识地图要做的，就是把缝线画出来——哪一针连着哪一针，什么时候该回头补一针。";

pub(crate) struct SpikeView {
    input_state: Entity<InputState>,
    typed: String,
    streamed: String,
    /// 订阅必须挂在实体上保活：实体一掉订阅跟着掉（防内存泄漏）。
    _subscriptions: Vec<gpui::Subscription>,
}

impl SpikeView {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input_state = cx
            .new(|cx| InputState::new(window, cx).placeholder("在这里打中文，测输入法（fcitx5）"));

        let _subscriptions = vec![cx.subscribe_in(
            &input_state,
            window,
            move |this, input, _ev: &InputEvent, _window, cx| {
                // Change 事件里直接读输入框现值：拿的是最终文本，不追增量。
                this.typed = input.read(cx).value().to_string();
                cx.notify();
            },
        )];

        // 假流式：后台定时逐字推进模型视野——线② 等待期上屏的最小复现。
        cx.spawn(async move |this, cx| {
            let chars: Vec<char> = STREAM_TEXT.chars().collect();
            for n in 1..=chars.len() {
                cx.background_executor()
                    .timer(Duration::from_millis(80))
                    .await;
                let ok = this.update(cx, |this, cx| {
                    this.streamed = chars[..n].iter().collect();
                    cx.notify();
                });
                if ok.is_err() {
                    break; // 窗口已关：实体没了，别空转
                }
            }
        })
        .detach();

        Self {
            input_state,
            typed: String::new(),
            streamed: String::new(),
            _subscriptions,
        }
    }
}

impl Render for SpikeView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let pal = theme::dark_warm();
        v_flex()
            .size_full()
            .bg(pal.bg)
            .text_color(pal.fg)
            .p_4()
            .gap_3()
            .child(
                div()
                    .text_size(theme::fs(theme::FS_LG))
                    .child("Ariadne · gpui spike"),
            )
            .child(
                div()
                    .text_size(theme::fs(theme::FS_SM))
                    .text_color(pal.fg_dim)
                    .child("① 输入框打中文（IME）② 看下行 CJK 渲染 ③ 下方段落应在逐字流出"),
            )
            .child(Input::new(&self.input_state).w_full())
            .child(
                div()
                    .text_size(theme::fs(theme::FS_BASE))
                    .child(format!("你输入了：{}", self.typed)),
            )
            .child(div().h(px(1.)).w_full().bg(pal.line))
            .child(
                div()
                    .text_size(theme::fs(theme::FS_BASE))
                    .line_height(relative(theme::LH_LOOSE))
                    .child(self.streamed.clone()),
            )
    }
}
