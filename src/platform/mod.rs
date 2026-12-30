//! What each system does its own way. Every platform module has the same functions:
//!
//! * `Output::new()`, `Output::send(&Action)`: move, click, type
//! * `allowed(ask)`: may we send input at all? (macOS wants a permission)
//! * `init_app()`: after SDL has started
//! * `front()`: the program in front
//! * `init_window(window)`: makes an overlay window ignore the mouse
//! * `attach_console()`: lets a windowed program print to the terminal it was started from

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::*;
#[cfg(target_os = "macos")]
pub use macos::*;
#[cfg(windows)]
pub use windows::*;
