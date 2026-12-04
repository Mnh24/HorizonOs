//! Clipboard & Emoji: what was copied lately (Win+V) and every emoji
//! (Win+.). Picking one copies it and closes the window; Ctrl+V pastes it.

use horizon_core::clipboard::{self, Clip, Emoji, GROUPS};
use horizon_core::theme::{space, type_size, Palette, Scheme};
use horizon_ui as ui;
use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, row, scrollable, text, text_input, Column, Row};
use iced::{Alignment, Element, Fill, Task};

const SEARCH_ID: &str = "search";
const CROSS: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="#000" stroke-width="2.2" stroke-linecap="round"><path d="M6 6l12 12M18 6L6 18"/></svg>"##;
/// The colour emoji font (noto-fonts-emoji), so no emoji is drawn in
/// black and white by another font.
const EMOJI_FONT: iced::Font = iced::Font::with_name("Noto Color Emoji");
/// How many emoji a search shows at most (keeps the window quick).
const MAX_FOUND: usize = 240;

fn main() -> iced::Result {
    ui::app(
        "Clipboard",
        (460.0, 560.0),
        Picker::new,
        Picker::update,
        Picker::view,
        |picker: &Picker| ui::iced_theme(picker.scheme),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Clipboard,
    Emoji,
}

#[derive(Debug, Clone)]
enum Message {
    Tab(Tab),
    HistoryRead(Vec<Clip>),
    EmojisRead(Vec<Emoji>),
    Pick(Clip),
    Delete(Clip),
    ClearAll,
    Query(String),
    Group(usize),
    PickEmoji(String),
    FirstEmoji,
    Done(Result<(), String>),
    Changed(Result<(), String>),
}

struct Picker {
    scheme: Scheme,
    glass: bool,
    tab: Tab,
    history: Option<Vec<Clip>>,
    emojis: Vec<Emoji>,
    query: String,
    group: usize,
    problem: Option<String>,
}

impl Picker {
    fn new() -> (Self, Task<Message>) {
        let config = ui::load_config();
        let tab = match std::env::args().nth(1).as_deref() {
            Some("emoji") => Tab::Emoji,
            _ => Tab::Clipboard,
        };
        let picker = Self {
            scheme: ui::scheme(&config),
            glass: config.appearance.glass,
            tab,
            history: None,
            emojis: Vec::new(),
            query: String::new(),
            group: 0,
            problem: None,
        };
        let mut tasks = vec![
            ui::background(clipboard::history).map(Message::HistoryRead),
            ui::background(clipboard::emojis).map(Message::EmojisRead),
        ];
        if tab == Tab::Emoji {
            tasks.push(iced::widget::operation::focus(SEARCH_ID));
        }
        (picker, Task::batch(tasks))
    }

    fn palette(&self) -> Palette {
        ui::palette(self.scheme, self.glass)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Tab(tab) => {
                self.tab = tab;
                if tab == Tab::Emoji {
                    return iced::widget::operation::focus(SEARCH_ID);
                }
            }
            Message::HistoryRead(history) => self.history = Some(history),
            Message::EmojisRead(emojis) => self.emojis = emojis,
            Message::Pick(clip) => {
                return ui::background(move || clipboard::copy_clip(&clip)).map(Message::Done)
            }
            Message::Delete(clip) => {
                if let Some(history) = &mut self.history {
                    history.retain(|c| c != &clip);
                }
                return ui::background(move || clipboard::delete_clip(&clip)).map(Message::Changed);
            }
            Message::ClearAll => {
                self.history = Some(Vec::new());
                return ui::background(clipboard::clear_history).map(Message::Changed);
            }
            Message::Query(query) => self.query = query,
            Message::Group(group) => {
                self.group = group;
                self.query.clear();
            }
            Message::PickEmoji(emoji) => {
                return ui::background(move || clipboard::copy(emoji.as_bytes())).map(Message::Done);
            }
            Message::FirstEmoji => {
                if let Some(first) = self.shown_emojis().first() {
                    return self.update(Message::PickEmoji(first.text.clone()));
                }
            }
            Message::Done(Ok(())) => return iced::exit(),
            Message::Done(Err(problem)) | Message::Changed(Err(problem)) => self.problem = Some(problem),
            Message::Changed(Ok(())) => {}
        }
        Task::none()
    }

    fn shown_emojis(&self) -> Vec<&Emoji> {
        if self.query.trim().is_empty() {
            self.emojis.iter().filter(|e| e.group == self.group).collect()
        } else {
            let mut found = clipboard::search_emoji(&self.emojis, &self.query);
            found.truncate(MAX_FOUND);
            found
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let p = self.palette();
        let tab = |label: &'static str, which: Tab| {
            button(text(label).size(type_size::BODY))
                .padding([space::SM, space::LG])
                .style(chosen(p, self.tab == which))
                .on_press(Message::Tab(which))
        };
        let mut page =
            column![row![tab("Clipboard", Tab::Clipboard), tab("Emoji", Tab::Emoji)].spacing(space::SM)]
                .spacing(space::MD);
        if let Some(problem) = &self.problem {
            page = page.push(ui::problem(p, problem.as_str()));
        }
        page = page.push(match self.tab {
            Tab::Clipboard => self.clipboard_page(p),
            Tab::Emoji => self.emoji_page(p),
        });
        ui::window(p, container(page).padding(space::LG))
    }

    fn clipboard_page(&self, p: Palette) -> Element<'_, Message> {
        let Some(history) = &self.history else {
            return ui::note(p, "Reading\u{2026}");
        };
        if history.is_empty() {
            return column![
                ui::heading("Nothing copied yet"),
                ui::note(
                    p,
                    "Things you copy with Ctrl+C show up here. Click one to copy it again, then press Ctrl+V to paste it."
                ),
            ]
            .spacing(space::SM)
            .into();
        }
        let mut list = Column::new().spacing(space::SM);
        for clip in history {
            let words = text(clip.preview.clone())
                .size(type_size::BODY)
                .wrapping(Wrapping::WordOrGlyph);
            let label: Element<'_, Message> = if clip.picture {
                text("Picture").size(type_size::BODY).font(ui::MEDIUM).into()
            } else {
                words.into()
            };
            let card = button(container(label).max_height(66).width(Fill).clip(true))
                .width(Fill)
                .padding([space::MD, space::LG])
                .style(ui::card_button(p))
                .on_press(Message::Pick(clip.clone()));
            let cross = iced::widget::svg(iced::widget::svg::Handle::from_memory(CROSS))
                .width(14)
                .height(14)
                .style(move |_, _| iced::widget::svg::Style {
                    color: Some(ui::color(p.text)),
                });
            let remove = button(cross)
                .padding([space::SM, space::MD])
                .style(ui::card_button(p))
                .on_press(Message::Delete(clip.clone()));
            list = list.push(row![card, remove].spacing(space::XS).align_y(Alignment::Center));
        }
        column![
            row![
                container(ui::note(p, "Click to copy, then Ctrl+V to paste.")).width(Fill),
                ui::secondary(p, "Clear all", Some(Message::ClearAll)),
            ]
            .align_y(Alignment::Center),
            scrollable(list.padding(iced::Padding::ZERO.right(14.0))).height(Fill),
        ]
        .spacing(space::SM)
        .into()
    }

    fn emoji_page(&self, p: Palette) -> Element<'_, Message> {
        let search = text_input("Search emoji, for example heart or cat", &self.query)
            .id(SEARCH_ID)
            .on_input(Message::Query)
            .on_submit(Message::FirstEmoji)
            .padding(space::SM)
            .size(type_size::BODY)
            .style(ui::field(p));
        let mut groups = Row::new().spacing(space::XS);
        for (index, (_, short)) in GROUPS.iter().enumerate() {
            let on = self.query.trim().is_empty() && self.group == index;
            groups = groups.push(
                button(text(*short).size(type_size::CAPTION))
                    .padding([space::XS, space::SM])
                    .style(chosen(p, on))
                    .on_press(Message::Group(index)),
            );
        }
        let shown = self.shown_emojis();
        let mut grid = Row::new().spacing(2.0);
        for emoji in &shown {
            grid = grid.push(
                iced::widget::tooltip(
                    button(text(emoji.text.clone()).size(26.0).font(EMOJI_FONT).center())
                        .width(46)
                        .height(46)
                        .padding(0)
                        .style(ui::list_button(p, false))
                        .on_press(Message::PickEmoji(emoji.text.clone())),
                    container(text(emoji.name.clone()).size(type_size::CAPTION))
                        .padding([space::XS, space::SM])
                        .style(move |_| ui::card(p)),
                    iced::widget::tooltip::Position::Bottom,
                )
                .delay(std::time::Duration::from_millis(400)),
            );
        }
        let body: Element<'_, Message> = if shown.is_empty() {
            ui::note(p, "No emoji found.")
        } else {
            scrollable(grid.padding(iced::Padding::ZERO.right(14.0)).wrap())
                .height(Fill)
                .into()
        };
        column![
            search,
            scrollable(groups).direction(scrollable::Direction::Horizontal(
                scrollable::Scrollbar::new()
                    .width(4)
                    .scroller_width(4)
                    .spacing(space::XS)
            )),
            body
        ]
        .spacing(space::SM)
        .into()
    }
}

fn chosen(p: Palette, on: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
    move |theme, status| {
        if on {
            ui::accent_button(p)(theme, status)
        } else {
            ui::card_button(p)(theme, status)
        }
    }
}
