//! Turns the Horizon design tokens into iced styles.

use horizon_core::theme::{radius, Palette, Rgb};
use iced::widget::{button, container, slider, text_input};
use iced::{border, gradient, Background, Border, Color, Radians};

pub fn color(rgb: Rgb) -> Color {
    Color::from_rgb8(rgb.0, rgb.1, rgb.2)
}

pub fn alpha(rgb: Rgb, a: f32) -> Color {
    Color { a, ..color(rgb) }
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Color {
    let (a, b) = (color(a), color(b));
    Color::from_rgb(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
    )
}

/// The default wallpaper: a sky that fades into a warm glow at the horizon.
pub fn wallpaper(p: Palette) -> container::Style {
    let [top, middle, bottom] = p.wallpaper;
    let sky = gradient::Linear::new(Radians(std::f32::consts::PI))
        .add_stop(0.0, color(top))
        .add_stop(0.6, color(middle))
        .add_stop(1.0, color(bottom));
    container::Style::default().background(Background::Gradient(sky.into()))
}

/// True when the palette's glass is see-through (glass effects are on).
fn glassy(p: Palette) -> bool {
    p.glass.opacity < 1.0
}

/// The fill of a glass surface: the glass tint, lighter at the top-left
/// where light catches it, and at `opacity` so what is behind shows through.
fn glass_fill(p: Palette, opacity: f32) -> Background {
    let g = p.glass;
    if !glassy(p) {
        return color(g.tint).into();
    }
    let with = |c: Color, a: f32| Color { a, ..c };
    let shine = with(mix(g.tint, Rgb(0xFF, 0xFF, 0xFF), g.sheen * 0.5), opacity);
    let glass = with(color(g.tint), opacity);
    let sheen = gradient::Linear::new(Radians(2.4))
        .add_stop(0.0, shine)
        .add_stop(0.4, glass)
        .add_stop(1.0, glass);
    Background::Gradient(sheen.into())
}

/// The thin bright line around glass: light catching the edge.
fn glass_edge(p: Palette, corner: f32) -> Border {
    Border {
        color: alpha(p.glass.edge, p.glass.edge_opacity),
        width: 1.0,
        radius: corner.into(),
    }
}

/// A control that sits on glass (a tile, the search box): more see-through
/// than the glass itself, so it reads as part of it.
fn on_glass(p: Palette, rgb: Rgb) -> Color {
    if glassy(p) {
        alpha(rgb, 0.8)
    } else {
        color(rgb)
    }
}

/// The taskbar.
pub fn chrome(p: Palette, corner: f32) -> container::Style {
    container::Style {
        text_color: Some(color(p.text)),
        background: Some(glass_fill(p, p.glass.bar_opacity)),
        border: glass_edge(p, corner),
        ..container::Style::default()
    }
}

/// The Start menu, quick settings and other things that float above the
/// desktop.
///
/// Depth comes from the bright edge rather than a blurred shadow: iced's
/// software renderer repaints shadows outside the damaged area, so they
/// darken a panel whenever something inside it changes.
pub fn panel(p: Palette) -> container::Style {
    container::Style {
        text_color: Some(color(p.text)),
        background: Some(glass_fill(p, p.glass.opacity)),
        border: glass_edge(p, radius::PANEL),
        ..container::Style::default()
    }
}

/// A notification in the list: a quiet box on the glass.
pub fn card(p: Palette) -> container::Style {
    container::Style {
        text_color: Some(color(p.text)),
        background: Some(on_glass(p, p.surface_alt).into()),
        border: border::rounded(radius::CONTROL + 2.0),
        ..container::Style::default()
    }
}

pub fn divider(p: Palette) -> container::Style {
    container::Style::default().background(on_glass(p, p.border))
}

/// The coloured square that stands in for an app icon. The hue is picked
/// from the app id so that an app always gets the same colour.
pub fn app_tile(id: &str, corner: f32) -> container::Style {
    const HUES: [Rgb; 8] = [
        Rgb(0x2F, 0x62, 0xEA),
        Rgb(0x0E, 0x9F, 0x8A),
        Rgb(0xD9, 0x6B, 0x1E),
        Rgb(0x8B, 0x4F, 0xE0),
        Rgb(0xD1, 0x3F, 0x73),
        Rgb(0x2E, 0x8F, 0x4A),
        Rgb(0x2A, 0x8F, 0xC4),
        Rgb(0x5F, 0x66, 0x7A),
    ];
    let hash = id
        .bytes()
        .fold(0usize, |h, b| h.wrapping_mul(31).wrapping_add(b as usize));
    container::Style {
        text_color: Some(Color::WHITE),
        background: Some(color(HUES[hash % HUES.len()]).into()),
        border: border::rounded(corner),
        ..container::Style::default()
    }
}

/// A button with no background until it is hovered or `selected`.
pub fn ghost(
    p: Palette,
    selected: bool,
    corner: f32,
) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| {
        let background = match status {
            button::Status::Pressed => Some(alpha(p.text, 0.14)),
            button::Status::Hovered => Some(alpha(p.text, 0.08)),
            _ if selected => Some(alpha(p.text, 0.08)),
            _ => None,
        };
        button::Style {
            background: background.map(Background::Color),
            text_color: color(p.text),
            border: border::rounded(corner),
            ..button::Style::default()
        }
    }
}

/// The search box in the taskbar. It looks like a text field but is a button
/// that opens the Start menu, where the real field is.
pub fn search_box(p: Palette) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(
                if hovered {
                    mix(p.surface_alt, p.text, 0.06)
                } else {
                    on_glass(p, p.surface_alt)
                }
                .into(),
            ),
            text_color: color(p.text_muted),
            border: border::rounded(radius::PILL),
            ..button::Style::default()
        }
    }
}

/// A quick-settings tile: filled with the accent colour when `on`.
pub fn tile(p: Palette, on: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        let background = match (on, hovered) {
            (true, false) => color(p.accent),
            (true, true) => mix(p.accent, p.on_accent, 0.12),
            (false, false) => on_glass(p, p.surface_alt),
            (false, true) => mix(p.surface_alt, p.text, 0.08),
        };
        button::Style {
            background: Some(background.into()),
            text_color: color(if on { p.on_accent } else { p.text }),
            border: border::rounded(radius::CONTROL + 4.0),
            ..button::Style::default()
        }
    }
}

/// The Start menu's search field: borderless, it blends into its panel.
pub fn search_field(p: Palette) -> impl Fn(&iced::Theme, text_input::Status) -> text_input::Style {
    move |_, _| text_input::Style {
        background: Color::TRANSPARENT.into(),
        border: Border::default(),
        icon: color(p.text_muted),
        placeholder: color(p.text_muted),
        value: color(p.text),
        selection: alpha(p.accent, 0.35),
    }
}

/// A text field on a panel, such as the Wi-Fi password.
pub fn password_field(p: Palette) -> impl Fn(&iced::Theme, text_input::Status) -> text_input::Style {
    move |_, status| text_input::Style {
        background: on_glass(p, p.surface_alt).into(),
        border: Border {
            color: if matches!(status, text_input::Status::Focused { .. }) {
                color(p.accent)
            } else {
                color(p.border)
            },
            width: 1.0,
            radius: radius::CONTROL.into(),
        },
        icon: color(p.text_muted),
        placeholder: color(p.text_muted),
        value: color(p.text),
        selection: alpha(p.accent, 0.35),
    }
}

pub fn level(p: Palette) -> impl Fn(&iced::Theme, slider::Status) -> slider::Style {
    move |_, _| slider::Style {
        rail: slider::Rail {
            backgrounds: (color(p.accent).into(), on_glass(p, p.surface_alt).into()),
            width: 6.0,
            border: border::rounded(radius::PILL),
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle { radius: 9.0 },
            background: Color::WHITE.into(),
            border_width: 1.0,
            border_color: alpha(Rgb(0, 0, 0), 0.18),
        },
    }
}
