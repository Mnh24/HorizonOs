# Distribution

Everything needed to turn the Rust crates into an installable system lives here.

| File | Purpose | State |
| --- | --- | --- |
| `horizon.desktop` | Wayland session entry. Installed to `/usr/share/wayland-sessions/` so login managers offer "Horizon". | Ready, not yet tested on a real login manager |
| `packages.x86_64` | Package list for the live/install image. | Planned list, no image built yet |

Still to come in milestone M3 (see `docs/ROADMAP.md`): an `archiso` profile that
uses the package list, a package build for the Horizon crates, and the
installer.

Building an image needs an Arch Linux machine or container with `archiso`
installed; it cannot be done from the Rust workspace alone.
