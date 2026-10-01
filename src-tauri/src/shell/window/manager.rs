//! 窗口生命周期管理：状态缓存与对外操作。
//!
//! 职责边界：本文件只管「什么时候创建/显示/隐藏/销毁」；
//! 窗口怎么建见 [`super::create`]，怎么激活见 [`super::activate`]。

use once_cell::sync::OnceCell;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tauri::{Manager as TauriManager, WebviewWindow, Wry};

use super::config::WindowConfig;
use super::schema::{WindowOperationResult, WindowState, WindowType};
use crate::app::{handle, tray::update_menu_visible};

/// 窗口管理器（进程内单例；跨层能力一律参数/闭包注入，不反向摸上层句柄）。
pub struct Manager {
    /// 各窗口类型的创建配置。
    pub(super) configs: HashMap<WindowType, WindowConfig>,
    /// 各窗口类型的缓存状态（避免每次都问系统）。
    pub(super) states: Arc<Mutex<HashMap<WindowType, WindowState>>>,
}

fn default_states() -> HashMap<WindowType, WindowState> {
    HashMap::from([(WindowType::Main, WindowState::NotExist)])
}

impl Manager {
    fn new() -> Self {
        Self {
            configs: WindowConfig::default_config(),
            states: Arc::new(Mutex::new(default_states())),
        }
    }

    /// 进程内单例。
    pub fn global() -> &'static Self {
        static INSTANCE: OnceCell<Manager> = OnceCell::new();
        INSTANCE.get_or_init(Self::new)
    }

    /// 取窗口实例（不存在返回 None）。
    pub fn get_window(&self, window_type: WindowType) -> Option<WebviewWindow<Wry>> {
        handle::Handle::global()
            .app_handle()
            .and_then(|app| app.get_webview_window(window_type.label()))
    }

    /// 更新缓存状态。
    pub fn update_window_state(&self, window_type: WindowType, state: WindowState) {
        self.states.lock().unwrap().insert(window_type, state);
    }

    /// 读缓存状态（未记录按「不存在」处理）。
    pub fn get_cached_window_state(&self, window_type: WindowType) -> WindowState {
        self.states
            .lock()
            .unwrap()
            .get(&window_type)
            .copied()
            .unwrap_or(WindowState::NotExist)
    }

    /// 显示窗口（不存在则创建，隐藏/最小化则激活）。
    pub fn show_window(&self, window_type: WindowType, url: Option<&str>) -> WindowOperationResult {
        let result = match self.get_cached_window_state(window_type) {
            WindowState::NotExist => match self.create_window_inner(window_type, url) {
                Ok(_) => {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                    WindowOperationResult::Created
                }
                Err(e) => {
                    log::warn!("创建窗口失败: {e:?}");
                    WindowOperationResult::Failed
                }
            },
            WindowState::VisibleFocused => WindowOperationResult::NoAction,
            WindowState::Minimized | WindowState::Hidden => match self.get_window(window_type) {
                Some(window) => self.activate_window(&window, window_type),
                None => WindowOperationResult::Failed,
            },
        };

        if matches!(
            result,
            WindowOperationResult::Created | WindowOperationResult::Shown
        ) {
            self.update_window_state(window_type, WindowState::VisibleFocused);
        }
        result
    }

    /// 关闭窗口（实际是隐藏）。
    pub fn close_window(&self, window_type: WindowType) -> WindowOperationResult {
        let result = match self.get_window(window_type) {
            Some(window) => match window.close() {
                Ok(_) => WindowOperationResult::Hidden,
                Err(e) => {
                    log::warn!("隐藏窗口失败: {e:?}");
                    WindowOperationResult::Failed
                }
            },
            None => WindowOperationResult::NoAction,
        };
        self.update_window_state(window_type, WindowState::Hidden);
        result
    }

    /// 销毁窗口（释放资源，用于轻量模式）。
    pub fn destroy_window(&self, window_type: WindowType) -> bool {
        match self.get_window(window_type) {
            Some(window) => {
                if let Err(e) = window.destroy() {
                    log::warn!("窗口销毁失败: {e:?}");
                    return false;
                }
                self.update_window_state(window_type, WindowState::NotExist);
                true
            }
            None => {
                self.update_window_state(window_type, WindowState::NotExist);
                true
            }
        }
    }

    /// 切换窗口显示状态（托盘菜单与左键点击走这里）。
    pub fn toggle_window(&self, window_type: WindowType) -> WindowOperationResult {
        let current_state = self.get_cached_window_state(window_type);
        // 主窗口的显隐要同步托盘菜单文案
        let update_tray = |visible: bool| {
            if matches!(window_type, WindowType::Main) {
                update_menu_visible(visible);
            }
        };

        let result = match current_state {
            WindowState::NotExist => match self.create_window_inner(window_type, None) {
                Ok(_) => {
                    update_tray(true);
                    WindowOperationResult::Created
                }
                Err(e) => {
                    log::warn!("创建窗口失败: {e:?}");
                    WindowOperationResult::Failed
                }
            },
            WindowState::VisibleFocused => {
                update_tray(false);
                self.close_window(window_type)
            }
            WindowState::Minimized | WindowState::Hidden => match self.get_window(window_type) {
                Some(window) => {
                    update_tray(true);
                    self.activate_window(&window, window_type)
                }
                None => WindowOperationResult::Failed,
            },
        };

        if matches!(
            result,
            WindowOperationResult::Created | WindowOperationResult::Shown
        ) {
            self.update_window_state(window_type, WindowState::VisibleFocused);
        }
        result
    }

    /// 最小化窗口。
    pub fn minimized_window(&self, window_type: WindowType) -> bool {
        let Some(window) = self.get_window(window_type) else {
            return false;
        };
        if window.is_minimized().unwrap_or(false) {
            return true;
        }
        if let Err(e) = window.minimize() {
            log::warn!("窗口最小化失败: {e:?}");
            return false;
        }
        self.update_window_state(window_type, WindowState::Minimized);
        true
    }

    /// 是否所有窗口都已关闭（隐藏或不存在）——轻量模式的判定入口。
    pub fn are_all_windows_closed(&self) -> bool {
        for window_type in &WindowType::all() {
            match self.get_cached_window_state(*window_type) {
                WindowState::VisibleFocused | WindowState::Minimized => return false,
                WindowState::Hidden | WindowState::NotExist => {}
            }
        }
        true
    }
}
