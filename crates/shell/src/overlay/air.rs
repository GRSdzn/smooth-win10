//! Independent, monotonic transition clock for one bar module. The same
//! Bézier curve runs on the compositor and in our hit/blur calculations.
use smooth_core::config::{Edge, Entrance, MotionCurve, Transition};
use smooth_motion::Motion;
use std::time::{Duration, Instant};
use windows::core::{h, Result};
use windows::UI::Composition::{AnimationDelayBehavior, ContainerVisual};
use windows_numerics::Vector3;

/// Pick a whole number of refreshes so a faster monitor does not cause
/// alternating short/long steps. Unknown and virtual display modes use 60 Hz.
pub(super) fn frame_period(hz: u32, high_refresh: bool) -> Duration {
    let hz = if (24..=1000).contains(&hz) { hz } else { 60 };
    let cap = if high_refresh { 120 } else { 60 };
    Duration::from_secs_f64(f64::from(hz.div_ceil(cap)) / f64::from(hz))
}

// Preserve cadence through ordinary scheduler jitter. Drop a late frame
// instead of spinning to catch up with the missed ones.
pub(super) fn next_sample(due: Option<Instant>, now: Instant, period: Duration) -> Instant {
    due.filter(|d| *d <= now && now.duration_since(*d) < period / 3).unwrap_or(now) + period
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Phase {
    Visible,
    Hiding,
    Hidden,
    Showing,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Pose {
    pub x: f32,
    pub y: f32,
    pub sx: f32,
    pub sy: f32,
    pub opacity: f32,
}

impl Pose {
    pub const REST: Self = Self { x: 0.0, y: 0.0, sx: 1.0, sy: 1.0, opacity: 1.0 };
    pub const HIDDEN: Self = Self { opacity: 0.0, ..Self::REST };

    pub fn hidden(effect: Entrance, x: f32, y: f32) -> Self {
        match effect {
            Entrance::AirFocus => Self { y, sy: 0.64, ..Self::HIDDEN },
            Entrance::Glide => Self { y, ..Self::HIDDEN },
            Entrance::Glass | Entrance::Off => Self::HIDDEN,
            Entrance::Wave => Self { y: y * 0.56, sx: 0.94, sy: 0.94, ..Self::HIDDEN },
            Entrance::Dock => Self { x, y: y * 0.31, sx: 0.92, sy: 0.92, ..Self::HIDDEN },
        }
    }

    pub fn bounds(self, r: smooth_core::Rect, anchor: (f32, f32)) -> smooth_core::Rect {
        let w = r.w * self.sx;
        let h = r.h * self.sy;
        smooth_core::rect(r.x + self.x + (r.w - w) * anchor.0, r.y + self.y + (r.h - h) * anchor.1, w, h)
    }

    // Do not install an interactive region during the transparent part of
    // a stagger. The hit test and HWND region always use the same sample.
    pub fn accepts_input(self) -> bool {
        self.opacity >= 0.06 && self.sx > 0.0 && self.sy > 0.0
    }

    pub fn local(self, physical: smooth_core::Rect, anchor: (f32, f32), point: (f32, f32), logical: (f32, f32)) -> Option<(f32, f32)> {
        let r = self.bounds(physical, anchor);
        if !self.accepts_input() || !r.contains(point.0, point.1) || r.w <= 0.0 || r.h <= 0.0 {
            return None;
        }
        Some(((point.0 - r.x) * logical.0 / r.w, (point.1 - r.y) * logical.1 / r.h))
    }

    /// A growing glass clips a full-size page fixed to its anchor. Mapping
    /// the moving clip as if it stretched the page shifts adjacent buttons.
    pub fn pinned_local(self, current: smooth_core::Rect, target: smooth_core::Rect, anchor: (f32, f32), point: (f32, f32), logical: (f32, f32)) -> Option<(f32, f32)> {
        let clip = self.bounds(current, anchor);
        if !clip.contains(point.0, point.1) {
            return None;
        }
        let page = smooth_core::rect(current.x + (current.w - target.w) * anchor.0, current.y + (current.h - target.h) * anchor.1, target.w, target.h);
        self.local(page, anchor, point, logical)
    }

    fn interpolate(self, to: Self, f: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * f;
        Self { x: mix(self.x, to.x), y: mix(self.y, to.y), sx: mix(self.sx, to.sx), sy: mix(self.sy, to.sy), opacity: mix(self.opacity, to.opacity) }
    }
}

/// The OS clip and the Win10 blur windows follow the compositor. Extra
/// messages (a fast mouse, icon refresh, audio) must not increase their rate.
/// New gestures and the exact endpoints always bypass the frame limit.
#[derive(Default)]
pub(super) struct ClipClock {
    pub due: Option<Instant>,
}
impl ClipClock {
    pub fn invalidate(&mut self) {
        self.due = None;
    }
    pub fn sample(&mut self, now: Instant, next: Option<Instant>, endpoint: bool) -> bool {
        if let (Some(due), Some(target)) = (self.due, next) {
            if !endpoint && now < due {
                self.due = Some(due.min(target));
                return false;
            }
        }
        self.due = next;
        true
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Slide {
    pub phase: Phase,
    pub start: Instant,
    pub time: Duration,
    pub curve: MotionCurve,
    from: Pose,
    pub to: Pose,
}

impl Slide {
    pub fn new(previous: Option<Self>, now: Instant, show: bool, full: Duration, hidden: Pose) -> Self {
        let (initial, to, phase) = if show { (hidden, Pose::REST, Phase::Showing) } else { (Pose::REST, hidden, Phase::Hiding) };
        let from = previous.filter(|s| s.running(now)).map_or(initial, |s| s.sample(now));
        let distance = (to.opacity - from.opacity).abs();
        let time = if distance == 1.0 { full } else { full.mul_f32(distance) };
        let mut slide = Self { phase, start: now, time, curve: MotionCurve::Smooth, from, to };
        if time < Duration::from_millis(1) {
            slide.time = Duration::ZERO;
            slide.advance(now);
        }
        slide
    }

    pub fn running(self, now: Instant) -> bool {
        matches!(self.phase, Phase::Hiding | Phase::Showing) && now < self.start + self.time
    }

    pub fn sample(self, now: Instant) -> Pose {
        if !self.running(now) {
            return self.to;
        }
        let elapsed = now.saturating_duration_since(self.start);
        self.from.interpolate(self.to, self.curve.sample(elapsed.div_duration_f32(self.time)))
    }

    /// Geometry is stationary during a stagger. Wake for its first changing
    /// frame, then track the native clip while the compositor moves it.
    pub fn next_frame(self, now: Instant, frame: Instant) -> Option<Instant> {
        self.running(now).then(|| if now < self.start { self.start } else { frame.min(self.start + self.time) })
    }

    pub fn advance(&mut self, now: Instant) -> Option<Instant> {
        if self.running(now) {
            return Some(self.start + self.time);
        }
        self.phase = match self.phase {
            Phase::Showing => Phase::Visible,
            Phase::Hiding => Phase::Hidden,
            settled => settled,
        };
        None
    }

    pub fn offset(edge: Edge, distance: f32, exposed: f32) -> f32 {
        let direction = if edge == Edge::Bottom { 1.0 } else { -1.0 };
        direction * distance * (1.0 - exposed)
    }

    pub fn set(v: &ContainerVisual, exposed: f32) -> Result<()> {
        v.SetOffset(Vector3::default())?;
        v.SetScale(Vector3 { X: 1.0, Y: 1.0, Z: 1.0 })?;
        v.SetOpacity(exposed)
    }

    pub fn stop(v: &ContainerVisual, exposed: f32) -> Result<()> {
        for name in [h!("Offset.X"), h!("Offset.Y"), h!("Scale.X"), h!("Scale.Y"), h!("Opacity")] {
            v.StopAnimation(name)?;
        }
        Self::set(v, exposed)
    }

    pub fn play(self, v: &ContainerVisual, delay: Duration, interrupt: bool) -> Result<()> {
        if self.time.is_zero() {
            return Self::stop(v, self.to.opacity);
        }
        use smooth_compose::glass::{put, span};
        let c = v.Compositor()?;
        let ease = smooth_compose::glass::motion_ease(&c, self.curve.controls())?;
        let (a, b) = (self.from, self.to);
        for (name, start, end) in [(h!("Offset.X"), a.x, b.x), (h!("Offset.Y"), a.y, b.y), (h!("Scale.X"), a.sx, b.sx), (h!("Scale.Y"), a.sy, b.sy), (h!("Opacity"), a.opacity, b.opacity)] {
            if !interrupt && start == end {
                put(v, name, end)?;
                continue;
            }
            let anim = c.CreateScalarKeyFrameAnimation()?;
            // During a reversal the compositor knows its actual in-flight value
            // even if the UI thread missed a frame.
            if !interrupt {
                anim.InsertKeyFrame(0.0, start)?;
            }
            anim.InsertKeyFrameWithEasingFunction(1.0, end, &ease)?;
            anim.SetDuration(span(self.time))?;
            if !delay.is_zero() {
                anim.SetDelayTime(span(delay))?;
                anim.SetDelayBehavior(AnimationDelayBehavior::SetInitialValueBeforeDelay)?;
            }
            v.StartAnimation(name, &anim)?;
        }
        Ok(())
    }
}

pub(super) fn timing(motion: Motion, t: Transition, rank: usize, interrupt: bool, follow_centre: bool) -> (Duration, Duration) {
    if motion.reduced || t.effect == Entrance::Off {
        return (Duration::ZERO, Duration::ZERO);
    }
    let (begin, end) = t.interval(rank, follow_centre);
    let duration = Duration::from_millis(u64::from(end - begin));
    let delay = if interrupt { Duration::ZERO } else { Duration::from_millis(u64::from(begin)) };
    (duration, delay)
}

#[cfg(test)]
mod tests {
    use super::*;
    const MS: Duration = Duration::from_millis(1);

    fn check_sampling(hz: i32, scale: f32, edge: Edge, t: Transition, show: bool) {
        let start = Instant::now();
        let r = smooth_core::rect(-274.0, 380.0, (213.0 * scale).ceil(), (47.0 * scale).ceil());
        let anchor = (0.5, if edge == Edge::Top { 0.0 } else { 1.0 });
        let offset = Slide::offset(edge, (59.0 * scale).ceil(), 0.0);
        let hidden = Pose::hidden(t.effect, 69.0 * scale, offset);
        let (duration, delay) = timing(Motion::default(), t, 3, false, show);
        let mut slide = Slide::new(None, start, show, duration, hidden);
        slide.curve = t.curve;
        slide.start += delay;
        let deadline = start + delay + duration;
        let mut now = start;
        let frame = Duration::from_secs_f64(1.0 / f64::from(hz));
        let mut previous = slide.sample(now).opacity;
        loop {
            let p = slide.sample(now);
            assert!((0.0..=1.0).contains(&p.opacity));
            assert!(if show { p.opacity >= previous } else { p.opacity <= previous });
            previous = p.opacity;
            let b = p.bounds(r, anchor);
            let point = (b.x + b.w * 0.25, b.y + b.h * 0.75);
            let hit = p.local(r, anchor, point, (213.0, 47.0));
            assert_eq!(hit.is_some(), p.opacity >= 0.06);
            if let Some((x, y)) = hit {
                assert!((x - 53.25).abs() < 0.001 && (y - 35.25).abs() < 0.001);
            }
            assert!(p.local(r, anchor, (b.x - 0.1, point.1), (213.0, 47.0)).is_none());
            if now == deadline {
                break;
            }
            assert_eq!(slide.advance(now), Some(deadline));
            let next = slide.next_frame(now, now + frame).unwrap();
            assert!(next > now && next <= deadline);
            now = (now + frame).min(deadline);
        }
        assert_eq!(slide.advance(deadline), None);
        assert_eq!(slide.phase, if show { Phase::Visible } else { Phase::Hidden });
        assert_eq!(slide.sample(deadline), if show { Pose::REST } else { hidden });
        assert_eq!(slide.next_frame(deadline, deadline + frame), None);
    }

    // Simulate different sampling cadences without a display or the system
    // compositor. Sampling more often must never extend the animation.
    #[test]
    fn refresh_rate_and_scale_do_not_change_endpoints_or_hit_mapping() {
        for hz in [30, 60, 90, 120, 144, 240] {
            for scale in [1.0, 1.25, 1.5, 1.75, 2.0, 2.25] {
                for &edge in Edge::ALL {
                    for &effect in Entrance::ALL {
                        for (duration_ms, delay_ms) in [(80, 0), (320, 70), (650, 500)] {
                            for &curve in MotionCurve::ALL {
                                let t = Transition { effect, curve, duration_ms, delay_ms };
                                check_sampling(hz, scale, edge, t, true);
                                check_sampling(hz, scale, edge, t, false);
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn spring_clips_a_full_width_row_without_stretching_the_click_targets() {
        let current = smooth_core::rect(200., 120., 160., 80.);
        let target = smooth_core::rect(100., 140., 320., 60.);
        for anchor in [(0.5, 0.0), (0.5, 1.0)] {
            for pose in [Pose::REST, Pose { sx: 0.94, sy: 0.77, x: -1., y: 18., opacity: 0.4 }] {
                let clip = pose.bounds(current, anchor);
                let centre = clip.y + clip.h * anchor.1 + (0.5 - anchor.1) * target.h * pose.sy;
                let local = |x, y| pose.pinned_local(current, target, anchor, (x, y), (160., 30.));
                let (x, y) = local(clip.cx() + 40. * pose.sx, centre).unwrap();
                assert!((x - 100.).abs() < 0.001 && (y - 15.).abs() < 0.001);
                assert!(local(clip.x - 1., centre).is_none());
                let outside = if anchor.1 == 1. { clip.y + 1. } else { clip.bottom() - 1. };
                assert!(local(clip.cx(), outside).is_none());
            }
        }
    }

    #[test]
    fn native_updates_use_a_bounded_fraction_of_the_refresh_rate() {
        for hz in [0, 1, 24, 30, 50, 59, 60, 75, 90, 120, 144, 165, 240, 360, u32::MAX] {
            for fast in [true, false] {
                let period = frame_period(hz, fast);
                assert!(period >= frame_period(if fast { 120 } else { 60 }, fast));
                assert!(period <= frame_period(24, true));
                if (24..=360).contains(&hz) {
                    let step = period.as_secs_f64() * f64::from(hz);
                    assert!((step - step.round()).abs() < 0.00001);
                } else {
                    assert_eq!(period, frame_period(60, true));
                }
            }
        }
        let start = Instant::now();
        for (fast, count) in [(true, 40), (false, 21)] {
            let period = frame_period(120, fast);
            let mut s = Slide::new(None, start, true, 320 * MS, Pose::hidden(Entrance::AirFocus, 0., 60.));
            let mut clock = ClipClock::default();
            let mut calls = 0;
            for n in 0..=320 {
                let t = start + n * MS;
                let next = next_sample(clock.due, t, period);
                assert!(next > t);
                if clock.sample(t, s.next_frame(t, next), s.advance(t).is_none()) {
                    calls += 1;
                }
            }
            assert_eq!(calls, count);
            assert!(clock.due.is_none());
            assert_eq!(next_sample(Some(start), start + 400 * MS, period), start + 400 * MS + period);
        }
    }

    #[test]
    fn native_clipping_follows_frames_even_under_1000_hz_pointer_input() {
        let start = Instant::now();
        let hidden = Pose::hidden(Entrance::AirFocus, 0.0, 60.0);
        let mut s = Slide::new(None, start, true, 320 * MS, hidden);
        let mut clock = ClipClock::default();
        let mut paints = vec![];
        for ms in 0..=320 {
            let time = start + ms * MS;
            if clock.sample(time, s.next_frame(time, time + 15 * MS), s.advance(time).is_none()) {
                paints.push(ms);
            }
        }
        assert_eq!(paints.len(), 23);
        assert_eq!(paints.first(), Some(&0));
        assert_eq!(paints.last(), Some(&320));
        assert!(clock.due.is_none());
        s = Slide::new(None, start, false, 320 * MS, hidden);
        s.start += 70 * MS;
        for ms in 0..70 {
            let time = start + ms * MS;
            assert_eq!(clock.sample(time, s.next_frame(time, time + 15 * MS), false), ms == 0);
            assert_eq!(clock.due, Some(s.start));
        }
        // A reversal must not wait for a pending stagger to expire.
        clock.invalidate();
        assert!(clock.sample(start + 46 * MS, Some(start + 61 * MS), false));
        assert!(clock.sample(start + 49 * MS, Some(start + 52 * MS), true));
    }

    #[test]
    fn air_focus_tracks_all_four_states_and_stagger() {
        let now = Instant::now();
        let t = Transition::default();
        assert_eq!(t.effect, Entrance::AirFocus);
        let (time, delay) = timing(Motion::default(), t, 3, false, false);
        assert_eq!((time, delay), (320 * MS, Duration::ZERO));
        assert_eq!(timing(Motion::default(), t, 0, false, true).1, 70 * MS);
        assert!(timing(Motion::default(), t, 0, true, true).1.is_zero());
        let target = Pose::hidden(t.effect, 0.0, 80.0);
        let mut hide = Slide::new(None, now, false, time, target);
        assert_eq!(hide.phase, Phase::Hiding);
        assert_eq!(hide.sample(now), Pose::REST);
        let mid = hide.sample(now + 160 * MS);
        assert_eq!((mid.x, mid.y, mid.sx, mid.opacity), (0.0, 40.0, 1.0, 0.5));
        assert!((mid.sy - 0.82).abs() < 0.0001);
        assert_eq!(hide.advance(now + 319 * MS), Some(now + time));
        assert_eq!(hide.advance(now + time), None);
        assert_eq!(hide.phase, Phase::Hidden);
        let mut centre = Slide::new(Some(hide), now + time, true, time, target);
        let mut side = centre;
        side.start += 70 * MS;
        let turn = now + time + 60 * MS;
        assert_eq!(side.phase, Phase::Showing);
        assert_eq!(side.sample(turn), target);
        assert!(centre.sample(turn).opacity > 0.0);
        let cancel = Slide::new(Some(side), turn, false, time, target);
        assert_eq!(cancel.phase, Phase::Hidden);
        centre.advance(now + time * 2);
        side.advance(now + time * 2);
        assert_eq!((centre.phase, side.phase), (Phase::Visible, Phase::Showing));
        side.advance(now + time * 2 + 70 * MS);
        assert_eq!(side.phase, Phase::Visible);
    }

    #[test]
    fn blur_moves_with_the_module_and_its_edge_anchor() {
        let r = smooth_core::rect(120.0, 900.0, 340.0, 60.0);
        let half = Pose::REST.interpolate(Pose::hidden(Entrance::AirFocus, 0.0, 80.0), 0.5);
        let b = half.bounds(r, (0.5, 1.0));
        assert_eq!((b.x, b.w, b.bottom()), (120.0, 340.0, 1000.0));
        assert!(b.h < 60.0 && b.y > 940.0);
        assert_eq!(Pose::REST.bounds(r, (0.5, 1.0)), r);
    }

    #[test]
    fn delayed_modules_own_no_pixels_until_visible_and_map_scaled_clicks() {
        let now = Instant::now();
        for effect in Entrance::ALL.iter().copied().filter(|e| *e != Entrance::Off) {
            for anchor in [(0.5, 0.0), (0.5, 1.0)] {
                let r = smooth_core::rect(150.0, 300.0, 306.0, 60.0);
                let mut slide = Slide::new(None, now, true, 320 * MS, Pose::hidden(effect, 90.0, if anchor.1 == 0.0 { -82.0 } else { 82.0 }));
                slide.start += 70 * MS;
                assert_eq!(slide.next_frame(now, now + 15 * MS), Some(slide.start));
                assert!(!slide.sample(now + 69 * MS).accepts_input());
                assert_eq!(slide.sample(now).local(r, anchor, (r.cx(), r.cy()), (204.0, 40.0)), None);
                let pose = slide.sample(slide.start + 160 * MS);
                let b = pose.bounds(r, anchor);
                assert!(pose.local(r, anchor, (b.x - 1.0, b.cy()), (204.0, 40.0)).is_none());
                let (x, y) = pose.local(r, anchor, (b.cx(), b.cy()), (204.0, 40.0)).unwrap();
                assert!((x - 102.0).abs() < 0.001 && (y - 20.0).abs() < 0.001);
                assert_eq!(slide.next_frame(slide.start + 320 * MS, slide.start + 335 * MS), None);
            }
        }
    }

    #[test]
    fn reversals_at_each_quarter_preserve_all_transforms_without_a_second_wait() {
        let now = Instant::now();
        for effect in Entrance::ALL.iter().copied().filter(|e| *e != Entrance::Off) {
            for reverse in Entrance::ALL.iter().copied().filter(|e| *e != Entrance::Off) {
                for entering in [true, false] {
                    let first = Slide::new(None, now, entering, 320 * MS, Pose::hidden(effect, 55.0, 84.0));
                    for time in [16, 80, 160, 240, 304] {
                        let at = now + time * MS;
                        let before = first.sample(at);
                        let next = Slide::new(Some(first), at, !entering, 320 * MS, Pose::hidden(reverse, 60.0, 84.0));
                        assert_eq!(next.sample(at), before);
                        assert_eq!(next.start, at);
                        assert_eq!(next.sample(at + next.time).opacity, if entering { 0.0 } else { 1.0 });
                    }
                }
            }
        }
    }

    #[test]
    fn changing_direction_keeps_both_scales_position_and_alpha() {
        let start = Instant::now();
        let mut slide = Slide::new(None, start, false, 320 * MS, Pose::hidden(Entrance::AirFocus, 0.0, 81.0));
        for (ms, show, effect) in [(150, true, Entrance::Dock), (175, false, Entrance::Wave), (219, true, Entrance::AirFocus)] {
            let at = start + ms * MS;
            let pose = slide.sample(at);
            slide = Slide::new(Some(slide), at, show, 320 * MS, Pose::hidden(effect, 8.0, 81.0));
            assert_eq!(slide.sample(at), pose);
        }
    }
}
