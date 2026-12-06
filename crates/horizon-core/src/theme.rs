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
#[derive(Debug, Clone, Copy, PartialEq)]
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
    pub glass: Glass,
}

/// The see-through "glass" look of panels (see `docs/DESIGN.md`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glass {
    /// The colour of the glass.
    pub tint: Rgb,
    /// How much the glass hides what is behind it, 0 (clear) to 1 (solid),
    /// for menus and panels.
    pub opacity: f32,
    /// The same for the taskbar, which holds less text.
    pub bar_opacity: f32,
    /// The same two when the compositor blurs what is behind the glass
    /// (frosted glass): blur hides detail, so the glass can be clearer.
    pub frosted_opacity: f32,
    pub frosted_bar_opacity: f32,
    /// The thin bright line around the glass, and how strong it is.
    pub edge: Rgb,
    pub edge_opacity: f32,
    /// How much lighter the glass is at its top edge (0 to 1).
    pub sheen: f32,
}

impl Palette {
    /// The palette for frosted glass, when the compositor blurs behind it.
    pub fn frosted(self) -> Self {
        let glass = self.glass;
        Self {
            glass: Glass {
                opacity: glass.frosted_opacity,
                bar_opacity: glass.frosted_bar_opacity,
                ..glass
            },
            ..self
        }
    }

    /// Clearer glass for the Premium visual mode, on computers whose
    /// graphics blur well.
    pub fn premium(self) -> Self {
        let glass = self.glass;
        Self {
            glass: Glass {
                opacity: glass.opacity - 0.1,
                bar_opacity: glass.bar_opacity - 0.14,
                frosted_opacity: glass.frosted_opacity - 0.14,
                frosted_bar_opacity: glass.frosted_bar_opacity - 0.16,
                edge_opacity: (glass.edge_opacity * 1.3).min(1.0),
                ..glass
            },
            ..self
        }
    }

    /// The palette with another accent colour (Settings > Personalisation).
    pub fn with_accent(self, name: &str, dark: bool) -> Self {
        match ACCENTS.iter().find(|a| a.0 == name) {
            Some(&(_, _, light_rgb, dark_rgb)) => Self {
                accent: if dark { dark_rgb } else { light_rgb },
                ..self
            },
            None => self,
        }
    }

    /// The same palette with the glass made solid, for when the user turns
    /// glass effects off.
    pub fn solid(self) -> Self {
        Self {
            glass: Glass {
                tint: self.surface,
                opacity: 1.0,
                bar_opacity: 1.0,
                frosted_opacity: 1.0,
                frosted_bar_opacity: 1.0,
                edge: self.border,
                edge_opacity: 1.0,
                sheen: 0.0,
            },
            ..self
        }
    }
}

/// Accent colours: (id, name, on light, on dark). Each is dark enough on
/// light backgrounds, and light enough on dark ones, for readable text.
pub const ACCENTS: [(&str, &str, Rgb, Rgb); 8] = [
    ("blue", "Blue", Rgb(0x2F, 0x62, 0xEA), Rgb(0x7A, 0xA2, 0xFF)),
    ("teal", "Teal", Rgb(0x00, 0x7C, 0x80), Rgb(0x4F, 0xD1, 0xCF)),
    ("green", "Green", Rgb(0x10, 0x7C, 0x41), Rgb(0x6C, 0xD9, 0x8E)),
    ("purple", "Purple", Rgb(0x6B, 0x3F, 0xD4), Rgb(0xB3, 0x9B, 0xFF)),
    ("pink", "Pink", Rgb(0xC0, 0x2C, 0x7A), Rgb(0xFF, 0x8F, 0xC8)),
    ("orange", "Orange", Rgb(0xC2, 0x4E, 0x00), Rgb(0xFF, 0xA8, 0x5C)),
    ("red", "Red", Rgb(0xC4, 0x2B, 0x1C), Rgb(0xFF, 0x86, 0x7A)),
    (
        "graphite",
        "Graphite",
        Rgb(0x4A, 0x52, 0x63),
        Rgb(0xB4, 0xBC, 0xCC),
    ),
];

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
    glass: Glass {
        tint: Rgb(0xF7, 0xF8, 0xFB),
        // High enough that windows behind a menu do not show through as
        // clutter: without blur, only the wallpaper should read as glass.
        opacity: 0.94,
        bar_opacity: 0.78,
        frosted_opacity: 0.78,
        frosted_bar_opacity: 0.66,
        edge: Rgb(0xFF, 0xFF, 0xFF),
        edge_opacity: 0.75,
        sheen: 0.6,
    },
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
    glass: Glass {
        tint: Rgb(0x1B, 0x1F, 0x2A),
        // High enough that windows behind a menu do not show through as
        // clutter: without blur, only the wallpaper should read as glass.
        opacity: 0.94,
        bar_opacity: 0.8,
        frosted_opacity: 0.78,
        frosted_bar_opacity: 0.66,
        edge: Rgb(0xFF, 0xFF, 0xFF),
        edge_opacity: 0.16,
        sheen: 0.06,
    },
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

/// Relative luminance (WCAG 2) of a colour given as 0-1 channels.
fn luminance([r, g, b]: [f32; 3]) -> f32 {
    let linear = |c: f32| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

/// The contrast ratio (WCAG 2) between two colours: 1 to 21.
pub fn contrast(a: [f32; 3], b: [f32; 3]) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// The colour of glass `tint` at `opacity` over `behind`.
pub fn over(tint: Rgb, opacity: f32, behind: [f32; 3]) -> [f32; 3] {
    let tint = [tint.0, tint.1, tint.2].map(|c| c as f32 / 255.0);
    [0, 1, 2].map(|i| tint[i] * opacity + behind[i] * (1.0 - opacity))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(c: Rgb) -> [f32; 3] {
        [c.0, c.1, c.2].map(|v| v as f32 / 255.0)
    }

    /// Text on glass must stay readable whatever is behind it, even pure
    /// white or pure black: at least 4.5:1, the WCAG level for normal text.
    #[test]
    fn text_on_glass_is_readable_over_anything() {
        for (name, p) in [("light", LIGHT), ("dark", DARK)] {
            for behind in [[0.0; 3], [1.0; 3]] {
                let panel = over(p.glass.tint, p.glass.opacity, behind);
                for (role, text) in [("text", p.text), ("muted text", p.text_muted)] {
                    let ratio = contrast(rgb(text), panel);
                    assert!(ratio >= 4.5, "{name} {role} on panel over {behind:?}: {ratio:.2}");
                }
                // The taskbar's own text (the clock) uses the main text colour.
                let bar = over(p.glass.tint, p.glass.bar_opacity, behind);
                let ratio = contrast(rgb(p.text), bar);
                assert!(ratio >= 4.5, "{name} text on taskbar over {behind:?}: {ratio:.2}");
            }
        }
    }

    /// Frosted glass: the blur removes detail, so the glass is clearer. Main
    /// text keeps 4.5:1 and grey hint text 3:1 (the level for secondary and
    /// large text) even over pure white or pure black.
    #[test]
    fn text_on_frosted_glass_is_readable_over_anything() {
        for (name, p) in [("light", LIGHT.frosted()), ("dark", DARK.frosted())] {
            for behind in [[0.0; 3], [1.0; 3]] {
                let panel = over(p.glass.tint, p.glass.opacity, behind);
                let ratio = contrast(rgb(p.text), panel);
                assert!(
                    ratio >= 4.5,
                    "{name} text on frosted panel over {behind:?}: {ratio:.2}"
                );
                let ratio = contrast(rgb(p.text_muted), panel);
                assert!(
                    ratio >= 3.0,
                    "{name} muted text on frosted panel over {behind:?}: {ratio:.2}"
                );
                let bar = over(p.glass.tint, p.glass.bar_opacity, behind);
                let ratio = contrast(rgb(p.text), bar);
                assert!(
                    ratio >= 4.5,
                    "{name} text on frosted taskbar over {behind:?}: {ratio:.2}"
                );
            }
        }
    }

    #[test]
    fn solid_glass_hides_everything() {
        let solid = DARK.solid().glass;
        assert_eq!(solid.opacity, 1.0);
        assert_eq!(solid.tint, DARK.surface);
        assert_eq!(contrast([1.0; 3], [0.0; 3]).round(), 21.0);
    }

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
