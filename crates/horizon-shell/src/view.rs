//! What the shell draws: `taskbar`, `wallpaper` and `panel_layer`. In session
//! mode each is its own surface (`surface`); in preview mode they are stacked
//! in one window (`desktop`).

use horizon_core::apps::App;
use horizon_core::system::{Link, Security};
use horizon_core::theme::{radius, space, type_size, Mode, Palette};
use iced::widget::text::Wrapping;
use iced::widget::{
    button, column, container, mouse_area, opaque, row, scrollable, slider, space as gap, stack, text,
    text_input, toggler, tooltip, Column, Row,
};
use iced::{border, window, Alignment, Element, Fill, Font, Padding};

use crate::icons::{self, icon};
use crate::style::{self, color};
use crate::{AppIcon, DesktopAction, Message, Panel, Power, QuickPage, Shell, PASSWORD_ID, SEARCH_ID};
use horizon_core::desktop::{DesktopItem, ItemKind};

pub const TASKBAR_HEIGHT: f32 = 48.0;
/// Pinned apps per row in the Start menu.
const PINNED_COLUMNS: usize = 5;
const MEDIUM: Font = Font {
    weight: iced::font::Weight::Medium,
    ..Font::with_name("Inter")
};

/// Preview mode: the whole desktop in one window.
pub fn desktop(shell: &Shell) -> Element<'_, Message> {
    let below = column![gap::vertical(), taskbar(shell)];
    if shell.panel == Panel::None {
        return stack![wallpaper(shell), below].into();
    }
    let panels = container(panel_layer(shell)).padding(Padding::ZERO.bottom(TASKBAR_HEIGHT));
    stack![wallpaper(shell), below, panels].into()
}

/// Session mode: what one layer-shell surface shows.
pub fn surface(shell: &Shell, id: window::Id) -> Element<'_, Message> {
    if shell.wallpaper_surface == Some(id) {
        wallpaper(shell)
    } else if shell.panel_surface == Some(id) {
        panel_layer(shell)
    } else {
        taskbar(shell)
    }
}

/// Width and height of one desktop icon's cell.
const CELL: (f32, f32) = (96.0, 100.0);

/// The wallpaper (the user's picture, or the HorizonOS sky), the icons of
/// what is in the Desktop folder, and the desktop's right-click menu.
fn wallpaper(shell: &Shell) -> Element<'_, Message> {
    let p = shell.palette();
    let background: Element<'_, Message> = match &shell.wallpaper_image {
        Some((_, handle)) => iced::widget::image(handle.clone())
            .width(Fill)
            .height(Fill)
            .content_fit(iced::ContentFit::Cover)
            .into(),
        None => container(gap::horizontal())
            .width(Fill)
            .height(Fill)
            .style(move |_| style::wallpaper(p))
            .into(),
    };
    let icons = iced::widget::responsive(move |size| desktop_layer(shell, size));
    let layer = mouse_area(icons)
        .on_press(Message::DesktopClick)
        .on_right_press(Message::DesktopMenu);
    stack![background, layer].into()
}

fn desktop_layer(shell: &Shell, size: iced::Size) -> Element<'_, Message> {
    // Icons go down the left side, then the next column, as on Windows.
    let usable = (size.height - TASKBAR_HEIGHT - space::MD * 2.0).max(CELL.1);
    let per_column = ((usable / CELL.1) as usize).max(1);
    let mut columns = Row::new().spacing(space::XS);
    for (number, chunk) in shell.desktop_items.chunks(per_column).enumerate() {
        let mut column = Column::new();
        for (offset, item) in chunk.iter().enumerate() {
            column = column.push(desktop_icon(shell, number * per_column + offset, item));
        }
        columns = columns.push(column);
    }
    let icons = container(columns).width(Fill).height(Fill).padding(space::MD);
    let Some(at) = shell.desktop_menu else {
        return icons.into();
    };
    stack![icons, desktop_menu(shell, at, size)].into()
}

fn desktop_icon<'a>(shell: &'a Shell, index: usize, item: &'a DesktopItem) -> Element<'a, Message> {
    let picture: Element<'a, Message> = match item.kind {
        ItemKind::Folder => icon(icons::FOLDER, 46.0, iced::Color::from_rgb8(0xF6, 0xC3, 0x4E)).into(),
        ItemKind::File => icon(icons::FILE, 44.0, iced::Color::from_rgb8(0xEE, 0xF2, 0xF8)).into(),
        ItemKind::Launcher => {
            let stem = item
                .path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            let app = shell
                .apps
                .iter()
                .find(|app| app.id == stem || item.icon.as_deref() == Some(app.id.as_str()));
            match app {
                Some(app) => app_tile(shell, app, 44.0),
                None => letter_tile(&stem, &item.name, 44.0),
            }
        }
    };
    let selected = shell.desktop_selected == Some(index);
    let label = container(
        text(item.name.clone())
            .size(type_size::CAPTION)
            .color(iced::Color::WHITE)
            .align_x(Alignment::Center)
            .wrapping(Wrapping::WordOrGlyph),
    )
    .padding([1.0, 5.0])
    .max_height(36)
    .style(|_| container::Style {
        background: Some(iced::Color::from_rgba(0.0, 0.0, 0.0, 0.35).into()),
        border: border::rounded(4.0),
        ..container::Style::default()
    });
    let p = shell.palette();
    let cell = container(
        column![picture, label]
            .spacing(space::XS)
            .align_x(Alignment::Center),
    )
    .center_x(CELL.0)
    .height(CELL.1)
    .padding([space::SM, space::XS])
    .style(move |_| {
        if selected {
            container::Style {
                background: Some(color(p.accent).scale_alpha(0.35).into()),
                border: border::rounded(radius::CONTROL)
                    .width(1.0)
                    .color(color(p.accent).scale_alpha(0.8)),
                ..container::Style::default()
            }
        } else {
            container::Style::default()
        }
    });
    mouse_area(cell)
        .on_press(Message::DesktopSelect(index))
        .on_double_click(Message::DesktopOpen(index))
        .into()
}

fn desktop_menu(shell: &Shell, at: iced::Point, size: iced::Size) -> Element<'_, Message> {
    const WIDTH: f32 = 230.0;
    let p = shell.palette();
    let mut items = Column::new().spacing(2.0);
    for action in DesktopAction::ALL {
        items = items.push(
            button(text(action.label()).size(type_size::BODY))
                .width(Fill)
                .padding([space::SM, space::MD])
                .style(style::ghost(p, false, radius::CONTROL))
                .on_press(Message::DesktopAction(action)),
        );
    }
    let height = DesktopAction::ALL.len() as f32 * 36.0 + space::SM * 2.0;
    let x = at.x.min(size.width - WIDTH - space::SM).max(0.0);
    let y =
        at.y.min(size.height - TASKBAR_HEIGHT - height - space::SM)
            .max(0.0);
    let menu = opaque(
        container(items)
            .width(WIDTH)
            .padding(space::SM)
            .style(move |_| style::panel(p)),
    );
    container(menu)
        .padding(Padding::ZERO.left(x).top(y))
        .width(Fill)
        .height(Fill)
        .into()
}

/// The open panel in the taskbar corner it belongs to, on a see-through
/// layer that fills the screen above the taskbar. A click on the layer
/// outside of the panel closes it.
fn panel_layer(shell: &Shell) -> Element<'_, Message> {
    match shell.panel {
        Panel::None => gap::horizontal().into(),
        Panel::Start => in_corner(start_menu(shell), false),
        Panel::Quick | Panel::Notifications => in_corner(quick_settings(shell), true),
        Panel::Notice => in_corner(notice(shell), true),
        Panel::TaskView | Panel::Switcher => task_view(shell),
    }
}

/// Cards a row of Task View holds at most.
const CARDS_PER_ROW: usize = 4;

/// Every open window as a card: click one to go to it, or its cross to
/// close it. Alt+Tab shows the same while Alt is held.
fn task_view(shell: &Shell) -> Element<'_, Message> {
    let p = shell.palette();
    let list = shell.switch_windows();
    let mut rows = Column::new().spacing(space::MD).align_x(Alignment::Center);
    for (row_number, chunk) in list.chunks(CARDS_PER_ROW).enumerate() {
        let mut cards = Row::new().spacing(space::MD);
        for (offset, window) in chunk.iter().enumerate() {
            let index = row_number * CARDS_PER_ROW + offset;
            cards = cards.push(window_card(shell, window, index == shell.switch_selected));
        }
        rows = rows.push(cards);
    }
    let content: Element<'_, Message> = if list.is_empty() {
        text("No windows are open on this desktop")
            .size(type_size::TITLE)
            .color(iced::Color::WHITE)
            .into()
    } else {
        rows.into()
    };
    // Task View (not Alt+Tab) also shows the virtual desktops.
    let content: Element<'_, Message> = if shell.panel == Panel::TaskView {
        column![content, desktops_row(shell)]
            .spacing(space::XL)
            .align_x(Alignment::Center)
            .into()
    } else {
        content
    };
    let layer = container(opaque(content))
        .center(Fill)
        .padding(space::XL)
        .style(move |_| container::Style {
            background: Some(
                iced::Color::from_rgba(0.02, 0.03, 0.06, if p.glass.opacity < 1.0 { 0.55 } else { 0.8 })
                    .into(),
            ),
            ..container::Style::default()
        });
    opaque(mouse_area(layer).on_press(Message::ClosePanel))
}

/// The virtual desktops, as on Windows: click one to go there, or the plus
/// for a new one. The current one has a cross to close it.
fn desktops_row(shell: &Shell) -> Element<'_, Message> {
    let p = shell.palette();
    let (current, names) = &shell.desktops;
    let mut row = Row::new().spacing(space::SM).align_y(Alignment::Center);
    for (index, name) in names.iter().enumerate() {
        let chosen = index == *current;
        let mut label = Row::new()
            .spacing(space::SM)
            .align_y(Alignment::Center)
            .push(text(name.clone()).size(type_size::BODY));
        if chosen && names.len() > 1 {
            label = label.push(
                button(icon(icons::CLOSE, 12.0, color(p.text)))
                    .padding(2)
                    .style(style::ghost(p, false, radius::CONTROL))
                    .on_press(Message::Comp("close-desktop".into())),
            );
        }
        row = row.push(
            button(label)
                .padding([space::SM, space::LG])
                .style(move |_, status| {
                    let mut look = style::ghost(p, chosen, radius::CONTROL)(&iced::Theme::Light, status);
                    if look.background.is_none() {
                        look.background = style::panel(p).background;
                    }
                    if chosen {
                        look.border = border::rounded(radius::CONTROL).width(2.0).color(color(p.accent));
                    }
                    look
                })
                .on_press(Message::Comp(format!("desktop {index}"))),
        );
    }
    if names.len() < 8 {
        row = row.push(
            button(
                row![
                    icon(icons::PLUS, 16.0, color(p.text)),
                    text("New desktop").size(type_size::BODY)
                ]
                .spacing(space::SM)
                .align_y(Alignment::Center),
            )
            .padding([space::SM, space::LG])
            .style(move |_, status| {
                let mut look = style::ghost(p, false, radius::CONTROL)(&iced::Theme::Light, status);
                if look.background.is_none() {
                    look.background = style::panel(p).background;
                }
                look
            })
            .on_press(Message::Comp("new-desktop".into())),
        );
    }
    opaque(row)
}

fn window_card<'a>(
    shell: &'a Shell,
    window: &'a crate::windows::Window,
    selected: bool,
) -> Element<'a, Message> {
    let p = shell.palette();
    let picture = match shell.app_of(window) {
        Some(app) => app_tile(shell, app, 64.0),
        None => letter_tile(&window.app_id, &window.title, 64.0),
    };
    let name = shell
        .app_of(window)
        .map(|app| app.name.clone())
        .unwrap_or_else(|| window.app_id.clone());
    let title = if window.title.is_empty() {
        name.clone()
    } else {
        window.title.clone()
    };
    let close = button(icon(icons::CLOSE, 14.0, color(p.text)))
        .padding(space::XS)
        .style(style::ghost(p, false, radius::CONTROL))
        .on_press(Message::CloseWindow(window.id));
    // The window's picture when the compositor made one, else its icon.
    let picture: Element<'_, Message> = match shell.thumbnails.get(&window.id) {
        Some(handle) => iced::widget::image(handle.clone())
            .content_fit(iced::ContentFit::Contain)
            .width(Fill)
            .height(96)
            .into(),
        None => container(picture).padding(Padding::ZERO.top(space::LG)).into(),
    };
    let body = column![
        container(picture).center_x(Fill),
        text(title)
            .size(type_size::BODY)
            .font(MEDIUM)
            .align_x(Alignment::Center)
            .width(Fill)
            .wrapping(Wrapping::WordOrGlyph),
        text(name)
            .size(type_size::CAPTION)
            .color(color(p.text_muted))
            .align_x(Alignment::Center)
            .width(Fill),
    ]
    .spacing(space::SM);
    let card = container(stack![
        container(body).width(Fill).height(Fill).clip(true),
        container(close).align_right(Fill),
    ])
    .width(220)
    .height(176)
    .padding(space::SM)
    .style(move |_| {
        let mut look = style::panel(p);
        if selected {
            look.border = border::rounded(radius::CONTROL * 2.0)
                .width(3.0)
                .color(color(p.accent));
        }
        look
    });
    mouse_area(card).on_press(Message::SwitchTo(window.id)).into()
}

/// Puts `panel` in the bottom-left or bottom-right corner of a layer that
/// closes the panel when clicked.
fn in_corner<'a>(panel: Element<'a, Message>, right: bool) -> Element<'a, Message> {
    let layer = container(panel).align_bottom(Fill).padding(space::SM);
    let layer = if right {
        layer.align_right(Fill)
    } else {
        layer.align_left(Fill)
    };
    opaque(mouse_area(layer).on_press(Message::ClosePanel))
}

fn taskbar(shell: &Shell) -> Element<'_, Message> {
    let p = shell.palette();
    // In session mode the taskbar surface is only as tall as the taskbar, so
    // a label above a button has nowhere to be drawn yet.
    let hint = |content, name: &str| {
        if shell.session {
            content
        } else {
            with_tooltip(p, content, name)
        }
    };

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

    let task_view = button(container(icon(icons::TASK_VIEW, 20.0, color(p.text))).center(40.0))
        .padding(0)
        .style(style::ghost(p, shell.panel == Panel::TaskView, radius::CONTROL))
        .on_press(Message::Toggle(Panel::TaskView));

    let mut left = Row::new().spacing(space::XS).align_y(Alignment::Center);
    left = left
        .push(hint(start.into(), "Start"))
        .push(search)
        .push(hint(task_view.into(), "Task View (Win+Tab)"))
        .push(gap::horizontal().width(space::XS));
    for entry in shell.taskbar_entries() {
        let active = entry.windows.iter().any(|w| w.active);
        let running = !entry.windows.is_empty();
        let tile = match entry.app {
            Some(app) => app_tile(shell, app, 26.0),
            None => letter_tile(&entry.key, &entry.label, 26.0),
        };
        // The bar under the icon: wide and coloured for the active window,
        // short and grey for an app that has windows in the background.
        let bar_color = if active {
            color(p.accent)
        } else {
            color(p.text_muted)
        };
        let bar = container(gap::horizontal())
            .width(if active {
                16
            } else if running {
                6
            } else {
                0
            })
            .height(3)
            .style(move |_| container::Style {
                background: Some(bar_color.into()),
                border: border::rounded(2),
                ..container::Style::default()
            });
        let content = column![tile, bar].spacing(3.0).align_x(Alignment::Center);
        let launch = button(
            container(content)
                .center_x(40.0)
                .center_y(40.0)
                .padding(Padding::ZERO.top(5.0)),
        )
        .padding(0)
        .style(style::ghost(p, active, radius::CONTROL))
        .on_press(Message::TaskbarClick(entry.key.clone()));
        let name = match entry.windows.as_slice() {
            [only] if !only.title.is_empty() => only.title.clone(),
            _ => entry.label.clone(),
        };
        left = left.push(hint(launch.into(), &name));
    }

    let ink = color(p.text);
    let mut status = Row::new().spacing(space::MD).align_y(Alignment::Center);
    status = status.push(icon(network_icon(&shell.status.link), 16.0, ink));
    let muted_sound = shell.status.volume.is_some_and(|v| v.muted || v.level == 0.0);
    status = status.push(icon(
        if muted_sound {
            icons::VOLUME_MUTE
        } else {
            icons::VOLUME
        },
        16.0,
        ink,
    ));
    if let Some(battery) = shell.status.battery {
        let source = if battery.charging {
            icons::CHARGING
        } else {
            icons::BATTERY
        };
        status = status.push(
            row![
                icon(source, 18.0, ink),
                text(format!("{}%", battery.percent)).size(type_size::CAPTION)
            ]
            .spacing(space::XS)
            .align_y(Alignment::Center),
        );
    }
    let status = button(container(status).center_y(40.0))
        .padding([0.0, space::MD])
        .style(style::ghost(p, shell.panel == Panel::Quick, radius::CONTROL))
        .on_press(Message::Toggle(Panel::Quick));

    let clock = column![
        text(shell.now.format(shell.config.clock.time_format()).to_string()).size(type_size::CAPTION + 1.0),
        text(shell.now.format("%-d %b %Y").to_string()).size(type_size::CAPTION),
    ]
    .spacing(1.0)
    .align_x(Alignment::End);

    // The thin strip at the far right, as on Windows: shows the desktop,
    // and a second click brings the windows back.
    let show_desktop = button(
        container(
            container(gap::horizontal())
                .width(1)
                .height(18)
                .style(move |_| container::Style {
                    background: Some(color(p.text_muted).scale_alpha(0.5).into()),
                    ..container::Style::default()
                }),
        )
        .center_y(TASKBAR_HEIGHT)
        .padding(Padding::ZERO.left(4.0)),
    )
    .width(12)
    .height(Fill)
    .padding(0)
    .style(style::ghost(p, false, 0.0))
    .on_press(Message::Comp("show-desktop".into()));

    // The keyboard language, as on Windows, when there is more than one.
    let (layout, layouts) = &shell.keyboard;
    let language: Element<'_, Message> = if *layouts > 1 {
        let button = button(
            container(text(horizon_core::config::layout_label(layout)).size(type_size::CAPTION + 1.0))
                .center_y(40.0),
        )
        .padding([0.0, space::SM])
        .style(style::ghost(p, false, radius::CONTROL))
        .on_press(Message::NextLayout);
        hint(
            button.into(),
            &format!(
                "{}. Switch with Alt+Shift or Win+Space",
                horizon_core::config::layout_name(layout)
            ),
        )
    } else {
        row![].into()
    };

    // While the screen is recorded: a red dot that stops it.
    let recording: Element<'_, Message> = if shell.recording {
        let dot = container(gap::horizontal())
            .width(10)
            .height(10)
            .style(move |_| container::Style {
                background: Some(color(p.danger).into()),
                border: iced::Border {
                    radius: 5.0.into(),
                    ..iced::Border::default()
                },
                ..container::Style::default()
            });
        let button = button(
            container(
                row![dot, text("Stop").size(type_size::CAPTION + 1.0)]
                    .spacing(6)
                    .align_y(Alignment::Center),
            )
            .center_y(40.0),
        )
        .padding([0.0, space::SM])
        .style(style::ghost(p, false, radius::CONTROL))
        .on_press(Message::Comp("record-stop".into()));
        hint(
            button.into(),
            "Recording the screen. Click, or press Win+Alt+R, to stop",
        )
    } else {
        row![].into()
    };

    let bar = row![
        left,
        gap::horizontal(),
        recording,
        language,
        hint(status.into(), "Quick settings"),
        container(clock).padding([0.0, space::SM]),
        hint(show_desktop.into(), "Show desktop"),
    ]
    .spacing(space::XS)
    .padding(Padding::ZERO.left(space::SM))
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

/// A short message above the clock, e.g. when an app fails to start.
fn notice(shell: &Shell) -> Element<'_, Message> {
    let p = shell.palette();
    opaque(
        container(
            row![
                text(&shell.notice).size(type_size::BODY),
                button(text("OK").size(type_size::BODY).color(color(p.accent)))
                    .padding([space::XS, space::MD])
                    .style(style::ghost(p, false, radius::CONTROL))
                    .on_press(Message::ClosePanel),
            ]
            .spacing(space::LG)
            .align_y(Alignment::Center),
        )
        .max_width(480)
        .padding([space::MD, space::LG])
        .style(move |_| style::panel(p)),
    )
}

/// A coloured square with the first letter of `name`, for apps without an icon.
fn letter_tile<'a>(key: &str, name: &str, size: f32) -> Element<'a, Message> {
    let key = key.to_string();
    let corner = size * 0.28;
    let initial: String = name.chars().take(1).flat_map(char::to_uppercase).collect();
    container(text(initial).size(size * 0.45).font(MEDIUM))
        .center(size)
        .style(move |_| style::app_tile(&key, corner))
        .into()
}

/// An app's icon, or a coloured square with its initial when it has none.
fn app_tile<'a>(shell: &Shell, app: &App, size: f32) -> Element<'a, Message> {
    // Settings pages found by search show the Settings icon.
    let id = if app.id.starts_with("settings:") {
        "horizon-settings"
    } else {
        app.id.as_str()
    };
    match shell.app_icons.get(id) {
        Some(AppIcon::Vector(handle)) => iced::widget::svg(handle.clone()).width(size).height(size).into(),
        Some(AppIcon::Raster(handle)) => iced::widget::image(handle.clone())
            .width(size)
            .height(size)
            .into(),
        None => letter_tile(&app.id, &app.name, size),
    }
}

fn start_menu(shell: &Shell) -> Element<'_, Message> {
    let p = shell.palette();
    let muted = color(p.text_muted);

    let search = row![
        icon(icons::SEARCH, 18.0, muted),
        text_input("Search apps and settings", &shell.query)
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
                message(format!("Nothing matches \u{201c}{query}\u{201d}")),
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

    let mut footer = row![
        text(hint).size(type_size::CAPTION).color(muted),
        gap::horizontal()
    ]
    .spacing(space::XS)
    .padding([space::XS, space::MD])
    .align_y(Alignment::Center);
    // Only in a real session: in a preview window these would switch off the
    // developer's own computer.
    if shell.session {
        let lock = button(
            row![
                icon(icons::LOCK, 15.0, color(p.text)),
                text(Power::Lock.label()).size(type_size::CAPTION + 1.0)
            ]
            .spacing(space::SM)
            .align_y(Alignment::Center),
        )
        .padding([space::SM, space::MD])
        .style(style::ghost(p, false, radius::CONTROL))
        .on_press(Message::Power(Power::Lock));
        let power = button(
            row![
                icon(icons::POWER, 15.0, color(p.text)),
                text("Power").size(type_size::CAPTION + 1.0)
            ]
            .spacing(space::SM)
            .align_y(Alignment::Center),
        )
        .padding([space::SM, space::MD])
        .style(style::ghost(p, shell.power_menu, radius::CONTROL))
        .on_press(Message::TogglePowerMenu);
        footer = footer.push(lock).push(power);
    } else {
        footer = footer.push(gap::vertical().height(31));
    }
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
            power_menu(shell, p),
            footer
        ])
        .width(520)
        .height(580)
        .style(move |_| style::panel(p)),
    )
}

/// Sleep, Sign out, Restart and Shut down, above the Start menu's footer
/// while its power button is pressed.
fn power_menu<'a>(shell: &'a Shell, p: Palette) -> Element<'a, Message> {
    if !(shell.session && shell.power_menu) {
        return gap::vertical().height(0).into();
    }
    let choice = |source: &'static str, action: Power| {
        button(
            column![
                icon(source, 18.0, color(p.text)),
                text(action.label()).size(type_size::CAPTION + 1.0)
            ]
            .spacing(space::XS)
            .align_x(Alignment::Center)
            .width(Fill),
        )
        .width(Fill)
        .padding([space::SM, space::XS])
        .style(style::ghost(p, false, radius::CONTROL))
        .on_press(Message::Power(action))
    };
    column![
        row![
            choice(icons::MOON, Power::Sleep),
            choice(icons::SIGN_OUT, Power::SignOut),
            choice(icons::RESTART, Power::Restart),
            choice(icons::POWER, Power::ShutDown),
        ]
        .spacing(space::XS)
        .padding([space::XS, space::SM]),
        container(gap::vertical().height(1))
            .width(Fill)
            .style(move |_| style::divider(p)),
    ]
    .into()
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

/// The taskbar and quick-settings icon for the network connection.
fn network_icon(link: &Link) -> &'static str {
    match link {
        Link::Wifi { .. } => icons::WIFI,
        Link::Wired => icons::ETHERNET,
        Link::Offline | Link::Unknown => icons::WIFI_OFF,
    }
}

fn quick_settings(shell: &Shell) -> Element<'_, Message> {
    let p = shell.palette();
    let body = match shell.page {
        QuickPage::Main => quick_main(shell),
        QuickPage::Wifi => wifi_page(shell),
        QuickPage::Bluetooth => bluetooth_page(shell),
        QuickPage::Sound => sound_page(shell),
        QuickPage::Notifications => notifications_page(shell),
    };
    opaque(
        container(body)
            .width(380)
            .padding(space::LG)
            .style(move |_| style::panel(p)),
    )
}

/// A quick-settings tile. With `page`, it is split as on Windows: the left
/// part switches the feature on or off (`message`), the arrow on the right
/// opens its page. `message` is `None` when the computer lacks that part.
fn tile<'a>(
    p: Palette,
    source: &'static str,
    name: &'static str,
    state: String,
    on: bool,
    message: Option<Message>,
    page: Option<QuickPage>,
) -> Element<'a, Message> {
    let ink = color(if on { p.on_accent } else { p.text });
    let detail = if on { ink } else { color(p.text_muted) };
    let main = button(
        row![
            icon(source, 18.0, ink),
            column![
                text(name)
                    .size(type_size::BODY)
                    .font(MEDIUM)
                    .wrapping(Wrapping::None),
                text(state)
                    .size(type_size::CAPTION)
                    .color(detail)
                    .wrapping(Wrapping::None),
            ]
            .spacing(1.0)
            .clip(true),
        ]
        .spacing(space::MD)
        .align_y(Alignment::Center),
    )
    .width(Fill)
    .padding([space::MD, space::LG])
    .style(style::tile(p, on))
    .on_press_maybe(message.clone());
    let Some(page) = page else {
        return main.into();
    };
    let arrow = button(
        container(icon(icons::CHEVRON_RIGHT, 16.0, ink))
            .center_y(Fill)
            .center_x(Fill),
    )
    .width(36)
    .height(Fill)
    .padding(0)
    .style(style::tile(p, on))
    .on_press_maybe(message.is_some().then_some(Message::OpenPage(page)));
    row![main, arrow].spacing(2.0).height(iced::Length::Shrink).into()
}

/// The first page: tiles, sliders, battery.
fn quick_main(shell: &Shell) -> Element<'_, Message> {
    let p = shell.palette();
    let muted = color(p.text_muted);
    let status = &shell.status;
    let on_off = |on: bool| if on { "On" } else { "Off" }.to_string();

    let wifi_on = status.wifi == Some(true);
    let wifi_state = match (&status.wifi, &status.link) {
        (None, _) => "No Wi-Fi".to_string(),
        (Some(false), _) => "Off".to_string(),
        (Some(true), Link::Wifi { name }) => shortened(name, 14),
        (Some(true), _) => "Not connected".to_string(),
    };
    let bluetooth_state = match status.bluetooth {
        None => "Not found".to_string(),
        Some(on) => on_off(on),
    };
    let sound_muted = status.volume.is_some_and(|v| v.muted);
    let sound_state = match status.volume {
        None => "No sound device".to_string(),
        Some(v) if v.muted => "Muted".to_string(),
        Some(_) => "On".to_string(),
    };
    let quiet = status.do_not_disturb == Some(true);
    let mode = shell.config.appearance.mode;
    let theme_state = match mode {
        Mode::Auto => "Auto: light by day".to_string(),
        other => other.label().to_string(),
    };

    let tiles = column![
        row![
            tile(
                p,
                if wifi_on { icons::WIFI } else { icons::WIFI_OFF },
                "Wi-Fi",
                wifi_state,
                wifi_on,
                status.wifi.map(|on| Message::SetWifi(!on)),
                Some(QuickPage::Wifi),
            ),
            tile(
                p,
                icons::BLUETOOTH,
                "Bluetooth",
                bluetooth_state,
                status.bluetooth == Some(true),
                status.bluetooth.map(|on| Message::SetBluetooth(!on)),
                Some(QuickPage::Bluetooth),
            ),
        ]
        .spacing(space::SM),
        row![
            tile(
                p,
                if sound_muted {
                    icons::VOLUME_MUTE
                } else {
                    icons::VOLUME
                },
                "Sound",
                sound_state,
                false,
                status.volume.map(|_| Message::ToggleMute),
                None,
            ),
            tile(
                p,
                icons::CONTRAST,
                "Theme",
                theme_state,
                false,
                Some(Message::CycleMode),
                None
            ),
        ]
        .spacing(space::SM),
        row![
            tile(
                p,
                if quiet { icons::BELL_OFF } else { icons::BELL },
                "Do not disturb",
                match status.do_not_disturb {
                    None => "Not available".to_string(),
                    Some(on) => on_off(on),
                },
                quiet,
                status.do_not_disturb.map(|on| Message::SetDoNotDisturb(!on)),
                None,
            ),
            tile(
                p,
                icons::BELL,
                "Notifications",
                "See all".to_string(),
                false,
                Some(Message::OpenPage(QuickPage::Notifications)),
                None,
            ),
        ]
        .spacing(space::SM),
    ]
    .spacing(space::SM);

    let mut body = Column::new().spacing(space::LG).push(tiles);

    if status.volume.is_some() {
        body = body.push(
            row![
                button(icon(
                    if sound_muted {
                        icons::VOLUME_MUTE
                    } else {
                        icons::VOLUME
                    },
                    18.0,
                    muted
                ))
                .padding(space::XS)
                .style(style::ghost(p, false, radius::CONTROL))
                .on_press(Message::ToggleMute),
                slider(0.0..=100.0, shell.volume, Message::Volume)
                    .on_release(Message::VolumeReleased)
                    .style(style::level(p)),
                text(format!("{:.0}", shell.volume))
                    .size(type_size::CAPTION)
                    .color(muted)
                    .width(28),
                // Choose where sound plays, as the arrow on Windows does.
                with_tooltip(
                    p,
                    button(icon(icons::CHEVRON_RIGHT, 16.0, muted))
                        .padding(space::XS)
                        .style(style::ghost(p, false, radius::CONTROL))
                        .on_press(Message::OpenPage(QuickPage::Sound))
                        .into(),
                    "Sound output",
                ),
            ]
            .spacing(space::MD)
            .align_y(Alignment::Center),
        );
    }
    if status.brightness.is_some() {
        body = body.push(
            row![
                container(icon(icons::SUN, 18.0, muted)).padding(space::XS),
                slider(5.0..=100.0, shell.brightness, Message::Brightness)
                    .on_release(Message::BrightnessReleased)
                    .style(style::level(p)),
                text(format!("{:.0}", shell.brightness))
                    .size(type_size::CAPTION)
                    .color(muted)
                    .width(28),
            ]
            .spacing(space::MD)
            .align_y(Alignment::Center),
        );
    }

    let mut footer = Row::new().spacing(space::SM).align_y(Alignment::Center);
    if let Some(battery) = status.battery {
        let state = if battery.charging { ", charging" } else { "" };
        footer = footer.push(
            row![
                icon(
                    if battery.charging {
                        icons::CHARGING
                    } else {
                        icons::BATTERY
                    },
                    18.0,
                    muted
                ),
                text(format!("{}%{state}", battery.percent)).size(type_size::CAPTION + 1.0),
            ]
            .spacing(space::SM)
            .align_y(Alignment::Center),
        );
    }
    footer = footer.push(gap::horizontal());
    let glass = if shell.config.appearance.glass {
        "Glass: on"
    } else {
        "Glass: off"
    };
    footer = footer.push(link_button(p, glass, Message::ToggleGlass));
    footer = footer.push(link_button(
        p,
        "All settings",
        Message::Run(&["horizon-settings"]),
    ));
    body = body.push(footer);
    push_status(shell, body).into()
}

/// "Working…" and the last problem, under a page.
fn push_status<'a>(shell: &'a Shell, mut body: Column<'a, Message>) -> Column<'a, Message> {
    let p = shell.palette();
    if shell.busy {
        body = body.push(
            text("Working\u{2026}")
                .size(type_size::CAPTION)
                .color(color(p.text_muted)),
        );
    }
    if let Some(problem) = &shell.problem {
        body = body.push(
            text(problem)
                .size(type_size::CAPTION + 1.0)
                .color(color(p.danger)),
        );
    }
    body
}

fn link_button<'a>(p: Palette, label: &'a str, message: Message) -> Element<'a, Message> {
    button(text(label).size(type_size::CAPTION + 1.0).color(color(p.accent)))
        .padding([space::XS, space::SM])
        .style(style::ghost(p, false, radius::CONTROL))
        .on_press(message)
        .into()
}

fn action_button<'a>(
    p: Palette,
    label: &'a str,
    primary: bool,
    message: Option<Message>,
) -> Element<'a, Message> {
    let ink = if primary { p.on_accent } else { p.text };
    button(text(label).size(type_size::BODY).color(color(ink)))
        .padding([space::SM, space::LG])
        .style(style::tile(p, primary))
        .on_press_maybe(message)
        .into()
}

/// An on/off switch: whether it is on, and the message for a new state.
type Switch = (bool, fn(bool) -> Message);

/// The title row of a page: a back arrow, the name, and an on/off switch.
fn page_header<'a>(p: Palette, title: &'a str, switch: Option<Switch>) -> Element<'a, Message> {
    let mut header = row![
        button(icon(icons::CHEVRON_LEFT, 18.0, color(p.text)))
            .padding(space::XS)
            .style(style::ghost(p, false, radius::CONTROL))
            .on_press(Message::OpenPage(QuickPage::Main)),
        text(title).size(type_size::BODY + 2.0).font(MEDIUM),
        gap::horizontal(),
    ]
    .spacing(space::SM)
    .align_y(Alignment::Center);
    if let Some((on, message)) = switch {
        header = header.push(toggler(on).on_toggle(message).size(20.0));
    }
    header.into()
}

/// The Wi-Fi page: networks in range. Choosing one shows Connect (with a
/// password field when one is needed, and any problem right under it),
/// or Disconnect and Forget for the network in use.
fn wifi_page(shell: &Shell) -> Element<'_, Message> {
    let p = shell.palette();
    let muted = color(p.text_muted);
    let wifi_on = shell.status.wifi == Some(true);
    let mut body = Column::new().spacing(space::MD).push(page_header(
        p,
        "Wi-Fi",
        shell
            .status
            .wifi
            .map(|on| (on, Message::SetWifi as fn(bool) -> Message)),
    ));

    if !wifi_on {
        body = body.push(
            text("Turn on Wi-Fi to see the networks around you.")
                .size(type_size::CAPTION + 1.0)
                .color(muted),
        );
        return push_status(shell, body).into();
    }
    if shell.networks.is_empty() {
        body = body.push(
            text("Looking for networks\u{2026}")
                .size(type_size::CAPTION + 1.0)
                .color(muted),
        );
        return push_status(shell, body).into();
    }

    let mut list = Column::new().spacing(2.0);
    for network in &shell.networks {
        let detail = match (network.active, network.saved, network.security) {
            (true, _, Security::Open) => "Connected, open",
            (true, _, _) => "Connected, secured",
            (false, true, _) => "Saved",
            (false, false, Security::Open) => "Open",
            (false, false, Security::Password) => "Secured",
            (false, false, Security::Enterprise) => "Company login",
        };
        let picked = shell.picked.as_ref() == Some(&network.name);
        let strong = if network.signal >= 40 {
            color(p.text)
        } else {
            muted
        };
        let mut line = row![
            icon(icons::WIFI, 18.0, strong),
            column![
                text(shortened(&network.name, 30))
                    .size(type_size::BODY)
                    .wrapping(Wrapping::None),
                text(detail).size(type_size::CAPTION).color(if network.active {
                    color(p.accent)
                } else {
                    muted
                }),
            ]
            .spacing(1.0)
            .width(Fill),
        ]
        .spacing(space::MD)
        .align_y(Alignment::Center);
        if network.security != Security::Open {
            line = line.push(icon(icons::LOCK, 14.0, muted));
        }
        let mut entry = Column::new().push(
            button(line)
                .width(Fill)
                .padding([space::SM, space::MD])
                .style(style::ghost(p, picked || network.active, radius::CONTROL))
                .on_press(Message::PickNetwork(network.name.clone())),
        );
        if picked {
            entry = entry.push(network_actions(shell, network));
        }
        list = list.push(entry);
    }
    body = body.push(container(scrollable(list).height(iced::Length::Shrink)).max_height(320));
    push_status(shell, body).into()
}

/// Under the chosen network: the password field (with what went wrong right
/// under it) and the buttons.
fn network_actions<'a>(
    shell: &'a Shell,
    network: &'a horizon_core::system::WifiNetwork,
) -> Element<'a, Message> {
    let p = shell.palette();
    let mut actions = Column::new().spacing(space::SM).padding([space::SM, space::MD]);
    if network.active {
        let mut buttons = row![gap::horizontal()].spacing(space::SM);
        if network.saved {
            buttons = buttons.push(action_button(
                p,
                "Forget",
                false,
                (!shell.busy).then(|| Message::WifiForget(network.name.clone())),
            ));
        }
        buttons = buttons.push(action_button(
            p,
            "Disconnect",
            false,
            (!shell.busy).then(|| Message::WifiDisconnect(network.name.clone())),
        ));
        return actions.push(buttons).into();
    }
    let asks_password = crate::needs_password(network);
    if asks_password {
        let ready = !shell.password.is_empty() && !shell.busy;
        actions = actions.push(
            text_input("Enter the network password", &shell.password)
                .id(PASSWORD_ID)
                .secure(true)
                .size(type_size::BODY)
                .padding([space::SM, space::MD])
                .style(style::password_field(p))
                .on_input(Message::Password)
                .on_submit_maybe(ready.then_some(Message::Connect)),
        );
    }
    if let Some(problem) = &shell.wifi_problem {
        actions = actions.push(
            text(problem)
                .size(type_size::CAPTION + 1.0)
                .color(color(p.danger)),
        );
    }
    let ready = !shell.busy && (!asks_password || !shell.password.is_empty());
    let label = if shell.busy {
        "Connecting\u{2026}"
    } else {
        "Connect"
    };
    let mut buttons = row![gap::horizontal()].spacing(space::SM);
    if network.saved {
        buttons = buttons.push(action_button(
            p,
            "Forget",
            false,
            (!shell.busy).then(|| Message::WifiForget(network.name.clone())),
        ));
    }
    buttons = buttons.push(action_button(p, label, true, ready.then_some(Message::Connect)));
    actions.push(buttons).into()
}

/// The Bluetooth page: connected and paired devices, then devices nearby.
fn bluetooth_page(shell: &Shell) -> Element<'_, Message> {
    let p = shell.palette();
    let muted = color(p.text_muted);
    let on = shell.status.bluetooth == Some(true);
    let mut body = Column::new().spacing(space::MD).push(page_header(
        p,
        "Bluetooth",
        shell
            .status
            .bluetooth
            .map(|on| (on, Message::SetBluetooth as fn(bool) -> Message)),
    ));
    if !on {
        body = body.push(
            text("Turn on Bluetooth to connect headphones, speakers, a mouse or a keyboard.")
                .size(type_size::CAPTION + 1.0)
                .color(muted),
        );
        return push_status(shell, body).into();
    }

    let mut list = Column::new().spacing(2.0);
    for device in &shell.bluetooth_devices {
        let detail = match (device.connected, device.paired) {
            (true, _) => "Connected",
            (false, true) => "Paired",
            (false, false) => "Not paired",
        };
        let picked = shell.picked_device.as_ref() == Some(&device.address);
        let line = row![
            icon(
                icons::BLUETOOTH,
                18.0,
                if device.paired { color(p.text) } else { muted }
            ),
            column![
                text(shortened(&device.name, 30))
                    .size(type_size::BODY)
                    .wrapping(Wrapping::None),
                text(detail).size(type_size::CAPTION).color(if device.connected {
                    color(p.accent)
                } else {
                    muted
                }),
            ]
            .spacing(1.0)
            .width(Fill),
        ]
        .spacing(space::MD)
        .align_y(Alignment::Center);
        let mut entry = Column::new().push(
            button(line)
                .width(Fill)
                .padding([space::SM, space::MD])
                .style(style::ghost(p, picked || device.connected, radius::CONTROL))
                .on_press(Message::PickDevice(device.address.clone())),
        );
        if picked {
            let idle = !shell.busy;
            let mut buttons = row![gap::horizontal()].spacing(space::SM);
            if device.paired {
                buttons = buttons.push(action_button(
                    p,
                    "Forget",
                    false,
                    idle.then(|| Message::BluetoothForget(device.address.clone())),
                ));
            }
            buttons = if device.connected {
                buttons.push(action_button(
                    p,
                    "Disconnect",
                    false,
                    idle.then(|| Message::BluetoothDisconnect(device.address.clone())),
                ))
            } else {
                let label = if device.paired {
                    "Connect"
                } else {
                    "Pair and connect"
                };
                buttons.push(action_button(
                    p,
                    label,
                    true,
                    idle.then(|| Message::BluetoothConnect(device.address.clone())),
                ))
            };
            entry = entry.push(container(buttons).padding([space::SM, space::MD]));
        }
        list = list.push(entry);
    }
    if shell.bluetooth_devices.is_empty() && !shell.bluetooth_scanning {
        list = list.push(
            text("No devices found. Put your device in pairing mode, then search again.")
                .size(type_size::CAPTION + 1.0)
                .color(muted),
        );
    }
    body = body.push(container(scrollable(list).height(iced::Length::Shrink)).max_height(300));

    let searching: Element<'_, Message> = if shell.bluetooth_scanning {
        text("Looking for devices nearby\u{2026}")
            .size(type_size::CAPTION + 1.0)
            .color(muted)
            .into()
    } else {
        link_button(p, "Search again", Message::OpenPage(QuickPage::Bluetooth))
    };
    body = body.push(
        row![
            searching,
            gap::horizontal(),
            link_button(p, "More Bluetooth settings", Message::BluetoothMore)
        ]
        .align_y(Alignment::Center),
    );
    push_status(shell, body).into()
}

/// The Sound page: where sound plays.
fn sound_page(shell: &Shell) -> Element<'_, Message> {
    let p = shell.palette();
    let muted = color(p.text_muted);
    let mut body = Column::new()
        .spacing(space::MD)
        .push(page_header(p, "Sound output", None));
    if shell.sound_outputs.is_empty() {
        body = body.push(
            text("Looking for speakers and headphones\u{2026}")
                .size(type_size::CAPTION + 1.0)
                .color(muted),
        );
    }
    let mut list = Column::new().spacing(2.0);
    for output in &shell.sound_outputs {
        let mark: Element<'_, Message> = if output.default {
            icon(icons::CHECK, 16.0, color(p.accent)).into()
        } else {
            gap::horizontal().width(16).into()
        };
        list = list.push(
            button(
                row![
                    icon(icons::VOLUME, 18.0, color(p.text)),
                    text(shortened(&output.name, 34))
                        .size(type_size::BODY)
                        .wrapping(Wrapping::None)
                        .width(Fill),
                    mark,
                ]
                .spacing(space::MD)
                .align_y(Alignment::Center),
            )
            .width(Fill)
            .padding([space::SM, space::MD])
            .style(style::ghost(p, output.default, radius::CONTROL))
            .on_press_maybe((!output.default && !shell.busy).then_some(Message::SetSoundOutput(output.id))),
        );
    }
    body = body.push(container(scrollable(list).height(iced::Length::Shrink)).max_height(300));
    push_status(shell, body).into()
}

/// Notifications apps showed, newest first, with Do not disturb.
fn notifications_page(shell: &Shell) -> Element<'_, Message> {
    let p = shell.palette();
    let muted = color(p.text_muted);
    let mut body = Column::new()
        .spacing(space::MD)
        .push(page_header(p, "Notifications", None));
    if let Some(quiet) = shell.status.do_not_disturb {
        let mut words = column![text("Do not disturb").size(type_size::BODY)].spacing(2.0);
        if quiet {
            words = words.push(
                text("No pop-ups; new notifications are only listed here.")
                    .size(type_size::CAPTION)
                    .color(muted),
            );
        }
        body = body.push(
            row![
                icon(
                    if quiet { icons::BELL_OFF } else { icons::BELL },
                    18.0,
                    color(p.text)
                ),
                words.width(Fill),
                toggler(quiet).on_toggle(Message::SetDoNotDisturb).size(20.0),
            ]
            .spacing(space::MD)
            .align_y(Alignment::Center),
        );
    }
    if shell.notifications.is_empty() {
        body = body.push(
            text("No new notifications")
                .size(type_size::CAPTION + 1.0)
                .color(muted),
        );
        return push_status(shell, body).into();
    }
    let mut list = Column::new().spacing(space::SM);
    for note in &shell.notifications {
        let mut words = column![
            text(note.app.clone()).size(type_size::CAPTION).color(muted),
            text(note.summary.clone()).size(type_size::BODY).font(MEDIUM),
        ]
        .spacing(2.0)
        .width(Fill);
        if !note.body.is_empty() {
            words = words.push(text(shortened(&note.body, 160)).size(type_size::CAPTION + 1.0));
        }
        list = list.push(
            container(
                row![
                    words,
                    button(icon(icons::CLOSE, 14.0, muted))
                        .padding(space::XS)
                        .style(style::ghost(p, false, radius::CONTROL))
                        .on_press(Message::ClearNotifications(vec![note.id])),
                ]
                .spacing(space::SM),
            )
            .width(Fill)
            .padding([space::SM, space::MD])
            .style(move |_| style::card(p)),
        );
    }
    body = body.push(container(scrollable(list).height(iced::Length::Shrink)).max_height(360));
    let all: Vec<u32> = shell.notifications.iter().map(|n| n.id).collect();
    body = body.push(row![
        gap::horizontal(),
        link_button(p, "Clear all", Message::ClearNotifications(all))
    ]);
    push_status(shell, body).into()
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
