//! 外观一节：跟随系统 / 浅色 / 深色。切换立即生效并落盘。

use gpui::prelude::*;
use gpui::{AnyElement, Context};
use gpui_kit::component::{h_flex, ActiveTheme as _};

use crate::features::settings::view::common::{chip, hint_line, section};
use crate::features::settings::SettingsView;
use crate::theme::ThemeChoice;

impl SettingsView {
    pub fn appearance_section(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let actual = if cx.theme().is_dark() {
            "深色"
        } else {
            "浅色"
        };
        let hint = match self.choice {
            ThemeChoice::System => format!("跟随系统；当前系统是{actual}。"),
            ThemeChoice::Light => "固定浅色，不随系统变化。".to_string(),
            ThemeChoice::Dark => "固定深色，不随系统变化。".to_string(),
        };

        let mut row = h_flex().gap_2();
        for choice in ThemeChoice::ALL {
            row = row.child(chip(
                match choice {
                    ThemeChoice::System => "theme-system",
                    ThemeChoice::Light => "theme-light",
                    ThemeChoice::Dark => "theme-dark",
                },
                choice.label(),
                self.choice == choice,
                cx,
                move |this, window, cx| this.set_appearance(choice, window, cx),
            ));
        }

        section("外观", "明暗即时切换；偏好记在应用数据目录，重启保留。", cx)
            .child(row)
            .child(hint_line(hint, cx))
            .into_any_element()
    }
}
