//! Keep an application's own tray menu next to the button that requested
//! it. No cursor movement, simulated keys, global hooks or idle polling.
use super::{belongs, placement, product, Button};
use crate::acts::At;
use crate::overlay::{Overlay, Slot};
use crate::state::Act;
use smooth_core::config::Island;
use smooth_platform::{util, wins};
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy)]
pub(super) struct Anchor {
    bounds: RECT,
    centre: i32,
    edge: i32,
    above: bool,
    radius: i32,
}

impl Anchor {
    pub(super) fn from_icon(s: &Overlay, at: At, key: &str) -> Self {
        // Ctrl+right-click > App menu originates in a different surface.
        // Recover the source tile, including the grid's scroll offset.
        let icon = if at.slot == Slot::Menu {
            [Slot::Bar(Island::Status), Slot::Pop]
                .into_iter()
                .find_map(|slot| {
                    s.surface(slot)?.page.reading_order().find_map(|p| {
                        let (spot, r) = s.spot(slot, p)?;
                        matches!(&spot.act, Act::Background(id) if id == key).then_some(r)
                    })
                })
                .unwrap_or(at.from)
        } else {
            at.from
        };
        let bar = s.island(Island::Status).unwrap_or(icon);
        let above = bar.cy() >= s.ctx.h * 0.5;
        let y = if above { icon.y.min(bar.y) } else { (icon.y + icon.h).max(bar.y + bar.h) };
        let m = &s.m;
        let px = |v: f32| (v * s.scale).round() as i32;
        let gap = px(crate::layout::GAP);
        let bounds = RECT { left: m.x + gap, right: m.x + m.w - gap, top: m.y + gap, bottom: m.y + m.h - gap };
        Self { bounds, centre: m.x + px(icon.cx()), edge: m.y + px(y) + if above { -gap } else { gap }, above, radius: px(36.0) }
    }

    fn destination(self, w: i32, h: i32) -> Option<(i32, i32)> {
        let bottom = if self.above { self.edge } else { self.edge.saturating_add(h) };
        placement(self.bounds, self.centre, bottom, w, h)
    }

    // Only observe the short handoff following an explicit right-click.
    // In particular, do not reposition an already open menu or its submenu.
    pub(super) fn prepare<'a>(self, exe: Option<&'a str>, name: &str) -> Option<Handoff<'a>> {
        if super::checking() || native_menu().is_some() {
            return None;
        }
        let previous = unsafe { GetForegroundWindow() };
        if qt_popup(previous) {
            return None;
        }
        let image = exe.filter(|p| p.get(1..3) == Some(":\\") && p.to_ascii_lowercase().ends_with(".exe"));
        let caption = product(name)?;
        // Some apps ignore the toolbar rectangle and open at GetCursorPos,
        // including for keyboard/UI Automation requests. Sample once, before
        // Explorer receives the gesture. Never move or follow the cursor.
        let mut point = POINT::default();
        let pointer = unsafe { GetCursorPos(&mut point) }.is_ok().then_some(point);
        Some(Handoff { anchor: self, previous, image, caption, pointer })
    }
}

pub(super) struct Handoff<'a> {
    anchor: Anchor,
    previous: HWND,
    pointer: Option<POINT>,
    image: Option<&'a str>,
    caption: String,
}

fn image_matches(image: Option<&str>, caption: &str, path: &str) -> bool {
    if let Some(expected) = image {
        return expected.eq_ignore_ascii_case(path);
    }
    // Some registered shortcuts have no resolved executable. Only consider
    // an exact basename at the click site, never a partial title match.
    let stem = util::file_stem(path).to_lowercase();
    !stem.is_empty() && (stem == caption || caption.strip_suffix(" desktop") == Some(stem.as_str()))
}

fn popup_class(name: &str) -> bool {
    let Some((version, flags)) = name.strip_prefix("Qt").and_then(|s| s.split_once("QWindowPopup")) else {
        return false;
    };
    !version.is_empty() && version.bytes().all(|b| b.is_ascii_digit()) && matches!(flags, "" | "SaveBits" | "DropShadow" | "DropShadowSaveBits")
}

fn qt_popup(h: HWND) -> bool {
    if h.is_invalid() {
        return false;
    }
    let mut name = [0u16; 96];
    let len = unsafe { GetClassNameW(h, &mut name) }.max(0) as usize;
    popup_class(&String::from_utf16_lossy(&name[..len]))
}

fn native_menu() -> Option<HWND> {
    let mut after = None;
    for _ in 0..8 {
        let h = unsafe { FindWindowExW(None, after, w!("#32768"), None) }.ok()?;
        if unsafe { IsWindowVisible(h) }.as_bool() {
            return Some(h);
        }
        after = Some(h);
    }
    None
}

fn by_button(r: RECT, x: i32, y: i32, radius: i32) -> bool {
    x >= r.left.saturating_sub(radius) && x <= r.right.saturating_add(radius) && (y.abs_diff(r.top).min(y.abs_diff(r.bottom)) <= radius as u32)
}

fn at_pointer(r: RECT, point: POINT, pad: u32) -> bool {
    point.x.abs_diff(r.left).min(point.x.abs_diff(r.right)) <= pad && point.y.abs_diff(r.top).min(point.y.abs_diff(r.bottom)) <= pad
}

fn popup_style(style: WINDOW_STYLE) -> bool {
    // WS_CAPTION combines WS_BORDER and WS_DLGFRAME. A standard menu
    // normally has just the border, which is not a title bar.
    style.contains(WS_POPUP | WS_VISIBLE) && !style.contains(WS_CAPTION) && style.0 & (WS_CHILD | WS_THICKFRAME).0 == 0
}

impl Handoff<'_> {
    fn candidate(&self) -> Option<(HWND, u32, RECT)> {
        let foreground = unsafe { GetForegroundWindow() };
        let h = if foreground != self.previous && qt_popup(foreground) {
            foreground
        } else {
            let menu = native_menu()?;
            let mut gui = GUITHREADINFO { cbSize: std::mem::size_of::<GUITHREADINFO>() as u32, ..Default::default() };
            let thread = unsafe { GetWindowThreadProcessId(menu, None) };
            if thread == 0
                || unsafe { GetGUIThreadInfo(thread, &mut gui) }.is_err()
                || !gui.flags.contains(GUI_INMENUMODE)
                || gui.hwndMenuOwner.is_invalid()
                || unsafe { GetWindowThreadProcessId(gui.hwndMenuOwner, None) } != thread
            {
                return None;
            }
            menu
        };
        let style = WINDOW_STYLE(unsafe { GetWindowLongW(h, GWL_STYLE) } as u32);
        if !popup_style(style) {
            return None;
        }
        let pid = wins::pid(h);
        if pid == 0 || pid == std::process::id() {
            return None;
        }
        let mut r = RECT::default();
        unsafe { GetWindowRect(h, &mut r) }.ok()?;
        (r.right > r.left && r.bottom > r.top).then_some((h, pid, r))
    }

    pub(super) fn position(self, button: Button, current: impl Fn() -> bool) {
        let start = Instant::now();
        let a = self.anchor;
        // Already on the serialized tray worker. Stop at the first new
        // popup, on cancellation, or after a short, bounded grace period.
        while current() && start.elapsed() < Duration::from_millis(280) {
            if let Some((h, pid, r)) = self.candidate() {
                let at_toolbar = by_button(r, button.x, button.y, a.radius);
                let at_icon = by_button(r, a.centre, a.edge, a.radius);
                let at_mouse = self.pointer.is_some_and(|p| at_pointer(r, p, (a.radius / 3) as u32));
                if !at_toolbar && !at_icon && !at_mouse {
                    return;
                }
                // Explorer itself hosts some system items. Only accept its
                // active Win32 menu at the original toolbar button.
                let shell_menu = pid == button.owner && at_toolbar && native_menu() == Some(h) && super::tray_owner(pid);
                if !shell_menu && !util::process_path(pid).is_some_and(|path| image_matches(self.image, &self.caption, &path)) {
                    return;
                }
                let Some((x, y)) = a.destination(r.right.saturating_sub(r.left), r.bottom.saturating_sub(r.top)) else {
                    return;
                };
                if (x, y) != (r.left, r.top) && current() && belongs(h, pid) && self.candidate() == Some((h, pid, r)) {
                    unsafe {
                        let _ = SetWindowPos(h, None, x, y, 0, 0, SWP_ASYNCWINDOWPOS | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOZORDER);
                    }
                }
                return;
            }
            std::thread::sleep(Duration::from_millis(6));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_menu_clears_the_bar_and_stays_on_the_clicked_monitor() {
        let a = Anchor { bounds: RECT { left: 12, top: 12, right: 2548, bottom: 1588 }, centre: 2120, edge: 1510, above: true, radius: 54 };
        assert_eq!(a.destination(297, 182), Some((1972, 1328)));
        assert_eq!(Anchor { centre: 2520, ..a }.destination(297, 182), Some((2251, 1328)));
        let top = Anchor { bounds: RECT { left: -1908, right: -12, top: -348, bottom: 708 }, centre: -1890, edge: -250, above: false, ..a };
        assert_eq!(top.destination(300, 220), Some((-1908, -250)));
        assert_eq!(top.destination(300, 1250), None);
    }

    #[test]
    fn bordered_menus_and_pointer_anchors_exclude_normal_windows() {
        assert!(popup_style(WINDOW_STYLE(0x94800000)));
        assert!(popup_style(WINDOW_STYLE(0x96000000)));
        let popup = WS_POPUP | WS_VISIBLE;
        for style in [WS_CHILD, WS_CAPTION, WS_THICKFRAME] {
            assert!(!popup_style(popup | style));
        }
        assert!(!popup_style(WS_POPUP));
        let r = RECT { left: 575, top: 650, right: 1045, bottom: 1003 };
        assert!(at_pointer(r, POINT { x: 575, y: 1002 }, 18));
        assert!(at_pointer(r, POINT { x: 1046, y: 650 }, 18));
        assert!(!at_pointer(r, POINT { x: 810, y: 1003 }, 18));
        assert!(!at_pointer(r, POINT { x: 575, y: 500 }, 18));
    }

    #[test]
    fn menu_must_belong_to_the_app_and_originate_at_the_button() {
        let r = RECT { left: 2246, top: 1396, right: 2543, bottom: 1578 };
        assert!(by_button(r, 2246, 1570, 54));
        assert!(!by_button(r, 1800, 1570, 54));
        assert!(!by_button(r, 2246, 1490, 54));
        assert!(popup_class("Qt6121QWindowPopupSaveBits"));
        assert!(popup_class("Qt6112QWindowPopupDropShadowSaveBits"));
        assert!(!popup_class("Qt6121QWindowIcon"));
        assert!(!popup_class("Qt6121QWindowPopupTooltip"));
        assert!(image_matches(None, "chat desktop", r"D:\Chat.exe"));
        assert!(!image_matches(None, "chat", r"D:\ChatHelper.exe"));
        assert!(!image_matches(Some(r"D:\Apps\Chat.exe"), "chat", r"D:\Other\Chat.exe"));
    }
}
