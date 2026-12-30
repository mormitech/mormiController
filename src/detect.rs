//! Is the program in front a game that uses the controller? No OS answers this directly
//! (Linux comes close), so signs are combined. Programs are only looked at from outside:
//! their files are read, their memory never is, to stay clear of anti-cheat software.

use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// The program in front, as far as the platform can tell.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Front {
    pub pid: u32,
    /// None when the system does not let us see it.
    pub path: Option<PathBuf>,
    pub fullscreen: bool,
    /// The program has a controller device open. Only Linux can tell.
    pub pad_open: Option<bool>,
}

/// What the files of a program say about it.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Traits {
    /// The controller library it mentions, if any.
    pub library: Option<String>,
    pub known_game: bool,
    /// Browsers and Electron apps carry controller code without being games.
    pub browser: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Verdict {
    Active,
    Pause(&'static str),
}

pub fn decide(front: &Front, traits: &Traits) -> Verdict {
    if traits.browser && !traits.known_game {
        return Verdict::Active;
    }
    if front.pad_open == Some(true) && (front.fullscreen || traits.known_game) {
        return Verdict::Pause("the program has the controller open");
    }
    if front.fullscreen && front.path.is_none() {
        return Verdict::Pause("full screen, and it cannot be inspected");
    }
    if traits.library.is_some() && (front.fullscreen || traits.known_game) {
        return Verdict::Pause("a game with controller support");
    }
    Verdict::Active
}

/// Names of controller libraries, in lower case, as they appear in programs.
const LIBRARIES: [&str; 9] = [
    "xinput1_",
    "xinput9_1_0",
    "gameinput.dll",
    "dinput8.dll",
    "windows.gaming.input",
    "gamecontroller.framework",
    "sdl_gamecontroller",
    "sdl_opengamepad",
    "sdl_joystickopen",
];
/// Files next to a program that mean the same (engines keep the code in a library).
const LIBRARY_FILES: [&str; 7] =
    ["xinput", "sdl2.", "sdl3.", "libsdl2", "libsdl3", "unityplayer.", "gameinput"];
const GAME_FOLDERS: [&str; 7] = [
    "/steamapps/common/",
    "/epic games/",
    "/gog galaxy/games/",
    "/gog games/",
    "/xboxgames/",
    "/ea games/",
    "/ubisoft game launcher/games/",
];
const BROWSER_FILES: [&str; 3] = ["chrome_100_percent.pak", "app.asar", "omni.ja"];
const BROWSERS: [&str; 8] =
    ["chrome", "msedge", "firefox", "safari", "brave", "opera", "vivaldi", "chromium"];

/// Finds the first of `needles` (lower case ASCII) in a file, as plain text or UTF-16.
fn find_in(mut file: impl Read, needles: &[&'static str]) -> Option<&'static str> {
    const KEEP: usize = 128; // more than the longest needle in UTF-16
    let mut buf = vec![0u8; 1 << 20];
    let mut kept = 0;
    loop {
        let n = file.read(&mut buf[kept..]).ok()?;
        if n == 0 {
            return None;
        }
        let end = kept + n;
        buf[kept..end].make_ascii_lowercase();
        // UTF-16 text is the same bytes with zeros between: dropping zeros covers both
        let dense: Vec<u8> = buf[..end].iter().copied().filter(|b| *b != 0).collect();
        for needle in needles {
            if memchr::memmem::find(&dense, needle.as_bytes()).is_some() {
                return Some(needle);
            }
        }
        kept = KEEP.min(end);
        buf.copy_within(end - kept..end, 0);
    }
}

fn names_in(dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    entries.flatten().take(500).map(|e| e.file_name().to_string_lossy().to_lowercase()).collect()
}

pub fn inspect(exe: &Path) -> Traits {
    let full = exe.to_string_lossy().to_lowercase().replace('\\', "/");
    let stem = exe.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
    let dir = exe.parent().unwrap_or(Path::new("/"));
    let mut names = names_in(dir);
    names.extend(names_in(&dir.join("resources")));
    let mut traits = Traits {
        known_game: GAME_FOLDERS.iter().any(|g| full.contains(g)),
        browser: BROWSERS.iter().any(|b| stem.contains(b)),
        ..Traits::default()
    };
    // a macOS app keeps its libraries and description in Contents
    if let Some(contents) = dir.parent().filter(|_| dir.ends_with("Contents/MacOS")) {
        for frameworks in names_in(&contents.join("Frameworks")) {
            traits.browser |= frameworks.contains("electron framework")
                || frameworks.contains("chromium embedded");
            names.push(frameworks);
        }
        names.extend(names_in(&contents.join("Resources")));
        if let Ok(plist) = fs::File::open(contents.join("Info.plist")) {
            traits.known_game |= find_in(plist, &["public.app-category.games", "-games"]).is_some();
        }
        if let Ok(plist) = fs::File::open(contents.join("Info.plist")) {
            if find_in(plist, &["gcsupportscontrolleruserinteraction"]).is_some() {
                traits.library = Some("declares controller support".into());
            }
        }
    }
    traits.browser |= names.iter().any(|n| BROWSER_FILES.contains(&n.as_str()));
    if traits.browser && traits.known_game {
        traits.library = Some("browser engine".into()); // a game made with web technology
    }
    if traits.library.is_none() {
        traits.library =
            names.iter().find(|n| LIBRARY_FILES.iter().any(|l| n.starts_with(l))).cloned();
    }
    if traits.library.is_none() {
        traits.library =
            fs::File::open(exe).ok().and_then(|f| find_in(f, &LIBRARIES)).map(str::to_string);
    }
    traits
}

/// Remembers programs that were already inspected.
#[derive(Default)]
pub struct Inspector(HashMap<PathBuf, Traits>);

impl Inspector {
    pub fn traits(&mut self, front: &Front) -> Traits {
        let Some(path) = &front.path else { return Traits::default() };
        self.0.entry(path.clone()).or_insert_with(|| inspect(path)).clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn front(fullscreen: bool) -> Front {
        Front { pid: 1, path: Some("/x".into()), fullscreen, pad_open: None }
    }
    fn lib(known_game: bool, browser: bool) -> Traits {
        Traits { library: Some("xinput1_".into()), known_game, browser }
    }

    #[test]
    fn the_decision_table() {
        let plain = Traits::default();
        assert_eq!(decide(&front(false), &plain), Verdict::Active);
        assert_eq!(decide(&front(true), &plain), Verdict::Active, "full-screen video");
        assert_eq!(decide(&front(false), &lib(false, false)), Verdict::Active, "ordinary app");
        assert!(matches!(decide(&front(true), &lib(false, false)), Verdict::Pause(_)));
        assert!(matches!(decide(&front(false), &lib(true, false)), Verdict::Pause(_)));
        assert_eq!(decide(&front(true), &lib(false, true)), Verdict::Active, "browser video");
        assert!(matches!(decide(&front(true), &lib(true, true)), Verdict::Pause(_)), "web game");
        let hidden = Front { path: None, ..front(true) };
        assert!(matches!(decide(&hidden, &plain), Verdict::Pause(_)));
        let open = Front { pad_open: Some(true), ..front(true) };
        assert!(matches!(decide(&open, &plain), Verdict::Pause(_)));
    }

    #[test]
    fn finds_names_in_both_encodings_and_across_blocks() {
        let mut data = vec![7u8; (1 << 20) - 4];
        data.extend(b"XInput1_4.dll");
        assert_eq!(find_in(&data[..], &LIBRARIES), Some("xinput1_"));
        let wide: Vec<u8> = "..GameInput.dll".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(find_in(&wide[..], &LIBRARIES), Some("gameinput.dll"));
        assert_eq!(find_in(&b"nothing here"[..], &LIBRARIES), None);
    }
}
