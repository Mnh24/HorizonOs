//! The Performance, Privacy & security and Backup pages, the network
//! troubleshooter and saved networks, and accent colours.

use horizon_core::backup::{self, Drive};
use horizon_core::hardware;
use horizon_core::netcheck::{self, Step};
use horizon_core::performance::{self, DiskKind, Memory, Program};
use horizon_core::security::{self, UpdateRecord};
use horizon_core::theme::{space, type_size, Palette, ACCENTS};
use horizon_ui as ui;
use iced::widget::{
    button, checkbox, column, container, pick_list, progress_bar, row, text, toggler, Column,
};
use iced::{Alignment, Element, Fill, Task};

use crate::{block, card, chosen_style, AdminChange, Message, Page, Settings};

/// What the Performance page shows, read in one go.
#[derive(Debug, Clone, Default)]
pub struct PerfInfo {
    memory: Memory,
    pressure: Option<f32>,
    heavy: Vec<Program>,
    disk: Option<DiskKind>,
    disk_free: (u64, u64),
    boot: Option<String>,
    slow: Vec<(String, String)>,
    graphics: Vec<(String, Option<String>)>,
    startup_apps: usize,
}

fn read_perf() -> PerfInfo {
    let storage = horizon_core::storage::read();
    PerfInfo {
        memory: performance::memory(),
        pressure: performance::memory_pressure(),
        heavy: performance::heavy_programs(6),
        disk: performance::system_disk(),
        disk_free: (storage.free, storage.total),
        boot: performance::boot_time(),
        slow: performance::slow_services(5),
        graphics: hardware::pci_devices()
            .into_iter()
            .filter(|d| d.kind() == "Graphics")
            .map(|d| (d.name, d.driver))
            .collect(),
        startup_apps: horizon_core::startup::list().iter().filter(|a| a.on).count(),
    }
}

#[derive(Debug, Clone, Default)]
pub struct SecurityInfo {
    firewall: Option<bool>,
    encrypted: Option<bool>,
    history: Vec<UpdateRecord>,
    apps: Vec<String>,
}

fn read_security() -> SecurityInfo {
    SecurityInfo {
        firewall: security::firewall_on(),
        encrypted: security::disk_encrypted(),
        history: security::update_history(12),
        apps: security::firewall_apps(),
    }
}

/// The three desktop looks of the Performance page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Visual {
    Lightweight,
    Balanced,
    Premium,
}

#[derive(Debug, Clone)]
pub enum Extra {
    PerfRead(PerfInfo),
    SetVisual(Visual),
    EndProgram(Vec<u32>),
    SecurityRead(SecurityInfo),
    SetLockWhenOff(bool),
    /// Reset desktop settings: ask, then do it.
    ResetAsk(bool),
    Reset,
    LockNow,
    DrivesRead(Vec<Drive>),
    PickDrive(Drive),
    ToggleFolder(String, bool),
    SetAutomaticBackup(bool),
    BackUp,
    RestoreAll,
    BackupProgress(u8),
    BackupDone(Result<&'static str, String>),
    OpenBackup,
    Troubleshoot,
    Checked(Vec<Step>),
    SavedRead(Vec<String>),
    ForgetSaved(String),
    SetAccent(String),
}

/// What these pages keep.
#[derive(Debug, Default)]
pub struct State {
    perf: Option<PerfInfo>,
    security: Option<SecurityInfo>,
    drives: Option<Vec<Drive>>,
    drive: Option<Drive>,
    /// A backup or restore running: its progress in percent.
    copying: Option<u8>,
    backup_note: Option<String>,
    checking: bool,
    steps: Option<Vec<Step>>,
    saved: Vec<String>,
    /// "Reset desktop settings" was pressed: asking to be sure.
    resetting: bool,
    reset_problem: Option<String>,
}

impl Settings {
    /// Reads what a page of this module shows when it opens.
    pub(crate) fn open_extra(&mut self, page: Page) -> Task<Message> {
        let task = match page {
            Page::Performance => ui::background(read_perf).map(Extra::PerfRead),
            Page::Security => ui::background(read_security).map(Extra::SecurityRead),
            Page::Backup => {
                self.extra.backup_note = None;
                ui::background(backup::drives).map(Extra::DrivesRead)
            }
            Page::Network => {
                self.extra.steps = None;
                ui::background(netcheck::saved_wifi).map(Extra::SavedRead)
            }
            _ => return Task::none(),
        };
        task.map(Message::Extra)
    }

    pub(crate) fn update_extra(&mut self, message: Extra) -> Task<Message> {
        match message {
            Extra::PerfRead(info) => {
                self.busy = false;
                self.extra.perf = Some(info);
            }
            Extra::SetVisual(visual) => {
                let (glass, premium) = match visual {
                    Visual::Lightweight => (false, false),
                    Visual::Balanced => (true, false),
                    Visual::Premium => (true, true),
                };
                self.glass = glass;
                self.prefs.appearance.glass = glass;
                self.prefs.appearance.premium = premium;
                let saved = ui::save_config(|c| {
                    c.appearance.glass = glass;
                    c.appearance.premium = premium;
                });
                if let Err(problem) = saved {
                    self.problem = Some(problem);
                }
            }
            Extra::EndProgram(pids) => {
                return self.apply(move || performance::end_program(&pids));
            }
            Extra::SecurityRead(info) => self.extra.security = Some(info),
            Extra::ResetAsk(asking) => {
                self.extra.resetting = asking;
                self.extra.reset_problem = None;
            }
            Extra::Reset => {
                self.extra.resetting = false;
                let result = horizon_core::config::Config::default_path()
                    .ok_or_else(|| "no settings folder".to_string())
                    .and_then(|path| horizon_core::config::Config::reset(&path).map_err(|e| e.to_string()));
                match result {
                    // Start again with the settings as they are now, on this page.
                    Ok(()) => {
                        let _ = ui::spawn(&["horizon-settings", "backup"]);
                        return iced::exit();
                    }
                    Err(problem) => self.extra.reset_problem = Some(problem),
                }
            }
            Extra::SetLockWhenOff(on) => {
                self.prefs.security.lock_when_screen_off = on;
                if let Err(problem) = ui::save_config(|c| c.security.lock_when_screen_off = on) {
                    self.problem = Some(problem);
                }
            }
            Extra::LockNow => {
                if let Err(problem) = ui::spawn(&["horizon-lock"]) {
                    self.problem = Some(problem);
                }
            }
            Extra::DrivesRead(drives) => {
                let saved = self.prefs.backup.drive.clone();
                if self.extra.drive.is_none() {
                    self.extra.drive = drives
                        .iter()
                        .find(|d| Some(&d.id) == saved.as_ref())
                        .or(drives.first())
                        .cloned();
                }
                self.extra.drives = Some(drives);
            }
            Extra::PickDrive(drive) => self.extra.drive = Some(drive),
            Extra::ToggleFolder(folder, on) => {
                let mut folders = self.backup_folders();
                folders.retain(|f| f != &folder);
                if on {
                    folders.push(folder);
                }
                self.prefs.backup.folders = folders.clone();
                if let Err(problem) = ui::save_config(|c| c.backup.folders = folders) {
                    self.problem = Some(problem);
                }
            }
            Extra::SetAutomaticBackup(on) => {
                self.prefs.backup.automatic = on;
                let drive = self.extra.drive.as_ref().map(|d| d.id.clone());
                if on {
                    self.prefs.backup.drive.clone_from(&drive);
                }
                let saved = ui::save_config(|c| {
                    c.backup.automatic = on;
                    if on {
                        c.backup.drive = drive;
                    }
                });
                if let Err(problem) = saved {
                    self.problem = Some(problem);
                }
            }
            Extra::BackUp | Extra::RestoreAll => {
                let Some(drive) = self.extra.drive.clone() else {
                    return Task::none();
                };
                let folders = self.backup_folders();
                let restore = matches!(message, Extra::RestoreAll);
                if !restore {
                    // The drive the backup went to is the one to watch for.
                    let id = drive.id.clone();
                    self.prefs.backup.drive = Some(id.clone());
                    let _ = ui::save_config(|c| c.backup.drive = Some(id));
                }
                self.extra.copying = Some(0);
                self.extra.backup_note = None;
                return ui::background_stream(move |report: &dyn Fn(Extra)| {
                    let progress = |percent| report(Extra::BackupProgress(percent));
                    let result = if restore {
                        backup::restore_all(&drive, &progress).map(|()| "Your files were put back.")
                    } else {
                        backup::back_up(&drive, &folders, &progress).map(|()| "Backed up.")
                    };
                    report(Extra::BackupDone(result));
                })
                .map(Message::Extra);
            }
            Extra::BackupProgress(percent) => self.extra.copying = Some(percent),
            Extra::BackupDone(result) => {
                self.extra.copying = None;
                self.extra.backup_note = Some(match result {
                    Ok(note) => note.to_string(),
                    Err(problem) => problem,
                });
            }
            Extra::OpenBackup => {
                if let Some(drive) = &self.extra.drive {
                    let dir = backup::backup_dir(drive);
                    let dir = dir.to_string_lossy().into_owned();
                    if let Err(problem) = ui::spawn(&["xdg-open", &dir]) {
                        self.problem = Some(problem);
                    }
                }
            }
            Extra::Troubleshoot => {
                self.extra.checking = true;
                self.extra.steps = None;
                return ui::background(netcheck::check).map(|steps| Message::Extra(Extra::Checked(steps)));
            }
            Extra::Checked(steps) => {
                self.extra.checking = false;
                self.extra.steps = Some(steps);
            }
            Extra::SavedRead(saved) => self.extra.saved = saved,
            Extra::ForgetSaved(name) => return self.apply(move || netcheck::forget_saved(&name)),
            Extra::SetAccent(accent) => {
                self.prefs.appearance.accent.clone_from(&accent);
                if let Err(problem) = ui::save_config(|c| c.appearance.accent = accent) {
                    self.problem = Some(problem);
                }
            }
        }
        Task::none()
    }

    fn backup_folders(&self) -> Vec<String> {
        if self.prefs.backup.folders.is_empty() {
            backup::DEFAULT_FOLDERS.iter().map(|s| s.to_string()).collect()
        } else {
            self.prefs.backup.folders.clone()
        }
    }

    fn visual(&self) -> Visual {
        match (self.prefs.appearance.glass, self.prefs.appearance.premium) {
            (false, _) => Visual::Lightweight,
            (true, false) => Visual::Balanced,
            (true, true) => Visual::Premium,
        }
    }

    pub(crate) fn performance_page(&self, p: Palette) -> Element<'_, Message> {
        let mut page = Column::new().spacing(space::MD);

        // Desktop look.
        let mut looks = row![].spacing(space::SM);
        for (visual, label) in [
            (Visual::Lightweight, "Ultra lightweight"),
            (Visual::Balanced, "Balanced"),
            (Visual::Premium, "Premium visual"),
        ] {
            looks = looks.push(
                button(text(label).size(type_size::BODY))
                    .padding([space::SM, space::LG])
                    .style(chosen_style(p, self.visual() == visual))
                    .on_press(Message::Extra(Extra::SetVisual(visual))),
            );
        }
        let explanation = match self.visual() {
            Visual::Lightweight => "Solid colours and no blur: the fastest, for old or slow computers.",
            Visual::Balanced => "See-through glass with a light blur: looks modern and stays quick.",
            Visual::Premium => "Clearer glass with more depth. Best on computers with good graphics.",
        };
        let mut look = column![looks, ui::note(p, explanation)].spacing(space::SM);
        if !ui::frosted() && self.visual() != Visual::Lightweight {
            look = look.push(ui::note(
                p,
                "This computer's graphics do not blur, so the glass is drawn without it.",
            ));
        }
        page = page.push(block(p, "Desktop look", look.into()));

        // Power mode, as on the System page.
        if let Some((current, modes)) = &self.power_mode {
            if modes.len() > 1 {
                let mut choices = row![].spacing(space::SM);
                for mode in modes {
                    choices = choices.push(
                        button(text(horizon_core::printers::power_mode_name(mode)).size(type_size::BODY))
                            .padding([space::SM, space::MD])
                            .style(chosen_style(p, mode == current))
                            .on_press(Message::SetPowerMode(mode.clone())),
                    );
                }
                page = page.push(block(p, "Power mode", choices.into()));
            }
        }

        let Some(info) = &self.extra.perf else {
            return page.push(ui::note(p, "Measuring\u{2026}")).into();
        };

        // Memory.
        let memory = info.memory;
        let used = memory.used() as f32 / memory.total.max(1) as f32;
        let mut mem = column![
            text(format!(
                "{} of {} in use",
                ui::human_size(memory.used()),
                ui::human_size(memory.total)
            ))
            .size(type_size::BODY),
            progress_bar(0.0..=1.0, used).girth(8),
        ]
        .spacing(space::SM);
        if memory.swap_total > 0 {
            mem = mem.push(ui::note(
                p,
                format!(
                    "Compressed memory: {} of {} used. It lets a computer with little memory keep more apps open.",
                    ui::human_size(memory.swap_used),
                    ui::human_size(memory.swap_total)
                ),
            ));
        }
        if info.pressure.is_some_and(|p| p > 10.0) || used > 0.9 {
            mem = mem.push(ui::problem(
                p,
                "Memory is short: apps wait for it. Close apps you do not use, or end one below.",
            ));
        }
        page = page.push(block(p, "Memory", mem.into()));

        // The programs using most memory.
        let mut heavy = Column::new().spacing(space::XS);
        for program in &info.heavy {
            heavy = heavy.push(
                row![
                    text(program.name.clone()).size(type_size::BODY).width(Fill),
                    text(ui::human_size(program.memory))
                        .size(type_size::CAPTION + 1.0)
                        .width(80),
                    ui::secondary(
                        p,
                        "End",
                        (!self.busy).then(|| Message::Extra(Extra::EndProgram(program.pids.clone())))
                    ),
                ]
                .spacing(space::MD)
                .align_y(Alignment::Center),
            );
        }
        heavy = heavy.push(ui::note(
            p,
            "Your own programs only. Ending one closes it at once: save your work in it first.",
        ));
        page = page.push(block(p, "Programs using the most memory", heavy.into()));

        // Disk.
        let (free, total) = info.disk_free;
        let mut disk = Column::new().spacing(space::SM);
        if let Some(kind) = info.disk {
            disk = disk.push(text(format!("HorizonOS runs from: {}", kind.name())).size(type_size::BODY));
            if kind == DiskKind::Hdd {
                disk = disk.push(ui::note(
                    p,
                    "Hard drives are slow to start apps. HorizonOS reads ahead for them; an SSD would make \
                     this computer much faster, and is usually cheap.",
                ));
            }
        }
        if total > 0 && free * 10 < total {
            disk = disk.push(ui::problem(
                p,
                format!(
                    "Only {} free. A nearly full disk makes the computer slow.",
                    ui::human_size(free)
                ),
            ));
        }
        disk = disk.push(ui::secondary(
            p,
            "Free up space",
            Some(Message::Open(Page::Storage)),
        ));
        page = page.push(block(p, "Disk", disk.into()));

        // Start-up.
        let mut boot = Column::new().spacing(space::XS);
        if let Some(time) = &info.boot {
            boot = boot
                .push(text(format!("The computer took {time} to start last time.")).size(type_size::BODY));
        }
        if !info.slow.is_empty() {
            boot = boot.push(ui::note(p, "The slowest parts of starting:"));
            for (time, name) in &info.slow {
                boot = boot.push(
                    row![
                        text(name.trim_end_matches(".service").to_string())
                            .size(type_size::CAPTION + 1.0)
                            .width(Fill),
                        text(time.clone()).size(type_size::CAPTION + 1.0),
                    ]
                    .spacing(space::MD),
                );
            }
        }
        boot = boot.push(
            row![
                text(format!("{} startup apps are on.", info.startup_apps))
                    .size(type_size::BODY)
                    .width(Fill),
                ui::secondary(p, "Startup apps", Some(Message::Open(Page::Apps))),
            ]
            .align_y(Alignment::Center),
        );
        page = page.push(block(p, "Starting the computer", boot.into()));

        // Graphics.
        let mut graphics = Column::new().spacing(space::XS);
        for (name, driver) in &info.graphics {
            let driver = match driver {
                Some(driver) => format!("Driver: {driver}"),
                None => "No driver: the screen works, but slowly.".into(),
            };
            graphics = graphics.push(column![
                text(name.clone()).size(type_size::BODY),
                ui::note(p, driver)
            ]);
        }
        graphics = graphics.push(ui::note(
            p,
            if ui::frosted() {
                "Frosted glass is drawn by the graphics card."
            } else {
                "No blur: the graphics card cannot do it, or it is turned off."
            },
        ));
        page = page.push(block(p, "Graphics", graphics.into()));
        page = page.push(ui::secondary(
            p,
            "Refresh",
            Some(Message::Open(Page::Performance)),
        ));
        page.into()
    }

    pub(crate) fn security_page(&self, p: Palette) -> Element<'_, Message> {
        let mut page = Column::new().spacing(space::MD);
        let info = self.extra.security.clone().unwrap_or_default();
        match info.firewall {
            Some(on) => {
                page = page.push(card(
                    p,
                    "Firewall",
                    Some("Blocks other computers on the network from reaching this one. Keep it on."),
                    toggler(on)
                        .on_toggle(|on| Message::Ask(AdminChange::Firewall(on)))
                        .size(20.0),
                ));
            }
            None => {
                page = page.push(card(
                    p,
                    "Firewall",
                    Some("Not installed. Install the latest HorizonOS update."),
                    iced::widget::space::horizontal(),
                ));
            }
        }
        if info.firewall.is_some() {
            let mut apps = Column::new().spacing(space::SM);
            for (id, name, about, _) in security::FIREWALL_APPS {
                let allowed = info.apps.iter().any(|a| a == id);
                let mut chosen = info.apps.clone();
                if allowed {
                    chosen.retain(|a| a != id);
                } else {
                    chosen.push(id.to_string());
                }
                apps = apps.push(
                    row![
                        column![text(name).size(type_size::BODY), ui::note(p, about),]
                            .spacing(2.0)
                            .width(iced::Fill),
                        toggler(allowed)
                            .on_toggle(move |_| Message::Ask(AdminChange::FirewallApps(chosen.clone())))
                            .size(20.0),
                    ]
                    .spacing(space::MD)
                    .align_y(iced::Alignment::Center),
                );
            }
            apps = apps.push(ui::note(
                p,
                "Only let an app through when you use it. Apps on this computer can always reach the \
                 internet; this is about other computers reaching this one.",
            ));
            page = page.push(block(p, "Allow apps through the firewall", apps.into()));
        }
        page = page.push(card(
            p,
            "Lock when the screen turns off",
            Some("Your password is needed to use the computer again after it was left alone."),
            toggler(self.prefs.security.lock_when_screen_off)
                .on_toggle(|on| Message::Extra(Extra::SetLockWhenOff(on)))
                .size(20.0),
        ));
        page = page.push(card(
            p,
            "Lock now",
            Some("Or press Win+L."),
            ui::secondary(p, "Lock", Some(Message::Extra(Extra::LockNow))),
        ));
        let encryption = match info.encrypted {
            Some(true) => "On: without your password, nobody can read this disk.",
            Some(false) => {
                "Off. Someone who takes the disk out can read your files. Encryption is chosen when \
                 installing; the HorizonOS installer does not offer it yet."
            }
            None => "Unknown.",
        };
        page = page.push(card(
            p,
            "Disk encryption",
            Some(encryption),
            iced::widget::space::horizontal(),
        ));
        page = page.push(card(
            p,
            "Passwords",
            Some("Keep a different strong password for every website: KeePassXC remembers them safely."),
            ui::secondary(p, "Get KeePassXC", Some(Message::Run(&["horizon-store"]))),
        ));
        page = page.push(card(
            p,
            "Apps' permissions",
            Some(
                "Apps from Flathub ask before using files, the camera or the microphone. Flatseal \
                 (in Software) changes what each may use.",
            ),
            iced::widget::space::horizontal(),
        ));
        let mut history = Column::new().spacing(2.0);
        if info.history.is_empty() {
            history = history.push(ui::note(p, "No updates yet."));
        }
        for record in &info.history {
            history = history.push(
                row![
                    text(record.date.clone())
                        .size(type_size::CAPTION + 1.0)
                        .width(100),
                    text(record.what.clone()).size(type_size::CAPTION + 1.0),
                ]
                .spacing(space::MD),
            );
        }
        history = history.push(ui::secondary(
            p,
            "Check for updates",
            Some(Message::Run(&["horizon-updates"])),
        ));
        page = page.push(block(p, "Update history", history.into()));
        page.into()
    }

    pub(crate) fn backup_page(&self, p: Palette) -> Element<'_, Message> {
        let mut page = Column::new().spacing(space::MD);
        let state = &self.extra;
        let drives = state.drives.clone().unwrap_or_default();
        let mut where_to = Column::new().spacing(space::SM);
        if state.drives.is_some() && drives.is_empty() {
            where_to = where_to.push(ui::note(
                p,
                "Plug in a USB drive or memory stick, open it once in Files, then press Refresh.",
            ));
        } else {
            where_to = where_to.push(
                pick_list(drives, state.drive.clone(), |d| {
                    Message::Extra(Extra::PickDrive(d))
                })
                .placeholder("Choose a drive")
                .width(320),
            );
        }
        if let Some(drive) = &state.drive {
            let last = backup::last_backup(drive)
                .map(|when| format!("Last backup: {when}"))
                .unwrap_or_else(|| "No backup on this drive yet.".into());
            where_to = where_to.push(ui::note(p, last));
        }
        where_to = where_to.push(ui::secondary(p, "Refresh", Some(Message::Open(Page::Backup))));
        page = page.push(block(p, "Back up to", where_to.into()));

        let chosen = self.backup_folders();
        let mut folders = Column::new().spacing(space::XS);
        for folder in backup::FOLDERS {
            let on = chosen.iter().any(|f| f == folder);
            folders = folders.push(
                checkbox(on)
                    .label(folder)
                    .on_toggle(move |on| Message::Extra(Extra::ToggleFolder(folder.to_string(), on))),
            );
        }
        page = page.push(block(p, "Folders to back up", folders.into()));

        let mut actions = Column::new().spacing(space::SM);
        let ready = state.drive.is_some() && state.copying.is_none();
        if let Some(percent) = state.copying {
            actions = actions.push(text(format!("Copying\u{2026} {percent}%")).size(type_size::BODY));
            actions = actions.push(progress_bar(0.0..=100.0, f32::from(percent)).girth(8));
        }
        if let Some(note) = &state.backup_note {
            actions = actions.push(ui::note(p, note.as_str()));
        }
        actions = actions.push(
            row![
                ui::primary(p, "Back up now", ready.then_some(Message::Extra(Extra::BackUp))),
                ui::secondary(
                    p,
                    "Find a file in the backup",
                    state
                        .drive
                        .as_ref()
                        .filter(|d| backup::exists(d))
                        .map(|_| Message::Extra(Extra::OpenBackup))
                ),
                ui::secondary(
                    p,
                    "Restore everything",
                    (ready && state.drive.as_ref().is_some_and(backup::exists))
                        .then_some(Message::Extra(Extra::RestoreAll))
                ),
            ]
            .spacing(space::SM),
        );
        actions = actions.push(ui::note(
            p,
            "Restore puts back files that are missing or older on the computer; newer ones are kept.",
        ));
        page = page.push(block(p, "Backup", actions.into()));

        page = page.push(card(
            p,
            "Back up by itself",
            Some("Once a day, while this drive is plugged in. You get a notification when it is done."),
            toggler(self.prefs.backup.automatic)
                .on_toggle_maybe(
                    state
                        .drive
                        .is_some()
                        .then_some(|on| Message::Extra(Extra::SetAutomaticBackup(on))),
                )
                .size(20.0),
        ));
        page = page.push(ui::note(
            p,
            "This backs up your files, not HorizonOS itself. If HorizonOS stops working, install it again \
             from the USB stick and restore your files from here.",
        ));

        let mut recovery = Column::new().spacing(space::SM);
        recovery = recovery.push(ui::note(
            p,
            "If the desktop looks or behaves oddly after changing many settings: puts the look, taskbar, \
             mouse, power and clock settings back as after installing. Your files, apps, Wi-Fi, keyboard \
             languages and backup drive are kept.",
        ));
        if state.resetting {
            recovery = recovery.push(
                row![
                    ui::note(p, "Reset desktop settings now?"),
                    ui::primary(p, "Reset", Some(Message::Extra(Extra::Reset))),
                    ui::secondary(p, "Cancel", Some(Message::Extra(Extra::ResetAsk(false)))),
                ]
                .spacing(space::SM)
                .align_y(Alignment::Center),
            );
        } else {
            recovery = recovery.push(ui::secondary(
                p,
                "Reset desktop settings",
                Some(Message::Extra(Extra::ResetAsk(true))),
            ));
        }
        if let Some(problem) = &state.reset_problem {
            recovery = recovery.push(ui::problem(p, problem.as_str()));
        }
        page = page.push(block(p, "Recovery", recovery.into()));
        page.into()
    }

    /// The troubleshooter and the saved networks, under the Wi-Fi list.
    pub(crate) fn network_extra(&self, p: Palette) -> Element<'_, Message> {
        let state = &self.extra;
        let mut check = Column::new().spacing(space::SM);
        if let Some(steps) = &state.steps {
            for step in steps {
                let mark = if step.ok { "\u{2714}" } else { "\u{2716}" };
                let colour = if step.ok { p.accent } else { p.danger };
                check = check.push(
                    row![
                        text(mark)
                            .size(type_size::BODY)
                            .color(ui::color(colour))
                            .width(20),
                        column![
                            text(step.name).size(type_size::BODY),
                            ui::note(p, step.detail.as_str())
                        ]
                        .spacing(2.0),
                    ]
                    .spacing(space::SM),
                );
            }
        } else {
            check = check.push(ui::note(
                p,
                "No internet? This checks, step by step, where the connection stops, and what to do.",
            ));
        }
        check = check.push(ui::secondary(
            p,
            if state.checking {
                "Checking\u{2026}"
            } else {
                "Troubleshoot"
            },
            (!state.checking).then_some(Message::Extra(Extra::Troubleshoot)),
        ));
        let mut page = column![block(p, "Network troubleshooter", check.into())].spacing(space::MD);
        if !state.saved.is_empty() {
            let mut saved = Column::new().spacing(space::XS);
            for name in &state.saved {
                saved = saved.push(
                    row![
                        text(name.clone()).size(type_size::BODY).width(Fill),
                        ui::secondary(
                            p,
                            "Forget",
                            (!self.busy).then(|| Message::Extra(Extra::ForgetSaved(name.clone())))
                        ),
                    ]
                    .align_y(Alignment::Center),
                );
            }
            page = page.push(block(p, "Saved Wi-Fi networks", saved.into()));
        }
        page.into()
    }

    /// The accent colour swatches on the Personalisation page.
    pub(crate) fn accent_choices(&self, p: Palette) -> Element<'_, Message> {
        let dark = self.scheme == horizon_core::theme::Scheme::Dark;
        let mut swatches = row![].spacing(space::SM);
        for (id, _, light_rgb, dark_rgb) in ACCENTS {
            let rgb = if dark { dark_rgb } else { light_rgb };
            let chosen = self.prefs.appearance.accent == id;
            let dot = container(iced::widget::space::horizontal())
                .width(28)
                .height(28)
                .style(move |_| container::Style {
                    background: Some(ui::color(rgb).into()),
                    border: iced::border::rounded(14),
                    ..container::Style::default()
                });
            swatches = swatches.push(
                button(dot)
                    .padding(3)
                    .style(chosen_style(p, chosen))
                    .on_press(Message::Extra(Extra::SetAccent(id.to_string()))),
            );
        }
        let current = ACCENTS
            .iter()
            .find(|a| a.0 == self.prefs.appearance.accent)
            .map_or("Blue", |a| a.1);
        column![
            swatches.wrap(),
            ui::note(
                p,
                format!("{current}. Used for buttons, switches and the taskbar; open apps again to see it.")
            )
        ]
        .spacing(space::SM)
        .width(Fill)
        .into()
    }
}
