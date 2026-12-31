use crate::core::{Action, Key, Mouse, WindowOp, mods};
use crate::detect::Front;
use core_foundation::base::{CFType, TCFType};
use core_foundation::boolean::CFBoolean;
use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
use core_foundation::number::CFNumber;
use core_foundation::runloop::{CFRunLoop, CFRunLoopTimer, CFRunLoopTimerRef};
use core_foundation::string::{CFString, CFStringRef};
use core_graphics::display::CGDisplay;
use core_graphics::event::*;
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};
use core_graphics::geometry::{CGPoint, CGRect};
use core_graphics::window::{
    copy_window_info, kCGNullWindowID, kCGWindowBounds, kCGWindowLayer,
    kCGWindowListExcludeDesktopElements, kCGWindowListOptionOnScreenOnly, kCGWindowOwnerPID,
};
use objc2::{class, msg_send};
use objc2::runtime::AnyObject;
use sdl3_sys::properties::SDL_GetPointerProperty;
use sdl3_sys::video::*;
use std::time::{Duration, Instant};

pub struct Output {
    source: CGEventSource,
    at: CGPoint,
    held: Option<Mouse>,
    last_click: Option<(Instant, CGPoint, Mouse, i64)>,
    wheel: (f32, f32),
    /// Modifiers that are down.
    mods: u8,
    /// The last key that was pressed and held.
    key_down: Option<u16>,
}

/// A point as the system's event maker takes it.
#[repr(C)]
struct NoPlace(f64, f64);

unsafe impl objc2::encode::Encode for NoPlace {
    const ENCODING: objc2::encode::Encoding =
        objc2::encode::Encoding::Struct("CGPoint", &[f64::ENCODING, f64::ENCODING]);
}

/// The `CGEvent` inside an `NSEvent`.
#[repr(C)]
struct Posted([u8; 0]);

unsafe impl objc2::encode::RefEncode for Posted {
    const ENCODING_REF: objc2::encode::Encoding =
        objc2::encode::Encoding::Pointer(&objc2::encode::Encoding::Struct("__CGEvent", &[]));
}

/// The media keys are system events, not keyboard ones. A Mac has no stop: that plays and pauses.
fn media(k: Key) -> bool {
    let key: isize = match k {
        Key::VolumeUp => 0,
        Key::VolumeDown => 1,
        Key::Mute => 7,
        Key::PlayPause | Key::Stop => 16,
        Key::Next => 17,
        Key::Previous => 18,
        _ => return false,
    };
    for state in [0xa_isize, 0xb] {
        unsafe {
            let flags = (state as usize) << 8;
            let data = (key << 16) | (state << 8);
            let event: *mut AnyObject = msg_send![class!(NSEvent),
                otherEventWithType: 14usize, location: NoPlace(0., 0.), modifierFlags: flags,
                timestamp: 0.0f64, windowNumber: 0isize, context: std::ptr::null_mut::<AnyObject>(),
                subtype: 8i16, data1: data, data2: -1isize];
            if !event.is_null() {
                let cg: *const Posted = msg_send![event, CGEvent];
                CGEventPost(0, cg.cast());
            }
        }
    }
    true
}

fn code(k: Key) -> u16 {
    match k {
        Key::Enter => 36,
        Key::Escape => 53,
        Key::Backspace => 51,
        Key::Up => 126,
        Key::Down => 125,
        Key::Left => 123,
        Key::Right => 124,
        Key::Tab => 48,
        Key::Delete => 117,
        Key::Home => 115,
        Key::End => 119,
        Key::PageUp => 116,
        Key::PageDown => 121,
        Key::F(n) => [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111][n as usize - 1],
        Key::Space => 49,
        Key::Insert => 114,
        Key::CapsLock => 57,
        Key::NumLock => 71,
        // where Apple's full keyboards have them
        Key::PrintScreen => 105,
        Key::ScrollLock => 107,
        Key::Pause => 113,
        Key::Menu => 110,
        // not keys to a Mac: see `media`
        Key::PlayPause | Key::Stop | Key::Previous | Key::Next => 0,
        Key::Mute | Key::VolumeUp | Key::VolumeDown => 0,
    }
}

impl Output {
    pub fn new() -> Result<Self, String> {
        let source = CGEventSource::new(CGEventSourceStateID::HIDSystemState)
            .map_err(|_| "no event source".to_string())?;
        let at = CGEvent::new(source.clone()).map(|e| e.location()).unwrap_or(CGPoint::new(0., 0.));
        Ok(Self { source, at, held: None, last_click: None, wheel: (0., 0.), mods: 0, key_down: None })
    }

    fn here(&self) -> CGPoint {
        CGEvent::new(self.source.clone()).map(|e| e.location()).unwrap_or(self.at)
    }

    fn flags(&self) -> CGEventFlags {
        let mut flags = CGEventFlags::CGEventFlagNull;
        for (bit, flag) in [
            (mods::CTRL, CGEventFlags::CGEventFlagControl),
            (mods::SHIFT, CGEventFlags::CGEventFlagShift),
            (mods::ALT, CGEventFlags::CGEventFlagAlternate),
            (mods::SUPER, CGEventFlags::CGEventFlagCommand),
        ] {
            if self.mods & bit != 0 {
                flags |= flag;
            }
        }
        flags
    }

    /// Holds modifier keys or lets go of them.
    fn hold(&mut self, bits: u8, down: bool) {
        for (bit, code) in [(mods::CTRL, 59), (mods::SHIFT, 56), (mods::ALT, 58), (mods::SUPER, 55)] {
            if bits & bit == 0 {
                continue;
            }
            self.mods = if down { self.mods | bit } else { self.mods & !bit };
            if let Ok(e) = CGEvent::new_keyboard_event(self.source.clone(), code, down) {
                e.set_flags(self.flags());
                e.post(CGEventTapLocation::HID);
            }
        }
    }

    fn key(&self, code: u16, down: bool) {
        if let Ok(e) = CGEvent::new_keyboard_event(self.source.clone(), code, down) {
            if self.mods != 0 {
                e.set_flags(e.get_flags() | self.flags());
            }
            e.post(CGEventTapLocation::HID);
        }
    }

    fn mouse(&self, kind: CGEventType, m: Mouse, at: CGPoint, clicks: i64) {
        let button = match m {
            Mouse::Left => CGMouseButton::Left,
            Mouse::Right => CGMouseButton::Right,
            Mouse::Middle => CGMouseButton::Center,
        };
        if let Ok(e) = CGEvent::new_mouse_event(self.source.clone(), kind, at, button) {
            if clicks > 0 {
                e.set_integer_value_field(EventField::MOUSE_EVENT_CLICK_STATE, clicks);
            }
            if self.mods != 0 {
                e.set_flags(self.flags());
            }
            e.post(CGEventTapLocation::HID);
        }
    }

    pub fn send(&mut self, action: &Action) {
        match *action {
            Action::MoveTo(x, y) => {
                self.at = CGPoint::new(x.floor() as f64, y.floor() as f64);
                let (kind, m) = match self.held {
                    None => (CGEventType::MouseMoved, Mouse::Left),
                    Some(Mouse::Left) => (CGEventType::LeftMouseDragged, Mouse::Left),
                    Some(Mouse::Right) => (CGEventType::RightMouseDragged, Mouse::Right),
                    Some(Mouse::Middle) => (CGEventType::OtherMouseDragged, Mouse::Middle),
                };
                self.mouse(kind, m, self.at, 0);
            }
            Action::Button(m, down) => {
                self.at = self.here();
                // macOS leaves counting double clicks to whoever sends them
                let clicks = match self.last_click {
                    Some((.., was, n)) if !down && was == m => n,
                    Some((t, p, was, n))
                        if was == m
                            && t.elapsed() < Duration::from_millis(500)
                            && (p.x - self.at.x).hypot(p.y - self.at.y) < 5.0 =>
                    {
                        n + 1
                    }
                    _ => 1,
                };
                if down {
                    self.last_click = Some((Instant::now(), self.at, m, clicks));
                }
                self.held = down.then_some(m);
                let kind = match (m, down) {
                    (Mouse::Left, true) => CGEventType::LeftMouseDown,
                    (Mouse::Left, false) => CGEventType::LeftMouseUp,
                    (Mouse::Right, true) => CGEventType::RightMouseDown,
                    (Mouse::Right, false) => CGEventType::RightMouseUp,
                    (Mouse::Middle, true) => CGEventType::OtherMouseDown,
                    (Mouse::Middle, false) => CGEventType::OtherMouseUp,
                };
                self.mouse(kind, m, self.at, clicks);
            }
            Action::Hold(k, down) => {
                let code = code(k);
                if let Ok(e) = CGEvent::new_keyboard_event(self.source.clone(), code, down) {
                    // a repeat, as a keyboard sends it
                    let again = down && self.key_down == Some(code);
                    self.key_down = down.then_some(code);
                    e.set_integer_value_field(EventField::KEYBOARD_EVENT_AUTOREPEAT, again as i64);
                    e.post(CGEventTapLocation::HID);
                }
            }
            Action::Tap(k) if media(k) => {}
            Action::Tap(k) => {
                let code = code(k);
                self.key(code, true);
                self.key(code, false);
            }
            Action::Switcher(open) => {
                const TAB: u16 = 48;
                self.hold(mods::SUPER, open);
                if open {
                    self.key(TAB, true);
                    self.key(TAB, false);
                }
            }
            Action::Mods(bits, down) => self.hold(bits, down),
            Action::Window(op) => window(op),
            Action::Char(c) => {
                // programs look at the character; some look at the key too
                const KEYS: &str = "asdfhgzxcv\0bqweryt123465=97-80]ou[ip\0lj'k;\\,/nm.";
                let code = KEYS.find(c).filter(|_| self.mods != 0 && c.is_ascii()).unwrap_or(0) as u16;
                for down in [true, false] {
                    if let Ok(e) = CGEvent::new_keyboard_event(self.source.clone(), code, down) {
                        e.set_flags(self.flags());
                        e.set_string(&c.to_string());
                        e.post(CGEventTapLocation::HID);
                    }
                }
            }
            Action::Scroll(x, y) => {
                const NOTCH: f32 = 40.0; // pixels
                self.wheel.0 -= x * NOTCH; // left is positive here
                self.wheel.1 += y * NOTCH;
                let (wx, wy) = (self.wheel.0.trunc(), self.wheel.1.trunc());
                self.wheel = (self.wheel.0 - wx, self.wheel.1 - wy);
                if wx != 0.0 || wy != 0.0 {
                    if let Ok(e) = CGEvent::new_scroll_event(
                        self.source.clone(),
                        ScrollEventUnit::PIXEL,
                        2,
                        wy as i32,
                        wx as i32,
                        0,
                    ) {
                        e.post(CGEventTapLocation::HID);
                    }
                }
            }
        }
    }
}

type Element = *const std::ffi::c_void;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXUIElementCreateApplication(pid: i32) -> Element;
    fn AXUIElementCopyAttributeValue(e: Element, name: CFStringRef, value: *mut Element) -> i32;
    fn AXUIElementSetAttributeValue(e: Element, name: CFStringRef, value: Element) -> i32;
    fn AXUIElementPerformAction(e: Element, name: CFStringRef) -> i32;
}

/// Acts on the focused window of the active program, through the accessibility interface that
/// we have the permission for anyway: keys for it differ between programs.
fn window(op: WindowOp) {
    unsafe {
        let space: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
        let app: *mut AnyObject = msg_send![space, frontmostApplication];
        if app.is_null() {
            return;
        }
        let pid: i32 = msg_send![app, processIdentifier];
        let get = |from: &CFType, name: &'static str| {
            let name = CFString::from_static_string(name);
            let mut value: Element = std::ptr::null();
            let e = AXUIElementCopyAttributeValue(from.as_CFTypeRef(), name.as_concrete_TypeRef(), &mut value);
            (e == 0 && !value.is_null()).then(|| CFType::wrap_under_create_rule(value))
        };
        let set = |on: &CFType, name: &'static str, value: bool| {
            let name = CFString::from_static_string(name);
            let value = if value { CFBoolean::true_value() } else { CFBoolean::false_value() };
            AXUIElementSetAttributeValue(on.as_CFTypeRef(), name.as_concrete_TypeRef(), value.as_CFTypeRef());
        };
        let app = AXUIElementCreateApplication(pid);
        if app.is_null() {
            return;
        }
        let app = CFType::wrap_under_create_rule(app);
        let Some(window) = get(&app, "AXFocusedWindow") else { return };
        let press = |name| {
            if let Some(button) = get(&window, name) {
                let action = CFString::from_static_string("AXPress");
                AXUIElementPerformAction(button.as_CFTypeRef(), action.as_concrete_TypeRef());
            }
        };
        match op {
            WindowOp::Minimize => set(&window, "AXMinimized", true),
            WindowOp::Maximize => press("AXZoomButton"),
            WindowOp::Close => press("AXCloseButton"),
            WindowOp::FullScreen => {
                let on = get(&window, "AXFullScreen").and_then(|v| v.downcast::<CFBoolean>());
                set(&window, "AXFullScreen", !on.is_some_and(bool::from));
            }
        }
    }
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventPost(tap: u32, event: *const std::ffi::c_void);
    fn CGPreflightPostEventAccess() -> bool;
    fn CGRequestPostEventAccess() -> bool;
}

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

static STEP: std::sync::OnceLock<fn()> = std::sync::OnceLock::new();

extern "C" fn on_timer(_timer: CFRunLoopTimerRef, _info: *mut std::ffi::c_void) {
    if let Some(step) = STEP.get() {
        step();
    }
}

/// The run loop is in this mode only while a menu is open, so the timer costs nothing otherwise.
pub fn init_menus(step: fn()) {
    let _ = STEP.set(step);
    let timer = CFRunLoopTimer::new(0.0, 0.008, 0, 0, on_timer, std::ptr::null_mut());
    let mode = CFString::from_static_string("NSEventTrackingRunLoopMode");
    CFRunLoop::get_current().add_timer(&timer, mode.as_concrete_TypeRef());
}

/// Is our program the active one? Not the same as `front`, which goes by windows: Finder can be
/// active without any (self-test only).
pub fn is_active() -> bool {
    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        msg_send![app, isActive]
    }
}

/// Opens a menu at the pointer; returns when it is closed (self-test only).
pub fn open_test_menu() {
    #[repr(C)]
    struct Point(f64, f64);
    unsafe impl objc2::Encode for Point {
        const ENCODING: objc2::Encoding =
            objc2::Encoding::Struct("CGPoint", &[objc2::Encoding::Double, objc2::Encoding::Double]);
    }
    let title = CFString::from_static_string("mormiController self-test");
    let title = title.as_concrete_TypeRef().cast::<AnyObject>();
    let empty = CFString::from_static_string("");
    let empty = empty.as_concrete_TypeRef().cast::<AnyObject>();
    let nobody = std::ptr::null::<AnyObject>();
    unsafe {
        let menu: *mut AnyObject = msg_send![class!(NSMenu), new];
        for _ in 0..4 {
            let _: *mut AnyObject = msg_send![menu, addItemWithTitle: title,
                action: None::<objc2::runtime::Sel>, keyEquivalent: empty];
        }
        let at: Point = msg_send![class!(NSEvent), mouseLocation];
        let _: bool = msg_send![menu, popUpMenuPositioningItem: nobody, atLocation: at, inView: nobody];
        let _: () = msg_send![menu, release];
    }
}

/// Only Windows steers its own menus with the controller.
pub fn own_controller(_on: bool) {}

pub fn allowed(ask: bool) -> bool {
    unsafe { CGPreflightPostEventAccess() || (ask && CGRequestPostEventAccess()) }
}

pub fn attach_console() {}

/// A menu bar program: no Dock icon, but its windows may still become active.
pub fn init_app() {
    const ACCESSORY: isize = 1;
    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let _: bool = msg_send![app, setActivationPolicy: ACCESSORY];
    }
}

/// The owner of the topmost ordinary window. Needs no permission.
pub fn front() -> Option<Front> {
    let options = kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements;
    let list = copy_window_info(options, kCGNullWindowID)?;
    for item in list.iter() {
        let window: CFDictionary<CFString, CFType> =
            unsafe { CFDictionary::wrap_under_get_rule(*item as CFDictionaryRef) };
        let number = |key| {
            let key = unsafe { CFString::wrap_under_get_rule(key) };
            window.find(&key).and_then(|v| v.downcast::<CFNumber>()).and_then(|n| n.to_i64())
        };
        if number(unsafe { kCGWindowLayer }) != Some(0) {
            continue;
        }
        let pid = number(unsafe { kCGWindowOwnerPID })? as u32;
        let key = unsafe { CFString::wrap_under_get_rule(kCGWindowBounds) };
        let bounds = window.find(&key).and_then(|v| v.downcast::<CFDictionary>());
        let bounds = bounds.and_then(|b| CGRect::from_dict_representation(&b));
        let fullscreen = bounds.is_some_and(|b| {
            CGDisplay::active_displays().unwrap_or_default().into_iter().any(|id| {
                let d = CGDisplay::new(id).bounds();
                b.origin.x <= d.origin.x
                    && b.size.width >= d.size.width
                    && b.origin.y <= d.origin.y
                    && b.size.height >= d.size.height
            })
        });
        let mut buf = [0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
        let n = unsafe { libc::proc_pidpath(pid as i32, buf.as_mut_ptr().cast(), buf.len() as u32) };
        let path =
            (n > 0).then(|| String::from_utf8_lossy(&buf[..n as usize]).into_owned().into());
        return Some(Front { pid, path, fullscreen, pad_open: None });
    }
    None
}

pub fn init_window(window: *mut SDL_Window) {
    unsafe {
        let ns: *mut AnyObject = SDL_GetPointerProperty(
            SDL_GetWindowProperties(window),
            SDL_PROP_WINDOW_COCOA_WINDOW_POINTER,
            std::ptr::null_mut(),
        )
        .cast();
        if let Some(ns) = ns.as_ref() {
            // on every space, also over full-screen apps
            const ALL_SPACES: usize = 1 << 0;
            const FULL_SCREEN_AUXILIARY: usize = 1 << 8;
            let _: () = msg_send![ns, setIgnoresMouseEvents: true];
            let _: () = msg_send![ns, setCollectionBehavior: ALL_SPACES | FULL_SCREEN_AUXILIARY];
            let _: () = msg_send![ns, setHasShadow: false];
        }
    }
}

