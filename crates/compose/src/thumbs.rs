//! Live window previews using public DWM APIs only. The rounded card is
//! painted by the shell. Its inset picture keeps the source aspect ratio.
use smooth_shapes::{rect, Rect};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::*;

pub struct Thumbs {
    win: HWND,
    shown: Vec<Pic<Registration>>,
}

impl Thumbs {
    pub fn new(win: isize) -> Thumbs {
        Thumbs { win: HWND(win as _), shown: vec![] }
    }
    /// Receive physical pixels. Moving the card does not reopen a source.
    pub fn frame(&mut self, list: &[(isize, Rect, u8)]) {
        let win = self.win;
        sync(&mut self.shown, list, |src| {
            let id = unsafe { DwmRegisterThumbnail(win, HWND(src as _)) }.ok()?;
            (id != 0).then(|| Registration(id))
        });
    }
    /// Refit after a coalesced window change, never on an animation timer.
    pub fn refit(&mut self) {
        self.shown.retain_mut(Pic::refit);
    }
    pub fn clear(&mut self) {
        self.shown.clear();
    }
    pub fn trim(&mut self) {
        if self.shown.is_empty() {
            self.shown.shrink_to_fit();
        }
    }
    pub fn count(&self) -> usize {
        self.shown.len()
    }
}

type Size = (i32, i32);

/// The test backend tracks lifetimes without creating a real window or
/// touching the desktop compositor.
trait Thumbnail {
    fn size(&self) -> Option<Size>;
    fn display(&self, destination: Rect, opacity: u8) -> bool;
}

struct Registration(isize);
impl Drop for Registration {
    fn drop(&mut self) {
        unsafe {
            let _ = DwmUnregisterThumbnail(self.0);
        }
    }
}

impl Thumbnail for Registration {
    fn size(&self) -> Option<Size> {
        let s = unsafe { DwmQueryThumbnailSourceSize(self.0) }.ok()?;
        Some((s.cx, s.cy))
    }
    fn display(&self, r: Rect, opacity: u8) -> bool {
        let p = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_VISIBLE | DWM_TNP_RECTDESTINATION | DWM_TNP_OPACITY,
            rcDestination: RECT { left: r.x as i32, top: r.y as i32, right: r.right() as i32, bottom: r.bottom() as i32 },
            opacity,
            fVisible: true.into(),
            ..Default::default()
        };
        unsafe { DwmUpdateThumbnailProperties(self.0, &p).is_ok() }
    }
}

fn fit(at: Rect, (w, h): Size) -> Option<Rect> {
    if w <= 0 || h <= 0 || at.w < 1. || at.h < 1. || !at.x.is_finite() || !at.y.is_finite() || !at.w.is_finite() || !at.h.is_finite() {
        return None;
    }
    let k = (at.w / w as f32).min(at.h / h as f32).min(1.0);
    let r = at.center((w as f32 * k).round().max(1.), (h as f32 * k).round().max(1.));
    Some(rect(r.x.round(), r.y.round(), r.w, r.h))
}

struct Pic<R> {
    source: isize,
    at: Rect,
    size: Size,
    opacity: u8,
    id: R,
}

impl<R: Thumbnail> Pic<R> {
    fn display(&self) -> bool {
        fit(self.at, self.size).is_some_and(|r| self.id.display(r, self.opacity))
    }
    fn update(&mut self, at: Rect, opacity: u8) -> bool {
        if self.at == at && self.opacity == opacity {
            return true;
        }
        self.at = at;
        self.opacity = opacity;
        self.display()
    }
    fn refit(&mut self) -> bool {
        let Some(size) = self.id.size() else { return false };
        if size == self.size {
            return true;
        }
        self.size = size;
        self.display()
    }
}

/// Keep the overlap of two frames in place. Drop disappeared windows before
/// registering the next page, including a failed size probe or update.
fn sync<R: Thumbnail>(shown: &mut Vec<Pic<R>>, list: &[(isize, Rect, u8)], mut register: impl FnMut(isize) -> Option<R>) {
    if shown.len() == list.len() && shown.iter().zip(list).all(|(p, &(src, r, a))| p.source == src && p.at == r && p.opacity == a) {
        return;
    }
    shown.retain(|p| list.iter().any(|&(src, _, alpha)| src == p.source && alpha != 0));
    let mut keep = 0;
    for &(source, at, opacity) in list {
        if source == 0 || opacity == 0 || at.w < 1. || at.h < 1. {
            continue;
        }
        if let Some(i) = shown[keep..].iter().position(|p| p.source == source) {
            shown.swap(keep, i + keep);
            if shown[keep].update(at, opacity) {
                keep += 1;
                continue;
            }
            shown.swap_remove(keep);
        }
        let Some(id) = register(source) else { continue };
        let Some(size) = id.size() else { continue };
        let p = Pic { source, at, size, opacity, id };
        if p.display() {
            let last = shown.len();
            shown.push(p);
            shown.swap(keep, last);
            keep += 1;
        }
    }
    shown.truncate(keep);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn fit_preserves_aspect_even_across_fractional_scales() {
        for size in [(2560, 1600), (600, 900), (800, 800), (1, 20000), (1, 1)] {
            for k in [1.0_f32, 1.25, 1.5, 1.75, 2.] {
                let at = rect(-31., 12., (225. * k).round(), (131. * k).round());
                let r = fit(at, size).unwrap();
                assert!(r.x >= at.x && r.right() <= at.right() && r.y >= at.y && r.bottom() <= at.bottom());
                assert!(r.w >= 1. && r.h >= 1. && r.w <= size.0 as f32 && r.h <= size.1 as f32);
                assert!((r.cx() - at.cx()).abs() <= 0.5 && (r.cy() - at.cy()).abs() <= 0.5);
            }
        }
        assert!(fit(Rect::default(), (1, 1)).is_none());
        assert!(fit(rect(1., 2., 4., 5.), (12, 0)).is_none());
        assert!(fit(rect(f32::NAN, 1., 2., 3.), (3, 5)).is_none());
    }

    #[derive(Default)]
    struct Probe {
        size: Cell<Option<Size>>,
        fail: Cell<bool>,
        reads: Cell<usize>,
        drawn: Cell<usize>,
        opens: Cell<usize>,
        alive: Cell<usize>,
        peak: Cell<usize>,
        last: Cell<Rect>,
    }
    impl Probe {
        fn open(&self, _source: isize) -> Fake<'_> {
            self.opens.set(self.opens.get() + 1);
            self.alive.set(self.alive.get() + 1);
            self.peak.set(self.peak.get().max(self.alive.get()));
            Fake(self)
        }
    }
    struct Fake<'a>(&'a Probe);
    impl Drop for Fake<'_> {
        fn drop(&mut self) {
            self.0.alive.set(self.0.alive.get() - 1);
        }
    }
    impl Thumbnail for Fake<'_> {
        fn size(&self) -> Option<Size> {
            self.0.reads.set(self.0.reads.get() + 1);
            self.0.size.get()
        }
        fn display(&self, r: Rect, _: u8) -> bool {
            self.0.drawn.set(self.0.drawn.get() + 1);
            self.0.last.set(r);
            !self.0.fail.get()
        }
    }

    #[test]
    fn animated_frames_reuse_handles_and_close_every_registration() {
        let probe = Probe::default();
        probe.size.set(Some((1600, 900)));
        let mut shown = vec![];
        let r = rect(40., 16., 256., 111.);
        let open = |src| Some(probe.open(src));
        for n in 0..6000 {
            let left = r.offset((n % 51) as f32, 0.);
            let mut list = [(1, left, (1 + n % 254) as u8), (2, r, 255)];
            if n % 2 == 0 {
                list.reverse();
            }
            sync(&mut shown, &list, open);
            sync(&mut shown, &list, open);
        }
        assert_eq!((probe.opens.get(), probe.reads.get(), probe.drawn.get()), (2, 2, 6001));
        for n in 0..200 {
            let list: Vec<_> = (0..12).map(|i| (100 + 12 * n + i, r, 255)).collect();
            sync(&mut shown, &list, open);
            assert_eq!(probe.alive.get(), 12);
        }
        assert_eq!(probe.peak.get(), 12);
        sync(&mut shown, &[], open);
        assert_eq!(probe.alive.get(), 0);
    }

    #[test]
    fn failed_sources_and_resizes_do_not_leave_old_pictures() {
        let probe = Probe::default();
        let mut shown = vec![];
        let r = rect(0., 0., 200., 100.);
        let open = |src| Some(probe.open(src));
        sync(&mut shown, &[(1, r, 255)], open);
        assert_eq!(probe.alive.get(), 0);
        probe.size.set(Some((800, 400)));
        sync(&mut shown, &[(1, r, 255), (2, r, 0)], open);
        assert_eq!(probe.last.get(), r);
        assert_eq!(probe.alive.get(), 1);
        probe.size.set(Some((400, 800)));
        shown.retain_mut(Pic::refit);
        assert_eq!(probe.last.get(), rect(75., 0., 50., 100.));
        probe.fail.set(true);
        sync(&mut shown, &[(1, r, 123)], open);
        assert_eq!(probe.alive.get(), 0);
        probe.fail.set(false);
        sync(&mut shown, &[(1, r, 255)], open);
        probe.size.set(None);
        shown.retain_mut(Pic::refit);
        assert_eq!(probe.alive.get(), 0);
    }
}
