//! The screen recorder (`Win+Alt+R`, or `horizon-comp --send record`).
//!
//! While it records, every frame drawn (at most [`FPS`] a second) is read
//! back and handed to `ffmpeg`, on its own thread so a slow disk or
//! processor drops frames instead of freezing the desktop. Nothing is
//! captured while the screen does not change, and the video keeps the real
//! timing (variable frame rate). The video goes to `Videos/Screen
//! recordings`. Sound is not recorded.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{sync_channel, SyncSender, TrySendError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::state::Horizon;

pub const FPS: u64 = 20;

pub struct Recorder {
    frames: Option<SyncSender<Vec<u8>>>,
    writer: Option<JoinHandle<()>>,
    child: Option<Child>,
    size: Option<(i32, i32)>,
    last: Option<Instant>,
    pub path: PathBuf,
}

/// Where the shell sees that a recording is going on.
fn marker() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("horizon-recording"))
}

impl Horizon {
    pub fn toggle_recording(&mut self) {
        if self.recorder.is_some() {
            self.stop_recording();
        } else if let Err(problem) = self.start_recording() {
            notify("Could not record the screen", &problem);
        }
    }

    fn start_recording(&mut self) -> Result<(), String> {
        let home = std::env::var_os("HOME").ok_or("no home folder")?;
        let dir = PathBuf::from(home).join("Videos").join("Screen recordings");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join(format!("Screen recording {}.mp4", crate::timestamp()));
        // ffmpeg starts once the first frame gives the size.
        self.recorder = Some(Recorder {
            frames: None,
            writer: None,
            child: None,
            size: None,
            last: None,
            path,
        });
        if let Some(marker) = marker() {
            let _ = std::fs::write(marker, "");
        }
        self.redraw();
        Ok(())
    }

    pub fn stop_recording(&mut self) {
        let Some(mut recorder) = self.recorder.take() else {
            return;
        };
        if let Some(marker) = marker() {
            let _ = std::fs::remove_file(marker);
        }
        let started = recorder.size.is_some();
        // Closing the pipe tells ffmpeg to finish the file.
        drop(recorder.frames.take());
        let path = recorder.path.clone();
        std::thread::spawn(move || {
            if let Some(writer) = recorder.writer.take() {
                let _ = writer.join();
            }
            let ok = recorder
                .child
                .as_mut()
                .is_some_and(|c| c.wait().is_ok_and(|s| s.success()));
            if ok && started {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                notify(
                    "Screen recording saved",
                    &format!("{name}, in Videos \u{2192} Screen recordings"),
                );
            } else {
                notify(
                    "The screen recording could not be saved",
                    "ffmpeg did not finish the video.",
                );
            }
        });
    }

    /// True when the next frame drawn should be read back for the recording.
    pub fn wants_recording_frame(&self) -> bool {
        self.recorder.as_ref().is_some_and(|r| {
            r.last
                .is_none_or(|last| last.elapsed() >= Duration::from_millis(1000 / FPS))
        })
    }

    /// Hands a frame of top-down RGBA rows to ffmpeg.
    pub fn record_frame(&mut self, pixels: &[u8], size: (i32, i32)) {
        let Some(recorder) = self.recorder.as_mut() else {
            return;
        };
        if recorder.size.is_none() {
            match start_ffmpeg(&recorder.path, size) {
                Ok((child, frames, writer)) => {
                    recorder.child = Some(child);
                    recorder.frames = Some(frames);
                    recorder.writer = Some(writer);
                    recorder.size = Some(size);
                }
                Err(problem) => {
                    notify("Could not record the screen", &problem);
                    self.recorder = None;
                    if let Some(marker) = marker() {
                        let _ = std::fs::remove_file(marker);
                    }
                    return;
                }
            }
        }
        // The screen changed size: keep recording the old size's frames only.
        if recorder.size != Some(size) {
            return;
        }
        recorder.last = Some(Instant::now());
        if let Some(frames) = &recorder.frames {
            match frames.try_send(pixels.to_vec()) {
                Ok(()) | Err(TrySendError::Full(_)) => {}
                Err(TrySendError::Disconnected(_)) => {
                    self.stop_recording();
                }
            }
        }
    }
}

type Started = (Child, SyncSender<Vec<u8>>, JoinHandle<()>);

fn start_ffmpeg(path: &std::path::Path, (width, height): (i32, i32)) -> Result<Started, String> {
    // H.264 needs even sizes.
    let scale = "scale=trunc(iw/2)*2:trunc(ih/2)*2";
    let mut child = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(["-f", "rawvideo", "-pix_fmt", "rgba"])
        .args(["-s", &format!("{width}x{height}")])
        .args(["-use_wallclock_as_timestamps", "1", "-i", "-"])
        .args([
            "-vf",
            scale,
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-crf",
            "26",
        ])
        .args([
            "-pix_fmt",
            "yuv420p",
            "-fps_mode",
            "vfr",
            "-movflags",
            "+faststart",
        ])
        .arg(path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("ffmpeg could not start: {e}"))?;
    let mut input = child.stdin.take().ok_or("ffmpeg has no input")?;
    // Two frames in flight at most: the rest are dropped, not queued.
    let (sender, receiver) = sync_channel::<Vec<u8>>(2);
    let writer = std::thread::spawn(move || {
        for frame in receiver {
            if input.write_all(&frame).is_err() {
                break;
            }
        }
    });
    Ok((child, sender, writer))
}

fn notify(title: &str, body: &str) {
    let _ = Command::new("notify-send")
        .args(["-a", "Screen recorder", "-i", "media-record", title, body])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}
