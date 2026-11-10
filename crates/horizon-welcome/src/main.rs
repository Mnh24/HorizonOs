//! The HorizonOS Welcome window.
//!
//! Opens when the desktop starts (until the user turns that off) and from the
//! Start menu. It points to first steps and to apps worth installing that are
//! not part of the system, such as the Craft office apps.

use std::path::Path;
use std::process::{Command, Stdio};

use chrono::Local;
use horizon_core::config::Config;
use horizon_core::theme::{self, radius, space, type_size, Palette, Rgb, Scheme};
use iced::widget::{button, checkbox, column, container, row, scrollable, space as gap, text, Column, Row};
use iced::{border, Alignment, Background, Border, Color, Element, Fill, Font, Task, Theme};

const USAGE: &str = "\
horizon-welcome: the HorizonOS Welcome window

Usage: horizon-welcome [--startup]

  --startup   Used when the desktop starts: does nothing if the user has
              turned off \"Show this window when the desktop starts\"
";

const MEDIUM: Font = Font {
    weight: iced::font::Weight::Medium,
    ..Font::with_name("Inter")
};

/// An app that is not part of HorizonOS but can be installed from its website.
struct Suggestion {
    name: &'static str,
    kind: &'static str,
    summary: &'static str,
    url: &'static str,
    tile: Rgb,
}

/// The Craft office apps by ArtCraft. They are young (alpha), so they are
/// offered here rather than built into the system; LibreOffice is installed
/// for the files they cannot handle yet.
const OFFICE: [Suggestion; 3] = [
    Suggestion {
        name: "WordCraft",
        kind: "Documents",
        summary: "Write letters and reports; opens and saves Word files.",
        url: "https://github.com/storytold/wordcraft",
        tile: Rgb(0x2B, 0x5C, 0xC8),
    },
    Suggestion {
        name: "GridCraft",
        kind: "Spreadsheets",
        summary: "Tables, sums and charts; opens and saves Excel files.",
        url: "https://github.com/storytold/gridcraft",
        tile: Rgb(0x1E, 0x8A, 0x4C),
    },
    Suggestion {
        name: "DeckCraft",
        kind: "Presentations",
        summary: "Slides and slide shows; opens and saves PowerPoint files.",
        url: "https://github.com/storytold/deckcraft",
        tile: Rgb(0xD0, 0x5A, 0x2A),
    },
];

/// Something to do right away, started with a command.
struct Step {
    name: &'static str,
    summary: &'static str,
    command: &'static [&'static str],
}

const INSTALL: Step = Step {
    name: "Install HorizonOS",
    summary: "Put HorizonOS on this computer's disk.",
    command: &["foot", "--title", "Install HorizonOS", "horizon-install-window"],
};

const GAMING: Step = Step {
    name: "Set up gaming",
    summary: "Installs Steam and the graphics parts games need (about 1.5 GB, needs internet).",
    command: &["foot", "--title", "Set up gaming", "horizon-install-gaming"],
};

const STEPS: [Step; 3] = [
    Step {
        name: "Files",
        summary: "Your documents, pictures and drives.",
        command: &["thunar"],
    },
    Step {
        name: "Web browser",
        summary: "Browse the web with Firefox.",
        command: &["firefox"],
    },
    Step {
        name: "Terminal",
        summary: "Type commands, for example to update: sudo pacman -Syu",
        command: &["foot"],
    },
];

fn main() -> iced::Result {
    let mut startup = false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--startup" => startup = true,
            "-h" | "--help" => {
                print!("{USAGE}");
                return Ok(());
            }
            other => {
                eprintln!("horizon-welcome: unknown option '{other}'\n\n{USAGE}");
                std::process::exit(2);
            }
        }
    }

    let config = load_config();
    if startup && !config.welcome.show_at_startup {
        return Ok(());
    }

    iced::application(
        move || Welcome::new(config.clone()),
        Welcome::update,
        Welcome::view,
    )
    .title("Welcome to HorizonOS")
    .theme(|welcome: &Welcome| welcome.theme.clone())
    .default_font(Font::with_name("Inter"))
    .window_size((760.0, 600.0))
    // See-through where the glass is (only the title bar stays solid).
    .transparent(true)
    .style(|_, _| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: Color::BLACK,
    })
    .antialiasing(true)
    .run()
}

fn load_config() -> Config {
    Config::default_path()
        .and_then(|path| Config::load(&path).ok())
        .unwrap_or_default()
}

#[derive(Debug, Clone)]
enum Message {
    Run(&'static [&'static str]),
    Open(&'static str),
    ShowAtStartup(bool),
    Classic(bool),
    Close,
}

struct Welcome {
    show_at_startup: bool,
    /// See-through glass, from the appearance settings.
    glass: bool,
    /// The classic desktop (labwc) is chosen for the next start.
    classic: bool,
    /// True when running from the install image, so "Install" is offered.
    live: bool,
    scheme: Scheme,
    theme: Theme,
    /// A problem to show at the bottom, such as a website that would not open.
    problem: Option<String>,
}

impl Welcome {
    fn new(config: Config) -> Self {
        let appearance = &config.appearance;
        let scheme = theme::resolve(appearance.mode, &appearance.schedule, Local::now().time());
        Self {
            show_at_startup: config.welcome.show_at_startup,
            glass: config.appearance.glass,
            classic: config.desktop.classic,
            live: Path::new("/run/archiso").exists(),
            scheme,
            theme: iced_theme(scheme),
            problem: None,
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Run(command) => self.problem = spawn(command).err(),
            Message::Open(url) => self.problem = spawn(&["xdg-open", url]).err(),
            Message::ShowAtStartup(show) => {
                self.show_at_startup = show;
                self.problem = save_show_at_startup(show).err();
            }
            Message::Classic(classic) => {
                self.classic = classic;
                self.problem = save(|config| config.desktop.classic = classic).err();
            }
            Message::Close => return iced::exit(),
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let p = if !self.glass {
            self.scheme.palette().solid()
        } else if std::env::var("HORIZON_FROSTED").as_deref() == Ok("1")
            || std::env::var_os("XDG_RUNTIME_DIR")
                .is_some_and(|dir| std::path::Path::new(&dir).join("horizon-frosted").exists())
        {
            // The compositor blurs behind our glass.
            self.scheme.palette().frosted()
        } else {
            self.scheme.palette()
        };
        let muted = color(p.text_muted);

        let header = column![
            text("Welcome to HorizonOS").size(type_size::DISPLAY).font(MEDIUM),
            text("A fast, simple desktop. Here are a few things to get you started.")
                .size(type_size::BODY + 1.0)
                .color(muted),
        ]
        .spacing(space::SM);

        let mut steps: Vec<&Step> = Vec::new();
        if self.live {
            steps.push(&INSTALL);
        }
        steps.extend(STEPS.iter());
        if !self.live {
            // Installing into the live image would be lost at the next start.
            steps.push(&GAMING);
        }
        let mut step_rows = Column::new().spacing(space::SM);
        for chunk in steps.chunks(2) {
            let mut cards = Row::new().spacing(space::SM);
            for step in chunk {
                cards = cards.push(
                    button(
                        column![
                            text(step.name).size(type_size::BODY + 1.0).font(MEDIUM),
                            text(step.summary).size(type_size::CAPTION + 1.0).color(muted),
                        ]
                        .spacing(space::XS),
                    )
                    .width(Fill)
                    .padding(space::LG)
                    .style(card_button(p))
                    .on_press(Message::Run(step.command)),
                );
            }
            if chunk.len() == 1 {
                cards = cards.push(gap::horizontal().width(Fill));
            }
            step_rows = step_rows.push(cards);
        }

        let mut office = Column::new().spacing(space::SM);
        for app in &OFFICE {
            let tile_color = app.tile;
            let initial = &app.name[..1];
            let tile = container(text(initial).size(type_size::TITLE + 2.0).font(MEDIUM))
                .center(44)
                .style(move |_| container::Style {
                    text_color: Some(Color::WHITE),
                    background: Some(color(tile_color).into()),
                    border: border::rounded(radius::CONTROL),
                    ..container::Style::default()
                });
            office = office.push(
                container(
                    row![
                        tile,
                        column![
                            row![
                                text(app.name).size(type_size::BODY + 1.0).font(MEDIUM),
                                text(app.kind).size(type_size::CAPTION + 1.0).color(muted),
                            ]
                            .spacing(space::SM)
                            .align_y(Alignment::Center),
                            text(app.summary).size(type_size::CAPTION + 1.0).color(muted),
                        ]
                        .spacing(space::XS)
                        .width(Fill),
                        button(
                            text("Open website")
                                .size(type_size::BODY)
                                .color(color(p.on_accent))
                        )
                        .padding([space::SM, space::LG])
                        .style(accent_button(p))
                        .on_press(Message::Open(app.url)),
                    ]
                    .spacing(space::LG)
                    .align_y(Alignment::Center),
                )
                .padding(space::LG)
                .style(move |_| card(p)),
            );
        }

        let office_note = text(
            "Free and open source, by ArtCraft. They are still in early development, so some \
             files may open with parts missing; LibreOffice is already installed for those. On \
             the website, open Releases and download the Linux .AppImage file.",
        )
        .size(type_size::CAPTION + 1.0)
        .color(muted);

        let classic = column![
            checkbox(self.classic)
                .label("Use the classic desktop from the next start")
                .size(18)
                .text_size(type_size::BODY)
                .on_toggle(Message::Classic),
            text(
                "For older apps that need X11, such as Steam. The classic desktop has \
                 see-through glass but no frosted blur.",
            )
            .size(type_size::CAPTION + 1.0)
            .color(muted),
        ]
        .spacing(space::XS);

        let body = column![
            header,
            section("Get started", p),
            step_rows,
            section("Office apps you can add", p),
            office,
            office_note,
            section("Desktop", p),
            classic,
        ]
        .spacing(space::LG)
        .padding(space::XL);

        let mut footer = row![
            checkbox(self.show_at_startup)
                .label("Show this window when the desktop starts")
                .size(18)
                .text_size(type_size::BODY)
                .on_toggle(Message::ShowAtStartup),
            gap::horizontal(),
        ]
        .spacing(space::MD)
        .padding([space::MD, space::XL])
        .align_y(Alignment::Center);
        if let Some(problem) = &self.problem {
            footer = footer.push(
                text(problem)
                    .size(type_size::CAPTION + 1.0)
                    .color(color(p.danger)),
            );
        }
        footer = footer.push(
            button(text("Close").size(type_size::BODY))
                .padding([space::SM, space::XL])
                .style(card_button(p))
                .on_press(Message::Close),
        );

        container(column![
            scrollable(body).height(Fill),
            container(gap::vertical().height(1))
                .width(Fill)
                .style(move |_| container::Style {
                    background: Some(color(p.border).into()),
                    ..container::Style::default()
                }),
            footer,
        ])
        .width(Fill)
        .height(Fill)
        .style(move |_| container::Style {
            text_color: Some(color(p.text)),
            background: Some(glass_fill(p)),
            ..container::Style::default()
        })
        .into()
    }
}

fn section<'a>(title: &'a str, p: Palette) -> Element<'a, Message> {
    text(title)
        .size(type_size::TITLE)
        .font(MEDIUM)
        .color(color(p.text))
        .into()
}

/// Starts a program without waiting for it.
fn spawn(command: &[&str]) -> Result<(), String> {
    let (program, args) = command.split_first().ok_or("nothing to start")?;
    Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
        .map_err(|problem| format!("Could not start {program}: {problem}"))
}

/// Saves the choice. The file is read again first so that settings the
/// shell saved in the meantime are kept.
fn save_show_at_startup(show: bool) -> Result<(), String> {
    save(|config| config.welcome.show_at_startup = show)
}

/// Changes one setting. The file is read again first so that settings the
/// shell saved in the meantime are kept.
fn save(change: impl FnOnce(&mut Config)) -> Result<(), String> {
    let path = Config::default_path().ok_or("no home folder to save settings in")?;
    let mut config = Config::load(&path).unwrap_or_default();
    change(&mut config);
    config
        .save(&path)
        .map_err(|problem| format!("Not saved: {problem}"))
}

fn color(rgb: Rgb) -> Color {
    Color::from_rgb8(rgb.0, rgb.1, rgb.2)
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Color {
    let (a, b) = (color(a), color(b));
    Color::from_rgb(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
    )
}

/// The window's glass: the tint, lighter at the top-left, see-through.
fn glass_fill(p: Palette) -> Background {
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

/// A card on the glass: a little more solid than the glass itself.
fn on_glass(p: Palette, rgb: Rgb) -> Color {
    if p.glass.opacity < 1.0 {
        Color { a: 0.8, ..color(rgb) }
    } else {
        color(rgb)
    }
}

fn card(p: Palette) -> container::Style {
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

fn card_button(p: Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if hovered {
                mix(p.surface, p.text, 0.06)
            } else {
                on_glass(p, p.surface)
            })),
            text_color: color(p.text),
            border: Border {
                color: color(p.border),
                width: 1.0,
                radius: radius::CONTROL.into(),
            },
            ..button::Style::default()
        }
    }
}

fn accent_button(p: Palette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(Background::Color(if hovered {
                mix(p.accent, p.on_accent, 0.12)
            } else {
                color(p.accent)
            })),
            text_color: color(p.on_accent),
            border: border::rounded(radius::PILL),
            ..button::Style::default()
        }
    }
}

fn iced_theme(scheme: Scheme) -> Theme {
    let p = scheme.palette();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestions_point_to_their_project_pages() {
        for app in &OFFICE {
            assert!(
                app.url.starts_with("https://github.com/storytold/"),
                "{}",
                app.name
            );
            assert!(app.url.ends_with(&app.name.to_lowercase()), "{}", app.name);
        }
    }

    #[test]
    fn spawn_reports_missing_programs() {
        assert!(spawn(&["horizon-no-such-program"]).is_err());
        assert!(spawn(&[]).is_err());
    }
}
