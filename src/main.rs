#![cfg_attr(windows, windows_subsystem = "windows")]

mod config;
mod core;
mod detect;
mod input;
mod overlay;
mod platform;
mod selftest;
mod tray;
mod update;

use crate::core::{Action, Core, Pad, Settings, Stick, View, btn, mod_names};
use detect::{Front, Inspector, Traits, Verdict};
use sdl3_sys::everything::*;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub fn sdl_error(what: &str) -> String {
    let text = unsafe { std::ffi::CStr::from_ptr(SDL_GetError()) };
    format!("{what}: {}", text.to_string_lossy())
}

type Seen = Arc<Mutex<Option<(Front, Traits, Verdict)>>>;

/// Looks at the program in front twice a second, on its own thread: reading a big program
/// from disk the first time must not hold up the pointer.
fn watch_front() -> Seen {
    let seen = Seen::default();
    let to = seen.clone();
    std::thread::spawn(move || {
        let mut inspector = Inspector::default();
        loop {
            let now = platform::front().map(|front| {
                let traits = inspector.traits(&front);
                let own = front.pid == std::process::id();
                let verdict = if own { Verdict::Active } else { detect::decide(&front, &traits) };
                (front, traits, verdict)
            });
            if let Ok(mut to) = to.lock() {
                *to = now;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
    seen
}

pub struct App {
    core: Core,
    pad: input::Controller,
    out: platform::Output,
    overlay: overlay::Overlay,
    seen: Option<Seen>,
    /// Paused by hand.
    paused: bool,
    /// Back + Start during an automatic pause: stay active while this program is in front.
    override_pid: Option<u32>,
    active: bool,
    /// The system was told to leave the controller to us.
    owned: bool,
    combo: bool,
    settings: Settings,
    /// What the right stick does in which program, and the program in front.
    sticks: config::Sticks,
    program: Option<(u32, String)>,
    /// What the user has just switched, shown for a moment.
    news: Option<(&'static str, Instant)>,
    last: Instant,
    quit: bool,
    /// Text that arrived in our own window (self-test only).
    typed: String,
    /// Keys that arrived there, with the modifiers, and requests to close it.
    keys: Vec<(u32, u16)>,
    /// Keys let go of there, and what the middle button did.
    keys_up: Vec<u32>,
    middle: Vec<bool>,
    closed: u32,
}

/// The app, but only while it waits for the system in `App::pumped`.
static WAITING: AtomicPtr<App> = AtomicPtr::new(null_mut());

/// While a menu of ours is open (the tray's), the system does not return from handling events
/// until it is closed. The platform calls this in the meantime, on the main thread.
fn while_menu_open() {
    let app = WAITING.swap(null_mut(), Ordering::Relaxed);
    if !app.is_null() {
        // `pumped` made this pointer and does not touch the app until the system returns
        unsafe {
            SDL_UpdateGamepads();
            (*app).step();
        }
        WAITING.store(app, Ordering::Relaxed);
    }
}

impl App {
    /// `watch`: pause by itself when a game is in front.
    fn new(watch: bool) -> Result<Self, String> {
        unsafe {
            for (name, value) in [
                (c"SDL_JOYSTICK_ALLOW_BACKGROUND_EVENTS", c"1"),
                (c"SDL_MAC_BACKGROUND_APP", c"1"),
                (c"SDL_WINDOW_ACTIVATE_WHEN_SHOWN", c"0"),
                (c"SDL_WINDOW_ACTIVATE_WHEN_RAISED", c"1"),
                (c"SDL_QUIT_ON_LAST_WINDOW_CLOSE", c"0"),
                (c"SDL_VIDEO_ALLOW_SCREENSAVER", c"1"),
            ] {
                SDL_SetHint(name.as_ptr(), value.as_ptr());
            }
            #[cfg(target_os = "linux")]
            SDL_SetHint(c"SDL_VIDEO_DRIVER".as_ptr(), c"x11".as_ptr());
            if !SDL_Init(SDL_INIT_VIDEO | SDL_INIT_GAMEPAD) {
                return Err(sdl_error("SDL"));
            }
        }
        platform::init_app();
        platform::init_menus(while_menu_open);
        Ok(Self {
            core: Core::default(),
            pad: input::Controller::none(),
            out: platform::Output::new()?,
            overlay: overlay::Overlay::new()?,
            seen: watch.then(watch_front),
            paused: false,
            override_pid: None,
            active: true,
            owned: false,
            combo: false,
            settings: Settings::default(),
            sticks: config::Sticks::new(),
            program: None,
            news: None,
            last: Instant::now(),
            quit: false,
            typed: String::new(),
            keys: Vec::new(),
            keys_up: Vec::new(),
            middle: Vec::new(),
            closed: 0,
        })
    }

    fn event(&mut self, e: &SDL_Event) {
        unsafe {
            let kind = SDL_EventType(e.r#type);
            if kind == SDL_EVENT_QUIT {
                self.quit = true;
            } else if kind == SDL_EVENT_GAMEPAD_ADDED {
                self.pad.open(e.gdevice.which);
            } else if kind == SDL_EVENT_GAMEPAD_REMOVED {
                if self.pad.removed(e.gdevice.which) {
                    self.let_go(&Pad::default());
                }
            } else if kind == SDL_EVENT_KEY_DOWN {
                self.keys.push((e.key.key.0, e.key.r#mod.0));
            } else if kind == SDL_EVENT_KEY_UP {
                self.keys_up.push(e.key.key.0);
            } else if kind == SDL_EVENT_MOUSE_BUTTON_DOWN || kind == SDL_EVENT_MOUSE_BUTTON_UP {
                if i32::from(e.button.button) == 2 {
                    self.middle.push(kind == SDL_EVENT_MOUSE_BUTTON_DOWN);
                }
            } else if kind == SDL_EVENT_WINDOW_CLOSE_REQUESTED {
                self.closed += 1;
            } else if kind == SDL_EVENT_TEXT_INPUT {
                let text = std::ffi::CStr::from_ptr(e.text.text);
                self.typed.push_str(&text.to_string_lossy());
            }
        }
    }

    fn let_go(&mut self, pad: &Pad) {
        for action in self.core.release(pad) {
            self.out.send(&action);
        }
    }

    /// Why nothing happens now, if so.
    fn pause_reason(&self) -> Option<String> {
        if self.paused {
            return Some("paused".into());
        }
        let seen = self.seen.as_ref()?.lock().ok()?;
        match seen.as_ref()? {
            (front, _, Verdict::Pause(why)) if self.override_pid != Some(front.pid) => {
                let name = front.path.as_ref().and_then(|p| p.file_stem());
                let name = name.map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                Some(format!("paused for {name}: {why}"))
            }
            _ => None,
        }
    }

    fn toggle(&mut self) {
        if self.pause_reason().is_none() {
            self.paused = true;
        } else {
            self.paused = false;
            let seen = self.seen.as_ref().and_then(|s| s.lock().ok()?.clone());
            self.override_pid = seen.map(|(front, ..)| front.pid);
        }
        let on = self.pause_reason().is_none();
        self.news = Some((if on { "mormiController is ON" } else { "mormiController is OFF" }, Instant::now()));
    }

    fn configure(&mut self, settings: Settings) {
        self.settings = settings;
        self.core.configure(settings);
    }

    /// Another program came to the front: the right stick does what was chosen there.
    fn follow_program(&mut self) {
        let front = self.seen.as_ref().and_then(|s| {
            let seen = s.lock().ok()?;
            let front = &seen.as_ref()?.0;
            if self.program.as_ref().is_some_and(|p| p.0 == front.pid) {
                return None;
            }
            let name = front.path.as_ref()?.file_name()?.to_string_lossy().to_lowercase();
            Some((front.pid, name))
        });
        if let Some(program) = front {
            self.core.set_stick(self.sticks.get(&program.1).copied().unwrap_or_default());
            self.program = Some(program);
        }
    }

    /// The right stick was clicked.
    fn stick_changed(&mut self) {
        let stick = self.core.stick();
        let text = match stick {
            Stick::Scroll => "Right stick: scroll",
            Stick::Arrows => "Right stick: arrow keys",
            Stick::Drag => "Right stick: drag the view",
        };
        self.news = Some((text, Instant::now()));
        if let Some((_, name)) = &self.program {
            self.sticks.insert(name.clone(), stick);
            config::save(&self.settings, &self.sticks);
        }
    }

    /// The line in the corner: news first, then modifiers that wait for a key.
    fn message(&mut self) -> Option<String> {
        if let Some((text, since)) = self.news {
            if since.elapsed() < Duration::from_millis(1800) {
                return Some(text.into());
            }
            self.news = None;
        }
        let (once, locked) = self.core.modifiers();
        let mut parts = Vec::new();
        if once != 0 {
            parts.push(format!("{} + next key", mod_names(once)));
        }
        if locked != 0 {
            parts.push(format!("{} held", mod_names(locked)));
        }
        (!parts.is_empty()).then(|| parts.join(", "))
    }

    /// Runs `f`, which may open a menu: `while_menu_open` keeps the controller working then.
    fn pumped<T>(&mut self, f: impl FnOnce() -> T) -> T {
        WAITING.store(self, Ordering::Relaxed);
        let result = f();
        WAITING.store(null_mut(), Ordering::Relaxed);
        result
    }

    /// Waits for something to happen, then handles it.
    fn tick(&mut self) {
        let pad = self.pad.read();
        let moving = pad.ls.0.hypot(pad.ls.1) > 0.1 || pad.rs.0.hypot(pad.rs.1) > 0.1;
        let busy = moving || pad.buttons != 0 || pad.lt > 0.1 || pad.rt > 0.1;
        // SDL looks for controller news while it waits, so a resting pad costs little
        let wait = if busy && self.active { 7 } else if self.pad.connected() { 40 } else { 250 };
        unsafe {
            let mut e: SDL_Event = std::mem::zeroed();
            // moving a stick makes events all the time: wait for the clock, not for them
            if wait == 7 {
                SDL_Delay(wait as u32);
            } else if self.pumped(|| SDL_WaitEventTimeout(&mut e, wait)) {
                self.event(&e);
            }
            while self.pumped(|| SDL_PollEvent(&mut e)) {
                self.event(&e);
            }
        }
        self.step();
    }

    /// Reads the controller and does what it says.
    fn step(&mut self) {
        // after a rest, the first step must not cover the whole rest
        let dt = self.last.elapsed().as_secs_f32().min(0.02);
        self.last = Instant::now();

        let pad = self.pad.read();
        let both = btn::BACK | if self.settings.other_combo { btn::RS } else { btn::START };
        let combo = pad.buttons & both == both;
        if combo && !self.combo {
            self.toggle();
        }
        self.combo = combo;

        let active = self.pause_reason().is_none();
        if active != self.active {
            self.active = active;
            self.let_go(&pad);
        }
        let own = active && self.pad.connected();
        if own != self.owned {
            self.owned = own;
            platform::own_controller(own);
        }
        let mut cursor = (0.0, 0.0);
        unsafe { SDL_GetGlobalMouseState(&mut cursor.0, &mut cursor.1) };
        let (screen, scale) = display_at(cursor);
        if self.active && self.pad.connected() {
            self.follow_program();
            let stick = self.core.stick();
            let actions = self.core.step(&pad, dt, cursor, scale);
            if self.core.stick() != stick {
                self.stick_changed();
            }
            for action in actions {
                let action = match action {
                    Action::MoveTo(x, y) => {
                        let inside = keep_on_screen((x, y));
                        if inside != (x, y) {
                            self.core.clamped(inside);
                        }
                        Action::MoveTo(inside.0, inside.1)
                    }
                    other => other,
                };
                self.out.send(&action);
            }
        }
        let view = if self.active { self.core.view() } else { View::Hidden };
        self.overlay.update(view, screen, scale);
        let message = self.message();
        self.overlay.message(message, cursor, scale);
    }
}

fn displays() -> Vec<(SDL_DisplayID, SDL_Rect)> {
    unsafe {
        let mut count = 0;
        let ids = SDL_GetDisplays(&mut count);
        let mut all = Vec::new();
        for i in 0..count as usize {
            let mut r = SDL_Rect::default();
            if SDL_GetDisplayBounds(*ids.add(i), &mut r) {
                all.push((*ids.add(i), r));
            }
        }
        SDL_free(ids.cast());
        all
    }
}

fn clamp_to(r: &SDL_Rect, p: (f32, f32)) -> (f32, f32) {
    let limit = |v: f32, start: i32, len: i32| v.clamp(start as f32, (start + len - 1) as f32 + 0.99);
    (limit(p.0, r.x, r.w), limit(p.1, r.y, r.h))
}

/// The nearest place that is on a display.
fn keep_on_screen(p: (f32, f32)) -> (f32, f32) {
    let far = |q: &(f32, f32)| (q.0 - p.0).hypot(q.1 - p.1);
    let places = displays().into_iter().map(|(_, r)| clamp_to(&r, p));
    places.min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or(p)
}

fn display_at(p: (f32, f32)) -> (SDL_Rect, f32) {
    let all = displays();
    let found = all.iter().find(|(_, r)| clamp_to(r, p) == p).or(all.first());
    match found {
        Some((id, r)) => (*r, unsafe { SDL_GetDisplayContentScale(*id) }.max(1.0)),
        None => (SDL_Rect { x: 0, y: 0, w: 1920, h: 1080 }, 1.0),
    }
}

/// Started by hand from an installed copy: hand over to the scheduled task, which has the
/// rights to control administrator windows.
fn start() -> Result<(), String> {
    if platform::hand_over() { Ok(()) } else { run() }
}

/// Only one may run: two would both move the pointer. None when another one does.
fn only_one(path: &std::path::Path) -> Option<Option<std::fs::File>> {
    // Windows locks only what was opened for reading or writing: append is not enough
    let options = std::fs::File::options().read(true).write(true).create(true).truncate(false).open(path);
    let Ok(file) = options else { return Some(None) }; // cannot tell: better to run
    match file.try_lock() {
        Err(std::fs::TryLockError::WouldBlock) => None,
        _ => Some(Some(file)),
    }
}

fn run() -> Result<(), String> {
    let lock = std::env::temp_dir().join("mormicontroller.lock");
    let Some(_lock) = only_one(&lock) else { return Err("mormiController is already running".into()) };
    let mut app = App::new(true)?;
    let allowed = platform::allowed(true);
    let (settings, sticks) = config::load();
    app.configure(settings);
    app.sticks = sticks;
    let mut tray = tray::Tray::new();
    let updater = update::Updater::new();
    while !app.quit {
        app.tick();
        match tray.clicked() {
            Some(tray::Click::Pause) => app.toggle(),
            Some(tray::Click::Quit) => app.quit = true,
            Some(tray::Click::Settings(settings)) => {
                app.configure(settings);
                config::save(&settings, &app.sticks);
            }
            Some(tray::Click::Check) => updater.check(),
            Some(tray::Click::Update) => updater.update(),
            None => {}
        }
        let reason = app.pause_reason();
        let status = match &reason {
            Some(why) => why.clone(),
            None if !allowed && !platform::allowed(false) => "needs the Accessibility permission".into(),
            None => app.pad.describe(),
        };
        tray.show(&status, reason.is_some());
        tray.show_settings(app.settings);
        tray.show_update(&updater.state());
    }
    app.let_go(&Pad::default());
    Ok(())
}

/// Prints what the detection sees, without controlling anything.
fn probe(once: bool) -> Result<(), String> {
    let mut inspector = Inspector::default();
    let mut last = None;
    loop {
        let front = platform::front();
        if last.as_ref() != Some(&front) {
            match &front {
                None => println!("nothing in front"),
                Some(f) => {
                    let start = Instant::now();
                    let traits = inspector.traits(f);
                    println!("{f:?}\n  {traits:?}\n  => {:?} ({:?})", detect::decide(f, &traits), start.elapsed());
                }
            }
            last = Some(front);
        }
        if once {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// Looks at program files given on the command line.
fn inspect(paths: &[String]) {
    for p in paths {
        let start = Instant::now();
        let traits = detect::inspect(std::path::Path::new(p));
        println!("{p}\n  {traits:?} ({:?})", start.elapsed());
    }
}

/// Writes the overlay pictures and the icon to a folder.
fn render(dir: &str) -> Result<(), String> {
    let save = |map: tiny_skia::Pixmap, name: &str| {
        map.save_png(format!("{dir}/{name}")).map_err(|e| e.to_string())
    };
    save(overlay::keyboard(None, false, false, false, 1.0), "keyboard.png")?;
    save(overlay::keyboard(Some(1), true, false, false, 1.0), "keyboard-shift.png")?;
    save(overlay::keyboard(Some(0), false, true, false, 1.0), "keyboard-symbols.png")?;
    save(overlay::roster(Some(4), 1, 2, false, 1.0), "roster.png")?;
    save(overlay::roster(None, 0, 0, true, 1.0), "roster-more.png")?;
    save(overlay::roster(None, 0, 0, false, 1.0), "roster-rest.png")?;
    save(overlay::frozen(8.0), "frozen-large.png")?;
    save(overlay::message("mormiController is ON", 1.0), "message.png")?;
    save(overlay::hook(8.0), "hook-large.png")?;
    // an .ico file is a short header in front of a PNG
    let png = overlay::icon(256).encode_png().map_err(|e| e.to_string())?;
    let mut ico = vec![0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 1, 0, 32, 0];
    ico.extend((png.len() as u32).to_le_bytes());
    ico.extend(22u32.to_le_bytes());
    ico.extend(png);
    std::fs::write(format!("{dir}/mormicontroller.ico"), ico).map_err(|e| e.to_string())
}

const HELP: &str = "mormiController: use the computer with a game controller

  mormicontroller             run, with an icon in the tray
  mormicontroller probe       show how the program in front is judged (--once: a single time)
  mormicontroller inspect F…  the same for program files
  mormicontroller selftest    drive the real pointer with a virtual controller
  mormicontroller render DIR  write the overlay pictures
  mormicontroller --version";

fn main() {
    platform::attach_console();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        None => start(),
        Some("--from-task") => run(),
        Some("task") => {
            let keep = platform::login_start().unwrap_or(true);
            platform::register(match args.get(1).map(String::as_str) {
                Some("keep") => keep, // an update must not change what the user chose
                what => what == Some("login"),
            })
        }
        // for tests: what the update does once a version is chosen, or a setup file is there
        Some("install") => update::install(args.get(1).map_or("", String::as_str)),
        Some("run-setup") => platform::run_setup(args.get(1).map_or("", String::as_str).as_ref()).map(|_| {
            std::thread::sleep(Duration::from_secs(60)); // the setup stops us
        }),
        Some("probe") => probe(args.iter().any(|a| a == "--once")),
        Some("inspect") => {
            inspect(&args[1..]);
            Ok(())
        }
        Some("selftest") => selftest::run(),
        Some("render") => render(args.get(1).map_or(".", String::as_str)),
        Some("--version") => {
            println!("mormiController {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some(_) => {
            println!("{HELP}");
            Ok(())
        }
    };
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_one_runs() {
        let path = std::env::temp_dir().join(format!("mormicontroller-test-{}.lock", std::process::id()));
        let first = super::only_one(&path);
        assert!(matches!(first, Some(Some(_))));
        assert!(super::only_one(&path).is_none());
        drop(first);
        assert!(super::only_one(&path).is_some());
        let _ = std::fs::remove_file(path);
    }
}
