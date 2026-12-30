//! The pictures on the screen: the hook's anchor and the radial keyboard.

use crate::core::{FACE, GROUPS, View, btn, letter};
use crate::platform;
use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use sdl3_sys::everything::*;
#[cfg(not(windows))]
use std::ptr::null;
use tiny_skia::*;

const KEYBOARD: f32 = 440.0;
const HOOK: f32 = 12.0;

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

pub fn keyboard(group: Option<usize>, shift: bool, symbols: bool, s: f32) -> Pixmap {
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
        None => &["RT space", "LB delete", "LT shift", "RB symbols", "A enter  B close"],
    };
    for (i, line) in lines.iter().enumerate() {
        let y = c + (i as f32 - (lines.len() - 1) as f32 / 2.0) * 21.0 * s;
        text(&mut map, line, c, y, 17.0 * s, grey);
    }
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
fn place(screen: SDL_Rect, avoid: Option<SDL_Rect>, scale: f32) -> ((f32, f32), f32) {
    const SMALLEST: f32 = 0.6; // still readable
    let full = KEYBOARD * scale;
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
    fn new(side: f32) -> Result<Self, String> {
        unsafe {
            let flags = SDL_WINDOW_HIDDEN
                | SDL_WINDOW_BORDERLESS
                | SDL_WINDOW_TRANSPARENT
                | SDL_WINDOW_ALWAYS_ON_TOP
                | SDL_WINDOW_NOT_FOCUSABLE
                | SDL_WINDOW_UTILITY
                | SDL_WINDOW_HIGH_PIXEL_DENSITY;
            let window =
                SDL_CreateWindow(c"mormiController overlay".as_ptr(), side as i32, side as i32, flags);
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

    fn show(&mut self, centre: (f32, f32), side: f32, map: &Pixmap) {
        let (x, y) = ((centre.0 - side / 2.0).round() as i32, (centre.1 - side / 2.0).round() as i32);
        unsafe {
            let side = side.round() as i32;
            let (mut w, mut h) = (0, 0);
            SDL_GetWindowSize(self.window, &mut w, &mut h);
            if (w, h) != (side, side) {
                SDL_SetWindowSize(self.window, side, side);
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
    drawn: (View, f32, Option<(i32, i32, i32, i32)>),
}

impl Overlay {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            hook: Layer::new(HOOK)?,
            keyboard: Layer::new(KEYBOARD)?,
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
        let avoid = if matches!(view, View::Keyboard { .. }) { platform::panel() } else { None };
        let now = (view, scale, avoid.map(|r| (r.x, r.y, r.w, r.h)));
        if self.drawn == now {
            return;
        }
        self.drawn = now;
        match view {
            View::Hidden => {
                self.hook.hide();
                self.keyboard.hide();
            }
            View::Hook { anchor } => {
                self.keyboard.hide();
                let map = hook(scale * self.hook.density());
                self.hook.show(anchor, HOOK * scale, &map);
            }
            View::Keyboard { group, shift, symbols } => {
                self.hook.hide();
                let (centre, size) = place(screen, avoid, scale);
                let map = keyboard(group, shift, symbols, scale * size * self.keyboard.density());
                self.keyboard.show(centre, KEYBOARD * scale * size, &map);
            }
        }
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
        assert_eq!(place(screen, None, 1.0), ((960.0, 800.0), 1.0));
        // in the middle: beside it, full size
        let (at, size) = place(screen, Some(rect(560, 300, 800, 720)), 1.0);
        assert!(size == 1.0 && at.0 - 220.0 >= 1360.0 && at.0 + 220.0 <= 1920.0, "{at:?}");
        // at the left edge
        let (at, size) = place(screen, Some(rect(0, 300, 800, 720)), 1.0);
        assert!(size == 1.0 && at.0 - 220.0 >= 800.0, "{at:?}");
        // at the right edge of a second screen
        let (at, _) = place(rect(1920, 0, 1920, 1080), Some(rect(3040, 300, 800, 720)), 1.0);
        assert!(at.0 + 220.0 <= 3040.0 && at.0 - 220.0 >= 1920.0, "{at:?}");
        // 150%: the gap is narrow, so it shrinks and stays on the screen
        let (at, size) = place(screen, Some(rect(480, 200, 960, 820)), 1.5);
        assert!((0.6..1.0).contains(&size) && at.0 - 330.0 * size >= 1440.0 - 1.0, "{at:?} {size}");
        assert!(at.0 + 330.0 * size <= 1920.0);
        // something at the top is not in the way
        assert_eq!(place(screen, Some(rect(560, 0, 800, 300)), 1.0).1, 1.0);
        assert_eq!(place(screen, Some(rect(560, 0, 800, 300)), 1.0).0.0, 960.0);
    }
}
