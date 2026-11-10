# Vendored dependencies

Third-party code kept in this repository because HorizonOS needs a change
that is not available upstream. Each keeps its own license.

## softbuffer 0.4.8 (MIT OR Apache-2.0)

Upstream: https://github.com/rust-windowing/softbuffer

One change, in `src/backends/wayland/buffer.rs`: Wayland buffers are created
as `Argb8888` instead of `Xrgb8888`, so they keep their alpha channel.

Why: the shell renders in software to save memory (about 25 MB instead of
about 220 MB with the GPU renderer on this project's test machine). Without
alpha, the full-screen layer that holds the Start menu would be drawn as an
opaque black rectangle over the user's windows.

The benchmarks and lock file were removed; nothing else differs. The patch is
applied through `[patch.crates-io]` in the workspace `Cargo.toml`. Drop this
copy once upstream supports transparent Wayland buffers.
