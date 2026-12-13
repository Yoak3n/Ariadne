//! 入口：起 gpui 应用与主窗口。主题装配只有这一处，不另设第二入口。

mod app;
mod course_map;
mod courses;
mod features;
mod pan;
mod store;
mod theme;

use app::AppShell;
use gpui::{px, size, AppContext, TitlebarOptions, WindowBounds, WindowOptions};
// 完整 Lucide 目录（AllAssets），不是默认子集（Assets，约 107 枚）——
// 实测 MessagesSquare/SquareCheckBig/LibraryBig/Compass 都不在子集里，图标静默不渲染。
use gpui_kit::assets::AllAssets;
use gpui_kit::component::Theme;

fn main() {
    gpui_kit::application()
        .with_assets(AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);

            // 明暗：用户偏好（跟随系统 / 浅色 / 深色），启动时解析一次。
            // 主题分两步（组件库文档硬性要求）：`change` 走加载路径整体替换语义
            // token；`theme::apply` 再压我们的刻度与暖色板（同一次闭包里改会被
            // 加载覆盖回去）。设置页切换走同一对调用。
            let choice = store::read_theme_choice();
            Theme::change(choice.mode(cx.window_appearance()), None, cx);
            theme::apply(cx);

            // app id 与 Linux 的 .desktop 文件名对齐：Wayland 用它匹配桌面项与图标，
            // X11 用它设 WM_CLASS（见 packaging/linux/）。
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::centered(size(px(960.), px(640.)), cx)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Ariadne".into()),
                    ..Default::default()
                }),
                app_id: Some("io.github.Yoak3n.Ariadne".into()),
                ..Default::default()
            };

            gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| AppShell::new(window, cx))
            })
            .expect("开窗失败");
        });
}
