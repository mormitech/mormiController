use crate::core::{Action, Key, Mouse, WindowOp, mods};
use crate::detect::Front;
use sdl3_sys::properties::SDL_GetPointerProperty;
use sdl3_sys::rect::SDL_Rect;
use sdl3_sys::video::*;
use std::mem::{size_of, zeroed};
use std::ptr::null_mut;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::{IsUserAnAdmin, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Default)]
pub struct Output {
    wheel: (f32, f32),
    /// Modifiers that are down, and whether a key was pressed meanwhile.
    mods: u8,
    used: bool,
}

fn mouse(dx: i32, dy: i32, data: i32, flags: u32) {
    let mi = MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: 0 };
    let input = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } };
    unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) };
}

fn key(vk: u16, scan: u16, flags: u32) {
    let both = [flags, flags | KEYEVENTF_KEYUP].map(|f| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: f, time: 0, dwExtraInfo: 0 },
        },
    });
    unsafe { SendInput(2, both.as_ptr(), size_of::<INPUT>() as i32) };
}

fn hold(vk: u16, scan: u16, flags: u32, down: bool) {
    let ki = KEYBDINPUT {
        wVk: vk,
        wScan: scan,
        dwFlags: flags | if down { 0 } else { KEYEVENTF_KEYUP },
        time: 0,
        dwExtraInfo: 0,
    };
    let input = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } };
    unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) };
}

/// The virtual key, the scan code (games read that one) and the flags.
fn code(k: Key) -> (u16, u16, u32) {
    let (vk, flags) = match k {
        Key::Enter => (VK_RETURN, 0),
        Key::Escape => (VK_ESCAPE, 0),
        Key::Backspace => (VK_BACK, 0),
        Key::Up => (VK_UP, KEYEVENTF_EXTENDEDKEY),
        Key::Down => (VK_DOWN, KEYEVENTF_EXTENDEDKEY),
        Key::Left => (VK_LEFT, KEYEVENTF_EXTENDEDKEY),
        Key::Right => (VK_RIGHT, KEYEVENTF_EXTENDEDKEY),
        Key::Tab => (VK_TAB, 0),
        Key::Delete => (VK_DELETE, KEYEVENTF_EXTENDEDKEY),
        Key::Home => (VK_HOME, KEYEVENTF_EXTENDEDKEY),
        Key::End => (VK_END, KEYEVENTF_EXTENDEDKEY),
        Key::PageUp => (VK_PRIOR, KEYEVENTF_EXTENDEDKEY),
        Key::PageDown => (VK_NEXT, KEYEVENTF_EXTENDEDKEY),
        Key::F(n) => (VK_F1 + n as u16 - 1, 0),
        Key::Space => (VK_SPACE, 0),
        Key::Insert => (VK_INSERT, KEYEVENTF_EXTENDEDKEY),
        Key::CapsLock => (VK_CAPITAL, 0),
        Key::NumLock => (VK_NUMLOCK, KEYEVENTF_EXTENDEDKEY),
        Key::ScrollLock => (VK_SCROLL, 0),
        Key::Pause => (VK_PAUSE, 0),
        Key::PrintScreen => (VK_SNAPSHOT, KEYEVENTF_EXTENDEDKEY),
        Key::Menu => (VK_APPS, KEYEVENTF_EXTENDEDKEY),
        Key::PlayPause => (VK_MEDIA_PLAY_PAUSE, KEYEVENTF_EXTENDEDKEY),
        Key::Stop => (VK_MEDIA_STOP, KEYEVENTF_EXTENDEDKEY),
        Key::Previous => (VK_MEDIA_PREV_TRACK, KEYEVENTF_EXTENDEDKEY),
        Key::Next => (VK_MEDIA_NEXT_TRACK, KEYEVENTF_EXTENDEDKEY),
        Key::Mute => (VK_VOLUME_MUTE, KEYEVENTF_EXTENDEDKEY),
        Key::VolumeUp => (VK_VOLUME_UP, KEYEVENTF_EXTENDEDKEY),
        Key::VolumeDown => (VK_VOLUME_DOWN, KEYEVENTF_EXTENDEDKEY),
    };
    (vk, unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16, flags)
}

fn alt(down: bool) {
    hold(VK_LMENU, 0x38, 0, down);
}

/// Acts on the window in front, but never on the desktop or the taskbar.
fn window(op: WindowOp) {
    unsafe {
        let hwnd = GetForegroundWindow();
        let shell = ["Progman", "WorkerW", "Shell_TrayWnd", "Windows.UI.Core.CoreWindow", ""];
        if hwnd.is_null() || shell.contains(&class_of(hwnd).as_str()) {
            return;
        }
        let command = match op {
            WindowOp::Minimize => SC_MINIMIZE,
            WindowOp::Maximize if IsZoomed(hwnd) != 0 => SC_RESTORE,
            WindowOp::Maximize => SC_MAXIMIZE,
            WindowOp::Close => SC_CLOSE,
            // there is no command for it; most programs that can do it listen to F11
            WindowOp::FullScreen => return key(VK_F11, 0x57, 0),
        };
        PostMessageW(hwnd, WM_SYSCOMMAND, command as usize, 0);
    }
}

impl Output {
    /// A character as the key of the layout in front, so that Ctrl + C is what programs expect.
    fn shortcut(&self, c: char) {
        let found = unsafe {
            let thread = GetWindowThreadProcessId(GetForegroundWindow(), null_mut());
            VkKeyScanExW(c as u32 as u16, GetKeyboardLayout(thread))
        };
        let (vk, shift) = if found == -1 {
            (c.to_ascii_uppercase() as u16, false)
        } else {
            (found as u16 & 0xff, found & 0x100 != 0 && self.mods & mods::SHIFT == 0)
        };
        let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16;
        if shift {
            hold(VK_LSHIFT, 0x2a, 0, true);
        }
        key(vk, scan, 0);
        if shift {
            hold(VK_LSHIFT, 0x2a, 0, false);
        }
    }

    pub fn new() -> Result<Self, String> {
        Ok(Self::default())
    }

    pub fn send(&mut self, action: &Action) {
        match *action {
            Action::MoveTo(x, y) => {
                // absolute over all monitors, 0..65536; the middle of the pixel, so that
                // Windows rounds back to the same one
                let [vx, vy, vw, vh] = [
                    SM_XVIRTUALSCREEN,
                    SM_YVIRTUALSCREEN,
                    SM_CXVIRTUALSCREEN,
                    SM_CYVIRTUALSCREEN,
                ]
                .map(|m| unsafe { GetSystemMetrics(m) } as i64);
                let abs = |v: f32, start: i64, len: i64| {
                    (((v.floor() as i64 - start) * 65536 + 32768) / len.max(1)) as i32
                };
                mouse(
                    abs(x, vx, vw),
                    abs(y, vy, vh),
                    0,
                    MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                );
            }
            Action::Button(m, down) => mouse(
                0,
                0,
                0,
                match (m, down) {
                    (Mouse::Left, true) => MOUSEEVENTF_LEFTDOWN,
                    (Mouse::Left, false) => MOUSEEVENTF_LEFTUP,
                    (Mouse::Right, true) => MOUSEEVENTF_RIGHTDOWN,
                    (Mouse::Right, false) => MOUSEEVENTF_RIGHTUP,
                    (Mouse::Middle, true) => MOUSEEVENTF_MIDDLEDOWN,
                    (Mouse::Middle, false) => MOUSEEVENTF_MIDDLEUP,
                },
            ),
            Action::Window(op) => window(op),
            Action::Mods(bits, down) => {
                if !down && !self.used && bits & (mods::ALT | mods::SUPER) != 0 {
                    // let go of alone, they open a menu: an unassigned key prevents it
                    key(0xe8, 0, 0);
                }
                for (bit, vk, scan, flags) in [
                    (mods::CTRL, VK_LCONTROL, 0x1d, 0),
                    (mods::SHIFT, VK_LSHIFT, 0x2a, 0),
                    (mods::ALT, VK_LMENU, 0x38, 0),
                    (mods::SUPER, VK_LWIN, 0x5b, KEYEVENTF_EXTENDEDKEY),
                ] {
                    if bits & bit != 0 {
                        hold(vk, scan, flags, down);
                    }
                }
                self.mods = if down { self.mods | bits } else { self.mods & !bits };
                self.used = false;
            }
            Action::Hold(k, down) => {
                let (vk, scan, flags) = code(k);
                hold(vk, scan, flags, down);
            }
            Action::Tap(k) => {
                self.used = true;
                let (vk, scan, flags) = code(k);
                key(vk, scan, flags);
            }
            Action::Switcher(open) => {
                alt(open);
                if open {
                    key(VK_TAB, 0x0f, 0);
                }
            }
            Action::Char(c) if self.mods != 0 => {
                self.used = true;
                self.shortcut(c);
            }
            Action::Char(c) => {
                for unit in c.encode_utf16(&mut [0; 2]) {
                    key(0, *unit, KEYEVENTF_UNICODE);
                }
            }
            Action::Scroll(x, y) => {
                self.wheel.0 += x * 120.0;
                self.wheel.1 += y * 120.0;
                let (wx, wy) = (self.wheel.0.trunc(), self.wheel.1.trunc());
                self.wheel = (self.wheel.0 - wx, self.wheel.1 - wy);
                if wy != 0.0 {
                    mouse(0, 0, wy as i32, MOUSEEVENTF_WHEEL);
                }
                if wx != 0.0 {
                    mouse(0, 0, wx as i32, MOUSEEVENTF_HWHEEL);
                }
            }
        }
    }
}

pub fn init_app() {}

/// Windows drops input that an ordinary program sends to an administrator's window (Task
/// Manager is one). A scheduled task can start us with those rights without asking each time.
/// The installer registers it, and puts the program where only administrators can change it.
const TASK: &str = "mormiController";

fn schtasks(args: &[&str]) -> Option<std::process::Output> {
    use std::os::windows::process::CommandExt;
    let root = std::env::var("SystemRoot").unwrap_or("C:\\Windows".into());
    std::process::Command::new(format!("{root}\\System32\\schtasks.exe"))
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()
        .filter(|o| o.status.success())
}

pub fn is_admin() -> bool {
    unsafe { IsUserAnAdmin() != 0 }
}

pub fn hand_over() -> bool {
    !is_admin() && schtasks(&["/run", "/tn", TASK]).is_some()
}

/// Does the task start us at login? None when there is no task (not installed).
pub fn login_start() -> Option<bool> {
    let xml = schtasks(&["/query", "/tn", TASK, "/xml"])?.stdout;
    let text: Vec<u8> = xml.into_iter().filter(|b| *b != 0).collect();
    Some(String::from_utf8_lossy(&text).contains("<LogonTrigger>"))
}

/// Creates or replaces the task. Needs administrator rights.
pub fn register(login: bool) -> Result<(), String> {
    let escape = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let var = |name| std::env::var(name).unwrap_or_default();
    let user = escape(&format!("{}\\{}", var("USERDOMAIN"), var("USERNAME")));
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let trigger = if login {
        format!("<LogonTrigger><Enabled>true</Enabled><UserId>{user}</UserId></LogonTrigger>")
    } else {
        String::new()
    };
    // the defaults would stop it on battery and after three days, and give it a low priority
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Triggers>{trigger}</Triggers>
  <Principals><Principal id="Author"><UserId>{user}</UserId><LogonType>InteractiveToken</LogonType><RunLevel>HighestAvailable</RunLevel></Principal></Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
  </Settings>
  <Actions Context="Author"><Exec><Command>{}</Command><Arguments>--from-task</Arguments></Exec></Actions>
</Task>"#,
        escape(&exe.to_string_lossy())
    );
    // next to the program, not in the temp folder: nobody else can change it on the way
    let file = exe.with_file_name("task.xml");
    let bytes: Vec<u8> = "\u{feff}".encode_utf16().chain(xml.encode_utf16()).flat_map(u16::to_le_bytes).collect();
    std::fs::write(&file, bytes).map_err(|e| format!("{}: {e}", file.display()))?;
    let made = schtasks(&["/create", "/f", "/tn", TASK, "/xml", &file.to_string_lossy()]);
    let _ = std::fs::remove_file(&file);
    made.map(|_| ()).ok_or("the task could not be created".into())
}

/// Through Explorer, so that the browser does not get our administrator rights.
pub fn open_page(url: &std::ffi::CStr) {
    let _ = std::process::Command::new("explorer.exe").arg(url.to_string_lossy().as_ref()).spawn();
}

/// The one that comes with Windows, not whatever is first in the path.
pub const CURL: &str = "C:\\Windows\\System32\\curl.exe";
pub const CAN_UPDATE: bool = true;

/// Starts the installer without questions. It stops us and starts the new version.
pub fn run_setup(setup: &std::path::Path) -> Result<(), String> {
    std::process::Command::new(setup)
        .args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/update=1"])
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn message(text: &str, flags: u32) -> i32 {
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let flags = flags | MB_SETFOREGROUND | MB_TOPMOST;
    unsafe { MessageBoxW(null_mut(), wide(text).as_ptr(), wide("mormiController").as_ptr(), flags) }
}

/// Waits for the answer: not for the main thread.
pub fn tell(text: &str) {
    message(text, MB_OK | MB_ICONINFORMATION);
}

pub fn ask(text: &str) -> bool {
    message(text, MB_YESNO | MB_ICONQUESTION) == IDYES
}

fn class_of(hwnd: HWND) -> String {
    let mut class = [0u16; 64];
    let n = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) }.max(0) as usize;
    String::from_utf16_lossy(&class[..n])
}

/// The Start menu, search and the other panels of the taskbar are in a layer of their own above
/// every ordinary window, "topmost" or not. Only signed accessibility programs get over them.
/// Store apps have a frame window around theirs, so a bare CoreWindow in front is such a panel.
pub fn panel() -> Option<SDL_Rect> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() || class_of(hwnd) != "Windows.UI.Core.CoreWindow" {
            return None;
        }
        let mut r: RECT = zeroed();
        (GetWindowRect(hwnd, &mut r) != 0)
            .then(|| SDL_Rect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top })
    }
}

/// (self-test only)
pub fn alt_is_down() -> bool {
    unsafe { GetAsyncKeyState(VK_MENU as i32) < 0 }
}

/// Opens or closes the Start menu (self-test only).
pub fn press_start() {
    key(VK_LWIN, 0, KEYEVENTF_EXTENDEDKEY);
}

static STEP: OnceLock<fn()> = OnceLock::new();
static TIMER: AtomicUsize = AtomicUsize::new(0);

unsafe extern "system" fn on_timer(_: HWND, _: u32, _: usize, _: u32) {
    if let Some(step) = STEP.get() {
        step();
    }
}

/// The timer runs only between these two messages, so it costs nothing otherwise.
unsafe extern "system" fn on_message(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if code >= 0 {
            match (*(l as *const CWPSTRUCT)).message {
                WM_ENTERMENULOOP => {
                    let old = TIMER.swap(SetTimer(null_mut(), 0, USER_TIMER_MINIMUM, Some(on_timer)), Ordering::Relaxed);
                    if old != 0 {
                        KillTimer(null_mut(), old);
                    }
                }
                WM_EXITMENULOOP => {
                    KillTimer(null_mut(), TIMER.swap(0, Ordering::Relaxed));
                }
                _ => {}
            }
        }
        CallNextHookEx(null_mut(), code, w, l)
    }
}

/// Sees the messages of our own main thread only.
pub fn init_menus(step: fn()) {
    let _ = STEP.set(step);
    unsafe { SetWindowsHookExW(WH_CALLWNDPROC, Some(on_message), null_mut(), GetCurrentThreadId()) };
}

/// Opens our real tray menu at the pointer, as a right click on the icon does (self-test only).
pub fn open_test_menu() {
    let class: Vec<u16> = "SDL_TRAY\0".encode_utf16().collect();
    unsafe {
        let mut at: POINT = zeroed();
        GetCursorPos(&mut at);
        let mut tray = null_mut();
        loop {
            tray = FindWindowExW(null_mut(), tray, class.as_ptr(), null_mut());
            if tray.is_null() {
                return;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(tray, &mut pid);
            if pid == std::process::id() {
                let place = (at.x as u16 as usize) | (at.y as u16 as usize) << 16;
                PostMessageW(tray, WM_USER + 1, place, WM_CONTEXTMENU as LPARAM);
                return;
            }
        }
    }
}

static OWN: OnceLock<u32> = OnceLock::new();

unsafe extern "system" fn on_key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let gamepad = VK_GAMEPAD_A as u32..=VK_GAMEPAD_RIGHT_THUMBSTICK_LEFT as u32;
        if code >= 0 && gamepad.contains(&(*(l as *const KBDLLHOOKSTRUCT)).vkCode) {
            return 1; // swallowed
        }
        CallNextHookEx(null_mut(), code, w, l)
    }
}

/// Windows turns the controller into key presses of its own (VK_GAMEPAD_...) for the window
/// switcher, the Start menu and Store apps: the stick would move the selection as well as the
/// pointer, and the D-pad would move twice. While we are in charge those keys are swallowed.
/// Games are not affected: they read the controller itself, and we are paused then anyway.
pub fn own_controller(on: bool) {
    // a thread of its own: every key press waits for the hook to answer
    let thread = *OWN.get_or_init(|| {
        let (tell, hear) = std::sync::mpsc::channel();
        std::thread::spawn(move || unsafe {
            let mut m: MSG = zeroed();
            PeekMessageW(&mut m, null_mut(), 0, 0, PM_NOREMOVE); // makes the message queue
            let _ = tell.send(GetCurrentThreadId());
            let mut hook: HHOOK = null_mut();
            while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
                if m.message != WM_APP {
                    continue;
                }
                if m.wParam != 0 && hook.is_null() {
                    hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), null_mut(), 0);
                } else if m.wParam == 0 && !hook.is_null() {
                    UnhookWindowsHookEx(hook);
                    hook = null_mut();
                }
            }
        });
        hear.recv().unwrap_or(0)
    });
    unsafe { PostThreadMessageW(thread, WM_APP, on as usize, 0) };
}

pub fn allowed(_ask: bool) -> bool {
    true
}

pub fn attach_console() {
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

pub fn front() -> Option<Front> {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return None;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let mut front = Front { pid, ..Front::default() };
        // the least access there is: enough for the path, and anti-cheat leaves it alone
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if !process.is_null() {
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            if QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len) != 0 {
                front.path = Some(String::from_utf16_lossy(&buf[..len as usize]).into());
            }
            CloseHandle(process);
        }
        let class = class_of(hwnd);
        // the desktop itself covers the screen too, and so does the window switcher
        let shell = ["Progman", "WorkerW", "XamlExplorerHostIslandWindow", "MultitaskingViewFrame", "ForegroundStaging"];
        if !shell.contains(&class.as_str()) {
            let mut state = 0;
            let exclusive = SHQueryUserNotificationState(&mut state) == 0
                && state == QUNS_RUNNING_D3D_FULL_SCREEN;
            let mut info: MONITORINFO = zeroed();
            info.cbSize = size_of::<MONITORINFO>() as u32;
            let mut r: RECT = zeroed();
            let m = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let covers = GetMonitorInfoW(m, &mut info) != 0
                && GetWindowRect(hwnd, &mut r) != 0
                && r.left <= info.rcMonitor.left
                && r.top <= info.rcMonitor.top
                && r.right >= info.rcMonitor.right
                && r.bottom >= info.rcMonitor.bottom;
            // a maximized window with a title bar can reach over the edges as well
            let titled = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION;
            front.fullscreen = exclusive || (covers && !titled);
        }
        Some(front)
    }
}

fn hwnd(window: *mut SDL_Window) -> HWND {
    unsafe {
        SDL_GetPointerProperty(
            SDL_GetWindowProperties(window),
            SDL_PROP_WINDOW_WIN32_HWND_POINTER,
            null_mut(),
        )
    }
}

pub fn init_window(window: *mut SDL_Window) {
    unsafe {
        let hwnd = hwnd(window);
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let style = style | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, style as isize);
    }
}

/// Puts a picture (premultiplied RGBA) on the screen as the whole window. A layered window
/// needs no graphics driver features, so this works on any machine.
pub fn present(window: *mut SDL_Window, x: i32, y: i32, w: i32, h: i32, rgba: &[u8]) {
    unsafe {
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let mut info: BITMAPINFO = zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top row first
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..zeroed()
        };
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if !bitmap.is_null() {
            let to = std::slice::from_raw_parts_mut(bits as *mut u8, rgba.len());
            for (d, s) in to.chunks_exact_mut(4).zip(rgba.chunks_exact(4)) {
                d.copy_from_slice(&[s[2], s[1], s[0], s[3]]);
            }
            let old = SelectObject(dc, bitmap);
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            UpdateLayeredWindow(
                hwnd(window),
                screen,
                &POINT { x, y },
                &SIZE { cx: w, cy: h },
                dc,
                &POINT { x: 0, y: 0 },
                0,
                &blend,
                ULW_ALPHA,
            );
            SelectObject(dc, old);
            DeleteObject(bitmap);
        }
        DeleteDC(dc);
        ReleaseDC(null_mut(), screen);
        // stay above windows that became topmost later
        SetWindowPos(hwnd(window), HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}
