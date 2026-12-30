//! The icon in the tray (menu bar on macOS) and its menu.

use crate::{overlay, platform};
use auto_launch::{AutoLaunch, AutoLaunchBuilder};
use sdl3_sys::everything::*;
use std::ffi::{CString, c_void};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicU32, Ordering};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Click {
    Pause,
    Quit,
}

static CLICKED: AtomicU32 = AtomicU32::new(0);
const PAUSE: u32 = 1;
const LOGIN: u32 = 2;
const PAGE: u32 = 4;
const QUIT: u32 = 8;

unsafe extern "C" fn on_click(which: *mut c_void, _entry: *mut SDL_TrayEntry) {
    CLICKED.fetch_or(which as usize as u32, Ordering::Relaxed);
}

/// Null pointers when the desktop has no tray; the program works without one.
pub struct Tray {
    status: *mut SDL_TrayEntry,
    pause: *mut SDL_TrayEntry,
    login: *mut SDL_TrayEntry,
    shown: (String, bool),
}

fn autostart() -> Option<AutoLaunch> {
    let exe = std::env::current_exe().ok()?;
    let mut path = exe.to_str()?.to_string();
    if cfg!(windows) {
        path = format!("\"{path}\""); // the same value as the installer writes
    }
    AutoLaunchBuilder::new().set_app_name("mormiController").set_app_path(&path).build().ok()
}

impl Tray {
    pub fn new() -> Self {
        let mut tray =
            Self { status: null_mut(), pause: null_mut(), login: null_mut(), shown: Default::default() };
        unsafe {
            let icon = overlay::icon(if cfg!(target_os = "macos") { 36 } else { 32 });
            let side = icon.width() as i32;
            let data = icon.data().as_ptr().cast_mut().cast();
            let surface = SDL_CreateSurfaceFrom(side, side, SDL_PIXELFORMAT_RGBA32, data, side * 4);
            let handle = SDL_CreateTray(surface, c"mormiController".as_ptr());
            SDL_DestroySurface(surface);
            if handle.is_null() {
                eprintln!("{}", crate::sdl_error("no tray"));
                return tray;
            }
            let menu = SDL_CreateTrayMenu(handle);
            let add = |label: &std::ffi::CStr, flags, id: u32| {
                let entry = SDL_InsertTrayEntryAt(menu, -1, label.as_ptr(), flags);
                if id != 0 && !entry.is_null() {
                    SDL_SetTrayEntryCallback(entry, Some(on_click), id as usize as *mut c_void);
                }
                entry
            };
            tray.status = add(c"starting", SDL_TRAYENTRY_BUTTON | SDL_TRAYENTRY_DISABLED, 0);
            tray.pause = add(c"Paused (Back + Start)", SDL_TRAYENTRY_CHECKBOX, PAUSE);
            tray.login = add(c"Start at login", SDL_TRAYENTRY_CHECKBOX, LOGIN);
            add(c"Project page", SDL_TRAYENTRY_BUTTON, PAGE);
            add(c"Quit", SDL_TRAYENTRY_BUTTON, QUIT);
        }
        tray.check_login();
        tray
    }

    fn check_login(&self) {
        if !self.login.is_null() {
            let usual = || autostart().is_some_and(|a| a.is_enabled().unwrap_or(false));
            let on = platform::login_start().unwrap_or_else(usual);
            unsafe { SDL_SetTrayEntryChecked(self.login, on) };
        }
    }

    pub fn clicked(&mut self) -> Option<Click> {
        let clicked = CLICKED.swap(0, Ordering::Relaxed);
        if clicked & LOGIN != 0 {
            if let Some(on) = platform::login_start() {
                if let Err(e) = platform::register(!on) {
                    eprintln!("start at login: {e}");
                }
            } else if let Some(a) = autostart() {
                let on = a.is_enabled().unwrap_or(false);
                if let Err(e) = if on { a.disable() } else { a.enable() } {
                    eprintln!("start at login: {e}");
                }
            }
            self.check_login();
        }
        if clicked & PAGE != 0 {
            platform::open_page(c"https://github.com/mormitech/mormiController");
        }
        if clicked & QUIT != 0 {
            return Some(Click::Quit);
        }
        if clicked & PAUSE != 0 {
            self.shown.0.clear(); // the click changed the tick mark: set it again
            return Some(Click::Pause);
        }
        None
    }

    pub fn show(&mut self, status: &str, paused: bool) {
        if self.status.is_null() || (self.shown.0 == status && self.shown.1 == paused) {
            return;
        }
        self.shown = (status.to_string(), paused);
        if let Ok(label) = CString::new(status) {
            unsafe {
                SDL_SetTrayEntryLabel(self.status, label.as_ptr());
                SDL_SetTrayEntryChecked(self.pause, paused);
            }
        }
    }
}
