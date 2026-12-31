//! Drives the real pointer and types real text with a virtual controller, through the same
//! path a real one takes. It takes about ten seconds and moves your pointer.

use crate::core::{Action, Stick, View, group_at};
use crate::detect::{Front, Traits, Verdict};
use crate::{App, platform, sdl_error};
use sdl3_sys::everything::*;
#[cfg(not(target_os = "linux"))]
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
use std::time::{Duration, Instant};

struct Test {
    app: App,
    stick: *mut SDL_Joystick,
    failed: u32,
}

fn cursor() -> (f32, f32) {
    let mut p = (0.0, 0.0);
    unsafe { SDL_GetGlobalMouseState(&mut p.0, &mut p.1) };
    p
}

impl Test {
    fn axis(&self, a: SDL_GamepadAxis, v: f32) {
        unsafe { SDL_SetJoystickVirtualAxis(self.stick, a.0, (v * 32767.0) as i16) };
    }

    /// Triggers rest at the lowest value of their axis.
    fn trigger(&self, a: SDL_GamepadAxis, v: f32) {
        self.axis(a, v * 2.0 - 1.0);
    }

    fn left(&self, x: f32, y: f32) {
        self.axis(SDL_GAMEPAD_AXIS_LEFTX, x);
        self.axis(SDL_GAMEPAD_AXIS_LEFTY, y);
    }

    fn button(&self, b: SDL_GamepadButton, down: bool) {
        unsafe { SDL_SetJoystickVirtualButton(self.stick, b.0, down) };
    }

    fn run(&mut self, ms: u64) {
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            self.app.tick();
        }
    }

    fn tap(&mut self, b: SDL_GamepadButton) {
        self.button(b, true);
        self.run(80);
        self.button(b, false);
        self.run(80);
    }

    /// Holds LB, tilts towards a group, presses a button.
    fn choose(&mut self, (x, y): (f32, f32), face: SDL_GamepadButton) {
        self.button(SDL_GAMEPAD_BUTTON_LEFT_SHOULDER, true);
        self.run(50);
        self.left(x, y);
        self.run(80);
        self.tap(face);
        self.left(0.0, 0.0);
        self.run(60);
        self.button(SDL_GAMEPAD_BUTTON_LEFT_SHOULDER, false);
        self.run(60);
    }

    fn check(&mut self, what: &str, ok: bool, detail: String) {
        println!("{} {what}: {detail}", if ok { "ok  " } else { "FAIL" });
        self.failed += !ok as u32;
    }
}

fn near(a: (f32, f32), b: (f32, f32)) -> bool {
    (a.0 - b.0).abs() <= 1.5 && (a.1 - b.1).abs() <= 1.5
}

pub fn run() -> Result<(), String> {
    if !platform::allowed(false) {
        return Err("not allowed to send input (macOS: Privacy & Security, Accessibility)".into());
    }
    let mut app = App::new(false)?;
    let stick = unsafe {
        let mut desc: SDL_VirtualJoystickDesc = std::mem::zeroed();
        desc.version = size_of::<SDL_VirtualJoystickDesc>() as u32;
        desc.r#type = SDL_JOYSTICK_TYPE_GAMEPAD.0 as u16;
        desc.naxes = 6;
        desc.nbuttons = 15;
        desc.name = c"Virtual test controller".as_ptr();
        let id = SDL_AttachVirtualJoystick(&desc);
        if id.0 == 0 {
            return Err(sdl_error("virtual controller"));
        }
        // a real controller must not take part
        app.pad.open(id);
        SDL_OpenJoystick(id)
    };
    let mut t = Test { app, stick, failed: 0 };
    let start = cursor();
    t.left(0.0, 0.0);
    t.trigger(SDL_GAMEPAD_AXIS_LEFT_TRIGGER, 0.0);
    t.trigger(SDL_GAMEPAD_AXIS_RIGHT_TRIGGER, 0.0);
    t.run(200);
    t.check("controller", t.app.pad.connected(), t.app.pad.describe());
    t.check("resting pad", near(cursor(), start), format!("{start:?} -> {:?}", cursor()));

    let (screen, scale) = crate::display_at(start);
    let middle = (screen.x as f32 + screen.w as f32 / 2.0, screen.y as f32 + screen.h as f32 / 2.0);
    t.app.out.send(&crate::core::Action::MoveTo(middle.0, middle.1));
    t.run(100);
    t.check("absolute move", near(cursor(), middle), format!("to {middle:?}, is {:?}", cursor()));

    let before = cursor();
    t.left(0.8, 0.0);
    t.run(300);
    t.left(0.0, 0.0);
    t.run(100);
    let after = cursor();
    let ok = after.0 - before.0 > 60.0 && (after.1 - before.1).abs() <= 1.5;
    t.check("stick moves the pointer", ok, format!("{before:?} -> {after:?}"));

    let anchor = cursor();
    t.trigger(SDL_GAMEPAD_AXIS_LEFT_TRIGGER, 1.0);
    t.run(100);
    t.left(0.0, 1.0);
    t.run(500);
    let out = cursor();
    let ok = near(out, (anchor.0, anchor.1 + 90.0 * scale));
    t.check("hook stretches in a straight line", ok, format!("{anchor:?} -> {out:?}"));
    t.run(700); // time to look at it
    t.left(0.0, 0.0);
    t.run(500);
    t.check("hook springs back", near(cursor(), anchor), format!("{:?}", cursor()));
    t.left(-1.0, 0.0);
    t.run(500);
    let placed = cursor();
    t.trigger(SDL_GAMEPAD_AXIS_LEFT_TRIGGER, 0.0);
    t.run(400); // with the stick still tilted
    let ok = near(cursor(), placed) && cursor().0 < anchor.0 - 80.0 * scale && matches!(t.app.core.view(), View::Frozen { .. });
    t.check("letting go of the trigger keeps the place", ok, format!("{placed:?} -> {:?}", cursor()));
    t.left(0.0, 0.0);
    t.run(100);
    t.left(1.0, 0.0);
    t.run(150);
    t.left(0.0, 0.0);
    t.run(100);
    let ok = cursor().0 > placed.0 + 30.0;
    t.check("a new push of the stick moves it again", ok, format!("{:?}", cursor()));

    // A on a stretched band: the anchor jumps to the pointer and the band stretches again
    t.trigger(SDL_GAMEPAD_AXIS_LEFT_TRIGGER, 1.0);
    t.run(60);
    let from = cursor();
    t.left(-1.0, 0.0);
    t.run(400);
    t.tap(SDL_GAMEPAD_BUTTON_SOUTH);
    t.run(400);
    let far = cursor();
    t.left(0.0, 0.0);
    t.run(400);
    let ok = near(far, (from.0 - 180.0 * scale, from.1)) && near(cursor(), (from.0 - 90.0 * scale, from.1));
    t.check("A moves the anchor", ok, format!("{from:?} -> {far:?}, back to {:?}", cursor()));
    t.trigger(SDL_GAMEPAD_AXIS_LEFT_TRIGGER, 0.0);
    t.run(100);

    // B on a stretched band: the pointer stays, though LT and the stick are still held
    t.trigger(SDL_GAMEPAD_AXIS_LEFT_TRIGGER, 1.0);
    t.run(60);
    t.left(-1.0, 0.0);
    t.run(400);
    let placed = cursor();
    t.tap(SDL_GAMEPAD_BUTTON_EAST);
    t.run(300);
    // LT does nothing now, and the pointer has its blue ring
    for v in [0.0, 1.0, 0.0] {
        t.trigger(SDL_GAMEPAD_AXIS_LEFT_TRIGGER, v);
        t.run(200);
    }
    let ok = near(cursor(), placed) && matches!(t.app.core.view(), View::Frozen { .. });
    t.check("B cancels the hook and freezes the stick", ok, format!("{placed:?} -> {:?}", cursor()));
    t.tap(SDL_GAMEPAD_BUTTON_EAST);
    t.run(100);
    let ok = cursor().0 < placed.0 - 60.0 && t.app.core.view() == View::Hidden;
    t.check("B again gives the stick back", ok, format!("{:?}", cursor()));
    t.left(0.0, 0.0);
    t.run(100);

    // LT in the middle of a fast move, twice, without letting the stick rest in between
    for (turn, way) in [("up", -1.0), ("then down", 1.0)] {
        t.left(0.0, way);
        t.run(60);
        t.trigger(SDL_GAMEPAD_AXIS_LEFT_TRIGGER, 1.0);
        t.run(16);
        let View::Hook { anchor } = t.app.core.view() else {
            t.check("hook during a fast move", false, format!("{turn}: no hook"));
            break;
        };
        t.run(400);
        let ok = near(cursor(), (anchor.0, anchor.1 + way * 90.0 * scale));
        t.check("hook during a fast move", ok, format!("{turn}: {anchor:?} -> {:?}", cursor()));
        t.trigger(SDL_GAMEPAD_AXIS_LEFT_TRIGGER, 0.0);
        t.left(0.0, 0.0);
        t.run(50);
    }
    t.left(0.0, 0.0);
    t.run(100);

    // typing goes to a window of our own, and only if it really has the focus
    let other = unsafe {
        let w = SDL_CreateWindow(c"another window".as_ptr(), 420, 120, SDL_WindowFlags(0));
        SDL_SetWindowPosition(w, screen.x + 80, screen.y + 80);
        SDL_RaiseWindow(w);
        w
    };
    t.run(500);
    let window = unsafe {
        let w = SDL_CreateWindow(c"mormiController self-test".as_ptr(), 420, 120, SDL_WINDOW_RESIZABLE);
        SDL_StartTextInput(w);
        SDL_RaiseWindow(w);
        w
    };
    t.run(700);
    // macOS gives a raised window the focus without making its program the active one, and the
    // keys would go to another program. A click settles it.
    unsafe {
        let (mut x, mut y) = (0, 0);
        SDL_GetWindowPosition(window, &mut x, &mut y);
        t.app.out.send(&crate::core::Action::MoveTo(x as f32 + 210.0, y as f32 + 60.0));
    }
    t.run(100);
    t.trigger(SDL_GAMEPAD_AXIS_RIGHT_TRIGGER, 1.0);
    t.run(100);
    t.trigger(SDL_GAMEPAD_AXIS_RIGHT_TRIGGER, 0.0);
    t.run(500);
    let focus = |w| {
        let front = platform::front().is_some_and(|f| f.pid == std::process::id());
        front && unsafe { SDL_GetKeyboardFocus() == w }
    };
    if focus(window) {
        t.tap(SDL_GAMEPAD_BUTTON_LEFT_STICK);
        t.check("keyboard opens", matches!(t.app.core.view(), View::Keyboard { .. }), format!("{:?}", t.app.core.view()));
        t.check("typing window keeps the focus", focus(window), String::new());
        // H i, space, ő: (stick, button, LT, RB)
        let d = 0.7;
        let right = SDL_GAMEPAD_BUTTON_EAST;
        t.trigger(SDL_GAMEPAD_AXIS_LEFT_TRIGGER, 1.0);
        t.left(d, -d);
        t.run(80);
        t.tap(SDL_GAMEPAD_BUTTON_SOUTH);
        t.trigger(SDL_GAMEPAD_AXIS_LEFT_TRIGGER, 0.0);
        t.left(1.0, 0.0);
        t.run(80);
        t.tap(SDL_GAMEPAD_BUTTON_WEST);
        t.trigger(SDL_GAMEPAD_AXIS_RIGHT_TRIGGER, 1.0);
        t.run(80);
        t.trigger(SDL_GAMEPAD_AXIS_RIGHT_TRIGGER, 0.0);
        t.button(SDL_GAMEPAD_BUTTON_RIGHT_SHOULDER, true);
        t.left(d, -d);
        t.run(80);
        debug_assert_eq!(group_at((d, -d)), Some(1));
        t.tap(SDL_GAMEPAD_BUTTON_NORTH);
        t.run(1500); // time to look at it
        t.button(SDL_GAMEPAD_BUTTON_RIGHT_SHOULDER, false);
        t.left(0.0, 0.0);
        t.run(200);
        let typed = t.app.typed.clone();
        t.check("text arrives", typed == "Hi ő", format!("{typed:?}"));
        t.tap(right);
        t.check("keyboard closes", t.app.core.view() == View::Hidden, String::new());
    } else {
        println!("skip typing: the test window did not get the focus");
    }

    // arrow keys stay down, from the D-pad and from the right stick
    if focus(window) {
        let count = |t: &Test, key: SDL_Keycode| {
            let downs = t.app.keys.iter().filter(|(k, _)| *k == key.0).count();
            (downs, t.app.keys_up.iter().filter(|k| **k == key.0).count())
        };
        t.app.keys.clear();
        t.app.keys_up.clear();
        t.button(SDL_GAMEPAD_BUTTON_DPAD_DOWN, true);
        t.run(1100);
        let held = count(&t, SDLK_DOWN);
        t.button(SDL_GAMEPAD_BUTTON_DPAD_DOWN, false);
        t.run(100);
        let ok = held.0 > 3 && held.1 <= 1 && t.app.keys_up.last() == Some(&SDLK_DOWN.0);
        // X11 reports repeats as up and down pairs, SDL joins them again
        t.check("D-pad holds the arrow key", ok, format!("{held:?} -> {:?}", count(&t, SDLK_DOWN)));
        t.tap(SDL_GAMEPAD_BUTTON_RIGHT_STICK);
        t.axis(SDL_GAMEPAD_AXIS_RIGHTX, 0.8);
        t.axis(SDL_GAMEPAD_AXIS_RIGHTY, -0.8);
        t.run(300);
        let held = (count(&t, SDLK_UP), count(&t, SDLK_RIGHT));
        t.axis(SDL_GAMEPAD_AXIS_RIGHTX, 0.0);
        t.axis(SDL_GAMEPAD_AXIS_RIGHTY, 0.0);
        t.run(100);
        let ok = held == ((1, 0), (1, 0)) && count(&t, SDLK_UP).1 == 1 && count(&t, SDLK_RIGHT).1 == 1;
        t.check("right stick holds two arrow keys", ok, format!("{held:?}"));
        // the same by dragging; the pointer is in the test window
        t.tap(SDL_GAMEPAD_BUTTON_RIGHT_STICK);
        let mut place = (0, 0);
        unsafe { SDL_GetWindowPosition(window, &mut place.0, &mut place.1) };
        let start = (place.0 as f32 + 300.0, place.1 as f32 + 60.0);
        t.app.out.send(&Action::MoveTo(start.0, start.1));
        t.run(100);
        t.app.middle.clear();
        t.axis(SDL_GAMEPAD_AXIS_RIGHTX, 1.0);
        t.run(150);
        let there = cursor();
        t.axis(SDL_GAMEPAD_AXIS_RIGHTX, 0.0);
        t.run(150);
        let ok = there.0 < start.0 - 40.0 && near(cursor(), start) && t.app.middle == [true, false];
        let detail = format!("{start:?} -> {there:?} -> {:?}, {:?}", cursor(), t.app.middle);
        t.check("right stick drags with the middle button", ok, detail);
        t.tap(SDL_GAMEPAD_BUTTON_RIGHT_STICK);
        t.check("right stick scrolls again", t.app.core.stick() == Stick::Scroll, String::new());
    }

    // each program keeps its own choice
    {
        let front = |pid, name: &str| {
            let front = Front { pid, path: Some(name.into()), fullscreen: false, pad_open: None };
            Some((front, Traits::default(), Verdict::Active))
        };
        let seen = std::sync::Arc::new(std::sync::Mutex::new(front(1, "Game.exe")));
        t.app.seen = Some(seen.clone());
        t.run(50);
        t.app.core.set_stick(Stick::Arrows);
        t.app.sticks.insert("game.exe".into(), Stick::Arrows);
        let mut found = Vec::new();
        for (pid, name) in [(2, "editor.exe"), (3, "GAME.exe")] {
            *seen.lock().unwrap() = front(pid, name);
            t.run(50);
            found.push(t.app.core.stick());
        }
        t.app.seen = None;
        t.app.program = None;
        t.app.core.set_stick(Stick::Scroll);
        let ok = found == [Stick::Scroll, Stick::Arrows];
        t.check("right stick is remembered per program", ok, format!("{found:?}"));
    }

    // the shortcut roster
    if focus(window) {
        let d = std::f32::consts::FRAC_1_SQRT_2;
        let (x, y, b) = (SDL_GAMEPAD_BUTTON_WEST, SDL_GAMEPAD_BUTTON_NORTH, SDL_GAMEPAD_BUTTON_EAST);
        let main = if cfg!(target_os = "macos") { SDL_KMOD_GUI } else { SDL_KMOD_CTRL };
        let has = |t: &Test, key: SDL_Keycode, with: SDL_Keymod| {
            t.app.keys.iter().any(|(k, m)| *k == key.0 && (with.0 == 0 || m & with.0 != 0))
        };
        t.app.keys.clear();
        t.app.typed.clear();
        t.choose((1.0, 0.0), x);
        t.run(200);
        let keys = format!("{:x?}", t.app.keys);
        t.check("roster: F5", has(&t, SDLK_F5, SDL_KMOD_NONE), keys);
        // the clipboard keys are in the second roster, under a trigger
        t.trigger(SDL_GAMEPAD_AXIS_RIGHT_TRIGGER, 1.0);
        t.choose((1.0, 0.0), y);
        t.trigger(SDL_GAMEPAD_AXIS_RIGHT_TRIGGER, 0.0);
        t.run(200);
        let ok = has(&t, SDLK_C, main) && t.app.typed.is_empty();
        let keys = format!("{:x?}", t.app.keys);
        t.check("roster: copy", ok, keys);
        t.app.keys.clear();
        t.choose((-1.0, 0.0), x); // Insert
        t.trigger(SDL_GAMEPAD_AXIS_RIGHT_TRIGGER, 1.0);
        t.choose((-d, d), b); // ]
        t.trigger(SDL_GAMEPAD_AXIS_RIGHT_TRIGGER, 0.0);
        t.run(200);
        let ok = has(&t, SDLK_INSERT, SDL_KMOD_NONE) && t.app.typed == "]";
        let detail = format!("{:x?}, typed {:?}", t.app.keys, t.app.typed);
        t.check("roster: Insert, and ] from the second one", ok, detail);
        t.app.typed.clear();
        // Ctrl for one key: the first d is a shortcut, the second is text
        t.app.keys.clear();
        t.choose((0.0, 1.0), x);
        t.run(900); // time to look at the message
        t.tap(SDL_GAMEPAD_BUTTON_LEFT_STICK);
        t.left(0.0, -1.0);
        t.run(80);
        for _ in 0..2 {
            t.tap(SDL_GAMEPAD_BUTTON_SOUTH);
            t.run(150);
        }
        t.left(0.0, 0.0);
        t.tap(SDL_GAMEPAD_BUTTON_LEFT_STICK);
        let ok = has(&t, SDLK_D, SDL_KMOD_CTRL) && t.app.typed == "d";
        let detail = format!("{:x?}, typed {:?}", t.app.keys, t.app.typed);
        t.check("roster: Ctrl until the next key", ok, detail);
        let size = || {
            let (mut w, mut h) = (0, 0);
            unsafe { SDL_GetWindowSize(window, &mut w, &mut h) };
            (w, h)
        };
        let small = size();
        t.choose((0.0, -1.0), y);
        t.run(900);
        let big = size();
        t.choose((0.0, -1.0), y);
        t.run(900);
        let ok = big.0 > small.0 + 200 && big.1 > small.1 + 200 && size() == small;
        t.check("roster: maximize and back", ok, format!("{small:?} -> {big:?} -> {:?}", size()));
        t.choose((0.0, -1.0), b);
        t.run(300);
        let closed = t.app.closed;
        t.check("roster: close", closed == 1, format!("{closed} requests"));
        // time to look at the roster itself
        t.button(SDL_GAMEPAD_BUTTON_LEFT_SHOULDER, true);
        t.left(-d, d);
        t.run(1000);
        t.trigger(SDL_GAMEPAD_AXIS_RIGHT_TRIGGER, 1.0);
        t.run(1000); // and at the second one
        t.trigger(SDL_GAMEPAD_AXIS_RIGHT_TRIGGER, 0.0);
        t.button(SDL_GAMEPAD_BUTTON_LEFT_SHOULDER, false);
        t.run(700); // and at the blue ring
        t.left(0.0, 0.0);
        t.run(100);
    }

    // the window switcher: Back opens it, Back again goes to the other window, B cancels
    if focus(window) {
        // a Mac switches between programs, not windows
        #[cfg(target_os = "macos")]
        let away = |_| !platform::is_active();
        #[cfg(not(target_os = "macos"))]
        let away = |w| unsafe { SDL_GetKeyboardFocus() == w };
        let back = SDL_GAMEPAD_BUTTON_BACK;
        t.tap(back);
        t.run(700);
        t.tap(SDL_GAMEPAD_BUTTON_EAST);
        t.run(700);
        t.check("B cancels the switcher", focus(window), String::new());
        t.tap(back);
        t.run(1400); // time to look at it
        let front = platform::front();
        t.tap(back);
        t.run(700);
        t.check("Back switches to the other window", away(other), format!("while open: {front:?}"));
        #[cfg(not(target_os = "macos"))]
        {
            t.tap(back);
            t.run(500);
            t.tap(SDL_GAMEPAD_BUTTON_SOUTH);
            t.run(700);
            t.check("A picks a window", focus(window), String::new());
        }
        #[cfg(windows)]
        {
            t.tap(back);
            t.run(500);
            t.tap(SDL_GAMEPAD_BUTTON_DPAD_RIGHT);
            t.run(200);
            t.tap(back);
            t.run(700);
            let front = platform::front().is_some_and(|f| f.pid != std::process::id());
            t.check("the D-pad moves on to the third window", front, String::new());
            let alt = platform::alt_is_down();
            t.check("Alt is not stuck", !alt, String::new());
        }
    } else {
        println!("skip the switcher: the test window did not get the focus");
    }

    #[cfg(windows)]
    {
        platform::press_start();
        t.run(2500);
        t.tap(SDL_GAMEPAD_BUTTON_LEFT_STICK);
        t.left(0.0, -1.0);
        t.run(1500); // time to look at it
        let menu = platform::panel();
        let place = t.app.overlay.keyboard_place();
        let clear = menu.is_some_and(|m| place.x >= m.x + m.w || place.x + place.w <= m.x);
        let show = |r: SDL_Rect| format!("{},{} {}x{}", r.x, r.y, r.w, r.h);
        let detail = format!("menu {:?}, keyboard {}", menu.map(show), show(place));
        t.check("keyboard is beside the Start menu", clear, detail);
        t.left(0.0, 0.0);
        t.run(100);
        t.tap(SDL_GAMEPAD_BUTTON_LEFT_STICK);
        platform::press_start();
        t.run(700);
    }

    // with a menu of ours open, the stick still moves the pointer and B closes the menu
    #[cfg(not(target_os = "linux"))]
    {
        #[cfg(windows)]
        let _tray = crate::tray::Tray::new();
        t.app.out.send(&crate::core::Action::MoveTo(middle.0, middle.1));
        t.run(300);
        let closed = Arc::new(AtomicBool::new(false));
        let seen = closed.clone();
        let stick = t.stick as usize;
        // the main thread is inside the menu, so another one plays the user
        let user = std::thread::spawn(move || {
            let stick = stick as *mut SDL_Joystick;
            let wait = |ms| std::thread::sleep(Duration::from_millis(ms));
            wait(700);
            let was_open = !seen.load(Ordering::Relaxed);
            let before = cursor();
            unsafe { SDL_SetJoystickVirtualAxis(stick, SDL_GAMEPAD_AXIS_LEFTX.0, -26000) };
            wait(300);
            unsafe { SDL_SetJoystickVirtualAxis(stick, SDL_GAMEPAD_AXIS_LEFTX.0, 0) };
            wait(100);
            let after = cursor();
            for down in [true, false] {
                unsafe { SDL_SetJoystickVirtualButton(stick, SDL_GAMEPAD_BUTTON_EAST.0, down) };
                wait(300);
            }
            let by_b = seen.load(Ordering::Relaxed);
            while !seen.load(Ordering::Relaxed) {
                // or the test would hang here
                if let Ok(mut out) = platform::Output::new() {
                    out.send(&crate::core::Action::Tap(crate::core::Key::Escape));
                }
                wait(300);
            }
            (was_open, before, after, by_b)
        });
        t.app.pumped(platform::open_test_menu);
        t.run(200);
        closed.store(true, Ordering::Relaxed);
        if let Ok((was_open, before, after, by_b)) = user.join() {
            let ok = was_open && before.0 - after.0 > 60.0;
            t.check("stick works while a menu is open", ok, format!("open {was_open}, {before:?} -> {after:?}"));
            t.check("B closes the menu", was_open && by_b, String::new());
        }
        t.run(200);
    }

    // Back + Start pauses, and the pointer then stays put
    let combo = |t: &mut Test| {
        t.button(SDL_GAMEPAD_BUTTON_BACK, true);
        t.button(SDL_GAMEPAD_BUTTON_START, true);
        t.run(100);
        t.button(SDL_GAMEPAD_BUTTON_BACK, false);
        t.button(SDL_GAMEPAD_BUTTON_START, false);
        t.run(100);
    };
    combo(&mut t);
    let before = cursor();
    t.left(1.0, 0.0);
    t.run(300);
    t.left(0.0, 0.0);
    t.run(700); // time to look at the message
    t.check("paused", near(cursor(), before), format!("{before:?} -> {:?}", cursor()));
    combo(&mut t);
    t.check("resumed", t.app.pause_reason().is_none(), String::new());

    t.app.out.send(&crate::core::Action::MoveTo(start.0, start.1));
    unsafe {
        SDL_DestroyWindow(window);
        SDL_DestroyWindow(other);
    }
    match t.failed {
        0 => Ok(()),
        n => Err(format!("{n} checks failed")),
    }
}
