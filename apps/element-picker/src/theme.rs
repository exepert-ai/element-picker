//! Colours. Dark by default; light when Windows is set to light mode for
//! apps (or when the settings say so).

use element_picker_uia::desktop::{Color, system_uses_light_theme};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub dark: bool,
    pub bg: Color,
    pub surface: Color,
    pub line: Color,
    pub ink: Color,
    pub muted: Color,
    pub accent: Color,
    pub accent_ink: Color,
    pub warn: Color,
    pub hover: Color,
}

pub const DARK: Theme = Theme {
    dark: true,
    bg: Color::hex(0x15171c),
    surface: Color::hex(0x1d2027),
    line: Color::hex(0x2c3039),
    ink: Color::hex(0xe8eaee),
    muted: Color::hex(0x9aa1ad),
    accent: Color::hex(0x4c8dff),
    accent_ink: Color::hex(0xffffff),
    warn: Color::hex(0xf0a43a),
    hover: Color::hex(0x262a33),
};

pub const LIGHT: Theme = Theme {
    dark: false,
    bg: Color::hex(0xf6f7f9),
    surface: Color::hex(0xffffff),
    line: Color::hex(0xdde1e7),
    ink: Color::hex(0x15171c),
    muted: Color::hex(0x5c6470),
    accent: Color::hex(0x2f6bff),
    accent_ink: Color::hex(0xffffff),
    warn: Color::hex(0xb86e00),
    hover: Color::hex(0xeceff3),
};

/// `dark`, `light`, or anything else for the system's choice.
pub fn resolve(setting: &str) -> Theme {
    match setting {
        "dark" => DARK,
        "light" => LIGHT,
        _ if system_uses_light_theme() => LIGHT,
        _ => DARK,
    }
}
