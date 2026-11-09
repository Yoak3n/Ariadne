//! 设计刻度与语义色：字面值全部照抄 web 版 `src/shared/styles/tokens.css` 与
//! `palette.css`（暗·暖一档）。gpui 版界面与 web 版同一约束——不写零散数值，
//! 一律从这里取。列成常量而不是函数参数，为的是 grep 得到「这个尺寸谁在用」。

// 刻度是全集（web 版六档字号/三档行高/四档圆角/四档底色一次搬齐），
// spike 阶段只用到其中几档，缺档由壳逐项启用——这是移植完整性，不是死代码。
#![allow(dead_code)]

use gpui::{px, rgba, Hsla, Pixels};

// ---- 字号（tokens.css --fs-*）：六档 ----
pub(crate) const FS_XS: f32 = 11.0; // 角标、计数
pub(crate) const FS_SM: f32 = 12.0; // 次要说明、标签
pub(crate) const FS_MD: f32 = 13.0; // 列表项、控件
pub(crate) const FS_BASE: f32 = 14.0; // 正文（= body 默认）
pub(crate) const FS_LG: f32 = 16.0; // 卡片标题、区块标题
pub(crate) const FS_XL: f32 = 20.0; // 页面级标题

/// 字号取整成 Pixels 的便捷写法（`fs(FS_BASE)` 而不是 `px(FS_BASE)` 到处散）。
pub(crate) fn fs(scale: f32) -> Pixels {
    px(scale)
}

// ---- 行高（tokens.css --lh-*）----
pub(crate) const LH_TIGHT: f32 = 1.3;
pub(crate) const LH_BASE: f32 = 1.6;
pub(crate) const LH_LOOSE: f32 = 1.8; // 中文正文偏紧会黏成一片

// ---- 圆角（tokens.css --radius-*）----
pub(crate) const RADIUS_XS: f32 = 2.0; // 细条 / 进度条 / 拖拽落点
pub(crate) const RADIUS_SM: f32 = 4.0;
pub(crate) const RADIUS_MD: f32 = 6.0;
pub(crate) const RADIUS_LG: f32 = 10.0;

/// 语义色一档（palette.css「暗 × 暖」）。四档底色的层级关系与 web 版一致：
/// `bg`（工作区底）< `bg_soft`（抬起的面）< `bg_raised`（浮层），`bg_hover` 只做悬停。
#[derive(Clone, Copy)]
pub(crate) struct Palette {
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
pub(crate) fn dark_warm() -> Palette {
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
pub(crate) fn light_warm() -> Palette {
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
pub(crate) fn palette(is_dark: bool) -> Palette {
    if is_dark {
        dark_warm()
    } else {
        light_warm()
    }
}
