//! The pictures on the screen: the keyboard, the shortcut roster, the dots and the message.

use crate::core::{FACE, GROUPS, ROSTER, View, btn, letter, mod_names};
use crate::core::MORE;
use crate::platform;
use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use sdl3_sys::everything::*;
#[cfg(not(windows))]
use std::ptr::null;
use tiny_skia::*;

const KEYBOARD: f32 = 440.0;
const WHEEL: f32 = 540.0; // the shortcut roster
const HOOK: f32 = 12.0;
const FROZEN: f32 = 34.0;
const MESSAGE: (f32, f32) = (300.0, 46.0);

fn paint(r: u8, g: u8, b: u8, a: u8) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(r, g, b, a);
    p.anti_alias = true;
    p
}

fn circle(map: &mut Pixmap, x: f32, y: f32, r: f32, p: &Paint) {
    if let Some(path) = PathBuilder::from_circle(x, y, r) {
        map.fill_path(&path, p, FillRule::Winding, Transform::identity(), None);
    }
}

fn ring(map: &mut Pixmap, x: f32, y: f32, r: f32, width: f32, p: &Paint) {
    if let Some(path) = PathBuilder::from_circle(x, y, r) {
        let stroke = Stroke { width, ..Stroke::default() };
        map.stroke_path(&path, p, &stroke, Transform::identity(), None);
    }
}

/// Text centred on a point.
fn text(map: &mut Pixmap, s: &str, x: f32, y: f32, size: f32, rgb: [u8; 3]) {
    let Ok(font) = FontRef::try_from_slice(epaint_default_fonts::UBUNTU_LIGHT) else { return };
    let scaled = font.as_scaled(PxScale::from(size));
    let width: f32 = s.chars().map(|c| scaled.h_advance(font.glyph_id(c))).sum();
    let mut pen = x - width / 2.0;
    let base = y + (scaled.ascent() + scaled.descent()) / 2.0;
    let (w, h) = (map.width() as i32, map.height() as i32);
    for c in s.chars() {
        let id = font.glyph_id(c);
        let glyph = id.with_scale_and_position(size, ab_glyph::point(pen, base));
        pen += scaled.h_advance(id);
        let Some(outline) = font.outline_glyph(glyph) else { continue };
        let at = outline.px_bounds().min;
        outline.draw(|gx, gy, cover| {
            let (px, py) = (at.x as i32 + gx as i32, at.y as i32 + gy as i32);
            if px < 0 || py < 0 || px >= w || py >= h {
                return;
            }
            // a light font on glass: strengthen it a little
            let a = (cover * 1.35).min(1.0);
            let i = (py * w + px) as usize;
            let old = map.pixels()[i];
            let mix = |new: u8, old: u8| (new as f32 * a + old as f32 * (1.0 - a)).round() as u8;
            let alpha = mix(255, old.alpha());
            let (r, g, b) = (mix(rgb[0], old.red()), mix(rgb[1], old.green()), mix(rgb[2], old.blue()));
            if let Some(p) = PremultipliedColorU8::from_rgba(r.min(alpha), g.min(alpha), b.min(alpha), alpha) {
                map.pixels_mut()[i] = p;
            }
        });
    }
}

/// The colours of the letters: those of the buttons on an Xbox controller.
fn face_colour(bit: u32) -> [u8; 3] {
    match bit {
        btn::X => [110, 175, 255],
        btn::Y => [255, 210, 80],
        btn::B => [255, 125, 115],
        _ => [130, 225, 130],
    }
}

pub fn keyboard(group: Option<usize>, shift: bool, symbols: bool, swapped: bool, s: f32) -> Pixmap {
    let side = (KEYBOARD * s).round().max(1.0);
    let mut map = Pixmap::new(side as u32, side as u32).expect("a size above zero");
    let c = side / 2.0;
    circle(&mut map, c, c, 218.0 * s, &paint(18, 21, 28, 225));
    ring(&mut map, c, c, 217.0 * s, 1.5 * s, &paint(255, 255, 255, 50));
    for g in 0..GROUPS {
        let (sin, cos) = (g as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
        let (x, y) = (c + sin * 158.0 * s, c - cos * 158.0 * s);
        let on = group == Some(g);
        let back = if on { paint(62, 74, 100, 255) } else { paint(36, 41, 54, 235) };
        circle(&mut map, x, y, 54.0 * s, &back);
        if on {
            ring(&mut map, x, y, 54.0 * s, 2.5 * s, &paint(255, 255, 255, 210));
        }
        let places = [(-1.0, 0.0), (0.0, -1.0), (1.0, 0.0), (0.0, 1.0)];
        for (f, (dx, dy)) in places.into_iter().enumerate() {
            let ch = letter(g, f, shift, symbols).to_string();
            let size = if on { 34.0 } else { 27.0 };
            text(&mut map, &ch, x + dx * 29.0 * s, y + dy * 27.0 * s, size * s, face_colour(FACE[f]));
        }
    }
    let grey = [175, 182, 198];
    let lines: &[&str] = match group {
        Some(_) => &["press", "A B X Y"],
        None if swapped => &["LT space", "RT shift", "LB delete, hold: more", "RB symbols", "A enter  B close"],
        None => &["RT space", "LT shift", "LB delete, hold: more", "RB symbols", "A enter  B close"],
    };
    for (i, line) in lines.iter().enumerate() {
        let y = c + (i as f32 - (lines.len() - 1) as f32 / 2.0) * 21.0 * s;
        text(&mut map, line, c, y, 17.0 * s, grey);
    }
    map
}

/// Shortcuts, window actions and modifiers.
pub fn roster(group: Option<usize>, once: u8, locked: u8, more: bool, s: f32) -> Pixmap {
    let side = (WHEEL * s).round().max(1.0);
    let mut map = Pixmap::new(side as u32, side as u32).expect("a size above zero");
    let c = side / 2.0;
    circle(&mut map, c, c, 268.0 * s, &if more { paint(34, 22, 44, 240) } else { paint(18, 21, 28, 235) });
    ring(&mut map, c, c, 267.0 * s, 1.5 * s, &paint(255, 255, 255, 50));
    for (g, items) in if more { &MORE } else { &ROSTER }.iter().enumerate() {
        let (sin, cos) = (g as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
        let (x, y) = (c + sin * 192.0 * s, c - cos * 192.0 * s);
        let on = group == Some(g);
        let back = if on { paint(62, 74, 100, 255) } else { paint(36, 41, 54, 235) };
        circle(&mut map, x, y, 68.0 * s, &back);
        if on {
            ring(&mut map, x, y, 68.0 * s, 2.5 * s, &paint(255, 255, 255, 210));
        }
        let places = [(-35.0, 0.0), (0.0, -34.0), (35.0, 0.0), (0.0, 34.0)];
        for (f, (dx, dy)) in places.into_iter().enumerate() {
            let size = if on { 21.0 } else { 19.0 };
            text(&mut map, items[f].0, x + dx * s, y + dy * s, size * s, face_colour(FACE[f]));
        }
    }
    let mut lines = vec![if group.is_some() { "press A B X Y" } else { "tilt the stick" }.to_string()];
    if group.is_none() && !more {
        lines.push("hold RT: more".into());
    }
    if once != 0 {
        lines.push(format!("{} + next key", mod_names(once)));
    }
    if locked != 0 {
        lines.push(format!("{} held", mod_names(locked)));
    }
    for (i, line) in lines.iter().enumerate() {
        let y = c + (i as f32 - (lines.len() - 1) as f32 / 2.0) * 23.0 * s;
        let rgb = if i == 0 { [175, 182, 198] } else { [120, 200, 255] };
        text(&mut map, line, c, y, 18.0 * s, rgb);
    }
    map
}

/// Around the pointer while the stick is frozen: blue, and wide enough to show beside the arrow.
pub fn frozen(s: f32) -> Pixmap {
    let side = (FROZEN * s).round().max(1.0);
    let mut map = Pixmap::new(side as u32, side as u32).expect("a size above zero");
    let c = side / 2.0;
    circle(&mut map, c, c, 14.0 * s, &paint(40, 130, 255, 110));
    ring(&mut map, c, c, 14.0 * s, 3.0 * s, &paint(40, 130, 255, 255));
    map
}

pub fn message(line: &str, s: f32) -> Pixmap {
    let (w, h) = ((MESSAGE.0 * s).round().max(1.0), (MESSAGE.1 * s).round().max(1.0));
    let mut map = Pixmap::new(w as u32, h as u32).expect("a size above zero");
    let r = h / 2.0;
    let back = paint(18, 21, 28, 240);
    if let Some(bar) = Rect::from_xywh(r, 0.0, w - h, h) {
        map.fill_rect(bar, &Paint { anti_alias: false, ..back.clone() }, Transform::identity(), None);
    }
    // the round ends: half circles, so that nothing is painted twice
    for (x, sign) in [(r, -1.0), (w - r, 1.0)] {
        let mut path = PathBuilder::new();
        let k = r * 0.5523 * sign;
        path.move_to(x, 0.0);
        path.cubic_to(x + k, 0.0, x + r * sign, r - r * 0.5523, x + r * sign, r);
        path.cubic_to(x + r * sign, r + r * 0.5523, x + k, h, x, h);
        path.close();
        if let Some(path) = path.finish() {
            map.fill_path(&path, &back, FillRule::Winding, Transform::identity(), None);
        }
    }
    let size = if line.len() > 34 { 14.0 } else { 18.0 };
    text(&mut map, line, w / 2.0, h / 2.0, size * s, [235, 238, 245]);
    map
}

/// The place the pointer is tied to: a small solid dot, with an edge to show on any colour.
pub fn hook(s: f32) -> Pixmap {
    let side = (HOOK * s).round().max(1.0);
    let mut map = Pixmap::new(side as u32, side as u32).expect("a size above zero");
    let c = side / 2.0;
    circle(&mut map, c, c, 4.5 * s, &paint(20, 22, 28, 255));
    circle(&mut map, c, c, 3.0 * s, &paint(255, 150, 40, 255));
    map
}

/// The app's picture, for the tray and the program file.
pub fn icon(side: u32) -> Pixmap {
    let mut map = Pixmap::new(side, side).expect("a size above zero");
    let s = side as f32 / 32.0;
    circle(&mut map, 16.0 * s, 16.0 * s, 15.5 * s, &paint(28, 34, 48, 255));
    for (i, rgb) in [[110, 175, 255], [255, 210, 80], [255, 125, 115], [130, 225, 130]].into_iter().enumerate() {
        let (sin, cos) = (i as f32 * std::f32::consts::FRAC_PI_2).sin_cos();
        let p = paint(rgb[0], rgb[1], rgb[2], 255);
        circle(&mut map, (16.0 - cos * 9.0) * s, (16.0 - sin * 9.0) * s, 4.2 * s, &p);
    }
    circle(&mut map, 16.0 * s, 16.0 * s, 3.0 * s, &paint(240, 243, 250, 255));
    map
}

/// Where the keyboard goes: its centre and its size (1 is normal). `avoid` is a part of the
/// screen where nothing can be drawn over: then it goes beside that, smaller if it has to.
fn place(screen: SDL_Rect, avoid: Option<SDL_Rect>, full: f32, scale: f32) -> ((f32, f32), f32) {
    const SMALLEST: f32 = 0.6; // still readable
    let (left, right) = (screen.x as f32, (screen.x + screen.w) as f32);
    let bottom = (screen.y + screen.h) as f32 - 60.0 * scale;
    let mut at = ((left + right) / 2.0, bottom - full / 2.0);
    let mut size = 1.0;
    if let Some(a) = avoid {
        let (a_left, a_right) = (a.x as f32, (a.x + a.w) as f32);
        let hit = a_left < at.0 + full / 2.0 && a_right > at.0 - full / 2.0
            && (a.y + a.h) as f32 > bottom - full;
        let (before, after) = (a_left - left, right - a_right);
        if hit {
            size = (before.max(after) / full).clamp(SMALLEST, 1.0);
            let half = full * size / 2.0;
            // next to the menu, but never off the screen
            at.0 = if after >= before {
                (a_right + half).min(right - half)
            } else {
                (a_left - half).max(left + half)
            };
            at.1 = bottom - half;
        }
    }
    (at, size)
}

struct Layer {
    window: *mut SDL_Window,
    #[cfg(not(windows))]
    renderer: *mut SDL_Renderer,
    shown: bool,
}

impl Layer {
    fn new((w, h): (f32, f32)) -> Result<Self, String> {
        unsafe {
            let flags = SDL_WINDOW_HIDDEN
                | SDL_WINDOW_BORDERLESS
                | SDL_WINDOW_TRANSPARENT
                | SDL_WINDOW_ALWAYS_ON_TOP
                | SDL_WINDOW_NOT_FOCUSABLE
                | SDL_WINDOW_UTILITY
                | SDL_WINDOW_HIGH_PIXEL_DENSITY;
            let window =
                SDL_CreateWindow(c"mormiController overlay".as_ptr(), w as i32, h as i32, flags);
            if window.is_null() {
                return Err(crate::sdl_error("overlay window"));
            }
            platform::init_window(window);
            #[cfg(not(windows))]
            let renderer = SDL_CreateRenderer(window, null());
            #[cfg(not(windows))]
            if renderer.is_null() {
                return Err(crate::sdl_error("overlay renderer"));
            }
            Ok(Self {
                window,
                #[cfg(not(windows))]
                renderer,
                shown: false,
            })
        }
    }

    fn hide(&mut self) {
        if self.shown {
            unsafe { SDL_HideWindow(self.window) };
            self.shown = false;
        }
    }

    /// Pixels per unit of the window (2 on a Retina screen, 1 elsewhere).
    fn density(&self) -> f32 {
        unsafe { SDL_GetWindowPixelDensity(self.window) }.max(1.0)
    }

    fn show(&mut self, centre: (f32, f32), size: (f32, f32), map: &Pixmap) {
        let (x, y) = ((centre.0 - size.0 / 2.0).round() as i32, (centre.1 - size.1 / 2.0).round() as i32);
        unsafe {
            let size = (size.0.round() as i32, size.1.round() as i32);
            let (mut w, mut h) = (0, 0);
            SDL_GetWindowSize(self.window, &mut w, &mut h);
            if (w, h) != size {
                SDL_SetWindowSize(self.window, size.0, size.1);
                #[cfg(target_os = "linux")]
                platform::init_window(self.window);
            }
            SDL_SetWindowPosition(self.window, x, y);
            #[cfg(windows)]
            {
                if !self.shown {
                    SDL_ShowWindow(self.window);
                }
                platform::present(self.window, x, y, map.width() as i32, map.height() as i32, map.data());
            }
            #[cfg(not(windows))]
            {
                SDL_SetRenderDrawColor(self.renderer, 0, 0, 0, 0);
                SDL_RenderClear(self.renderer);
                let (w, h) = (map.width() as i32, map.height() as i32);
                let data = map.data().as_ptr().cast_mut().cast();
                let surface = SDL_CreateSurfaceFrom(w, h, SDL_PIXELFORMAT_RGBA32, data, w * 4);
                let texture = SDL_CreateTextureFromSurface(self.renderer, surface);
                SDL_SetTextureBlendMode(texture, SDL_BLENDMODE_BLEND_PREMULTIPLIED);
                SDL_RenderTexture(self.renderer, texture, null(), null());
                SDL_RenderPresent(self.renderer);
                SDL_DestroyTexture(texture);
                SDL_DestroySurface(surface);
                if !self.shown {
                    SDL_ShowWindow(self.window);
                }
            }
        }
        self.shown = true;
    }
}

pub struct Overlay {
    hook: Layer,
    keyboard: Layer,
    frozen: Layer,
    message: Layer,
    drawn: (View, f32, Option<(i32, i32, i32, i32)>),
    said: Option<String>,
}

impl Overlay {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            hook: Layer::new((HOOK, HOOK))?,
            keyboard: Layer::new((KEYBOARD, KEYBOARD))?,
            frozen: Layer::new((FROZEN, FROZEN))?,
            message: Layer::new(MESSAGE)?,
            said: None,
            drawn: (View::Hidden, 0.0, None),
        })
    }

    /// Where the keyboard is on the screen (self-test only).
    #[cfg(windows)]
    pub fn keyboard_place(&self) -> SDL_Rect {
        let mut r = SDL_Rect::default();
        unsafe {
            SDL_GetWindowPosition(self.keyboard.window, &mut r.x, &mut r.y);
            SDL_GetWindowSize(self.keyboard.window, &mut r.w, &mut r.h);
        }
        r
    }

    /// `screen`: the display the pointer is on.
    pub fn update(&mut self, view: View, screen: SDL_Rect, scale: f32) {
        let avoid = if matches!(view, View::Keyboard { .. } | View::Roster { .. }) { platform::panel() } else { None };
        let now = (view, scale, avoid.map(|r| (r.x, r.y, r.w, r.h)));
        if self.drawn == now {
            return;
        }
        self.drawn = now;
        if !matches!(view, View::Hook { .. }) {
            self.hook.hide();
        }
        if !matches!(view, View::Keyboard { .. } | View::Roster { .. }) {
            self.keyboard.hide();
        }
        if !matches!(view, View::Frozen { .. }) {
            self.frozen.hide();
        }
        match view {
            View::Hidden => {}
            View::Frozen { at } => {
                let map = frozen(scale * self.frozen.density());
                self.frozen.show(at, (FROZEN * scale, FROZEN * scale), &map);
            }
            View::Hook { anchor } => {
                let map = hook(scale * self.hook.density());
                self.hook.show(anchor, (HOOK * scale, HOOK * scale), &map);
            }
            View::Keyboard { group, shift, symbols, swapped } => {
                let (centre, size) = place(screen, avoid, KEYBOARD * scale, scale);
                let side = KEYBOARD * scale * size;
                let map = keyboard(group, shift, symbols, swapped, scale * size * self.keyboard.density());
                self.keyboard.show(centre, (side, side), &map);
            }
            View::Roster { group, once, locked, more } => {
                let (centre, size) = place(screen, avoid, WHEEL * scale, scale);
                let side = WHEEL * scale * size;
                let map = roster(group, once, locked, more, scale * size * self.keyboard.density());
                self.keyboard.show(centre, (side, side), &map);
            }
        }
    }

    /// A line in the bottom right corner of the display with the pointer, above the taskbar.
    pub fn message(&mut self, line: Option<String>, cursor: (f32, f32), scale: f32) {
        if self.said == line {
            return;
        }
        match &line {
            None => self.message.hide(),
            Some(text) => unsafe {
                let at = SDL_Point { x: cursor.0 as i32, y: cursor.1 as i32 };
                let mut r = SDL_Rect::default();
                SDL_GetDisplayUsableBounds(SDL_GetDisplayForPoint(&at), &mut r);
                let size = (MESSAGE.0 * scale, MESSAGE.1 * scale);
                let gap = 24.0 * scale;
                let centre =
                    ((r.x + r.w) as f32 - gap - size.0 / 2.0, (r.y + r.h) as f32 - gap - size.1 / 2.0);
                let map = message(text, scale * self.message.density());
                self.message.show(centre, size, &map);
            },
        }
        self.said = line;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: i32, y: i32, w: i32, h: i32) -> SDL_Rect {
        SDL_Rect { x, y, w, h }
    }

    #[test]
    fn the_keyboard_keeps_clear_of_the_start_menu() {
        let screen = rect(0, 0, 1920, 1080);
        assert_eq!(place(screen, None, 440.0, 1.0), ((960.0, 800.0), 1.0));
        // in the middle: beside it, full size
        let (at, size) = place(screen, Some(rect(560, 300, 800, 720)), 440.0, 1.0);
        assert!(size == 1.0 && at.0 - 220.0 >= 1360.0 && at.0 + 220.0 <= 1920.0, "{at:?}");
        // at the left edge
        let (at, size) = place(screen, Some(rect(0, 300, 800, 720)), 440.0, 1.0);
        assert!(size == 1.0 && at.0 - 220.0 >= 800.0, "{at:?}");
        // at the right edge of a second screen
        let (at, _) = place(rect(1920, 0, 1920, 1080), Some(rect(3040, 300, 800, 720)), 440.0, 1.0);
        assert!(at.0 + 220.0 <= 3040.0 && at.0 - 220.0 >= 1920.0, "{at:?}");
        // 150%: the gap is narrow, so it shrinks and stays on the screen
        let (at, size) = place(screen, Some(rect(480, 200, 960, 820)), 660.0, 1.5);
        assert!((0.6..1.0).contains(&size) && at.0 - 330.0 * size >= 1440.0 - 1.0, "{at:?} {size}");
        assert!(at.0 + 330.0 * size <= 1920.0);
        // something at the top is not in the way
        assert_eq!(place(screen, Some(rect(560, 0, 800, 300)), 440.0, 1.0).1, 1.0);
        assert_eq!(place(screen, Some(rect(560, 0, 800, 300)), 440.0, 1.0).0.0, 960.0);
    }
}
