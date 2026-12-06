//! What is inside the computer, for System Information and Device Manager:
//! graphics, firmware, battery wear, disks and their health, and the
//! devices that have no driver.
//!
//! Read from `/sys`, `lspci`, `lsusb`, `lsblk` and UDisks (`udisksctl`),
//! none of which need the administrator.

use std::fs;
use std::path::Path;
use std::process::Command;

/// A device on the computer's main bus (PCI): graphics, network, sound...
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// What kind of device, e.g. "Network controller".
    pub class: String,
    pub name: String,
    /// The driver in use; `None` when the device has none.
    pub driver: Option<String>,
    /// Drivers that could handle it but are not in use.
    pub modules: Vec<String>,
    /// The PCI id, e.g. `8086:0a2a`, to search for help on the internet.
    pub id: String,
}

impl Device {
    /// Devices people miss when they have no driver.
    pub fn important(&self) -> bool {
        let class = self.class.to_lowercase();
        [
            "network",
            "ethernet",
            "wireless",
            "vga",
            "3d",
            "display",
            "audio",
            "multimedia",
            "bluetooth",
        ]
        .iter()
        .any(|word| class.contains(word))
    }

    /// A short name for the kind of device.
    pub fn kind(&self) -> &'static str {
        let class = self.class.to_lowercase();
        if class.contains("vga") || class.contains("3d") || class.contains("display") {
            "Graphics"
        } else if class.contains("network") || class.contains("ethernet") || class.contains("wireless") {
            "Network"
        } else if class.contains("audio") || class.contains("multimedia") {
            "Sound"
        } else if class.contains("usb") {
            "USB"
        } else if class.contains("sata")
            || class.contains("storage")
            || class.contains("nvme")
            || class.contains("ide")
        {
            "Storage"
        } else if class.contains("bluetooth") {
            "Bluetooth"
        } else {
            "System"
        }
    }
}

/// Every PCI device, with its driver.
pub fn pci_devices() -> Vec<Device> {
    run(&["lspci", "-nnk"])
        .map(|text| parse_lspci(&text))
        .unwrap_or_default()
}

/// `lspci -nnk`: a line per device, then indented lines such as
/// `Kernel driver in use: iwlwifi`.
fn parse_lspci(text: &str) -> Vec<Device> {
    let mut devices: Vec<Device> = Vec::new();
    for line in text.lines() {
        if line.starts_with(|c: char| c.is_whitespace()) {
            let Some(device) = devices.last_mut() else {
                continue;
            };
            let line = line.trim();
            if let Some(driver) = line.strip_prefix("Kernel driver in use:") {
                device.driver = Some(driver.trim().to_string());
            } else if let Some(modules) = line.strip_prefix("Kernel modules:") {
                device.modules = modules.split(',').map(|m| m.trim().to_string()).collect();
            }
            continue;
        }
        // 00:14.3 Network controller [0280]: Intel Corporation Wi-Fi 6 AX201 [8086:a0f0] (rev 20)
        let Some((_, rest)) = line.split_once(' ') else {
            continue;
        };
        let Some((class, name)) = rest.split_once(": ") else {
            continue;
        };
        let class = strip_bracket(class);
        let id = name
            .rsplit('[')
            .find(|part| part.len() >= 10 && part.as_bytes().get(4) == Some(&b':'))
            .map(|part| part[..9].to_string())
            .unwrap_or_default();
        let name = name.split(" (rev").next().unwrap_or(name);
        let name = strip_bracket(name);
        devices.push(Device {
            class,
            name,
            driver: None,
            modules: Vec::new(),
            id,
        });
    }
    devices
}

/// "Network controller [0280]" → "Network controller".
fn strip_bracket(text: &str) -> String {
    match text.rfind(" [") {
        Some(at) if text.ends_with(']') => text[..at].to_string(),
        _ => text.to_string(),
    }
}

/// The names of the USB devices plugged in (mouse, webcam, Wi-Fi stick...),
/// without the computer's own USB hubs.
pub fn usb_devices() -> Vec<String> {
    run(&["lsusb"])
        .map(|text| {
            text.lines()
                .filter_map(|line| {
                    line.split_once("ID ")?
                        .1
                        .split_once(' ')
                        .map(|(_, n)| n.trim().to_string())
                })
                .filter(|name| !name.is_empty() && !name.contains("root hub"))
                .collect()
        })
        .unwrap_or_default()
}

/// The computer and its firmware, from `/sys/class/dmi/id`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Firmware {
    pub maker: String,
    pub model: String,
    pub board: String,
    pub bios: String,
    /// "UEFI" or "BIOS (legacy)".
    pub mode: String,
}

pub fn firmware() -> Firmware {
    let read = |name: &str| {
        fs::read_to_string(Path::new("/sys/class/dmi/id").join(name))
            .map(|s| s.trim().to_string())
            .unwrap_or_default()
    };
    let join = |parts: &[String]| {
        parts
            .iter()
            .filter(|p| !p.is_empty() && !p.eq_ignore_ascii_case("to be filled by o.e.m."))
            .cloned()
            .collect::<Vec<_>>()
            .join(" ")
    };
    Firmware {
        maker: read("sys_vendor"),
        model: join(&[read("product_name"), read("product_version")]),
        board: join(&[read("board_vendor"), read("board_name")]),
        bios: join(&[read("bios_vendor"), read("bios_version"), read("bios_date")]),
        mode: if Path::new("/sys/firmware/efi").exists() {
            "UEFI".into()
        } else {
            "BIOS (legacy)".into()
        },
    }
}

/// A laptop battery's wear.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BatteryHealth {
    pub name: String,
    /// How much it holds now compared with when it was new, in percent.
    pub health: Option<f32>,
    pub cycles: Option<u32>,
    pub percent: Option<u8>,
    pub status: String,
}

pub fn batteries() -> Vec<BatteryHealth> {
    let Ok(entries) = fs::read_dir("/sys/class/power_supply") else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let dir = entry.path();
            let read = |name: &str| {
                fs::read_to_string(dir.join(name))
                    .map(|s| s.trim().to_string())
                    .unwrap_or_default()
            };
            if read("type") != "Battery" || read("scope") == "Device" {
                return None;
            }
            let number = |name: &str| read(name).parse::<f64>().ok();
            let full = number("energy_full").or_else(|| number("charge_full"));
            let design = number("energy_full_design").or_else(|| number("charge_full_design"));
            let health = match (full, design) {
                (Some(full), Some(design)) if design > 0.0 => Some((full / design * 100.0).min(100.0) as f32),
                _ => None,
            };
            let name = [read("manufacturer"), read("model_name")]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            Some(BatteryHealth {
                name: if name.is_empty() { "Battery".into() } else { name },
                health,
                cycles: read("cycle_count").parse().ok().filter(|&c| c > 0),
                percent: read("capacity").parse().ok(),
                status: read("status"),
            })
        })
        .collect()
}

/// A disk and what UDisks knows of its health.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Disk {
    pub path: String,
    pub model: String,
    pub size: u64,
    /// "HDD", "SSD", "NVMe SSD", "USB".
    pub kind: String,
    /// `Some(true)`: the disk itself warns it is failing; back up now.
    pub failing: Option<bool>,
    pub temperature: Option<f32>,
    pub hours: Option<u64>,
}

pub fn disks() -> Vec<Disk> {
    let Some(text) = run(&["lsblk", "-dbnpo", "NAME,SIZE,ROTA,TRAN,TYPE,MODEL"]) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let path = parts.next()?.to_string();
            let size = parts.next()?.parse().ok()?;
            let rotational = parts.next()? == "1";
            let next = parts.next()?;
            // TRAN is empty for some disks, so TYPE may come first.
            let (transport, kind) = if next == "disk" {
                (String::new(), next.to_string())
            } else {
                (next.to_string(), parts.next()?.to_string())
            };
            if kind != "disk" || path.contains("zram") || path.contains("/loop") {
                return None;
            }
            let model = parts.collect::<Vec<_>>().join(" ");
            let kind = if transport == "usb" {
                "USB"
            } else if transport == "nvme" || path.contains("nvme") {
                "NVMe SSD"
            } else if rotational {
                "HDD"
            } else {
                "SSD"
            };
            let mut disk = Disk {
                path: path.clone(),
                model,
                size,
                kind: kind.into(),
                ..Default::default()
            };
            if let Some(info) = run(&["udisksctl", "info", "-b", &path]) {
                read_smart(&info, &mut disk);
            }
            Some(disk)
        })
        .collect()
}

/// The SMART lines of `udisksctl info`.
fn read_smart(text: &str, disk: &mut Disk) {
    let field = |key: &str| {
        text.lines()
            .find_map(|l| l.trim().strip_prefix(key))
            .map(|v| v.trim().to_string())
    };
    if field("SmartEnabled:").as_deref() == Some("true")
        || field("SmartSupported:").as_deref() == Some("true")
    {
        disk.failing = field("SmartFailing:").map(|v| v == "true");
    }
    if let Some(warning) = field("SmartCriticalWarning:") {
        disk.failing = Some(!(warning.is_empty() || warning == "[]"));
    }
    disk.temperature = field("SmartTemperature:")
        .and_then(|v| v.parse::<f32>().ok())
        .filter(|&k| k > 200.0)
        .map(|kelvin| kelvin - 273.15);
    disk.hours = field("SmartPowerOnSeconds:")
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|&s| s > 0)
        .map(|seconds| seconds / 3600);
}

/// The processor's architecture, e.g. `x86_64`.
pub fn architecture() -> String {
    run(&["uname", "-m"])
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

fn run(args: &[&str]) -> Option<String> {
    let output = Command::new(args[0])
        .args(&args[1..])
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_lspci() {
        let text = "00:02.0 VGA compatible controller [0300]: Intel Corporation HD Graphics 620 [8086:5916] (rev 02)\n\
                    \tSubsystem: Dell Device [1028:07a8]\n\
                    \tKernel driver in use: i915\n\
                    \tKernel modules: i915\n\
                    02:00.0 Network controller [0280]: Broadcom Inc. BCM4352 802.11ac [14e4:43b1] (rev 03)\n\
                    \tKernel modules: bcma, wl\n";
        let devices = parse_lspci(text);
        assert_eq!(devices.len(), 2);
        assert_eq!(devices[0].class, "VGA compatible controller");
        assert_eq!(devices[0].name, "Intel Corporation HD Graphics 620");
        assert_eq!(devices[0].driver.as_deref(), Some("i915"));
        assert_eq!(devices[0].kind(), "Graphics");
        assert_eq!(devices[1].driver, None);
        assert_eq!(devices[1].id, "14e4:43b1");
        assert!(devices[1].important());
        assert_eq!(devices[1].kind(), "Network");
    }

    #[test]
    fn reads_disk_health() {
        let mut disk = Disk::default();
        read_smart(
            "    SmartEnabled:               true\n    SmartFailing:               false\n    SmartPowerOnSeconds:        36000000\n    SmartTemperature:           308.15\n",
            &mut disk,
        );
        assert_eq!(disk.failing, Some(false));
        assert_eq!(disk.hours, Some(10000));
        assert!((disk.temperature.unwrap() - 35.0).abs() < 0.1);
    }
}
