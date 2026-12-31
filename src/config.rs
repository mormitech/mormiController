//! The settings file in the user's settings folder: a `name=1` per line, and for each program in
//! which the right stick does not scroll `stick:program=arrows` or `=drag`.

use crate::core::{Settings, Stick};
use sdl3_sys::filesystem::SDL_GetPrefPath;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// By the file name of the program.
pub type Sticks = BTreeMap<String, Stick>;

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
    Settings { swap_triggers: on("swap_triggers"), swap_a: on("swap_a"), other_combo: on("other_combo") }
}

fn print(s: &Settings) -> String {
    let n = |b: bool| b as u8;
    format!("swap_triggers={}\nswap_a={}\nother_combo={}\n", n(s.swap_triggers), n(s.swap_a), n(s.other_combo))
}

fn parse_sticks(text: &str) -> Sticks {
    let line = |l: &str| {
        let (name, stick) = l.trim().strip_prefix("stick:")?.rsplit_once('=')?;
        let stick = match stick {
            "arrows" => Stick::Arrows,
            "drag" => Stick::Drag,
            _ => return None,
        };
        Some((name.to_string(), stick))
    };
    text.lines().filter_map(line).collect()
}

fn print_sticks(sticks: &Sticks) -> String {
    let line = |(name, stick): (&String, &Stick)| match stick {
        Stick::Scroll => String::new(),
        Stick::Arrows => format!("stick:{name}=arrows\n"),
        Stick::Drag => format!("stick:{name}=drag\n"),
    };
    sticks.iter().map(line).collect()
}

pub fn load() -> (Settings, Sticks) {
    let text = file().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default();
    (parse(&text), parse_sticks(&text))
}

pub fn save(settings: &Settings, sticks: &Sticks) {
    let done = file().ok_or("no settings folder".to_string());
    if let Err(e) = done.and_then(|f| std::fs::write(f, print(settings) + &print_sticks(sticks)).map_err(|e| e.to_string())) {
        eprintln!("settings: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stick_is_remembered_for_each_program() {
        let mut sticks = Sticks::from([("a=b c.exe".into(), Stick::Arrows), ("blender".into(), Stick::Drag)]);
        let text = print(&Settings::default()) + &print_sticks(&sticks);
        assert_eq!(parse_sticks(&text), sticks);
        assert_eq!(parse(&text), Settings::default());
        sticks.insert("blender".into(), Stick::Scroll);
        assert_eq!(parse_sticks(&print_sticks(&sticks)).len(), 1, "scrolling needs no line");
    }

    #[test]
    fn settings_survive() {
        for s in [
            Settings::default(),
            Settings { swap_triggers: true, swap_a: false, other_combo: true },
            Settings { swap_triggers: false, swap_a: true, other_combo: false },
        ] {
            assert_eq!(parse(&print(&s)), s);
        }
        assert_eq!(parse("nonsense\r\nswap_a=1\r\n"), Settings { swap_a: true, ..Settings::default() });
    }
}
