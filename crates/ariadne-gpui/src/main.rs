//! 入口：起 gpui 应用与主窗口。主题装配只有这一处，不另设第二入口。

mod app;
mod features;
mod store;
mod theme;

use app::AppShell;
use gpui::{px, size, AppContext, TitlebarOptions, WindowBounds, WindowOptions};
use gpui_kit::assets::Assets;
use gpui_kit::component::{Theme, ThemeMode};

fn main() {
    gpui_kit::application().with_assets(Assets).run(move |cx| {
        gpui_kit::init(cx);

        // 主题分两步（组件库文档硬性要求）：
        // 1) `change(Dark)` 走加载路径，注册的暗色主题整体替换所有语义 token
        //    ——只改 `mode` 字段不触发加载，侧栏等组件会留着浅色定义（实测全白）。
        // 2) 加载完再在第二次 `update` 里压我们的刻度与色板（字号/圆角取
        //    tokens.css，底色/前景/交互色取 palette.css 暗·暖档）；
        //    同一次闭包里改会被这一步的加载覆盖回去。
        Theme::change(ThemeMode::Dark, None, cx);
        let pal = theme::dark_warm();
        Theme::update(cx, |theme| {
            theme.font_size = theme::fs(theme::FS_BASE);
            theme.mono_font_size = theme::fs(theme::FS_MD);
            theme.radius = theme::fs(theme::RADIUS_MD);
            theme.radius_lg = theme::fs(theme::RADIUS_LG);
            theme.colors.background = pal.bg;
            theme.colors.foreground = pal.fg;
            theme.colors.primary = pal.accent;
            theme.colors.border = pal.line;
        });

        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(size(px(960.), px(640.)), cx)),
            titlebar: Some(TitlebarOptions {
                title: Some("Ariadne".into()),
                ..Default::default()
            }),
            ..Default::default()
        };

        gpui_kit::open_window(options, cx, |window, cx| {
            cx.new(|cx| AppShell::new(window, cx))
        })
        .expect("开窗失败");
    });
}
