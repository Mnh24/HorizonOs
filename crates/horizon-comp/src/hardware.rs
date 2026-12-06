//! Running directly on a PC: its screens, keyboard and mouse.
//!
//! - The *session* (libseat, through systemd-logind) gives us the graphics
//!   card and input devices, and takes them away when the user switches to a
//!   text console.
//! - The graphics card is driven with DRM/KMS: one output per connected
//!   screen, each placed to the right of the previous one. Frames are drawn
//!   with OpenGL ES through GBM; on computers without a working GPU driver
//!   (including most virtual machines) Mesa draws them in software, off
//!   screen, and the pixels are copied to the screen ([`copy_to_screen`]).
//! - Keyboard, mouse and touchpad come from libinput.
//!
//! This follows the structure of Smithay's "anvil" example, reduced to one
//! graphics card.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use smithay::backend::allocator::gbm::{GbmAllocator, GbmBufferFlags, GbmDevice};
use smithay::backend::allocator::{Format, Fourcc, Modifier};
use smithay::backend::drm::{DrmDevice, DrmDeviceFd, DrmEvent, DrmNode, GbmBufferedSurface};
use smithay::backend::egl::{EGLContext, EGLDevice, EGLDisplay};
use smithay::backend::input::InputEvent;
use smithay::backend::libinput::{LibinputInputBackend, LibinputSessionInterface};
use smithay::backend::renderer::gles::{GlesRenderer, GlesTexture};
use smithay::backend::renderer::{Bind, Offscreen};
use smithay::backend::session::libseat::LibSeatSession;
use smithay::backend::session::{Event as SessionEvent, Session};
use smithay::backend::udev::{all_gpus, primary_gpu, UdevBackend, UdevEvent};
use smithay::desktop::layer_map_for_output;
use smithay::output::{Mode, Output, PhysicalProperties, Subpixel};
use smithay::reexports::calloop::timer::{TimeoutAction, Timer};
use smithay::reexports::calloop::EventLoop;
use smithay::reexports::drm::control::{crtc, ModeTypeFlags};
use smithay::reexports::input::Libinput;
use smithay::reexports::rustix::fs::OFlags;
use smithay::reexports::wayland_server::Display;
use smithay::utils::{DeviceFd, Transform};
use smithay_drm_extras::drm_scanner::{DrmScanEvent, DrmScanner};

use crate::render::{FrameElement, Frames};
use crate::state::Horizon;

type Allocator = GbmAllocator<DrmDeviceFd>;
/// A screen's queue of buffers: draw into the next free one, then queue it
/// to be shown at the screen's next refresh.
type Screen = GbmBufferedSurface<Allocator, ()>;

/// The formats screens are asked to show, best first.
const SCREEN_FORMATS: [Fourcc; 2] = [Fourcc::Xrgb8888, Fourcc::Argb8888];

/// Flat grey shown while nothing else is drawn.
const CLEAR: [f32; 4] = [0.06, 0.07, 0.09, 1.0];
/// How often to check whether something needs drawing while the screens
/// are idle (a frame that is waiting for the screen is not redrawn early).
const IDLE_CHECK: Duration = Duration::from_millis(8);

struct ScreenState {
    output: Output,
    screen: Screen,
    /// A frame was handed to the screen and has not been shown yet.
    waiting: bool,
}

struct Hardware {
    renderer: GlesRenderer,
    frames: Frames,
    drm: DrmDevice,
    allocator: Allocator,
    render_formats: Vec<Format>,
    /// Draw frames off screen and copy them to the screen (see
    /// [`copy_to_screen`]). On with software rendering, or `HORIZON_SCREEN_COPY=1`.
    copy: bool,
    scanner: DrmScanner,
    screens: HashMap<crtc::Handle, ScreenState>,
    active: bool,
    /// The screens are turned off for being idle.
    off: bool,
}

impl Hardware {
    /// Sets up a newly connected screen at its preferred mode.
    fn connect(
        &mut self,
        state: &mut Horizon,
        connector: smithay::reexports::drm::control::connector::Info,
        crtc: crtc::Handle,
    ) {
        let name = format!("{}-{}", connector.interface().as_str(), connector.interface_id());
        let Some(mode) = connector
            .modes()
            .iter()
            .find(|m| m.mode_type().contains(ModeTypeFlags::PREFERRED))
            .or_else(|| connector.modes().first())
            .copied()
        else {
            eprintln!("horizon-comp: screen {name} offers no modes");
            return;
        };
        let wl_mode = Mode::from(mode);
        let (width_mm, height_mm) = connector.size().unwrap_or((0, 0));
        let output = Output::new(
            name.clone(),
            PhysicalProperties {
                size: (width_mm as i32, height_mm as i32).into(),
                subpixel: Subpixel::Unknown,
                make: "Unknown".into(),
                model: name.clone(),
            },
        );
        let _global = output.create_global::<Horizon>(&state.display_handle);
        let x = state
            .space
            .outputs()
            .filter_map(|o| state.space.output_geometry(o))
            .map(|g| g.loc.x + g.size.w)
            .max()
            .unwrap_or(0);
        output.set_preferred(wl_mode);
        output.change_current_state(Some(wl_mode), Some(Transform::Normal), None, Some((x, 0).into()));
        state.space.map_output(&output, (x, 0));

        let screen = self
            .drm
            .create_surface(crtc, mode, &[connector.handle()])
            .map_err(|e| e.to_string())
            .and_then(|surface| {
                GbmBufferedSurface::new(
                    surface,
                    self.allocator.clone(),
                    &SCREEN_FORMATS,
                    self.render_formats.iter().copied(),
                )
                .map_err(|e| e.to_string())
            });
        match screen {
            Ok(screen) => {
                eprintln!(
                    "horizon-comp: screen {name}: {}x{} at {} Hz",
                    wl_mode.size.w,
                    wl_mode.size.h,
                    wl_mode.refresh / 1000
                );
                self.screens.insert(
                    crtc,
                    ScreenState {
                        output,
                        screen,
                        waiting: false,
                    },
                );
                state.redraw();
            }
            Err(problem) => {
                eprintln!("horizon-comp: could not use screen {name}: {problem}");
                state.space.unmap_output(&output);
            }
        }
    }

    fn disconnect(&mut self, state: &mut Horizon, crtc: crtc::Handle) {
        if let Some(gone) = self.screens.remove(&crtc) {
            state.space.unmap_output(&gone.output);
            state.redraw();
        }
    }

    fn rescan(&mut self, state: &mut Horizon) {
        let Ok(scan) = self.scanner.scan_connectors(&self.drm) else {
            return;
        };
        for event in scan {
            match event {
                DrmScanEvent::Connected {
                    connector,
                    crtc: Some(crtc),
                } => self.connect(state, connector, crtc),
                DrmScanEvent::Disconnected { crtc: Some(crtc), .. } => self.disconnect(state, crtc),
                _ => {}
            }
        }
    }

    /// Turns the screens off (nobody has used the computer for a while).
    /// The next frame turns them on again.
    fn screens_off(&mut self) {
        if !self.active || self.off {
            return;
        }
        for screen in self.screens.values() {
            if let Err(problem) = screen.screen.surface().clear() {
                eprintln!("horizon-comp: could not turn the screen off: {problem}");
            }
        }
        self.off = true;
    }

    /// A key or the mouse was used: show the screens again.
    fn screens_on(&mut self, state: &mut Horizon) {
        state.prefs.screens_off = false;
        if !self.off {
            return;
        }
        self.off = false;
        for screen in self.screens.values_mut() {
            screen.waiting = false;
            screen.screen.reset_buffers();
        }
        state.redraw();
    }

    /// Draws a new frame on every screen that is ready for one.
    fn render(&mut self, state: &mut Horizon) {
        if !self.active || self.off {
            return;
        }
        crate::thumbnails::save(state, &mut self.renderer);
        let wants_screenshot = crate::backend::wants_pixels(state);
        let mut saved = None;
        let mut drew = false;
        for screen in self.screens.values_mut() {
            if screen.waiting {
                continue;
            }
            let elements = match self.frames.prepare(state, &mut self.renderer, &screen.output) {
                Ok(elements) => elements,
                Err(problem) => {
                    eprintln!("horizon-comp: a frame could not be drawn: {problem}");
                    continue;
                }
            };
            if wants_screenshot && saved.is_none() {
                saved = Some(screenshot(&mut self.renderer, &screen.output, &elements));
            }
            let shown = if self.copy {
                copy_to_screen(&mut self.renderer, screen, &elements)
            } else {
                draw_to_screen(&mut self.renderer, screen, &elements)
            };
            match shown {
                Ok(()) => {
                    screen.waiting = true;
                    drew = true;
                }
                Err(problem) => eprintln!("horizon-comp: a frame could not be shown: {problem}"),
            }
        }
        if drew || saved.is_some() {
            state.needs_redraw = false;
            state.scene_changed = false;
        }
        if drew {
            crate::backend::recording_catch_up(state, saved.is_some());
        }
        if let Some(saved) = saved {
            crate::backend::save_screenshots(state, saved);
        }
    }

    /// The screen showed the frame: tell programs, so they draw the next.
    fn frame_shown(&mut self, state: &mut Horizon, crtc: crtc::Handle) {
        let Some(screen) = self.screens.get_mut(&crtc) else {
            return;
        };
        if let Err(problem) = screen.screen.frame_submitted() {
            eprintln!("horizon-comp: screen error: {problem}");
        }
        screen.waiting = false;
        let output = screen.output.clone();
        crate::backend::frame_done(state, &output);
        if state.needs_redraw {
            self.render(state);
        }
    }
}

/// Draws the whole frame into the screen's next free buffer and queues it.
/// The whole screen is redrawn: the frame has frosted glass in it, which
/// changes whenever anything behind the glass does.
fn draw_to_screen(
    renderer: &mut GlesRenderer,
    screen: &mut ScreenState,
    elements: &[FrameElement],
) -> Result<(), String> {
    let size = screen.output.current_mode().ok_or("no mode")?.size;
    let (mut buffer, _age) = screen.screen.next_buffer().map_err(|e| e.to_string())?;
    {
        let mut target = renderer.bind(&mut buffer).map_err(|e| e.to_string())?;
        smithay::backend::renderer::damage::OutputDamageTracker::new(size, 1.0, screen_transform())
            .render_output(renderer, &mut target, 0, elements, CLEAR)
            .map_err(|e| format!("{e:?}"))?;
    }
    screen
        .screen
        .queue_buffer(None, None, ())
        .map_err(|e| e.to_string())
}

/// Draws the frame off screen and copies its pixels into the screen's next
/// buffer. Used with software rendering: some drivers (the plain display of
/// most virtual machines) scramble frames that Mesa draws straight into a
/// screen buffer, while frames drawn off screen are always right.
fn copy_to_screen(
    renderer: &mut GlesRenderer,
    screen: &mut ScreenState,
    elements: &[FrameElement],
) -> Result<(), String> {
    use smithay::backend::allocator::dmabuf::{DmabufMappingMode, DmabufSyncFlags};
    let (pixels, (width, height)) = screenshot(renderer, &screen.output, elements)?;
    let (buffer, _age) = screen.screen.next_buffer().map_err(|e| e.to_string())?;
    let stride = buffer.strides().next().ok_or("screen buffer has no planes")? as usize;
    let (width, height) = (width as usize, height as usize);
    let mapping = buffer
        .map_plane(0, DmabufMappingMode::WRITE)
        .map_err(|e| e.to_string())?;
    if mapping.length() < stride * (height - 1) + width * 4 {
        return Err("screen buffer is smaller than the screen".into());
    }
    let _ = buffer.sync_plane(0, DmabufSyncFlags::START | DmabufSyncFlags::WRITE);
    // SAFETY: the mapping is at least `length()` bytes, checked above, and
    // stays mapped until `mapping` is dropped at the end of this function.
    let target = unsafe { std::slice::from_raw_parts_mut(mapping.ptr() as *mut u8, mapping.length()) };
    for (y, row) in pixels.chunks_exact(width * 4).take(height).enumerate() {
        let line = &mut target[y * stride..y * stride + width * 4];
        // Off-screen pixels are R, G, B, A in memory; the screen wants B, G, R, X.
        for (out, pixel) in line.as_chunks_mut::<4>().0.iter_mut().zip(row.as_chunks::<4>().0) {
            *out = [pixel[2], pixel[1], pixel[0], 0xff];
        }
    }
    let _ = buffer.sync_plane(0, DmabufSyncFlags::END | DmabufSyncFlags::WRITE);
    drop(mapping);
    screen
        .screen
        .queue_buffer(None, None, ())
        .map_err(|e| e.to_string())
}

/// How frames are oriented in screen buffers. `HORIZON_SCREEN_FLIP=1` flips
/// them, for drivers that store rows the other way round.
fn screen_transform() -> Transform {
    match std::env::var("HORIZON_SCREEN_FLIP").as_deref() {
        Ok("1") => Transform::Flipped180,
        _ => Transform::Normal,
    }
}

/// Draws `elements` into a texture the size of `output` and reads it back.
fn screenshot(
    renderer: &mut GlesRenderer,
    output: &Output,
    elements: &[FrameElement],
) -> Result<(Vec<u8>, (i32, i32)), String> {
    let size = output.current_mode().ok_or("no mode")?.size;
    let mut texture: GlesTexture =
        Offscreen::<GlesTexture>::create_buffer(renderer, Fourcc::Abgr8888, (size.w, size.h).into())
            .map_err(|e| e.to_string())?;
    let mut target = renderer.bind(&mut texture).map_err(|e| e.to_string())?;
    smithay::backend::renderer::damage::OutputDamageTracker::new(size, 1.0, Transform::Flipped180)
        .render_output(renderer, &mut target, 0, elements, CLEAR)
        .map_err(|e| format!("{e:?}"))?;
    let pixels = crate::backend::read_pixels(renderer, &target, (size.w, size.h))?;
    Ok((pixels, (size.w, size.h)))
}

fn open_gpu(session: &mut LibSeatSession, path: &Path) -> Result<DrmDeviceFd, String> {
    let fd = session
        .open(
            path,
            OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK,
        )
        .map_err(|e| format!("could not open {}: {e}", path.display()))?;
    Ok(DrmDeviceFd::new(DeviceFd::from(fd)))
}

pub fn run(after_start: impl FnOnce(&Horizon, bool)) -> Result<(), String> {
    let mut event_loop: EventLoop<Horizon> = EventLoop::try_new().map_err(|e| e.to_string())?;
    let display: Display<Horizon> = Display::new().map_err(|e| e.to_string())?;
    let mut state = Horizon::new(&mut event_loop, display, |state| state);
    crate::control::listen(&event_loop)?;
    state.loop_handle = Some(event_loop.handle());
    crate::xwayland::start(&event_loop, &mut state);

    let (mut session, session_events) = LibSeatSession::new()
        .map_err(|e| format!("could not get the screen and input devices (is this a local login?): {e}"))?;
    let seat = session.seat();

    // The graphics card: the one the firmware used at start, or the first.
    let gpu_path = primary_gpu(&seat)
        .ok()
        .flatten()
        .or_else(|| all_gpus(&seat).ok().and_then(|gpus| gpus.into_iter().next()))
        .ok_or("no graphics card found")?;
    let fd = open_gpu(&mut session, &gpu_path)?;
    let node = DrmNode::from_path(&gpu_path).map_err(|e| e.to_string())?;
    let (drm, drm_events) = DrmDevice::new(fd.clone(), true).map_err(|e| e.to_string())?;
    let gbm = GbmDevice::new(fd).map_err(|e| e.to_string())?;
    let egl = unsafe { EGLDisplay::new(gbm.clone()) }.map_err(|e| format!("graphics driver: {e}"))?;
    let egl_device = EGLDevice::device_for_display(&egl).ok();
    let software = egl_device.as_ref().is_some_and(|d| d.is_software());
    let render_node = egl_device.and_then(|d| d.try_get_render_node().ok().flatten());
    let context = EGLContext::new(&egl).map_err(|e| e.to_string())?;
    let mut renderer = unsafe { GlesRenderer::new(context) }.map_err(|e| e.to_string())?;
    state
        .shm_state
        .update_formats(smithay::backend::renderer::ImportMemWl::shm_formats(&renderer));
    eprintln!(
        "horizon-comp: drawing on {} with {}",
        gpu_path.display(),
        if software {
            "software rendering"
        } else {
            "the graphics card"
        }
    );

    let mut frames = Frames::new(&mut renderer);
    frames.draw_cursor = true;
    if software && std::env::var("HORIZON_BLUR").as_deref() != Ok("1") {
        eprintln!("horizon-comp: frosted glass is off: no graphics card driver (HORIZON_BLUR=1 turns it on)");
        frames.turn_off_blur();
    }
    let blur = frames.blur_enabled();
    // Without a real GPU, screen buffers must use the plain linear memory
    // layout: simple display adapters (and most virtual machines) cannot
    // show tiled ones, and show garbage instead.
    let render_formats = renderer
        .egl_context()
        .dmabuf_render_formats()
        .iter()
        .filter(|format| !software && render_node.is_some() || format.modifier == Modifier::Linear)
        .copied()
        .collect::<Vec<_>>();
    let allocator = GbmAllocator::new(gbm.clone(), GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT);
    let _ = (node, render_node);
    let hardware = Rc::new(RefCell::new(Hardware {
        renderer,
        frames,
        drm,
        allocator,
        render_formats,
        copy: match std::env::var("HORIZON_SCREEN_COPY").as_deref() {
            Ok("1") => true,
            Ok("0") => false,
            _ => software,
        },
        scanner: DrmScanner::new(),
        screens: HashMap::new(),
        active: true,
        off: false,
    }));
    hardware.borrow_mut().rescan(&mut state);
    if hardware.borrow().screens.is_empty() {
        return Err("no screen is connected".into());
    }

    // Ctrl+Alt+F1..F12.
    let mut console_session = session.clone();
    state.switch_console = Some(Box::new(move |number| {
        if let Err(problem) = console_session.change_vt(number) {
            eprintln!("horizon-comp: could not switch console: {problem}");
        }
    }));

    // Keyboard, mouse, touchpad.
    let mut libinput =
        Libinput::new_with_udev::<LibinputSessionInterface<LibSeatSession>>(session.clone().into());
    libinput
        .udev_assign_seat(&seat)
        .map_err(|()| "could not find the keyboard and mouse".to_string())?;
    let handle = event_loop.handle();
    let hw = hardware.clone();
    handle
        .insert_source(
            LibinputInputBackend::new(libinput.clone()),
            move |event, _, state| {
                match &event {
                    InputEvent::DeviceAdded { device } => state.device_added(device.clone()),
                    InputEvent::DeviceRemoved { device } => state.device_removed(device),
                    _ => {
                        if state.user_active() {
                            hw.borrow_mut().screens_on(state);
                        }
                    }
                }
                state.process_input(event);
            },
        )
        .map_err(|e| e.to_string())?;

    // Settings changes, and turning the screens off when nobody uses them.
    let hw = hardware.clone();
    handle
        .insert_source(
            Timer::from_duration(crate::prefs::CHECK_EVERY),
            move |_, _, state| {
                match state.idle_check() {
                    crate::prefs::Idle::TurnScreensOff => hw.borrow_mut().screens_off(),
                    crate::prefs::Idle::TurnScreensOn => hw.borrow_mut().screens_on(state),
                    crate::prefs::Idle::Nothing => {}
                }
                TimeoutAction::ToDuration(crate::prefs::CHECK_EVERY)
            },
        )
        .map_err(|e| e.to_string())?;

    // The screen showed a frame.
    let hw = hardware.clone();
    handle
        .insert_source(drm_events, move |event, _, state| match event {
            DrmEvent::VBlank(crtc) => hw.borrow_mut().frame_shown(state, crtc),
            DrmEvent::Error(problem) => eprintln!("horizon-comp: screen error: {problem}"),
        })
        .map_err(|e| e.to_string())?;

    // Screens plugged in or out.
    let hw = hardware.clone();
    let udev = UdevBackend::new(&seat).map_err(|e| e.to_string())?;
    handle
        .insert_source(udev, move |event, _, state| {
            if let UdevEvent::Changed { device_id } = event {
                if device_id == node.dev_id() {
                    hw.borrow_mut().rescan(state);
                }
            }
        })
        .map_err(|e| e.to_string())?;

    // Switching to and from a text console.
    let hw = hardware.clone();
    handle
        .insert_source(session_events, move |event, _, state| {
            let mut hw = hw.borrow_mut();
            match event {
                SessionEvent::PauseSession => {
                    libinput.suspend();
                    hw.drm.pause();
                    hw.active = false;
                }
                SessionEvent::ActivateSession => {
                    if let Err(problem) = libinput.resume() {
                        eprintln!("horizon-comp: input did not come back: {problem:?}");
                    }
                    if let Err(problem) = hw.drm.activate(false) {
                        eprintln!("horizon-comp: screens did not come back: {problem}");
                    }
                    hw.active = true;
                    hw.off = false;
                    state.prefs.screens_off = false;
                    for screen in hw.screens.values_mut() {
                        screen.waiting = false;
                        screen.screen.reset_buffers();
                    }
                    for output in state.space.outputs().cloned().collect::<Vec<_>>() {
                        layer_map_for_output(&output).arrange();
                    }
                    state.redraw();
                }
            }
        })
        .map_err(|e| e.to_string())?;

    // Draw when something changed and a screen is free.
    let hw = hardware.clone();
    handle
        .insert_source(Timer::from_duration(IDLE_CHECK), move |_, _, state| {
            if state.needs_redraw || !state.screenshots.is_empty() {
                hw.borrow_mut().render(state);
            }
            TimeoutAction::ToDuration(IDLE_CHECK)
        })
        .map_err(|e| e.to_string())?;

    // Put the pointer in the middle of the first screen.
    if let Some(geometry) = state.output().and_then(|o| state.space.output_geometry(&o)) {
        let centre = geometry.loc.to_f64() + geometry.size.to_f64().downscale(2.0).to_point();
        if let Some(pointer) = state.seat.get_pointer() {
            pointer.motion(
                &mut state,
                None,
                &smithay::input::pointer::MotionEvent {
                    location: centre,
                    serial: smithay::utils::SERIAL_COUNTER.next_serial(),
                    time: 0,
                },
            );
        }
    }

    drop(session);
    after_start(&state, blur);
    event_loop
        .run(None, &mut state, |_| {})
        .map_err(|e| e.to_string())?;
    drop(hardware);
    Ok(())
}
