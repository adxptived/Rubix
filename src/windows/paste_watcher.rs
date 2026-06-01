//! Layout-independent Ctrl+V detection for Windows.
//!
//! egui-winit 0.27 only emits a key event when the *logical* key maps to a
//! known `egui::Key`. On a non-Latin layout (e.g. Russian) the logical key for
//! the physical V is a Cyrillic character, so egui drops the event entirely and
//! `Event::Paste` is never produced. We therefore poll the OS directly for the
//! physical key state, which is independent of the active keyboard layout.

#[cfg(windows)]
mod imp {
    // Virtual-key codes (stable for letter-key positions across layouts).
    const VK_CONTROL: i32 = 0x11;
    const VK_RMENU: i32 = 0xA5; // right Alt (AltGr)
    const VK_V: i32 = 0x56;

    extern "system" {
        fn GetAsyncKeyState(v_key: i32) -> i16;
    }

    /// Edge-triggered Ctrl+V detector. Remembers whether the *combo* (Ctrl
    /// held while V goes down) was already satisfied so we fire exactly once
    /// per press, not on every polled frame the keys stay held.
    #[derive(Default)]
    pub struct PasteWatcher {
        combo_was_down: bool,
    }

    impl PasteWatcher {
        /// Returns `true` exactly once when Ctrl+V transitions to "pressed".
        ///
        /// This is layout-independent: `GetAsyncKeyState` reports the physical
        /// key position, so it fires regardless of whether the active layout
        /// maps that key to `v`, the Cyrillic `м`, or anything else.
        pub fn just_triggered(&mut self) -> bool {
            // SAFETY: GetAsyncKeyState is a simple, thread-safe Win32 query.
            let combo_down = unsafe {
                let ctrl = (GetAsyncKeyState(VK_CONTROL) as u16 & 0x8000) != 0;
                let v = (GetAsyncKeyState(VK_V) as u16 & 0x8000) != 0;
                // On layouts where AltGr sends Ctrl+Alt (e.g. German, Czech),
                // pressing AltGr+V would trigger a false paste. Reject when
                // the right Alt key (AltGr) is held.
                let altgr = (GetAsyncKeyState(VK_RMENU) as u16 & 0x8000) != 0;
                ctrl && v && !altgr
            };

            let triggered = combo_down && !self.combo_was_down;
            self.combo_was_down = combo_down;
            triggered
        }
    }
}

#[cfg(not(windows))]
mod imp {
    /// No-op on non-Windows: egui's own Ctrl+V handling is used instead.
    #[derive(Default)]
    pub struct PasteWatcher;

    impl PasteWatcher {
        pub fn just_triggered(&mut self) -> bool {
            false
        }
    }
}

pub use imp::PasteWatcher;
