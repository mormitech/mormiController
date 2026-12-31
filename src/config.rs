//! The settings file: one `name=1` per line, in the user's settings folder.

use crate::core::Settings;
use sdl3_sys::filesystem::SDL_GetPrefPath;
use std::path::PathBuf;

fn file() -> Option<PathBuf> {
    unsafe {
        let path = SDL_GetPrefPath(std::ptr::null(), c"mormiController".as_ptr());
        if path.is_null() {
            return None;
        }
        let folder = std::ffi::CStr::from_ptr(path).to_string_lossy().into_owned();
        sdl3_sys::stdinc::SDL_free(path.cast());
        Some(PathBuf::from(folder).join("settings.txt"))
    }
}

fn parse(text: &str) -> Settings {
    let on = |name: &str| text.lines().any(|l| l.trim() == format!("{name}=1"));
    Settings { swap_triggers: on("swap_triggers"), swap_a: on("swap_a"), other_combo: on("other_combo"), drag: on("drag") }
}

fn print(s: &Settings) -> String {
    let n = |b: bool| b as u8;
    format!("swap_triggers={}\nswap_a={}\nother_combo={}\ndrag={}\n", n(s.swap_triggers), n(s.swap_a), n(s.other_combo), n(s.drag))
}

pub fn load() -> Settings {
    file().and_then(|f| std::fs::read_to_string(f).ok()).map(|t| parse(&t)).unwrap_or_default()
}

pub fn save(settings: &Settings) {
    let done = file().ok_or("no settings folder".to_string());
    if let Err(e) = done.and_then(|f| std::fs::write(f, print(settings)).map_err(|e| e.to_string())) {
        eprintln!("settings: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive() {
        for s in [
            Settings::default(),
            Settings { swap_triggers: true, swap_a: false, other_combo: true, drag: false },
            Settings { swap_triggers: false, swap_a: true, other_combo: false, drag: true },
        ] {
            assert_eq!(parse(&print(&s)), s);
        }
        assert_eq!(parse("nonsense\r\nswap_a=1\r\n"), Settings { swap_a: true, ..Settings::default() });
    }
}
