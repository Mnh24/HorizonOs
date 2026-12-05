//! Install HorizonOS: a window like Windows Setup. Choose where to install
//! (with Delete, New and Format for partitions, so HorizonOS can go next to
//! Windows), make an account, and watch the copy. The work is done by the
//! `horizon-install` script, which this window starts as the administrator.

use std::io::Read;
use std::process::{Command, Stdio};

use horizon_core::disks::{self, Disk, Space, FORMATS};
use horizon_core::theme::{space, type_size, Palette, Scheme};
use horizon_ui as ui;
use iced::widget::{
    button, column, combo_box, container, pick_list, progress_bar, row, scrollable, text, text_input,
    toggler, Column,
};
use iced::{Alignment, Element, Fill, Task};

fn main() -> iced::Result {
    ui::app(
        "Install HorizonOS",
        (860.0, 640.0),
        Installer::new,
        Installer::update,
        Installer::view,
        |installer: &Installer| ui::iced_theme(installer.scheme),
    )
}

/// Lists only loop devices and pretends to install, for trying the window.
fn test_mode() -> bool {
    std::env::var("HORIZON_INSTALLER_TEST").as_deref() == Ok("1")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Welcome,
    Where,
    Account,
    Ready,
    Installing,
    Done,
}

/// A change to the disks that waits for "Yes".
#[derive(Debug, Clone, PartialEq, Eq)]
enum Change {
    Delete,
    Format,
    New,
    /// Delete every partition (a new, empty partition table).
    Clear,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Format(&'static str, &'static str);

impl std::fmt::Display for Format {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.1)
    }
}

#[derive(Debug, Clone)]
enum Message {
    Go(Page),
    DisksRead(Result<Vec<Disk>, String>),
    Refresh,
    Pick(usize, usize),
    PickDisk(usize),
    Ask(Change),
    NewSize(String),
    NewFormat(Format),
    Confirm,
    Cancel,
    Changed(Result<(), String>),
    Name(String),
    Password(String),
    Again(String),
    Computer(String),
    AutoLogin(bool),
    Zone(String),
    SecondLayout(LayoutChoice),
    Install,
    Progress(Progress),
    Restart,
}

/// A keyboard language to type in besides English.
#[derive(Debug, Clone, PartialEq, Eq)]
struct LayoutChoice(Option<&'static str>);

impl std::fmt::Display for LayoutChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0 {
            None => f.write_str("None (English only)"),
            Some(id) => f.write_str(&horizon_core::config::layout_name(id)),
        }
    }
}

impl LayoutChoice {
    fn all() -> Vec<LayoutChoice> {
        std::iter::once(LayoutChoice(None))
            .chain(
                horizon_core::config::LAYOUTS
                    .iter()
                    .filter(|(id, _, _)| *id != "us")
                    .map(|(id, _, _)| LayoutChoice(Some(id))),
            )
            .collect()
    }
}

#[derive(Debug, Clone)]
enum Progress {
    Step(String),
    Percent(f32),
    Line(String),
    Finished(Result<(), String>),
}

struct Installer {
    scheme: Scheme,
    glass: bool,
    page: Page,
    disks: Option<Vec<Disk>>,
    disk: usize,
    /// The chosen partition or unallocated space on `disk`.
    picked: Option<usize>,
    asking: Option<Change>,
    new_size: String,
    new_format: Format,
    busy: bool,
    problem: Option<String>,
    name: String,
    password: String,
    again: String,
    computer: String,
    auto_login: bool,
    /// Time zones to choose from, searchable by typing.
    zones: combo_box::State<String>,
    zone: Option<String>,
    second_layout: LayoutChoice,
    step: String,
    percent: f32,
    log: Vec<String>,
    result: Option<Result<(), String>>,
}

impl Installer {
    fn new() -> (Self, Task<Message>) {
        let config = ui::load_config();
        let mut installer = Self {
            scheme: ui::scheme(&config),
            glass: config.appearance.glass,
            page: Page::Welcome,
            disks: None,
            disk: 0,
            picked: None,
            asking: None,
            new_size: String::new(),
            new_format: Format(FORMATS[0].0, FORMATS[0].1),
            busy: false,
            problem: None,
            name: String::new(),
            password: String::new(),
            again: String::new(),
            computer: "horizon".into(),
            auto_login: true,
            zones: combo_box::State::new(time_zones()),
            zone: current_zone(),
            second_layout: LayoutChoice(None),
            step: String::new(),
            percent: 0.0,
            log: Vec::new(),
            result: None,
        };
        if test_mode() {
            installer.name = "test".into();
            installer.password = "test".into();
            installer.again = "test".into();
        }
        (installer, read_disks())
    }

    fn palette(&self) -> Palette {
        ui::palette(self.scheme, self.glass)
    }

    fn current(&self) -> Option<(&Disk, &Space)> {
        let disk = self.disks.as_ref()?.get(self.disk)?;
        let space = disk.spaces.get(self.picked?)?;
        Some((disk, space))
    }

    fn account_problem(&self) -> Option<&'static str> {
        let name_ok = self.name.chars().next().is_some_and(|c| c.is_ascii_lowercase())
            && self.name.len() <= 31
            && self
                .name
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
            && self.name != "root"
            && self.name != "live";
        let computer_ok = !self.computer.is_empty()
            && self.computer.len() <= 63
            && self
                .computer
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-')
            && !self.computer.starts_with('-');
        if !name_ok {
            Some("User name: small letters and digits, starting with a letter, for example ahmed")
        } else if self.password.is_empty() {
            Some("Choose a password")
        } else if self.password != self.again {
            Some("The two passwords are not the same")
        } else if !computer_ok {
            Some("Computer name: letters, digits and -")
        } else if self.zone.is_none() {
            Some("Choose your time zone: type your city or capital, for example Baghdad")
        } else {
            None
        }
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Go(page) => {
                self.problem = None;
                self.page = page;
            }
            Message::DisksRead(result) => {
                self.busy = false;
                match result {
                    Ok(disks) => {
                        // Keep the same disk chosen when it is still there.
                        let old = self
                            .disks
                            .as_ref()
                            .and_then(|d| d.get(self.disk))
                            .map(|d| d.path.clone());
                        self.disk = old
                            .and_then(|path| disks.iter().position(|d| d.path == path))
                            .or_else(|| disks.iter().position(|d| !d.live))
                            .unwrap_or(0);
                        self.disks = Some(disks);
                    }
                    Err(problem) => self.problem = Some(problem),
                }
                self.picked = None;
            }
            Message::Refresh => {
                self.busy = true;
                return read_disks();
            }
            Message::PickDisk(index) => {
                self.disk = index;
                self.picked = None;
                self.asking = None;
                self.problem = None;
            }
            Message::Pick(disk, space) => {
                self.disk = disk;
                self.picked = Some(space);
                self.asking = None;
                self.problem = None;
            }
            Message::Ask(change) => {
                self.problem = None;
                if change == Change::New {
                    if let Some((_, space)) = self.current() {
                        self.new_size = format!(
                            "{:.1}",
                            (space.size as f64 / 1024f64.powi(3) * 10.0).floor() / 10.0
                        );
                    }
                }
                self.asking = Some(change);
            }
            Message::NewSize(size) => {
                self.new_size = size.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect()
            }
            Message::NewFormat(format) => self.new_format = format,
            Message::Cancel => self.asking = None,
            Message::Confirm => {
                let Some(change) = self.asking.take() else {
                    return Task::none();
                };
                let Some(disk) = self.disks.as_ref().and_then(|d| d.get(self.disk)).cloned() else {
                    return Task::none();
                };
                let space = self.picked.and_then(|i| disk.spaces.get(i)).cloned();
                let size = (self.new_size.parse::<f64>().unwrap_or(0.0) * 1024f64.powi(3)) as u64;
                let format = self.new_format.0;
                self.busy = true;
                return ui::background(move || match (change, space) {
                    (Change::Clear, _) => disks::new_table(&disk),
                    (Change::Delete, Some(space)) => disks::delete(&disk, &space),
                    (Change::Format, Some(space)) => disks::format_partition(&space.path, format, "Data"),
                    (Change::New, Some(space)) => {
                        let label = if format == "ext4" { "Data" } else { "DATA" };
                        disks::create(&disk, &space, size, format, label)
                    }
                    _ => Err("choose a partition first".into()),
                })
                .map(Message::Changed);
            }
            Message::Changed(result) => {
                if let Err(problem) = result {
                    self.busy = false;
                    self.problem = Some(problem);
                    return Task::none();
                }
                return read_disks();
            }
            Message::Name(name) => self.name = name.to_lowercase(),
            Message::Password(password) => self.password = password,
            Message::Again(again) => self.again = again,
            Message::Computer(computer) => self.computer = computer,
            Message::AutoLogin(on) => self.auto_login = on,
            Message::Zone(zone) => self.zone = Some(zone),
            Message::SecondLayout(choice) => self.second_layout = choice,
            Message::Install => {
                let Some((disk, space)) = self.current() else {
                    return Task::none();
                };
                let mut settings = vec![
                    ("HORIZON_DISK".to_string(), disk.path.clone()),
                    ("HORIZON_USER".to_string(), self.name.clone()),
                    ("HORIZON_HOSTNAME".to_string(), self.computer.clone()),
                    (
                        "HORIZON_AUTOLOGIN".to_string(),
                        if self.auto_login { "yes" } else { "no" }.to_string(),
                    ),
                    ("HORIZON_CONFIRM".to_string(), "ERASE".to_string()),
                    (
                        "HORIZON_TIMEZONE".to_string(),
                        self.zone.clone().unwrap_or_else(|| "UTC".into()),
                    ),
                    (
                        "HORIZON_KEYBOARD".to_string(),
                        match self.second_layout.0 {
                            Some(id) => format!("us,{id}"),
                            None => "us".into(),
                        },
                    ),
                ];
                if space.is_free() {
                    settings.push(("HORIZON_FREE_START".into(), space.start.to_string()));
                    settings.push(("HORIZON_FREE_END".into(), space.end.to_string()));
                } else {
                    settings.push(("HORIZON_PARTITION".into(), space.path.clone()));
                }
                let password = self.password.clone();
                self.page = Page::Installing;
                self.step = "Starting".into();
                self.percent = 0.0;
                self.log.clear();
                self.result = None;
                return ui::background_stream(move |send| install(settings, &password, send))
                    .map(Message::Progress);
            }
            Message::Progress(progress) => match progress {
                Progress::Step(step) => {
                    self.percent = self.percent.max(step_percent(&step));
                    self.step = step;
                }
                Progress::Percent(copy) => self.percent = self.percent.max(5.0 + copy * 0.8),
                Progress::Line(line) => {
                    self.log.push(line);
                    if self.log.len() > 200 {
                        self.log.remove(0);
                    }
                }
                Progress::Finished(result) => {
                    if result.is_ok() {
                        self.percent = 100.0;
                        self.page = Page::Done;
                    }
                    self.result = Some(result);
                }
            },
            Message::Restart => {
                let _ = Command::new("systemctl").arg("reboot").spawn();
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let p = self.palette();
        let body = match self.page {
            Page::Welcome => self.welcome(p),
            Page::Where => self.where_page(p),
            Page::Account => self.account(p),
            Page::Ready => self.ready(p),
            Page::Installing => self.installing(p),
            Page::Done => self.done(p),
        };
        ui::window(p, container(body).padding(space::XL))
    }

    fn welcome(&self, p: Palette) -> Element<'_, Message> {
        column![
            ui::title("Install HorizonOS"),
            text("HorizonOS will be copied from this USB stick to the computer. It takes 5 to 15 minutes and needs no internet.")
                .size(type_size::BODY),
            ui::note(
                p,
                "You can install it on a whole disk, or next to Windows: the next page shows the disks and their partitions, \
                 and lets you delete, create and format partitions."
            ),
            ui::note(p, "Back up anything important first: a partition you delete or install on is erased."),
            container(ui::primary(p, "Next", Some(Message::Go(Page::Where)))).align_right(Fill),
        ]
        .spacing(space::LG)
        .into()
    }

    fn where_page(&self, p: Palette) -> Element<'_, Message> {
        let mut page = column![ui::title("Where do you want to install HorizonOS?")].spacing(space::MD);
        let Some(disks) = &self.disks else {
            return page.push(ui::note(p, "Reading the disks\u{2026}")).into();
        };
        if disks.is_empty() {
            page = page.push(ui::problem(
                p,
                "No disk was found. Check that the disk is connected and turned on in the firmware setup.",
            ));
        }

        // The table: each disk, then its partitions and unallocated space.
        let mut list = Column::new().spacing(2.0);
        list = list.push(
            row![
                text("Name").size(type_size::CAPTION).width(Fill),
                text("Total size").size(type_size::CAPTION).width(110),
                text("Type").size(type_size::CAPTION).width(110),
            ]
            .padding([space::XS, space::MD]),
        );
        for (d, disk) in disks.iter().enumerate() {
            let model = if disk.model.is_empty() {
                String::new()
            } else {
                format!(" \u{2013} {}", disk.model)
            };
            let kind = if disk.rotational { "hard drive" } else { "SSD" };
            let mut title = format!("Disk {d}{model} ({kind}, {})", disks::human(disk.size));
            if disk.live {
                title.push_str(" \u{2013} the USB stick HorizonOS is running from");
            }
            list = list.push(
                button(text(title).size(type_size::BODY).font(ui::MEDIUM))
                    .width(Fill)
                    .padding([space::SM, space::MD])
                    .style(ui::list_button(p, self.disk == d && self.picked.is_none()))
                    .on_press(Message::PickDisk(d)),
            );
            if disk.table.is_none() && !disk.live {
                list = list.push(
                    container(ui::note(p, "Empty disk: click Delete all to prepare it."))
                        .padding([space::XS, space::XL]),
                );
            }
            for (s, space) in disk.spaces.iter().enumerate() {
                let chosen = self.disk == d && self.picked == Some(s);
                let line = row![
                    text(space.title()).size(type_size::BODY).width(Fill),
                    text(disks::human(space.size)).size(type_size::BODY).width(110),
                    text(space.kind()).size(type_size::BODY).width(110),
                ]
                .align_y(Alignment::Center);
                let entry = button(line)
                    .width(Fill)
                    .padding(iced::Padding::from([space::SM, space::MD]).left(space::XL))
                    .style(ui::list_button(p, chosen));
                list = list.push(if disk.live {
                    entry
                } else {
                    entry.on_press(Message::Pick(d, s))
                });
            }
        }
        page = page.push(
            container(scrollable(list.padding(iced::Padding::ZERO.right(14.0))).height(Fill))
                .padding(space::SM)
                .height(Fill)
                .style(move |_| ui::card(p)),
        );

        // Tools, as in Windows Setup.
        let disk = disks.get(self.disk);
        let space = self.current().map(|(_, s)| s);
        let can_change = !self.busy && disk.is_some_and(|d| !d.live);
        let partition = space.filter(|s| !s.is_free());
        let free = space.filter(|s| s.is_free());
        let tool = |label: &'static str, enabled: bool, change: Change| {
            ui::secondary(p, label, (can_change && enabled).then_some(Message::Ask(change)))
        };
        page = page.push(
            row![
                ui::secondary(p, "Refresh", (!self.busy).then_some(Message::Refresh)),
                tool("Delete", partition.is_some(), Change::Delete),
                tool(
                    "Format",
                    partition.is_some_and(|s| !s.esp && !s.bios_boot),
                    Change::Format
                ),
                tool("New", free.is_some(), Change::New),
                tool("Delete all", disk.is_some(), Change::Clear),
            ]
            .spacing(space::SM),
        );

        if let Some(change) = &self.asking {
            page = page.push(self.question(p, change));
        } else if self.busy {
            page = page.push(ui::note(p, "Working\u{2026}"));
        }
        if let Some(problem) = &self.problem {
            page = page.push(ui::problem(p, problem.as_str()));
        }
        let ready = match self.current() {
            Some((disk, space)) => disks::can_install(disk, space),
            None => Err("Click a partition or unallocated space to install HorizonOS there.".into()),
        };
        let hint = match (&ready, self.current()) {
            (Ok(()), Some((_, space))) if space.is_free() => {
                "HorizonOS will make its partitions in this unallocated space.".to_string()
            }
            (Ok(()), Some((_, space))) => {
                format!("{} will be erased and HorizonOS installed on it.", space.title())
            }
            (Err(problem), _) => problem.clone(),
            _ => String::new(),
        };
        page = page.push(
            row![
                ui::secondary(p, "Back", Some(Message::Go(Page::Welcome))),
                container(ui::note(p, hint)).width(Fill).padding([0.0, space::MD]),
                ui::primary(
                    p,
                    "Next",
                    (ready.is_ok() && !self.busy && self.asking.is_none())
                        .then_some(Message::Go(Page::Account))
                ),
            ]
            .align_y(Alignment::Center),
        );
        page.into()
    }

    fn question<'a>(&'a self, p: Palette, change: &Change) -> Element<'a, Message> {
        let disk = self.disks.as_ref().and_then(|d| d.get(self.disk));
        let space = self.current().map(|(_, s)| s);
        let what = space
            .map(|s| format!("{} ({}, {})", s.title(), s.kind(), disks::human(s.size)))
            .unwrap_or_default();
        let mut card = Column::new().spacing(space::SM);
        let warn_windows = space.is_some_and(|s| s.esp)
            || (*change == Change::Clear
                && disk.is_some_and(|d| d.spaces.iter().any(|s| s.file_system == "ntfs")));
        match change {
            Change::Delete => {
                card = card.push(
                    text(format!("Delete {what}? Everything on it will be lost.")).size(type_size::BODY),
                );
            }
            Change::Format => {
                card = card.push(
                    text(format!("Format {what}? Everything on it will be lost.")).size(type_size::BODY),
                );
                card = card.push(self.format_choice());
            }
            Change::Clear => {
                let name = disk.map(|d| disks::human(d.size)).unwrap_or_default();
                card = card.push(
                    text(format!(
                        "Delete ALL partitions on this {name} disk? Everything on the disk will be lost."
                    ))
                    .size(type_size::BODY),
                );
            }
            Change::New => {
                card = card.push(text("New partition").size(type_size::BODY).font(ui::MEDIUM));
                card = card.push(
                    row![
                        text("Size (GB):").size(type_size::BODY),
                        text_input("Size", &self.new_size)
                            .on_input(Message::NewSize)
                            .on_submit(Message::Confirm)
                            .padding(space::SM)
                            .width(120)
                            .style(ui::field(p)),
                        self.format_choice(),
                    ]
                    .spacing(space::SM)
                    .align_y(Alignment::Center),
                );
                card = card.push(ui::note(p, "To install HorizonOS you do not need this: just choose the unallocated space and click Next."));
            }
        }
        if warn_windows {
            card = card.push(ui::problem(
                p,
                "Windows on this computer will no longer start without this.",
            ));
        }
        let yes = match change {
            Change::New => "Create",
            Change::Format => "Format",
            _ => "Delete",
        };
        card = card.push(
            row![
                ui::primary(p, yes, Some(Message::Confirm)),
                ui::secondary(p, "Cancel", Some(Message::Cancel))
            ]
            .spacing(space::SM),
        );
        container(card)
            .width(Fill)
            .padding(space::LG)
            .style(move |_| ui::card(p))
            .into()
    }

    fn format_choice(&self) -> Element<'_, Message> {
        let choices: Vec<Format> = FORMATS.iter().map(|(id, name)| Format(id, name)).collect();
        pick_list(choices, Some(self.new_format.clone()), Message::NewFormat)
            .width(320)
            .into()
    }

    fn account(&self, p: Palette) -> Element<'_, Message> {
        let field = |hint: &'static str, value: &str, on: fn(String) -> Message, secret: bool| {
            text_input(hint, value)
                .on_input(on)
                .secure(secret)
                .padding(space::SM)
                .width(360)
                .style(ui::field(p))
        };
        fn labelled<'a>(label: &'static str, input: Element<'a, Message>) -> Element<'a, Message> {
            row![text(label).size(type_size::BODY).width(200), input]
                .spacing(space::MD)
                .align_y(Alignment::Center)
                .into()
        }
        let problem = self.account_problem();
        column![
            ui::title("Your account"),
            labelled(
                "User name",
                field("for example ahmed", &self.name, Message::Name, false).into()
            ),
            labelled(
                "Password",
                field("Password", &self.password, Message::Password, true).into()
            ),
            labelled(
                "Password again",
                field("Password again", &self.again, Message::Again, true).into()
            ),
            labelled(
                "Computer name",
                field("horizon", &self.computer, Message::Computer, false).into()
            ),
            labelled(
                "Time zone",
                combo_box(
                    &self.zones,
                    "Type your city, e.g. Baghdad",
                    self.zone.as_ref(),
                    Message::Zone
                )
                .padding(space::SM)
                .width(360)
                .into()
            ),
            labelled(
                "Also type in",
                pick_list(
                    LayoutChoice::all(),
                    Some(self.second_layout.clone()),
                    Message::SecondLayout
                )
                .width(360)
                .into()
            ),
            labelled(
                "Sign in automatically",
                toggler(self.auto_login)
                    .on_toggle(Message::AutoLogin)
                    .size(20.0)
                    .into()
            ),
            ui::note(
                p,
                "Remember the password: you need it to install apps and change settings."
            ),
            // No complaint before anything is typed.
            container(ui::problem(
                p,
                if self.name.is_empty() {
                    ""
                } else {
                    problem.unwrap_or("")
                }
            ))
            .height(Fill),
            row![
                ui::secondary(p, "Back", Some(Message::Go(Page::Where))),
                container(ui::primary(
                    p,
                    "Next",
                    problem.is_none().then_some(Message::Go(Page::Ready))
                ))
                .align_right(Fill),
            ],
        ]
        .spacing(space::MD)
        .into()
    }

    fn ready(&self, p: Palette) -> Element<'_, Message> {
        let Some((disk, space)) = self.current() else {
            return ui::problem(p, "Choose where to install first.");
        };
        let model = if disk.model.is_empty() {
            disks::human(disk.size)
        } else {
            format!("{} ({})", disk.model, disks::human(disk.size))
        };
        let place = if space.is_free() {
            format!("Unallocated space ({}) on {model}", disks::human(space.size))
        } else {
            format!(
                "{} ({}, {}) on {model} \u{2013} it will be erased",
                space.title(),
                space.kind(),
                disks::human(space.size)
            )
        };
        let others = disk
            .spaces
            .iter()
            .filter(|s| !s.is_free() && s.number != space.number)
            .count();
        let line = |label: &'static str, value: String| {
            row![
                text(label).size(type_size::BODY).width(200),
                text(value).size(type_size::BODY)
            ]
            .spacing(space::MD)
        };
        column![
            ui::title("Ready to install"),
            line("Install on", place),
            line("Other partitions", if others == 0 { "none".into() } else { format!("{others} kept as they are") }),
            line("User name", self.name.clone()),
            line("Computer name", self.computer.clone()),
            line("Time zone", self.zone.clone().unwrap_or_default()),
            line("Keyboard", self.second_layout.0.map_or("English".to_string(), |id| format!(
                "English and {} (switch with Alt+Shift)",
                horizon_core::config::layout_name(id)
            ))),
            ui::note(
                p,
                "When the computer starts, a menu lets you choose HorizonOS or another system, such as Windows, if there is one."
            ),
            container(column![]).height(Fill),
            row![
                ui::secondary(p, "Back", Some(Message::Go(Page::Account))),
                container(ui::primary(p, "Install", Some(Message::Install))).align_right(Fill),
            ],
        ]
        .spacing(space::MD)
        .into()
    }

    fn installing(&self, p: Palette) -> Element<'_, Message> {
        let mut page = column![
            ui::title("Installing HorizonOS"),
            text(self.step.clone()).size(type_size::BODY),
            progress_bar(0.0..=100.0, self.percent).girth(10),
        ]
        .spacing(space::MD);
        match &self.result {
            Some(Err(problem)) => {
                page = page.push(ui::problem(
                    p,
                    format!("The installation did not finish: {problem}"),
                ));
                page = page.push(ui::note(
                    p,
                    "Nothing on the other partitions was changed. You can go back and try again.",
                ));
                page = page.push(ui::secondary(p, "Back", Some(Message::Go(Page::Where))));
            }
            _ => {
                page = page.push(ui::note(
                    p,
                    "Please wait. Do not turn the computer off or remove the USB stick.",
                ))
            }
        }
        let mut log = Column::new();
        for line in self.log.iter().rev().take(12).rev() {
            log = log.push(
                text(line.clone())
                    .size(type_size::CAPTION)
                    .color(ui::color(p.text_muted)),
            );
        }
        page.push(log).into()
    }

    fn done(&self, p: Palette) -> Element<'_, Message> {
        column![
            ui::title("HorizonOS is installed"),
            text("Remove the USB stick, then restart. When the computer starts, choose HorizonOS in the menu.")
                .size(type_size::BODY),
            ui::note(p, "If the computer still goes straight to Windows, press the boot-menu key (F12, F9, F8 or Esc) when it starts and choose HorizonOS."),
            container(ui::primary(p, "Restart now", Some(Message::Restart))).align_right(Fill),
        ]
        .spacing(space::LG)
        .into()
    }
}

/// Time zones, e.g. "Asia/Baghdad", from the time zone database.
fn time_zones() -> Vec<String> {
    let mut zones = horizon_core::settings::time_zones();
    if zones.is_empty() {
        // Without systemd running (tests): the zone table itself.
        let table = std::fs::read_to_string("/usr/share/zoneinfo/zone1970.tab").unwrap_or_default();
        zones = table
            .lines()
            .filter(|line| !line.starts_with('#'))
            .filter_map(|line| line.split('\t').nth(2))
            .map(String::from)
            .collect();
        zones.push("UTC".into());
        zones.sort();
        zones.dedup();
    }
    zones
}

/// The live system's time zone, unless it is the default (UTC).
fn current_zone() -> Option<String> {
    let target = std::fs::read_link("/etc/localtime").ok()?;
    let zone = target.to_string_lossy().split("zoneinfo/").nth(1)?.to_string();
    (!zone.starts_with("UTC") && !zone.starts_with("Etc/")).then_some(zone)
}

fn read_disks() -> Task<Message> {
    ui::background(|| disks::list(test_mode())).map(Message::DisksRead)
}

/// Where each step of the script puts the progress bar.
fn step_percent(step: &str) -> f32 {
    if step.starts_with("Preparing") {
        2.0
    } else if step.starts_with("Copying") {
        5.0
    } else if step.starts_with("Setting up") {
        86.0
    } else if step.starts_with("Finishing") {
        97.0
    } else {
        0.0
    }
}

/// Runs the install script as the administrator and reports its progress.
fn install(settings: Vec<(String, String)>, password: &str, send: &dyn Fn(Progress)) {
    if test_mode() {
        for (step, percent) in [
            ("Preparing", 2.0),
            ("Copying the system", 50.0),
            ("Setting up the installed system", 90.0),
        ] {
            send(Progress::Step(step.into()));
            send(Progress::Percent(percent));
            std::thread::sleep(std::time::Duration::from_millis(700));
        }
        send(Progress::Finished(Ok(())));
        return;
    }
    // The password goes in a file only root can read (see horizon-install).
    let file = format!("/run/horizon-install-{}", std::process::id());
    let written = Command::new("sudo")
        .args(["-n", "install", "-m", "600", "/dev/stdin", &file])
        .stdin(Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            use std::io::Write;
            if let Some(mut stdin) = child.stdin.take() {
                stdin.write_all(password.as_bytes())?;
            }
            child.wait()
        });
    if !written.is_ok_and(|s| s.success()) {
        send(Progress::Finished(Err(
            "could not start as the administrator".into()
        )));
        return;
    }
    let mut command = Command::new("sudo");
    command.args(["-n", "env", "LC_ALL=C", &format!("HORIZON_PASSWORD_FILE={file}")]);
    for (key, value) in &settings {
        command.arg(format!("{key}={value}"));
    }
    command.arg("horizon-install");
    let child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(problem) => {
            send(Progress::Finished(Err(problem.to_string())));
            return;
        }
    };
    // Errors come on stderr; read it on its own thread.
    let mut stderr = child.stderr.take().expect("piped");
    let errors = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stderr.read_to_string(&mut text);
        text
    });
    let mut stdout = child.stdout.take().expect("piped");
    let mut buffer = [0u8; 4096];
    let mut line = Vec::new();
    loop {
        let read = match stdout.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        for &byte in &buffer[..read] {
            // rsync redraws its progress line with carriage returns.
            if byte == b'\n' || byte == b'\r' {
                report(&String::from_utf8_lossy(&line), send);
                line.clear();
            } else {
                line.push(byte);
            }
        }
    }
    report(&String::from_utf8_lossy(&line), send);
    let status = child.wait();
    let errors = errors.join().unwrap_or_default();
    for line in errors.lines().filter(|l| !l.trim().is_empty()) {
        send(Progress::Line(line.to_string()));
    }
    let result = match status {
        Ok(status) if status.success() => Ok(()),
        _ => Err(errors
            .lines()
            .rev()
            .find_map(|l| l.strip_prefix("Error: "))
            .unwrap_or("see the messages below")
            .to_string()),
    };
    send(Progress::Finished(result));
}

fn report(line: &str, send: &dyn Fn(Progress)) {
    let line = line.trim();
    if line.is_empty() {
        return;
    }
    if let Some(step) = line.strip_prefix("==> ") {
        send(Progress::Step(step.to_string()));
        return;
    }
    // "  1,234,567  45%  12.34MB/s    0:01:23 (xfr#...)"
    let percent = line
        .split_whitespace()
        .find_map(|word| word.strip_suffix('%').and_then(|n| n.parse::<f32>().ok()));
    match percent {
        Some(percent) if line.contains("/s") => send(Progress::Percent(percent)),
        _ => send(Progress::Line(line.to_string())),
    }
}
