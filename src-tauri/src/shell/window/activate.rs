//! 窗口激活：把已存在但隐藏/最小化的窗口带回前台。

use tauri::{WebviewWindow, Wry};

use super::manager::Manager;
use super::schema::{WindowOperationResult, WindowState, WindowType};

impl Manager {
    /// 激活窗口：取消最小化 → 显示 → 取焦点；Windows 上额外做一次置顶抖动
    /// （某些窗口管理器只认「刚置顶过」的窗口，抖动后立即取消置顶）。
    pub(super) fn activate_window(
        &self,
        window: &WebviewWindow<Wry>,
        window_type: WindowType,
    ) -> WindowOperationResult {
        let mut ok = true;

        if window.is_minimized().unwrap_or(false) {
            if let Err(e) = window.unminimize() {
                log::warn!("取消最小化窗口失败: {e:?}");
                ok = false;
            }
        }
        if let Err(e) = window.show() {
            log::warn!("显示窗口失败: {e:?}");
            ok = false;
        }
        if let Err(e) = window.set_focus() {
            log::warn!("设置窗口焦点失败: {e:?}");
            ok = false;
        }

        #[cfg(target_os = "windows")]
        {
            if let Err(e) = window.set_always_on_top(true) {
                log::warn!("设置窗口置顶失败: {e:?}");
                ok = false;
            }
            if let Err(e) = window.set_always_on_top(false) {
                log::warn!("取消置顶窗口失败: {e:?}");
                ok = false;
            }
        }

        if ok {
            self.update_window_state(window_type, WindowState::VisibleFocused);
            WindowOperationResult::Shown
        } else {
            WindowOperationResult::Failed
        }
    }
}
