use crate::settings::{Key, Settings};
use anyhow::{Result, bail, ensure};
use std::{
    ptr,
    time::{Duration, Instant},
};
use tao::{platform::windows::WindowExtWindows, window::Window};
use windows_sys::Win32::{
    Foundation::{GlobalFree, HWND},
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow},
    System::{DataExchange::*, Memory::*},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

pub const TALK: i32 = 0x5611;
pub const CYCLE: i32 = 0x5612;
pub const CANCEL: i32 = 0x5613;

fn register(id: i32, key: &Key) -> bool {
    unsafe { RegisterHotKey(ptr::null_mut(), id, key.mods | MOD_NOREPEAT, key.vk) != 0 }
}

pub fn clear_keys() {
    unsafe {
        UnregisterHotKey(ptr::null_mut(), TALK);
        UnregisterHotKey(ptr::null_mut(), CYCLE);
    }
}

pub fn configure(cfg: &Settings) -> Result<()> {
    clear_keys();
    let talk_busy = cfg.talk.as_ref().is_some_and(|key| !register(TALK, key));
    let cycle_busy = cfg.cycle.as_ref().is_some_and(|key| !register(CYCLE, key));
    if talk_busy {
        bail!("Dictation shortcut unavailable. Choose another combination in Settings.");
    }
    if cycle_busy {
        bail!("Language shortcut unavailable. Choose another combination in Settings.");
    }
    Ok(())
}

pub fn escape(enabled: bool) -> bool {
    if enabled {
        register(
            CANCEL,
            &Key {
                mods: 0,
                vk: VK_ESCAPE.into(),
            },
        )
    } else {
        unsafe { UnregisterHotKey(ptr::null_mut(), CANCEL) != 0 }
    }
}

fn down(vk: u32) -> bool {
    unsafe { GetAsyncKeyState(vk as i32) < 0 }
}

pub fn held(key: &Key) -> bool {
    down(key.vk)
        && [
            (MOD_ALT, VK_MENU),
            (MOD_CONTROL, VK_CONTROL),
            (MOD_SHIFT, VK_SHIFT),
        ]
        .iter()
        .all(|(m, k)| key.mods & m == 0 || down((*k).into()))
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Target {
    window: isize,
    focus: isize,
}

impl Target {
    pub fn current() -> Self {
        unsafe {
            let window = GetForegroundWindow() as isize;
            let mut gui = GUITHREADINFO {
                cbSize: size_of::<GUITHREADINFO>() as u32,
                ..Default::default()
            };
            GetGUIThreadInfo(0, &mut gui);
            Self {
                window,
                focus: gui.hwndFocus as isize,
            }
        }
    }
    pub fn external(&self, main: &Window) -> bool {
        self.window != 0 && self.window != main.hwnd() && self.focus != 0
    }
    pub fn insert(self, text: &str) -> Result<()> {
        let start = Instant::now();
        while [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN]
            .iter()
            .any(|&v| down(v.into()))
        {
            ensure!(
                start.elapsed() < Duration::from_millis(1800),
                "Keys held · copy from SwarLipi"
            );
            std::thread::sleep(Duration::from_millis(15));
        }
        let events = unicode_events(text);
        for batch in events.chunks(256) {
            ensure!(
                self == Self::current(),
                "Focus changed · copy from SwarLipi"
            );
            let sent = unsafe {
                SendInput(
                    batch.len() as u32,
                    batch.as_ptr(),
                    size_of::<INPUT>() as i32,
                )
            };
            ensure!(
                sent as usize == batch.len(),
                "Typing blocked · copy from SwarLipi"
            );
        }
        Ok(())
    }
}

// Use Unicode, never Ctrl+V or the system clipboard. Flatten line breaks during
// automatic insertion so a paragraph cannot submit a message in a chat app.
fn unicode_events(text: &str) -> Vec<INPUT> {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .encode_utf16()
        .flat_map(|unit| {
            [KEYEVENTF_UNICODE, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP].map(|flags| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wScan: unit,
                        dwFlags: flags,
                        ..Default::default()
                    },
                },
            })
        })
        .collect()
}

pub fn copy(window: &Window, text: &str) -> Result<()> {
    let data: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        ensure!(
            OpenClipboard(window.hwnd() as HWND) != 0,
            "Clipboard is busy. Try again."
        );
        let mem = GlobalAlloc(GMEM_MOVEABLE, data.len() * 2);
        if !mem.is_null() {
            let dst = GlobalLock(mem);
            if !dst.is_null() {
                ptr::copy_nonoverlapping(data.as_ptr(), dst.cast(), data.len());
                GlobalUnlock(mem);
                if EmptyClipboard() != 0 && !SetClipboardData(13, mem).is_null() {
                    CloseClipboard();
                    return Ok(());
                }
            }
            GlobalFree(mem);
        }
        CloseClipboard();
    }
    bail!("Could not copy. Try again.")
}

pub fn show_overlay(hud: &Window) {
    unsafe {
        // Tao sets WS_EX_LAYERED for mouse pass-through. Initialize the layer before showing it.
        SetLayeredWindowAttributes(hud.hwnd() as HWND, 0, 255, LWA_ALPHA);
        let monitor = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        GetMonitorInfoW(monitor, &mut info);
        let area = info.rcWork;
        let size = hud.outer_size();
        SetWindowPos(
            hud.hwnd() as HWND,
            HWND_TOPMOST,
            (area.left + area.right - size.width as i32) / 2,
            area.bottom - size.height as i32 - (22. * hud.scale_factor()) as i32,
            0,
            0,
            SWP_NOACTIVATE | SWP_NOSIZE | SWP_SHOWWINDOW,
        );
    }
}

pub fn hide_overlay(hud: &Window) {
    unsafe {
        ShowWindow(hud.hwnd() as HWND, SW_HIDE);
    }
}

pub fn warning(msg: &str) {
    let text: Vec<_> = msg.encode_utf16().chain([0]).collect();
    unsafe {
        MessageBoxW(
            ptr::null_mut(),
            text.as_ptr(),
            windows_sys::w!("SwarLipi"),
            MB_OK | MB_ICONWARNING,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn register_change_and_release_shortcuts() {
        // Exercise Windows registration without synthesizing any global key events.
        let mut cfg = Settings {
            talk: Some(Key {
                mods: 7,
                vk: VK_F23.into(),
            }),
            cycle: Some(Key {
                mods: 7,
                vk: VK_F24.into(),
            }),
            ..Default::default()
        };
        configure(&cfg).unwrap();
        std::mem::swap(&mut cfg.talk, &mut cfg.cycle);
        configure(&cfg).unwrap();
        cfg.talk = None;
        configure(&cfg).unwrap();
        clear_keys();
    }
    #[test]
    fn unicode_roundtrip_without_shortcuts_or_enter() {
        let inputs = unicode_events("Hi\nनमस्ते 🎤");
        let mut units = vec![];
        for pair in inputs.as_chunks::<2>().0 {
            unsafe {
                let (a, b) = (pair[0].Anonymous.ki, pair[1].Anonymous.ki);
                assert_eq!(a.wVk, 0);
                assert_eq!(a.dwFlags, KEYEVENTF_UNICODE);
                assert_eq!(b.dwFlags, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP);
                assert_eq!(a.wScan, b.wScan);
                units.push(a.wScan);
            }
        }
        assert_eq!(String::from_utf16(&units).unwrap(), "Hi नमस्ते 🎤");
    }
}
