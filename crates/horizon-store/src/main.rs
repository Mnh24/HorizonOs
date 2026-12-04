//! Software: the HorizonOS app store. Search, install and remove apps with
//! one click, from Arch Linux and Flathub (see `horizon_core::store`).

use horizon_core::settings::WRONG_PASSWORD;
use horizon_core::store::{self, Package, Source};
use horizon_core::theme::{space, type_size, Palette, Scheme};
use horizon_ui as ui;
use iced::widget::{column, container, row, scrollable, text, text_input, Column};
use iced::{Alignment, Element, Fill, Task};

const SEARCH_ID: &str = "search";
const PASSWORD_ID: &str = "password";

fn main() -> iced::Result {
    ui::app(
        "Software",
        (820.0, 620.0),
        Store::new,
        Store::update,
        Store::view,
        |store: &Store| ui::iced_theme(store.scheme),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Install,
    Remove,
}

impl Action {
    fn doing(self) -> &'static str {
        match self {
            Action::Install => "Installing",
            Action::Remove => "Removing",
        }
    }
}

#[derive(Debug, Clone)]
enum Message {
    Query(String),
    Search,
    Found(u64, Vec<Package>),
    Start(Action, Package),
    Password(String),
    Confirm,
    Cancel,
    Done(Result<(), String>),
    Open(Package),
}

/// Work in progress or waiting for the password.
#[derive(Debug, Clone)]
struct Job {
    action: Action,
    package: Package,
    asking: bool,
}

struct Store {
    scheme: Scheme,
    glass: bool,
    query: String,
    /// Bumped with each search, so late answers to old searches are ignored.
    search_number: u64,
    searching: bool,
    results: Vec<Package>,
    job: Option<Job>,
    password: String,
    problem: Option<String>,
    done: Option<String>,
}

impl Store {
    fn new() -> (Self, Task<Message>) {
        let config = ui::load_config();
        let query = std::env::args().nth(1).unwrap_or_default();
        let mut store = Self {
            scheme: ui::scheme(&config),
            glass: config.appearance.glass,
            query,
            search_number: 0,
            searching: false,
            results: Vec::new(),
            job: None,
            password: String::new(),
            problem: None,
            done: None,
        };
        let search = store.search();
        (
            store,
            Task::batch([search, iced::widget::operation::focus(SEARCH_ID)]),
        )
    }

    fn palette(&self) -> Palette {
        ui::palette(self.scheme, self.glass)
    }

    fn search(&mut self) -> Task<Message> {
        self.search_number += 1;
        self.searching = true;
        let (number, query) = (self.search_number, self.query.clone());
        ui::background(move || store::search(&query)).map(move |found| Message::Found(number, found))
    }

    fn run(&mut self, job: Job) -> Task<Message> {
        let password = std::mem::take(&mut self.password);
        let (action, package) = (job.action, job.package.clone());
        self.job = Some(Job { asking: false, ..job });
        self.problem = None;
        ui::background(move || match action {
            Action::Install => store::install(&package, &password),
            Action::Remove => store::remove(&package, &password),
        })
        .map(Message::Done)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Query(query) => self.query = query,
            Message::Search => return self.search(),
            Message::Found(number, found) => {
                if number == self.search_number {
                    self.searching = false;
                    self.results = found;
                }
            }
            Message::Start(action, package) => {
                self.done = None;
                self.problem = None;
                if let (Action::Remove, Some(reason)) = (action, store::protected(&package)) {
                    self.problem = Some(format!("{} cannot be removed: {reason}.", package.name));
                    return Task::none();
                }
                let job = Job {
                    action,
                    package,
                    asking: true,
                };
                if !job.package.source.needs_password() {
                    return self.run(job);
                }
                self.job = Some(job);
                self.password.clear();
                return iced::widget::operation::focus(PASSWORD_ID);
            }
            Message::Password(password) => self.password = password,
            Message::Confirm => {
                if let Some(job) = self.job.clone().filter(|j| j.asking && !self.password.is_empty()) {
                    return self.run(job);
                }
            }
            Message::Cancel => {
                self.job = None;
                self.password.clear();
            }
            Message::Done(result) => {
                let Some(job) = self.job.take() else {
                    return Task::none();
                };
                match result {
                    Ok(()) => {
                        let verb = match (job.action, job.package.source) {
                            (Action::Install, Source::Gaming) => "is being set up in the new window",
                            (Action::Install, _) => "is installed. Find it in the Start menu.",
                            (Action::Remove, _) => "is removed.",
                        };
                        self.done = Some(format!("{} {verb}", job.package.name));
                        for package in &mut self.results {
                            if package.id == job.package.id && package.source == job.package.source {
                                package.installed = job.action == Action::Install;
                            }
                        }
                    }
                    Err(problem) if problem == WRONG_PASSWORD => {
                        self.problem = Some(problem);
                        self.job = Some(Job { asking: true, ..job });
                        return iced::widget::operation::focus(PASSWORD_ID);
                    }
                    Err(problem) => {
                        self.problem = Some(format!(
                            "{} {} did not work: {problem}",
                            job.action.doing(),
                            job.package.name
                        ));
                    }
                }
            }
            Message::Open(package) => {
                let command: Vec<&str> = match package.source {
                    Source::Flathub => vec!["flatpak", "run", &package.id],
                    _ => vec![package.id.as_str()],
                };
                if let Err(problem) = ui::spawn(&command) {
                    self.problem = Some(problem);
                }
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let p = self.palette();
        let busy = self.job.as_ref().is_some_and(|j| !j.asking);
        let search = text_input(
            "Search for apps, for example Spotify or photo editor",
            &self.query,
        )
        .id(SEARCH_ID)
        .on_input(Message::Query)
        .on_submit(Message::Search)
        .padding(space::MD)
        .size(type_size::BODY + 1.0)
        .style(ui::field(p));

        let mut page = column![
            ui::title("Software"),
            row![search, ui::primary(p, "Search", Some(Message::Search))]
                .spacing(space::SM)
                .align_y(Alignment::Center),
        ]
        .spacing(space::MD);

        if let Some(job) = &self.job {
            page = page.push(self.job_card(p, job));
        }
        if let Some(problem) = &self.problem {
            page = page.push(ui::problem(p, problem.as_str()));
        }
        if let Some(done) = &self.done {
            page = page.push(
                text(done.as_str())
                    .size(type_size::BODY)
                    .color(ui::color(p.accent)),
            );
        }

        let heading = if self.query.trim().is_empty() {
            "Popular apps".to_string()
        } else if self.searching {
            "Searching\u{2026}".to_string()
        } else {
            format!("Results for \u{201c}{}\u{201d}", self.query.trim())
        };
        page = page.push(ui::heading(heading));
        if !self.searching && self.results.is_empty() {
            page = page.push(ui::note(p, "Nothing found. Try another word."));
        }

        let mut list = Column::new().spacing(space::SM);
        for package in &self.results {
            list = list.push(app_card(p, package, busy));
        }
        page = page.push(scrollable(list.padding(iced::Padding::ZERO.right(14.0))).height(Fill));
        ui::window(p, container(page).padding(space::XL))
    }

    fn job_card<'a>(&'a self, p: Palette, job: &'a Job) -> Element<'a, Message> {
        let name = &job.package.name;
        if !job.asking {
            return container(
                column![
                    text(format!("{} {name}\u{2026}", job.action.doing())).size(type_size::BODY),
                    ui::note(p, "This can take a few minutes on a slow connection."),
                ]
                .spacing(space::XS),
            )
            .width(Fill)
            .padding(space::LG)
            .style(move |_| ui::card(p))
            .into();
        }
        let verb = match job.action {
            Action::Install => "install",
            Action::Remove => "remove",
        };
        container(
            column![
                text(format!("Type your password to {verb} {name}")).size(type_size::BODY),
                row![
                    text_input("Password", &self.password)
                        .id(PASSWORD_ID)
                        .secure(true)
                        .on_input(Message::Password)
                        .on_submit(Message::Confirm)
                        .padding(space::SM)
                        .width(280)
                        .style(ui::field(p)),
                    ui::primary(
                        p,
                        "Allow",
                        (!self.password.is_empty()).then_some(Message::Confirm)
                    ),
                    ui::secondary(p, "Cancel", Some(Message::Cancel)),
                ]
                .spacing(space::SM)
                .align_y(Alignment::Center),
            ]
            .spacing(space::SM),
        )
        .width(Fill)
        .padding(space::LG)
        .style(move |_| ui::card(p))
        .into()
    }
}

/// One app: initial, name, summary, where it comes from, and its buttons.
fn app_card(p: Palette, package: &Package, busy: bool) -> Element<'_, Message> {
    let initial = package
        .name
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .to_string();
    let badge = container(text(initial).size(type_size::TITLE).color(ui::color(p.on_accent)))
        .center_x(44)
        .center_y(44)
        .style(move |_| container::Style {
            background: Some(ui::color(p.accent).into()),
            border: iced::border::rounded(10.0),
            ..container::Style::default()
        });
    let mut buttons = row![].spacing(space::SM).align_y(Alignment::Center);
    if package.installed {
        if package.source != Source::Gaming {
            buttons = buttons.push(ui::secondary(p, "Open", Some(Message::Open(package.clone()))));
        }
        buttons = buttons.push(ui::secondary(
            p,
            "Remove",
            (!busy).then(|| Message::Start(Action::Remove, package.clone())),
        ));
    } else {
        buttons = buttons.push(ui::primary(
            p,
            "Install",
            (!busy).then(|| Message::Start(Action::Install, package.clone())),
        ));
    }
    container(
        row![
            badge,
            column![
                text(package.name.clone())
                    .size(type_size::BODY + 1.0)
                    .font(ui::MEDIUM),
                text(package.summary.clone()).size(type_size::CAPTION + 1.0),
                text(package.source.label())
                    .size(type_size::CAPTION)
                    .color(ui::color(p.text_muted)),
            ]
            .spacing(2.0)
            .width(Fill),
            buttons,
        ]
        .spacing(space::MD)
        .align_y(Alignment::Center),
    )
    .width(Fill)
    .padding([space::MD, space::LG])
    .style(move |_| ui::card(p))
    .into()
}
