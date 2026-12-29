//! Explorer keeps its reservation even after it has hidden Shell_TrayWnd.
//! Release just that strip for a replacement session, never on a pointer event.
//! Recovery uses the current primary taskbar geometry, never coordinates from disk.
use super::{bottom_bar, Flag, Ticket};
use smooth_platform::{util, wins};
use std::path::PathBuf;
use windows::core::BOOL;
use windows::core::{s, w};
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
use windows::Win32::UI::WindowsAndMessaging::*;

fn marker() -> PathBuf {
    util::data_dir().join("win10-work-area.txt")
}

pub(super) fn read() -> Option<Ticket> {
    Ticket::from_file(&marker())
}

pub(super) fn exists() -> bool {
    marker().exists()
}

pub(super) fn forget(ticket: Ticket) -> bool {
    ticket.clear(&marker())
}

#[derive(Clone, Copy, PartialEq)]
struct Change {
    from: RECT,
    to: RECT,
}

fn bounds(screen: RECT, work: RECT, bar: RECT, release: bool) -> Option<Change> {
    let reserved = RECT { bottom: bar.top, ..work };
    let free = RECT { bottom: screen.bottom, ..work };
    if !bottom_bar(screen, reserved, bar) || bar.top <= work.top || work.left >= work.right {
        return None;
    }
    let (from, to) = if release { (reserved, free) } else { (free, reserved) };
    // Never consume a second appbar's strip or undo a new owner of the edge.
    (work == from).then_some(Change { from, to })
}

fn geometry(h: HWND) -> Option<(MONITORINFO, RECT)> {
    let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let mut bar = RECT::default();
    unsafe {
        GetWindowRect(h, &mut bar).ok()?;
        (GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONULL), &mut m).as_bool() && m.dwFlags & 1 != 0).then_some((m, bar))
    }
}

fn matches_frame(frame: RECT, work: RECT) -> bool {
    frame.top.abs_diff(work.top) <= 2 && frame.bottom.abs_diff(work.bottom) <= 2 && frame.left.abs_diff(work.left) <= 2 && frame.right.abs_diff(work.right) <= 2
}

// Windows can keep using Explorer's last reservation for Win+Left/Right even
// when GetMonitorInfo already advertises the full work area. Never infer Snap
// from size alone: an ordinary window can happen to occupy the same rectangle.
type Arranged = unsafe extern "system" fn(HWND) -> BOOL;

fn arranged(h: HWND) -> bool {
    static API: std::sync::OnceLock<Option<Arranged>> = std::sync::OnceLock::new();
    let api = API.get_or_init(|| unsafe {
        // IsWindowArranged isn't exported on every Windows 10 build.
        let module = GetModuleHandleW(w!("user32.dll")).ok()?;
        let f = GetProcAddress(module, s!("IsWindowArranged"))?;
        Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, Arranged>(f))
    });
    api.is_some_and(|f| unsafe { f(h).as_bool() })
}

fn sizing() -> bool {
    let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    unsafe { GetGUIThreadInfo(0, &mut info).is_err() || info.flags.contains(GUI_INMOVESIZE) || GetAsyncKeyState(VK_LBUTTON.0.into()) < 0 }
}

#[derive(Clone, Copy, PartialEq)]
struct Pane {
    h: HWND,
    pid: u32,
    frame: RECT,
    outer: RECT,
}

fn pane(h: HWND) -> Option<Pane> {
    unsafe {
        if !arranged(h)
            || !IsWindowVisible(h).as_bool()
            || IsIconic(h).as_bool()
            || IsZoomed(h).as_bool()
            || !WINDOW_STYLE(GetWindowLongW(h, GWL_STYLE) as u32).contains(WS_THICKFRAME)
            || WINDOW_EX_STYLE(GetWindowLongW(h, GWL_EXSTYLE) as u32).contains(WS_EX_TOOLWINDOW)
            || GetWindow(h, GW_OWNER).is_ok()
        {
            return None;
        }
        let mut cloaked = 0u32;
        DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut cloaked).cast(), size_of::<u32>() as u32).ok()?;
        if cloaked != 0 {
            return None;
        }
        let mut frame = RECT::default();
        let mut outer = RECT::default();
        DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut frame).cast(), size_of::<RECT>() as u32).ok()?;
        GetWindowRect(h, &mut outer).ok()?;
        let pid = wins::pid(h);
        (pid != 0).then_some(Pane { h, pid, frame, outer })
    }
}

fn side(frame: RECT, change: Change) -> Option<usize> {
    let r = change.from;
    if frame.left >= frame.right || frame.top.abs_diff(r.top) > 2 || (frame.bottom.abs_diff(r.bottom) > 2 && frame.bottom.abs_diff(change.to.bottom) > 2) {
        return None;
    }
    if frame.left.abs_diff(r.left) <= 2 && frame.right < r.right - 2 {
        Some(0)
    } else if frame.right.abs_diff(r.right) <= 2 && frame.left > r.left + 2 {
        Some(1)
    } else {
        None
    }
}

fn paired(left: RECT, right: RECT, change: Change) -> bool {
    side(left, change) == Some(0) && side(right, change) == Some(1) && left.right.abs_diff(right.left) <= 4 && [left, right].iter().any(|r| r.bottom.abs_diff(change.to.bottom) > 2)
}

#[derive(Default)]
struct Pair([Option<Pane>; 2]);

impl Pair {
    fn consider(&mut self, h: HWND, change: Change) {
        if self.0.iter().all(Option::is_some) {
            return;
        }
        if let Some(p) = pane(h) {
            if let Some(i) = side(p.frame, change) {
                // Enumeration is in z-order. Only consider the top pane on each side.
                self.0[i].get_or_insert(p);
            }
        }
    }

    fn fit(self, change: Change) {
        let [Some(a), Some(b)] = self.0 else { return };
        if !paired(a.frame, b.frame, change) || sizing() || pane(a.h) != Some(a) || pane(b.h) != Some(b) {
            return;
        }
        for p in [a, b] {
            if p.frame.bottom.abs_diff(change.to.bottom) > 2 {
                resize(p.h, p.outer, change.to.bottom - p.frame.bottom);
            }
        }
    }
}

fn resize(h: HWND, outer: RECT, dy: i32) {
    let height = outer.bottom - outer.top + dy;
    if height > 0 && outer.right > outer.left {
        unsafe {
            let _ = SetWindowPos(h, None, 0, 0, outer.right - outer.left, height, SWP_ASYNCWINDOWPOS | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
        }
    }
}

// For a new pair after the switch, reuse the existing window list. No
// continuous enumeration, work-area writes or resizing during a Snap drag.
pub(super) fn check_pair(ticket: Ticket, windows: impl Iterator<Item = isize>) {
    let h = util::hwnd(ticket.bar);
    let Some((m, bar)) = geometry(h) else { return };
    let Some(back) = bounds(m.rcMonitor, m.rcWork, bar, false) else { return };
    if unsafe { IsWindowVisible(h).as_bool() } {
        return;
    }
    let change = Change { from: back.to, to: back.from };
    let mut pair = Pair::default();
    for hwnd in windows {
        pair.consider(util::hwnd(hwnd), change);
    }
    pair.fit(change);
}

struct Fitting {
    change: Change,
    pair: Pair,
}

// An existing maximized window need not re-query the monitor on its own.
// Preserve its invisible resize borders, focus, z-order and restored bounds.
unsafe extern "system" fn fit(h: HWND, param: LPARAM) -> BOOL {
    let fitting = &mut *(param.0 as *mut Fitting);
    let change = fitting.change;
    fitting.pair.consider(h, change);
    if !IsZoomed(h).as_bool() || !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() {
        return true.into();
    }
    let style = WINDOW_STYLE(GetWindowLongW(h, GWL_STYLE) as u32);
    if !style.contains(WS_CAPTION) && !style.contains(WS_THICKFRAME) {
        return true.into();
    }
    let mut frame = RECT::default();
    let mut outer = RECT::default();
    if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut frame).cast(), size_of::<RECT>() as u32).is_ok()
        && matches_frame(frame, change.from)
        && GetWindowRect(h, &mut outer).is_ok()
        && IsZoomed(h).as_bool()
    {
        resize(h, outer, change.to.bottom - frame.bottom);
    }
    true.into()
}

fn apply(ticket: Ticket, change: Change) -> bool {
    // The disk write can span a DPI change, a new appbar or an Explorer restart.
    let h = util::hwnd(ticket.bar);
    let Some((m, bar)) = geometry(h) else { return false };
    let release = change.to.bottom > change.from.bottom;
    if bounds(m.rcMonitor, m.rcWork, bar, release) != Some(change) || !ticket.matches() || release && unsafe { IsWindowVisible(h).as_bool() } {
        return false;
    }
    let mut rect = change.to;
    // No profile write and no broadcast. A broadcast makes Explorer reserve
    // the same strip again, and unrelated applications would receive it too.
    unsafe {
        if SystemParametersInfoW(SPI_SETWORKAREA, 0, Some((&raw mut rect).cast()), Default::default()).is_err() || !geometry(h).is_some_and(|(m, _)| m.rcWork == change.to) {
            return false;
        }
        let mut fitting = Fitting { change, pair: Pair::default() };
        if EnumWindows(Some(fit), LPARAM(&raw mut fitting as isize)).is_ok() {
            fitting.pair.fit(change);
        }
    }
    true
}

// A different appbar's reservation is a valid no-op. A failed operation
// on Explorer's own bottom strip must be reported to the session.
pub(super) fn expand(ticket: Ticket, expanded: &Flag) -> bool {
    let h = util::hwnd(ticket.bar);
    let Some((m, bar)) = geometry(h) else { return false };
    let Some(change) = bounds(m.rcMonitor, m.rcWork, bar, true) else { return true };
    if unsafe { IsWindowVisible(h).as_bool() } || Ticket::read(false) != Some(ticket) || !ticket.matches() {
        return false;
    }
    if read() != Some(ticket) && (exists() || smooth_core::store::write_atomic(&marker(), ticket.identity().as_bytes()).is_err()) {
        return false;
    }
    // Arm before SPI_SETWORKAREA, including a crash before verification.
    expanded.arm() && apply(ticket, change)
}

pub(super) fn owns_edge(ticket: Ticket) -> bool {
    geometry(util::hwnd(ticket.bar)).is_some_and(|(m, bar)| bounds(m.rcMonitor, m.rcWork, bar, false).is_some()) && read() == Some(ticket)
}

fn owns_workspace(ticket: Ticket, saved: Option<Ticket>, armed: bool) -> bool {
    saved.map_or(armed, |t| t == ticket)
}

pub(super) fn restore(ticket: Ticket, expanded: Option<&Flag>) -> bool {
    let saved = read();
    let armed = expanded.is_some_and(Flag::armed);
    if !owns_workspace(ticket, saved, armed) {
        // A torn marker with no live proof must never authorize a work-area change.
        return saved.is_none() && (!exists() || forget(ticket));
    }
    if ticket.matches() {
        let h = util::hwnd(ticket.bar);
        let Some((m, bar)) = geometry(h) else { return false };
        if let Some(change) = bounds(m.rcMonitor, m.rcWork, bar, false) {
            if !apply(ticket, change) {
                return false;
            }
        }
    }
    if !forget(ticket) {
        return false;
    }
    if let Some(flag) = expanded {
        flag.clear();
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    const SCREEN: RECT = RECT { left: 0, top: 0, right: 2560, bottom: 1600 };
    const BAR: RECT = RECT { top: 1540, ..SCREEN };
    const WORK: RECT = RECT { top: 35, left: 24, bottom: 1540, ..SCREEN };

    #[test]
    fn only_restore_our_own_release_when_a_marker_goes_missing() {
        let t = Ticket { owner: 23, bar: 111, explorer: 42 };
        assert!(!owns_workspace(t, None, false));
        assert!(owns_workspace(t, None, true));
        assert!(owns_workspace(t, Some(t), false));
        assert!(!owns_workspace(t, Some(Ticket { owner: 24, ..t }), true));
        assert!(!owns_workspace(t, Some(Ticket { explorer: 43, ..t }), true));
    }

    #[test]
    fn only_release_and_restore_the_bottom_reservation_once() {
        let free = bounds(SCREEN, WORK, BAR, true).unwrap().to;
        assert_eq!(free, RECT { bottom: SCREEN.bottom, ..WORK });
        assert!(bounds(SCREEN, free, BAR, true).is_none());
        assert_eq!(bounds(SCREEN, free, BAR, false).unwrap().to, WORK);
        assert!(bounds(SCREEN, WORK, BAR, false).is_none());
        for release in [true, false] {
            assert!(bounds(SCREEN, RECT { bottom: 1500, ..WORK }, BAR, release).is_none());
            assert!(bounds(SCREEN, WORK, RECT { right: 40, ..SCREEN }, release).is_none());
        }
    }

    #[test]
    fn split_screen_keeps_the_divider_and_skips_a_correct_pair() {
        let work = RECT { bottom: 1540, ..SCREEN };
        let open = bounds(SCREEN, work, BAR, true).unwrap();
        let close = bounds(SCREEN, SCREEN, BAR, false).unwrap();
        for split in [860, 1280, 1700] {
            let left = RECT { right: split, ..work };
            let right = RECT { left: split, ..work };
            let full_left = RECT { right: split, ..SCREEN };
            let full_right = RECT { left: split, ..SCREEN };
            assert!(paired(left, right, open));
            assert!(paired(full_left, right, open));
            assert!(paired(left, full_right, open));
            assert!(!paired(full_left, full_right, open));
            assert!(paired(full_left, full_right, close));
            assert!(!paired(left, right, close));
        }
    }

    #[test]
    fn split_screen_respects_other_edges_and_dpi_rounding() {
        let change = bounds(SCREEN, WORK, BAR, true).unwrap();
        let left = RECT { right: 1329, top: 34, bottom: 1541, ..WORK };
        let right = RECT { left: 1330, right: 2559, ..WORK };
        assert!(paired(left, right, change));
        assert!(!paired(RECT { left: 0, ..left }, right, change));
        assert!(!paired(RECT { top: 0, ..left }, right, change));
    }

    #[test]
    fn split_screen_rejects_corners_separate_displays_and_missing_neighbours() {
        let change = bounds(SCREEN, WORK, BAR, true).unwrap();
        let left = RECT { right: 1280, ..WORK };
        let right = RECT { left: 1280, ..WORK };
        for other in [
            SCREEN,
            WORK,
            left,
            RECT { top: 800, ..right },
            RECT { bottom: 800, ..right },
            RECT { left: 1300, ..right },
            RECT { left: 1260, ..right },
            RECT { bottom: 1520, ..right },
            RECT { left: 2560, right: 3840, ..right },
        ] {
            assert!(!paired(left, other, change));
        }
        assert!(!paired(right, left, change));
    }

    #[test]
    fn only_fit_windows_that_filled_the_old_area() {
        assert!(matches_frame(RECT { bottom: 1539, ..WORK }, WORK));
        assert!(!matches_frame(SCREEN, WORK));
        assert!(!matches_frame(RECT { right: 1280, ..WORK }, WORK));
        assert!(!matches_frame(RECT { left: -2560, right: 0, ..WORK }, WORK));
    }
}
