//! The right-click menu of a place for text: Cut, Copy, Paste, Select all.

use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, MF_GRAYED, MF_SEPARATOR, MF_STRING, SetForegroundWindow, TPM_NONOTIFY, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, TrackPopupMenu,
};
use windows::core::HSTRING;

use super::tray::theme_menus;
use crate::i18n::tr;
use crate::ui::textbox::{CTRL_A, CTRL_C, CTRL_V, CTRL_X, Clicked};

/// The entries, top to bottom: what the keys would type, the words, and
/// whether it can be chosen now. `None` is a line between them.
fn entries(on: Clicked, can_paste: bool) -> [Option<(char, &'static str, bool)>; 5] {
    [
        Some((CTRL_X, tr("Cut"), on.selected)),
        Some((CTRL_C, tr("Copy"), on.selected)),
        Some((CTRL_V, tr("Paste"), can_paste)),
        None,
        Some((CTRL_A, tr("Select all"), on.any)),
    ]
}

/// Shows the menu at the cursor; what the chosen entry's keys would type.
pub fn show(hwnd: HWND, on: Clicked, can_paste: bool, dark: bool) -> Option<char> {
    theme_menus(dark);
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        for e in entries(on, can_paste) {
            let _ = match e {
                Some((c, words, can)) => AppendMenuW(menu, if can { MF_STRING } else { MF_STRING | MF_GRAYED }, c as usize, &HSTRING::from(words)),
                None => AppendMenuW(menu, MF_SEPARATOR, 0, None),
            };
        }
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        // Without it the menu stays when clicking elsewhere.
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, pt.x, pt.y, None, hwnd, None);
        let _ = DestroyMenu(menu);
        char::from_u32(cmd.0 as u32).filter(|c| *c != '\0')
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_can_be_done_now_can_be_chosen() {
        let can = |on, paste| entries(on, paste).into_iter().flatten().filter(|e| e.2).map(|e| e.0).collect::<Vec<_>>();
        assert_eq!(can(Clicked { selected: false, any: false }, false), []);
        assert_eq!(can(Clicked { selected: false, any: true }, true), [CTRL_V, CTRL_A]);
        assert_eq!(can(Clicked { selected: true, any: true }, false), [CTRL_X, CTRL_C, CTRL_A]);
    }
}
