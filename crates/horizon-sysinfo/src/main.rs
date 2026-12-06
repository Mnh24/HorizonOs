//! System Information: what is inside the computer, in one window.
//!
//! The summary (model, processor, memory, firmware), the health of the
//! disks and of the battery, and every device with its driver, the ones
//! without a driver first, as Device Manager shows them. "Copy all" puts a
//! plain-text report on the clipboard, to paste when asking for help.

use std::fmt::Write as _;

use horizon_core::hardware::{self, BatteryHealth, Device, Disk, Firmware};
use horizon_core::performance;
use horizon_core::settings::{self, About};
use horizon_core::theme::{space, type_size, Palette, Scheme};
use horizon_ui as ui;
use iced::widget::{button, column, container, row, scrollable, space as gap, text, Column};
use iced::{Alignment, Element, Fill, Task};

fn main() -> iced::Result {
    ui::app(
        "System Information",
        (760.0, 640.0),
        SysInfo::new,
        SysInfo::update,
        SysInfo::view,
        |s: &SysInfo| ui::iced_theme(s.scheme),
    )
}

/// Everything shown, read once on a background thread.
#[derive(Debug, Clone, Default)]
struct Facts {
    about: About,
    architecture: String,
    swap: u64,
    firmware: Firmware,
    disks: Vec<Disk>,
    batteries: Vec<BatteryHealth>,
    devices: Vec<Device>,
    usb: Vec<String>,
}

fn read_facts() -> Facts {
    let mut devices = hardware::pci_devices();
    // Devices without a driver first, then by kind.
    devices.sort_by_key(|d| (d.driver.is_some(), d.kind(), d.name.clone()));
    Facts {
        about: settings::about(),
        architecture: hardware::architecture(),
        swap: performance::memory().swap_total,
        firmware: hardware::firmware(),
        disks: hardware::disks(),
        batteries: hardware::batteries(),
        devices,
        usb: hardware::usb_devices(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Summary,
    Devices,
}

#[derive(Debug, Clone)]
enum Message {
    Read(Box<Facts>),
    Refresh,
    Tab(Tab),
    Copy,
    Search(String),
}

struct SysInfo {
    scheme: Scheme,
    glass: bool,
    facts: Option<Facts>,
    tab: Tab,
    copied: bool,
}

impl SysInfo {
    fn new() -> (Self, Task<Message>) {
        let config = ui::load_config();
        let tab = if std::env::args().any(|a| a == "devices") {
            Tab::Devices
        } else {
            Tab::Summary
        };
        (
            SysInfo {
                scheme: ui::scheme(&config),
                glass: config.appearance.glass,
                facts: None,
                tab,
                copied: false,
            },
            read(),
        )
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Read(facts) => self.facts = Some(*facts),
            Message::Refresh => {
                self.facts = None;
                self.copied = false;
                return read();
            }
            Message::Tab(tab) => self.tab = tab,
            Message::Copy => {
                if let Some(facts) = &self.facts {
                    self.copied = true;
                    return iced::clipboard::write(report(facts));
                }
            }
            Message::Search(id) => {
                let url = format!("https://duckduckgo.com/?q=linux+driver+{id}");
                let _ = ui::spawn(&["xdg-open", &url]);
            }
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let p = ui::palette(self.scheme, self.glass);
        let tab = |label: &'static str, tab: Tab| {
            button(text(label).size(type_size::BODY))
                .padding([space::SM, space::LG])
                .style(ui::list_button(p, self.tab == tab))
                .on_press(Message::Tab(tab))
        };
        let copy_label = if self.copied { "Copied" } else { "Copy all" };
        let header = row![
            ui::title("System Information"),
            gap::horizontal(),
            ui::secondary(p, "Refresh", Some(Message::Refresh)),
            ui::secondary(p, copy_label, self.facts.as_ref().map(|_| Message::Copy)),
        ]
        .spacing(space::SM)
        .align_y(Alignment::Center);
        let tabs = row![
            tab("Summary", Tab::Summary),
            tab("Devices and drivers", Tab::Devices)
        ]
        .spacing(space::XS);

        let body: Element<'_, Message> = match &self.facts {
            None => ui::note(p, "Looking at the computer\u{2026}"),
            Some(facts) => match self.tab {
                Tab::Summary => summary(p, facts),
                Tab::Devices => devices(p, facts),
            },
        };
        ui::window(
            p,
            column![
                header,
                tabs,
                scrollable(container(body).padding(iced::Padding {
                    right: space::MD,
                    ..Default::default()
                }))
                .height(Fill)
            ]
            .spacing(space::MD)
            .padding(space::XL),
        )
    }
}

fn read() -> Task<Message> {
    ui::background(|| Box::new(read_facts())).map(Message::Read)
}

/// A card with a name and its lines.
fn section<'a>(p: Palette, name: &'a str, content: Element<'a, Message>) -> Element<'a, Message> {
    container(column![text(name).size(type_size::BODY), content].spacing(space::SM))
        .width(Fill)
        .padding(space::LG)
        .style(move |_| ui::card(p))
        .into()
}

/// "Label    value" lines.
fn facts_table<'a>(p: Palette, lines: Vec<(&'static str, String)>) -> Element<'a, Message> {
    let mut table = Column::new().spacing(space::XS);
    for (label, value) in lines.into_iter().filter(|(_, v)| !v.is_empty()) {
        table = table.push(
            row![
                text(label)
                    .size(type_size::BODY)
                    .color(ui::color(p.text_muted))
                    .width(180),
                text(value).size(type_size::BODY),
            ]
            .spacing(space::MD),
        );
    }
    table.into()
}

fn summary(p: Palette, facts: &Facts) -> Element<'_, Message> {
    let a = &facts.about;
    let f = &facts.firmware;
    let model = [f.maker.as_str(), f.model.as_str()]
        .iter()
        .filter(|s| !s.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ");
    let computer = facts_table(
        p,
        vec![
            ("Device name", a.device_name.clone()),
            ("Model", model),
            ("Processor", a.processor.clone()),
            ("Architecture", facts.architecture.clone()),
            ("Memory", ui::human_size(a.memory)),
            (
                "Compressed memory",
                if facts.swap > 0 {
                    ui::human_size(facts.swap)
                } else {
                    String::new()
                },
            ),
            ("Motherboard", f.board.clone()),
            (
                "Firmware",
                format!("{} \u{00b7} {}", f.mode, f.bios)
                    .trim_end_matches(" \u{00b7} ")
                    .to_string(),
            ),
            ("HorizonOS", a.horizon.clone()),
            ("Linux", a.linux.clone()),
        ],
    );

    let mut page = column![section(p, "Computer", computer)].spacing(space::MD);

    let graphics: Vec<&Device> = facts.devices.iter().filter(|d| d.kind() == "Graphics").collect();
    if !graphics.is_empty() {
        let mut list = Column::new().spacing(space::XS);
        for device in graphics {
            list = list.push(device_line(p, device));
        }
        page = page.push(section(p, "Graphics", list.into()));
    }

    let mut disks = Column::new().spacing(space::SM);
    if facts.disks.is_empty() {
        disks = disks.push(ui::note(p, "No disks found."));
    }
    for disk in &facts.disks {
        let mut details = vec![disk.kind.clone(), ui::human_size(disk.size)];
        if let Some(t) = disk.temperature {
            details.push(format!("{t:.0} \u{00b0}C"));
        }
        if let Some(hours) = disk.hours {
            details.push(format!("used {hours} hours"));
        }
        let (health, problem) = match disk.failing {
            Some(true) => ("The disk warns it is failing. Back up your files now.", true),
            Some(false) => ("Healthy", false),
            None => ("Health not reported", false),
        };
        let name = if disk.model.is_empty() {
            disk.path.clone()
        } else {
            disk.model.clone()
        };
        disks = disks.push(
            column![
                text(name).size(type_size::BODY),
                ui::note(p, details.join(" \u{00b7} ")),
                if problem {
                    ui::problem(p, health)
                } else {
                    ui::note(p, health)
                },
            ]
            .spacing(2.0),
        );
    }
    page = page.push(section(p, "Disks", disks.into()));

    if !facts.batteries.is_empty() {
        let mut list = Column::new().spacing(space::SM);
        for battery in &facts.batteries {
            let mut lines = Vec::new();
            if let Some(percent) = battery.percent {
                lines.push(format!("{percent}% charged, {}", battery.status.to_lowercase()));
            }
            if let Some(health) = battery.health {
                let advice = if health < 60.0 {
                    " \u{2014} worn: it lasts much less than when new. A new battery helps."
                } else {
                    ""
                };
                lines.push(format!("Holds {health:.0}% of its original charge{advice}"));
            }
            if let Some(cycles) = battery.cycles {
                lines.push(format!("Charged {cycles} times"));
            }
            let mut item = column![text(battery.name.clone()).size(type_size::BODY)].spacing(2.0);
            for line in lines {
                item = item.push(ui::note(p, line));
            }
            list = list.push(item);
        }
        page = page.push(section(p, "Battery", list.into()));
    }
    page.into()
}

fn device_line(p: Palette, device: &Device) -> Element<'_, Message> {
    let driver = match &device.driver {
        Some(driver) => ui::note(p, format!("Driver: {driver}")),
        None => ui::problem(p, "No driver in use"),
    };
    column![text(device.name.clone()).size(type_size::BODY), driver]
        .spacing(2.0)
        .into()
}

fn devices(p: Palette, facts: &Facts) -> Element<'_, Message> {
    let missing: Vec<&Device> = facts
        .devices
        .iter()
        .filter(|d| d.driver.is_none() && d.important())
        .collect();
    let mut page = Column::new().spacing(space::MD);
    let advice = if missing.is_empty() {
        "Every important device has a driver.".to_string()
    } else {
        format!(
            "{} device(s) have no driver, so they may not work. Install HorizonOS updates first; \
             if that does not help, \u{201c}Search\u{201d} looks the device up on the internet. \
             Not every device has a Linux driver.",
            missing.len()
        )
    };
    page = page.push(if missing.is_empty() {
        ui::note(p, advice)
    } else {
        ui::problem(p, advice)
    });

    let mut list = Column::new().spacing(space::SM);
    let mut last_kind = "";
    for device in &facts.devices {
        let kind = if device.driver.is_none() {
            "Without a driver"
        } else {
            device.kind()
        };
        if kind != last_kind {
            list = list.push(text(kind).size(type_size::CAPTION).color(ui::color(p.text_muted)));
            last_kind = kind;
        }
        let mut line = row![container(device_line(p, device)).width(Fill)]
            .spacing(space::SM)
            .align_y(Alignment::Center);
        if device.driver.is_none() && !device.id.is_empty() {
            line = line.push(ui::secondary(
                p,
                "Search",
                Some(Message::Search(device.id.clone())),
            ));
        }
        list = list.push(line);
    }
    page = page.push(section(p, "Devices inside the computer", list.into()));

    let mut usb = Column::new().spacing(space::XS);
    if facts.usb.is_empty() {
        usb = usb.push(ui::note(p, "Nothing plugged in."));
    }
    for name in &facts.usb {
        usb = usb.push(text(name.clone()).size(type_size::BODY));
    }
    page.push(section(p, "USB devices", usb.into())).into()
}

/// A plain-text copy of everything, to paste when asking for help.
fn report(facts: &Facts) -> String {
    let a = &facts.about;
    let f = &facts.firmware;
    let mut out = String::new();
    let _ = writeln!(out, "HorizonOS {} (Linux {})", a.horizon, a.linux);
    let _ = writeln!(out, "Model: {} {}", f.maker, f.model);
    let _ = writeln!(out, "Processor: {} ({})", a.processor, facts.architecture);
    let _ = writeln!(out, "Memory: {}", ui::human_size(a.memory));
    let _ = writeln!(out, "Firmware: {} {}", f.mode, f.bios);
    for disk in &facts.disks {
        let _ = writeln!(
            out,
            "Disk: {} {} {} failing={:?}",
            disk.kind,
            disk.model,
            ui::human_size(disk.size),
            disk.failing
        );
    }
    for battery in &facts.batteries {
        let _ = writeln!(
            out,
            "Battery: {} health={:?} cycles={:?}",
            battery.name, battery.health, battery.cycles
        );
    }
    let _ = writeln!(out, "\nDevices:");
    for d in &facts.devices {
        let _ = writeln!(
            out,
            "  [{}] {} [{}] driver: {}",
            d.class,
            d.name,
            d.id,
            d.driver.as_deref().unwrap_or("NONE")
        );
    }
    let _ = writeln!(out, "\nUSB:");
    for name in &facts.usb {
        let _ = writeln!(out, "  {name}");
    }
    out
}
