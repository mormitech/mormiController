//! The pictures on the screen: the hook's band and the radial keyboard.

use crate::core::{FACE, GROUPS, HOOK_MAX, View, btn, letter};
use crate::platform;
use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use sdl3_sys::everything::*;
#[cfg(not(windows))]
use std::ptr::null;
use tiny_skia::*;

const KEYBOARD: f32 = 440.0;
const HOOK: f32 = 2.0 * (HOOK_MAX + 60.0);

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

/// `dx`, `dy`: from the anchor to the pointer.
pub fn hook(dx: f32, dy: f32, label: (i32, i32), locked: bool, s: f32) -> Pixmap {
    let side = (HOOK * s).round().max(1.0);
    let mut map = Pixmap::new(side as u32, side as u32).expect("a size above zero");
    let c = side / 2.0;
    let colour = if locked { [120, 230, 140] } else { [255, 170, 70] };
    let line = paint(colour[0], colour[1], colour[2], 235);
    let dark = paint(0, 0, 0, 120);
    let len = dx.hypot(dy);
    if len > 1.0 {
        let mut p = PathBuilder::new();
        p.move_to(c, c);
        p.line_to(c + dx, c + dy);
        if let Some(path) = p.finish() {
            // a band gets thinner as it is stretched
            let width = (4.5 - 2.5 * len / (HOOK_MAX * s)).max(1.5) * s;
            for (w, p) in [(width + 2.0 * s, &dark), (width, &line)] {
                let stroke = Stroke { width: w, line_cap: LineCap::Round, ..Stroke::default() };
                map.stroke_path(&path, p, &stroke, Transform::identity(), None);
            }
        }
        // the numbers sit on the far side of the anchor, out of the way
        let (tx, ty) = (c - dx / len * 34.0 * s, c - dy / len * 26.0 * s);
        let words = format!("{}, {}", label.0, label.1);
        let half = words.len() as f32 * 4.6 * s;
        if let Some(r) = Rect::from_xywh(tx - half, ty - 10.0 * s, half * 2.0, 20.0 * s) {
            map.fill_rect(r, &paint(18, 21, 28, 215), Transform::identity(), None);
        }
        text(&mut map, &words, tx, ty, 16.0 * s, [235, 238, 245]);
    }
    ring(&mut map, c, c, 8.0 * s, 4.5 * s, &dark);
    ring(&mut map, c, c, 8.0 * s, 2.5 * s, &line);
    circle(&mut map, c, c, 2.0 * s, &line);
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
            if !self.shown {
                SDL_SetWindowPosition(self.window, x, y);
            }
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
    drawn: (View, f32),
}

impl Overlay {
    pub fn new() -> Result<Self, String> {
        Ok(Self {
            hook: Layer::new(HOOK)?,
            keyboard: Layer::new(KEYBOARD)?,
            drawn: (View::Hidden, 0.0),
        })
    }

    /// `screen`: the display the pointer is on.
    pub fn update(&mut self, view: View, screen: SDL_Rect, scale: f32) {
        if self.drawn == (view, scale) {
            return;
        }
        self.drawn = (view, scale);
        match view {
            View::Hidden => {
                self.hook.hide();
                self.keyboard.hide();
            }
            View::Hook { anchor, pos, locked } => {
                self.keyboard.hide();
                let d = self.hook.density();
                let (dx, dy) = (pos.0 - anchor.0, pos.1 - anchor.1);
                let label = (dx.round() as i32, dy.round() as i32);
                let map = hook(dx * d, dy * d, label, locked, scale * d);
                self.hook.show(anchor, HOOK * scale, &map);
            }
            View::Keyboard { group, shift, symbols } => {
                self.hook.hide();
                let map = keyboard(group, shift, symbols, scale * self.keyboard.density());
                let side = KEYBOARD * scale;
                let x = screen.x as f32 + screen.w as f32 / 2.0;
                let y = (screen.y + screen.h) as f32 - side / 2.0 - 60.0 * scale;
                self.keyboard.show((x, y), side, &map);
            }
        }
    }
}
