//! What the Performance Center shows: memory, the programs using most of
//! it, the kind of disk, and how long starting the computer takes.
//!
//! Everything here only reads, except [`end_program`], which asks one of
//! the user's own programs to close (never a system process: the kernel
//! does not let a user end those).

use std::fs;
use std::process::Command;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Memory {
    pub total: u64,
    pub available: u64,
    /// Compressed memory (zram) or a swap file, in bytes.
    pub swap_total: u64,
    pub swap_used: u64,
}

impl Memory {
    pub fn used(&self) -> u64 {
        self.total.saturating_sub(self.available)
    }
}

pub fn memory() -> Memory {
    parse_meminfo(&fs::read_to_string("/proc/meminfo").unwrap_or_default())
}

fn parse_meminfo(text: &str) -> Memory {
    let value = |key: &str| -> u64 {
        text.lines()
            .find_map(|line| line.strip_prefix(key))
            .and_then(|rest| rest.trim().trim_end_matches("kB").trim().parse::<u64>().ok())
            .unwrap_or(0)
            * 1024
    };
    let swap_total = value("SwapTotal:");
    Memory {
        total: value("MemTotal:"),
        available: value("MemAvailable:"),
        swap_total,
        swap_used: swap_total.saturating_sub(value("SwapFree:")),
    }
}

/// How often programs had to wait for memory in the last 10 seconds, in
/// percent: above 10 the computer feels slow because memory is short.
pub fn memory_pressure() -> Option<f32> {
    let text = fs::read_to_string("/proc/pressure/memory").ok()?;
    let line = text.lines().find(|l| l.starts_with("some"))?;
    line.split_whitespace()
        .find_map(|part| part.strip_prefix("avg10="))?
        .parse()
        .ok()
}

/// A program and the memory it uses (all its processes together).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub name: String,
    pub memory: u64,
    /// Its processes, to end them.
    pub pids: Vec<u32>,
}

/// The signed-in user's programs using the most memory, most first.
pub fn heavy_programs(limit: usize) -> Vec<Program> {
    let uid = own_uid();
    let mut programs: Vec<Program> = Vec::new();
    let Ok(entries) = fs::read_dir("/proc") else {
        return programs;
    };
    for entry in entries.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else {
            continue;
        };
        let Ok(status) = fs::read_to_string(entry.path().join("status")) else {
            continue;
        };
        let Some((name, owner, memory)) = parse_status(&status) else {
            continue;
        };
        if Some(owner) != uid || memory == 0 {
            continue;
        }
        match programs.iter_mut().find(|p| p.name == name) {
            Some(program) => {
                program.memory += memory;
                program.pids.push(pid);
            }
            None => programs.push(Program {
                name,
                memory,
                pids: vec![pid],
            }),
        }
    }
    programs.sort_by_key(|p| std::cmp::Reverse(p.memory));
    programs.truncate(limit);
    programs
}

/// (name, owner's uid, resident memory in bytes) from `/proc/PID/status`.
fn parse_status(text: &str) -> Option<(String, u32, u64)> {
    let field = |key: &str| text.lines().find_map(|l| l.strip_prefix(key)).map(str::trim);
    let name = field("Name:")?.to_string();
    let uid = field("Uid:")?.split_whitespace().next()?.parse().ok()?;
    let memory = field("VmRSS:")
        .and_then(|v| v.trim_end_matches("kB").trim().parse::<u64>().ok())
        .unwrap_or(0)
        * 1024;
    Some((name, uid, memory))
}

fn own_uid() -> Option<u32> {
    use std::os::unix::fs::MetadataExt;
    fs::metadata("/proc/self").ok().map(|m| m.uid())
}

/// Asks a program to close, as closing its windows would. Unsaved work in
/// it may be lost.
pub fn end_program(pids: &[u32]) -> Result<(), String> {
    let mut args = vec!["-TERM".to_string()];
    args.extend(pids.iter().map(u32::to_string));
    let status = Command::new("kill")
        .args(&args)
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("The program could not be ended.".into())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiskKind {
    /// A spinning hard drive: slow to start programs.
    Hdd,
    Ssd,
    Nvme,
}

impl DiskKind {
    pub fn name(self) -> &'static str {
        match self {
            DiskKind::Hdd => "Hard drive (HDD)",
            DiskKind::Ssd => "SSD",
            DiskKind::Nvme => "NVMe SSD",
        }
    }
}

/// The kind of disk HorizonOS runs from.
pub fn system_disk() -> Option<DiskKind> {
    let source = run(&["findmnt", "-no", "SOURCE", "/"])?;
    let source = source.trim().split('[').next()?.to_string();
    let parent = run(&["lsblk", "-no", "PKNAME", &source])
        .map(|p| p.lines().next().unwrap_or_default().trim().to_string())
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| source.trim_start_matches("/dev/").to_string());
    if parent.starts_with("nvme") {
        return Some(DiskKind::Nvme);
    }
    let rotational = fs::read_to_string(format!("/sys/block/{parent}/queue/rotational")).ok()?;
    Some(if rotational.trim() == "1" {
        DiskKind::Hdd
    } else {
        DiskKind::Ssd
    })
}

/// How long the last start took, e.g. "38.2s", from `systemd-analyze`.
pub fn boot_time() -> Option<String> {
    parse_boot_time(&run(&["systemd-analyze"])?)
}

fn parse_boot_time(text: &str) -> Option<String> {
    let line = text.lines().find(|l| l.starts_with("Startup finished"))?;
    Some(line.rsplit_once("= ")?.1.trim().to_string())
}

/// The services that took longest to start, slowest first:
/// (time, service name).
pub fn slow_services(limit: usize) -> Vec<(String, String)> {
    run(&["systemd-analyze", "blame", "--no-pager"])
        .map(|text| parse_blame(&text, limit))
        .unwrap_or_default()
}

fn parse_blame(text: &str, limit: usize) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            let (time, name) = line.rsplit_once(' ')?;
            Some((time.trim().to_string(), name.trim().to_string()))
        })
        .take(limit)
        .collect()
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
    fn reads_memory() {
        let m = parse_meminfo(
            "MemTotal:        2000000 kB\nMemFree: 1 kB\nMemAvailable:     500000 kB\nSwapTotal: 1000 kB\nSwapFree: 400 kB\n",
        );
        assert_eq!(m.total, 2_000_000 * 1024);
        assert_eq!(m.used(), 1_500_000 * 1024);
        assert_eq!(m.swap_used, 600 * 1024);
    }

    #[test]
    fn reads_processes() {
        let status = "Name:\tfirefox\nUid:\t1000\t1000\t1000\t1000\nVmRSS:\t  204800 kB\n";
        assert_eq!(
            parse_status(status),
            Some(("firefox".into(), 1000, 204_800 * 1024))
        );
        // Kernel threads have no memory of their own.
        assert_eq!(
            parse_status("Name:\tkworker\nUid:\t0\t0\t0\t0\n"),
            Some(("kworker".into(), 0, 0))
        );
    }

    #[test]
    fn reads_startup_times() {
        let text = "Startup finished in 4.1s (firmware) + 2.0s (loader) + 3.5s (kernel) + 20.1s (userspace) = 29.7s \ngraphical.target reached after 20.0s in userspace.\n";
        assert_eq!(parse_boot_time(text), Some("29.7s".into()));
        let blame = "  12.002s NetworkManager-wait-online.service\n   1.5s systemd-udevd.service\n 900ms foo.service\n";
        assert_eq!(
            parse_blame(blame, 2),
            [
                (
                    "12.002s".to_string(),
                    "NetworkManager-wait-online.service".to_string()
                ),
                ("1.5s".to_string(), "systemd-udevd.service".to_string())
            ]
        );
    }
}
