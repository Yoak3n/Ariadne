//! 入口：起 gpui 应用与主窗口。主题装配只有这一处，不另设第二入口。

mod app;
mod course_map;
mod courses;
mod features;
mod pan;
mod store;
mod theme;

use app::AppShell;
use gpui::{px, size, AppContext, TitlebarOptions, WindowAppearance, WindowBounds, WindowOptions};
// 完整 Lucide 目录（AllAssets），不是默认子集（Assets，约 107 枚）——
// 实测 MessagesSquare/SquareCheckBig/LibraryBig/Compass 都不在子集里，图标静默不渲染。
use gpui_kit::assets::AllAssets;
use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode};

fn main() {
    gpui_kit::application()
        .with_assets(AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);

            // 明暗跟随系统（与 web 版 prefers-color-scheme 同口径；浅色暖调是默认桌面态）。
            let mode = match cx.window_appearance() {
                WindowAppearance::Dark => ThemeMode::Dark,
                _ => ThemeMode::Light,
            };
            // 主题分两步（组件库文档硬性要求）：
            // 1) `change(mode)` 走加载路径，注册的主题整体替换所有语义 token
            //    ——只改 `mode` 字段不触发加载，侧栏等组件会留着另一档定义（实测全白）。
            // 2) 加载完再在第二次 `update` 里压我们的刻度与色板（字号/圆角取
            //    tokens.css，颜色取 palette.css 对应档）；同一次闭包里改会被加载覆盖回去。
            Theme::change(mode, None, cx);
            let pal = theme::palette(cx.theme().is_dark());
            Theme::update(cx, |theme| {
                theme.font_size = theme::fs(theme::FS_BASE);
                theme.mono_font_size = theme::fs(theme::FS_MD);
                theme.radius = theme::fs(theme::RADIUS_MD);
                theme.radius_lg = theme::fs(theme::RADIUS_LG);
                theme.colors.background = pal.bg;
                theme.colors.foreground = pal.fg;
                theme.colors.primary = pal.accent;
                theme.colors.border = pal.line;
                // 侧栏与主区同一底色系，别一半中性灰一半暖（视觉断层）。
                theme.colors.sidebar = pal.bg;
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
