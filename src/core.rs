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
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    MoveTo(f32, f32),
    Button(Mouse, bool),
    /// Press and release. Only the switcher holds a key.
    Tap(Key),
    Char(char),
    /// Wheel notches, fractions allowed; y up, x right.
    Scroll(f32, f32),
    /// The system's window switcher. True: hold Alt (Command on a Mac) and press Tab. False:
    /// let go of it, which goes to the chosen window.
    Switcher(bool),
}

/// What the overlay has to show.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum View {
    Hidden,
    Hook { anchor: (f32, f32) },
    Keyboard { group: Option<usize>, shift: bool, symbols: bool },
}

pub const GROUPS: usize = 8;
/// Clockwise from the top; four characters each, in the order of `FACE`.
const LETTERS: [&str; GROUPS] = ["abcd", "efgh", "ijkl", "mnop", "qrst", "uvwx", "yz,.", "?!'-"];
const SYMBOLS: [&str; GROUPS] = ["áéíó", "öőúü", "ű123", "4567", "890@", "#/:;", "()\"_", "+=&%"];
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
const GYRO_SPEED: f32 = 700.0; // px per radian
const PRESS: f32 = 0.35;
const RELEASE: f32 = 0.2;
const HOOK_LONG: f32 = 300.0; // band length at a light pull, 100% scale
const HOOK_SHORT: f32 = 90.0; // and at a full pull
const SPRING: f32 = 28.0; // how fast the band pulls, 1/s
const LOCK_DEGREES: f32 = 6.0;
/// Between the click or Esc and letting go of Alt: the switcher has to see them first.
const SWITCHER_CLOSE: f32 = 0.15;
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
        } else if self.keyboard && !self.switcher {
            View::Keyboard { group: self.group, shift: self.shift, symbols: self.symbols }
        } else {
            View::Hidden
        }
    }

    /// Lets go of everything, for pausing or a lost controller. Buttons that are down now do
    /// nothing until they are pressed again.
    pub fn release(&mut self, pad: &Pad) -> Vec<Action> {
        let mut out: Vec<_> = self.held.drain(..).map(|m| Action::Button(m, false)).collect();
        if self.switcher {
            out.extend([Action::Tap(Key::Escape), Action::Switcher(false)]);
        }
        *self = Core {
            prev: pad.buttons,
            lt_down: pad.lt > RELEASE,
            rt_down: pad.rt > RELEASE,
            ..Core::default()
        };
        out
    }

    fn mouse(&mut self, out: &mut Vec<Action>, m: Mouse, down: bool) {
        if down {
            self.held.push(m);
        } else if let Some(i) = self.held.iter().position(|h| *h == m) {
            self.held.remove(i);
        } else {
            return; // it was pressed before a pause: nothing to let go
        }
        out.push(Action::Button(m, down));
    }

    /// One tick. `cursor` is where the OS says the pointer is, `scale` the display scale.
    pub fn step(&mut self, pad: &Pad, dt: f32, cursor: (f32, f32), scale: f32) -> Vec<Action> {
        let mut out = Vec::new();
        let mut pressed = pad.buttons & !self.prev;
        let released = self.prev & !pad.buttons;
        self.prev = pad.buttons;
        let edge = |was: bool, v: f32| if was { v > RELEASE } else { v > PRESS };
        let (lt_was, rt_was) = (self.lt_down, self.rt_down);
        self.lt_down = edge(lt_was, pad.lt);
        self.rt_down = edge(rt_was, pad.rt);

        // someone else (a real mouse) moved the pointer: continue from there
        let pos = match self.pos {
            Some(p) if (p.0 - cursor.0).abs() < 2.0 && (p.1 - cursor.1).abs() < 2.0 => p,
            _ => cursor,
        };
        self.pos = Some(pos);

        // On a stretched band B cancels: the pointer stays, and the stick has to be let go first.
        // A ties the band to where the pointer is now, and the stick pulls on from there. The
        // buttons do nothing else then.
        if let Some(h) = &mut self.hook
            && pad.ls.0.hypot(pad.ls.1) > REST
        {
            if pressed & btn::B != 0 {
                self.hook = None;
                self.parked = true;
            } else if pressed & btn::A != 0 {
                h.anchor = h.pos;
            }
            pressed &= !(btn::A | btn::B);
        }
        // it counts when it is let go, because Back + Start is something else
        if pressed & btn::BACK != 0 {
            self.back_alone = true;
        }
        self.back_alone &= pad.buttons & btn::START == 0;
        if released & btn::BACK != 0 && std::mem::take(&mut self.back_alone) {
            if self.switcher {
                self.switcher = false;
                self.closing = None;
                out.push(Action::Switcher(false));
            } else if self.held.is_empty() {
                self.switcher = true;
                self.parked |= self.hook.take().is_some();
                out.push(Action::Switcher(true));
            }
        }
        if pressed & btn::LS != 0 && !self.switcher {
            self.keyboard = !self.keyboard;
            self.hook = None;
        }
        let arrows = [
            (btn::UP, Key::Up),
            (btn::DOWN, Key::Down),
            (btn::LEFT, Key::Left),
            (btn::RIGHT, Key::Right),
        ];
        for (i, (bit, key)) in arrows.into_iter().enumerate() {
            if self.repeat[i].step(pad.buttons & bit != 0, dt) {
                out.push(Action::Tap(key));
            }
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
        } else if self.keyboard {
            self.keyboard_step(pad, pressed, rt_was, dt, &mut out);
        } else {
            self.pointer_step(pad, pressed, (lt_was, rt_was), dt, pos, scale, &mut out);
        }
        out
    }

    fn keyboard_step(&mut self, pad: &Pad, pressed: u32, rt_was: bool, dt: f32, out: &mut Vec<Action>) {
        self.hook = None; // one from the switcher
        self.group = group_at(pad.ls);
        self.shift = self.lt_down;
        self.symbols = pad.buttons & btn::RB != 0;
        if self.repeat[4].step(pad.buttons & btn::LB != 0, dt) {
            out.push(Action::Tap(Key::Backspace));
        }
        if self.rt_down && !rt_was {
            out.push(Action::Char(' '));
        }
        for (i, bit) in FACE.into_iter().enumerate() {
            if pressed & bit == 0 {
                continue;
            }
            match (self.group, bit) {
                (Some(g), _) => out.push(Action::Char(letter(g, i, self.shift, self.symbols))),
                (None, btn::A) => out.push(Action::Tap(Key::Enter)),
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
        if self.lt_down && !lt_was {
            self.hook = Some(Hook { anchor: pos, pos, depth: 0.0 });
        } else if !self.lt_down && self.hook.take().is_some() {
            self.parked = true; // the pointer stays where it is
        }
        self.parked &= pad.ls.0.hypot(pad.ls.1) > REST;

        // move first, so that a click in the same tick lands on the new place
        let gyro_on = pad.buttons & btn::LB != 0;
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
        if target != pos {
            self.pos = Some(target);
            out.push(Action::MoveTo(target.0, target.1));
        }

        let wheel = curve(pad.rs, 2.0);
        if wheel != (0.0, 0.0) {
            out.push(Action::Scroll(wheel.0 * SCROLL_SPEED * dt, -wheel.1 * SCROLL_SPEED * dt));
        }
        if self.rt_down && !rt_was {
            self.mouse(out, Mouse::Left, true);
        }
        if pressed & btn::X != 0 {
            self.mouse(out, Mouse::Right, true);
        }
        if pressed & btn::Y != 0 {
            self.mouse(out, Mouse::Middle, true);
        }
        if pressed & btn::A != 0 {
            out.push(Action::Tap(Key::Enter));
        }
        if pressed & btn::B != 0 {
            out.push(Action::Tap(Key::Escape));
        }
    }

    /// The pointer was stopped by a screen edge.
    pub fn clamped(&mut self, pos: (f32, f32)) {
        self.pos = Some(pos);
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
        // the stick never comes to rest in between
        for _ in 0..3 {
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
        // a new hook needs no rest, and parks the stick again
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
        assert_eq!((at, c.view()), (placed, View::Hidden), "LT and the stick still held");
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
        assert_eq!((at2, c.view(), c.switcher), ((680.0, 500.0), View::Hidden, true));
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
}
