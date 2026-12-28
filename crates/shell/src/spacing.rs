//! Optional extra room above Explorer's taskbar. The hidden host belongs to
//! this session. Explorer owns the work area, including removal of our appbar.
use smooth_platform::util::{hwnd, Monitor};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, HMONITOR, MONITORINFO};
use windows::Win32::UI::Shell::{SHAppBarMessage, ABE_BOTTOM, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, ABM_WINDOWPOSCHANGED, APPBARDATA};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER};

fn data(host: isize) -> APPBARDATA {
    APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: hwnd(host), uCallbackMessage: crate::win::STRIP, uEdge: ABE_BOTTOM, ..Default::default() }
}

pub fn release(host: isize) {
    unsafe { SHAppBarMessage(ABM_REMOVE, &mut data(host)) };
}

/// The taskbar keeps its existing reservation. Only ask for the difference.
/// Do not put an appbar over someone else's reservation or a side taskbar.
fn extra(screen: RECT, taskbar: RECT, wanted: i32) -> Option<RECT> {
    let top = screen.bottom.checked_sub(wanted)?;
    if taskbar.left > screen.left + 2
        || taskbar.right < screen.right - 2
        || (taskbar.bottom - screen.bottom).abs() > 3
        || taskbar.top > screen.bottom - 16
        || top >= taskbar.top
        || top <= screen.top + (screen.bottom - screen.top) / 2
    {
        return None;
    }
    Some(RECT { top, bottom: taskbar.top, ..screen })
}

/// Retry transient Explorer failures from the existing session health tick.
/// ABN_POSCHANGED may be sent from our own cleanup and must never drive a loop.
#[derive(Default)]
struct Retry {
    failures: u8,
    at: Option<Instant>,
}

impl Retry {
    fn failed(&mut self, now: Instant) {
        self.failures = self.failures.saturating_add(1);
        self.at = match self.failures {
            1 => Some(now + Duration::from_secs(1)),
            2 => Some(now + Duration::from_secs(3)),
            _ => None,
        };
    }

    fn due(&self, now: Instant) -> bool {
        self.at.is_some_and(|at| at <= now)
    }
}

#[derive(Default)]
pub struct Space {
    retry: Retry,
    // An unsuccessful request must not cause another attempt on every
    // ABN_POSCHANGED sent by the shell in response to our own cleanup.
    requested: Option<RECT>,
    registered: Option<isize>,
}

impl Space {
    pub fn clear(&mut self) {
        self.requested = None;
        self.retry = Retry::default();
        self.unregister();
    }

    pub fn retry_due(&self) -> bool {
        self.registered.is_none() && self.retry.due(Instant::now())
    }

    fn failed(&mut self, request: RECT) {
        self.unregister();
        self.requested = Some(request);
        self.retry.failed(Instant::now());
    }

    fn unregister(&mut self) {
        if let Some(host) = self.registered.take() {
            release(host);
        }
    }

    pub fn update(&mut self, host: isize, bar: isize, monitor: &Monitor, wanted: i32) {
        if wanted == 0 || !monitor.primary {
            self.clear();
            return;
        }
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let mut taskbar = RECT::default();
        if unsafe { !GetMonitorInfoW(HMONITOR(monitor.id as _), &mut info).as_bool() || GetWindowRect(hwnd(bar), &mut taskbar).is_err() } {
            self.clear();
            return;
        }
        let Some(next) = extra(info.rcMonitor, taskbar, wanted) else {
            self.clear();
            return;
        };
        let work = info.rcWork.bottom;
        if self.requested == Some(next) {
            if self.registered.is_some() {
                if (next.top - work).abs() > 2 {
                    self.failed(next);
                } else {
                    self.retry = Retry::default();
                }
                return;
            }
            if !self.retry_due() {
                return;
            }
        } else {
            self.retry = Retry::default();
        }
        if (work - next.bottom).abs() > 2 && !(self.registered.is_some() && self.requested.is_some_and(|last| (work - last.top).abs() <= 2)) {
            // Do not reclaim an edge now occupied by a different appbar.
            self.clear();
            return;
        }
        if self.place(host, next) {
            self.requested = Some(next);
            self.retry.at = None;
        } else {
            self.failed(next);
        }
    }

    fn place(&mut self, host: isize, r: RECT) -> bool {
        let mut d = data(host);
        unsafe {
            if self.registered.is_none() {
                if SHAppBarMessage(ABM_NEW, &mut d) == 0 {
                    return false;
                }
                self.registered = Some(host);
            }
            d.rc = r;
            if SHAppBarMessage(ABM_QUERYPOS, &mut d) == 0 || d.rc.bottom != r.bottom {
                return false;
            }
            d.rc.top = r.top;
            if SHAppBarMessage(ABM_SETPOS, &mut d) == 0 || d.rc != r {
                return false;
            }
            // The host never paints or takes input. The compositor overlay
            // continues to use the whole screen and the actual new rcWork.
            if SetWindowPos(hwnd(host), None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE).is_err() {
                return false;
            }
            SHAppBarMessage(ABM_WINDOWPOSCHANGED, &mut d);
        }
        true
    }
}

impl Drop for Space {
    fn drop(&mut self) {
        self.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retries_are_bounded_and_do_not_respond_to_immediate_callbacks() {
        let start = Instant::now();
        let mut r = Retry::default();
        assert!(!r.due(start));
        r.failed(start);
        assert!(!r.due(start + Duration::from_millis(999)));
        assert!(r.due(start + Duration::from_secs(1)));
        r.failed(start + Duration::from_secs(1));
        assert!(!r.due(start + Duration::from_secs(3)));
        assert!(r.due(start + Duration::from_secs(4)));
        r.failed(start + Duration::from_secs(4));
        assert!(!r.due(start + Duration::from_secs(3600)));
        let mut space = Space { retry: r, ..Default::default() };
        space.clear();
        assert_eq!(space.retry.failures, 0);
    }

    #[test]
    fn only_add_the_missing_height_above_explorer() {
        let screen = RECT { left: 0, top: 0, right: 2560, bottom: 1600 };
        let bar = RECT { top: 1540, ..screen };
        assert_eq!(extra(screen, bar, 87), Some(RECT { top: 1513, bottom: 1540, ..screen }));
        for wanted in [0, 40, 60, 900] {
            assert!(extra(screen, bar, wanted).is_none());
        }
        assert!(extra(screen, RECT { right: 90, ..bar }, 87).is_none());
        assert!(extra(screen, RECT { bottom: 1530, ..bar }, 87).is_none());
        assert!(extra(screen, RECT { top: 1480, ..bar }, 87).is_none());
    }
}
