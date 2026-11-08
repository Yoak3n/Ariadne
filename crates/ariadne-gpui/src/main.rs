//! 入口：起 gpui 应用与主窗口。spike 阶段内容极薄，壳搭起来后按 features 长出。
//! 引导与主题装配只有这一处，不另设第二入口。

mod spike;
mod theme;

use gpui::{px, size, AppContext, TitlebarOptions, WindowBounds, WindowOptions};
use gpui_kit::assets::Assets;
use gpui_kit::component::{theme::Theme, ThemeMode};
use spike::SpikeView;

fn main() {
    gpui_kit::application().with_assets(Assets).run(move |cx| {
        gpui_kit::init(cx);

        // 组件库主题压到我们的刻度与色板上：字号/圆角取 tokens.css，
        // 底色/前景/交互色取 palette.css 暗·暖档。组件级细节色随后逐项归位。
        let pal = theme::dark_warm();
        let app_theme = cx.global_mut::<Theme>();
        app_theme.mode = ThemeMode::Dark;
        app_theme.font_size = theme::fs(theme::FS_BASE);
        app_theme.mono_font_size = theme::fs(theme::FS_MD);
        app_theme.radius = theme::fs(theme::RADIUS_MD);
        app_theme.radius_lg = theme::fs(theme::RADIUS_LG);
        app_theme.colors.background = pal.bg;
        app_theme.colors.foreground = pal.fg;
        app_theme.colors.primary = pal.accent;
        app_theme.colors.border = pal.line;

        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(size(px(960.), px(640.)), cx)),
            titlebar: Some(TitlebarOptions {
                title: Some("Ariadne · gpui".into()),
                ..Default::default()
            }),
            ..Default::default()
        };

        gpui_kit::open_window(options, cx, |window, cx| {
            cx.new(|cx| SpikeView::new(window, cx))
        })
        .expect("开窗失败");
    });
}
