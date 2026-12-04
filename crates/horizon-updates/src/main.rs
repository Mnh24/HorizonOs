//! HorizonOS Update: a window that installs updates with a few clicks.
//!
//! It checks GitHub for a newer HorizonOS, or finds update files the user
//! downloaded (in Downloads), asks for the user's password in the window,
//! and runs `horizon-update` (the script that does the work) with it,
//! showing its progress. Personal files are never touched by an update.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::SystemTime;

use horizon_core::theme::{space, type_size, Palette, Scheme};
use horizon_ui as ui;
use iced::widget::{
    button, checkbox, column, container, row, scrollable, space as gap, text, text_input, Column,
};
use iced::{Alignment, Element, Fill, Task};

const PASSWORD_ID: &str = "password";
/// How many lines of progress are kept.
const LOG_LINES: usize = 400;

fn main() -> iced::Result {
    ui::app(
        "HorizonOS Update",
        (620.0, 560.0),
        Updates::new,
        Updates::update,
        Updates::view,
        |updates: &Updates| ui::iced_theme(updates.scheme),
    )
}

/// What to install.
#[derive(Debug, Clone, PartialEq)]
enum Source {
    /// The newest release, downloaded from GitHub.
    Online(String),
    /// An update file on this computer.
    File(PathBuf),
}

#[derive(Debug, Clone, PartialEq)]
enum Stage {
    Ready,
    Checking,
    /// Asking for the password to install `Source`.
    Password(Source),
    Installing,
    Finished {
        ok: bool,
    },
}

#[derive(Debug, Clone)]
enum Message {
    Check,
    Checked(Result<Option<String>, String>),
    Install(Source),
    Password(String),
    Confirm,
    PasswordChecked(bool),
    Cancel,
    Line(String),
    Done(bool),
    WithApps(bool),
    Restart,
    Close,
    Rescan,
}

/// An update file found in Downloads.
#[derive(Debug, Clone)]
struct UpdateFile {
    path: PathBuf,
    size: u64,
    modified: Option<SystemTime>,
}

struct Updates {
    scheme: Scheme,
    glass: bool,
    installed: String,
    stage: Stage,
    /// The newest version online, once checked; `None` when up to date.
    newest: Option<String>,
    /// Set after a check: up to date, or why the check failed.
    check_result: Option<Result<(), String>>,
    files: Vec<UpdateFile>,
    password: String,
    wrong_password: bool,
    with_apps: bool,
    log: Vec<String>,
}

impl Updates {
    fn new() -> (Self, Task<Message>) {
        let config = ui::load_config();
        let updates = Self {
            scheme: ui::scheme(&config),
            glass: config.appearance.glass,
            installed: installed_version(),
            stage: Stage::Ready,
            newest: None,
            check_result: None,
            files: find_update_files(),
            password: String::new(),
            wrong_password: false,
            with_apps: false,
            log: Vec::new(),
        };
        // Check right away, as Windows Update does when it opens.
        (updates, Task::done(Message::Check))
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Check => {
                self.stage = Stage::Checking;
                self.check_result = None;
                return ui::background(check_online).map(Message::Checked);
            }
            Message::Checked(result) => {
                self.stage = Stage::Ready;
                match result {
                    Ok(newest) => {
                        self.newest = newest;
                        self.check_result = Some(Ok(()));
                    }
                    Err(problem) => self.check_result = Some(Err(problem)),
                }
            }
            Message::Rescan => self.files = find_update_files(),
            Message::Install(source) => {
                self.stage = Stage::Password(source);
                self.password.clear();
                self.wrong_password = false;
                return iced::widget::operation::focus(PASSWORD_ID);
            }
            Message::Password(password) => {
                self.password = password;
                self.wrong_password = false;
            }
            Message::Confirm => {
                if self.password.is_empty() {
                    return Task::none();
                }
                let password = self.password.clone();
                return ui::background(move || password_is_right(&password)).map(Message::PasswordChecked);
            }
            Message::PasswordChecked(false) => {
                self.wrong_password = true;
                self.password.clear();
                return iced::widget::operation::focus(PASSWORD_ID);
            }
            Message::PasswordChecked(true) => {
                let Stage::Password(source) = self.stage.clone() else {
                    return Task::none();
                };
                self.stage = Stage::Installing;
                self.log.clear();
                let password = std::mem::take(&mut self.password);
                let with_apps = self.with_apps;
                return ui::background_stream(move |emit: &dyn Fn(Message)| {
                    let ok = install(&source, with_apps, &password, &|line| emit(Message::Line(line)));
                    emit(Message::Done(ok));
                });
            }
            Message::Cancel => {
                self.stage = Stage::Ready;
                self.password.clear();
            }
            Message::Line(line) => {
                self.log.push(line);
                if self.log.len() > LOG_LINES {
                    self.log.remove(0);
                }
            }
            Message::Done(ok) => {
                self.stage = Stage::Finished { ok };
                self.installed = installed_version();
                if ok {
                    self.newest = None;
                }
            }
            Message::WithApps(on) => self.with_apps = on,
            Message::Restart => {
                let _ = ui::spawn(&["systemctl", "reboot"]);
            }
            Message::Close => return iced::exit(),
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let p = ui::palette(self.scheme, self.glass);
        let header = column![
            ui::title("HorizonOS Update"),
            ui::note(p, format!("This computer has HorizonOS {}.", self.installed)),
        ]
        .spacing(space::XS);

        let body: Element<'_, Message> = match &self.stage {
            Stage::Ready | Stage::Checking => self.choices(p),
            Stage::Password(source) => self.password_page(p, source),
            Stage::Installing => self.progress(p, true),
            Stage::Finished { .. } => self.progress(p, false),
        };

        ui::window(p, column![header, body].spacing(space::LG).padding(space::XL))
    }

    /// The first page: what is available, and the buttons to install it.
    fn choices(&self, p: Palette) -> Element<'_, Message> {
        let checking = self.stage == Stage::Checking;
        let (status, action): (String, Element<'_, Message>) = match (&self.newest, &self.check_result) {
            _ if checking => (
                "Checking for updates\u{2026}".into(),
                ui::secondary(p, "Check for updates", None),
            ),
            (Some(newest), _) => (
                format!("HorizonOS {newest} is available."),
                ui::primary(
                    p,
                    "Install now",
                    Some(Message::Install(Source::Online(newest.clone()))),
                ),
            ),
            (None, Some(Ok(()))) => (
                "You're up to date.".into(),
                ui::secondary(p, "Check again", Some(Message::Check)),
            ),
            (None, Some(Err(_))) => (
                "Could not check for updates online.".into(),
                ui::secondary(p, "Try again", Some(Message::Check)),
            ),
            (None, None) => (
                String::new(),
                ui::secondary(p, "Check for updates", Some(Message::Check)),
            ),
        };
        let mut online = column![row![
            column![
                ui::heading("From the internet"),
                text(status).size(type_size::BODY),
            ]
            .spacing(space::XS)
            .width(Fill),
            action,
        ]
        .align_y(Alignment::Center)]
        .spacing(space::SM);
        if let Some(Err(problem)) = &self.check_result {
            online = online.push(ui::problem(p, problem.as_str()));
        }

        let mut offline = Column::new().spacing(space::SM).push(
            row![
                ui::heading("From a downloaded file"),
                gap::horizontal(),
                button(text("Look again").size(type_size::CAPTION + 1.0))
                    .padding([space::XS, space::SM])
                    .style(ui::list_button(p, false))
                    .on_press(Message::Rescan),
            ]
            .align_y(Alignment::Center),
        );
        if self.files.is_empty() {
            offline = offline.push(ui::note(
                p,
                "No update file in Downloads. Download horizonos-update-x86_64.tar.gz from the \
                 HorizonOS releases page (on this computer, or on another one and copy it here \
                 with a USB stick) and it will show up here.",
            ));
        }
        for file in &self.files {
            let name = file
                .path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let when = file
                .modified
                .and_then(|t| SystemTime::now().duration_since(t).ok())
                .map(|age| match age.as_secs() / 86_400 {
                    0 => "today".to_string(),
                    1 => "yesterday".to_string(),
                    days => format!("{days} days ago"),
                })
                .unwrap_or_default();
            offline = offline.push(
                container(
                    row![
                        column![
                            text(name).size(type_size::BODY),
                            ui::note(p, format!("{}, downloaded {when}", ui::human_size(file.size))),
                        ]
                        .spacing(2.0)
                        .width(Fill),
                        ui::secondary(
                            p,
                            "Install",
                            Some(Message::Install(Source::File(file.path.clone())))
                        ),
                    ]
                    .align_y(Alignment::Center)
                    .spacing(space::MD),
                )
                .padding(space::MD)
                .style(move |_| ui::card(p)),
            );
        }

        let apps = column![
            checkbox(self.with_apps)
                .label("Also update apps (Firefox, LibreOffice, \u{2026}) and the Linux system")
                .size(18)
                .text_size(type_size::BODY)
                .on_toggle(Message::WithApps),
            ui::note(p, "Needs the internet and can take a while on a slow connection."),
        ]
        .spacing(space::XS);

        let safe = ui::note(
            p,
            "Updates never touch your files: documents, pictures, downloads and settings are kept.",
        );

        column![
            container(online).padding(space::LG).style(move |_| ui::card(p)),
            container(offline).padding(space::LG).style(move |_| ui::card(p)),
            apps,
            gap::vertical(),
            row![
                container(safe).width(Fill),
                ui::secondary(p, "Close", Some(Message::Close))
            ]
            .spacing(space::MD)
            .align_y(Alignment::Center),
        ]
        .spacing(space::LG)
        .height(Fill)
        .into()
    }

    fn password_page(&self, p: Palette, source: &Source) -> Element<'_, Message> {
        let what = match source {
            Source::Online(version) => format!("Install HorizonOS {version}"),
            Source::File(path) => format!(
                "Install the update from {}",
                path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()
            ),
        };
        let mut form = column![
            ui::heading(what),
            ui::note(
                p,
                "Type your password to allow the update. It is the one you sign in with."
            ),
            text_input("Password", &self.password)
                .id(PASSWORD_ID)
                .secure(true)
                .size(type_size::BODY)
                .padding([space::SM, space::MD])
                .style(ui::field(p))
                .on_input(Message::Password)
                .on_submit(Message::Confirm),
        ]
        .spacing(space::MD);
        if self.wrong_password {
            form = form.push(ui::problem(p, horizon_core::settings::WRONG_PASSWORD));
        }
        form = form.push(
            row![
                gap::horizontal(),
                ui::secondary(p, "Cancel", Some(Message::Cancel)),
                ui::primary(
                    p,
                    "Install",
                    (!self.password.is_empty()).then_some(Message::Confirm)
                ),
            ]
            .spacing(space::SM),
        );
        container(form)
            .padding(space::LG)
            .style(move |_| ui::card(p))
            .into()
    }

    fn progress(&self, p: Palette, running: bool) -> Element<'_, Message> {
        let ok = matches!(self.stage, Stage::Finished { ok: true });
        let headline = if running {
            "Installing\u{2026} Keep the computer on."
        } else if ok {
            "The update is installed. Restart to start using it."
        } else {
            "The update did not finish."
        };
        let mut log = Column::new().spacing(2.0);
        for line in &self.log {
            log = log.push(
                text(line.as_str())
                    .size(type_size::CAPTION)
                    .font(iced::Font::MONOSPACE)
                    .color(ui::color(p.text_muted)),
            );
        }
        let mut page = column![
            text(headline).size(type_size::BODY + 2.0).font(ui::MEDIUM),
            container(scrollable(log).anchor_bottom().height(Fill).width(Fill))
                .padding(space::MD)
                .height(Fill)
                .style(move |_| ui::card(p)),
        ]
        .spacing(space::MD)
        .height(Fill);
        if !running {
            if !ok {
                page = page.push(ui::problem(
                    p,
                    "Nothing of yours was changed. Check the internet connection and try again; \
                     the lines above say what went wrong.",
                ));
            }
            let mut buttons = row![gap::horizontal()].spacing(space::SM);
            if ok {
                buttons = buttons
                    .push(ui::secondary(p, "Later", Some(Message::Close)))
                    .push(ui::primary(p, "Restart now", Some(Message::Restart)));
            } else {
                buttons = buttons
                    .push(ui::secondary(p, "Close", Some(Message::Close)))
                    .push(ui::primary(p, "Back", Some(Message::Cancel)));
            }
            page = page.push(buttons);
        }
        page.into()
    }
}

fn installed_version() -> String {
    std::fs::read_to_string("/usr/share/horizon/version")
        .map(|v| v.trim().to_string())
        .unwrap_or_else(|_| "0.1.0".into())
}

/// Asks `horizon-update --check` for the newest version. `Ok(None)` means
/// this computer is up to date.
fn check_online() -> Result<Option<String>, String> {
    let output = Command::new("horizon-update")
        .arg("--check")
        .stdin(Stdio::null())
        .output()
        .map_err(|problem| format!("Could not run horizon-update: {problem}"))?;
    let text = String::from_utf8_lossy(&output.stdout);
    let newest = text
        .lines()
        .find_map(|line| line.strip_prefix("Newest:"))
        .map(str::trim)
        .unwrap_or_default();
    if newest.is_empty() || newest.starts_with("unknown") {
        return Err("No answer from the update server. Check the internet connection.".into());
    }
    let installed = installed_version();
    Ok(is_newer(newest, &installed).then(|| newest.to_string()))
}

/// True when version `a` ("0.2.0") is newer than `b`.
fn is_newer(a: &str, b: &str) -> bool {
    let parts = |v: &str| -> Vec<u64> { v.split('.').map(|n| n.parse().unwrap_or(0)).collect() };
    parts(a) > parts(b)
}

/// Update files in the user's Downloads folder, newest first.
fn find_update_files() -> Vec<UpdateFile> {
    let Some(home) = std::env::var_os("HOME") else {
        return Vec::new();
    };
    let downloads = Path::new(&home).join("Downloads");
    let Ok(entries) = std::fs::read_dir(&downloads) else {
        return Vec::new();
    };
    let mut files: Vec<UpdateFile> = entries
        .flatten()
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            name.starts_with("horizonos-update") && name.ends_with(".tar.gz")
        })
        .filter_map(|entry| {
            let meta = entry.metadata().ok()?;
            Some(UpdateFile {
                path: entry.path(),
                size: meta.len(),
                modified: meta.modified().ok(),
            })
        })
        .collect();
    files.sort_by_key(|a| std::cmp::Reverse(a.modified));
    files
}

/// Checks the password with sudo, without doing anything else.
fn password_is_right(password: &str) -> bool {
    let child = Command::new("sudo")
        .args(["-S", "-k", "-p", "", "-v"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = writeln!(stdin, "{password}");
    }
    child.wait().is_ok_and(|status| status.success())
}

/// Runs `horizon-update` as the administrator, passing each line it prints
/// to `line`. Returns true when it succeeded.
fn install(source: &Source, with_apps: bool, password: &str, line: &dyn Fn(String)) -> bool {
    let mut args = vec!["-S", "-k", "-p", "", "horizon-update", "--yes"];
    args.push(if with_apps { "--apps" } else { "--no-apps" });
    let file;
    if let Source::File(path) = source {
        file = path.to_string_lossy().into_owned();
        args.push(&file);
    }
    let (reader, writer) = match std::io::pipe() {
        Ok(pipe) => pipe,
        Err(problem) => {
            line(format!("Could not start: {problem}"));
            return false;
        }
    };
    let Ok(writer_copy) = writer.try_clone() else {
        line("Could not start the update.".into());
        return false;
    };
    let child = Command::new("sudo")
        .args(&args)
        .stdin(Stdio::piped())
        .stdout(writer)
        .stderr(writer_copy)
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(problem) => {
            line(format!("Could not start the update: {problem}"));
            return false;
        }
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = writeln!(stdin, "{password}");
    }
    for text in BufReader::new(reader).lines().map_while(Result::ok) {
        // Progress bars redraw with carriage returns: keep the last state.
        let text = text.rsplit('\r').next().unwrap_or("").trim_end().to_string();
        if !text.is_empty() {
            line(text);
        }
    }
    child.wait().is_ok_and(|status| status.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number() {
        assert!(is_newer("0.1.10", "0.1.9"));
        assert!(is_newer("0.2.0", "0.1.1"));
        assert!(!is_newer("0.1.1", "0.1.1"));
        assert!(!is_newer("0.1.0", "0.1.1"));
    }
}
