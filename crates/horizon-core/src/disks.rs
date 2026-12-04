//! Disks and partitions for the installer: reading them, and deleting,
//! creating and formatting partitions, as Windows Setup does.
//!
//! The layout comes from `parted` (partitions and the free space between
//! them) and `lsblk` (file systems, labels and which disk the live system
//! runs from). Changes are made with `parted` and the `mkfs` tools, as the
//! administrator (`sudo -n`; the live user may do so without a password).

use std::path::Path;
use std::process::{Command, Stdio};

/// Free space smaller than this is not shown (alignment gaps).
const MIN_FREE: u64 = 8 * 1024 * 1024;
/// Smallest space HorizonOS can be installed in.
pub const MIN_INSTALL: u64 = 12 * 1024 * 1024 * 1024;
/// Size of a new EFI system partition.
pub const ESP_SIZE: u64 = 512 * 1024 * 1024;
const MIB: u64 = 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disk {
    /// `/dev/sda`, `/dev/nvme0n1`.
    pub path: String,
    pub size: u64,
    pub model: String,
    /// A hard drive rather than an SSD.
    pub rotational: bool,
    /// `gpt`, `msdos`, or `None` for a disk with no partition table.
    pub table: Option<String>,
    /// The disk the live system runs from: shown, but never changed.
    pub live: bool,
    /// Partitions and free space, in order on the disk.
    pub spaces: Vec<Space>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Space {
    /// The partition number; `None` for free (unallocated) space.
    pub number: Option<u32>,
    /// Byte offsets on the disk, `end` included.
    pub start: u64,
    pub end: u64,
    pub size: u64,
    /// `/dev/sda2`; empty for free space.
    pub path: String,
    /// `ext4`, `ntfs`, `vfat`, ... or empty.
    pub file_system: String,
    pub label: String,
    /// An EFI system partition (where computers look for start-up files).
    pub esp: bool,
    /// A BIOS boot partition (GRUB on a GPT disk without UEFI).
    pub bios_boot: bool,
}

impl Space {
    pub fn is_free(&self) -> bool {
        self.number.is_none()
    }

    /// How the installer names it: "Partition 2: Windows (NTFS)".
    pub fn title(&self) -> String {
        let Some(number) = self.number else {
            return "Unallocated space".into();
        };
        let kind = if self.esp {
            "System (EFI)".to_string()
        } else if self.bios_boot {
            "BIOS boot".to_string()
        } else if !self.label.is_empty() {
            self.label.clone()
        } else {
            String::new()
        };
        match kind.is_empty() {
            true => format!("Partition {number}"),
            false => format!("Partition {number}: {kind}"),
        }
    }

    /// The file system as people know it.
    pub fn kind(&self) -> String {
        match self.file_system.as_str() {
            "" if self.is_free() => String::new(),
            "" => "Unformatted".into(),
            "vfat" | "fat32" | "fat16" => "FAT32".into(),
            "ntfs" | "ntfs3" => "NTFS".into(),
            "swap" => "Swap".into(),
            other => other.to_string(),
        }
    }
}

/// Whether the computer started in UEFI mode (else old BIOS mode).
pub fn uefi() -> bool {
    Path::new("/sys/firmware/efi").exists()
}

/// Every disk, with its partitions and free space. `test_only` lists only
/// loop devices (for trying the installer safely).
pub fn list(test_only: bool) -> Result<Vec<Disk>, String> {
    let output = run(&[
        "lsblk",
        "-J",
        "-b",
        "-o",
        "NAME,PATH,SIZE,TYPE,MODEL,ROTA,FSTYPE,LABEL,PARTN,PKNAME",
    ])?;
    let tree: serde_json::Value = serde_json::from_str(&output).map_err(|e| e.to_string())?;
    let live = live_disk();
    let mut disks = Vec::new();
    for device in tree["blockdevices"].as_array().into_iter().flatten() {
        let name = text(&device["name"]);
        let kind = text(&device["type"]);
        let wanted = if test_only {
            kind == "loop" && number(&device["size"]) > 0
        } else {
            kind == "disk"
                && !["zram", "sr", "fd", "loop", "ram"]
                    .iter()
                    .any(|p| name.starts_with(p))
                && number(&device["size"]) > 0
        };
        if !wanted {
            continue;
        }
        let path = text(&device["path"]);
        let printed = admin(&["parted", "-s", "-m", &path, "unit", "B", "print", "free"]).unwrap_or_default();
        let (table, mut spaces) = parse_parted(&printed);
        // File systems and labels, from lsblk (parted names them differently).
        for child in device["children"].as_array().into_iter().flatten() {
            let Some(partn) = child["partn"].as_u64() else {
                continue;
            };
            if let Some(space) = spaces.iter_mut().find(|s| s.number == Some(partn as u32)) {
                space.path = text(&child["path"]);
                let fs = text(&child["fstype"]);
                if !fs.is_empty() {
                    space.file_system = fs;
                }
                let label = text(&child["label"]);
                if !label.is_empty() {
                    space.label = label;
                }
            }
        }
        for space in &mut spaces {
            if space.path.is_empty() {
                if let Some(n) = space.number {
                    space.path = partition_path(&path, n);
                }
            }
        }
        disks.push(Disk {
            live: live.as_deref() == Some(name.as_str()),
            path,
            size: number(&device["size"]),
            model: text(&device["model"]).trim().to_string(),
            rotational: device["rota"]
                .as_bool()
                .unwrap_or_else(|| text(&device["rota"]) == "1"),
            table,
            spaces,
        });
    }
    Ok(disks)
}

fn text(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::Bool(b) => if *b { "1" } else { "0" }.into(),
        _ => String::new(),
    }
}

fn number(value: &serde_json::Value) -> u64 {
    value
        .as_u64()
        .or_else(|| value.as_str()?.parse().ok())
        .unwrap_or(0)
}

/// `/dev/sda` + 2 = `/dev/sda2`; `/dev/nvme0n1` + 2 = `/dev/nvme0n1p2`.
pub fn partition_path(disk: &str, number: u32) -> String {
    if disk.ends_with(|c: char| c.is_ascii_digit()) {
        format!("{disk}p{number}")
    } else {
        format!("{disk}{number}")
    }
}

/// The name of the disk the live system started from (`sdb`).
fn live_disk() -> Option<String> {
    let source = run(&["findmnt", "-no", "SOURCE", "/run/archiso/bootmnt"]).ok()?;
    let source = source.trim();
    if source.is_empty() {
        return None;
    }
    let parent = run(&["lsblk", "-no", "PKNAME", source]).ok()?;
    let parent = parent.lines().next().unwrap_or("").trim().to_string();
    Some(if parent.is_empty() {
        source.trim_start_matches("/dev/").to_string()
    } else {
        parent
    })
}

/// Reads `parted -m unit B print free`: the table type and the spaces.
fn parse_parted(text: &str) -> (Option<String>, Vec<Space>) {
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
    let mut table = None;
    let mut spaces = Vec::new();
    while let Some(line) = lines.next() {
        if line == "BYT;" {
            if let Some(header) = lines.next() {
                let fields: Vec<&str> = header.trim_end_matches(';').split(':').collect();
                table = fields
                    .get(5)
                    .filter(|t| !t.is_empty() && **t != "unknown" && **t != "loop")
                    .map(|t| t.to_string());
            }
            continue;
        }
        let fields: Vec<&str> = line.trim_end_matches(';').split(':').collect();
        if fields.len() < 5 {
            continue;
        }
        let bytes = |s: &str| s.trim_end_matches('B').parse::<u64>().ok();
        let (Some(start), Some(end), Some(size)) = (bytes(fields[1]), bytes(fields[2]), bytes(fields[3]))
        else {
            continue;
        };
        let free = fields[4] == "free";
        if free && size < MIN_FREE {
            continue;
        }
        let flags = fields.get(6).copied().unwrap_or("");
        spaces.push(Space {
            number: if free { None } else { fields[0].parse().ok() },
            start,
            end,
            size,
            path: String::new(),
            file_system: if free {
                String::new()
            } else {
                fields[4].to_string()
            },
            label: fields.get(5).copied().unwrap_or("").to_string(),
            esp: flags.contains("esp"),
            bios_boot: flags.contains("bios_grub"),
        });
    }
    if table.is_none() {
        spaces.clear();
    }
    (table, spaces)
}

/// Makes an empty partition table: GPT for UEFI computers, MBR for old BIOS.
pub fn new_table(disk: &Disk) -> Result<(), String> {
    guard(disk)?;
    let label = if uefi() { "gpt" } else { "msdos" };
    admin(&["wipefs", "--all", "--quiet", &disk.path])?;
    admin(&["parted", "-s", &disk.path, "mklabel", label]).map(drop)
}

/// Deletes a partition.
pub fn delete(disk: &Disk, space: &Space) -> Result<(), String> {
    guard(disk)?;
    let number = space.number.ok_or("that is not a partition")?;
    let _ = admin(&["umount", &space.path]);
    let _ = admin(&["swapoff", &space.path]);
    admin(&["parted", "-s", &disk.path, "rm", &number.to_string()])?;
    settle(disk);
    Ok(())
}

/// File systems a new partition can have.
pub const FORMATS: &[(&str, &str)] = &[
    ("ext4", "ext4 (for Linux and HorizonOS)"),
    ("ntfs", "NTFS (for Windows)"),
    ("vfat", "FAT32 (for USB sticks and every system)"),
];

/// Makes a partition of `size` bytes at the start of the free `space`, and
/// formats it.
pub fn create(disk: &Disk, space: &Space, size: u64, format: &str, label: &str) -> Result<(), String> {
    guard(disk)?;
    if !space.is_free() {
        return Err("choose unallocated space".into());
    }
    let (start, end) = aligned(space.start, space.start.saturating_add(size).min(space.end + 1));
    if end <= start + MIB {
        return Err("there is not enough space".into());
    }
    let kind = match format {
        "ntfs" => "ntfs",
        "vfat" => "fat32",
        _ => "ext4",
    };
    // On GPT this is the partition's name; on MBR it must be "primary".
    let name = if disk.table.as_deref() == Some("gpt") && !label.is_empty() {
        label
    } else {
        "primary"
    };
    let before = numbers(disk);
    admin(&[
        "parted",
        "-s",
        "-a",
        "optimal",
        &disk.path,
        "unit",
        "B",
        "mkpart",
        name,
        kind,
        &start.to_string(),
        &(end - 1).to_string(),
    ])?;
    settle(disk);
    let made = numbers(disk)
        .into_iter()
        .find(|n| !before.contains(n))
        .ok_or("the new partition did not appear")?;
    format_partition(&partition_path(&disk.path, made), format, label)
}

/// Formats a partition, erasing what is on it.
pub fn format_partition(path: &str, format: &str, label: &str) -> Result<(), String> {
    let _ = admin(&["umount", path]);
    let result = match format {
        "ntfs" => admin(&["mkfs.ntfs", "-Q", "-F", "-L", label, path]),
        "vfat" => admin(&[
            "mkfs.fat",
            "-F",
            "32",
            "-n",
            &label.to_uppercase().chars().take(11).collect::<String>(),
            path,
        ]),
        _ => admin(&["mkfs.ext4", "-q", "-F", "-L", label, path]),
    };
    result.map(drop)
}

/// Rounds a range to whole MiB, as disks like.
fn aligned(start: u64, end: u64) -> (u64, u64) {
    let start = start.div_ceil(MIB).max(1) * MIB;
    let end = end / MIB * MIB;
    (start, end)
}

fn numbers(disk: &Disk) -> Vec<u32> {
    let printed = admin(&["parted", "-s", "-m", &disk.path, "unit", "B", "print"]).unwrap_or_default();
    parse_parted(&printed).1.iter().filter_map(|s| s.number).collect()
}

fn settle(disk: &Disk) {
    let _ = admin(&["partprobe", &disk.path]);
    let _ = Command::new("udevadm").arg("settle").status();
}

fn guard(disk: &Disk) -> Result<(), String> {
    if disk.live {
        return Err("HorizonOS is running from this disk; it cannot be changed".into());
    }
    Ok(())
}

/// Whether HorizonOS fits in `space` (a partition is formatted, free space
/// gets new partitions).
pub fn can_install(disk: &Disk, space: &Space) -> Result<(), String> {
    guard(disk)?;
    if space.esp || space.bios_boot {
        return Err("This partition is needed to start the computer. Choose another one.".into());
    }
    if space.size < MIN_INSTALL {
        return Err(format!("HorizonOS needs at least {} here.", human(MIN_INSTALL)));
    }
    let table = disk.table.as_deref();
    if table.is_none() {
        return Err("This disk has no partitions yet. Click New, or Delete all.".into());
    }
    if uefi() && !space.is_free() && !disk.spaces.iter().any(|s| s.esp) {
        return Err("This disk has no EFI system partition. Install in unallocated space instead.".into());
    }
    if !uefi() && table == Some("gpt") && !space.is_free() && !disk.spaces.iter().any(|s| s.bios_boot) {
        return Err("This computer starts in BIOS mode: install in unallocated space instead.".into());
    }
    if uefi() && table == Some("msdos") {
        return Err("This disk uses the old MBR layout, which this computer cannot start from. Delete all partitions to use it.".into());
    }
    Ok(())
}

/// Sizes as people read them: "465.8 GB".
pub fn human(bytes: u64) -> String {
    let gb = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    if gb >= 1.0 {
        format!("{gb:.1} GB")
    } else {
        format!("{:.0} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

fn run(command: &[&str]) -> Result<String, String> {
    let output = Command::new(command[0])
        .args(&command[1..])
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{}: {e}", command[0]))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).to_string())
    } else {
        let problem = String::from_utf8_lossy(&output.stderr);
        Err(problem
            .trim()
            .lines()
            .last()
            .unwrap_or("it did not work")
            .to_string())
    }
}

/// Runs as the administrator (directly when already root).
fn admin(command: &[&str]) -> Result<String, String> {
    if rustix_is_root() {
        return run(command);
    }
    let mut with = vec!["sudo", "-n"];
    with.extend(command);
    run(&with)
}

fn rustix_is_root() -> bool {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("Uid:"))
                .and_then(|l| l.split_whitespace().nth(1).map(|u| u == "0"))
        })
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    const GPT: &str = "BYT;\n/dev/sda:32212254720B:scsi:512:512:gpt:ATA Disk:;\n\
        1:17408B:1048575B:1031168B:free;\n\
        1:1048576B:537919487B:536870912B:fat32:ESP:boot, esp;\n\
        2:537919488B:10737418239B:10199498752B:ntfs:Basic data partition:msftdata;\n\
        1:10737418240B:32212237823B:21474819584B:free;\n";

    #[test]
    fn reads_parted() {
        let (table, spaces) = parse_parted(GPT);
        assert_eq!(table.as_deref(), Some("gpt"));
        assert_eq!(spaces.len(), 3, "the tiny gap is hidden");
        assert!(spaces[0].esp);
        assert_eq!(spaces[1].number, Some(2));
        assert!(spaces[2].is_free());
        assert_eq!(spaces[2].size, 21474819584);
        assert_eq!(spaces[2].title(), "Unallocated space");
        assert_eq!(spaces[0].title(), "Partition 1: System (EFI)");
    }

    #[test]
    fn empty_disk_has_no_table() {
        let (table, spaces) = parse_parted("BYT;\n/dev/sdb:1073741824B:scsi:512:512:unknown::;\n");
        assert_eq!(table, None);
        assert!(spaces.is_empty());
    }

    #[test]
    fn names_partitions() {
        assert_eq!(partition_path("/dev/sda", 2), "/dev/sda2");
        assert_eq!(partition_path("/dev/nvme0n1", 2), "/dev/nvme0n1p2");
        assert_eq!(partition_path("/dev/mmcblk0", 1), "/dev/mmcblk0p1");
        assert_eq!(aligned(17408, 10 * MIB + 5), (MIB, 10 * MIB));
        assert_eq!(human(21474819584), "20.0 GB");
    }
}
