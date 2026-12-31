//! X11 for now, which includes X11 programs under Wayland. Native Wayland needs libei through
//! the desktop portal, or uinput.

use crate::core::{Action, Key, Mouse, WindowOp, mods};
use crate::detect::Front;
use sdl3_sys::surface::{SDL_CreateSurface, SDL_DestroySurface};
use sdl3_sys::pixels::SDL_PIXELFORMAT_RGBA32;
use sdl3_sys::video::*;
use std::fs;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

type Res<T> = Result<T, Box<dyn std::error::Error>>;

pub struct Output {
    x: RustConnection,
    root: Window,
    wheel: (f32, f32),
    /// Spare keys that were given a character the layout does not have.
    taught: Vec<u8>,
    /// Keys that are held.
    down: Vec<u32>,
}

impl Drop for Output {
    fn drop(&mut self) {
        for code in &self.taught {
            let _ = self.x.change_keyboard_mapping(1, *code, 2, &[0, 0]);
        }
        let _ = self.x.sync();
    }
}

const SHIFT: u32 = 0xffe1;
const ALT: u32 = 0xffe9;
const TAB: u32 = 0xff09;

fn code(k: Key) -> u32 {
    match k {
        Key::Enter => 0xff0d,
        Key::Escape => 0xff1b,
        Key::Backspace => 0xff08,
        Key::Up => 0xff52,
        Key::Down => 0xff54,
        Key::Left => 0xff51,
        Key::Right => 0xff53,
        Key::Tab => TAB,
        Key::Delete => 0xffff,
        Key::Home => 0xff50,
        Key::End => 0xff57,
        Key::PageUp => 0xff55,
        Key::PageDown => 0xff56,
        Key::F(n) => 0xffbe + n as u32 - 1,
        Key::Space => 0x20,
        Key::Insert => 0xff63,
        Key::CapsLock => 0xffe5,
        Key::NumLock => 0xff7f,
        Key::ScrollLock => 0xff14,
        Key::Pause => 0xff13,
        Key::PrintScreen => 0xff61,
        Key::Menu => 0xff67,
        Key::PlayPause => 0x1008_ff14,
        Key::Stop => 0x1008_ff15,
        Key::Previous => 0x1008_ff16,
        Key::Next => 0x1008_ff17,
        Key::Mute => 0x1008_ff12,
        Key::VolumeUp => 0x1008_ff13,
        Key::VolumeDown => 0x1008_ff11,
    }
}

impl Output {
    pub fn new() -> Result<Self, String> {
        let (x, screen) = x11rb::connect(None).map_err(|e| format!("no X11 display: {e}"))?;
        let root = x.setup().roots[screen].root;
        Ok(Self { x, root, wheel: (0.0, 0.0), taught: Vec::new(), down: Vec::new() })
    }

    fn fake(&self, kind: u8, detail: u8, x: i16, y: i16) -> Res<()> {
        self.x.xtest_fake_input(kind, detail, 0, self.root, x, y, 0)?;
        Ok(())
    }

    fn click(&self, button: u8) -> Res<()> {
        self.fake(BUTTON_PRESS_EVENT, button, 0, 0)?;
        self.fake(BUTTON_RELEASE_EVENT, button, 0, 0)
    }

    /// Asks the window manager to do something with the window in front.
    fn window(&self, op: WindowOp) -> Res<()> {
        let atom = |name: &str| -> Res<Atom> { Ok(self.x.intern_atom(false, name.as_bytes())?.reply()?.atom) };
        let active = self.x.get_property(false, self.root, atom("_NET_ACTIVE_WINDOW")?, AtomEnum::ANY, 0, 1)?;
        let window = active.reply()?.value32().and_then(|mut v| v.next()).filter(|w| *w != 0);
        let window = window.ok_or("no active window")?;
        const TOGGLE: u32 = 2;
        const ICONIC: u32 = 3;
        const FROM_USER: u32 = 2;
        let (kind, data) = match op {
            WindowOp::Minimize => ("WM_CHANGE_STATE", [ICONIC, 0, 0, 0, 0]),
            WindowOp::Close => ("_NET_CLOSE_WINDOW", [0, FROM_USER, 0, 0, 0]),
            WindowOp::FullScreen => {
                ("_NET_WM_STATE", [TOGGLE, atom("_NET_WM_STATE_FULLSCREEN")?, 0, FROM_USER, 0])
            }
            WindowOp::Maximize => {
                let both = [atom("_NET_WM_STATE_MAXIMIZED_VERT")?, atom("_NET_WM_STATE_MAXIMIZED_HORZ")?];
                ("_NET_WM_STATE", [TOGGLE, both[0], both[1], FROM_USER, 0])
            }
        };
        let event = ClientMessageEvent::new(32, window, atom(kind)?, data);
        let to = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        self.x.send_event(false, self.root, to, event)?;
        Ok(())
    }

    fn hold(&self, sym: u32, down: bool) -> Res<()> {
        let (min, max) = (self.x.setup().min_keycode, self.x.setup().max_keycode);
        let map = self.x.get_keyboard_mapping(min, max - min + 1)?.reply()?;
        let at = map.keysyms.chunks(map.keysyms_per_keycode as usize).position(|k| k[0] == sym);
        let code = at.ok_or("no such key")? as u8 + min;
        self.fake(if down { KEY_PRESS_EVENT } else { KEY_RELEASE_EVENT }, code, 0, 0)
    }

    /// Presses the key that makes `sym`; if the layout has none, a free key learns it first.
    fn tap(&mut self, sym: u32) -> Res<()> {
        let (min, max) = (self.x.setup().min_keycode, self.x.setup().max_keycode);
        let map = self.x.get_keyboard_mapping(min, max - min + 1)?.reply()?;
        let per = map.keysyms_per_keycode as usize;
        let code_of = |s: u32, level: usize| {
            map.keysyms.chunks(per).position(|k| k.get(level) == Some(&s)).map(|i| i as u8 + min)
        };
        let (code, shift) = if let Some(c) = code_of(sym, 0) {
            (c, false)
        } else if let Some(c) = code_of(sym, 1) {
            (c, true)
        } else {
            // the key keeps it until we quit: programs look keys up when they get to them, and
            // a slow one would find it cleared already. The oldest goes when keys run out.
            let free = map.keysyms.chunks(per).rposition(|k| k.iter().all(|s| *s == 0));
            let code = match free {
                Some(i) => i as u8 + min,
                None if self.taught.is_empty() => return Err("no free key".into()),
                None => self.taught.remove(0),
            };
            self.x.change_keyboard_mapping(1, code, 2, &[sym, sym])?;
            self.x.sync()?;
            self.taught.push(code);
            self.fake(KEY_PRESS_EVENT, code, 0, 0)?;
            self.fake(KEY_RELEASE_EVENT, code, 0, 0)?;
            return Ok(());
        };
        let shift_code = code_of(SHIFT, 0).filter(|_| shift);
        if let Some(s) = shift_code {
            self.fake(KEY_PRESS_EVENT, s, 0, 0)?;
        }
        self.fake(KEY_PRESS_EVENT, code, 0, 0)?;
        self.fake(KEY_RELEASE_EVENT, code, 0, 0)?;
        if let Some(s) = shift_code {
            self.fake(KEY_RELEASE_EVENT, s, 0, 0)?;
        }
        Ok(())
    }

    fn try_send(&mut self, action: &Action) -> Res<()> {
        match *action {
            Action::MoveTo(x, y) => {
                self.fake(MOTION_NOTIFY_EVENT, 0, x.floor() as i16, y.floor() as i16)?
            }
            Action::Button(m, down) => {
                let button = match m {
                    Mouse::Left => 1,
                    Mouse::Middle => 2,
                    Mouse::Right => 3,
                };
                self.fake(if down { BUTTON_PRESS_EVENT } else { BUTTON_RELEASE_EVENT }, button, 0, 0)?
            }
            Action::Tap(k) => self.tap(code(k))?,
            // the X server repeats it by itself
            Action::Hold(k, down) if down != self.down.contains(&code(k)) => {
                self.hold(code(k), down)?;
                self.down.retain(|c| *c != code(k));
                if down {
                    self.down.push(code(k));
                }
            }
            Action::Hold(..) => {}
            Action::Switcher(open) => {
                self.hold(ALT, open)?;
                if open {
                    self.tap(TAB)?;
                }
            }
            Action::Window(op) => self.window(op)?,
            Action::Mods(bits, down) => {
                for (bit, sym) in [(mods::CTRL, 0xffe3), (mods::SHIFT, SHIFT), (mods::ALT, ALT), (mods::SUPER, 0xffeb)] {
                    if bits & bit != 0 {
                        self.hold(sym, down)?;
                    }
                }
            }
            // Latin-1 characters are their own key symbol, the rest are Unicode + 0x1000000
            Action::Char(c) => self.tap(match c as u32 {
                u @ 0..=0xff => u,
                0x151 => 0x1f5, // ő and ű have older names, which layouts use
                0x150 => 0x1d5,
                0x171 => 0x1fb,
                0x170 => 0x1db,
                u => 0x0100_0000 + u,
            })?,
            Action::Scroll(x, y) => {
                self.wheel.0 += x;
                self.wheel.1 += y;
                while self.wheel.1.abs() >= 1.0 {
                    self.click(if self.wheel.1 > 0.0 { 4 } else { 5 })?;
                    self.wheel.1 -= self.wheel.1.signum();
                }
                while self.wheel.0.abs() >= 1.0 {
                    self.click(if self.wheel.0 > 0.0 { 7 } else { 6 })?;
                    self.wheel.0 -= self.wheel.0.signum();
                }
            }
        }
        self.x.flush()?;
        Ok(())
    }

    pub fn send(&mut self, action: &Action) {
        if let Err(e) = self.try_send(action) {
            eprintln!("cannot send input: {e}");
        }
    }
}

pub fn init_app() {}

pub fn hand_over() -> bool {
    false
}

pub fn register(_login: bool) -> Result<(), String> {
    Err("only for Windows".into())
}

/// None: the usual way (`auto-launch`) does it.
pub fn login_start() -> Option<bool> {
    None
}

pub fn open_page(url: &std::ffi::CStr) {
    unsafe { sdl3_sys::misc::SDL_OpenURL(url.as_ptr()) };
}

pub const CURL: &str = "curl";
/// There are no packages for this system yet: an update opens the download page.
pub const CAN_UPDATE: bool = false;

pub fn run_setup(_setup: &std::path::Path) -> Result<(), String> {
    Err("only for Windows".into())
}

/// The answers are in the tray menu here.
pub fn tell(_text: &str) {}

pub fn ask(_text: &str) -> bool {
    false
}

/// A part of the screen that covers our windows.
pub fn panel() -> Option<sdl3_sys::rect::SDL_Rect> {
    None
}

/// The desktop draws the tray menu here, so it does not hold us up.
pub fn init_menus(_step: fn()) {}

/// Only Windows steers its own menus with the controller.
pub fn own_controller(_on: bool) {}

pub fn allowed(_ask: bool) -> bool {
    true
}

pub fn attach_console() {}

/// The one system that says who has a controller open.
fn has_pad_open(pid: u32) -> Option<bool> {
    let fds = fs::read_dir(format!("/proc/{pid}/fd")).ok()?;
    Some(fds.flatten().filter_map(|f| fs::read_link(f.path()).ok()).any(|target| {
        let Some(name) = target.strip_prefix("/dev/input").ok().and_then(|n| n.to_str()) else {
            return false;
        };
        // event devices are keyboards and mice too: a controller has a joystick sibling
        name.starts_with("js")
            || fs::read_dir(format!("/sys/class/input/{name}/device")).is_ok_and(|d| {
                d.flatten().any(|e| e.file_name().to_string_lossy().starts_with("js"))
            })
    }))
}

fn active_window() -> Res<Front> {
    let (x, screen) = x11rb::connect(None)?;
    let root = x.setup().roots[screen].root;
    let atom = |name: &str| -> Res<Atom> { Ok(x.intern_atom(false, name.as_bytes())?.reply()?.atom) };
    let get = |window: Window, name: &str| -> Res<Vec<u32>> {
        let p = x.get_property(false, window, atom(name)?, AtomEnum::ANY, 0, 64)?.reply()?;
        Ok(p.value32().map(|v| v.collect()).unwrap_or_default())
    };
    let window = *get(root, "_NET_ACTIVE_WINDOW")?.first().ok_or("no active window")?;
    let pid = *get(window, "_NET_WM_PID")?.first().ok_or("no pid")?;
    let fullscreen = get(window, "_NET_WM_STATE")?.contains(&atom("_NET_WM_STATE_FULLSCREEN")?);
    let path = fs::read_link(format!("/proc/{pid}/exe")).ok();
    Ok(Front { pid, path, fullscreen, pad_open: has_pad_open(pid) })
}

pub fn front() -> Option<Front> {
    active_window().ok()
}

pub fn init_window(window: *mut SDL_Window) {
    unsafe {
        // an empty shape: the mouse goes through everywhere
        let (mut w, mut h) = (0, 0);
        SDL_GetWindowSize(window, &mut w, &mut h);
        let empty = SDL_CreateSurface(w, h, SDL_PIXELFORMAT_RGBA32);
        SDL_SetWindowShape(window, empty);
        SDL_DestroySurface(empty);
    }
}
