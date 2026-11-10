# Horizon design system

## Principles

1. **Familiar.** It works the way Windows users expect: taskbar at the
   bottom, Start at the bottom left, clock and status at the bottom right,
   window buttons at the top right, the same keyboard shortcuts. Someone who
   has only ever used Windows should need no instructions.
2. **Fast, also on hard drives.** The UI appears at once and never waits for
   the disk. Effects that cost speed on old hardware are left out.
3. **Calm.** System UI is small and quiet. The desktop is mostly your
   wallpaper and your windows.
4. **Search first.** Press the Start key and type: apps now, files and
   settings later.
5. **Honest.** A control shows the real state of the system or it is not shown.

HorizonOS follows the Windows *layout and behaviour*. It keeps its own look
(colours, icons, wallpaper, names) and does not copy Windows artwork or
branding.

## Layout

```
┌──────────────────────────────────────────────────────────────┐
│                                                              │
│                        (your windows)                        │
│                                                              │
│ ┌────────────────────┐                                       │
│ │ ⌕ Search apps      │                                       │
│ │ Pinned             │                                       │
│ │  ▣  ▣  ▣  ▣  ▣     │   Start menu: opens above             │
│ │ All apps           │   the Start button                    │
│ │  ▣ Calculator      │                                       │
│ │  ▣ Files           │                                       │
│ │ (user)        ⏻    │                                       │
│ └────────────────────┘                                       │
├──────────────────────────────────────────────────────────────┤
│ ◒  [⌕ Search    ]  ▣ ▣ ▣ ▣                  ᯤ 🔈 🔋   10:41  │  taskbar, 48px
│                                                   10 Nov 2026│
└──────────────────────────────────────────────────────────────┘
```

| Surface | Role | Windows equivalent |
| --- | --- | --- |
| Taskbar | Start button, search box, pinned and running apps on the left; status icons and clock on the right. Always visible at the bottom. | Taskbar |
| Start menu | Search field, pinned apps, list of all apps, user and power buttons. Opens with the Start button or the `Win` key. | Start menu |
| Quick settings | Wi-Fi, Bluetooth, Do not disturb, theme, volume, brightness. Opens from the status icons. | Quick settings / Action Center |
| Notifications | Appear at the bottom right, above the clock; history opens from the clock. | Notification Center |
| Windows | Title bar with minimise, maximise and close at the top right; drag to an edge to snap. | Same |

**Keyboard shortcuts** match Windows: `Win` opens Start, `Alt+Tab` switches
windows, `Win+D` shows the desktop, `Win+E` opens Files, `Win+L` locks,
`Win+Arrow` snaps, `Alt+F4` closes.

The shell implements the taskbar, Start menu (search, pinned, all apps) and
quick settings. Still to come: the user button, notifications, right-click menus and
thumbnails of windows on hover.

## Glass style

The project owner wants the whole system to have a glass look, like frosted
glass: the taskbar, Start menu, quick settings, Welcome window and window
title bars let the wallpaper and windows behind them show through, softly
blurred, with a thin bright edge and a faint sheen across the top.

How it will be built, in two steps:

| Step | What it looks like | Needs | When |
| --- | --- | --- | --- |
| 1. Clear glass | Tinted see-through panels with a 1 px bright edge, a soft diagonal sheen and rounded corners. What is behind shows through but is not blurred. | Only the shell; works with today's window manager and software rendering | **Done** |
| 2. Frosted glass | The same, with what is behind blurred, as in the reference picture. | Blur must be drawn by the compositor, the only program that sees what is behind a panel. labwc cannot blur, so this comes with our own compositor, `horizon-comp`. | **Working in `horizon-comp`** (see [COMPOSITOR.md](COMPOSITOR.md)); in the installed system once it replaces labwc |

How step 1 is tuned (values in `crates/horizon-core/src/theme.rs`):

| | Light | Dark | Why |
| --- | --- | --- | --- |
| Taskbar | 78% opaque | 80% opaque | Only the wallpaper is ever behind it, so it can be the most see-through |
| Menus, panels, Welcome | 94% opaque | 94% opaque | Windows can be behind them; without blur, more see-through would show their text as clutter |
| Tiles and cards on glass | 80% opaque | 80% opaque | Read as part of the glass but stay visible |
| Edge | white, 75% | white, 16% | |

A unit test checks that normal and grey text on every glass surface keeps a
contrast of at least 4.5:1 even with pure white or pure black behind it.
The **Glass** switch is at the bottom of quick settings; when it is off,
every surface is solid. Frosted glass (step 2) will let menus be much more
see-through, because the blur hides the detail behind them.

Rules that keep it fast on 2 GB machines with old graphics:

- **Glass** is a switch in quick settings (and later in Settings). Clear glass
  costs nothing extra, so it is on by default. Frosted glass will be on by
  default only when the graphics chip can blur quickly.
- Blur is drawn once per frame by the compositor, never by each app, and only
  while something behind the panel changes.
- Text on glass must keep the same contrast as on solid panels: the tint is
  strong enough that text never depends on what is behind it. Each theme's
  glass tint is checked against the text colours.
- Light and dark themes both get a glass version; the accent colour shows
  through the tint of active buttons.

## Colour

Two schemes with the same roles. The source of truth is
`crates/horizon-core/src/theme.rs`.

| Role | Light | Dark | Used for |
| --- | --- | --- | --- |
| background | `#F4F5F8` | `#0F1116` | Behind everything |
| surface | `#FFFFFF` | `#1A1D25` | Panels, taskbar |
| surface alt | `#ECEEF3` | `#262A36` | Tiles and controls on a surface |
| border | `#DCDFE7` | `#303544` | Hairlines and panel outlines |
| text | `#14171F` | `#ECEEF3` | Primary text and icons |
| text muted | `#5B6272` | `#9AA2B4` | Secondary text |
| accent | `#2F62EA` | `#7AA2FF` | Active toggles, selection, links |
| on accent | `#FFFFFF` | `#0B1226` | Text on accent |
| danger | `#D13B3B` | `#FF7B7B` | Destructive actions |

The default wallpaper is a three-stop vertical gradient: sky, haze, and a warm
glow at the bottom, the horizon the system is named after.

**Theme mode** is Auto, Light or Dark. Auto is light from 07:00 to 19:00 by
default (configurable); following local sunrise and sunset is on the roadmap.

## Shape, space and type

| Token | Values |
| --- | --- |
| Spacing | 4, 8, 12, 16, 24 px. No other gaps. |
| Corner radius | 10 controls, 18 panels, full pill for the search box |
| Type | Inter. 12 caption, 14 body, 18 title, 28 display. Regular and Medium weights only. |
| Icons | Line icons on a 24px grid with a 2px stroke, tinted with the text colour |

## Depth

Floating panels are separated by a 1px border. Blurred drop shadows are deliberately not used for
now: iced's software renderer repaints them incorrectly on partial redraws,
and they are costly on low-end hardware. They can return once the compositor
draws shadows itself.

## Not designed yet

Window title bars and controls, notifications, the lock and login screens,
the Files app, right-click menus, and the Settings app. Each gets a section here before it
is built.
