//! The label describes the foreground thread, independently of the UI language.
//! Reading a layout does not require keyboard hooks or access to typed text.
use windows::Win32::Foundation::HWND;
use windows::Win32::Globalization::{GetLocaleInfoW, LOCALE_SISO639LANGNAME};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, GetKeyboardLayoutList, HKL};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, GUITHREADINFO};

fn foreground() -> Option<(HWND, u32)> {
    unsafe {
        let h = GetForegroundWindow();
        if h.is_invalid() {
            return None;
        }
        let tid = GetWindowThreadProcessId(h, None);
        (tid != 0).then_some((h, tid))
    }
}

pub fn current() -> Option<u16> {
    let (window, thread) = foreground()?;
    // A hosted editor can own the focus on another thread of the same input queue.
    let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    unsafe {
        let focused = if GetGUIThreadInfo(thread, &mut info).is_ok() && !info.hwndFocus.is_invalid() { GetWindowThreadProcessId(info.hwndFocus, None) } else { 0 };
        let mut lang = GetKeyboardLayout(if focused == 0 { thread } else { focused }).0 as usize as u16;
        if lang == 0 && focused != 0 && focused != thread {
            lang = GetKeyboardLayout(thread).0 as usize as u16;
        }
        (lang != 0 && GetForegroundWindow() == window).then_some(lang)
    }
}

/// Legacy console hosts can return a null HKL. Keep the last known
/// language, or seed the button on launch from our own Windows input queue.
pub fn fallback(last: u16, event: isize) -> Option<u16> {
    if event != 0 {
        let mut installed = [HKL::default(); 32];
        let count = unsafe { GetKeyboardLayoutList(Some(&mut installed)) }.max(0) as usize;
        if let Some(h) = installed.iter().take(count).find(|h| h.0 as isize == event) {
            let code = h.0 as usize as u16;
            if code != 0 {
                return Some(code);
            }
        }
    }
    if last != 0 {
        return Some(last);
    }
    let initial = unsafe { GetKeyboardLayout(0) }.0 as usize as u16;
    (initial != 0).then_some(initial)
}

pub fn label(lang: u16) -> String {
    let mut buffer = [0u16; 10];
    let n = unsafe { GetLocaleInfoW(lang as u32, LOCALE_SISO639LANGNAME, Some(&mut buffer)) };
    if (3..=4).contains(&n) {
        String::from_utf16_lossy(&buffer[..n as usize - 1]).to_ascii_uppercase()
    } else {
        "—".into()
    }
}

/// Ask Windows to change the input profile in exactly the same way as
/// Win+Space. A Chromium host and its focused child can have different TIDs.
/// Do not infer success from a queued message or update the label speculatively.
pub fn request_next() -> bool {
    let Some((window, _)) = foreground() else { return false };
    if unsafe { GetKeyboardLayoutList(None) } < 2 || unsafe { GetForegroundWindow() } != window {
        return false;
    }
    smooth_platform::keys::next_layout()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unavailable_console_layout_preserves_the_button_and_rejects_bad_handles() {
        let local = unsafe { GetKeyboardLayout(0) }.0 as isize;
        assert_ne!(local, 0);
        assert_eq!(fallback(0, 0), Some(local as u16));
        assert_eq!(fallback(0x415, 0), Some(0x415));
        assert_eq!(fallback(0x415, -1), Some(0x415));
        assert_eq!(fallback(0x415, local), Some(local as u16));
    }
    #[test]
    fn labels_use_the_input_language() {
        assert_eq!(label(0x0419), "RU");
        assert_eq!(label(0x0409), "EN");
        assert_eq!(label(0x0415), "PL");
    }
    #[test]
    fn unrelated_ui_languages_do_not_change_the_hkl_label() {
        assert_eq!(label(0x0407), "DE");
        assert_eq!(label(0x040c), "FR");
    }
}
