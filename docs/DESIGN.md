# Horizon design system

## Principles

1. **Calm.** The desktop is mostly your wallpaper and your windows. System UI
   is small, quiet and out of the way until asked for.
2. **Search first.** One key opens one field that finds apps (later: files,
   settings and actions). Nobody should have to remember where things are.
3. **One obvious place.** Status and quick controls are top right, apps are at
   the bottom, time is top centre. Nothing is duplicated.
4. **Honest.** A control shows the real state of the system or it is not shown.
5. **Fast everywhere.** The UI must stay smooth on integrated graphics and in
   software rendering, so effects are used sparingly.

## Layout

A mix of the two familiar desktop layouts, keeping what works in each:

```
┌──────────────────────────────────────────────────────────────┐
│ ⌕ Search              Tue 10 Nov  10:41                 ᯤ 🔈 │  top bar, 36px
│                                                              │
│                  ┌────────────────────────┐                  │
│                  │ ⌕ Search apps          │                  │  launcher: centred,
│                  │ ────────────────────── │                  │  opened with Super
│                  │  results…              │                  │
│                  └────────────────────────┘                  │
│                                                              │
│                      ╭──────────────╮                        │
│                      │ ▣ ▣ ▣ ▣ │ ⊞ │                        │  floating dock
│                      ╰──────────────╯                        │
└──────────────────────────────────────────────────────────────┘
```

| Surface | Role |
| --- | --- |
| Top bar | Search on the left, date and time in the centre, status on the right. The status group opens quick settings. |
| Dock | Pinned and (later) running apps, plus a button for all apps. Floats, centred, so it never feels like a wall. |
| Launcher | Centred search field with results beneath. Keyboard first: type, arrows, Enter. |
| Quick settings | A small panel under the status icons: large toggle tiles, then sliders. |

## Colour

Two schemes with the same roles. The source of truth is
`crates/horizon-core/src/theme.rs`.

| Role | Light | Dark | Used for |
| --- | --- | --- | --- |
| background | `#F4F5F8` | `#0F1116` | Behind everything |
| surface | `#FFFFFF` | `#1A1D25` | Panels, bar, dock |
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
| Corner radius | 10 controls, 18 panels, full pills for bar buttons |
| Type | Inter. 12 caption, 14 body, 18 title, 28 display. Regular and Medium weights only. |
| Icons | Line icons on a 24px grid with a 2px stroke, tinted with the text colour |

## Depth

Floating panels are separated by a 1px border, and the launcher additionally
dims the desktop behind it. Blurred drop shadows are deliberately not used for
now: iced's software renderer repaints them incorrectly on partial redraws,
and they are costly on low-end hardware. They can return once the compositor
draws shadows itself.

## Not designed yet

Window title bars and controls, notifications, the lock and login screens,
workspaces overview, and the Settings app. Each gets a section here before it
is built.
