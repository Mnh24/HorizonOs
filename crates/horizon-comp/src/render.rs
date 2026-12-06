//! Drawing one frame, with frosted glass behind the shell's panels.
//!
//! The frame is drawn in three steps:
//!
//! 1. The *scene* (wallpaper, bottom panels and windows) is drawn into a
//!    texture.
//! 2. [`crate::blur`] blurs the scene and writes it into a second texture,
//!    the *composite*, with blur wherever the shell's panels have pixels.
//! 3. The composite, then the panels above windows (taskbar, Start menu),
//!    are drawn to the screen.
//!
//! Every step redraws the whole screen. Drawing only what changed is planned;
//! frames are only drawn when something changed, so an idle desktop costs
//! nothing either way.

use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::damage::OutputDamageTracker;
use smithay::backend::renderer::element::memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement};
use smithay::backend::renderer::element::solid::{SolidColorBuffer, SolidColorRenderElement};
use smithay::backend::renderer::element::surface::render_elements_from_surface_tree;
use smithay::backend::renderer::element::surface::WaylandSurfaceRenderElement;
use smithay::backend::renderer::element::texture::TextureRenderElement;
use smithay::backend::renderer::element::{AsRenderElements, Id, Kind};
use smithay::backend::renderer::gles::{GlesRenderer, GlesTarget, GlesTexture};
use smithay::backend::renderer::utils::RendererSurfaceStateUserData;
use smithay::backend::renderer::{Bind, Offscreen, Renderer, Texture};
use smithay::desktop::layer_map_for_output;
use smithay::input::pointer::{CursorImageStatus, CursorImageSurfaceData};
use smithay::output::Output;
use smithay::reexports::wayland_server::Resource;
use smithay::utils::{Physical, Scale, Size, Transform};
use smithay::wayland::compositor::with_states;
use smithay::wayland::shell::wlr_layer::Layer;

use crate::blur::{Blur, Glass};
use crate::state::{Horizon, SHELL_NAMESPACE};

smithay::backend::renderer::element::render_elements! {
    pub FrameElement<=GlesRenderer>;
    Surface=WaylandSurfaceRenderElement<GlesRenderer>,
    Texture=TextureRenderElement<GlesTexture>,
    Memory=MemoryRenderBufferRenderElement<GlesRenderer>,
    Solid=SolidColorRenderElement,
}

/// The light rectangle showing where a dragged window will snap.
const SNAP_PREVIEW: [f32; 4] = [0.28, 0.50, 0.95, 1.0];
const SNAP_PREVIEW_ALPHA: f32 = 0.28;

/// Whether row 0 of the scene texture is the top of the screen (checked by
/// the screenshot test in `docs/COMPOSITOR.md`).
const SCENE_TOP_DOWN: bool = true;

/// Shown where nothing is drawn, before the wallpaper appears.
const BACKGROUND: [f32; 4] = [0.06, 0.07, 0.09, 1.0];

/// What the renderer keeps between frames.
pub struct Frames {
    scene: Option<GlesTexture>,
    composite: Option<GlesTexture>,
    /// `None` when the driver could not compile the blur shaders; glass is
    /// then drawn without blur.
    blur: Option<Blur>,
    blur_failed: bool,
    /// Turned off with `HORIZON_BLUR=0`.
    blur_enabled: bool,
    /// The built-in arrow pointer.
    arrow: MemoryRenderBuffer,
    /// Whether to draw the pointer: on real screens, but not in a window
    /// (the host desktop draws one) or off screen.
    pub draw_cursor: bool,
    /// The last drawn scene (with its glass) and the screen it was for.
    /// When only the pointer moved, it is shown again instead of drawing
    /// every window and the blur once more.
    last_scene: Option<(String, GlesTexture)>,
    snap_preview: SolidColorBuffer,
}

impl Frames {
    /// Prepares drawing; compiles the blur shaders unless `HORIZON_BLUR=0`.
    pub fn new(renderer: &mut GlesRenderer) -> Self {
        let blur_enabled = std::env::var("HORIZON_BLUR").map_or(true, |v| v != "0");
        let mut blur_failed = false;
        let blur = if blur_enabled {
            match renderer
                .with_context(Blur::new)
                .map_err(|e| e.to_string())
                .and_then(|r| r)
            {
                Ok(blur) => Some(blur),
                Err(problem) => {
                    eprintln!("horizon-comp: frosted glass is off: {problem}");
                    blur_failed = true;
                    None
                }
            }
        } else {
            None
        };
        Self {
            scene: None,
            composite: None,
            blur,
            blur_failed,
            blur_enabled,
            arrow: crate::cursor::arrow(),
            draw_cursor: false,
            last_scene: None,
            snap_preview: SolidColorBuffer::default(),
        }
    }

    /// Turns frosted glass off: without a graphics card the processor would
    /// blur the screen for every frame, which makes everything slow.
    pub fn turn_off_blur(&mut self) {
        self.blur = None;
        self.blur_enabled = false;
    }

    /// Whether frosted glass is available, for telling the shell.
    pub fn blur_enabled(&self) -> bool {
        self.blur_enabled && !self.blur_failed
    }

    fn textures(
        &mut self,
        renderer: &mut GlesRenderer,
        size: Size<i32, Physical>,
    ) -> Result<(GlesTexture, GlesTexture), String> {
        let wanted = (size.w, size.h).into();
        let fits = |t: &Option<GlesTexture>| t.as_ref().is_some_and(|t| t.size() == wanted);
        if !fits(&self.scene) || !fits(&self.composite) {
            let make = |r: &mut GlesRenderer| {
                Offscreen::<GlesTexture>::create_buffer(r, Fourcc::Abgr8888, wanted)
                    .map_err(|e| e.to_string())
            };
            self.scene = Some(make(renderer)?);
            self.composite = Some(make(renderer)?);
        }
        Ok((
            self.scene.clone().expect("just made"),
            self.composite.clone().expect("just made"),
        ))
    }

    /// Draws everything on `output` into `target`.
    pub fn render(
        &mut self,
        state: &Horizon,
        renderer: &mut GlesRenderer,
        target: &mut GlesTarget<'_>,
        output: &Output,
    ) -> Result<(), String> {
        let elements = self.prepare(state, renderer, output)?;
        draw(renderer, target, output, &elements)
    }

    /// The pointer, as elements to draw on top of everything else.
    fn cursor(&self, state: &Horizon, renderer: &mut GlesRenderer, output: &Output) -> Vec<FrameElement> {
        if !self.draw_cursor {
            return Vec::new();
        }
        let Some(pointer) = state.seat.get_pointer() else {
            return Vec::new();
        };
        let origin = state
            .space
            .output_geometry(output)
            .map(|g| g.loc)
            .unwrap_or_default();
        let location = pointer.current_location() - origin.to_f64();
        match &state.cursor {
            CursorImageStatus::Hidden => Vec::new(),
            CursorImageStatus::Surface(surface) if surface.is_alive() => {
                let hotspot = with_states(surface, |states| {
                    states
                        .data_map
                        .get::<CursorImageSurfaceData>()
                        .map(|data| data.lock().unwrap().hotspot)
                        .unwrap_or_default()
                });
                let position = (location - hotspot.to_f64()).to_physical_precise_round(1.0);
                render_elements_from_surface_tree(renderer, surface, position, 1.0, 1.0, Kind::Cursor)
            }
            _ => MemoryRenderBufferRenderElement::from_buffer(
                renderer,
                location.to_physical(1.0),
                &self.arrow,
                None,
                None,
                None,
                Kind::Cursor,
            )
            .map(|arrow| vec![FrameElement::Memory(arrow)])
            .unwrap_or_default(),
        }
    }

    /// Draws the scene and blur off screen, and returns what is left to
    /// draw on screen, front first: pointer, panels above windows, and the
    /// scene with frosted glass in it.
    pub fn prepare(
        &mut self,
        state: &Horizon,
        renderer: &mut GlesRenderer,
        output: &Output,
    ) -> Result<Vec<FrameElement>, String> {
        let mode = output.current_mode().ok_or("the screen has no mode")?;
        let size = mode.size;
        let scale = Scale::from(1.0);
        if state.lock.locked {
            // Only the lock screen; black until the lock program draws it.
            let mut frame = self.cursor(state, renderer, output);
            if let Some(surface) = state.lock.surface_on(output) {
                frame.extend(render_elements_from_surface_tree(
                    renderer,
                    surface,
                    (0, 0),
                    1.0,
                    1.0,
                    Kind::Unspecified,
                ));
            }
            return Ok(frame);
        }

        // Panels above and below the windows, and which of them are glass.
        let layers = layer_map_for_output(output);
        let mut above: Vec<FrameElement> = Vec::new();
        let mut below: Vec<FrameElement> = Vec::new();
        let mut glass_surfaces = Vec::new();
        for layer in layers.layers().rev() {
            let Some(geometry) = layers.layer_geometry(layer) else {
                continue;
            };
            let location = geometry.loc.to_physical_precise_round(1.0);
            let elements: Vec<FrameElement> = layer.render_elements(renderer, location, scale, 1.0);
            match layer.layer() {
                Layer::Overlay | Layer::Top => {
                    above.extend(elements);
                    if layer.namespace() == SHELL_NAMESPACE {
                        glass_surfaces.push((layer.wl_surface().clone(), geometry));
                    }
                }
                Layer::Bottom | Layer::Background => below.extend(elements),
            }
        }
        drop(layers);
        if let Some(area) = state.snap_preview {
            let origin = state
                .space
                .output_geometry(output)
                .map(|g| g.loc)
                .unwrap_or_default();
            self.snap_preview.update(area.size, SNAP_PREVIEW);
            above.push(FrameElement::Solid(SolidColorRenderElement::from_buffer(
                &self.snap_preview,
                (area.loc - origin).to_physical(1),
                1.0,
                SNAP_PREVIEW_ALPHA,
                Kind::Unspecified,
            )));
        }

        let name = output.name();
        if !state.scene_changed {
            if let Some((_, texture)) = self
                .last_scene
                .as_ref()
                .filter(|(n, t)| *n == name && t.size() == (size.w, size.h).into())
            {
                let mut frame = self.cursor(state, renderer, output);
                frame.extend(above);
                frame.push(FrameElement::Texture(texture_element(renderer, texture.clone())));
                return Ok(frame);
            }
        }
        let (mut scene, composite) = self.textures(renderer, size)?;

        // The scene: windows (front first), then the panels below them.
        let mut scene_elements: Vec<FrameElement> = Vec::new();
        for window in state.space.elements().rev() {
            let Some(location) = state.space.element_location(window) else {
                continue;
            };
            let location = (location - window.geometry().loc).to_physical_precise_round(1.0);
            scene_elements.extend(window.render_elements::<FrameElement>(renderer, location, scale, 1.0));
        }
        scene_elements.extend(below);
        {
            let mut scene_target = renderer.bind(&mut scene).map_err(|e| e.to_string())?;
            OutputDamageTracker::new(size, 1.0, Transform::Normal)
                .render_output(renderer, &mut scene_target, 0, &scene_elements, BACKGROUND)
                .map_err(|e| format!("{e:?}"))?;
        }

        // Each glass surface's texture, imported while its elements were made.
        let context = renderer.context_id();
        let glass: Vec<Glass> = glass_surfaces
            .iter()
            .filter_map(|(surface, geometry)| {
                let texture = with_states(surface, |states| {
                    let data = states.data_map.get::<RendererSurfaceStateUserData>()?;
                    let data = data.lock().ok()?;
                    data.texture::<GlesTexture>(context.clone()).map(|t| t.tex_id())
                })?;
                Some(Glass {
                    x: geometry.loc.x,
                    y: geometry.loc.y,
                    width: geometry.size.w,
                    height: geometry.size.h,
                    texture,
                })
            })
            .collect();

        let panes: &[Glass] = if self.blur_enabled() { &glass } else { &[] };
        let top_down = SCENE_TOP_DOWN;
        let (scene_id, composite_id) = (scene.tex_id(), composite.tex_id());
        // Lightweight mode (glass off): the panels are solid, so blurring
        // behind them would only cost time.
        let blur = if state.prefs.config.appearance.glass {
            self.blur.as_mut()
        } else {
            None
        };
        match blur {
            Some(blur) => renderer
                .with_context(|gl| blur.run(gl, scene_id, composite_id, (size.w, size.h), panes, top_down))
                .map_err(|e| e.to_string())?,
            None => {
                // Without blur the composite is not used: draw the scene.
                self.last_scene = Some((name, scene.clone()));
                let mut frame = self.cursor(state, renderer, output);
                frame.extend(above);
                frame.push(FrameElement::Texture(texture_element(renderer, scene)));
                return Ok(frame);
            }
        }

        self.last_scene = Some((name, composite.clone()));
        let mut frame = self.cursor(state, renderer, output);
        frame.extend(above);
        frame.push(FrameElement::Texture(texture_element(renderer, composite)));
        Ok(frame)
    }
}

fn texture_element(renderer: &GlesRenderer, texture: GlesTexture) -> TextureRenderElement<GlesTexture> {
    TextureRenderElement::from_static_texture(
        // A new id each frame: the texture's contents change every frame.
        Id::new(),
        renderer.context_id(),
        (0.0, 0.0),
        texture,
        1,
        Transform::Normal,
        None,
        None,
        None,
        None,
        Kind::Unspecified,
    )
}

fn draw(
    renderer: &mut GlesRenderer,
    target: &mut GlesTarget<'_>,
    output: &Output,
    elements: &[FrameElement],
) -> Result<(), String> {
    OutputDamageTracker::from_output(output)
        .render_output(renderer, target, 0, elements, BACKGROUND)
        .map(drop)
        .map_err(|e| format!("{e:?}"))
}
