//! Small pictures of the open windows, for Task View.
//!
//! When Task View opens, the shell sends `thumbnails`; the compositor draws
//! every window (minimised ones too) at a small size into
//! `$XDG_RUNTIME_DIR/horizon-thumbs/<id>.png`, `<id>` being the number the
//! shell knows the window by (its taskbar handle), then answers `ok`. They
//! are only made on request, so they cost nothing the rest of the time.

use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::element::AsRenderElements;
use smithay::backend::renderer::gles::{GlesRenderer, GlesTexture};
use smithay::backend::renderer::{Bind, Offscreen};
use smithay::desktop::Window;
use smithay::utils::{Scale, Transform};

use crate::render::FrameElement;
use crate::state::Horizon;

/// The largest a thumbnail is, in pixels.
const MAX_WIDTH: f64 = 400.0;
const MAX_HEIGHT: f64 = 260.0;
const CLEAR: [f32; 4] = [0.0, 0.0, 0.0, 0.0];

pub fn dir() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR").map(|d| PathBuf::from(d).join("horizon-thumbs"))
}

/// Draws the thumbnails asked for, then answers every request.
pub fn save(state: &mut Horizon, renderer: &mut GlesRenderer) {
    if state.thumbnail_requests.is_empty() {
        return;
    }
    let answer = match draw_all(state, renderer) {
        Ok(count) => format!("ok {count}"),
        Err(problem) => format!("error: {problem}"),
    };
    for mut reply in state.thumbnail_requests.drain(..) {
        let _ = writeln!(reply, "{answer}");
    }
}

fn draw_all(state: &Horizon, renderer: &mut GlesRenderer) -> Result<usize, String> {
    let dir = dir().ok_or("no runtime folder")?;
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut count = 0;
    for window in state.all_windows() {
        let ids = state.handle_ids(&window);
        if ids.is_empty() {
            continue;
        }
        match draw(renderer, &window) {
            Ok((pixels, (w, h))) => {
                for id in ids {
                    let path = dir.join(format!("{id}.png"));
                    crate::backend::write_png(&path, w as u32, h as u32, &pixels)?;
                }
                count += 1;
            }
            Err(problem) => eprintln!("horizon-comp: no thumbnail for a window: {problem}"),
        }
    }
    Ok(count)
}

fn draw(renderer: &mut GlesRenderer, window: &Window) -> Result<(Vec<u8>, (i32, i32)), String> {
    let geometry = window.geometry();
    if geometry.size.w <= 0 || geometry.size.h <= 0 {
        return Err("the window has no size yet".into());
    }
    let scale = (MAX_WIDTH / geometry.size.w as f64)
        .min(MAX_HEIGHT / geometry.size.h as f64)
        .min(1.0);
    let width = ((geometry.size.w as f64 * scale).round() as i32).max(1);
    let height = ((geometry.size.h as f64 * scale).round() as i32).max(1);
    // Place the window's own top-left corner (not its shadow) at 0,0.
    let location = (smithay::utils::Point::<i32, smithay::utils::Logical>::from((0, 0)) - geometry.loc)
        .to_physical_precise_round(scale);
    let elements: Vec<FrameElement> = window.render_elements(renderer, location, Scale::from(scale), 1.0);
    let mut texture: GlesTexture =
        Offscreen::<GlesTexture>::create_buffer(renderer, Fourcc::Abgr8888, (width, height).into())
            .map_err(|e| e.to_string())?;
    let mut target = renderer.bind(&mut texture).map_err(|e| e.to_string())?;
    OutputDamageTracker::new((width, height), 1.0, Transform::Flipped180)
        .render_output(renderer, &mut target, 0, &elements, CLEAR)
        .map_err(|e| format!("{e:?}"))?;
    let pixels = crate::backend::read_pixels(renderer, &target, (width, height))?;
    Ok((pixels, (width, height)))
}

impl Horizon {
    /// Asks for thumbnails; `reply` gets `ok` once they are written.
    pub fn request_thumbnails(&mut self, reply: UnixStream) {
        self.thumbnail_requests.push(reply);
        self.redraw();
    }
}
