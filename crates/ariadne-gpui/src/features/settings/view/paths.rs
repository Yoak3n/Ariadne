//! 路径一节：配置文件 / 状态库 / 应用数据目录（只读，排障用）。

use gpui::prelude::*;
use gpui::{div, AnyElement, Context};
use gpui_kit::component::{h_flex, ActiveTheme as _};

use crate::features::settings::view::common::section;
use crate::features::settings::SettingsView;
use crate::{store, theme};

impl SettingsView {
    pub fn paths_section(&self, cx: &mut Context<Self>) -> AnyElement {
        let (config, exists) = match self.status.as_ref() {
            Some(status) => (display_path(&status.config_path), status.config_exists),
            None => {
                let path = ariadne_pipeline::run::active_config_path();
                let exists = path.exists();
                (display_path(&path), exists)
            }
        };
        let config_state = if exists {
            "已存在"
        } else {
            "保存时创建"
        };
        section("路径", "只读展示；配置写入保留注释与其他表。", cx)
            .child(row("配置文件", format!("{config}（{config_state}）"), cx))
            .child(row(
                "状态库",
                store::state_db_path().display().to_string(),
                cx,
            ))
            .child(row(
                "应用数据",
                store::app_data_dir().display().to_string(),
                cx,
            ))
            .into_any_element()
    }
}

/// 配置文件显示成绝对路径（相对路径从 `./` 启动时也能看出实际在哪）。
fn display_path(path: &std::path::Path) -> String {
    std::fs::canonicalize(path)
        .unwrap_or_else(|_| path.to_path_buf())
        .display()
        .to_string()
}

/// 一行「标签：值」。
fn row(label: &str, value: String, cx: &Context<SettingsView>) -> AnyElement {
    let pal = theme::palette(cx.theme().is_dark());
    h_flex()
        .w_full()
        .items_start()
        .gap_2()
        .child(
            div()
                .w_20()
                .flex_shrink_0()
                .text_size(theme::fs(theme::FS_SM))
                .text_color(pal.fg_dim)
                .child(label.to_string()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(theme::fs(theme::FS_SM))
                .text_color(pal.fg)
                .child(value),
        )
        .into_any_element()
}
