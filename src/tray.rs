//! The icon in the tray (menu bar on macOS) and its menu.

use crate::core::Settings;
use crate::update::State;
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
    Check,
    Update,
    Settings(Settings),
}

static CLICKED: AtomicU32 = AtomicU32::new(0);
const PAUSE: u32 = 1;
const LOGIN: u32 = 2;
const PAGE: u32 = 4;
const QUIT: u32 = 8;
const CHECK: u32 = 16;
const UPDATE: u32 = 32;
const TRIGGERS: u32 = 64;
const SWAP_A: u32 = 128;
const COMBO: u32 = 256;
const DRAG: u32 = 512;

unsafe extern "C" fn on_click(which: *mut c_void, _entry: *mut SDL_TrayEntry) {
    CLICKED.fetch_or(which as usize as u32, Ordering::Relaxed);
}

/// Null pointers when the desktop has no tray; the program works without one.
pub struct Tray {
    status: *mut SDL_TrayEntry,
    pause: *mut SDL_TrayEntry,
    login: *mut SDL_TrayEntry,
    /// In the order of the constants: triggers, A, combo, drag.
    settings: [*mut SDL_TrayEntry; 4],
    settings_shown: Settings,
    check: *mut SDL_TrayEntry,
    update: *mut SDL_TrayEntry,
    shown: (String, bool),
    update_shown: Option<State>,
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
            Self {
                status: null_mut(),
                pause: null_mut(),
                login: null_mut(),
                settings: [null_mut(); 4],
                settings_shown: Settings::default(),
                check: null_mut(),
                update: null_mut(),
                shown: Default::default(),
                update_shown: None,
            };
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
            tray.pause = add(c"Paused", SDL_TRAYENTRY_CHECKBOX, PAUSE);
            tray.settings = [
                add(c"Swap LT and RT", SDL_TRAYENTRY_CHECKBOX, TRIGGERS),
                add(c"Swap A and the left click trigger", SDL_TRAYENTRY_CHECKBOX, SWAP_A),
                add(c"Pause with View + right stick click", SDL_TRAYENTRY_CHECKBOX, COMBO),
                add(c"Right stick moves maps by middle button drag", SDL_TRAYENTRY_CHECKBOX, DRAG),
            ];
            tray.login = add(c"Start at login", SDL_TRAYENTRY_CHECKBOX, LOGIN);
            tray.check = add(c"Check for updates", SDL_TRAYENTRY_BUTTON, CHECK);
            tray.update = add(c"Update", SDL_TRAYENTRY_BUTTON | SDL_TRAYENTRY_DISABLED, UPDATE);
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
        if clicked & (TRIGGERS | SWAP_A | COMBO | DRAG) != 0 {
            let now = self.settings_shown;
            return Some(Click::Settings(Settings {
                swap_triggers: now.swap_triggers ^ (clicked & TRIGGERS != 0),
                swap_a: now.swap_a ^ (clicked & SWAP_A != 0),
                other_combo: now.other_combo ^ (clicked & COMBO != 0),
                drag: now.drag ^ (clicked & DRAG != 0),
            }));
        }
        if clicked & CHECK != 0 {
            return Some(Click::Check);
        }
        if clicked & UPDATE != 0 {
            return Some(Click::Update);
        }
        if clicked & PAUSE != 0 {
            self.shown.0.clear(); // the click changed the tick mark: set it again
            return Some(Click::Pause);
        }
        None
    }

    pub fn show_settings(&mut self, s: Settings) {
        if self.settings_shown == s {
            return;
        }
        self.settings_shown = s;
        for (entry, on) in self.settings.into_iter().zip([s.swap_triggers, s.swap_a, s.other_combo, s.drag]) {
            if !entry.is_null() {
                unsafe { SDL_SetTrayEntryChecked(entry, on) };
            }
        }
    }

    pub fn show_update(&mut self, state: &State) {
        if self.check.is_null() || self.update.is_null() || self.update_shown.as_ref() == Some(state) {
            return;
        }
        self.update_shown = Some(state.clone());
        let own = env!("CARGO_PKG_VERSION");
        let check = match state {
            State::Checking => "Checking for updates…".to_string(),
            State::Newest => format!("Check for updates ({own} is the newest)"),
            State::Failed(_) => "Check for updates (the last try failed)".to_string(),
            _ => format!("Check for updates (this is {own})"),
        };
        let update = match state {
            State::Available(v) => format!("Update to {v}"),
            State::Installing(v) => format!("Updating to {v}…"),
            _ => "Update".to_string(),
        };
        for (entry, label, on) in [
            (self.check, check, !matches!(state, State::Checking | State::Installing(_))),
            (self.update, update, matches!(state, State::Available(_))),
        ] {
            let Ok(label) = CString::new(label) else { continue };
            unsafe {
                SDL_SetTrayEntryLabel(entry, label.as_ptr());
                SDL_SetTrayEntryEnabled(entry, on);
            }
        }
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
