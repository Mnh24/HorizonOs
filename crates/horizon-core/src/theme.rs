//! The Horizon design tokens: colours, spacing, radii and type sizes.
//!
//! Every surface in the OS reads its look from here so that the whole system
//! changes together. See `docs/DESIGN.md` for the reasoning behind the values.

use chrono::NaiveTime;
use serde::{Deserialize, Serialize};

/// An sRGB colour, 8 bits per channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// Parses `#rrggbb` (the leading `#` is optional).
    pub fn from_hex(hex: &str) -> Option<Self> {
        let hex = hex.strip_prefix('#').unwrap_or(hex);
        if hex.len() != 6 || !hex.is_ascii() {
            return None;
        }
        let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
        Some(Self(channel(0)?, channel(2)?, channel(4)?))
    }
}

/// What the user asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Light during the day, dark at night.
    #[default]
    Auto,
    Light,
    Dark,
}

impl Mode {
    pub fn next(self) -> Self {
        match self {
            Mode::Auto => Mode::Light,
            Mode::Light => Mode::Dark,
            Mode::Dark => Mode::Auto,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Mode::Auto => "Auto",
            Mode::Light => "Light",
            Mode::Dark => "Dark",
        }
    }
}

/// What is actually on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheme {
    Light,
    Dark,
}

/// When `Mode::Auto` switches. Fixed times for now; sunrise and sunset from
/// the user's location are on the roadmap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Schedule {
    pub light_from: NaiveTime,
    pub dark_from: NaiveTime,
}

impl Default for Schedule {
    fn default() -> Self {
        Self {
            light_from: NaiveTime::from_hms_opt(7, 0, 0).expect("valid time"),
            dark_from: NaiveTime::from_hms_opt(19, 0, 0).expect("valid time"),
        }
    }
}

impl Schedule {
    pub fn scheme_at(&self, now: NaiveTime) -> Scheme {
        let is_light = if self.light_from <= self.dark_from {
            now >= self.light_from && now < self.dark_from
        } else {
            // The light period wraps past midnight.
            now >= self.light_from || now < self.dark_from
        };
        if is_light {
            Scheme::Light
        } else {
            Scheme::Dark
        }
    }
}

pub fn resolve(mode: Mode, schedule: &Schedule, now: NaiveTime) -> Scheme {
    match mode {
        Mode::Light => Scheme::Light,
        Mode::Dark => Scheme::Dark,
        Mode::Auto => schedule.scheme_at(now),
    }
}

/// The colours of one scheme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    /// Behind everything.
    pub background: Rgb,
    /// Panels, cards and menus.
    pub surface: Rgb,
    /// Controls that sit on a surface: tiles, inputs, hovered rows.
    pub surface_alt: Rgb,
    pub border: Rgb,
    pub text: Rgb,
    pub text_muted: Rgb,
    pub accent: Rgb,
    /// Text and icons drawn on top of `accent`.
    pub on_accent: Rgb,
    pub danger: Rgb,
    /// Top and bottom of the default wallpaper gradient.
    pub wallpaper: [Rgb; 3],
}

pub const LIGHT: Palette = Palette {
    background: Rgb(0xF4, 0xF5, 0xF8),
    surface: Rgb(0xFF, 0xFF, 0xFF),
    surface_alt: Rgb(0xEC, 0xEE, 0xF3),
    border: Rgb(0xDC, 0xDF, 0xE7),
    text: Rgb(0x14, 0x17, 0x1F),
    text_muted: Rgb(0x5B, 0x62, 0x72),
    accent: Rgb(0x2F, 0x62, 0xEA),
    on_accent: Rgb(0xFF, 0xFF, 0xFF),
    danger: Rgb(0xD1, 0x3B, 0x3B),
    wallpaper: [
        Rgb(0x8F, 0xB8, 0xF2),
        Rgb(0xD9, 0xD3, 0xEE),
        Rgb(0xFF, 0xD9, 0xB8),
    ],
};

pub const DARK: Palette = Palette {
    background: Rgb(0x0F, 0x11, 0x16),
    surface: Rgb(0x1A, 0x1D, 0x25),
    surface_alt: Rgb(0x26, 0x2A, 0x36),
    border: Rgb(0x30, 0x35, 0x44),
    text: Rgb(0xEC, 0xEE, 0xF3),
    text_muted: Rgb(0x9A, 0xA2, 0xB4),
    accent: Rgb(0x7A, 0xA2, 0xFF),
    on_accent: Rgb(0x0B, 0x12, 0x26),
    danger: Rgb(0xFF, 0x7B, 0x7B),
    wallpaper: [
        Rgb(0x0B, 0x10, 0x26),
        Rgb(0x2A, 0x22, 0x4D),
        Rgb(0x7A, 0x3F, 0x4E),
    ],
};

impl Scheme {
    pub fn palette(self) -> Palette {
        match self {
            Scheme::Light => LIGHT,
            Scheme::Dark => DARK,
        }
    }
}

/// Spacing scale, in logical pixels. Use these instead of ad-hoc numbers.
pub mod space {
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 8.0;
    pub const MD: f32 = 12.0;
    pub const LG: f32 = 16.0;
    pub const XL: f32 = 24.0;
}

/// Corner radii, in logical pixels.
pub mod radius {
    pub const CONTROL: f32 = 10.0;
    pub const PANEL: f32 = 18.0;
    pub const PILL: f32 = 999.0;
}

/// Type sizes, in logical pixels.
pub mod type_size {
    pub const CAPTION: f32 = 12.0;
    pub const BODY: f32 = 14.0;
    pub const TITLE: f32 = 18.0;
    pub const DISPLAY: f32 = 28.0;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(h: u32, m: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(h, m, 0).unwrap()
    }

    #[test]
    fn auto_follows_the_schedule() {
        let s = Schedule::default();
        assert_eq!(resolve(Mode::Auto, &s, at(6, 59)), Scheme::Dark);
        assert_eq!(resolve(Mode::Auto, &s, at(7, 0)), Scheme::Light);
        assert_eq!(resolve(Mode::Auto, &s, at(18, 59)), Scheme::Light);
        assert_eq!(resolve(Mode::Auto, &s, at(19, 0)), Scheme::Dark);
    }

    #[test]
    fn explicit_modes_ignore_the_clock() {
        let s = Schedule::default();
        assert_eq!(resolve(Mode::Light, &s, at(23, 0)), Scheme::Light);
        assert_eq!(resolve(Mode::Dark, &s, at(12, 0)), Scheme::Dark);
    }

    #[test]
    fn schedule_can_wrap_past_midnight() {
        let s = Schedule {
            light_from: at(20, 0),
            dark_from: at(4, 0),
        };
        assert_eq!(s.scheme_at(at(23, 0)), Scheme::Light);
        assert_eq!(s.scheme_at(at(3, 0)), Scheme::Light);
        assert_eq!(s.scheme_at(at(12, 0)), Scheme::Dark);
    }

    #[test]
    fn hex_parsing() {
        assert_eq!(Rgb::from_hex("#2F62EA"), Some(Rgb(0x2F, 0x62, 0xEA)));
        assert_eq!(Rgb::from_hex("2f62ea"), Some(Rgb(0x2F, 0x62, 0xEA)));
        assert_eq!(Rgb::from_hex("#fff"), None);
        assert_eq!(Rgb::from_hex("#zzzzzz"), None);
        assert_eq!(Rgb::from_hex("#ééé"), None);
    }
}
