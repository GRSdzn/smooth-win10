//! An opt-in flat continuation of a window into the space reserved by Explorer.
//! Only a handful of colours ever leave GDI. No bitmap or per-window history.
use smooth_platform::{util::hwnd, wins};
use std::sync::Weak;
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::{GetAncestor, GetWindowDisplayAffinity, WindowFromPoint, GA_ROOT};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    pub window: isize,
    pub input: isize,
    pub left: i32,
    pub width: i32,
    pub edge: i32,
}

impl Target {
    fn meets(self, r: RECT) -> bool {
        // Ignore small DWM borders. Never extend a snapped half or a floating
        // dialog over the rest of the display.
        r.left <= self.left + 3 && r.right >= self.left + self.width - 3 && r.top < self.edge - 12 && (r.bottom - self.edge).abs() <= 3
    }

    pub fn adjacent(self) -> bool {
        let mut r = RECT::default();
        unsafe { DwmGetWindowAttribute(hwnd(self.window), DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32) }.is_ok() && self.meets(r)
    }

    fn foreground(self) -> bool {
        let h = wins::foreground();
        h == self.window || h == self.input
    }
}

// One text glyph or a scrollbar should not dictate the colour of the whole
// strip. Use the most representative observed pixel of a consistent majority.
fn dominant(values: [u32; 5]) -> Option<u32> {
    let mut best = None;
    let mut score = (2, 0);
    for a in values.into_iter().filter(|v| *v <= 0xffffff) {
        let mut n = 0;
        let mut error = 0;
        for b in values.into_iter().filter(|v| *v <= 0xffffff) {
            let d = [0, 8, 16].map(|s| ((a >> s) & 255u32).abs_diff((b >> s) & 255u32));
            if d.iter().all(|v| *v <= 12) {
                n += 1;
                error += d.iter().sum::<u32>();
            }
        }
        if n > score.0 || (n == score.0 && error < score.1) {
            score = (n, error);
            best = Some(a.swap_bytes() >> 8); // COLORREF (BGR) to RGB.
        }
    }
    best
}

/// Called on a picture worker. A dropped or replaced request is cancelled.
pub fn sample(request: &Weak<Target>) -> Option<u32> {
    let target = *request.upgrade()?;
    let window = hwnd(target.window);
    if !target.foreground() || !target.adjacent() || wins::pid(window) == std::process::id() {
        return None;
    }
    let mut affinity = 0;
    if unsafe { GetWindowDisplayAffinity(window, &mut affinity) }.is_ok() && affinity != 0 {
        return None;
    }
    let tone = read_edge(target, || request.strong_count() > 0 && target.foreground());
    tone.filter(|_| target.foreground() && target.adjacent())
}

/// Read one 1-pixel-high span directly into a 5x1 bitmap. A separate
/// GetPixel on the screen for every point can wait for five display frames.
/// The five subsequent reads are from memory. Nothing is retained.
pub(crate) fn read_edge(target: Target, current: impl Fn() -> bool) -> Option<u32> {
    let step = (target.width / 6) | 1;
    let x = target.left + (target.width - step * 5) / 2;
    let y = target.edge - 7;
    let visible = || {
        current()
            && (0..5).all(|i| {
                let p = POINT { x: x + step * i + step / 2, y };
                unsafe { GetAncestor(WindowFromPoint(p), GA_ROOT) == hwnd(target.window) }
            })
    };
    if !visible() {
        return None;
    }
    let mut pixels = [u32::MAX; 5];
    unsafe {
        let dc = GetDC(None);
        if dc.is_invalid() {
            return None;
        }
        let memory = CreateCompatibleDC(Some(dc));
        if !memory.is_invalid() {
            let bitmap = CreateCompatibleBitmap(dc, 5, 1);
            if !bitmap.is_invalid() {
                let old = SelectObject(memory, bitmap.into());
                if !old.is_invalid() {
                    if SetStretchBltMode(memory, COLORONCOLOR) != 0 && StretchBlt(memory, 0, 0, 5, 1, Some(dc), x, y, step * 5, 1, SRCCOPY).as_bool() {
                        pixels = std::array::from_fn(|i| GetPixel(memory, i as i32, 0).0);
                    }
                    SelectObject(memory, old);
                }
                let _ = DeleteObject(bitmap.into());
            }
            let _ = DeleteDC(memory);
        }
        ReleaseDC(None, dc);
    }
    dominant(pixels).filter(|_| visible())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ignores_icons_and_text_and_converts_bgr() {
        let grey = 0x332e2e;
        assert_eq!(dominant([grey, 0xffffff, grey, 0, grey + 1]), Some(0x2e2e33));
        assert_eq!(dominant([0x123456; 5]), Some(0x563412));
        assert_eq!(dominant([0; 5]), Some(0));
    }
    #[test]
    fn missing_or_inconsistent_colours_leave_gaps_clear() {
        assert_eq!(dominant([u32::MAX; 5]), None);
        assert_eq!(dominant([0, 0, 0xff, 0xff, u32::MAX]), None);
        assert_eq!(dominant([0, 0x990000, 0x9900, 0x99, 0xffffff]), None);
    }
    #[test]
    fn only_a_full_width_window_at_the_actual_work_edge_qualifies() {
        let target = Target { window: 12, input: 24, left: -1920, width: 1920, edge: 1040 };
        let r = RECT { top: 0, bottom: 1040, left: -1920, right: 0 };
        assert!(target.meets(r));
        assert!(!target.meets(RECT { right: -960, ..r }));
        assert!(!target.meets(RECT { bottom: 1080, ..r }));
        assert!(!target.meets(RECT { bottom: 970, ..r }));
        let cancelled = std::sync::Arc::downgrade(&std::sync::Arc::new(target));
        assert_eq!(sample(&cancelled), None);
    }
}
