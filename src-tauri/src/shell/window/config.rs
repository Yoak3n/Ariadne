use super::schema::WindowType;
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub(super) struct WindowConfig {
    // title should change with window type, so there is no need to set it in config
    pub window_type: WindowType,
    pub inner_size: (f64, f64),
    pub min_inner_size: (f64, f64),
    pub decorations: bool,
    pub transparent: bool,
    pub skip_taskbar: bool,
    pub shadow: bool,
    pub always_on_top: bool,
    pub maximizable: bool,
    pub focused: bool,
    pub center: bool,
    pub float: bool,
}

impl WindowConfig {
    pub(super) fn new(window_type: WindowType) -> Self {
        match window_type {
            WindowType::Main => Self {
                window_type,
                // 主界面是「会话树 + 正文」并排读：800×600 时正文只剩十来个字一行。
                // 缺省给到能并排读的尺寸；最小尺寸兜住分栏不被压垮。
                inner_size: (1280.0, 840.0),
                min_inner_size: (960.0, 640.0),
                decorations: true,
                transparent: false,
                skip_taskbar: false,
                shadow: false,
                always_on_top: false,
                maximizable: true,
                focused: true,
                center: true,
                float: false,
            },
        }
    }
    pub(super) fn default_config() -> HashMap<WindowType, WindowConfig> {
        HashMap::from([(WindowType::Main, WindowConfig::new(WindowType::Main))])
    }
}
