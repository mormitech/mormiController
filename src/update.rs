//! Looking for a new version and installing it. It goes online only when asked to from the tray
//! menu, with the `curl` that all three systems have.

use sha2::{Digest, Sha256};
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};

const REPO: &str = "https://github.com/mormitech/mormiController";
const SETUP: &str = "mormiController-windows-x64-setup.exe";

#[derive(Clone, PartialEq, Debug)]
pub enum State {
    Unknown,
    Checking,
    Newest,
    Available(String),
    Installing(String),
    Failed(String),
}

#[derive(Clone)]
pub struct Updater(Arc<Mutex<State>>);

fn curl(args: &[&str]) -> Result<Vec<u8>, String> {
    let mut command = Command::new(crate::platform::CURL);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000); // no window
    let out = command
        .args(["--proto", "=https", "--proto-redir", "=https", "-fsSL", "--connect-timeout", "15"])
        .args(args)
        .output()
        .map_err(|e| format!("curl: {e}"))?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

/// "https://…/releases/tag/v1.2.3" -> "1.2.3"
fn version_in(url: &str) -> Option<String> {
    let v = url.trim().rsplit_once("/tag/v")?.1;
    parse(v).map(|_| v.to_string())
}

fn parse(v: &str) -> Option<[u32; 3]> {
    let parts: Vec<u32> = v.split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    parts.try_into().ok()
}

fn newer(a: &str, b: &str) -> bool {
    parse(a) > parse(b)
}

/// The newest version: the page of the latest release redirects to it.
fn latest() -> Result<String, String> {
    let sink = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let url = curl(&["-I", "-o", sink, "-w", "%{url_effective}", &format!("{REPO}/releases/latest")])?;
    version_in(&String::from_utf8_lossy(&url)).ok_or("no release found".into())
}

/// Is `file` what the line for `name` in SHA256SUMS.txt says?
fn matches(file: &[u8], sums: &str, name: &str) -> bool {
    let hash: String = Sha256::digest(file).iter().map(|b| format!("{b:02x}")).collect();
    sums.lines().any(|l| {
        let mut words = l.split_whitespace();
        words.next() == Some(&hash) && words.next().map(|n| n.trim_start_matches('*')) == Some(name)
    })
}

/// Downloads a version's installer into `dir` and checks it.
fn download(version: &str, dir: &Path) -> Result<std::path::PathBuf, String> {
    let from = format!("{REPO}/releases/download/v{version}");
    let sums = curl(&[&format!("{from}/SHA256SUMS.txt")])?;
    let setup = curl(&[&format!("{from}/{SETUP}")])?;
    if !matches(&setup, &String::from_utf8_lossy(&sums), SETUP) {
        return Err("the download is damaged".into());
    }
    let path = dir.join("update-setup.exe");
    std::fs::write(&path, setup).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Downloads and starts the installer, which stops this program and starts the new one.
pub fn install(version: &str) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    // the program's own folder: other programs cannot swap the file between check and start
    let setup = download(version, exe.parent().ok_or("no folder")?)?;
    crate::platform::run_setup(&setup)
}

impl Updater {
    pub fn new() -> Self {
        // left over from the last update
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::fs::remove_file(exe.with_file_name("update-setup.exe"));
        }
        Self(Arc::new(Mutex::new(State::Unknown)))
    }

    pub fn state(&self) -> State {
        self.0.lock().map(|s| s.clone()).unwrap_or(State::Unknown)
    }

    fn set(&self, state: State) {
        if let Ok(mut s) = self.0.lock() {
            *s = state;
        }
    }

    /// Looks on another thread: the pointer must keep moving meanwhile. The menu is closed by
    /// then, so the answer comes in a message (where the platform has one).
    pub fn check(&self) {
        if matches!(self.state(), State::Checking | State::Installing(_)) {
            return;
        }
        self.set(State::Checking);
        let me = self.clone();
        std::thread::spawn(move || {
            let own = env!("CARGO_PKG_VERSION");
            match latest() {
                Ok(v) if newer(&v, own) => {
                    me.set(State::Available(v.clone()));
                    let text = format!("Version {v} is available. You have {own}.\n\nUpdate now?");
                    if crate::platform::ask(&text) {
                        me.update();
                    }
                }
                Ok(_) => {
                    me.set(State::Newest);
                    crate::platform::tell(&format!("You have the newest version, {own}."));
                }
                Err(e) => me.fail(&format!("Could not check for updates.\n\n{e}")),
            }
        });
    }

    pub fn update(&self) {
        let State::Available(version) = self.state() else { return };
        if !crate::platform::CAN_UPDATE {
            if let Ok(page) = std::ffi::CString::new(format!("{REPO}/releases/latest")) {
                crate::platform::open_page(&page);
            }
            return;
        }
        self.set(State::Installing(version.clone()));
        let me = self.clone();
        std::thread::spawn(move || {
            if let Err(e) = install(&version) {
                me.fail(&format!("The update did not work.\n\n{e}"));
            }
        });
    }

    fn fail(&self, text: &str) {
        self.set(State::Failed(text.to_string()));
        crate::platform::tell(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(version_in("https://github.com/a/b/releases/tag/v0.10.2\n").as_deref(), Some("0.10.2"));
        assert_eq!(version_in("https://github.com/a/b/releases"), None);
        assert_eq!(version_in("https://x/tag/v1.0.0&calc"), None);
        assert!(newer("0.10.0", "0.9.9") && !newer("0.3.0", "0.3.0") && !newer("0.2.9", "0.3.0"));
    }

    #[test]
    fn checksums() {
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(matches(b"abc", &format!("{abc}  x.exe\n"), "x.exe"));
        assert!(!matches(b"abd", &format!("{abc}  x.exe\n"), "x.exe"));
        assert!(!matches(b"abc", &format!("{abc}  y.exe\n"), "x.exe"));
        assert!(!matches(b"abc", "", "x.exe"));
    }
}
