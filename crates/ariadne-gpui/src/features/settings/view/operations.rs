//! 设置页的动作：保存模型 / 检索 / 渲染、连接测试、切换外观。
//!
//! 保存只改当前节的状态与输入框，不用整份 `apply_status` 覆盖别的节——
//! 避免「保存模型时把还没保存的检索编辑冲掉」。

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::Duration;

use ariadne_pipeline::run::{
    active_config_path, load_search, save_browser_settings, save_llm_settings,
    save_search_settings, LlmArgs, LlmSettings, RenderConfig,
};
use gpui::{Context, Entity, Window};
use gpui_kit::component::input::InputState;
use gpui_kit::component::Theme;

use crate::features::settings::actions::{self, SettingsEvent};
use crate::features::settings::state::{self, Notice};
use crate::features::settings::SettingsView;
use crate::{store, theme};

impl SettingsView {
    /// 保存 LLM 三项；key 留空 = 保持现有 key。
    pub fn save_llm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let key = value(&self.llm_key, cx);
        let base = value(&self.llm_base, cx);
        let model = value(&self.llm_model, cx);
        match save_llm_settings(&key, &base, &model) {
            Ok(status) => {
                self.error = None;
                self.sync_section_notices(&status);
                self.status = Some(status);
                self.llm_key
                    .update(cx, |state, cx| state.set_value("", window, cx));
                self.llm_notice = Some(Notice::ok("已保存；key 不回显。"));
            }
            Err(error) => self.llm_notice = Some(Notice::error(error)),
        }
        cx.notify();
    }

    /// 用当前表单（key 可留空，沿用已保存的）+ 已保存配置测一次连接。
    pub fn start_test(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.testing {
            return;
        }
        let args = LlmArgs {
            config: Some(active_config_path().display().to_string()),
            api_key: clean(&value(&self.llm_key, cx)),
            base_url: clean(&value(&self.llm_base, cx)),
            model: clean(&value(&self.llm_model, cx)),
        };
        match LlmSettings::resolve(args) {
            Err(error) => self.llm_notice = Some(Notice::error(error)),
            Ok(settings) => {
                let (tx, rx) = mpsc::channel();
                actions::test_connection(settings, tx);
                self.testing = true;
                self.llm_notice = None;
                self.poll_test(rx, cx);
            }
        }
        cx.notify();
    }

    fn poll_test(&mut self, rx: Receiver<SettingsEvent>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| loop {
            match rx.try_recv() {
                Ok(SettingsEvent::TestDone(result)) => {
                    let _ = this.update(cx, |this, cx| {
                        this.testing = false;
                        this.llm_notice = Some(match result {
                            Ok(()) => Notice::ok("连接成功。"),
                            Err(error) => Notice::error(error),
                        });
                        cx.notify();
                    });
                    break;
                }
                Err(TryRecvError::Empty) => {
                    cx.background_executor()
                        .timer(Duration::from_millis(50))
                        .await;
                }
                Err(TryRecvError::Disconnected) => {
                    let _ = this.update(cx, |this, cx| {
                        this.testing = false;
                        cx.notify();
                    });
                    break;
                }
            }
        })
        .detach();
    }

    /// 保存检索设置（关闭 = 删 `[search]` 表）。key 留空沿用已保存的。
    pub fn save_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = active_config_path().display().to_string();
        let existing = load_search(Some(&path))
            .ok()
            .flatten()
            .map(|config| config.api_keys)
            .unwrap_or_default();
        let base = value(&self.search_base, cx);
        let keys = value(&self.search_keys, cx);
        let max = value(&self.search_max, cx);

        let result = state::build_search(self.search_backend, &base, &keys, &existing, &max)
            .and_then(|config| save_search_settings(config.as_ref()));
        match result {
            Ok(status) => {
                self.status = Some(status);
                self.search_keys
                    .update(cx, |state, cx| state.set_value("", window, cx));
                self.search_notice = Some(Notice::ok("已保存。"));
            }
            Err(error) => self.search_notice = Some(Notice::error(error)),
        }
        cx.notify();
    }

    /// 保存渲染设置（关闭 = 删 `[browser]` 表；可执行文件留空 = 自动探测）。
    pub fn save_browser(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let config = if self.browser_on {
            let executable = clean(&value(&self.browser_exec, cx)).map(PathBuf::from);
            match state::parse_timeout(&value(&self.browser_timeout, cx)) {
                Ok(timeout_secs) => Some(RenderConfig {
                    executable,
                    timeout_secs,
                }),
                Err(error) => {
                    self.browser_notice = Some(Notice::error(error));
                    cx.notify();
                    return;
                }
            }
        } else {
            None
        };
        match save_browser_settings(config.as_ref()) {
            Ok(status) => {
                self.status = Some(status);
                self.browser_notice = Some(Notice::ok("已保存。"));
            }
            Err(error) => self.browser_notice = Some(Notice::error(error)),
        }
        cx.notify();
    }

    /// 切换外观：立即生效并落盘；「跟随系统」由壳监听系统明暗变化。
    pub fn set_appearance(
        &mut self,
        choice: theme::ThemeChoice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.choice = choice;
        store::write_theme_choice(choice);
        Theme::change(choice.mode(window.appearance()), None, cx);
        theme::apply(cx);
        cx.notify();
    }
}

/// 读输入框当前值（去首尾空白）。
fn value(input: &Entity<InputState>, cx: &Context<SettingsView>) -> String {
    input.read(cx).value().trim().to_string()
}

/// 空串按「没给」处理（沿用已保存值 / 缺省值）。
fn clean(value: &str) -> Option<String> {
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_string())
}
