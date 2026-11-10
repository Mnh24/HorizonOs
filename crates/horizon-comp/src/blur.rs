//! Frosted glass: blurs what is behind the shell's panels.
//!
//! Each frame the compositor draws the windows and wallpaper into a texture
//! (the "scene"). This module then:
//!
//! 1. blurs the scene with the dual Kawase method: three passes that halve
//!    the size while averaging neighbours, then three that double it back.
//!    It is the usual choice for desktop blur because it is cheap: most work
//!    happens on small textures, which matters on old graphics chips.
//! 2. copies the scene into the "composite" texture, and pastes the blurred
//!    scene over it wherever a glass surface (a shell panel) is not fully
//!    transparent. The panel itself is drawn on top afterwards, so its
//!    see-through tint lies over blur instead of over sharp windows.
//!
//! Everything here is plain OpenGL ES 2.0 so it runs on old hardware, and
//! it restores the GL state it changes, as Smithay requires.

use std::ffi::CString;

use smithay::backend::renderer::gles::ffi::{self, types::GLuint, Gles2};

/// How many times the scene is halved. Three gives a soft, frosted blur
/// at 1/8 resolution in the smallest pass.
const PASSES: usize = 3;
/// How far apart the averaged samples are. Larger is blurrier.
const OFFSET: f32 = 2.5;

/// A glass surface: where it is on screen and the texture of its pixels,
/// whose alpha decides where the blur shows.
pub struct Glass {
    /// In screen pixels, from the top-left corner.
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub texture: GLuint,
}

struct Level {
    texture: GLuint,
    framebuffer: GLuint,
    width: i32,
    height: i32,
}

struct Program {
    id: GLuint,
    position: u32,
    uniforms: Vec<(&'static str, i32)>,
}

impl Program {
    fn uniform(&self, name: &str) -> i32 {
        self.uniforms
            .iter()
            .find(|(n, _)| *n == name)
            .map_or(-1, |(_, location)| *location)
    }
}

pub struct Blur {
    down: Program,
    up: Program,
    copy: Program,
    glass: Program,
    levels: Vec<Level>,
    size: (i32, i32),
    /// Framebuffer used to draw into the composite texture.
    framebuffer: GLuint,
    /// A GL error is reported once, not every frame.
    reported_error: bool,
}

const VERTEX: &str = "#version 100
attribute vec2 position;
varying vec2 uv;
void main() {
    uv = position;
    gl_Position = vec4(position * 2.0 - 1.0, 0.0, 1.0);
}";

const DOWN: &str = "#version 100
precision mediump float;
uniform sampler2D tex;
uniform vec2 halfpixel;
uniform float offset;
varying vec2 uv;
void main() {
    vec4 sum = texture2D(tex, uv) * 4.0;
    sum += texture2D(tex, uv - halfpixel * offset);
    sum += texture2D(tex, uv + halfpixel * offset);
    sum += texture2D(tex, uv + vec2(halfpixel.x, -halfpixel.y) * offset);
    sum += texture2D(tex, uv - vec2(halfpixel.x, -halfpixel.y) * offset);
    gl_FragColor = sum / 8.0;
}";

const UP: &str = "#version 100
precision mediump float;
uniform sampler2D tex;
uniform vec2 halfpixel;
uniform float offset;
varying vec2 uv;
void main() {
    vec2 h = halfpixel * offset;
    vec4 sum = texture2D(tex, uv + vec2(-h.x * 2.0, 0.0));
    sum += texture2D(tex, uv + vec2(-h.x, h.y)) * 2.0;
    sum += texture2D(tex, uv + vec2(0.0, h.y * 2.0));
    sum += texture2D(tex, uv + vec2(h.x, h.y)) * 2.0;
    sum += texture2D(tex, uv + vec2(h.x * 2.0, 0.0));
    sum += texture2D(tex, uv + vec2(h.x, -h.y)) * 2.0;
    sum += texture2D(tex, uv + vec2(0.0, -h.y * 2.0));
    sum += texture2D(tex, uv + vec2(-h.x, -h.y)) * 2.0;
    gl_FragColor = sum / 12.0;
}";

const COPY: &str = "#version 100
precision mediump float;
uniform sampler2D tex;
varying vec2 uv;
void main() {
    gl_FragColor = texture2D(tex, uv);
}";

/// Draws the blurred scene inside one glass rectangle, only where the glass
/// surface has pixels. `area` maps the quad's 0-1 corners to the screen part
/// it covers (in texture coordinates); the mask is the surface's own texture.
const GLASS: &str = "#version 100
precision mediump float;
uniform sampler2D blurred;
uniform sampler2D mask;
uniform vec4 area;
uniform float flip;
varying vec2 uv;
void main() {
    vec2 mask_uv = vec2(uv.x, mix(1.0 - uv.y, uv.y, flip));
    if (texture2D(mask, mask_uv).a < 0.01) {
        discard;
    }
    vec3 color = texture2D(blurred, area.xy + uv * area.zw).rgb;
    // A little extra saturation keeps colours alive through the blur.
    float grey = dot(color, vec3(0.299, 0.587, 0.114));
    gl_FragColor = vec4(mix(vec3(grey), color, 1.15), 1.0);
}";

unsafe fn compile(gl: &Gles2, kind: u32, source: &str) -> Result<GLuint, String> {
    let shader = gl.CreateShader(kind);
    let source = CString::new(source).expect("shader source has no NUL");
    gl.ShaderSource(shader, 1, &source.as_ptr(), std::ptr::null());
    gl.CompileShader(shader);
    let mut ok = 0;
    gl.GetShaderiv(shader, ffi::COMPILE_STATUS, &mut ok);
    if ok == 0 {
        let mut log = vec![0u8; 1024];
        let mut length = 0;
        gl.GetShaderInfoLog(shader, log.len() as i32, &mut length, log.as_mut_ptr().cast());
        gl.DeleteShader(shader);
        log.truncate(length.max(0) as usize);
        return Err(String::from_utf8_lossy(&log).into_owned());
    }
    Ok(shader)
}

unsafe fn program(gl: &Gles2, fragment: &str, uniforms: &[&'static str]) -> Result<Program, String> {
    let vertex = compile(gl, ffi::VERTEX_SHADER, VERTEX)?;
    let fragment = compile(gl, ffi::FRAGMENT_SHADER, fragment)?;
    let id = gl.CreateProgram();
    gl.AttachShader(id, vertex);
    gl.AttachShader(id, fragment);
    gl.LinkProgram(id);
    gl.DeleteShader(vertex);
    gl.DeleteShader(fragment);
    let mut ok = 0;
    gl.GetProgramiv(id, ffi::LINK_STATUS, &mut ok);
    if ok == 0 {
        return Err("a blur shader did not link".into());
    }
    let name = |n: &str| CString::new(n).expect("no NUL");
    let position = gl.GetAttribLocation(id, name("position").as_ptr());
    let uniforms = uniforms
        .iter()
        .map(|u| (*u, gl.GetUniformLocation(id, name(u).as_ptr())))
        .collect();
    Ok(Program {
        id,
        position: position.max(0) as u32,
        uniforms,
    })
}

/// The GL state this module changes, saved so it can be put back.
struct Saved {
    framebuffer: i32,
    viewport: [i32; 4],
    program: i32,
    active_texture: i32,
    textures: [i32; 2],
    array_buffer: i32,
    blend: bool,
    scissor: bool,
}

impl Saved {
    unsafe fn take(gl: &Gles2) -> Self {
        let get = |name| {
            let mut value = 0;
            gl.GetIntegerv(name, &mut value);
            value
        };
        let mut viewport = [0; 4];
        gl.GetIntegerv(ffi::VIEWPORT, viewport.as_mut_ptr());
        let active_texture = get(ffi::ACTIVE_TEXTURE);
        let mut textures = [0; 2];
        for (unit, slot) in textures.iter_mut().enumerate() {
            gl.ActiveTexture(ffi::TEXTURE0 + unit as u32);
            *slot = get(ffi::TEXTURE_BINDING_2D);
        }
        gl.ActiveTexture(active_texture as u32);
        Self {
            framebuffer: get(ffi::FRAMEBUFFER_BINDING),
            viewport,
            program: get(ffi::CURRENT_PROGRAM),
            active_texture,
            textures,
            array_buffer: get(ffi::ARRAY_BUFFER_BINDING),
            blend: gl.IsEnabled(ffi::BLEND) == ffi::TRUE,
            scissor: gl.IsEnabled(ffi::SCISSOR_TEST) == ffi::TRUE,
        }
    }

    unsafe fn restore(&self, gl: &Gles2) {
        gl.BindFramebuffer(ffi::FRAMEBUFFER, self.framebuffer as u32);
        let [x, y, w, h] = self.viewport;
        gl.Viewport(x, y, w, h);
        gl.UseProgram(self.program as u32);
        for (unit, texture) in self.textures.iter().enumerate() {
            gl.ActiveTexture(ffi::TEXTURE0 + unit as u32);
            gl.BindTexture(ffi::TEXTURE_2D, *texture as u32);
        }
        gl.ActiveTexture(self.active_texture as u32);
        gl.BindBuffer(ffi::ARRAY_BUFFER, self.array_buffer as u32);
        let toggle = |cap, on: bool| if on { gl.Enable(cap) } else { gl.Disable(cap) };
        toggle(ffi::BLEND, self.blend);
        toggle(ffi::SCISSOR_TEST, self.scissor);
    }
}

/// A quad covering the whole target, as two triangles in 0-1 coordinates.
const QUAD: [f32; 12] = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0, 1.0];

impl Blur {
    /// Compiles the shaders. Fails on drivers without the GLSL ES 1.0 basics,
    /// in which case the compositor draws glass without blur.
    pub fn new(gl: &Gles2) -> Result<Self, String> {
        unsafe {
            Ok(Self {
                down: program(gl, DOWN, &["tex", "halfpixel", "offset"])?,
                up: program(gl, UP, &["tex", "halfpixel", "offset"])?,
                copy: program(gl, COPY, &["tex"])?,
                glass: program(gl, GLASS, &["blurred", "mask", "area", "flip"])?,
                levels: Vec::new(),
                size: (0, 0),
                framebuffer: {
                    let mut fbo = 0;
                    gl.GenFramebuffers(1, &mut fbo);
                    fbo
                },
                reported_error: false,
            })
        }
    }

    unsafe fn resize(&mut self, gl: &Gles2, width: i32, height: i32) {
        if self.size == (width, height) {
            return;
        }
        for level in self.levels.drain(..) {
            gl.DeleteFramebuffers(1, &level.framebuffer);
            gl.DeleteTextures(1, &level.texture);
        }
        let (mut w, mut h) = (width, height);
        for _ in 0..PASSES {
            w = (w / 2).max(1);
            h = (h / 2).max(1);
            let mut texture = 0;
            gl.GenTextures(1, &mut texture);
            gl.BindTexture(ffi::TEXTURE_2D, texture);
            gl.TexImage2D(
                ffi::TEXTURE_2D,
                0,
                ffi::RGBA as i32,
                w,
                h,
                0,
                ffi::RGBA,
                ffi::UNSIGNED_BYTE,
                std::ptr::null(),
            );
            for (param, value) in [
                (ffi::TEXTURE_MIN_FILTER, ffi::LINEAR),
                (ffi::TEXTURE_MAG_FILTER, ffi::LINEAR),
                (ffi::TEXTURE_WRAP_S, ffi::CLAMP_TO_EDGE),
                (ffi::TEXTURE_WRAP_T, ffi::CLAMP_TO_EDGE),
            ] {
                gl.TexParameteri(ffi::TEXTURE_2D, param, value as i32);
            }
            let mut framebuffer = 0;
            gl.GenFramebuffers(1, &mut framebuffer);
            gl.BindFramebuffer(ffi::FRAMEBUFFER, framebuffer);
            gl.FramebufferTexture2D(
                ffi::FRAMEBUFFER,
                ffi::COLOR_ATTACHMENT0,
                ffi::TEXTURE_2D,
                texture,
                0,
            );
            self.levels.push(Level {
                texture,
                framebuffer,
                width: w,
                height: h,
            });
        }
        self.size = (width, height);
    }

    unsafe fn draw(gl: &Gles2, program: &Program, vertices: &[f32]) {
        gl.UseProgram(program.id);
        gl.BindBuffer(ffi::ARRAY_BUFFER, 0);
        gl.EnableVertexAttribArray(program.position);
        // Smithay draws with instancing and may leave this slot advancing
        // once per instance; a plain quad needs it advancing per vertex.
        if gl.VertexAttribDivisor.is_loaded() {
            gl.VertexAttribDivisor(program.position, 0);
        }
        gl.VertexAttribPointer(
            program.position,
            2,
            ffi::FLOAT,
            ffi::FALSE,
            0,
            vertices.as_ptr().cast(),
        );
        gl.DrawArrays(ffi::TRIANGLES, 0, (vertices.len() / 2) as i32);
        gl.DisableVertexAttribArray(program.position);
    }

    unsafe fn pass(gl: &Gles2, program: &Program, source: GLuint, source_size: (i32, i32), target: &Level) {
        gl.BindFramebuffer(ffi::FRAMEBUFFER, target.framebuffer);
        gl.Viewport(0, 0, target.width, target.height);
        gl.UseProgram(program.id);
        gl.ActiveTexture(ffi::TEXTURE0);
        gl.BindTexture(ffi::TEXTURE_2D, source);
        gl.Uniform1i(program.uniform("tex"), 0);
        gl.Uniform2f(
            program.uniform("halfpixel"),
            0.5 / source_size.0 as f32,
            0.5 / source_size.1 as f32,
        );
        gl.Uniform1f(program.uniform("offset"), OFFSET);
        Self::draw(gl, program, &QUAD);
    }

    /// Writes `scene` into `composite`, with the blurred scene behind every
    /// glass surface. `top_down` says whether row 0 of the scene texture is
    /// the top of the screen.
    pub fn run(
        &mut self,
        gl: &Gles2,
        scene: GLuint,
        composite: GLuint,
        (width, height): (i32, i32),
        glass: &[Glass],
        top_down: bool,
    ) {
        unsafe {
            let saved = Saved::take(gl);
            gl.Disable(ffi::BLEND);
            gl.Disable(ffi::SCISSOR_TEST);

            // Smithay creates its textures without a sampling mode; the GL
            // default (mipmapped) makes them read as black without mipmaps.
            for texture in [scene, composite] {
                gl.BindTexture(ffi::TEXTURE_2D, texture);
                for (param, value) in [
                    (ffi::TEXTURE_MIN_FILTER, ffi::LINEAR),
                    (ffi::TEXTURE_MAG_FILTER, ffi::LINEAR),
                    (ffi::TEXTURE_WRAP_S, ffi::CLAMP_TO_EDGE),
                    (ffi::TEXTURE_WRAP_T, ffi::CLAMP_TO_EDGE),
                ] {
                    gl.TexParameteri(ffi::TEXTURE_2D, param, value as i32);
                }
            }

            if !glass.is_empty() {
                self.resize(gl, width, height);
                // Down: scene -> 1/2 -> 1/4 -> 1/8.
                let mut source = (scene, (width, height));
                for level in &self.levels {
                    Self::pass(gl, &self.down, source.0, source.1, level);
                    source = (level.texture, (level.width, level.height));
                }
                // Up: 1/8 -> 1/4 -> 1/2. The result is in the first level.
                for i in (0..self.levels.len().saturating_sub(1)).rev() {
                    let (from, to) = (&self.levels[i + 1], &self.levels[i]);
                    Self::pass(gl, &self.up, from.texture, (from.width, from.height), to);
                }
            }

            // The composite starts as a copy of the scene.
            gl.BindFramebuffer(ffi::FRAMEBUFFER, self.framebuffer);
            gl.FramebufferTexture2D(
                ffi::FRAMEBUFFER,
                ffi::COLOR_ATTACHMENT0,
                ffi::TEXTURE_2D,
                composite,
                0,
            );
            gl.Viewport(0, 0, width, height);
            gl.ActiveTexture(ffi::TEXTURE0);
            gl.BindTexture(ffi::TEXTURE_2D, scene);
            gl.UseProgram(self.copy.id);
            gl.Uniform1i(self.copy.uniform("tex"), 0);
            Self::draw(gl, &self.copy, &QUAD);

            if let Some(blurred) = self.levels.first().filter(|_| !glass.is_empty()) {
                gl.UseProgram(self.glass.id);
                gl.ActiveTexture(ffi::TEXTURE0);
                gl.BindTexture(ffi::TEXTURE_2D, blurred.texture);
                gl.Uniform1i(self.glass.uniform("blurred"), 0);
                gl.Uniform1i(self.glass.uniform("mask"), 1);
                gl.Uniform1f(self.glass.uniform("flip"), if top_down { 1.0 } else { 0.0 });
                for pane in glass {
                    let (w, h) = (width as f32, height as f32);
                    let x0 = pane.x as f32 / w;
                    let x1 = (pane.x + pane.width) as f32 / w;
                    // Texture rows run up the screen unless `top_down`.
                    let (y0, y1) = if top_down {
                        (pane.y as f32 / h, (pane.y + pane.height) as f32 / h)
                    } else {
                        (1.0 - (pane.y + pane.height) as f32 / h, 1.0 - pane.y as f32 / h)
                    };
                    gl.Uniform4f(self.glass.uniform("area"), x0, y0, x1 - x0, y1 - y0);
                    gl.ActiveTexture(ffi::TEXTURE1);
                    gl.BindTexture(ffi::TEXTURE_2D, pane.texture);
                    // Draw with a viewport covering just the pane, so the
                    // shader's `uv` runs 0-1 across it.
                    let vx = pane.x;
                    let vy = if top_down {
                        pane.y
                    } else {
                        height - pane.y - pane.height
                    };
                    gl.Viewport(vx, vy, pane.width, pane.height);
                    Self::draw(gl, &self.glass, &QUAD);
                }
            }
            let error = gl.GetError();
            if error != ffi::NO_ERROR && !self.reported_error {
                self.reported_error = true;
                eprintln!("horizon-comp: frosted glass drawing failed (GL error {error:#x})");
            }
            saved.restore(gl);
        }
    }
}
