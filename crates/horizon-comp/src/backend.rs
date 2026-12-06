//! Where frames go: off screen (for tests and screenshots), or into a window
//! on an existing desktop (for development). Running directly on a PC's
//! screen, keyboard and mouse is the next stage; see `docs/COMPOSITOR.md`.

use std::io::Write;
use std::time::Duration;

use smithay::backend::allocator::Fourcc;
use smithay::backend::egl::{EGLContext, EGLDevice, EGLDisplay};
use smithay::backend::renderer::gles::{GlesRenderer, GlesTarget, GlesTexture};
use smithay::backend::renderer::{Bind, ExportMem, Offscreen, TextureMapping};
use smithay::backend::winit::{self, WinitEvent};
use smithay::desktop::layer_map_for_output;
use smithay::output::{Mode, Output, PhysicalProperties, Subpixel};
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::calloop::EventLoop;
use smithay::reexports::wayland_server::Display;
use smithay::utils::{Rectangle, Transform};

use crate::render::Frames;
use crate::state::Horizon;

const FRAME: Duration = Duration::from_millis(16);

fn new_output(state: &mut Horizon, name: &str, size: (i32, i32), transform: Transform) -> Output {
    let output = Output::new(
        name.to_string(),
        PhysicalProperties {
            size: (0, 0).into(),
            subpixel: Subpixel::Unknown,
            make: "HorizonOS".into(),
            model: name.into(),
        },
    );
    let _global = output.create_global::<Horizon>(&state.display_handle);
    let mode = Mode {
        size: size.into(),
        refresh: 60_000,
    };
    output.change_current_state(Some(mode), Some(transform), None, Some((0, 0).into()));
    output.set_preferred(mode);
    state.space.map_output(&output, (0, 0));
    output
}

/// After a frame: tell programs it was shown, so they draw the next one,
/// and tidy up.
pub(crate) fn frame_done(state: &mut Horizon, output: &Output) {
    let time = state.start_time.elapsed();
    for window in state.space.elements() {
        window.send_frame(output, time, Some(Duration::ZERO), |_, _| Some(output.clone()));
    }
    {
        let mut layers = layer_map_for_output(output);
        for layer in layers.layers() {
            layer.send_frame(output, time, Some(Duration::ZERO), |_, _| Some(output.clone()));
        }
        layers.cleanup();
    }
    state.space.refresh();
    state.popups.cleanup();
    let _ = state.display_handle.flush_clients();
}

/// True when the next frame must be read back: for a screenshot, or for
/// the screen recording.
pub(crate) fn wants_pixels(state: &Horizon) -> bool {
    !state.screenshots.is_empty() || state.wants_recording_frame()
}

/// While recording, a frame drawn too soon after the last captured one is
/// not captured; drawing again shortly makes sure the change is recorded.
pub(crate) fn recording_catch_up(state: &mut Horizon, captured: bool) {
    if state.recorder.is_some() && !captured {
        state.needs_redraw = true;
    }
}

/// Saves every screenshot asked for from one frame's pixels, and adds the
/// frame to the screen recording.
pub(crate) fn save_screenshots(state: &mut Horizon, result: Result<(Vec<u8>, (i32, i32)), String>) {
    if let Ok((pixels, size)) = &result {
        if state.wants_recording_frame() {
            state.record_frame(pixels, *size);
        }
    }
    for (path, reply) in state.screenshots.drain(..) {
        let answer = match &result {
            Ok((pixels, (w, h))) => write_png(&path, *w as u32, *h as u32, pixels).map(|()| "ok".to_string()),
            Err(problem) => Err(problem.clone()),
        };
        let line = answer.unwrap_or_else(|problem| format!("error: {problem}"));
        match reply {
            Some(mut reply) => {
                let _ = writeln!(reply, "{line}");
            }
            None if line != "ok" => eprintln!("horizon-comp: screenshot not saved: {line}"),
            None => {}
        }
    }
}

fn after_frame(state: &mut Horizon, output: &Output, saved: Option<Result<Vec<u8>, String>>) {
    frame_done(state, output);
    recording_catch_up(state, saved.is_some());
    if let Some(result) = saved {
        let size = output.current_mode().map(|m| m.size).unwrap_or_default();
        save_screenshots(state, result.map(|pixels| (pixels, (size.w, size.h))));
    }
    let _ = state.display_handle.flush_clients();
}

/// Reads back what was just drawn into `target`, as top-down RGBA rows.
pub(crate) fn read_pixels(
    renderer: &mut GlesRenderer,
    target: &GlesTarget<'_>,
    size: (i32, i32),
) -> Result<Vec<u8>, String> {
    let region = Rectangle::from_size(size.into());
    let mapping = renderer
        .copy_framebuffer(target, region, Fourcc::Abgr8888)
        .map_err(|e| e.to_string())?;
    let flipped = mapping.flipped();
    let bytes = renderer.map_texture(&mapping).map_err(|e| e.to_string())?;
    let row = size.0 as usize * 4;
    let mut pixels = Vec::with_capacity(bytes.len());
    if flipped {
        for line in bytes.chunks_exact(row).rev() {
            pixels.extend_from_slice(line);
        }
    } else {
        pixels.extend_from_slice(bytes);
    }
    Ok(pixels)
}

pub(crate) fn write_png(path: &std::path::Path, width: u32, height: u32, rgba: &[u8]) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(rgba).map_err(|e| e.to_string())
}

/// Draws off screen with a software or GPU EGL device and no display. Used
/// for automated tests: the only way to see the result is a screenshot.
pub fn headless(size: (i32, i32), after_start: impl FnOnce(&Horizon, bool)) -> Result<(), String> {
    let mut event_loop: EventLoop<Horizon> = EventLoop::try_new().map_err(|e| e.to_string())?;
    let display: Display<Horizon> = Display::new().map_err(|e| e.to_string())?;
    let mut state = Horizon::new(&mut event_loop, display, |state| state);
    crate::control::listen(&event_loop)?;
    state.loop_handle = Some(event_loop.handle());
    crate::xwayland::start(&event_loop, &mut state);

    let mut devices: Vec<EGLDevice> = EGLDevice::enumerate().map_err(|e| e.to_string())?.collect();
    devices.sort_by_key(|device| !device.is_software());
    let device = devices.into_iter().next().ok_or("no EGL device to draw with")?;
    let egl = unsafe { EGLDisplay::new(device) }.map_err(|e| e.to_string())?;
    let context = EGLContext::new(&egl).map_err(|e| e.to_string())?;
    let mut renderer = unsafe { GlesRenderer::new(context) }.map_err(|e| e.to_string())?;
    let mut frames = Frames::new(&mut renderer);

    // Like a real GL screen, the target's rows run bottom to top.
    let output = new_output(&mut state, "HEADLESS-1", size, Transform::Flipped180);
    let mut screen: GlesTexture =
        Offscreen::<GlesTexture>::create_buffer(&mut renderer, Fourcc::Abgr8888, (size.0, size.1).into())
            .map_err(|e| e.to_string())?;

    after_start(&state, frames.blur_enabled());

    event_loop
        .handle()
        .insert_source(Timer::from_duration(FRAME), move |_, _, state| {
            crate::thumbnails::save(state, &mut renderer);
            if state.needs_redraw || !state.screenshots.is_empty() {
                state.needs_redraw = false;
                let saved = match renderer.bind(&mut screen) {
                    Ok(mut target) => {
                        let drawn = frames.render(state, &mut renderer, &mut target, &output);
                        if let Err(problem) = &drawn {
                            eprintln!("horizon-comp: a frame could not be drawn: {problem}");
                        }
                        wants_pixels(state)
                            .then(|| drawn.and_then(|()| read_pixels(&mut renderer, &target, size)))
                    }
                    Err(problem) => Some(Err(problem.to_string())),
                };
                state.scene_changed = false;
                after_frame(state, &output, saved);
            }
            TimeoutAction::ToDuration(FRAME)
        })
        .map_err(|e| e.to_string())?;
    // Settings changes (keyboard languages); no screen to turn off here.
    event_loop
        .handle()
        .insert_source(Timer::from_duration(crate::prefs::CHECK_EVERY), |_, _, state| {
            state.check_prefs();
            TimeoutAction::ToDuration(crate::prefs::CHECK_EVERY)
        })
        .map_err(|e| e.to_string())?;

    event_loop
        .run(None, &mut state, |_| {})
        .map_err(|e| e.to_string())
}

/// Runs as a window on an existing Wayland or X11 desktop.
pub fn windowed(after_start: impl FnOnce(&Horizon, bool)) -> Result<(), String> {
    let mut event_loop: EventLoop<Horizon> = EventLoop::try_new().map_err(|e| e.to_string())?;
    let display: Display<Horizon> = Display::new().map_err(|e| e.to_string())?;
    let mut state = Horizon::new(&mut event_loop, display, |state| state);
    crate::control::listen(&event_loop)?;
    state.loop_handle = Some(event_loop.handle());
    crate::xwayland::start(&event_loop, &mut state);

    let (mut backend, events) = winit::init::<GlesRenderer>().map_err(|e| e.to_string())?;
    let mut frames = Frames::new(backend.renderer());
    let size = backend.window_size();
    let output = new_output(&mut state, "WINDOW-1", (size.w, size.h), Transform::Flipped180);

    after_start(&state, frames.blur_enabled());

    event_loop
        .handle()
        .insert_source(events, move |event, _, state| match event {
            WinitEvent::Resized { size, .. } => {
                let mode = Mode {
                    size,
                    refresh: 60_000,
                };
                output.change_current_state(Some(mode), None, None, None);
                layer_map_for_output(&output).arrange();
                state.redraw();
            }
            WinitEvent::Input(event) => state.process_input(event),
            WinitEvent::Redraw => {
                crate::thumbnails::save(state, backend.renderer());
                if state.needs_redraw || !state.screenshots.is_empty() {
                    state.needs_redraw = false;
                    let size = backend.window_size();
                    let saved = match backend.bind() {
                        Ok((renderer, mut target)) => {
                            let drawn = frames.render(state, renderer, &mut target, &output);
                            if let Err(problem) = &drawn {
                                eprintln!("horizon-comp: a frame could not be drawn: {problem}");
                            }
                            wants_pixels(state).then(|| {
                                drawn.and_then(|()| read_pixels(renderer, &target, (size.w, size.h)))
                            })
                        }
                        Err(problem) => Some(Err(problem.to_string())),
                    };
                    let damage = Rectangle::from_size(size);
                    if let Err(problem) = backend.submit(Some(&[damage])) {
                        eprintln!("horizon-comp: a frame could not be shown: {problem}");
                    }
                    state.scene_changed = false;
                    after_frame(state, &output, saved);
                }
                backend.window().request_redraw();
            }
            WinitEvent::CloseRequested => state.loop_signal.stop(),
            _ => {}
        })
        .map_err(|e| e.to_string())?;

    event_loop
        .run(None, &mut state, |_| {})
        .map_err(|e| e.to_string())
}
