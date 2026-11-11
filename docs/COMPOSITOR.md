# horizon-comp: our own compositor

The compositor is the program that puts every window and panel on the screen
and passes keyboard and mouse input to the right one. HorizonOS uses labwc
for this today. `horizon-comp`, written in Rust on the
[Smithay](https://github.com/Smithay/smithay) library, will replace it. Its
first reason to exist is **frosted glass**: only the compositor can see what
is behind a panel, so only it can blur it.

![Frosted Start menu over a window, drawn by horizon-comp](images/frosted-light.png)

## Status: stage 2 of 3

| Stage | What it brings | State |
| --- | --- | --- |
| 1. Frosted glass | App windows, the shell's taskbar, Start menu and panels, keyboard and mouse, frosted blur behind the shell's glass, `Win`, `Alt+Tab`, `Alt+F4` | **Done**, tested off screen and in a window |
| 2. Real hardware | Runs directly on a PC's screen, keyboard and mouse (DRM/KMS, libinput, seat management), mouse cursor, several screens, the window list for the taskbar (`wlr-foreign-toplevel-management`), `Win+Arrow` snapping, `Print Screen`, switching to text consoles | **Done**, tested in a virtual machine. Still to come: screenshots for other programs (`wlr-screencopy`) and Xwayland for older apps |
| 3. Replace labwc | Glass window title bars, animations, only redrawing what changed | Next |

The install image starts `horizon-comp`. If it cannot start, or the user
ticks *Use the classic desktop* in Welcome, the session uses labwc instead.

On computers without a working graphics driver (most virtual machines),
Mesa draws in software. There, each frame is drawn off screen and its pixels
are copied into the screen buffer, because some drivers scramble frames that
are drawn straight into it. `HORIZON_SCREEN_COPY=0` or `1` overrides the
choice.

## Try it

On any Linux desktop (Wayland or X11):

```sh
cargo run --release -p horizon-comp -- --window -- horizon-shell --session
```

A window opens with the HorizonOS desktop inside it. Programs started from
its Start menu open inside it too. `Ctrl+Alt+Backspace` closes it.

Off screen, for tests (no display needed, a software or GPU EGL device is):

```sh
horizon-comp --headless 1280x800 -- horizon-shell --session &
horizon-comp --screenshot desktop.png
```

`HORIZON_BLUR=0` turns frosted glass off.

## How frosted glass works

1. Each frame, the windows, the wallpaper and anything else *below* the
   shell's panels are drawn into a texture, the *scene*
   ([`render.rs`](../crates/horizon-comp/src/render.rs)).
2. The scene is blurred with the dual Kawase method: three passes that halve
   it while averaging neighbouring pixels, then two that double it back
   ([`blur.rs`](../crates/horizon-comp/src/blur.rs)). Most of the work
   happens on small textures, so it stays cheap on old graphics chips. The
   shaders are plain OpenGL ES 2.0 (GLSL ES 1.00).
3. The scene is copied to a second texture, and the blurred scene is pasted
   over it wherever one of the shell's surfaces has pixels: a surface's own
   alpha channel is the mask, so the full-screen layer that holds the Start
   menu only blurs behind the menu itself.
4. The shell's panels are drawn on top. Their tint is see-through, so the
   blur shows through it.

Only layer surfaces from our shell (namespace `horizon-shell`) get blur;
other programs' panels are drawn as they are.

The shell learns that blur is available from `HORIZON_FROSTED=1`, which
horizon-comp sets for the programs it starts. It then uses the *frosted*
glass values: panels 78% and taskbar 66% opaque, instead of 94% and about
80% without blur. A test keeps normal text at a contrast of at least 4.5:1,
and grey hint text at 3:1, over pure white or pure black even then.

| Light | Dark |
| --- | --- |
| ![Frosted, light](images/frosted-light.png) | ![Frosted, dark](images/frosted-dark.png) |

## Known limits of stage 1

- Every frame redraws the whole screen. Frames are only drawn when something
  changed, so an idle desktop costs nothing, but a busy one costs more than
  it will once damage tracking covers the blur.
- No mouse cursor is drawn; the pointer works, it is just invisible in
  screenshots. In windowed mode the host desktop draws one.
- Popup menus inside apps open but do not close on an outside click yet.
- No Xwayland: only Wayland apps run.
- The taskbar's list of open windows needs a protocol that comes in stage 2,
  so open windows do not appear in it yet.
- Tested with Mesa's software renderer (llvmpipe), off screen and in a window
  on a virtual X display. Not yet tested on a real graphics chip.

## Lessons kept for later

- Smithay creates off-screen textures without a sampling mode. In OpenGL ES
  such a texture is *incomplete* and reads as black in a shader, so the blur
  sets `LINEAR` filtering before sampling.
- Smithay draws with instancing and can leave a vertex attribute advancing
  per instance. Plain quads must reset `glVertexAttribDivisor` to 0.
- Programs often wait for the compositor's reply before doing anything, so
  replies must be flushed right after requests are handled, not only when a
  frame is drawn.
- The shell's layer-shell library requires the viewporter protocol.
