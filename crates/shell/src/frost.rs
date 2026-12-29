//! Windows 10's desktop compositor can blur the region of a window. Keep this
//! separate from the full-size compositor target and from the input region.
//! Only our own rounded rectangles are passed to DWM. No desktop pixels are read.
use crate::win;
use smooth_platform::util::{hwnd, id};
use std::time::{Duration, Instant};
use windows::core::{s, w, BOOL};
use windows::Win32::Foundation::{COLORREF, HWND};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::UI::WindowsAndMessaging::*;

pub const STRENGTH: u8 = 145;
pub fn strength(percent: u8) -> u8 {
    // The Windows 10 accent policy has a fixed kernel. At the top end
    // remove the last sharp contribution without stacking more windows.
    let p = f32::from(percent.min(100));
    if p <= 57. {
        return (p * 2.55).round() as u8;
    }
    let x = (p - 57.) / 43.;
    // Keep at least one alpha step per percentage point.
    STRENGTH + (p as u8 - 57) + (67. * (1. - (1. - x).powi(4))).round() as u8
}
pub type Region = (i32, i32, i32, i32, i32);

/// The accent policy is optional. Resolve the system export on the already
/// loaded user32, and drop the passive window on any failure.
fn enable(h: HWND) -> bool {
    #[repr(C)]
    struct Policy {
        state: u32,
        flags: u32,
        color: u32,
        animation: u32,
    }
    #[repr(C)]
    struct Attribute {
        kind: u32,
        policy: *mut Policy,
        size: usize,
    }
    const WCA_ACCENT_POLICY: u32 = 19;
    const ACCENT_ENABLE_BLURBEHIND: u32 = 3;
    type Apply = unsafe extern "system" fn(HWND, *const Attribute) -> BOOL;
    let mut policy = Policy { state: ACCENT_ENABLE_BLURBEHIND, flags: 0, color: 0, animation: 0 };
    let data = Attribute { kind: WCA_ACCENT_POLICY, policy: &mut policy, size: size_of::<Policy>() };
    unsafe {
        let Ok(lib) = GetModuleHandleW(w!("user32.dll")) else { return false };
        let Some(proc) = GetProcAddress(lib, s!("SetWindowCompositionAttribute")) else { return false };
        // SAFETY: WINAPI calling convention, pointer-sized cbData, both structs live through the synchronous call.
        let apply: Apply = std::mem::transmute(proc);
        apply(h, &data).as_bool()
    }
}

struct Window(isize);

impl Drop for Window {
    fn drop(&mut self) {
        win::destroy(self.0);
    }
}

impl Window {
    fn new() -> Option<Self> {
        unsafe {
            let style = WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_NOREDIRECTIONBITMAP | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
            let h = CreateWindowExW(style, win::CLASS, w!(""), WS_POPUP, 0, 0, 1, 1, None, None, Some(GetModuleHandleW(None).ok()?.into()), None).ok()?;
            let window = Self(id(h));
            // Mix the blurred and original desktop instead of replacing all detail.
            SetLayeredWindowAttributes(h, COLORREF(0), STRENGTH, LWA_ALPHA).ok()?;
            enable(h).then_some(window)
        }
    }

    fn place(&self, above: isize, origin: (i32, i32), shape: Region, previous: Option<Region>, visible: bool) -> bool {
        let (x, y, ..) = shape;
        let size = |(l, t, r, b, q): Region| (r - l, b - t, q);
        let (w, h, radius) = size(shape);
        if w <= 0 || h <= 0 {
            return false;
        }
        let mut flags = SWP_NOACTIVATE | SWP_NOOWNERZORDER;
        if previous.map(size) == Some((w, h, radius)) {
            flags |= SWP_NOSIZE;
        } else if !win::region(self.0, &[(0, 0, w, h, radius)]) {
            return false;
        }
        // Once placed behind the visual, sliding a window does not need
        // another visibility notification or z-order change.
        flags |= if previous.is_some() {
            SWP_NOZORDER
        } else if !visible {
            SWP_HIDEWINDOW
        } else {
            SWP_SHOWWINDOW
        };
        unsafe { SetWindowPos(hwnd(self.0), Some(hwnd(above)), origin.0 + x, origin.1 + y, w, h, flags).is_ok() }
    }
}

// Allocate only when a new clipped region appears. During the short reveal
// all frames reuse these buffers and change only the layered-window alpha.
struct Reveal {
    start: Instant,
    duration: Duration,
    boxes: Vec<Region>,
    from: Vec<u8>,
    target: Vec<u8>,
    levels: Vec<u8>,
    next: Instant,
}

impl Reveal {
    fn sample(&mut self, now: Instant, period: Duration) -> Option<Instant> {
        let elapsed = now.saturating_duration_since(self.start);
        if elapsed >= self.duration {
            self.levels.copy_from_slice(&self.target);
            return None;
        }
        let t = elapsed.as_secs_f32() / self.duration.as_secs_f32();
        let k = 1. - (1. - t).powi(2);
        for ((out, &a), &b) in self.levels.iter_mut().zip(&self.from).zip(&self.target) {
            *out = (a as f32 + (b as f32 - a as f32) * k).round() as u8;
        }
        self.next = (now + period).min(self.start + self.duration);
        Some(self.next)
    }
}

#[derive(Default)]
pub struct Frost {
    // Some Windows 10 builds blur a window's entire bounding rectangle
    // even with a non-rectangular region. Never bridge two islands with a window.
    windows: Vec<Window>,
    boxes: Vec<Region>,
    alpha: Vec<u8>,
    pending: Option<Reveal>,
    unavailable: bool,
}

impl Frost {
    // Start with the panel, not after its entire popover spring. Stable
    // siblings keep their opacity when opening or dismissing a submenu.
    pub fn update(&mut self, above: isize, origin: (i32, i32), boxes: &[Region], alpha: &[u8], motion: Duration) {
        debug_assert_eq!(boxes.len(), alpha.len());
        if self.unavailable || !motion.is_zero() && self.pending.as_ref().is_some_and(|p| p.boxes == boxes && p.target == alpha) {
            return;
        }
        let duration = motion.min(Duration::from_millis(96));
        if duration.is_zero() || boxes.is_empty() || boxes == self.boxes {
            self.frame(above, origin, boxes, alpha);
            return;
        }
        let mut fade = false;
        let from: Vec<_> = boxes
            .iter()
            .zip(alpha)
            .map(|(b, &level)| {
                if let Some(i) = self.boxes.iter().position(|old| old == b) {
                    let current = self.alpha[i];
                    fade |= current != level;
                    current
                } else {
                    fade = true;
                    level.div_ceil(8)
                }
            })
            .collect();
        if !fade {
            self.frame(above, origin, boxes, alpha);
            return;
        }
        let start = Instant::now();
        self.frame(above, origin, boxes, &from);
        if !self.unavailable {
            self.pending = Some(Reveal { start, duration, boxes: boxes.to_vec(), from, target: alpha.to_vec(), levels: vec![0; alpha.len()], next: start });
        }
    }

    pub fn tick(&mut self, above: isize, origin: (i32, i32), now: Instant, period: Duration) -> Option<Instant> {
        let due = self.pending.as_ref()?.next;
        if now < due {
            return Some(due);
        }
        let mut reveal = self.pending.take()?;
        let next = reveal.sample(now, period);
        self.frame(above, origin, &reveal.boxes, &reveal.levels);
        if self.unavailable {
            return None;
        }
        if next.is_some() {
            self.pending = Some(reveal);
        }
        next
    }

    pub fn disable(&mut self) {
        self.pending = None;
        self.boxes.clear();
        self.alpha.clear();
        self.windows.clear();
    }

    fn previous(&self, i: usize) -> Option<Region> {
        self.boxes.get(i).copied().filter(|_| self.alpha[i] != 0)
    }

    /// One passive, clipped window per module. Geometry and strength come
    /// from the same clock as its compositor visual. No desktop readback.
    pub fn frame(&mut self, above: isize, origin: (i32, i32), boxes: &[Region], alpha: &[u8]) {
        self.pending = None;
        if self.unavailable || boxes == self.boxes && (alpha == self.alpha || alpha.is_empty() && self.alpha.iter().all(|&a| a == STRENGTH)) {
            return;
        }
        // In layout tests retain geometry without creating native blur windows.
        if (cfg!(test) && above == 0) || crate::win10::checking() {
            self.boxes.clear();
            self.boxes.extend_from_slice(boxes);
            self.alpha.clear();
            self.alpha.extend_from_slice(alpha);
            self.alpha.resize(boxes.len(), STRENGTH);
            return;
        }
        while self.windows.len() < boxes.len() {
            let Some(window) = Window::new() else {
                self.windows.clear();
                self.boxes.clear();
                self.unavailable = true;
                return;
            };
            self.windows.push(window);
        }
        for window in self.windows.iter().take(self.boxes.len()).skip(boxes.len()) {
            win::visible(window.0, false);
        }
        let ok = self.windows.iter().zip(boxes).enumerate().all(|(i, (w, shape))| {
            let a = alpha.get(i).copied().unwrap_or(STRENGTH);
            let previous = self.previous(i);
            if a == 0 {
                if previous.is_some() {
                    win::visible(w.0, false);
                }
                return true;
            }
            if self.alpha.get(i) != Some(&a) && unsafe { SetLayeredWindowAttributes(hwnd(w.0), COLORREF(0), a, LWA_ALPHA) }.is_err() {
                return false;
            }
            previous == Some(*shape) || w.place(above, origin, *shape, previous, !crate::win10::checking())
        });
        if ok {
            self.alpha.clear();
            self.alpha.extend_from_slice(alpha);
            self.alpha.resize(boxes.len(), STRENGTH);
            self.boxes.clear();
            self.boxes.extend_from_slice(boxes);
        } else {
            self.windows.clear();
            self.boxes.clear();
            self.unavailable = true;
        }
    }

    pub fn raise(&self, above: isize) {
        for w in self.windows.iter().take(self.boxes.len()) {
            unsafe {
                let _ = SetWindowPos(hwnd(w.0), Some(hwnd(above)), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER | SWP_NOACTIVATE);
            }
        }
    }
    #[cfg(test)]
    pub fn shapes(&self) -> &[Region] {
        &self.boxes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blur_percent_preserves_the_default_and_allows_clear_modules() {
        assert_eq!(strength(57), STRENGTH);
        assert_eq!(strength(0), 0);
        assert_eq!(strength(100), 255);
        assert!(strength(90) >= 245);
        assert_eq!(strength(255), 255);
        for p in 1..=100 {
            assert!(strength(p) > strength(p - 1));
        }
    }

    #[test]
    fn closing_a_menu_cancels_its_pending_blur_without_affecting_the_bar() {
        let mut bar = Frost::default();
        let mut menu = Frost::default();
        let bottom = (40, 1000, 340, 1070, 10);
        let popup = (40, 440, 380, 980, 16);
        let nested = (390, 600, 580, 820, 12);
        let later = Duration::from_secs(5);
        bar.update(0, (0, 0), &[bottom], &[strength(91)], later);
        menu.update(0, (0, 0), &[popup, nested], &[100, 100], later);
        assert_eq!(menu.boxes, [popup, nested]);
        assert_eq!(menu.alpha, [13, 13]);
        menu.update(0, (0, 0), &[popup], &[148], later);
        assert_eq!(menu.pending.as_ref().unwrap().boxes, [popup]);
        assert_eq!(menu.pending.as_ref().unwrap().target, [148]);
        menu.update(0, (0, 0), &[], &[], Duration::ZERO);
        assert!(menu.pending.is_none());
        assert_eq!(bar.pending.as_ref().unwrap().boxes, [bottom]);
        assert!(menu.windows.is_empty() && bar.windows.is_empty());
        bar.disable();
        assert!(bar.pending.is_none());
    }

    #[test]
    fn glass_starts_on_first_frame_and_reaches_full_strength_without_idle_ticks() {
        let mut fx = Frost::default();
        let period = Duration::from_millis(16);
        let popup = (40, 440, 380, 980, 16);
        let nested = (390, 600, 580, 820, 12);
        fx.update(0, (0, 0), &[popup], &[151], Duration::ZERO);
        fx.update(0, (0, 0), &[popup, nested], &[151, 248], Duration::from_millis(240));
        let start = fx.pending.as_ref().unwrap().start;
        let mut last = fx.alpha[1];
        assert!((1..80).contains(&last));
        for n in 1..=6 {
            let at = start + n * period;
            fx.update(0, (0, 0), &[popup, nested], &[151, 248], Duration::from_millis(240));
            let next = fx.tick(0, (0, 0), at, period);
            assert_eq!(next.is_some(), n < 6);
            assert_eq!(fx.alpha[0], 151);
            assert!(last < fx.alpha[1]);
            last = fx.alpha[1];
        }
        assert_eq!(last, 248);
        assert!(fx.tick(0, (0, 0), start + period * 10, period).is_none());
        assert!(fx.windows.is_empty());
    }

    #[test]
    fn keep_the_centre_slot_when_side_windows_are_delayed() {
        let mut f = Frost::default();
        let hidden = (0, 0, 0, 0, 0);
        let centre = (1020, 1530, 1540, 1590, 15);
        f.boxes.extend_from_slice(&[hidden, centre, hidden]);
        f.alpha.extend_from_slice(&[0, 98, 0]);
        assert_eq!(f.previous(0), None);
        assert_eq!(f.previous(1), Some(centre));
        assert_eq!(f.previous(2), None);
        assert_eq!(f.previous(3), None);
    }

    /// A separate test process shows just its own 160x72 test swatch briefly.
    /// No screen image is captured, persisted or transmitted.
    #[test]
    #[ignore = "opt-in visual verification on an interactive Windows 10 desktop"]
    fn native_stripes() {
        use windows::Win32::Foundation::RECT;
        use windows::Win32::Graphics::Dwm::DwmFlush;
        use windows::Win32::Graphics::Gdi::*;
        use windows::Win32::UI::HiDpi::*;
        let _diagnostic = crate::guard::GraphicsCheck::acquire().expect("another graphics diagnostic is active");
        assert_eq!(std::env::var("SMOOTH_TEST_BLUR").as_deref(), Ok("1"));
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            win::register().unwrap();
            let tile =
                CreateWindowExW(WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, win::CLASS, w!(""), WS_POPUP, 24, 60, 160, 72, None, None, Some(GetModuleHandleW(None).unwrap().into()), None)
                    .unwrap();
            let _tile = Window(id(tile));
            let (show, input) = win::pair(24, 60, 160, 72).unwrap();
            let (_show, _input) = (Window(show), Window(input));
            let layer = Window::new().expect("Windows declined the blur policy");
            let _ = ShowWindow(tile, SW_SHOWNOACTIVATE);
            let _ = UpdateWindow(tile);
            let dc = GetDC(Some(tile));
            for i in 0..20 {
                let brush = CreateSolidBrush(COLORREF(if i % 2 == 0 { 0 } else { 0xffffff }));
                FillRect(dc, &RECT { left: i * 8, top: 0, right: i * 8 + 8, bottom: 72 }, brush);
                let _ = DeleteObject(brush.into());
            }
            ReleaseDC(Some(tile), dc);
            let dc = GetDC(Some(tile));
            // Only the centre of each sample interval has the test colour.
            let brush = CreateSolidBrush(COLORREF(0x332e2e));
            for x in [26, 53, 80, 107, 134] {
                FillRect(dc, &RECT { left: x - 2, top: 62, right: x + 3, bottom: 72 }, brush);
            }
            let _ = DeleteObject(brush.into());
            ReleaseDC(Some(tile), dc);
            let _ = ShowWindow(hwnd(show), SW_SHOWNOACTIVATE);
            win::raise(show);
            let test = |x: i32| {
                let _ = DwmFlush();
                std::thread::sleep(std::time::Duration::from_millis(100));
                let dc = GetDC(None);
                let sample = |offset| (GetPixel(dc, 24 + x + offset, 60 + 36).0 & 255) as i32;
                let diff = (sample(4) - sample(12)).abs();
                ReleaseDC(None, dc);
                diff
            };
            let baseline = test(64);
            assert!(baseline > 200, "test swatch is not visible");
            let edge = crate::adaptive::Target { window: id(tile), input, left: 24, width: 160, edge: 132 };
            assert!(edge.adjacent());
            let mut timings = Vec::new();
            assert_eq!(crate::adaptive::read_edge(edge, || false), None);
            for _ in 0..7 {
                let start = Instant::now();
                let colour = crate::adaptive::read_edge(edge, || true);
                timings.push(start.elapsed());
                assert_eq!(colour, Some(0x2e2e33));
            }
            timings.sort();
            eprintln!("Five points on the test swatch: median {:?}, range {:?} to {:?}", timings[3], timings[0], timings[6]);
            let other = Window::new().unwrap();
            assert!(layer.place(show, (24, 60), (4, 12, 60, 60, 24), None, true));
            assert!(other.place(show, (24, 60), (100, 12, 156, 60, 24), None, true));
            let left = test(16);
            let right = test(112);
            let gap = test(64);
            eprintln!("Contrast: baseline={baseline}, left={left}, right={right}, gap={gap}");
            assert!((40..210).contains(&left) && (40..210).contains(&right) && gap > 230, "Expected two translucent groups and a sharp gap");
        }
    }
}
