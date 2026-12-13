//! 设置视图：模型 / 检索 / 渲染 / 外观 / 路径。
//!
//! 表单只做接线与呈现：读状态、写配置、校验全在 `ariadne-pipeline::run` 的
//! 配置模块，输入解析在 [`crate::features::settings::state`]。

mod appearance;
mod browser;
mod common;
mod model;
mod operations;
mod paths;
mod search;

use ariadne_pipeline::run::{settings_status, SearchBackend, SettingsStatus};
use gpui::prelude::*;
use gpui::{div, px, AnyElement, ClickEvent, Context, Entity, Render, Window};
use gpui_kit::component::button::Button;
use gpui_kit::component::input::InputState;
use gpui_kit::component::{h_flex, v_flex, ActiveTheme as _};

use crate::features::settings::state::Notice;
use crate::theme;

/// 设置页状态：每节一个输入组 + 一条结果提示。
pub struct SettingsView {
    /// 最近一次读到的配置状态（路径 / 是否已配置）。
    status: Option<SettingsStatus>,
    /// 整份配置读取失败（解析坏文件等）。
    error: Option<String>,

    llm_key: Entity<InputState>,
    llm_base: Entity<InputState>,
    llm_model: Entity<InputState>,
    llm_notice: Option<Notice>,
    /// 连接测试在跑（按钮转圈）。
    testing: bool,

    /// 检索后端；`None` = 关闭（删 `[search]` 表）。
    search_backend: Option<SearchBackend>,
    search_base: Entity<InputState>,
    search_keys: Entity<InputState>,
    search_max: Entity<InputState>,
    search_notice: Option<Notice>,

    /// 无头浏览器渲染开关（`[browser]` 表）。
    browser_on: bool,
    browser_exec: Entity<InputState>,
    browser_timeout: Entity<InputState>,
    browser_notice: Option<Notice>,

    /// 外观偏好（跟随系统 / 浅色 / 深色）。
    choice: theme::ThemeChoice,
}

impl SettingsView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let llm_key = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("sk-…（留空保持不变）")
                .masked(true)
        });
        let llm_base = cx.new(|cx| InputState::new(window, cx).placeholder("留空用缺省端点"));
        let llm_model = cx.new(|cx| InputState::new(window, cx).placeholder("留空用缺省模型"));

        let search_base = cx.new(|cx| {
            InputState::new(window, cx).placeholder("SearXNG 实例地址；Tavily 留空用官方端点")
        });
        let search_keys = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("tvly-…（多个用逗号分隔；留空保持不变）")
                .masked(true)
        });
        let search_max = cx.new(|cx| InputState::new(window, cx).placeholder("每次 8 条"));

        let browser_exec = cx
            .new(|cx| InputState::new(window, cx).placeholder("/usr/bin/chromium（留空自动探测）"));
        let browser_timeout = cx.new(|cx| InputState::new(window, cx).placeholder("45"));

        let mut this = Self {
            status: None,
            error: None,
            llm_key,
            llm_base,
            llm_model,
            llm_notice: None,
            testing: false,
            search_backend: None,
            search_base,
            search_keys,
            search_max,
            search_notice: None,
            browser_on: false,
            browser_exec,
            browser_timeout,
            browser_notice: None,
            choice: crate::store::read_theme_choice(),
        };
        this.reload(window, cx);
        this
    }

    /// 重新读配置并把各输入框填成当前有效值（会丢弃未保存的编辑）。
    pub fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match settings_status() {
            Ok(status) => {
                self.error = None;
                self.llm_notice = None;
                self.apply_status(status, window, cx);
            }
            Err(error) => {
                self.error = Some(error);
            }
        }
        cx.notify();
    }

    /// 把状态投影到输入框与提示；不覆盖 `llm_notice`（保存结果由操作侧写）。
    fn apply_status(
        &mut self,
        status: SettingsStatus,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        set(&self.llm_key, "", window, cx);
        set(&self.llm_base, status.llm.base_url.clone(), window, cx);
        set(&self.llm_model, status.llm.model.clone(), window, cx);
        self.sync_section_notices(&status);

        match &status.search {
            Ok(Some(summary)) => {
                self.search_backend = SearchBackend::parse(&summary.backend);
                set(&self.search_base, summary.base_url.clone(), window, cx);
                set(
                    &self.search_max,
                    summary.max_results.to_string(),
                    window,
                    cx,
                );
            }
            Ok(None) => {
                self.search_backend = None;
                set(&self.search_base, "", window, cx);
                set(
                    &self.search_max,
                    ariadne_pipeline::run::DEFAULT_MAX_RESULTS.to_string(),
                    window,
                    cx,
                );
            }
            Err(_) => {}
        }

        match &status.browser {
            Ok(Some(summary)) => {
                self.browser_on = true;
                set(
                    &self.browser_exec,
                    summary.executable.clone().unwrap_or_default(),
                    window,
                    cx,
                );
                set(
                    &self.browser_timeout,
                    summary.timeout_secs.to_string(),
                    window,
                    cx,
                );
            }
            Ok(None) => {
                self.browser_on = false;
                set(&self.browser_exec, "", window, cx);
                set(
                    &self.browser_timeout,
                    ariadne_pipeline::run::DEFAULT_TIMEOUT_SECS.to_string(),
                    window,
                    cx,
                );
            }
            Err(_) => {}
        }

        self.status = Some(status);
    }

    /// 两个可选表的错误同步到行内提示；成功保存 / 修好后清掉旧错误。
    fn sync_section_notices(&mut self, status: &SettingsStatus) {
        self.search_notice = match &status.search {
            Err(error) => Some(Notice::error(error.clone())),
            _ => None,
        };
        self.browser_notice = match &status.browser {
            Err(error) => Some(Notice::error(error.clone())),
            _ => None,
        };
    }

    /// 页头：标题 + 重新读取（外部改了配置文件时手动刷新）。
    fn header(&self, cx: &mut Context<Self>) -> AnyElement {
        let pal = theme::palette(cx.theme().is_dark());
        h_flex()
            .w_full()
            .items_center()
            .justify_between()
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        div()
                            .text_size(theme::fs(theme::FS_XL))
                            .text_color(pal.fg)
                            .child("设置"),
                    )
                    .child(
                        div()
                            .text_size(theme::fs(theme::FS_SM))
                            .text_color(pal.fg_dim)
                            .child("模型、检索、渲染与外观；CLI 与桌面端共用同一份配置文件。"),
                    ),
            )
            .child(
                Button::new("settings-reload").label("重新读取").on_click(
                    cx.listener(|this, _: &ClickEvent, window, cx| this.reload(window, cx)),
                ),
            )
            .into_any_element()
    }
}

/// 把字符串写进输入框（空值也照写，避免残留上一次的值）。
fn set(
    input: &Entity<InputState>,
    text: impl Into<String>,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) {
    let text = text.into();
    input.update(cx, |state, cx| state.set_value(text, window, cx));
}

impl Render for SettingsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = theme::palette(cx.theme().is_dark());
        v_flex()
            .id("settings-root")
            .size_full()
            .overflow_y_scroll()
            .px_4()
            .py_3()
            .gap_3()
            .child(self.header(cx))
            .when_some(self.error.clone(), |page, error| {
                page.child(
                    div()
                        .w_full()
                        .p_3()
                        .rounded(px(theme::RADIUS_MD))
                        .bg(pal.bg_soft)
                        .border_1()
                        .border_color(pal.error)
                        .text_size(theme::fs(theme::FS_SM))
                        .text_color(pal.error)
                        .child(error),
                )
            })
            .child(self.model_section(cx))
            .child(self.search_section(cx))
            .child(self.browser_section(cx))
            .child(self.appearance_section(cx))
            .child(self.paths_section(cx))
    }
}
