//! The look shared by HorizonOS apps (Update, Settings, Files, ...): a glass
//! window in the light or dark theme, cards, buttons and fields, and helpers
//! to run slow work off the interface thread.
//!
//! Every app opens with [`app`], picks colours with [`palette`] and draws its
//! window inside [`window`].

use chrono::Local;
use horizon_core::config::Config;
use horizon_core::theme::{self, radius, space, type_size, Palette, Rgb, Scheme};
use iced::widget::{button, container, text, text_input};
use iced::{border, Background, Border, Color, Element, Fill, Font, Task, Theme};

pub use horizon_core::theme::{radius as corner, space as gap_size, type_size as size};

pub const MEDIUM: Font = Font {
    weight: iced::font::Weight::Medium,
    ..Font::with_name("Inter")
};

/// The accent colour from the settings, kept for [`palette`].
static ACCENT: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

fn remember_accent(config: &Config) {
    if let Ok(mut accent) = ACCENT.lock() {
        accent.clone_from(&config.appearance.accent);
    }
}

/// The user's settings, or the defaults when there are none yet.
pub fn load_config() -> Config {
    let config = Config::default_path()
        .and_then(|path| Config::load(&path).ok())
        .unwrap_or_default();
    remember_accent(&config);
    config
}

/// Changes one setting. The file is read again first so that settings other
/// programs saved in the meantime are kept.
pub fn save_config(change: impl FnOnce(&mut Config)) -> Result<(), String> {
    let path = Config::default_path().ok_or("no home folder to save settings in")?;
    let mut config = Config::load(&path).unwrap_or_default();
    change(&mut config);
    remember_accent(&config);
    config
        .save(&path)
        .map_err(|problem| format!("Not saved: {problem}"))
}

/// Light or dark right now, from the user's settings.
pub fn scheme(config: &Config) -> Scheme {
    let appearance = &config.appearance;
    theme::resolve(appearance.mode, &appearance.schedule, Local::now().time())
}

/// The colours to draw with: glass when the user has it on, frosted when the
/// compositor blurs behind it.
pub fn palette(scheme: Scheme, glass: bool) -> Palette {
    let accent = ACCENT.lock().map(|a| a.clone()).unwrap_or_default();
    let base = scheme.palette().with_accent(&accent, scheme == Scheme::Dark);
    if !glass {
        base.solid()
    } else if frosted() {
        base.frosted()
    } else {
        base
    }
}

/// True when the compositor blurs what is behind glass (horizon-comp sets
/// `HORIZON_FROSTED=1` and leaves a marker file).
pub fn frosted() -> bool {
    std::env::var("HORIZON_FROSTED").as_deref() == Ok("1")
        || std::env::var_os("XDG_RUNTIME_DIR")
            .is_some_and(|dir| std::path::Path::new(&dir).join("horizon-frosted").exists())
}

/// Runs an app window with the HorizonOS look: Inter, a see-through window
/// for the glass, and the given size.
pub fn app<State: 'static, Message: Send + std::fmt::Debug + 'static>(
    title: &'static str,
    size: (f32, f32),
    boot: impl Fn() -> (State, Task<Message>) + 'static,
    update: impl Fn(&mut State, Message) -> Task<Message> + 'static,
    view: impl for<'a> Fn(&'a State) -> Element<'a, Message> + 'static,
    theme_of: impl Fn(&State) -> Theme + 'static,
) -> iced::Result {
    // Settings > Accessibility > Text size.
    let scale = load_config().appearance.text_size.clamp(1.0, 2.0);
    iced::application(boot, update, view)
        .title(title)
        .scale_factor(move |_| scale)
        .theme(theme_of)
        .default_font(Font::with_name("Inter"))
        .window_size(size)
        .transparent(true)
        .style(|_, _| iced::theme::Style {
            background_color: Color::TRANSPARENT,
            text_color: Color::BLACK,
        })
        .antialiasing(true)
        .run()
}

/// The whole window: glass behind `content`.
pub fn window<'a, M: 'a>(p: Palette, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    container(content)
        .width(Fill)
        .height(Fill)
        .style(move |_| container::Style {
            text_color: Some(color(p.text)),
            background: Some(glass_fill(p)),
            ..container::Style::default()
        })
        .into()
}

pub fn color(rgb: Rgb) -> Color {
    Color::from_rgb8(rgb.0, rgb.1, rgb.2)
}

pub fn mix(a: Rgb, b: Rgb, t: f32) -> Color {
    let (a, b) = (color(a), color(b));
    Color::from_rgb(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
    )
}

/// The window's glass: the tint, lighter at the top-left, see-through.
pub fn glass_fill(p: Palette) -> Background {
    let g = p.glass;
    if g.opacity >= 1.0 {
        return color(p.background).into();
    }
    let with = |c: Color| Color { a: g.opacity, ..c };
    let sheen = iced::gradient::Linear::new(iced::Radians(2.4))
        .add_stop(0.0, with(mix(g.tint, Rgb(0xFF, 0xFF, 0xFF), g.sheen * 0.5)))
        .add_stop(0.4, with(color(g.tint)))
        .add_stop(1.0, with(color(g.tint)));
    Background::Gradient(sheen.into())
}

/// A colour for something drawn on the glass: a little more solid.
pub fn on_glass(p: Palette, rgb: Rgb) -> Color {
    if p.glass.opacity < 1.0 {
        Color { a: 0.8, ..color(rgb) }
    } else {
        color(rgb)
    }
}

pub fn card(p: Palette) -> container::Style {
    container::Style {
        background: Some(on_glass(p, p.surface).into()),
        border: Border {
            color: color(p.border),
            width: 1.0,
            radius: radius::CONTROL.into(),
        },
        ..container::Style::default()
    }
}

/// A plain button: a card that reacts to the pointer.
pub fn card_button(p: Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let background = match status {
            button::Status::Hovered | button::Status::Pressed => mix(p.surface, p.text, 0.06),
            button::Status::Disabled => Color {
                a: 0.5,
                ..on_glass(p, p.surface)
            },
            _ => on_glass(p, p.surface),
        };
        button::Style {
            background: Some(Background::Color(background)),
            text_color: color(if status == button::Status::Disabled {
                p.text_muted
            } else {
                p.text
            }),
            border: Border {
                color: color(p.border),
                width: 1.0,
                radius: radius::CONTROL.into(),
            },
            ..button::Style::default()
        }
    }
}

/// The main action of a window, in the accent colour.
pub fn accent_button(p: Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let background = match status {
            button::Status::Hovered | button::Status::Pressed => mix(p.accent, p.on_accent, 0.12),
            button::Status::Disabled => Color {
                a: 0.45,
                ..color(p.accent)
            },
            _ => color(p.accent),
        };
        button::Style {
            background: Some(Background::Color(background)),
            text_color: color(p.on_accent),
            border: border::rounded(radius::CONTROL),
            ..button::Style::default()
        }
    }
}

/// A row in a list: no background until hovered or `selected`.
pub fn list_button(p: Palette, selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let background = match status {
            button::Status::Pressed => Some(Color {
                a: 0.14,
                ..color(p.text)
            }),
            button::Status::Hovered => Some(Color {
                a: 0.08,
                ..color(p.text)
            }),
            _ if selected => Some(Color {
                a: 0.1,
                ..color(p.accent)
            }),
            _ => None,
        };
        button::Style {
            background: background.map(Background::Color),
            text_color: color(p.text),
            border: border::rounded(radius::CONTROL),
            ..button::Style::default()
        }
    }
}

pub fn field(p: Palette) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_, status| {
        let focused = matches!(status, text_input::Status::Focused { .. });
        text_input::Style {
            background: Background::Color(on_glass(p, p.surface)),
            border: Border {
                color: color(if focused { p.accent } else { p.border }),
                width: if focused { 2.0 } else { 1.0 },
                radius: radius::CONTROL.into(),
            },
            icon: color(p.text_muted),
            placeholder: color(p.text_muted),
            value: color(p.text),
            selection: Color {
                a: 0.3,
                ..color(p.accent)
            },
        }
    }
}

/// A big title at the top of a window or page.
pub fn title<'a, M: 'a>(label: impl text::IntoFragment<'a>) -> Element<'a, M> {
    text(label).size(type_size::TITLE + 6.0).font(MEDIUM).into()
}

/// A heading inside a page.
pub fn heading<'a, M: 'a>(label: impl text::IntoFragment<'a>) -> Element<'a, M> {
    text(label).size(type_size::TITLE).font(MEDIUM).into()
}

/// Small grey text under something.
pub fn note<'a, M: 'a>(p: Palette, label: impl text::IntoFragment<'a>) -> Element<'a, M> {
    text(label)
        .size(type_size::CAPTION + 1.0)
        .color(color(p.text_muted))
        .into()
}

/// Red text that says what went wrong.
pub fn problem<'a, M: 'a>(p: Palette, label: impl text::IntoFragment<'a>) -> Element<'a, M> {
    text(label)
        .size(type_size::CAPTION + 1.0)
        .color(color(p.danger))
        .into()
}

pub fn primary<'a, M: Clone + 'a>(p: Palette, label: &'a str, message: Option<M>) -> Element<'a, M> {
    button(text(label).size(type_size::BODY))
        .padding([space::SM, space::LG])
        .style(accent_button(p))
        .on_press_maybe(message)
        .into()
}

pub fn secondary<'a, M: Clone + 'a>(p: Palette, label: &'a str, message: Option<M>) -> Element<'a, M> {
    button(text(label).size(type_size::BODY))
        .padding([space::SM, space::LG])
        .style(card_button(p))
        .on_press_maybe(message)
        .into()
}

/// The iced theme for `scheme`, with the HorizonOS colours.
pub fn iced_theme(scheme: Scheme) -> Theme {
    let accent = ACCENT.lock().map(|a| a.clone()).unwrap_or_default();
    let p = scheme.palette().with_accent(&accent, scheme == Scheme::Dark);
    let base = match scheme {
        Scheme::Light => Theme::Light,
        Scheme::Dark => Theme::Dark,
    };
    Theme::custom(
        "Horizon",
        iced::theme::Palette {
            background: color(p.background),
            text: color(p.text),
            primary: color(p.accent),
            danger: color(p.danger),
            ..base.palette()
        },
    )
}

/// Runs `work` on its own thread and delivers its result as a message, so
/// the window never freezes.
pub fn background<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Task<T> {
    let (sender, receiver) = iced::futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        let _ = sender.send(work());
    });
    Task::future(async move { receiver.await.ok() }).and_then(Task::done)
}

/// Runs `work` on its own thread; it can send any number of updates through
/// the function it is given (for progress), and each becomes a message.
pub fn background_stream<T: Send + 'static>(work: impl FnOnce(&dyn Fn(T)) + Send + 'static) -> Task<T> {
    let (sender, receiver) = iced::futures::channel::mpsc::unbounded();
    std::thread::spawn(move || {
        work(&|item| {
            let _ = sender.unbounded_send(item);
        });
    });
    Task::run(receiver, |item| item)
}

/// Starts a program without waiting for it.
pub fn spawn(command: &[&str]) -> Result<(), String> {
    let (program, args) = command.split_first().ok_or("nothing to start")?;
    std::process::Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(drop)
        .map_err(|problem| format!("Could not start {program}: {problem}"))
}

pub use horizon_core::human_size;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_naturally() {
        assert_eq!(human_size(512), "512 bytes");
        assert_eq!(human_size(14_200_000), "14 MB");
        assert_eq!(human_size(1_946_615_808), "1.9 GB");
    }

    #[test]
    fn spawn_reports_missing_programs() {
        assert!(spawn(&["horizon-no-such-program"]).is_err());
    }
}
