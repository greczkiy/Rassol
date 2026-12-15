//! RASSOL OneClick uses the pad already selected by GameInput. No extra
//! HID reader or external controller helper is needed.
use super::{LEFT_SHOULDER, PADS, PadState, RIGHT_STICK};
use std::time::{Duration, Instant};

const CHORD: u32 = RIGHT_STICK | LEFT_SHOULDER;
// RenoDX polls the virtual key across frames. A message on the window
// queue alone cannot change asynchronous key state.
const HOLD: Duration = Duration::from_millis(155);

// Never pass an arbitrary key from the INI to SendInput.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
enum ToggleKey {
    Digit6,
    End,
}

impl ToggleKey {
    #[cfg(any(windows, test))]
    fn codes(self) -> (u16, u16, bool) {
        // Virtual key, scan code, extended flag. The digit is on the top row.
        match self {
            Self::Digit6 => (0x36, 0x07, false),
            Self::End => (0x23, 0x4f, true),
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Digit6 => "6",
            Self::End => "End",
        }
    }
}

// Keep the pressed key even if ReShade.ini changes or focus is lost.
fn release_if_due(
    pending: &mut Option<(ToggleKey, Instant)>,
    due: impl FnOnce(Instant) -> bool,
    key_up: impl FnOnce(ToggleKey) -> bool,
) {
    if let Some((key, at)) = *pending
        && due(at)
        && key_up(key)
    {
        *pending = None;
    }
}

#[derive(Default)]
pub(super) struct Shortcut {
    latched: bool,
    consumed: bool,
    release: Option<(ToggleKey, Instant)>,
}

impl Shortcut {
    fn sample(&mut self, buttons: impl Iterator<Item = u32>, fire: impl FnOnce() -> bool) -> bool {
        let mut held = false;
        let mut matched = false;
        let mut pair = false;
        for mask in buttons {
            held |= mask & CHORD != 0;
            // Never combine two different controllers or the D-pad and R1 shortcuts.
            pair |= mask & CHORD == CHORD;
            matched |= mask == CHORD;
        }
        if !held {
            self.latched = false;
            self.consumed = false;
        } else if pair && !self.latched {
            // A third button invalidates this press, even if it is released first.
            self.latched = true;
            self.consumed = matched && fire();
        }
        self.consumed
    }

    pub(super) fn filter(
        &mut self,
        pads: &[Option<PadState>; PADS],
        zero: Option<PadState>,
        hid: Option<PadState>,
        joined: &mut PadState,
    ) {
        release_if_due(
            &mut self.release,
            |at| Instant::now() >= at || !in_game(),
            |key| send_key(key, false),
        );
        if joined.buttons & CHORD == 0 && !self.latched {
            return;
        }
        let physical = pads
            .iter()
            .enumerate()
            .filter_map(|(i, pad)| {
                // Slot zero can include playback. Never combine physical and
                // replayed buttons. A replay without a device is its own pad.
                let value = (*pad)?;
                Some(if i == 0 { zero.unwrap_or(value) } else { value })
            })
            .chain(hid)
            .map(|p| p.buttons);
        let mut next = None;
        let ready = self.release.is_none();
        let handled = self.sample(physical, || {
            if !ready
                || super::f10_open()
                || super::mnk::shortcut_blocked()
                || larp_gpu::pipeline::holding_input()
            {
                return false;
            }
            if let Some(key) = available()
                && send_key(key, true)
            {
                next = Some((key, Instant::now() + HOLD));
                tracing::info!("OneClick: R3 + L1 pressed {}", key.label());
                return true;
            }
            false
        });
        if next.is_some() {
            self.release = next;
        }
        if handled {
            joined.buttons &= !CHORD;
        }
    }
}

impl Drop for Shortcut {
    fn drop(&mut self) {
        if let Some((key, _)) = self.release.take() {
            send_key(key, false);
        }
    }
}

#[cfg(windows)]
fn in_game() -> bool {
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowThreadProcessId,
    };
    let mut pid = 0;
    // SAFETY: the OS writes the PID into our local variable.
    unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), &mut pid) != 0
            && pid == GetCurrentProcessId()
    }
}

#[cfg(any(test, windows))]
fn configured_key(ini: &str) -> Option<ToggleKey> {
    let mut section = false;
    let mut found = None;
    for line in ini.trim_start_matches('\u{feff}').lines().map(str::trim) {
        if line.starts_with('[') {
            section = line.eq_ignore_ascii_case("[RenoDX.DLSS5]");
        } else if section
            && let Some((key, value)) = line.split_once('=')
            && key.trim().eq_ignore_ascii_case("NRToggleKey")
        {
            if found.is_some() {
                return None; // Ambiguous configuration.
            }
            found = Some(match value.trim() {
                "54" => ToggleKey::Digit6,
                "35" => ToggleKey::End,
                _ => return None,
            });
        }
    }
    found
}

#[cfg(windows)]
fn available() -> Option<ToggleKey> {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleA;
    // SAFETY: check the loaded module only. Do not load any new plug-ins.
    if !in_game() || unsafe { GetModuleHandleA(c"renodx-dlss5.addon64".as_ptr().cast()).is_null() }
    {
        return None;
    }
    // Read only on a fresh chord. Never inject an arbitrary configured key.
    let key = std::env::current_exe()
        .ok()
        .and_then(|path| std::fs::read_to_string(path.with_file_name("ReShade.ini")).ok())
        .and_then(|ini| configured_key(&ini));
    if key.is_none() {
        tracing::warn!("OneClick: select 6 or End for the RenoDX toggle to enable R3 + L1");
    }
    key
}

#[cfg(windows)]
fn send_key(key: ToggleKey, down: bool) -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, INPUT, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
        KEYEVENTF_KEYUP, SendInput, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
    };
    let (vk, scan, extended) = key.codes();
    let flags = if extended { KEYEVENTF_EXTENDEDKEY } else { 0 };
    // SAFETY: Windows receives one initialized KEYBDINPUT. Only begin
    // with an unmodified key in our own foreground process. Always release
    // a key we pressed, also when the game loses focus during the hold.
    unsafe {
        if down
            && ([vk, VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN]
                .iter()
                .any(|&key| GetAsyncKeyState(i32::from(key)) < 0)
                || !in_game())
        {
            return false;
        }
        let mut input = INPUT {
            r#type: INPUT_KEYBOARD,
            ..Default::default()
        };
        input.Anonymous.ki = KEYBDINPUT {
            wVk: vk,
            wScan: scan,
            dwFlags: flags | if down { 0 } else { KEYEVENTF_KEYUP },
            ..Default::default()
        };
        SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) == 1
    }
}

#[cfg(not(windows))]
fn available() -> Option<ToggleKey> {
    None
}
#[cfg(not(windows))]
fn in_game() -> bool {
    false
}
#[cfg(not(windows))]
fn send_key(_: ToggleKey, _: bool) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::super::{LEFT, LEFT_STICK, RIGHT_SHOULDER};
    use super::*;

    #[test]
    fn both_orders_hold_and_release() {
        for first in [RIGHT_STICK, LEFT_SHOULDER] {
            let mut s = Shortcut::default();
            let mut fires = 0;
            for keys in [first, CHORD, CHORD, first, CHORD, 0, CHORD, CHORD, 0] {
                s.sample([keys].into_iter(), || {
                    fires += 1;
                    true
                });
            }
            assert_eq!(fires, 2);
            assert!(!s.consumed);
        }
    }
    #[test]
    fn old_chord_other_keys_and_split_pads_are_ignored() {
        let mut s = Shortcut::default();
        for buttons in [
            [LEFT_SHOULDER | LEFT, 0],
            [RIGHT_STICK, LEFT_SHOULDER],
            [CHORD | LEFT, 0],
            [0, CHORD | RIGHT_SHOULDER],
            [CHORD | LEFT_STICK, 0],
        ] {
            assert!(!s.sample(buttons.into_iter(), || panic!("not the shortcut")));
        }
    }
    #[test]
    fn inactive_does_not_consume_or_replay_until_neutral() {
        let mut s = Shortcut::default();
        assert!(!s.sample([CHORD].into_iter(), || false));
        assert!(!s.sample([CHORD].into_iter(), || panic!("focus restored while held")));
        assert!(!s.sample([0].into_iter(), || false));
        assert!(s.sample([CHORD, CHORD].into_iter(), || true));
        assert!(s.sample([RIGHT_STICK].into_iter(), || false));
    }
    #[test]
    fn third_button_release_is_not_a_press() {
        let mut s = Shortcut::default();
        for mask in [CHORD | LEFT, CHORD, RIGHT_STICK, CHORD, 0] {
            assert!(!s.sample([mask].into_iter(), || panic!("invalid chord")));
        }
        assert!(s.sample([CHORD].into_iter(), || true));
    }
    #[test]
    fn top_row_six_and_legacy_end_have_distinct_key_events() {
        for (code, key, expected) in [
            ("54", ToggleKey::Digit6, (54, 0x07, false)),
            ("35", ToggleKey::End, (35, 0x4f, true)),
        ] {
            let ini = format!("\u{feff}[RenoDX.DLSS5]\r\nNRToggleKey = {code}\r\n");
            assert_eq!(configured_key(&ini), Some(key));
            assert_eq!(key.codes(), expected);
        }
    }
    #[test]
    fn reject_other_keys_and_ambiguous_profiles() {
        for code in ["", "6", "102", "117", "0x36", "54,0,0,0", "999999"] {
            let ini = format!("[RenoDX.DLSS5]\nNRToggleKey={code}\n");
            assert_eq!(configured_key(&ini), None);
        }
        for ini in [
            "",
            "[RenoDX.DLSS5]\n[Input]\nNRToggleKey=35\n",
            "[RenoDX.DLSS5]\nNRToggleKey=54\nNRToggleKey=35\n",
        ] {
            assert_eq!(configured_key(ini), None);
        }
    }
    #[test]
    fn release_retries_only_the_key_that_was_pressed() {
        for key in [ToggleKey::Digit6, ToggleKey::End] {
            let at = Instant::now() + HOLD;
            let mut pending = Some((key, at));
            let mut sent = Vec::new();
            release_if_due(&mut pending, |_| false, |_| panic!("early release"));
            for success in [false, true, true] {
                release_if_due(
                    &mut pending,
                    |_| true,
                    |released| {
                        sent.push(released);
                        success
                    },
                );
            }
            assert_eq!(sent, [key, key]);
            assert!(pending.is_none());
        }
    }
}
