//! What each system does its own way. Every platform module has the same functions:
//!
//! * `Output::new()`, `Output::send(&Action)`: move, click, type
//! * `allowed(ask)`: may we send input at all? (macOS wants a permission)
//! * `init_app()`: after SDL has started
//! * `login_start()`, `set_login_start(on)`: None or false where the usual way is good enough
//! * `hand_over()`, `register(login)`: the scheduled task (Windows)
//! * `open_page(url)`
//! * `panel()`: where nothing can be drawn, such as the Start menu
//! * `CURL`, `CAN_UPDATE`, `run_setup(file)`, `tell(text)`, `ask(text)`: for updates
//! * `init_menus(step)`: calls `step` again and again while a menu of ours is open
//! * `own_controller(on)`: keeps the system from acting on the controller by itself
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
