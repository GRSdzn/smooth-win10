//! The glass belongs to Windows Composition, but DWM thumbnails live in
//! another target. Sample both from one clock only while the card is moving.
use super::{px, ContainerVisual, Duration, Instant, Motion, Overlay, Pose, Rect, Surface, What};
use windows_numerics::Vector3;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct FramePose {
    dx: f32,
    dy: f32,
    opacity: f32,
}

impl FramePose {
    const STILL: Self = Self { dx: 0.0, dy: 0.0, opacity: 1.0 };
    // Quantize once in screen pixels. DWM, the visual, the click region and
    // accessibility all need the same position, including at fractional DPI.
    fn physical(self, scale: f32) -> Pose {
        Pose { x: (self.dx * scale).round(), y: (self.dy * scale).round(), opacity: self.opacity, ..Pose::REST }
    }
    fn apply(self, surface: &Surface, scale: f32) {
        let v = &surface.glass.root;
        let p = self.physical(scale);
        let _ = v.SetOffset(Vector3 { X: p.x, Y: p.y, Z: 0.0 });
        let _ = v.SetOpacity(self.opacity);
    }
}

#[derive(Clone, Copy)]
struct Flight {
    start: Instant,
    length: Duration,
    from: FramePose,
    to: FramePose,
}
impl Flight {
    fn sample(self, now: Instant) -> FramePose {
        if self.done(now) {
            return self.to;
        }
        let t = now.saturating_duration_since(self.start).as_secs_f32() / self.length.as_secs_f32();
        let k = 1.0 - (1.0 - t).powi(3);
        let mix = |a: f32, b: f32| a + (b - a) * k;
        FramePose { dx: mix(self.from.dx, self.to.dx), dy: mix(self.from.dy, self.to.dy), opacity: mix(self.from.opacity, self.to.opacity).clamp(0.0, 1.0) }
    }
    fn done(self, now: Instant) -> bool {
        now.saturating_duration_since(self.start) >= self.length
    }
}

#[derive(Default)]
pub(super) struct Previews {
    entering: Option<Flight>,
    // Never re-sample the clock for a pointer message between two frames.
    displayed: Option<FramePose>,
    due: Option<Instant>,
    // At most one outgoing surface even when scrubbing through many icons.
    old: Option<(Surface, Flight)>,
    frames: Vec<(isize, Rect, u8)>,
}

fn append(frames: &mut Vec<(isize, Rect, u8)>, s: &Surface, pose: FramePose, scale: f32) {
    let a = (pose.opacity * 255.0).round() as u8;
    let p = pose.physical(scale);
    frames.extend(s.page.out.thumbs.iter().map(|(h, r)| (*h, px(r.offset(s.rect.x, s.rect.y), scale).offset(p.x, p.y), a)));
}

impl Previews {
    fn forget_old(&mut self, panels: &ContainerVisual) {
        if let Some((s, _)) = self.old.take() {
            let _ = panels.Children().and_then(|c| c.Remove(&s.glass.root));
        }
    }

    pub(super) fn input_pose(&self, scale: f32) -> Pose {
        self.displayed.map_or(Pose::REST, |p| p.physical(scale))
    }
    pub(super) fn hit_offset(&self, scale: f32) -> Option<(f32, f32)> {
        let p = self.input_pose(scale);
        p.accepts_input().then_some((p.x, p.y))
    }
    fn stop_entry(&mut self) -> FramePose {
        self.entering = None;
        self.displayed.take().unwrap_or(FramePose::STILL)
    }
    pub(super) fn deadline(&self) -> Option<Instant> {
        self.due
    }
    pub(super) fn moving(&self) -> bool {
        self.entering.is_some() || self.old.is_some()
    }
    pub(super) fn depart(&mut self, panels: &ContainerVisual, slot: &mut Option<Surface>, target: Option<&What>, motion: Motion, bottom: bool, interrupt: bool) {
        let incoming = matches!(target, Some(What::Windows(_)));
        let outgoing = slot.as_ref().is_some_and(|s| matches!(s.what, What::Windows(_)));
        let instant = motion.reduced || interrupt || (target.is_some() && !incoming);
        if instant {
            self.due = None;
            self.forget_old(panels);
            if let Some(s) = slot.as_ref().filter(|_| outgoing && self.entering.is_some()) {
                FramePose::STILL.apply(s, 1.0);
            }
            self.stop_entry();
        }
        if !outgoing && !incoming || slot.as_ref().map(|s| &s.what) == target {
            return;
        }
        self.due = None;
        let Some(s) = slot.take() else { return };
        self.forget_old(panels);
        let now = Instant::now();
        let from = self.stop_entry();
        if !outgoing || instant || from.opacity <= 0.0 {
            let _ = panels.Children().and_then(|c| c.Remove(&s.glass.root));
            return;
        }
        let dy = if incoming {
            from.dy
        } else if bottom {
            4.0
        } else {
            -4.0
        };
        let to = FramePose { dx: from.dx, dy, opacity: 0.0 };
        self.old = Some((s, Flight { start: now, length: motion.content_out(), from, to }));
    }

    pub(super) fn arrive(&mut self, s: &Surface, motion: Motion, bottom: bool, scale: f32) {
        self.due = None;
        if motion.reduced {
            return;
        }
        let (dx, dy) = match &self.old {
            Some((other, _)) => ((other.rect.cx() - s.rect.cx()).clamp(-18.0, 18.0), 0.0),
            None => (0.0, if bottom { 5.0 } else { -5.0 }),
        };
        let from = FramePose { dx, dy, opacity: 0.0 };
        from.apply(s, scale);
        self.displayed = Some(from);
        self.entering = Some(Flight { start: Instant::now(), length: motion.content_in(), from, to: FramePose::STILL });
    }
}

impl Overlay {
    pub(super) fn preview_frame(&mut self, now: Instant) -> Option<Instant> {
        let p = &mut self.previews;
        // Mouse movement can be much faster than the monitor. Do not send
        // repeated native thumbnail updates between two presentation slots.
        if p.moving() && p.due.is_some_and(|t| t > now) {
            return p.due;
        }
        let k = self.scale;
        p.frames.clear();
        p.displayed = None;
        // Keep the new window first so a quick A → B → A reuses A's live registration.
        if let Some(s) = self.pop.as_ref().filter(|s| matches!(s.what, What::Windows(_))) {
            let mut pose = FramePose::STILL;
            if let Some(f) = p.entering {
                pose = f.sample(now);
                pose.apply(s, k);
                if f.done(now) {
                    p.entering = None;
                } else {
                    p.displayed = Some(pose);
                }
            }
            append(&mut p.frames, s, pose, k);
        } else {
            p.entering = None;
        }
        if let Some((s, f)) = &p.old {
            if f.done(now) {
                p.forget_old(&self.panels);
            } else {
                let pose = f.sample(now);
                pose.apply(s, k);
                append(&mut p.frames, s, pose, k);
            }
        }
        self.thumbs.frame(&p.frames);
        let endpoint = p.entering.into_iter().chain(p.old.as_ref().map(|(_, f)| *f)).map(|f| f.start + f.length).min();
        p.due = endpoint.map(|end| end.min(super::air::next_sample(p.due, now, self.period)));
        p.due
    }

    #[cfg(test)]
    pub(crate) fn preview_load(&self) -> (bool, bool, usize) {
        (self.previews.entering.is_some(), self.previews.old.is_some(), self.thumbs.count())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn click_region_follows_the_presented_frame_in_both_directions() {
        let start = Instant::now();
        let length = Duration::from_millis(130);
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
            for (dx, dy) in [(-18., 0.), (18., 0.), (0., -5.), (0., 5.)] {
                let from = FramePose { dx, dy, opacity: 0.0 };
                let f = Flight { start, length, from, to: FramePose::STILL };
                let mut p = Previews { entering: Some(f), displayed: Some(from), ..Default::default() };
                assert_eq!(p.hit_offset(scale), None);
                let drawn = f.sample(start + length / 4);
                p.displayed = Some(drawn);
                let offset = p.hit_offset(scale).unwrap();
                assert_eq!(offset, ((drawn.dx * scale).round(), (drawn.dy * scale).round()));
                let r = smooth_core::rect(110., 300., 200., 140.);
                let pose = p.input_pose(scale);
                assert_eq!(pose.bounds(r, (0.5, 1.)), r.offset(offset.0, offset.1));
                assert_eq!(pose.local(r, (0.5, 1.), (r.x + 185. + offset.0, r.y + 9. + offset.1), (200., 140.)), Some((185., 9.)));
                assert_ne!(drawn, f.sample(start + length / 3));
                assert_eq!(p.stop_entry(), drawn);
                assert_eq!(p.hit_offset(scale), Some((0., 0.)));
                assert!(!p.moving());
            }
        }
    }

    #[test]
    fn reverse_from_the_rendered_position_and_finish_once() {
        let start = Instant::now();
        let length = Duration::from_millis(130);
        let from = FramePose { dx: -18.0, dy: 0.0, opacity: 0.0 };
        let f = Flight { start, length, from, to: FramePose::STILL };
        let t = start + length / 3;
        let pose = f.sample(t);
        assert!(pose.dx > -18.0 && pose.dx < 0.0 && (0.0..1.0).contains(&pose.opacity));
        let out = Flight { start: t, length, from: pose, to: FramePose::default() };
        assert_eq!(out.sample(t), pose);
        assert_eq!(out.sample(t + length), FramePose::default());
        assert_eq!(Flight { length: Duration::ZERO, ..f }.sample(start), FramePose::STILL);
    }
}
