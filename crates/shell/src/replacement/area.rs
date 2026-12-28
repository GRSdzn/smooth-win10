//! Explorer keeps its reservation even after it has hidden Shell_TrayWnd.
//! Release just that strip for a replacement session, never on a pointer event.
//! Recovery uses the current primary taskbar geometry, never coordinates from disk.
use super::{bottom_bar, Flag, Ticket};
use smooth_platform::util;
use std::path::PathBuf;
use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::*;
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

// An existing maximized window need not re-query the monitor on its own.
// Preserve its invisible resize borders, focus, z-order and restored bounds.
unsafe extern "system" fn fit(h: HWND, param: LPARAM) -> BOOL {
    let change = &*(param.0 as *const Change);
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
        let height = outer.bottom - outer.top + (change.to.bottom - frame.bottom);
        if height > 0 {
            let _ = SetWindowPos(h, None, 0, 0, outer.right - outer.left, height, SWP_ASYNCWINDOWPOS | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
        }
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
        let _ = EnumWindows(Some(fit), LPARAM(&raw const change as isize));
    }
    true
}

pub(super) fn expand(ticket: Ticket, expanded: &Flag) {
    let h = util::hwnd(ticket.bar);
    let Some((m, bar)) = geometry(h) else { return };
    let Some(change) = bounds(m.rcMonitor, m.rcWork, bar, true) else { return };
    if unsafe { IsWindowVisible(h).as_bool() } || Ticket::read(false) != Some(ticket) || !ticket.matches() {
        return;
    }
    if read() != Some(ticket) && (exists() || smooth_core::store::write_atomic(&marker(), ticket.identity().as_bytes()).is_err()) {
        return;
    }
    // Arm before SPI_SETWORKAREA, including a crash before verification.
    if expanded.arm() {
        apply(ticket, change);
    }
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
    fn only_fit_windows_that_filled_the_old_area() {
        assert!(matches_frame(RECT { bottom: 1539, ..WORK }, WORK));
        assert!(!matches_frame(SCREEN, WORK));
        assert!(!matches_frame(RECT { right: 1280, ..WORK }, WORK));
        assert!(!matches_frame(RECT { left: -2560, right: 0, ..WORK }, WORK));
    }
}
