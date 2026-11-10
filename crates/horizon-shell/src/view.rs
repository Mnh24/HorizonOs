//! What the shell draws. One function per surface: `bar`, `dock`, `launcher`
//! and `quick_settings`, composed by `desktop`.

use horizon_core::apps::App;
use horizon_core::theme::{radius, space, type_size, Mode};
use iced::widget::{
    button, center, column, container, mouse_area, opaque, row, scrollable, slider, space as gap, stack,
    text, text_input, tooltip, Column, Row,
};
use iced::{Alignment, Element, Fill, Font, Padding};

use crate::icons::{self, icon};
use crate::style::{self, color};
use crate::{AppIcon, Message, Panel, Shell, Switch, SEARCH_ID};

const BAR_HEIGHT: f32 = 36.0;
const MEDIUM: Font = Font {
    weight: iced::font::Weight::Medium,
    ..Font::with_name("Inter")
};

pub fn desktop(shell: &Shell) -> Element<'_, Message> {
    let p = shell.palette();

    let base = column![
        bar(shell),
        notice(shell),
        gap::vertical(),
        center(dock(shell)).height(iced::Shrink),
        gap::vertical().height(space::MD),
    ];
    let wallpaper = container(base)
        .width(Fill)
        .height(Fill)
        .style(move |_| style::wallpaper(p));

    match shell.panel {
        Panel::None => wallpaper.into(),
        Panel::Launcher => stack![
            wallpaper,
            dismissable(
                container(launcher(shell))
                    .center_x(Fill)
                    .padding(Padding::ZERO.top(120.0))
                    .height(Fill)
                    .style(|_| style::scrim(0.25)),
            ),
        ]
        .into(),
        Panel::Quick => stack![
            wallpaper,
            dismissable(
                container(quick_settings(shell))
                    .align_right(Fill)
                    .padding(Padding::ZERO.top(BAR_HEIGHT + space::SM).right(space::SM))
                    .height(Fill),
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

fn bar(shell: &Shell) -> Element<'_, Message> {
    let p = shell.palette();
    let muted = color(p.text_muted);

    let search = button(
        row![
            icon(icons::SEARCH, 15.0, muted),
            text("Search").size(type_size::BODY - 1.0).color(muted),
        ]
        .spacing(space::SM)
        .align_y(Alignment::Center),
    )
    .padding([space::XS, space::MD])
    .style(style::ghost(p, shell.panel == Panel::Launcher, radius::PILL))
    .on_press(Message::Toggle(Panel::Launcher));

    let clock = text(shell.now.format("%a %-d %b   %H:%M").to_string())
        .size(type_size::BODY - 1.0)
        .font(MEDIUM);

    let wifi = if shell.wifi { icons::WIFI } else { icons::WIFI_OFF };
    let mut status = Row::new().spacing(space::MD).align_y(Alignment::Center);
    if shell.do_not_disturb {
        status = status.push(icon(icons::MOON, 15.0, color(p.text)));
    }
    status = status
        .push(icon(wifi, 15.0, color(p.text)))
        .push(icon(icons::VOLUME, 15.0, color(p.text)));
    let status = button(status)
        .padding([space::XS, space::MD])
        .style(style::ghost(p, shell.panel == Panel::Quick, radius::PILL))
        .on_press(Message::Toggle(Panel::Quick));

    let sides = row![search, gap::horizontal(), status]
        .padding([0.0, space::SM])
        .align_y(Alignment::Center)
        .height(Fill);

    container(stack![center(clock), sides])
        .width(Fill)
        .height(BAR_HEIGHT)
        .style(move |_| style::chrome(p, 0.0))
        .into()
}

/// A dismissable message under the bar, e.g. when an app fails to start.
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
        .center_x(Fill)
        .padding(Padding::ZERO.top(space::MD))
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

fn dock(shell: &Shell) -> Element<'_, Message> {
    let p = shell.palette();
    let label = move |name: &str| {
        container(text(name.to_string()).size(type_size::CAPTION))
            .padding([space::XS, space::SM])
            .style(move |_| style::panel(p))
    };

    let mut items = Row::new().spacing(space::XS).align_y(Alignment::Center);
    for app in shell.dock_apps() {
        let launch = button(app_tile(shell, app, 44.0))
            .padding(space::XS)
            .style(style::ghost(p, false, 16.0))
            .on_press(Message::Launch(app.id.clone()));
        items = items.push(tooltip(launch, label(&app.name), tooltip::Position::Top).gap(space::SM));
    }

    let all_apps = button(container(icon(icons::GRID, 22.0, color(p.text))).center(44.0))
        .padding(space::XS)
        .style(style::ghost(p, shell.panel == Panel::Launcher, 16.0))
        .on_press(Message::Toggle(Panel::Launcher));
    items = items
        .push(
            container(gap::horizontal().width(1))
                .height(28)
                .style(move |_| style::divider(p)),
        )
        .push(tooltip(all_apps, label("All apps"), tooltip::Position::Top).gap(space::SM));

    container(items)
        .padding(space::XS + 2.0)
        .style(move |_| style::chrome(p, 22.0))
        .into()
}

fn launcher(shell: &Shell) -> Element<'_, Message> {
    let p = shell.palette();
    let muted = color(p.text_muted);

    let search = row![
        icon(icons::SEARCH, 20.0, muted),
        text_input("Search apps", &shell.query)
            .id(SEARCH_ID)
            .size(type_size::TITLE)
            .padding(0)
            .style(style::search_field(p))
            .on_input(Message::Query)
            .on_submit(Message::LaunchSelected),
    ]
    .spacing(space::MD)
    .padding([space::LG, space::XL])
    .align_y(Alignment::Center);

    let results = shell.results();
    let body: Element<'_, Message> = if results.is_empty() {
        container(
            text(format!("No apps match \u{201c}{}\u{201d}", shell.query.trim()))
                .size(type_size::BODY)
                .color(muted),
        )
        .center_x(Fill)
        .padding(space::XL)
        .into()
    } else {
        let mut list = Column::new().spacing(2.0).padding(space::SM);
        for (index, app) in results.into_iter().enumerate() {
            let mut labels = column![text(app.name.clone()).size(type_size::BODY).font(MEDIUM)].spacing(2.0);
            if !app.summary.is_empty() {
                labels = labels.push(text(app.summary.clone()).size(type_size::CAPTION).color(muted));
            }
            list = list.push(
                button(
                    row![app_tile(shell, app, 36.0), labels]
                        .spacing(space::MD)
                        .align_y(Alignment::Center),
                )
                .width(Fill)
                .padding([space::SM, space::MD])
                .style(style::ghost(p, index == shell.selected, radius::CONTROL))
                .on_press(Message::Launch(app.id.clone())),
            );
        }
        let bar = scrollable::Scrollbar::new()
            .width(4)
            .scroller_width(4)
            .margin(space::XS);
        container(scrollable(list).direction(scrollable::Direction::Vertical(bar)))
            .max_height(372)
            .into()
    };

    let hint = container(
        text("\u{2191}\u{2193} to move   \u{00b7}   Enter to open   \u{00b7}   Esc to close")
            .size(type_size::CAPTION)
            .color(muted),
    )
    .padding([space::SM, space::XL]);

    let rule = move || {
        container(gap::vertical().height(1))
            .width(Fill)
            .style(move |_| style::divider(p))
    };

    // `opaque` keeps clicks inside the panel from reaching the scrim behind it.
    opaque(
        container(column![search, rule(), body, rule(), hint])
            .width(620)
            .style(move |_| style::panel(p)),
    )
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
