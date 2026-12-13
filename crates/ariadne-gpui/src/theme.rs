//! 设计刻度与语义色：字面值全部照抄 web 版 `src/shared/styles/tokens.css` 与
//! `palette.css`（暗·暖一档）。gpui 版界面与 web 版同一约束——不写零散数值，
//! 一律从这里取。列成常量而不是函数参数，为的是 grep 得到「这个尺寸谁在用」。

// 刻度是全集（web 版六档字号/三档行高/四档圆角/四档底色一次搬齐），
// spike 阶段只用到其中几档，缺档由壳逐项启用——这是移植完整性，不是死代码。
#![allow(dead_code)]

use gpui::{px, rgba, App, Hsla, Pixels, WindowAppearance};
use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode};

// ---- 字号（tokens.css --fs-*）：六档 ----
pub const FS_XS: f32 = 11.0; // 角标、计数
pub const FS_SM: f32 = 12.0; // 次要说明、标签
pub const FS_MD: f32 = 13.0; // 列表项、控件
pub const FS_BASE: f32 = 14.0; // 正文（= body 默认）
pub const FS_LG: f32 = 16.0; // 卡片标题、区块标题
pub const FS_XL: f32 = 20.0; // 页面级标题

/// 字号取整成 Pixels 的便捷写法（`fs(FS_BASE)` 而不是 `px(FS_BASE)` 到处散）。
pub fn fs(scale: f32) -> Pixels {
    px(scale)
}

// ---- 行高（tokens.css --lh-*）----
pub const LH_TIGHT: f32 = 1.3;
pub const LH_BASE: f32 = 1.6;
pub const LH_LOOSE: f32 = 1.8; // 中文正文偏紧会黏成一片

// ---- 圆角（tokens.css --radius-*）----
pub const RADIUS_XS: f32 = 2.0; // 细条 / 进度条 / 拖拽落点
pub const RADIUS_SM: f32 = 4.0;
pub const RADIUS_MD: f32 = 6.0;
pub const RADIUS_LG: f32 = 10.0;

/// 语义色一档（palette.css「暗 × 暖」）。四档底色的层级关系与 web 版一致：
/// `bg`（工作区底）< `bg_soft`（抬起的面）< `bg_raised`（浮层），`bg_hover` 只做悬停。
#[derive(Clone, Copy)]
pub struct Palette {
    pub fg: Hsla,
    pub fg_dim: Hsla,
    pub fg_faint: Hsla,
    pub line: Hsla,
    pub accent: Hsla,
    pub ok: Hsla,
    pub info: Hsla,
    pub warning: Hsla,
    pub error: Hsla,
    pub bg: Hsla,
    pub bg_soft: Hsla,
    pub bg_raised: Hsla,
    pub bg_hover: Hsla,
}

/// 暗 × 暖（palette.css 默认暗档的字面移植；透明度按 0–255 舍入到字节）。
pub fn dark_warm() -> Palette {
    Palette {
        fg: rgba(0xFFF7ECDB).into(),       // rgba(255,247,236,0.86)
        fg_dim: rgba(0xFFF7EC8C).into(),   // rgba(255,247,236,0.55)
        fg_faint: rgba(0xFFF7EC57).into(), // rgba(255,247,236,0.34)
        line: rgba(0xFFF0DC2E).into(),     // rgba(255,240,220,0.18)
        accent: rgba(0xE08A5AFF).into(),
        ok: rgba(0x6FC493FF).into(),
        info: rgba(0x79B8D8FF).into(),
        warning: rgba(0xE0B16AFF).into(),
        error: rgba(0xE58A8FFF).into(),
        bg: rgba(0x191512FF).into(),
        bg_soft: rgba(0x211C18FF).into(),
        bg_raised: rgba(0x29231EFF).into(),
        bg_hover: rgba(0xFFF5E614).into(), // rgba(255,245,230,0.08)
    }
}

/// 明 × 暖（palette.css 第一档的字面移植）——web 版跟随系统明暗，浅色是默认桌面态。
pub fn light_warm() -> Palette {
    Palette {
        fg: rgba(0x2B2722FF).into(),
        fg_dim: rgba(0x6D6458FF).into(),
        fg_faint: rgba(0x9B9184FF).into(),
        line: rgba(0xDED4C4FF).into(),
        accent: rgba(0xA9502BFF).into(),
        ok: rgba(0x2F7D52FF).into(),
        info: rgba(0x2C6E93FF).into(),
        warning: rgba(0x9A6A12FF).into(),
        error: rgba(0xB23A45FF).into(),
        bg: rgba(0xF6F1E7FF).into(),
        bg_soft: rgba(0xFFFDF8FF).into(),
        bg_raised: rgba(0xFFFEFBFF).into(),
        bg_hover: rgba(0xEDE5D8FF).into(),
    }
}

/// 按当前明暗取色板（视图统一走这里，别直接点名某一档）。
pub fn palette(is_dark: bool) -> Palette {
    if is_dark {
        dark_warm()
    } else {
        light_warm()
    }
}

/// 外观偏好：跟随系统 / 浅色 / 深色（设置页三选一，落盘后重启保留）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeChoice {
    System,
    Light,
    Dark,
}

impl ThemeChoice {
    /// 设置页按此顺序排列。
    pub const ALL: [ThemeChoice; 3] = [ThemeChoice::System, ThemeChoice::Light, ThemeChoice::Dark];

    /// 界面文案。
    pub fn label(self) -> &'static str {
        match self {
            ThemeChoice::System => "跟随系统",
            ThemeChoice::Light => "浅色",
            ThemeChoice::Dark => "深色",
        }
    }

    /// 落盘值（也是配置文件里的词）。
    pub fn as_str(self) -> &'static str {
        match self {
            ThemeChoice::System => "system",
            ThemeChoice::Light => "light",
            ThemeChoice::Dark => "dark",
        }
    }

    /// 从落盘值解析；不认识的值回落「跟随系统」（偏好文件写坏不该拦启动）。
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "light" => ThemeChoice::Light,
            "dark" => ThemeChoice::Dark,
            _ => ThemeChoice::System,
        }
    }

    /// 实际主题：跟随系统时看窗口外观。
    pub fn mode(self, appearance: WindowAppearance) -> ThemeMode {
        match self {
            ThemeChoice::System => appearance.into(),
            ThemeChoice::Light => ThemeMode::Light,
            ThemeChoice::Dark => ThemeMode::Dark,
        }
    }
}

/// 把本应用的刻度与色板压到当前主题上。
///
/// `Theme::change` 会先加载组件库整套语义 token，必须在其后调用本函数；
/// 启动装配与设置页切换主题共用这一处，避免两套口径。
pub fn apply(cx: &mut App) {
    let pal = palette(cx.theme().is_dark());
    Theme::update(cx, |theme| {
        theme.font_size = fs(FS_BASE);
        theme.mono_font_size = fs(FS_MD);
        theme.radius = fs(RADIUS_MD);
        theme.radius_lg = fs(RADIUS_LG);
        theme.colors.background = pal.bg;
        theme.colors.foreground = pal.fg;
        theme.colors.primary = pal.accent;
        theme.colors.border = pal.line;
        // 侧栏与主区同一底色系，别一半中性灰一半暖（视觉断层）。
        theme.colors.sidebar = pal.bg;
    });
}

#[cfg(test)]
mod tests {
    use super::ThemeChoice;
    use gpui::WindowAppearance;
    use gpui_kit::component::ThemeMode;

    #[test]
    fn parse_known_and_unknown_values() {
        assert_eq!(ThemeChoice::parse("system"), ThemeChoice::System);
        assert_eq!(ThemeChoice::parse(" Light "), ThemeChoice::Light);
        assert_eq!(ThemeChoice::parse("DARK"), ThemeChoice::Dark);
        assert_eq!(ThemeChoice::parse("solarized"), ThemeChoice::System);
        assert_eq!(ThemeChoice::parse(""), ThemeChoice::System);
    }

    #[test]
    fn mode_follows_system_only_for_system_choice() {
        assert_eq!(
            ThemeChoice::System.mode(WindowAppearance::Dark),
            ThemeMode::Dark
        );
        assert_eq!(
            ThemeChoice::System.mode(WindowAppearance::Light),
            ThemeMode::Light
        );
        assert_eq!(
            ThemeChoice::Dark.mode(WindowAppearance::Light),
            ThemeMode::Dark,
            "固定深色不被系统浅色覆盖"
        );
        assert_eq!(
            ThemeChoice::Light.mode(WindowAppearance::Dark),
            ThemeMode::Light
        );
    }

    #[test]
    fn labels_and_storage_values_round_trip() {
        for choice in ThemeChoice::ALL {
            assert_eq!(ThemeChoice::parse(choice.as_str()), choice);
            assert!(!choice.label().is_empty());
        }
    }
}
