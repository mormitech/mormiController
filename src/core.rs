//! What the controller does, with no OS code: pad state in, actions out.

/// Buttons as bits of `Pad::buttons`.
pub mod btn {
    pub const A: u32 = 1;
    pub const B: u32 = 1 << 1;
    pub const X: u32 = 1 << 2;
    pub const Y: u32 = 1 << 3;
    pub const BACK: u32 = 1 << 4;
    pub const START: u32 = 1 << 5;
    pub const LS: u32 = 1 << 6;
    pub const LB: u32 = 1 << 7;
    pub const RB: u32 = 1 << 8;
    pub const UP: u32 = 1 << 9;
    pub const DOWN: u32 = 1 << 10;
    pub const LEFT: u32 = 1 << 11;
    pub const RIGHT: u32 = 1 << 12;
    pub const RS: u32 = 1 << 13;
}

/// Modifier keys as bits.
pub mod mods {
    pub const CTRL: u8 = 1;
    pub const SHIFT: u8 = 2;
    /// Option on a Mac.
    pub const ALT: u8 = 4;
    /// The Windows key, Command on a Mac.
    pub const SUPER: u8 = 8;
    /// The one that goes with C for copying.
    pub const MAIN: u8 = if cfg!(target_os = "macos") { SUPER } else { CTRL };
}

/// One reading of the controller. Sticks are -1..1 (y down), triggers 0..1, gyro in rad/s.
#[derive(Clone, Copy, Default, Debug)]
pub struct Pad {
    pub ls: (f32, f32),
    pub rs: (f32, f32),
    pub lt: f32,
    pub rt: f32,
    pub buttons: u32,
    /// x: pitch (up is positive), y: yaw (left is positive)
    pub gyro: (f32, f32),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mouse {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Enter,
    Escape,
    Backspace,
    Up,
    Down,
    Left,
    Right,
    Tab,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    /// F1 to F12
    F(u8),
    Space,
    Insert,
    CapsLock,
    NumLock,
    ScrollLock,
    Pause,
    PrintScreen,
    /// The context menu key.
    Menu,
    PlayPause,
    Stop,
    Previous,
    Next,
    Mute,
    VolumeUp,
    VolumeDown,
}

/// These go on while their roster button is held.
fn repeats(k: Key) -> bool {
    matches!(k, Key::Space | Key::Backspace | Key::Delete | Key::VolumeUp | Key::VolumeDown)
}

/// What can be done to the window in front.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WindowOp {
    Minimize,
    /// or back to its size
    Maximize,
    FullScreen,
    Close,
}

/// The user's choices, from the tray menu.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Settings {
    pub swap_triggers: bool,
    /// A clicks, and the trigger that did does what A did.
    pub swap_a: bool,
    /// Pause with Back + right stick click, for those whose Back + Start does something else.
    pub other_combo: bool,
}

/// What the right stick does. No single way moves the view in every program, so its click goes
/// through them, and the app remembers the choice for each program.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Stick {
    /// The wheel: documents, web pages, lists.
    #[default]
    Scroll,
    /// Held arrow keys: games, web maps.
    Arrows,
    /// Dragging with the middle button: 3D, drawing and map programs.
    Drag,
}

impl Stick {
    fn next(self) -> Self {
        match self {
            Stick::Scroll => Stick::Arrows,
            Stick::Arrows => Stick::Drag,
            Stick::Drag => Stick::Scroll,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    MoveTo(f32, f32),
    Button(Mouse, bool),
    /// Press and release at once. Text fields are happy with it; games look at what is down.
    Tap(Key),
    /// Hold a key or let go of it. Down again while it is down is a repeat, as keyboards do.
    Hold(Key, bool),
    Char(char),
    /// Wheel notches, fractions allowed; y up, x right.
    Scroll(f32, f32),
    /// The system's window switcher. True: hold Alt (Command on a Mac) and press Tab. False:
    /// let go of it, which goes to the chosen window.
    Switcher(bool),
    /// Hold or let go of modifier keys, around the keys and clicks they are for.
    Mods(u8, bool),
    Window(WindowOp),
}

/// What the overlay has to show.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum View {
    Hidden,
    Hook { anchor: (f32, f32) },
    Keyboard { group: Option<usize>, shift: bool, symbols: bool, swapped: bool },
    /// Shortcuts; `once` and `locked` are the modifiers that are on.
    Roster { group: Option<usize>, once: u8, locked: u8, more: bool },
    /// The stick is tilted but does nothing until it is let go.
    Frozen { at: (f32, f32) },
}

pub const GROUPS: usize = 8;
/// Clockwise from the top; four characters each, in the order of `FACE`.
const LETTERS: [&str; GROUPS] = ["abcd", "efgh", "ijkl", "mnop", "qrst", "uvwx", "yz,.", "?!'-"];
const SYMBOLS: [&str; GROUPS] = ["áéíó", "öőúü", "ű123", "4567", "890@", "#/:;", "()\"_", "+=&%"];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Item {
    Key(Key),
    /// A letter with modifiers
    Combo(char, u8),
    /// A character, typed
    Char(char),
    Mod(u8),
    Window(WindowOp),
}

const REDO: Item = if cfg!(target_os = "macos") {
    Item::Combo('z', mods::MAIN | mods::SHIFT)
} else {
    Item::Combo('y', mods::MAIN)
};
const ALT_NAME: &str = if cfg!(target_os = "macos") { "Opt" } else { "Alt" };
const SUPER_NAME: &str = if cfg!(target_os = "macos") {
    "Command"
} else if cfg!(windows) {
    "Windows"
} else {
    "Super"
};

/// The shortcut roster: clockwise from the top, in the order of `FACE` (left, top, right, bottom).
/// Long names have room at the top and at the bottom only.
pub const ROSTER: [[(&str, Item); 4]; GROUPS] = [
    [
        ("Min", Item::Window(WindowOp::Minimize)),
        ("Maximize", Item::Window(WindowOp::Maximize)),
        ("Close", Item::Window(WindowOp::Close)),
        ("Full screen", Item::Window(WindowOp::FullScreen)),
    ],
    [("F1", Item::Key(Key::F(1))), ("F2", Item::Key(Key::F(2))), ("F3", Item::Key(Key::F(3))), ("F4", Item::Key(Key::F(4)))],
    [("F5", Item::Key(Key::F(5))), ("F6", Item::Key(Key::F(6))), ("F7", Item::Key(Key::F(7))), ("F8", Item::Key(Key::F(8)))],
    [("F9", Item::Key(Key::F(9))), ("F10", Item::Key(Key::F(10))), ("F11", Item::Key(Key::F(11))), ("F12", Item::Key(Key::F(12)))],
    [
        ("Ctrl", Item::Mod(mods::CTRL)),
        ("Shift", Item::Mod(mods::SHIFT)),
        (ALT_NAME, Item::Mod(mods::ALT)),
        (SUPER_NAME, Item::Mod(mods::SUPER)),
    ],
    [
        ("Tab", Item::Key(Key::Tab)),
        ("Space", Item::Key(Key::Space)),
        ("Esc", Item::Key(Key::Escape)),
        ("Enter", Item::Key(Key::Enter)),
    ],
    [
        ("Ins", Item::Key(Key::Insert)),
        ("Backspace", Item::Key(Key::Backspace)),
        ("Del", Item::Key(Key::Delete)),
        ("Caps Lock", Item::Key(Key::CapsLock)),
    ],
    [
        ("Home", Item::Key(Key::Home)),
        ("Page up", Item::Key(Key::PageUp)),
        ("End", Item::Key(Key::End)),
        ("Page down", Item::Key(Key::PageDown)),
    ],
];

/// The second roster: LB with a trigger held. Media keys, editing shortcuts, the rest of the keys
/// and the characters that the keyboard does not have.
pub const MORE: [[(&str, Item); 4]; GROUPS] = [
    [
        ("Prev", Item::Key(Key::Previous)),
        ("Play / Pause", Item::Key(Key::PlayPause)),
        ("Next", Item::Key(Key::Next)),
        ("Stop", Item::Key(Key::Stop)),
    ],
    [
        ("Mute", Item::Key(Key::Mute)),
        ("Volume up", Item::Key(Key::VolumeUp)),
        ("Menu", Item::Key(Key::Menu)),
        ("Volume down", Item::Key(Key::VolumeDown)),
    ],
    [
        ("Cut", Item::Combo('x', mods::MAIN)),
        ("Copy", Item::Combo('c', mods::MAIN)),
        ("Undo", Item::Combo('z', mods::MAIN)),
        ("Paste", Item::Combo('v', mods::MAIN)),
    ],
    [("€", Item::Char('€')), ("Select all", Item::Combo('a', mods::MAIN)), ("`", Item::Char('`')), ("Redo", REDO)],
    [
        ("PrtSc", Item::Key(Key::PrintScreen)),
        ("Num Lock", Item::Key(Key::NumLock)),
        ("Pause", Item::Key(Key::Pause)),
        ("Scroll Lock", Item::Key(Key::ScrollLock)),
    ],
    [("[", Item::Char('[')), ("{", Item::Char('{')), ("]", Item::Char(']')), ("}", Item::Char('}'))],
    [("<", Item::Char('<')), ("\\", Item::Char('\\')), (">", Item::Char('>')), ("|", Item::Char('|'))],
    [("$", Item::Char('$')), ("^", Item::Char('^')), ("*", Item::Char('*')), ("~", Item::Char('~'))],
];

/// The names of the modifiers in `bits`.
pub fn mod_names(bits: u8) -> String {
    let names = ROSTER[4].iter().filter(|(_, i)| matches!(i, Item::Mod(m) if m & bits != 0));
    names.map(|(name, _)| *name).collect::<Vec<_>>().join(" + ")
}

/// Clockwise from the left, so a group reads like the buttons lie on the pad.
pub const FACE: [u32; 4] = [btn::X, btn::Y, btn::B, btn::A];

pub fn letter(group: usize, face: usize, shift: bool, symbols: bool) -> char {
    let set = if symbols { &SYMBOLS } else { &LETTERS };
    let c = set[group].chars().nth(face).unwrap_or(' ');
    if shift { c.to_uppercase().next().unwrap_or(c) } else { c }
}

/// The group a stick direction points at, or None near the centre.
pub fn group_at(stick: (f32, f32)) -> Option<usize> {
    if stick.0.hypot(stick.1) < 0.5 {
        return None;
    }
    let turn = stick.0.atan2(-stick.1).to_degrees().rem_euclid(360.0);
    Some(((turn + 22.5) / 45.0) as usize % GROUPS)
}

const DEADZONE: f32 = 0.15;
/// Counts as let go. Wider than the dead zone, for worn sticks that do not quite centre.
const REST: f32 = 0.25;
const POINTER_SPEED: f32 = 1500.0; // px/s at full tilt and 100% display scale
const SCROLL_SPEED: f32 = 18.0; // notches/s at full tilt
const DRAG_SPEED: f32 = 900.0; // px/s at full tilt
/// How far the pointer goes back to drag on when it has reached the edge of the screen.
const REGRAB: f32 = 400.0;
const GYRO_SPEED: f32 = 700.0; // px per radian
const PRESS: f32 = 0.35;
const RELEASE: f32 = 0.2;
const HOOK_LONG: f32 = 300.0; // band length at a light pull, 100% scale
const HOOK_SHORT: f32 = 90.0; // and at a full pull
const SPRING: f32 = 28.0; // how fast the band pulls, 1/s
const LOCK_DEGREES: f32 = 6.0;
/// Between the click or Esc and letting go of Alt: the switcher has to see them first.
const SWITCHER_CLOSE: f32 = 0.15;
/// A shorter press of LB with the keyboard open deletes; a longer one shows the roster.
const TAP: f32 = 0.2;
const REPEAT_DELAY: f32 = 0.4;
const REPEAT_EVERY: f32 = 0.045;

/// Removes the dead zone and eases the start: small tilts give fine control.
fn curve(v: (f32, f32), power: f32) -> (f32, f32) {
    let len = v.0.hypot(v.1);
    if len <= DEADZONE {
        return (0.0, 0.0);
    }
    let out = ((len.min(1.0) - DEADZONE) / (1.0 - DEADZONE)).powf(power);
    (v.0 / len * out, v.1 / len * out)
}

/// The arrow keys for a tilt, two of them on a diagonal. `was` are those that are down: they stay
/// a little longer, so that nothing flutters at the borders.
fn arrows_at(stick: (f32, f32), was: u32) -> u32 {
    let len = stick.0.hypot(stick.1);
    if len <= if was == 0 { PRESS } else { REST } {
        return 0;
    }
    let sides = [(btn::UP, -stick.1), (btn::DOWN, stick.1), (btn::LEFT, -stick.0), (btn::RIGHT, stick.0)];
    let on = |(bit, v): &(u32, f32)| v / len > if was & bit != 0 { 0.33 } else { 0.43 };
    sides.iter().filter(|s| on(s)).map(|s| s.0).sum()
}

/// Snaps a direction to the nearest 45 degrees when it is close to it.
fn axis_lock(v: (f32, f32)) -> (f32, f32) {
    let len = v.0.hypot(v.1);
    if len == 0.0 {
        return v;
    }
    let angle = v.1.atan2(v.0).to_degrees();
    let axis = (angle / 45.0).round() * 45.0;
    if (angle - axis).abs() > LOCK_DEGREES {
        return v;
    }
    // whole numbers for the straight axes, so that a locked line is exactly straight
    let (sin, cos) = axis.to_radians().sin_cos();
    let clean = |x: f32| if x.abs() < 1e-3 { 0.0 } else { x };
    (clean(cos) * len, clean(sin) * len)
}

struct Hook {
    anchor: (f32, f32),
    pos: (f32, f32),
    /// Deepest trigger pull so far. Letting go must not change the band length on the way up.
    depth: f32,
}

/// LB is held.
struct Roster {
    held: f32,
    /// The stick pointed at something or a trigger was pulled, so this is not a tap.
    used: bool,
    /// A trigger is held: the second roster.
    more: bool,
    /// The face button of a key that repeats, while it is held.
    again: Option<(u32, Key)>,
    repeat: Repeat,
}

#[derive(Default)]
struct Repeat {
    held: f32,
    next: f32,
}

impl Repeat {
    fn step(&mut self, down: bool, dt: f32) -> bool {
        if !down {
            *self = Repeat::default();
            return false;
        }
        let first = self.next == 0.0;
        self.held += dt;
        if first {
            self.next = REPEAT_DELAY;
            return true;
        }
        if self.held >= self.next {
            self.next = self.held + REPEAT_EVERY;
            return true;
        }
        false
    }
}

const ARROWS: [(u32, Key); 4] =
    [(btn::UP, Key::Up), (btn::DOWN, Key::Down), (btn::LEFT, Key::Left), (btn::RIGHT, Key::Right)];

#[derive(Default)]
pub struct Core {
    prev: u32,
    /// Exact pointer position, because the OS only keeps whole pixels.
    pos: Option<(f32, f32)>,
    hook: Option<Hook>,
    /// A hook ended with the stick still tilted: it moves nothing until it is let go.
    parked: bool,
    keyboard: bool,
    /// Back is down, and Start was not (both together pause).
    back_alone: bool,
    switcher: bool,
    /// The switcher closes when this has run out.
    closing: Option<f32>,
    settings: Settings,
    /// `settings` as applied to the pad in the last step (see `mapped`).
    map: (bool, bool),
    roster: Option<Roster>,
    /// Modifiers for the next key or click only, and until they are switched off.
    once: u8,
    locked: u8,
    /// Modifiers held down for a mouse button, and Ctrl for the wheel (zoom).
    mouse_mods: u8,
    wheel_ctrl: bool,
    stick: Stick,
    /// The right stick was clicked, and Back was not down (both together can pause).
    rs_alone: bool,
    /// Arrow keys that the right stick asks for, and all that are down.
    stick_keys: u32,
    keys: u32,
    /// Where the pointer was before the right stick began to drag, and whether the drag has
    /// reached the edge of the screen.
    grab: Option<(f32, f32)>,
    at_edge: bool,
    /// LT was pulled while the stick was frozen: the hook starts when the stick is let go.
    lt_waits: bool,
    /// X was pressed with the stick at rest and deletes.
    erasing: bool,
    lt_down: bool,
    rt_down: bool,
    held: Vec<Mouse>,
    repeat: [Repeat; 5],
    group: Option<usize>,
    shift: bool,
    symbols: bool,
}

impl Core {
    pub fn view(&self) -> View {
        if let Some(h) = &self.hook {
            View::Hook { anchor: h.anchor }
        } else if self.roster.as_ref().is_some_and(|r| r.used || r.held > TAP || !self.keyboard) {
            let more = self.roster.as_ref().is_some_and(|r| r.more);
            View::Roster { group: self.group, once: self.once, locked: self.locked, more }
        } else if self.keyboard && !self.switcher {
            View::Keyboard {
                group: self.group,
                shift: self.shift,
                symbols: self.symbols,
                swapped: self.settings.swap_triggers,
            }
        } else if let (true, Some(at)) = (self.parked, self.pos) {
            View::Frozen { at }
        } else {
            View::Hidden
        }
    }

    pub fn configure(&mut self, settings: Settings) {
        self.settings = settings;
    }

    pub fn stick(&self) -> Stick {
        self.stick
    }

    pub fn set_stick(&mut self, stick: Stick) {
        self.stick = stick;
    }

    /// Modifiers that wait for a key: for the next one only, and locked.
    pub fn modifiers(&self) -> (u8, u8) {
        (self.once, self.locked)
    }

    /// The pad as the settings want it. A stays what it is where it stands for a letter.
    fn mapped(&self, pad: &Pad, a_too: bool) -> Pad {
        let mut p = *pad;
        if self.settings.swap_triggers {
            (p.lt, p.rt) = (p.rt, p.lt);
        }
        if a_too {
            let pulled = p.rt > if self.prev & btn::A != 0 { RELEASE } else { PRESS };
            p.rt = if p.buttons & btn::A != 0 { 1.0 } else { 0.0 };
            p.buttons = p.buttons & !btn::A | if pulled { btn::A } else { 0 };
        }
        p
    }

    /// Lets go of everything, for pausing or a lost controller. Buttons that are down now do
    /// nothing until they are pressed again.
    pub fn release(&mut self, pad: &Pad) -> Vec<Action> {
        let mut out: Vec<_> = self.held.drain(..).map(|m| Action::Button(m, false)).collect();
        out.extend(ARROWS.iter().filter(|a| self.keys & a.0 != 0).map(|a| Action::Hold(a.1, false)));
        if self.switcher {
            out.extend([Action::Tap(Key::Escape), Action::Switcher(false)]);
        }
        if self.mouse_mods != 0 {
            out.push(Action::Mods(self.mouse_mods, false));
        }
        if self.wheel_ctrl {
            out.push(Action::Mods(mods::CTRL, false));
        }
        let pad = self.mapped(pad, self.settings.swap_a);
        *self = Core {
            settings: self.settings,
            stick: self.stick,
            map: (self.settings.swap_triggers, self.settings.swap_a),
            prev: pad.buttons,
            lt_down: pad.lt > RELEASE,
            rt_down: pad.rt > RELEASE,
            ..Core::default()
        };
        out
    }

    fn mouse(&mut self, out: &mut Vec<Action>, m: Mouse, down: bool) {
        if down {
            if self.held.is_empty() && self.once | self.locked != 0 {
                self.mouse_mods = self.once | self.locked;
                self.once = 0;
                out.push(Action::Mods(self.mouse_mods, true));
            }
            self.held.push(m);
        } else if let Some(i) = self.held.iter().position(|h| *h == m) {
            self.held.remove(i);
        } else {
            return; // it was pressed before a pause: nothing to let go
        }
        out.push(Action::Button(m, down));
        if self.held.is_empty() && self.mouse_mods != 0 {
            out.push(Action::Mods(std::mem::take(&mut self.mouse_mods), false));
        }
    }

    /// Sends a key or a character with the modifiers that are on.
    fn press(&mut self, out: &mut Vec<Action>, what: Action) {
        let with = std::mem::take(&mut self.once) | self.locked;
        match what {
            Action::Char(c) if with == mods::SHIFT => {
                out.push(Action::Char(c.to_uppercase().next().unwrap_or(c)));
            }
            _ if with != 0 => out.extend([Action::Mods(with, true), what, Action::Mods(with, false)]),
            _ => out.push(what),
        }
    }

    /// One tick. `cursor` is where the OS says the pointer is, `scale` the display scale.
    pub fn step(&mut self, pad: &Pad, dt: f32, cursor: (f32, f32), scale: f32) -> Vec<Action> {
        let mut out = Vec::new();
        let a_too = self.settings.swap_a && !self.keyboard && self.roster.is_none();
        let pad = &self.mapped(pad, a_too);
        let map = (self.settings.swap_triggers, a_too);
        if map != std::mem::replace(&mut self.map, map) {
            // what is down now was pressed as something else: it does not count as a press
            self.prev |= pad.buttons;
            self.lt_down |= pad.lt > PRESS;
            self.rt_down |= pad.rt > PRESS;
        }
        let tilted = pad.ls.0.hypot(pad.ls.1) > REST;
        let mut pressed = pad.buttons & !self.prev;
        let released = self.prev & !pad.buttons;
        self.prev = pad.buttons;
        let edge = |was: bool, v: f32| if was { v > RELEASE } else { v > PRESS };
        let (lt_was, rt_was) = (self.lt_down, self.rt_down);
        self.lt_down = edge(lt_was, pad.lt);
        self.rt_down = edge(rt_was, pad.rt);

        // someone else (a real mouse) moved the pointer: continue from there
        let mut pos = match self.pos {
            Some(p) if (p.0 - cursor.0).abs() < 2.0 && (p.1 - cursor.1).abs() < 2.0 => p,
            _ => cursor,
        };
        self.pos = Some(pos);

        // On a stretched band B cancels: the pointer stays, and the stick has to be let go first.
        // A ties the band to where the pointer is now, and the stick pulls on from there. The
        // buttons do nothing else then.
        if let Some(h) = &mut self.hook
            && tilted
        {
            if pressed & btn::B != 0 {
                self.hook = None;
                self.parked = true;
            } else if pressed & btn::A != 0 {
                h.anchor = h.pos;
            }
            pressed &= !(btn::A | btn::B);
        } else if self.parked && tilted && !self.keyboard && self.roster.is_none() && pressed & btn::B != 0 {
            // and B again gives the stick back at once
            self.parked = false;
            self.lt_waits = false;
            pressed &= !btn::B;
        }
        // it counts when it is let go, because Back + Start is something else
        if pressed & btn::BACK != 0 {
            self.back_alone = true;
        }
        self.back_alone &= pad.buttons & (btn::START | btn::RS) == 0;
        if released & btn::BACK != 0 && std::mem::take(&mut self.back_alone) {
            if self.switcher {
                self.switcher = false;
                self.closing = None;
                out.push(Action::Switcher(false));
            } else if self.held.is_empty() && self.roster.is_none() {
                self.switcher = true;
                self.parked |= self.hook.take().is_some() && tilted;
                out.push(Action::Switcher(true));
            }
        }
        if pressed & btn::LB != 0 && !self.switcher {
            self.hook = None;
            self.roster = Some(Roster { held: 0.0, used: false, more: false, again: None, repeat: Repeat::default() });
        }
        if pressed & btn::LS != 0 && !self.switcher && self.roster.is_none() {
            self.keyboard = !self.keyboard;
            self.hook = None;
        }
        let pointing = !self.switcher && !self.keyboard && self.roster.is_none();
        if pressed & btn::RS != 0 {
            self.rs_alone = true;
        }
        self.rs_alone &= pad.buttons & btn::BACK == 0;
        if released & btn::RS != 0 && std::mem::take(&mut self.rs_alone) && pointing {
            self.stick = self.stick.next();
        }
        let by_keys = pointing && self.stick == Stick::Arrows;
        self.stick_keys = if by_keys { arrows_at(pad.rs, self.stick_keys) } else { 0 };
        let wanted = pad.buttons | self.stick_keys;
        for (i, (bit, key)) in ARROWS.into_iter().enumerate() {
            let down = wanted & bit != 0;
            if self.repeat[i].step(down, dt) {
                if self.switcher {
                    out.push(Action::Tap(key));
                } else if self.keys & bit == 0 && self.once | self.locked != 0 {
                    self.press(&mut out, Action::Tap(key));
                } else {
                    self.keys |= bit;
                    out.push(Action::Hold(key, true));
                }
            }
            if self.keys & bit != 0 && (!down || self.switcher) {
                self.keys &= !bit;
                out.push(Action::Hold(key, false));
            }
        }
        // dragging has ended: the pointer goes back to where it was
        let dragging = pointing && self.stick == Stick::Drag && self.hook.is_none() && curve(pad.rs, 1.0) != (0.0, 0.0);
        if !dragging && let Some(start) = self.grab.take() {
            self.mouse(&mut out, Mouse::Middle, false);
            out.push(Action::MoveTo(start.0, start.1));
            pos = start;
            self.pos = Some(pos);
        }
        // a mouse button can be let go in either mode
        for (bit, m) in [(btn::X, Mouse::Right), (btn::Y, Mouse::Middle)] {
            if released & bit != 0 {
                self.mouse(&mut out, m, false);
            }
        }
        if rt_was && !self.rt_down {
            if self.switcher && self.held.contains(&Mouse::Left) {
                self.closing = Some(SWITCHER_CLOSE); // a window was clicked
            }
            self.mouse(&mut out, Mouse::Left, false);
        }

        if self.switcher {
            // the pointer, the hook and a left click work, nothing else
            let only = Pad { rs: (0.0, 0.0), ..*pad };
            self.pointer_step(&only, 0, (lt_was, rt_was), dt, pos, scale, &mut out);
            if self.closing.is_none() && pressed & btn::A != 0 {
                self.closing = Some(0.0);
            } else if self.closing.is_none() && pressed & btn::B != 0 {
                out.push(Action::Tap(Key::Escape));
                self.closing = Some(SWITCHER_CLOSE);
            }
            if let Some(left) = &mut self.closing {
                *left -= dt;
                if *left <= 0.0 {
                    self.switcher = false;
                    self.closing = None;
                    out.push(Action::Switcher(false));
                }
            }
        } else if self.roster.is_some() {
            self.roster_step(pad, pressed, dt, tilted, &mut out);
        } else if self.keyboard {
            self.keyboard_step(pad, pressed, rt_was, dt, &mut out);
        } else {
            self.pointer_step(pad, pressed, (lt_was, rt_was), dt, pos, scale, &mut out);
        }
        out
    }

    fn roster_step(&mut self, pad: &Pad, pressed: u32, dt: f32, tilted: bool, out: &mut Vec<Action>) {
        self.group = group_at(pad.ls);
        let Some(r) = &mut self.roster else { return };
        r.held += dt;
        // either trigger, so that it does not matter whether they are swapped
        r.more = self.lt_down || self.rt_down;
        r.used |= r.more || self.group.is_some();
        let (more, again) = (r.more, r.again);
        if pad.buttons & btn::LB == 0 {
            let tap = !r.used && r.held <= TAP;
            self.roster = None;
            self.group = None;
            self.parked = tilted; // the stick was for choosing, not for moving
            if tap && self.keyboard {
                self.press(out, Action::Tap(Key::Backspace));
            }
            return;
        }
        // a held button goes on even when the stick has moved off the group
        let again = again.filter(|a| pad.buttons & a.0 != 0);
        r.again = again;
        if r.repeat.step(again.is_some(), dt)
            && r.repeat.held > REPEAT_DELAY
            && let Some((_, key)) = again
        {
            self.press(out, Action::Tap(key));
        }
        let Some(group) = self.group else { return };
        for (i, bit) in FACE.into_iter().enumerate() {
            if pressed & bit == 0 {
                continue;
            }
            match if more { MORE } else { ROSTER }[group][i].1 {
                Item::Key(k) => {
                    self.press(out, Action::Tap(k));
                    if let Some(r) = &mut self.roster
                        && repeats(k)
                    {
                        (r.again, r.repeat) = (Some((bit, k)), Repeat::default());
                        r.repeat.step(true, 0.0); // the press itself has been sent
                    }
                }
                Item::Char(c) => self.press(out, Action::Char(c)),
                Item::Combo(c, with) => {
                    self.once = 0;
                    out.extend([Action::Mods(with, true), Action::Char(c), Action::Mods(with, false)]);
                }
                Item::Window(op) => out.push(Action::Window(op)),
                // for the next key, then locked, then off
                Item::Mod(m) if self.locked & m != 0 => self.locked &= !m,
                Item::Mod(m) if self.once & m != 0 => {
                    self.once &= !m;
                    self.locked |= m;
                }
                Item::Mod(m) => self.once |= m,
            }
        }
    }

    fn keyboard_step(&mut self, pad: &Pad, pressed: u32, rt_was: bool, dt: f32, out: &mut Vec<Action>) {
        self.hook = None; // one from the switcher
        self.group = group_at(pad.ls);
        self.shift = self.lt_down;
        self.symbols = pad.buttons & btn::RB != 0;
        self.erasing |= self.group.is_none() && pressed & btn::X != 0;
        self.erasing &= pad.buttons & btn::X != 0;
        if self.repeat[4].step(self.erasing, dt) {
            self.press(out, Action::Tap(Key::Backspace));
        }
        if self.rt_down && !rt_was {
            self.press(out, Action::Char(' '));
        }
        for (i, bit) in FACE.into_iter().enumerate() {
            if pressed & bit == 0 {
                continue;
            }
            match (self.group, bit) {
                (Some(g), _) => {
                    let c = letter(g, i, self.shift, self.symbols);
                    self.press(out, Action::Char(c));
                }
                (None, btn::A) => self.press(out, Action::Tap(Key::Enter)),
                (None, btn::B) => self.keyboard = false,
                _ => {}
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn pointer_step(
        &mut self,
        pad: &Pad,
        pressed: u32,
        (lt_was, rt_was): (bool, bool),
        dt: f32,
        pos: (f32, f32),
        scale: f32,
        out: &mut Vec<Action>,
    ) {
        if !self.lt_down {
            self.lt_waits = false;
            self.parked |= self.hook.take().is_some(); // the pointer stays where it is
        } else if !lt_was {
            self.lt_waits = true;
        }
        self.parked &= pad.ls.0.hypot(pad.ls.1) > REST;
        // on a frozen stick LT does nothing, until the stick is let go
        if self.lt_waits && !self.parked {
            self.lt_waits = false;
            self.hook = Some(Hook { anchor: pos, pos, depth: 0.0 });
        }

        // move first, so that a click in the same tick lands on the new place
        let gyro_on = pad.buttons & btn::RB != 0;
        let g = if gyro_on { GYRO_SPEED * scale * dt } else { 0.0 };
        let tilt = (-pad.gyro.1 * g, -pad.gyro.0 * g);
        let target = if let Some(h) = &mut self.hook {
            h.depth = h.depth.max(pad.lt);
            let stick = curve(pad.ls, 1.0);
            h.anchor = (h.anchor.0 + tilt.0, h.anchor.1 + tilt.1);
            let pull = ((h.depth - PRESS) / (1.0 - PRESS)).clamp(0.0, 1.0);
            let range = (HOOK_LONG + (HOOK_SHORT - HOOK_LONG) * pull) * scale;
            let dir = axis_lock(stick);
            let goal = (h.anchor.0 + dir.0 * range, h.anchor.1 + dir.1 * range);
            let k = 1.0 - (-SPRING * dt).exp();
            let ease = |from: f32, to: f32| if (to - from).abs() < 0.5 { to } else { from + (to - from) * k };
            h.pos = (ease(h.pos.0, goal.0), ease(h.pos.1, goal.1));
            h.pos
        } else {
            let v = if self.parked { (0.0, 0.0) } else { curve(pad.ls, 2.0) };
            let s = POINTER_SPEED * scale * dt;
            (pos.0 + v.0 * s + tilt.0, pos.1 + v.1 * s + tilt.1)
        };
        // the map follows the pointer, so that it moves the other way than the stick
        let rs = curve(pad.rs, 2.0);
        let mut target = target;
        if self.stick == Stick::Drag && self.hook.is_none() && rs != (0.0, 0.0) {
            if self.grab.is_none() && self.held.is_empty() {
                self.grab = Some(pos);
                self.at_edge = false;
                self.mouse(out, Mouse::Middle, true);
            }
            if let Some(start) = &mut self.grab {
                *start = (start.0 + target.0 - pos.0, start.1 + target.1 - pos.1);
                if std::mem::take(&mut self.at_edge) {
                    // let go, go back a bit and take hold again
                    let len = rs.0.hypot(rs.1);
                    let back = REGRAB * scale / len;
                    target = (target.0 + rs.0 * back, target.1 + rs.1 * back);
                    self.mouse(out, Mouse::Middle, false);
                    out.push(Action::MoveTo(target.0, target.1));
                    self.mouse(out, Mouse::Middle, true);
                }
                let s = DRAG_SPEED * scale * dt;
                target = (target.0 - rs.0 * s, target.1 - rs.1 * s);
            }
        }
        if target != pos {
            self.pos = Some(target);
            out.push(Action::MoveTo(target.0, target.1));
        }

        let wheel = if self.stick == Stick::Scroll { rs } else { (0.0, 0.0) };
        let zoom = wheel != (0.0, 0.0) && (self.once | self.locked) & mods::CTRL != 0;
        if zoom != self.wheel_ctrl {
            self.wheel_ctrl = zoom;
            out.push(Action::Mods(mods::CTRL, zoom));
        }
        if wheel != (0.0, 0.0) {
            out.push(Action::Scroll(wheel.0 * SCROLL_SPEED * dt, -wheel.1 * SCROLL_SPEED * dt));
        }
        if self.rt_down && !rt_was {
            self.mouse(out, Mouse::Left, true);
        }
        if pressed & btn::X != 0 {
            self.mouse(out, Mouse::Right, true);
        }
        if pressed & btn::Y != 0 && self.grab.is_none() {
            self.mouse(out, Mouse::Middle, true);
        }
        if pressed & btn::A != 0 {
            self.press(out, Action::Tap(Key::Enter));
        }
        if pressed & btn::B != 0 {
            self.press(out, Action::Tap(Key::Escape));
        }
    }

    /// The pointer was stopped by a screen edge.
    pub fn clamped(&mut self, pos: (f32, f32)) {
        self.pos = Some(pos);
        self.at_edge = true;
        if let Some(h) = &mut self.hook {
            h.pos = pos;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 0.008;

    /// Runs the core for a while with the OS pointer following it.
    fn run(core: &mut Core, pad: Pad, ticks: usize, at: &mut (f32, f32)) -> Vec<Action> {
        let mut all = Vec::new();
        for _ in 0..ticks {
            for a in core.step(&pad, DT, *at, 1.0) {
                if let Action::MoveTo(x, y) = a {
                    *at = (x.floor(), y.floor());
                }
                all.push(a);
            }
        }
        all
    }

    fn pad() -> Pad {
        Pad::default()
    }

    #[test]
    fn stick_moves_and_small_tilts_add_up() {
        let (mut c, mut at) = (Core::default(), (500.0, 500.0));
        run(&mut c, Pad { ls: (0.1, 0.0), ..pad() }, 50, &mut at);
        assert_eq!(at, (500.0, 500.0), "dead zone");
        run(&mut c, Pad { ls: (0.25, 0.0), ..pad() }, 125, &mut at);
        assert!(at.0 > 510.0 && at.0 < 540.0 && at.1 == 500.0, "{at:?}");
    }

    #[test]
    fn hook_springs_back_or_stays() {
        let (mut c, mut at) = (Core::default(), (500.0, 500.0));
        run(&mut c, Pad { lt: 1.0, ..pad() }, 5, &mut at);
        run(&mut c, Pad { lt: 1.0, ls: (1.0, 0.05), ..pad() }, 80, &mut at);
        assert_eq!(at, (590.0, 500.0), "full pull, locked to the axis");
        run(&mut c, Pad { lt: 1.0, ..pad() }, 80, &mut at);
        assert_eq!(at, (500.0, 500.0), "stick released: back to the anchor");
        run(&mut c, Pad { lt: 1.0, ls: (0.0, -1.0), ..pad() }, 80, &mut at);
        // the trigger comes up slowly; the band must not get longer on the way
        for lt in [0.8, 0.6, 0.4, 0.25] {
            run(&mut c, Pad { lt, ls: (0.0, -1.0), ..pad() }, 10, &mut at);
        }
        run(&mut c, pad(), 20, &mut at);
        assert_eq!(at, (500.0, 410.0), "trigger released: stays");
        assert_eq!(c.view(), View::Hidden);
    }

    #[test]
    fn hook_springs_in_the_middle_of_a_fast_move_every_time() {
        let (mut c, mut at) = (Core::default(), (500.0, 500.0));
        for _ in 0..3 {
            run(&mut c, pad(), 2, &mut at); // let go: until then it is frozen after a hook
            run(&mut c, Pad { ls: (1.0, 0.0), ..pad() }, 10, &mut at);
            let anchor = at;
            run(&mut c, Pad { ls: (1.0, 0.0), lt: 1.0, ..pad() }, 80, &mut at);
            assert!((at.0 - anchor.0 - 90.0).abs() <= 1.0, "{anchor:?} -> {at:?}");
            // a worn stick that rests a little off the centre still lets it spring back
            run(&mut c, Pad { ls: (0.17, 0.0), lt: 1.0, ..pad() }, 80, &mut at);
            assert!((at.0 - anchor.0).abs() <= 4.0, "{anchor:?} -> {at:?}");
        }
    }

    #[test]
    fn after_a_hook_the_stick_has_to_be_let_go_first() {
        let (mut c, mut at) = (Core::default(), (500.0, 500.0));
        let tilted = Pad { ls: (1.0, 0.0), ..pad() };
        run(&mut c, Pad { lt: 1.0, ..tilted }, 80, &mut at);
        let placed = at;
        run(&mut c, tilted, 100, &mut at);
        run(&mut c, Pad { ls: (0.0, -1.0), ..pad() }, 100, &mut at);
        assert_eq!(at, placed, "still held, even in another direction");
        // however LT is rocked meanwhile, and the user sees it
        for _ in 0..3 {
            run(&mut c, Pad { lt: 1.0, ..tilted }, 80, &mut at);
            run(&mut c, tilted, 10, &mut at);
        }
        assert_eq!((at, c.view()), (placed, View::Frozen { at: placed }));
        // LT held when the stick is let go: the hook is there for the next push
        run(&mut c, Pad { lt: 1.0, ..tilted }, 10, &mut at);
        run(&mut c, Pad { lt: 1.0, ..pad() }, 3, &mut at);
        assert_eq!(c.view(), View::Hook { anchor: placed });
        run(&mut c, Pad { lt: 1.0, ..tilted }, 80, &mut at);
        assert_eq!(at, (placed.0 + 90.0, placed.1));
        run(&mut c, tilted, 100, &mut at);
        assert_eq!(at, (placed.0 + 90.0, placed.1));
        // let go, though a worn stick stops short of the centre
        run(&mut c, Pad { ls: (0.2, 0.0), ..pad() }, 2, &mut at);
        run(&mut c, tilted, 10, &mut at);
        assert!(at.0 > placed.0 + 150.0, "moves again: {at:?}");
    }

    #[test]
    fn b_cancels_the_stretched_hook() {
        let button = btn::B;
        let (mut c, mut at) = (Core::default(), (500.0, 500.0));
        let pulled = Pad { ls: (1.0, 0.0), lt: 1.0, ..pad() };
        run(&mut c, pulled, 80, &mut at);
        let placed = at;
        let sent = run(&mut c, Pad { buttons: button, ..pulled }, 10, &mut at);
        assert!(sent.is_empty(), "no Enter or Esc: {sent:?}");
        run(&mut c, pulled, 50, &mut at);
        assert_eq!((at, c.view()), (placed, View::Frozen { at: placed }), "LT and the stick still held");
        // B again: the stick works at once, and no Esc is sent
        let sent = run(&mut c, Pad { ls: (1.0, 0.0), buttons: button, ..pad() }, 10, &mut at);
        assert!(sent.iter().all(|a| matches!(a, Action::MoveTo(..))) && at.0 > placed.0 + 50.0, "{at:?}");
        assert_eq!(c.view(), View::Hidden);
        let placed = at;
        run(&mut c, pad(), 2, &mut at);
        run(&mut c, Pad { ls: (1.0, 0.0), ..pad() }, 10, &mut at);
        assert!(at.0 > placed.0 + 50.0, "moves again");
        // with nothing stretched the buttons keep their keys
        run(&mut c, Pad { lt: 1.0, ..pad() }, 5, &mut at);
        assert_eq!(run(&mut c, Pad { lt: 1.0, buttons: button, ..pad() }, 2, &mut at).len(), 1);
    }

    #[test]
    fn a_moves_the_anchor_and_the_stick_pulls_on() {
        let (mut c, mut at) = (Core::default(), (500.0, 500.0));
        let pulled = Pad { ls: (1.0, 0.0), lt: 1.0, ..pad() };
        run(&mut c, pulled, 80, &mut at);
        assert_eq!(at, (590.0, 500.0));
        for hop in 1..=2 {
            let sent = run(&mut c, Pad { buttons: btn::A, ..pulled }, 80, &mut at);
            assert!(sent.iter().all(|a| matches!(a, Action::MoveTo(..))), "no Enter: {sent:?}");
            assert_eq!(at, (590.0 + 90.0 * hop as f32, 500.0), "one band further per press");
            run(&mut c, pulled, 10, &mut at);
        }
        // a new direction from there, and back to the new anchor
        run(&mut c, Pad { ls: (0.0, 1.0), ..pulled }, 80, &mut at);
        assert_eq!(at, (680.0, 590.0));
        run(&mut c, Pad { ls: (0.0, 0.0), ..pulled }, 80, &mut at);
        assert_eq!(at, (680.0, 500.0));
        // nothing stretched: A is Enter
        let sent = run(&mut c, Pad { ls: (0.0, 0.0), buttons: btn::A, ..pulled }, 2, &mut at);
        assert_eq!(sent, [Action::Tap(Key::Enter)]);
    }

    /// Presses a roster button: LB, tilt, button.
    fn choose(c: &mut Core, group: usize, face: u32, at: &mut (f32, f32)) -> Vec<Action> {
        choose_with(c, 0.0, group, face, at)
    }

    /// With the trigger pulled it is the second roster.
    fn choose_with(c: &mut Core, rt: f32, group: usize, face: u32, at: &mut (f32, f32)) -> Vec<Action> {
        let (sin, cos) = (group as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
        let lb = Pad { ls: (sin, -cos), buttons: btn::LB, rt, ..pad() };
        let mut sent = run(c, lb, 3, at);
        assert!(matches!(c.view(), View::Roster { group: Some(g), .. } if g == group));
        sent.extend(run(c, Pad { buttons: btn::LB | face, ..lb }, 3, at));
        sent.extend(run(c, pad(), 3, at));
        sent
    }

    #[test]
    fn lb_shows_shortcuts() {
        let (mut c, mut at) = (Core::default(), (500.0, 500.0));
        let ch = Action::Char;
        assert_eq!(choose(&mut c, 2, btn::X, &mut at), [Action::Tap(Key::F(5))]);
        assert_eq!(choose(&mut c, 0, btn::B, &mut at), [Action::Window(WindowOp::Close)]);
        let (on, off) = (Action::Mods(mods::MAIN, true), Action::Mods(mods::MAIN, false));
        assert_eq!(choose_with(&mut c, 1.0, 2, btn::Y, &mut at), [on, ch('c'), off]);
        assert_eq!(at, (500.0, 500.0), "the stick chooses, the pointer stays");
        // still tilted when LB is let go: frozen
        let right = Pad { ls: (1.0, 0.0), ..pad() };
        run(&mut c, Pad { buttons: btn::LB, ..right }, 5, &mut at);
        run(&mut c, right, 20, &mut at);
        assert_eq!((at, c.view()), ((500.0, 500.0), View::Frozen { at }));
        run(&mut c, pad(), 2, &mut at);
    }

    #[test]
    fn a_trigger_with_lb_shows_more_keys() {
        let (mut c, mut at) = (Core::default(), (500.0, 500.0));
        let tap = |k| Action::Tap(k);
        assert_eq!(choose_with(&mut c, 1.0, 0, btn::Y, &mut at), [tap(Key::PlayPause)], "and no click");
        assert_eq!(choose(&mut c, 5, btn::Y, &mut at), [tap(Key::Space)]);
        assert_eq!(choose_with(&mut c, 1.0, 5, btn::B, &mut at), [Action::Char(']')]);
        // LT does the same, and starts no hook
        let lb = Pad { buttons: btn::LB, lt: 1.0, ls: (0.0, -1.0), ..pad() };
        run(&mut c, lb, 3, &mut at);
        assert!(matches!(c.view(), View::Roster { more: true, .. }));
        run(&mut c, pad(), 3, &mut at);
        assert_eq!(c.view(), View::Hidden);
        // Backspace goes on while its button is held; Play does not
        let held = Pad { buttons: btn::LB | btn::Y, ls: (-(0.5_f32.sqrt()), 0.5_f32.sqrt()), ..pad() };
        let (x, y) = (-1.0, 0.0); // group 6, to the left
        let held = Pad { ls: (x, y), ..held };
        run(&mut c, Pad { buttons: btn::LB, ..held }, 2, &mut at);
        let sent = run(&mut c, held, 100, &mut at);
        assert!(sent.len() > 3 && sent.iter().all(|a| *a == tap(Key::Backspace)), "{sent:?}");
        assert_eq!(run(&mut c, Pad { buttons: btn::LB, ..held }, 100, &mut at), []);
        run(&mut c, pad(), 3, &mut at);
        let play = Pad { buttons: btn::LB, ls: (0.0, -1.0), lt: 1.0, ..pad() };
        run(&mut c, play, 2, &mut at);
        let sent = run(&mut c, Pad { buttons: btn::LB | btn::Y, ..play }, 100, &mut at);
        assert_eq!(sent, [tap(Key::PlayPause)]);
    }

    #[test]
    fn modifiers_hold_for_one_key_or_until_switched_off() {
        let (mut c, mut at) = (Core::default(), (500.0, 500.0));
        let (on, off) = (Action::Mods(mods::CTRL, true), Action::Mods(mods::CTRL, false));
        let enter = Pad { buttons: btn::A, ..pad() };
        let tap = Action::Tap(Key::Enter);
        assert_eq!(choose(&mut c, 4, btn::X, &mut at), []);
        assert_eq!(c.modifiers(), (mods::CTRL, 0));
        assert_eq!(run(&mut c, enter, 2, &mut at), [on, tap, off]);
        run(&mut c, pad(), 2, &mut at);
        assert_eq!(run(&mut c, enter, 2, &mut at), [tap], "used up");
        run(&mut c, pad(), 2, &mut at);
        // twice: locked, for clicks too; a third time: off
        choose(&mut c, 4, btn::X, &mut at);
        choose(&mut c, 4, btn::X, &mut at);
        for _ in 0..2 {
            let mut sent = run(&mut c, Pad { rt: 1.0, ..pad() }, 2, &mut at);
            sent.extend(run(&mut c, pad(), 2, &mut at));
            let (down, up) = (Action::Button(Mouse::Left, true), Action::Button(Mouse::Left, false));
            assert_eq!(sent, [on, down, up, off]);
        }
        choose(&mut c, 4, btn::X, &mut at);
        assert_eq!(c.modifiers(), (0, 0));
        // nothing stays held after a pause
        choose(&mut c, 4, btn::X, &mut at);
        run(&mut c, Pad { rt: 1.0, ..pad() }, 2, &mut at);
        assert_eq!(c.release(&pad()), [Action::Button(Mouse::Left, false), off]);
        assert_eq!(c.modifiers(), (0, 0));
    }

    #[test]
    fn deleting_with_the_keyboard_open() {
        let (mut c, mut at) = (Core::default(), (500.0, 500.0));
        run(&mut c, Pad { buttons: btn::LS, ..pad() }, 2, &mut at);
        run(&mut c, pad(), 2, &mut at);
        let mut sent = run(&mut c, Pad { buttons: btn::LB, ..pad() }, 8, &mut at);
        assert!(matches!(c.view(), View::Keyboard { .. }), "no flicker on a tap");
        sent.extend(run(&mut c, pad(), 2, &mut at));
        assert_eq!(sent, [Action::Tap(Key::Backspace)]);
        // held: the roster, and no delete
        let mut sent = run(&mut c, Pad { buttons: btn::LB, ..pad() }, 60, &mut at);
        assert!(matches!(c.view(), View::Roster { .. }));
        sent.extend(run(&mut c, pad(), 2, &mut at));
        assert_eq!(sent, []);
        // X with the stick at rest deletes and repeats; after a letter it does not
        assert!(run(&mut c, Pad { buttons: btn::X, ..pad() }, 100, &mut at).len() > 3);
        run(&mut c, pad(), 2, &mut at);
        run(&mut c, Pad { buttons: btn::X, ls: (0.0, -1.0), ..pad() }, 2, &mut at);
        assert_eq!(run(&mut c, Pad { buttons: btn::X, ..pad() }, 100, &mut at), []);
    }

    #[test]
    fn swapped_controls() {
        let (mut c, mut at) = (Core::default(), (500.0, 500.0));
        let (down, up) = (Action::Button(Mouse::Left, true), Action::Button(Mouse::Left, false));
        c.configure(Settings { swap_triggers: true, ..Settings::default() });
        run(&mut c, pad(), 1, &mut at);
        let mut sent = run(&mut c, Pad { lt: 1.0, ..pad() }, 2, &mut at);
        sent.extend(run(&mut c, Pad { rt: 1.0, ..pad() }, 2, &mut at));
        assert_eq!((sent, c.view()), (vec![down, up], View::Hook { anchor: at }));
        run(&mut c, pad(), 2, &mut at);
        // and A with the trigger that clicks, which is LT now
        c.configure(Settings { swap_triggers: true, swap_a: true, ..Settings::default() });
        run(&mut c, pad(), 1, &mut at);
        let mut sent = run(&mut c, Pad { buttons: btn::A, ..pad() }, 2, &mut at);
        sent.extend(run(&mut c, pad(), 2, &mut at));
        sent.extend(run(&mut c, Pad { lt: 1.0, ..pad() }, 2, &mut at));
        sent.extend(run(&mut c, pad(), 2, &mut at));
        assert_eq!(sent, [down, up, Action::Tap(Key::Enter)]);
        // the keyboard keeps A as a letter; opening it with A held types nothing
        run(&mut c, Pad { buttons: btn::A, ..pad() }, 2, &mut at);
        let sent = run(&mut c, Pad { buttons: btn::A | btn::LS, ls: (0.0, -1.0), ..pad() }, 3, &mut at);
        assert!(!sent.iter().any(|a| matches!(a, Action::Char(_))) && sent.contains(&up), "{sent:?}");
        run(&mut c, pad(), 2, &mut at);
        let sent = run(&mut c, Pad { buttons: btn::A, ls: (0.0, -1.0), ..pad() }, 3, &mut at);
        assert_eq!(sent, [Action::Char('d')]);
    }

    #[test]
    fn back_toggles_the_window_switcher() {
        let (mut c, mut at) = (Core::default(), (500.0, 500.0));
        let with = |buttons| Pad { buttons, ..pad() };
        let mut press = |c: &mut Core, b| {
            let mut sent = run(c, with(b), 5, &mut at);
            sent.extend(run(c, pad(), 30, &mut at));
            sent
        };
        let (open, close) = (Action::Switcher(true), Action::Switcher(false));
        assert_eq!(press(&mut c, btn::BACK), [open]);
        assert_eq!(press(&mut c, btn::RIGHT), [Action::Tap(Key::Right)]);
        assert_eq!(press(&mut c, btn::X | btn::LS), [], "nothing else works meanwhile");
        assert_eq!(press(&mut c, btn::BACK), [close]);
        // A picks without sending Enter, B cancels
        assert_eq!(press(&mut c, btn::BACK), [open]);
        assert_eq!(press(&mut c, btn::A), [close]);
        assert_eq!(press(&mut c, btn::BACK), [open]);
        assert_eq!(press(&mut c, btn::B), [Action::Tap(Key::Escape), close]);
        // with Start it is the pause, in either order
        assert_eq!(press(&mut c, btn::BACK | btn::START), []);
        // and a pause never leaves Alt down
        assert_eq!(press(&mut c, btn::BACK), [open]);
        assert_eq!(c.release(&pad()).last(), Some(&close));
        assert_eq!(press(&mut c, btn::A), [Action::Tap(Key::Enter)]);
        // the hook works in it, and then A and B are the hook's
        assert_eq!(press(&mut c, btn::BACK), [open]);
        let (mut at2, pulled) = ((500.0, 500.0), Pad { ls: (1.0, 0.0), lt: 1.0, ..pad() });
        run(&mut c, pulled, 80, &mut at2);
        assert_eq!(at2, (590.0, 500.0));
        run(&mut c, Pad { buttons: btn::A, ..pulled }, 80, &mut at2);
        assert_eq!(at2, (680.0, 500.0));
        run(&mut c, Pad { buttons: btn::B, ..pulled }, 80, &mut at2);
        assert_eq!((at2, c.view(), c.switcher), ((680.0, 500.0), View::Frozen { at: at2 }, true));
        run(&mut c, pad(), 5, &mut at2);
        assert_eq!(run(&mut c, Pad { buttons: btn::BACK, ..pad() }, 2, &mut at2), []);
        assert_eq!(run(&mut c, pad(), 2, &mut at2), [close]);
        // a click on a window in it: the click first, Alt later
        assert_eq!(press(&mut c, btn::BACK), [open]);
        let mut sent = run(&mut c, Pad { rt: 1.0, ..pad() }, 5, &mut at);
        sent.extend(run(&mut c, pad(), 30, &mut at));
        assert_eq!(sent, [Action::Button(Mouse::Left, true), Action::Button(Mouse::Left, false), close]);
    }

    #[test]
    fn aligned_drag_starts_at_the_anchor() {
        let (mut c, mut at) = (Core::default(), (100.0, 100.0));
        run(&mut c, Pad { lt: 1.0, ..pad() }, 3, &mut at);
        let down = run(&mut c, Pad { lt: 1.0, rt: 1.0, ..pad() }, 3, &mut at);
        assert_eq!(down, [Action::Button(Mouse::Left, true)]);
        run(&mut c, Pad { lt: 1.0, rt: 1.0, ls: (0.0, 1.0), ..pad() }, 80, &mut at);
        let up = run(&mut c, Pad { lt: 1.0, ls: (0.0, 1.0), ..pad() }, 3, &mut at);
        assert_eq!(up, [Action::Button(Mouse::Left, false)]);
        assert_eq!(at, (100.0, 190.0));
    }

    #[test]
    fn groups_go_clockwise_from_the_top() {
        let d = std::f32::consts::FRAC_1_SQRT_2;
        let dirs = [(0., -1.), (d, -d), (1., 0.), (d, d), (0., 1.), (-d, d), (-1., 0.), (-d, -d)];
        for (i, v) in dirs.into_iter().enumerate() {
            assert_eq!(group_at(v), Some(i));
        }
        assert_eq!(group_at((0.2, 0.2)), None);
    }

    #[test]
    fn typing() {
        let (mut c, mut at) = (Core::default(), (0.0, 0.0));
        let mut text = String::new();
        let mut tap = |p: Pad| {
            for a in run(&mut c, p, 2, &mut at) {
                if let Action::Char(ch) = a {
                    text.push(ch);
                }
            }
            run(&mut c, pad(), 2, &mut at);
        };
        tap(Pad { buttons: btn::LS, ..pad() });
        tap(Pad { ls: (1.0, 0.0), lt: 1.0, buttons: btn::X, ..pad() });
        tap(Pad { ls: (0.0, -1.0), buttons: btn::A, ..pad() });
        tap(Pad { rt: 1.0, ..pad() });
        tap(Pad { ls: (0.7, -0.7), buttons: btn::RB | btn::Y, ..pad() });
        assert_eq!(text, "Id ő");
    }

    #[test]
    fn every_character_is_there_once() {
        let mut seen = std::collections::HashSet::new();
        for symbols in [false, true] {
            for g in 0..GROUPS {
                for f in 0..4 {
                    assert!(seen.insert(letter(g, f, false, symbols)));
                }
            }
        }
        assert_eq!(seen.len(), 64);
        assert!(('a'..='z').chain('0'..='9').chain("áéíóöőúüű".chars()).all(|c| seen.contains(&c)));
    }

    #[test]
    fn pause_lets_go_and_does_not_press_again() {
        let (mut c, mut at) = (Core::default(), (0.0, 0.0));
        let held = Pad { rt: 1.0, buttons: btn::X, ..pad() };
        run(&mut c, held, 2, &mut at);
        let up = c.release(&held);
        assert_eq!(up.len(), 2);
        assert!(run(&mut c, held, 5, &mut at).is_empty());
        assert!(run(&mut c, pad(), 5, &mut at).is_empty(), "no stray release");
    }

    #[test]
    fn arrows_repeat() {
        let (mut c, mut at) = (Core::default(), (0.0, 0.0));
        let p = Pad { buttons: btn::DOWN, ..pad() };
        assert_eq!(run(&mut c, p, 45, &mut at).len(), 1);
        assert!(run(&mut c, p, 60, &mut at).len() > 5);
    }

    #[test]
    fn arrow_keys_stay_down() {
        // a game asks whether the key is down now, so a tap is not enough
        let (mut c, mut at) = (Core::default(), (0.0, 0.0));
        let p = Pad { buttons: btn::DOWN, ..pad() };
        let sent = run(&mut c, p, 100, &mut at);
        assert!(sent.iter().all(|a| *a == Action::Hold(Key::Down, true)), "{sent:?}");
        assert_eq!(run(&mut c, pad(), 5, &mut at), [Action::Hold(Key::Down, false)]);
        run(&mut c, p, 2, &mut at);
        assert_eq!(c.release(&p), [Action::Hold(Key::Down, false)], "nor after a pause");
        assert_eq!(run(&mut c, pad(), 5, &mut at), []);
    }

    fn click_rs(c: &mut Core, at: &mut (f32, f32)) {
        run(c, Pad { buttons: btn::RS, ..pad() }, 3, at);
        run(c, pad(), 3, at);
    }

    #[test]
    fn right_stick_moves_maps_with_arrow_keys() {
        let (mut c, mut at) = (Core::default(), (500.0, 500.0));
        let up = Pad { rs: (0.0, -1.0), ..pad() };
        assert!(matches!(run(&mut c, up, 1, &mut at)[..], [Action::Scroll(..)]));
        click_rs(&mut c, &mut at);
        assert_eq!(c.stick(), Stick::Arrows);
        let hold = Action::Hold;
        assert_eq!(run(&mut c, up, 10, &mut at), [hold(Key::Up, true)]);
        // to a diagonal, with the left stick free for the pointer
        let sent = run(&mut c, Pad { rs: (0.7, -0.7), ls: (1.0, 0.0), ..pad() }, 10, &mut at);
        assert!(sent.contains(&hold(Key::Right, true)) && !sent.contains(&hold(Key::Up, false)));
        assert!(at.0 > 550.0 && at.1 == 500.0);
        let sent = run(&mut c, pad(), 5, &mut at);
        assert_eq!(sent, [hold(Key::Up, false), hold(Key::Right, false)]);
        // a pause keeps the mode, Back with the click is not a click, another click goes on
        c.release(&pad());
        run(&mut c, Pad { buttons: btn::BACK, ..pad() }, 2, &mut at);
        run(&mut c, Pad { buttons: btn::BACK | btn::RS, ..pad() }, 2, &mut at);
        run(&mut c, pad(), 2, &mut at);
        assert_eq!(c.stick(), Stick::Arrows);
        click_rs(&mut c, &mut at);
        assert_eq!(c.stick(), Stick::Drag);
        click_rs(&mut c, &mut at);
        assert_eq!(c.stick(), Stick::Scroll);
    }

    #[test]
    fn right_stick_drags_maps() {
        let (mut c, mut at) = (Core::default(), (500.0, 500.0));
        c.set_stick(Stick::Drag);
        let right = Pad { rs: (1.0, 0.0), ..pad() };
        let (down, up) = (Action::Button(Mouse::Middle, true), Action::Button(Mouse::Middle, false));
        let sent = run(&mut c, right, 20, &mut at);
        assert_eq!(sent[0], down);
        assert!(at.0 < 400.0 && !sent.contains(&up), "{at:?}");
        // at the edge of the screen it takes hold again further back
        let edge = at;
        c.clamped(at);
        let sent = run(&mut c, right, 1, &mut at);
        assert!(sent.contains(&up) && sent.contains(&down) && at.0 > edge.0 + 300.0, "{sent:?}");
        assert_eq!(run(&mut c, pad(), 3, &mut at), [up, Action::MoveTo(500.0, 500.0)]);
        // the keyboard ends it too
        run(&mut c, right, 5, &mut at);
        let sent = run(&mut c, Pad { buttons: btn::LS, ..right }, 3, &mut at);
        assert_eq!((sent.contains(&up), at), (true, (500.0, 500.0)));
    }
}
