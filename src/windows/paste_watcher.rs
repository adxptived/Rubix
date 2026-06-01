//! Layout-independent Ctrl+V detection for Windows.
//!
//! egui-winit 0.27 only emits a key event when the *logical* key maps to a
//! known `egui::Key`. On a non-Latin layout (e.g. Russian) the logical key for
//! the physical V is a Cyrillic character, so egui drops the event entirely and
//! `Event::Paste` is never produced. We therefore poll the OS directly for the
//! physical key state, which is independent of the active keyboard layout.

#[cfg(windows)]
mod imp {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    const VK_CONTROL: i32 = 0x11;
    const VK_RMENU: i32 = 0xA5;
    const VK_V: i32 = 0x56;

    extern "system" {
        fn GetAsyncKeyState(v_key: i32) -> i16;
        fn GetForegroundWindow() -> isize;
        fn GetCurrentProcessId() -> u32;
        fn GetWindowThreadProcessId(hwnd: isize, process_id: *mut u32) -> u32;
    }

    #[derive(Default)]
    pub struct PasteWatcher {
        combo_was_down: bool,
        last_clipboard_hash: u64,
    }

    fn hash_string(s: &str) -> u64 {
        let mut hasher = DefaultHasher::new();
        s.hash(&mut hasher);
        hasher.finish()
    }

    fn is_app_focused() -> bool {
        unsafe {
            let foreground_hwnd = GetForegroundWindow();
            if foreground_hwnd == 0 {
                return false;
            }
            let mut foreground_pid: u32 = 0;
            GetWindowThreadProcessId(foreground_hwnd, &mut foreground_pid);
            let current_pid = GetCurrentProcessId();
            foreground_pid == current_pid
        }
    }

    impl PasteWatcher {
        pub fn just_triggered(&mut self, clipboard_content: Option<&str>) -> bool {
            if !is_app_focused() {
                let combo_down = unsafe {
                    let ctrl = (GetAsyncKeyState(VK_CONTROL) as u16 & 0x8000) != 0;
                    let v = (GetAsyncKeyState(VK_V) as u16 & 0x8000) != 0;
                    let altgr = (GetAsyncKeyState(VK_RMENU) as u16 & 0x8000) != 0;
                    ctrl && v && !altgr
                };
                self.combo_was_down = combo_down;
                return false;
            }

            let combo_down = unsafe {
                let ctrl = (GetAsyncKeyState(VK_CONTROL) as u16 & 0x8000) != 0;
                let v = (GetAsyncKeyState(VK_V) as u16 & 0x8000) != 0;
                let altgr = (GetAsyncKeyState(VK_RMENU) as u16 & 0x8000) != 0;
                ctrl && v && !altgr
            };

            let triggered = combo_down && !self.combo_was_down;
            self.combo_was_down = combo_down;

            if !triggered {
                return false;
            }

            if let Some(content) = clipboard_content {
                let content_hash = hash_string(content);
                if content_hash == self.last_clipboard_hash {
                    return false;
                }
                self.last_clipboard_hash = content_hash;
            }

            true
        }
    }
}

#[cfg(not(windows))]
mod imp {
    #[derive(Default)]
    pub struct PasteWatcher;

    impl PasteWatcher {
        pub fn just_triggered(&mut self, _clipboard_content: Option<&str>) -> bool {
            false
        }
    }
}

pub use imp::PasteWatcher;
