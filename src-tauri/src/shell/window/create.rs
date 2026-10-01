//! 窗口构建：把 `WindowConfig` 落成 `WebviewWindow`（含浮动定位与平台参数）。

use tauri::{Emitter, Error, WebviewWindow, WebviewWindowBuilder, Wry};

use super::manager::Manager;
use super::position::adjust_float_window_position;
use super::schema::{WindowState, WindowType};
use crate::app::handle;
use crate::shell::lightweight::add_window_listeners;

impl Manager {
    /// 创建窗口；已存在则复用（URL 不一致时发 `redirect` 让窗口自行跳转——
    /// 不同运行环境下 URL 形态不一致，直接 navigate 需要完整解析结果）。
    pub(super) fn create_window_inner(
        &self,
        window_type: WindowType,
        url_with_args: Option<&str>,
    ) -> Result<WebviewWindow<Wry>, Error> {
        let app_handle = handle::Handle::global().app_handle().unwrap();
        let config = self
            .configs
            .get(&window_type)
            .ok_or(Error::FailedToReceiveMessage)?;

        // 已存在：复用并带回前台
        if let Some(existing) = self.get_window(window_type) {
            if let Some(u) = url_with_args {
                if let Ok(current_url) = existing.url() {
                    let path = current_url.path();
                    let parsed = match current_url.query() {
                        Some(q) => format!("{}?{}", path, q),
                        None => path.to_string(),
                    };
                    if parsed != u {
                        let _ = existing.emit_to(window_type.label(), "redirect", u);
                    }
                }
            }
            if existing.is_minimized().unwrap_or(false) {
                let _ = existing.unminimize();
            }
            let _ = existing.show();
            let _ = existing.set_focus();
            self.update_window_state(window_type, WindowState::VisibleFocused);
            return Ok(existing);
        }

        let mut builder = WebviewWindowBuilder::new(
            &app_handle,
            window_type.label().to_string(),
            tauri::WebviewUrl::App(
                url_with_args
                    .map(|u| {
                        u.parse()
                            .unwrap_or_else(|_| window_type.url().parse().unwrap_or_default())
                    })
                    .unwrap_or_else(|| window_type.url().into()),
            ),
        )
        .title(config.window_type.title())
        .inner_size(config.inner_size.0, config.inner_size.1)
        .min_inner_size(config.min_inner_size.0, config.min_inner_size.1)
        .decorations(config.decorations)
        .focused(config.focused)
        .skip_taskbar(config.skip_taskbar)
        .always_on_top(config.always_on_top)
        .maximizable(config.maximizable)
        .transparent(config.transparent)
        .shadow(config.shadow);
        if config.center {
            builder = builder.center();
        }
        if config.float {
            let (x, y) = adjust_float_window_position(&app_handle, config);
            builder = builder.position(x, y);
        }

        #[cfg(target_os = "windows")]
        {
            builder = builder.additional_browser_args(
                "--enable-features=msWebView2EnableDraggableRegions \
                 --disable-features=OverscrollHistoryNavigation,msExperimentalScrolling",
            );
        }

        let window = builder.build()?;
        window.set_focus()?;
        add_window_listeners(window_type);
        Ok(window)
    }
}
