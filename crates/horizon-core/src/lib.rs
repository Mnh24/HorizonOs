//! Shared building blocks for HorizonOS.
//!
//! Nothing in this crate depends on a UI toolkit or a display server, so every
//! component (shell, settings, compositor) can use it and it can be tested
//! anywhere.

pub mod apps;
pub mod config;
pub mod theme;
