//! The label describes the foreground thread, independently of the UI language.
//! Reading a layout does not require keyboard hooks or access to typed text.
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Globalization::{GetLocaleInfoW, LOCALE_SISO639LANGNAME};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, GetKeyboardLayoutList, HKL};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, PostMessageW, GUITHREADINFO, WM_INPUTLANGCHANGEREQUEST};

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
    let (_, tid) = foreground()?;
    let lang = unsafe { GetKeyboardLayout(tid) }.0 as usize as u16;
    (lang != 0).then_some(lang)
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

fn next(layouts: &[HKL], active: HKL) -> Option<HKL> {
    let position = layouts.iter().position(|h| *h == active)?;
    let target = layouts[(position + 1) % layouts.len()];
    (target != active && !target.0.is_null()).then_some(target)
}

/// Only on an explicit click. Windows lets the target app decline the request.
/// Never activate a layout globally or retry against a different window.
pub fn request_next() -> bool {
    let Some((window, tid)) = foreground() else { return false };
    unsafe {
        let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        if GetGUIThreadInfo(tid, &mut info).is_err() {
            return false;
        }
        let focus = if info.hwndFocus.is_invalid() { window } else { info.hwndFocus };
        let count = GetKeyboardLayoutList(None);
        if count < 2 {
            return false;
        }
        let mut layouts = vec![HKL::default(); count as usize];
        let n = GetKeyboardLayoutList(Some(&mut layouts));
        if n < 2 || n > count {
            return false;
        }
        let Some(target) = next(&layouts[..n as usize], GetKeyboardLayout(tid)) else { return false };
        if GetForegroundWindow() != window || GetWindowThreadProcessId(focus, None) != tid {
            return false;
        }
        PostMessageW(Some(focus), WM_INPUTLANGCHANGEREQUEST, WPARAM(0), LPARAM(target.0 as isize)).is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn labels_use_the_input_language() {
        assert_eq!(label(0x0419), "RU");
        assert_eq!(label(0x0409), "EN");
        assert_eq!(label(0x0415), "PL");
    }
    #[test]
    fn cycle_wraps_and_never_switches_unknown_layouts() {
        let [a, b, c] = [0x409usize, 0x419, 0x415].map(|h| HKL(h as _));
        assert_eq!(next(&[a, b], a), Some(b));
        assert_eq!(next(&[a, b], b), Some(a));
        assert_eq!(next(&[a, b], c), None);
        assert_eq!(next(&[a], a), None);
        assert_eq!(next(&[], a), None);
    }
}
