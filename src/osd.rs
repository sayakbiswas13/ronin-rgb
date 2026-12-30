//! Global Ctrl+Alt shortcuts, which work while the main window is minimised.
use crate::config::{EFFECTS, HW_MODES};
use crate::engine::{hw_mode_name, Shared};
use std::ptr::null_mut;
use std::sync::atomic::Ordering;
use std::sync::Arc;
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

pub fn run(shared: Arc<Shared>) {
    unsafe {
        let mut registered = false;
        SetTimer(null_mut(), 0, 200, None);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_HOTKEY {
                let text = act(&shared, msg.wParam as i32);
                shared.notify(text);
            } else if msg.message == WM_TIMER {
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
            }
        }
    }
}
