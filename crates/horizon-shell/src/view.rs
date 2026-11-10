//! What the shell draws. One function per surface: `taskbar`, `start_menu`
//! and `quick_settings`, composed by `desktop`.

use horizon_core::apps::App;
use horizon_core::theme::{radius, space, type_size, Mode, Palette};
use iced::widget::text::Wrapping;
use iced::widget::{
    button, column, container, mouse_area, opaque, row, scrollable, slider, space as gap, stack, text,
    text_input, tooltip, Column, Row,
};
use iced::{Alignment, Element, Fill, Font, Padding};

use crate::icons::{self, icon};
use crate::style::{self, color};
use crate::{AppIcon, Message, Panel, Shell, Switch, SEARCH_ID};

const TASKBAR_HEIGHT: f32 = 48.0;
/// Pinned apps per row in the Start menu.
const PINNED_COLUMNS: usize = 5;
const MEDIUM: Font = Font {
    weight: iced::font::Weight::Medium,
    ..Font::with_name("Inter")
};

pub fn desktop(shell: &Shell) -> Element<'_, Message> {
    let p = shell.palette();

    let base = column![gap::vertical(), notice(shell), taskbar(shell)];
    let wallpaper = container(base)
        .width(Fill)
        .height(Fill)
        .style(move |_| style::wallpaper(p));

    // Panels open from the taskbar corner they belong to.
    let above_taskbar = Padding::ZERO.bottom(TASKBAR_HEIGHT + space::SM);
    match shell.panel {
        Panel::None => wallpaper.into(),
        Panel::Start => stack![
            wallpaper,
            dismissable(
                container(start_menu(shell))
                    .align_left(Fill)
                    .align_bottom(Fill)
                    .padding(above_taskbar.left(space::SM)),
            ),
        ]
        .into(),
        Panel::Quick => stack![
            wallpaper,
            dismissable(
                container(quick_settings(shell))
                    .align_right(Fill)
                    .align_bottom(Fill)
                    .padding(above_taskbar.right(space::SM)),
            ),
        ]
        .into(),
    }
}

/// A full-screen layer that closes the open panel when the user clicks
/// anywhere outside of it.
fn dismissable<'a>(layer: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    opaque(mouse_area(layer).on_press(Message::ClosePanel))
}

fn taskbar(shell: &Shell) -> Element<'_, Message> {
    let p = shell.palette();
    let hint = |content, name: &str| with_tooltip(p, content, name);

    let start = button(container(icon(icons::START, 24.0, color(p.accent))).center(40.0))
        .padding(0)
        .style(style::ghost(p, shell.panel == Panel::Start, radius::CONTROL))
        .on_press(Message::Toggle(Panel::Start));

    let search = button(
        row![
            icon(icons::SEARCH, 15.0, color(p.text_muted)),
            text("Search").size(type_size::BODY),
        ]
        .spacing(space::SM)
        .align_y(Alignment::Center),
    )
    .width(220)
    .padding([space::SM, space::LG])
    .style(style::search_box(p))
    .on_press(Message::Toggle(Panel::Start));

    let mut left = Row::new().spacing(space::XS).align_y(Alignment::Center);
    left = left
        .push(hint(start.into(), "Start"))
        .push(search)
        .push(gap::horizontal().width(space::XS));
    for app in shell.pinned_apps() {
        let launch = button(container(app_tile(shell, app, 28.0)).center(40.0))
            .padding(0)
            .style(style::ghost(p, false, radius::CONTROL))
            .on_press(Message::Launch(app.id.clone()));
        left = left.push(hint(launch.into(), &app.name));
    }

    let wifi = if shell.wifi { icons::WIFI } else { icons::WIFI_OFF };
    let mut status = Row::new().spacing(space::MD).align_y(Alignment::Center);
    if shell.do_not_disturb {
        status = status.push(icon(icons::MOON, 16.0, color(p.text)));
    }
    status = status
        .push(icon(wifi, 16.0, color(p.text)))
        .push(icon(icons::VOLUME, 16.0, color(p.text)));
    let status = button(container(status).center_y(40.0))
        .padding([0.0, space::MD])
        .style(style::ghost(p, shell.panel == Panel::Quick, radius::CONTROL))
        .on_press(Message::Toggle(Panel::Quick));

    let clock = column![
        text(shell.now.format("%H:%M").to_string()).size(type_size::CAPTION + 1.0),
        text(shell.now.format("%-d %b %Y").to_string()).size(type_size::CAPTION),
    ]
    .spacing(1.0)
    .align_x(Alignment::End);

    let bar = row![
        left,
        gap::horizontal(),
        hint(status.into(), "Quick settings"),
        container(clock).padding([0.0, space::SM]),
    ]
    .spacing(space::XS)
    .padding([0.0, space::SM])
    .align_y(Alignment::Center)
    .height(Fill);

    container(bar)
        .width(Fill)
        .height(TASKBAR_HEIGHT)
        .style(move |_| style::chrome(p, 0.0))
        .into()
}

/// Shows `name` in a small label above `content` while the pointer is on it.
fn with_tooltip<'a>(p: Palette, content: Element<'a, Message>, name: &str) -> Element<'a, Message> {
    let label = container(text(name.to_string()).size(type_size::CAPTION))
        .padding([space::XS, space::SM])
        .style(move |_| style::panel(p));
    tooltip(content, label, tooltip::Position::Top)
        .gap(space::SM)
        .into()
}

/// A dismissable message above the taskbar, e.g. when an app fails to start.
fn notice(shell: &Shell) -> Element<'_, Message> {
    let p = shell.palette();
    let Some(message) = &shell.notice else {
        return gap::vertical().height(0).into();
    };
    let card = container(
        row![
            text(message).size(type_size::BODY),
            button(text("Dismiss").size(type_size::BODY).color(color(p.accent)))
                .padding([space::XS, space::SM])
                .style(style::ghost(p, false, radius::CONTROL))
                .on_press(Message::DismissNotice),
        ]
        .spacing(space::LG)
        .align_y(Alignment::Center),
    )
    .padding([space::SM, space::LG])
    .style(move |_| style::panel(p));
    container(card)
        .align_right(Fill)
        .padding(Padding::ZERO.bottom(space::SM).right(space::SM))
        .into()
}

/// An app's icon, or a coloured square with its initial when it has none.
fn app_tile<'a>(shell: &Shell, app: &App, size: f32) -> Element<'a, Message> {
    match shell.app_icons.get(&app.id) {
        Some(AppIcon::Vector(handle)) => iced::widget::svg(handle.clone()).width(size).height(size).into(),
        Some(AppIcon::Raster(handle)) => iced::widget::image(handle.clone())
            .width(size)
            .height(size)
            .into(),
        None => {
            let id = app.id.clone();
            let corner = size * 0.28;
            let initial: String = app.name.chars().take(1).flat_map(char::to_uppercase).collect();
            container(text(initial).size(size * 0.45).font(MEDIUM))
                .center(size)
                .style(move |_| style::app_tile(&id, corner))
                .into()
        }
    }
}

fn start_menu(shell: &Shell) -> Element<'_, Message> {
    let p = shell.palette();
    let muted = color(p.text_muted);

    let search = row![
        icon(icons::SEARCH, 18.0, muted),
        text_input("Search apps", &shell.query)
            .id(SEARCH_ID)
            .size(type_size::BODY + 2.0)
            .padding(0)
            .style(style::search_field(p))
            .on_input(Message::Query)
            .on_submit(Message::LaunchSelected),
    ]
    .spacing(space::MD)
    .padding([space::LG, space::XL])
    .align_y(Alignment::Center);

    let message = |words: String| -> Element<'_, Message> {
        container(text(words).size(type_size::BODY).color(muted))
            .center_x(Fill)
            .padding(space::XL)
            .into()
    };
    let heading = |words: &'static str| {
        container(text(words).size(type_size::CAPTION).font(MEDIUM).color(muted))
            .padding(Padding::ZERO.left(space::MD).top(space::SM))
    };
    // One app as a full-width row: icon, name and, when searching, a summary.
    let app_row = |app: &App, selected: bool, with_summary: bool| {
        let mut labels = column![text(app.name.clone()).size(type_size::BODY)].spacing(2.0);
        if with_summary && !app.summary.is_empty() {
            labels = labels.push(text(app.summary.clone()).size(type_size::CAPTION).color(muted));
        }
        button(
            row![app_tile(shell, app, 28.0), labels]
                .spacing(space::MD)
                .align_y(Alignment::Center),
        )
        .width(Fill)
        .padding([space::SM, space::MD])
        .style(style::ghost(p, selected, radius::CONTROL))
        .on_press(Message::Launch(app.id.clone()))
    };

    let mut list = Column::new().spacing(2.0).padding(space::SM);
    let (body, hint): (Element<'_, Message>, &str) = if shell.searching() {
        let results = shell.results();
        if results.is_empty() {
            let query = shell.query.trim();
            (
                message(format!("No apps match \u{201c}{query}\u{201d}")),
                "Esc to close",
            )
        } else {
            for (index, app) in results.into_iter().enumerate() {
                list = list.push(app_row(app, index == shell.selected, true));
            }
            (
                scroll(list),
                "\u{2191}\u{2193} to move   \u{00b7}   Enter to open   \u{00b7}   Esc to close",
            )
        }
    } else if shell.apps.is_empty() {
        let words = if shell.scanning {
            "Looking for apps\u{2026}"
        } else {
            "No apps installed"
        };
        (message(words.to_string()), "Esc to close")
    } else {
        list = list.push(heading("Pinned"));
        let pinned = shell.pinned_apps();
        for chunk in pinned.chunks(PINNED_COLUMNS) {
            let mut tiles = Row::new().spacing(space::XS);
            for app in chunk {
                tiles = tiles.push(
                    button(
                        column![
                            app_tile(shell, app, 36.0),
                            text(shortened(&app.name, 13))
                                .size(type_size::CAPTION)
                                .wrapping(Wrapping::None)
                                .center(),
                        ]
                        .spacing(space::SM)
                        .align_x(Alignment::Center)
                        .width(Fill)
                        .clip(true),
                    )
                    .width(Fill)
                    .padding([space::MD, space::XS])
                    .style(style::ghost(p, false, radius::CONTROL))
                    .on_press(Message::Launch(app.id.clone())),
                );
            }
            // Keep tiles the same width when the last row is not full.
            for _ in chunk.len()..PINNED_COLUMNS {
                tiles = tiles.push(gap::horizontal().width(Fill));
            }
            list = list.push(tiles);
        }
        list = list.push(heading("All apps"));
        for app in &shell.apps {
            list = list.push(app_row(app, false, false));
        }
        (scroll(list), "Type to search")
    };

    let footer = container(text(hint).size(type_size::CAPTION).color(muted)).padding([space::SM, space::XL]);
    let rule = move || {
        container(gap::vertical().height(1))
            .width(Fill)
            .style(move |_| style::divider(p))
    };

    // `opaque` keeps clicks inside the panel from reaching the layer behind
    // it. The size is fixed so the menu does not jump around while typing.
    opaque(
        container(column![
            search,
            rule(),
            container(body).height(Fill),
            rule(),
            footer
        ])
        .width(520)
        .height(580)
        .style(move |_| style::panel(p)),
    )
}

/// `name`, cut to at most `limit` characters with an ellipsis if needed.
fn shortened(name: &str, limit: usize) -> String {
    if name.chars().count() <= limit {
        return name.to_string();
    }
    let kept: String = name.chars().take(limit - 1).collect();
    format!("{}\u{2026}", kept.trim_end())
}

fn scroll<'a>(content: Column<'a, Message>) -> Element<'a, Message> {
    let bar = scrollable::Scrollbar::new()
        .width(4)
        .scroller_width(4)
        .margin(space::XS);
    scrollable(content)
        .direction(scrollable::Direction::Vertical(bar))
        .height(Fill)
        .into()
}

fn quick_settings(shell: &Shell) -> Element<'_, Message> {
    let p = shell.palette();
    let muted = color(p.text_muted);

    let tile = |source: &'static str, name: &'static str, state: String, on: bool, message: Message| {
        let ink = color(if on { p.on_accent } else { p.text });
        let detail = if on { ink } else { muted };
        button(
            row![
                icon(source, 18.0, ink),
                column![
                    text(name).size(type_size::BODY).font(MEDIUM),
                    text(state).size(type_size::CAPTION).color(detail),
                ]
                .spacing(1.0),
            ]
            .spacing(space::MD)
            .align_y(Alignment::Center),
        )
        .width(Fill)
        .padding([space::MD, space::LG])
        .style(style::tile(p, on))
        .on_press(message)
    };
    let on_off = |on: bool| if on { "On" } else { "Off" }.to_string();

    let mode = shell.config.appearance.mode;
    let theme_state = match mode {
        Mode::Auto => "Auto: light by day".to_string(),
        other => other.label().to_string(),
    };

    let tiles = column![
        row![
            tile(
                icons::WIFI,
                "Wi-Fi",
                on_off(shell.wifi),
                shell.wifi,
                Message::Flip(Switch::Wifi)
            ),
            tile(
                icons::BLUETOOTH,
                "Bluetooth",
                on_off(shell.bluetooth),
                shell.bluetooth,
                Message::Flip(Switch::Bluetooth)
            ),
        ]
        .spacing(space::SM),
        row![
            tile(
                icons::MOON,
                "Do not disturb",
                on_off(shell.do_not_disturb),
                shell.do_not_disturb,
                Message::Flip(Switch::DoNotDisturb)
            ),
            tile(icons::CONTRAST, "Theme", theme_state, false, Message::CycleMode),
        ]
        .spacing(space::SM),
    ]
    .spacing(space::SM);

    let level = |source: &'static str, value: f32, message: fn(f32) -> Message| {
        row![
            icon(source, 18.0, muted),
            slider(0.0..=100.0, value, message).style(style::level(p)),
        ]
        .spacing(space::MD)
        .align_y(Alignment::Center)
    };

    let caption = text("Preview: only Theme is connected to the system so far.")
        .size(type_size::CAPTION)
        .color(muted);

    opaque(
        container(
            column![
                tiles,
                level(icons::VOLUME, shell.volume, Message::Volume),
                level(icons::SUN, shell.brightness, Message::Brightness),
                caption,
            ]
            .spacing(space::LG),
        )
        .width(380)
        .padding(space::LG)
        .style(move |_| style::panel(p)),
    )
}

#[cfg(test)]
mod tests {
    use super::shortened;

    #[test]
    fn long_names_get_an_ellipsis() {
        assert_eq!(shortened("Files", 13), "Files");
        assert_eq!(shortened("Exactly13char", 13), "Exactly13char");
        assert_eq!(shortened("LibreOffice Impress", 13), "LibreOffice\u{2026}");
        assert_eq!(shortened("\u{e9}\u{e9}\u{e9}\u{e9}", 3), "\u{e9}\u{e9}\u{2026}");
    }
}
