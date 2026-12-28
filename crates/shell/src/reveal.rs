//! Pointer dwell over a transparent edge. Polling is active only while a bar
//! is hidden or temporarily revealed. No global pointer hook or input surface.
use smooth_core::config::Edge;
use smooth_platform::util::Monitor;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON};

const IDLE: Duration = Duration::from_millis(45);
const ACTIVE: Duration = Duration::from_millis(16);
const DWELL: Duration = Duration::from_millis(95);
#[cfg(test)]
const LEAVE: Duration = Duration::from_millis(450);

#[derive(Default)]
pub struct Intent {
    entered: Option<(isize, Instant)>,
    left: Option<Instant>,
}

impl Intent {
    pub fn reveal(&mut self, now: Instant, edge: Option<isize>, wait: Option<u16>) -> Option<isize> {
        let Some(id) = edge else {
            self.entered = None;
            return None;
        };
        let duration = wait.map_or(DWELL, |v| Duration::from_millis(v.into()));
        let deadline = self.entered.filter(|(screen, _)| *screen == id).map_or(now + duration, |(_, end)| end);
        if now >= deadline {
            *self = Self::default();
            return Some(id);
        }
        self.entered = Some((id, deadline));
        None
    }

    pub fn next(&self, now: Instant, responsive: bool) -> Instant {
        let poll = now + if responsive || self.entered.is_some() { ACTIVE } else { IDLE };
        // Do not round the leave deadline up to the next polling interval.
        let enter = self.entered.map_or(poll, |(_, end)| end);
        let leave = self.left.unwrap_or(poll);
        poll.min(enter).min(leave)
    }

    pub fn conceal(&mut self, now: Instant, keep: bool, grace: Duration) -> bool {
        if keep {
            self.left = None;
            return false;
        }
        if now < *self.left.get_or_insert(now + grace) {
            return false;
        }
        self.left = None;
        true
    }
}

pub fn dragging() -> bool {
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].iter().any(|k| unsafe { GetAsyncKeyState(k.0 as i32) } < 0)
}

/// Both ends of the usable work area are inclusive pixel coordinates.
/// Do not count Explorer's taskbar or a neighbouring display as the edge.
pub fn depth(m: &Monitor, edge: Edge, (x, y): (i32, i32)) -> Option<i32> {
    if !(m.x..m.x + m.w).contains(&x) || !(m.y..m.y + m.h).contains(&y) {
        return None;
    }
    Some(if edge == Edge::Bottom { m.y + m.h - 1 - y } else { y - m.y })
}

pub fn at_edge(m: &Monitor, scale: f32, edge: Edge, band: u8, point: (i32, i32)) -> bool {
    let margin = (8.0 * scale).ceil() as i32;
    (m.x + margin..m.x + m.w - margin).contains(&point.0) && depth(m, edge, point).is_some_and(|d| d < (f32::from(band) * scale).ceil() as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dwell_can_be_instant_and_custom_delays_land_on_time() {
        let t = Instant::now();
        let mut i = Intent::default();
        assert_eq!(i.reveal(t, Some(2), Some(0)), Some(2));
        assert!(i.conceal(t, false, Duration::ZERO));
        assert_eq!(i.reveal(t, Some(1), Some(200)), None);
        let last = t + Duration::from_millis(199);
        let end = last + Duration::from_millis(1);
        assert_eq!(i.next(last, false), end);
        assert_eq!(i.reveal(last, Some(1), Some(200)), None);
        assert_eq!(i.reveal(end, Some(1), Some(200)), Some(1));
        assert!(!i.conceal(end, false, Duration::from_millis(250)));
        assert_eq!(i.next(end + Duration::from_millis(248), false), end + Duration::from_millis(250));
    }

    #[test]
    fn only_a_continuous_dwell_on_the_same_display_reveals() {
        let t = Instant::now();
        let mut i = Intent::default();
        assert_eq!(i.reveal(t, Some(1), None), None);
        assert_eq!(i.reveal(t + DWELL, Some(2), None), None);
        assert_eq!(i.reveal(t + DWELL * 2, None, None), None);
        assert_eq!(i.reveal(t + DWELL * 3, Some(2), None), None);
        assert_eq!(i.reveal(t + DWELL * 4 - Duration::from_millis(1), Some(2), None), None);
        assert_eq!(i.reveal(t + DWELL * 4, Some(2), None), Some(2));
    }

    #[test]
    fn leaving_then_returning_or_opening_a_menu_resets_grace_period() {
        let t = Instant::now();
        let mut i = Intent::default();
        assert!(!i.conceal(t, false, LEAVE));
        assert!(!i.conceal(t + LEAVE / 2, true, LEAVE));
        assert!(!i.conceal(t + LEAVE, false, LEAVE));
        assert!(i.conceal(t + LEAVE * 2, false, LEAVE));
    }

    #[test]
    fn exact_leave_deadline_is_not_quantized_to_polling() {
        let start = Instant::now();
        let mut intent = Intent::default();
        assert!(!intent.conceal(start, false, LEAVE));
        let end = start + Duration::from_millis(450);
        let before = end - Duration::from_millis(1);
        assert_eq!(intent.next(before, true), end);
        assert!(!intent.conceal(before, false, LEAVE));
        assert!(intent.conceal(end, false, LEAVE));
        assert!(intent.next(end, false) > end);
    }

    #[test]
    fn respects_dpi_corners_explorer_and_negative_coordinates() {
        let m = Monitor { id: 8, name: String::new(), x: -2560, y: -300, w: 2560, h: 1540, scale: 1.5, primary: true };
        let trigger = |x, y| at_edge(&m, m.scale, Edge::Bottom, 2, (x, y));
        assert!(trigger(-130, 1239) && trigger(-130, 1237));
        assert!(!trigger(-130, 1236) && !trigger(-130, 1240) && !trigger(-130, 1299));
        assert!(!trigger(-1, 1239) && !trigger(-2560, 1239) && !trigger(0, 1239));
        assert!(at_edge(&m, 1.0, Edge::Top, 2, (-100, -299)));
        assert!(!at_edge(&m, 1.0, Edge::Top, 2, (-100, -301)));
    }
}
