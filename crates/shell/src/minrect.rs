//! Let Windows draw the *only* minimize/restore transition. No screenshots,
//! duplicate thumbnail, window changes, hooks in other processes or frame timer.
//! A live dock click overrides the remembered resting position of each icon.
use crate::state::WindowTarget;
use smooth_core::Rect;
use smooth_platform::{util::hwnd, wins};
use std::cell::Cell;
use std::mem::{align_of, size_of};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{LPARAM, LRESULT};
use windows::Win32::Graphics::Gdi::{MonitorFromWindow, MONITOR_DEFAULTTONULL};
use windows::Win32::System::Threading::GetCurrentThreadStackLimits;
use windows::Win32::UI::WindowsAndMessaging::{InSendMessageEx, IsIconic, ISMEX_SEND};

const TTL: Duration = Duration::from_millis(650);
type Bounds = [i16; 4];

#[derive(Clone, Copy)]
struct Anchor {
    target: WindowTarget,
    bounds: Bounds,
    expires: Instant,
}
thread_local! {
    static ICONS: std::cell::RefCell<Vec<(WindowTarget,isize,Bounds)>>=const{std::cell::RefCell::new(Vec::new())};
    static PENDING: Cell<Option<Anchor>> = const { Cell::new(None) };
}

pub fn remember(icons: impl Iterator<Item = (WindowTarget, isize, Rect)>) {
    ICONS.with_borrow_mut(|cache| {
        cache.clear();
        cache.extend(icons.filter_map(|(target, monitor, r)| Some((target, monitor, physical(r)?))));
    });
}

fn usable(b: Bounds) -> bool {
    b == [0; 4] || valid(b)
}

fn physical(r: Rect) -> Option<Bounds> {
    let edge = |v: f32| v.is_finite().then(|| i16::try_from(v.round() as i32).ok()).flatten();
    let b = [edge(r.x)?, edge(r.y)?, edge(r.right())?, edge(r.bottom())?];
    valid(b).then_some(b)
}

fn valid([l, t, r, b]: Bounds) -> bool {
    (2..=4096).contains(&(i32::from(r) - i32::from(l))) && (2..=4096).contains(&(i32::from(b) - i32::from(t)))
}

pub fn cancel() {
    PENDING.set(None);
}

pub fn arm(target: WindowTarget, monitor: isize, source: Rect, minimize: bool) -> bool {
    cancel();
    let Some(bounds) = physical(source) else { return false };
    let w = hwnd(target.hwnd);
    if target.hwnd == 0 || target.pid == 0 || monitor == 0 || wins::pid(w) != target.pid {
        return false;
    }
    unsafe {
        // A foreground switch to an already visible window needs no anchor.
        if IsIconic(w).as_bool() == minimize || MonitorFromWindow(w, MONITOR_DEFAULTTONULL).0 as isize != monitor {
            return false;
        }
    }
    PENDING.set(Some(Anchor { target, bounds, expires: Instant::now() + TTL }));
    true
}

// On Windows 10 the synchronous SHELLHOOK message carries the window
// handle followed by *four signed 16-bit* coordinates in the rc slot.
// Writing a Win32 RECT here corrupts the packet instead of setting its bounds.
// Read and change only this prefix. Ignore invalid or differently packed data.
#[repr(C)]
struct Request {
    window: isize,
    bounds: Bounds,
}

fn inside_frame(p: usize, local: usize, low: usize, high: usize) -> bool {
    p.is_multiple_of(align_of::<Request>()) && p > local && p >= low && p - local < 65536 && p.checked_add(size_of::<Request>()).is_some_and(|end| end <= high)
}

fn pending(now: Instant) -> Option<Anchor> {
    let a = PENDING.get()?;
    if now >= a.expires {
        cancel();
        return None;
    }
    Some(a)
}

// Registered messages may also be posted by unrelated apps. Accept only the
// synchronous, aligned USER32 packet in the current thread's active stack.
// Never enqueue, retain or dereference a parameter from a posted message.
unsafe fn packet(l: LPARAM) -> Option<*mut Request> {
    let (mut low, mut high) = (0, 0);
    unsafe {
        if InSendMessageEx(None) != ISMEX_SEND {
            return None;
        }
        GetCurrentThreadStackLimits(&mut low, &mut high);
    }
    inside_frame(l.0 as usize, std::ptr::addr_of!(low) as usize, low, high).then_some(l.0 as *mut Request)
}

/// # Safety
/// Called only inside the shell host's HSHELL_GETMINRECT window procedure.
/// USER32 lends the caller the mutable request until this callback returns.
pub unsafe fn reply(l: LPARAM) -> LRESULT {
    let click = pending(Instant::now());
    if click.is_none() && ICONS.with_borrow(Vec::is_empty) {
        return LRESULT(0);
    }
    unsafe {
        let Some(p) = packet(l) else { return LRESULT(0) };
        let h = (*p).window;
        if h == 0 || !usable((*p).bounds) {
            return LRESULT(0);
        }
        let live = click.filter(|a| a.target.hwnd == h);
        let (target, bounds) = if let Some(a) = live {
            (a.target, a.bounds)
        } else {
            let Some((target, monitor, bounds)) = ICONS.with_borrow(|icons| icons.iter().find(|(t, _, _)| t.hwnd == h).copied()) else { return LRESULT(0) };
            if monitor == 0 || MonitorFromWindow(hwnd(h), MONITOR_DEFAULTTONULL).0 as isize != monitor {
                return LRESULT(0);
            }
            (target, bounds)
        };
        if target.pid == 0 || wins::pid(hwnd(h)) != target.pid {
            return LRESULT(0);
        }
        (*p).bounds = bounds;
        if live.is_some() {
            cancel();
        }
    }
    LRESULT(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::rect;

    #[test]
    fn cached_icons_follow_layout_and_accept_empty_shell_position() {
        let t = WindowTarget { hwnd: 10, pid: 20 };
        remember([(t, 1, rect(120., 300., 32., 32.))].into_iter());
        assert_eq!(ICONS.with_borrow(|v| v[0].2), [120, 300, 152, 332]);
        remember(std::iter::empty());
        assert!(ICONS.with_borrow(Vec::is_empty));
        assert!(usable([0; 4]));
        assert!(!usable([300, 200, 0, 0]));
    }
    #[test]
    fn native_coordinates_are_signed_physical_pixels() {
        assert_eq!(size_of::<Request>(), size_of::<isize>() + 8);
        assert_eq!(physical(rect(-1420.4, -52.1, 38., 38.)), Some([-1420, -52, -1382, -14]));
        for k in [1., 1.25, 1.5, 2.] {
            let b = physical(rect(400. * k, 1020. * k, 32. * k, 32. * k)).unwrap();
            assert_eq!(b, [400., 1020., 432., 1052.].map(|v| (v * k) as i16));
        }
        for r in [rect(-40000., 5., 4., 5.), rect(32760., 10., 20., 20.), rect(f32::NAN, 0., 20., 20.), rect(0., 2., 0., 3.)] {
            assert_eq!(physical(r), None);
        }
        assert!(!valid([602, 0, 1540, 0]));
        assert!(!valid([1, -1, 1540, 0]));
        assert!(valid([602, 1540, 675, 1600]));
    }

    #[test]
    fn reject_null_unaligned_and_out_of_frame_packets() {
        for p in [0, 1, 4096, 4097, 8013, 8184, 8192, usize::MAX] {
            assert!(!inside_frame(p, 4096, 2048, 8192));
        }
        assert!(inside_frame(4144, 4096, 2048, 8192));
        assert!(!inside_frame(128 * 1024, 4096, 2048, usize::MAX));
    }

    #[test]
    fn no_reuse_after_timeout_or_cancellation() {
        let expires = Instant::now() + TTL;
        let target = WindowTarget { hwnd: 1, pid: 1 };
        let a = Anchor { target, bounds: [10, 20, 50, 60], expires };
        PENDING.set(Some(a));
        assert_eq!(pending(expires - TTL).unwrap().target, target);
        assert!(pending(expires).is_none());
        assert!(PENDING.get().is_none());
        PENDING.set(Some(a));
        cancel();
        assert!(pending(expires - TTL).is_none());
    }

    /// Opt in only on a real Windows 10 desktop. A passive second receiver
    /// verifies the coordinates echoed by Windows for our own no-activate
    /// window. No capture, application automation or desktop setting changes.
    #[test]
    #[ignore = "briefly shows one private non-activating sample window"]
    fn native_round_trip() {
        use windows::core::w;
        use windows::Win32::Foundation::{HWND, WPARAM};
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::UI::WindowsAndMessaging::*;
        thread_local! {
            static MSG_ID: Cell<u32> = const { Cell::new(0) };
            static OWN: Cell<isize> = const { Cell::new(0) };
            static FIRST: Cell<isize> = const { Cell::new(0) };
            static SECOND: Cell<isize> = const { Cell::new(0) };
            static OBSERVED: Cell<Option<Bounds>> = const { Cell::new(None) };
        }
        unsafe extern "system" fn receive(h: HWND, msg: u32, code: WPARAM, l: LPARAM) -> LRESULT {
            unsafe {
                if msg != 0 && msg == MSG_ID.get() && code.0 == HSHELL_GETMINRECT as usize {
                    if FIRST.get() == h.0 as isize {
                        return reply(l);
                    }
                    if SECOND.get() == h.0 as isize {
                        if let Some(p) = packet(l) {
                            if (*p).window == OWN.get() {
                                OBSERVED.set(Some((*p).bounds));
                            }
                        }
                    }
                    return LRESULT(0);
                }
                DefWindowProcW(h, msg, code, l)
            }
        }
        struct Private(HWND);
        impl Drop for Private {
            fn drop(&mut self) {
                unsafe {
                    if [FIRST.get(), SECOND.get()].contains(&(self.0 .0 as isize)) {
                        let _ = DeregisterShellHookWindow(self.0);
                    }
                    let _ = DestroyWindow(self.0);
                }
            }
        }
        fn pump() {
            let end = Instant::now() + Duration::from_millis(330);
            while Instant::now() < end {
                unsafe {
                    let mut msg = MSG::default();
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        let _ = DispatchMessageW(&msg);
                    }
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        unsafe {
            let instance = GetModuleHandleW(None).unwrap();
            let class = w!("SmoothNativeAnchorTest");
            let wc = WNDCLASSW { lpfnWndProc: Some(receive), hInstance: instance.into(), lpszClassName: class, ..Default::default() };
            assert_ne!(RegisterClassW(&wc), 0);
            MSG_ID.set(RegisterWindowMessageW(w!("SHELLHOOK")));
            assert_ne!(MSG_ID.get(), 0);
            let make = |style, ex| Private(CreateWindowExW(WS_EX_NOACTIVATE | ex, class, w!("Smooth · animation test"), style, 48, 140, 270, 120, None, None, Some(instance.into()), None).unwrap());
            let first = make(WS_POPUP, WS_EX_TOOLWINDOW);
            let second = make(WS_POPUP, WS_EX_TOOLWINDOW);
            FIRST.set(first.0 .0 as isize);
            SECOND.set(second.0 .0 as isize);
            assert!(RegisterShellHookWindow(first.0).as_bool());
            assert!(RegisterShellHookWindow(second.0).as_bool());
            let sample = make(WS_OVERLAPPEDWINDOW, WS_EX_APPWINDOW);
            let h = sample.0;
            OWN.set(h.0 as isize);
            let target = WindowTarget { hwnd: OWN.get(), pid: std::process::id() };
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            pump();
            let monitor = MonitorFromWindow(h, MONITOR_DEFAULTTONULL).0 as isize;
            let source = rect(186., 410., 42., 42.);
            assert!(!arm(target, monitor, source, false));
            assert!(!arm(WindowTarget { pid: target.pid + 1, ..target }, monitor, source, true));
            assert!(!arm(target, monitor.wrapping_add(1), source, true));
            for (minimize, mode) in [(true, SW_SHOWMINNOACTIVE), (false, SW_SHOWNOACTIVATE)] {
                OBSERVED.set(None);
                assert!(arm(target, monitor, source, minimize));
                let _ = ShowWindow(h, mode);
                pump();
                assert_eq!(IsIconic(h).as_bool(), minimize);
                eprintln!("minimize={minimize} Windows echoed {:?}", OBSERVED.get());
                assert_eq!(OBSERVED.get(), physical(source));
                assert!(PENDING.get().is_none());
            }
            // Title-bar or keyboard commands have no preceding dock click.
            remember([(target, monitor, source)].into_iter());
            for mode in [SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE] {
                OBSERVED.set(None);
                let _ = ShowWindow(h, mode);
                pump();
                assert_eq!(OBSERVED.get(), physical(source));
            }
            remember(std::iter::empty());
            let _ = ShowWindow(h, SW_HIDE);
            drop((sample, second, first));
            let _ = UnregisterClassW(class, Some(instance.into()));
        }
    }
}
