//! Global Ctrl+Alt shortcuts and the system-tray icon the app lives in while its window is closed.
use crate::config::{EFFECTS, HW_MODES};
use crate::engine::{hw_mode_name, Shared};
use std::ptr::null_mut;
use std::sync::atomic::Ordering;
use std::sync::atomic::{AtomicBool, AtomicIsize};
use std::sync::{Arc, OnceLock};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// (id, virtual key, label, description)
pub const HOTKEYS: &[(i32, u32, &str, &str)] = &[
    (1, 0x27, "Ctrl + Alt + Right", "Next effect"),
    (2, 0x25, "Ctrl + Alt + Left", "Previous effect"),
    (3, 0x26, "Ctrl + Alt + Up", "Brighter"),
    (4, 0x28, "Ctrl + Alt + Down", "Dimmer"),
    (5, 0x4D, "Ctrl + Alt + M", "Switch between the live effect and the keyboard's built-in one"),
    (6, 0x4C, "Ctrl + Alt + L", "Lights on / off"),
    (7, 0x50, "Ctrl + Alt + P", "Next saved profile"),
];

/// Applies a shortcut to the shared settings and returns a short note for the window.
fn act(shared: &Shared, id: i32) -> String {
    let mut c = shared.cfg.lock().unwrap();
    let mut hw_changed = false;
    let msg = match id {
        1 | 2 => {
            let step = if id == 1 { 1 } else { -1 };
            if c.cur.software {
                let n = EFFECTS.len() as i32;
                let i = EFFECTS.iter().position(|e| e.effect == c.cur.effect).unwrap_or(0) as i32;
                let e = &EFFECTS[((i + step).rem_euclid(n)) as usize];
                c.cur.effect = e.effect;
                e.name.to_string()
            } else {
                let n = HW_MODES.len() as i32;
                let i = HW_MODES.iter().position(|m| m.0 == c.cur.hw.mode).unwrap_or(0) as i32;
                c.cur.hw.mode = HW_MODES[((i + step).rem_euclid(n)) as usize].0;
                hw_changed = true;
                format!("Keyboard: {}", hw_mode_name(c.cur.hw.mode))
            }
        }
        3 | 4 => {
            if c.cur.software {
                let d = if id == 3 { 0.1 } else { -0.1 };
                c.cur.brightness = ((c.cur.brightness + d) * 10.0).round().clamp(0.0, 10.0) / 10.0;
                format!("Brightness {:.0}%", c.cur.brightness * 100.0)
            } else {
                let b = c.cur.hw.brightness as i32 + if id == 3 { 1 } else { -1 };
                c.cur.hw.brightness = b.clamp(0, 4) as u8;
                hw_changed = true;
                format!("Brightness {}%", c.cur.hw.brightness as u32 * 25)
            }
        }
        5 => {
            c.cur.software = !c.cur.software;
            hw_changed = true;
            if c.cur.software { "App effects".to_string() } else { format!("Keyboard memory: {}", hw_mode_name(c.cur.hw.mode)) }
        }
        6 => {
            c.enabled = !c.enabled;
            hw_changed = true;
            if c.enabled { "Lights on".to_string() } else { "Lights off".to_string() }
        }
        _ => {
            let names: Vec<String> = c.profiles.keys().cloned().collect();
            if names.is_empty() {
                "No saved profiles yet".to_string()
            } else {
                let cur = names.iter().position(|n| c.profiles[n] == c.cur);
                let next = &names[cur.map_or(0, |i| (i + 1) % names.len())];
                c.cur = c.profiles[next].clone();
                hw_changed = true;
                format!("Profile: {next}")
            }
        }
    };
    c.save();
    drop(c);
    if hw_changed {
        shared.hw_gen.fetch_add(1, Ordering::Relaxed);
    }
    msg
}

/// The main window, so the tray can bring it back.
pub static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
/// Set once the user really wants to quit (tray menu), so the close button stops hiding.
pub static QUITTING: AtomicBool = AtomicBool::new(false);
static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();
const TRAY_MSG: u32 = WM_APP + 1;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Closing the window only hides it; the lights keep running from the tray.
pub fn hide_main() {
    unsafe { ShowWindow(MAIN_HWND.load(Ordering::Relaxed) as HWND, SW_HIDE) };
}

/// Moves the main window far off-screen and returns where it was. Used for a start at
/// login: the window toolkit insists on showing a new window after its first frame, so it
/// is shown where nobody sees it and then hidden properly.
pub fn park_main() -> (i32, i32) {
    let h = MAIN_HWND.load(Ordering::Relaxed) as HWND;
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(h, &mut r);
        SetWindowPos(h, null_mut(), -32000, -32000, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        (r.left, r.top)
    }
}

/// Hides the parked window and puts it back where it belongs, ready to be opened.
pub fn unpark_main(at: (i32, i32)) {
    let h = MAIN_HWND.load(Ordering::Relaxed) as HWND;
    unsafe {
        ShowWindow(h, SW_HIDE);
        SetWindowPos(h, null_mut(), at.0, at.1, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

pub fn show_main() {
    let h = MAIN_HWND.load(Ordering::Relaxed) as HWND;
    unsafe {
        ShowWindow(h, if IsIconic(h) != 0 { SW_RESTORE } else { SW_SHOW });
        SetForegroundWindow(h);
    }
}

fn tray_data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut d: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    d.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    d.hWnd = hwnd;
    d.uID = 1;
    d
}

fn quit(hwnd: HWND) -> ! {
    QUITTING.store(true, Ordering::Relaxed);
    unsafe { Shell_NotifyIconW(NIM_DELETE, &tray_data(hwnd)) };
    if let Some(shared) = SHARED.get() {
        shared.cfg.lock().unwrap().save();
        shared.quit.store(true, Ordering::Relaxed);
        // Give the engine a moment to hand the lights back to the keyboard.
        let t = std::time::Instant::now();
        while !shared.done.load(Ordering::Relaxed) && t.elapsed().as_millis() < 2500 {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    std::process::exit(0)
}

unsafe extern "system" fn tray_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        if msg == TRAY_MSG {
            match l as u32 & 0xFFFF {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => show_main(),
                WM_RBUTTONUP | WM_CONTEXTMENU => {
                    let menu = CreatePopupMenu();
                    let lights_on = SHARED.get().is_some_and(|s| s.cfg.lock().unwrap().enabled);
                    AppendMenuW(menu, MF_STRING, 1, wide("Open Ronin RGB").as_ptr());
                    AppendMenuW(menu, MF_STRING, 2, wide(if lights_on { "Lights off" } else { "Lights on" }).as_ptr());
                    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
                    AppendMenuW(menu, MF_STRING, 3, wide("Quit").as_ptr());
                    let mut p: POINT = std::mem::zeroed();
                    GetCursorPos(&mut p);
                    // Needed so the menu closes when the user clicks elsewhere.
                    SetForegroundWindow(hwnd);
                    let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, p.x, p.y, 0, hwnd, std::ptr::null());
                    DestroyMenu(menu);
                    match cmd {
                        1 => show_main(),
                        2 => {
                            if let Some(s) = SHARED.get() {
                                let mut c = s.cfg.lock().unwrap();
                                c.enabled = !c.enabled;
                                c.save();
                                drop(c);
                                s.hw_gen.fetch_add(1, Ordering::Relaxed);
                            }
                        }
                        3 => quit(hwnd),
                        _ => {}
                    }
                }
                _ => {}
            }
            return 0;
        }
        DefWindowProcW(hwnd, msg, w, l)
    }
}

pub fn run(shared: Arc<Shared>) {
    let _ = SHARED.set(shared.clone());
    unsafe {
        // A hidden window that owns the tray icon and receives its clicks.
        let hinst = GetModuleHandleW(null_mut());
        let class = wide("RoninRgbTray");
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(tray_proc);
        wc.hInstance = hinst;
        wc.lpszClassName = class.as_ptr();
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(0, class.as_ptr(), class.as_ptr(), 0, 0, 0, 0, 0, HWND_MESSAGE, null_mut(), hinst, null_mut());
        let mut d = tray_data(hwnd);
        d.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        d.uCallbackMessage = TRAY_MSG;
        // Icon resource 1 is the app icon embedded by the build script.
        d.hIcon = LoadImageW(hinst, 1 as _, IMAGE_ICON, 0, 0, LR_DEFAULTSIZE | LR_SHARED) as _;
        for (i, c) in "Ronin RGB".encode_utf16().enumerate() {
            d.szTip[i] = c;
        }
        Shell_NotifyIconW(NIM_ADD, &d);

        let mut registered = false;
        SetTimer(null_mut(), 0, 200, None);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_HOTKEY {
                let text = act(&shared, msg.wParam as i32);
                shared.notify(text);
            } else if msg.message == WM_TIMER && msg.hwnd.is_null() {
                if shared.quit.load(Ordering::Relaxed) {
                    break;
                }
                // Keep hotkey registration in step with the setting.
                let want = shared.cfg.lock().unwrap().hotkeys;
                if want != registered {
                    for (id, vk, _, _) in HOTKEYS {
                        if want {
                            RegisterHotKey(null_mut(), *id, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, *vk);
                        } else {
                            UnregisterHotKey(null_mut(), *id);
                        }
                    }
                    registered = want;
                }
            } else {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        Shell_NotifyIconW(NIM_DELETE, &tray_data(hwnd));
    }
}
