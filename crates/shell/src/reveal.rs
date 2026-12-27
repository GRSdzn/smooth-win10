//! Pointer dwell over a transparent edge. Polling is active only while a bar
//! is hidden or temporarily revealed. No global pointer hook or input surface.
use smooth_core::config::Edge;
use smooth_platform::util::Monitor;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON};

pub const POLL_MS: u64 = 60;
const DWELL: Duration = Duration::from_millis(95);
const LEAVE: Duration = Duration::from_millis(420);

#[derive(Default)]
pub struct Intent {
    entered: Option<(isize, Instant)>,
    left: Option<Instant>,
}

impl Intent {
    pub fn reveal(&mut self, now: Instant, edge: Option<isize>) -> Option<isize> {
        match (self.entered, edge) {
            (Some((screen, start)), Some(id)) if screen == id => {
                if now.duration_since(start) >= DWELL {
                    self.entered = None;
                    self.left = None;
                    return Some(id);
                }
            }
            _ => self.entered = edge.map(|id| (id, now)),
        }
        None
    }

    pub fn conceal(&mut self, now: Instant, keep: bool) -> bool {
        if keep {
            self.left = None;
            return false;
        }
        now.duration_since(*self.left.get_or_insert(now)) >= LEAVE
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

pub fn at_edge(m: &Monitor, scale: f32, edge: Edge, point: (i32, i32)) -> bool {
    let margin = (8.0 * scale).ceil() as i32;
    (m.x + margin..m.x + m.w - margin).contains(&point.0) && depth(m, edge, point).is_some_and(|d| d < (2.0 * scale).ceil() as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_continuous_dwell_on_the_same_display_reveals() {
        let t = Instant::now();
        let mut i = Intent::default();
        assert_eq!(i.reveal(t, Some(1)), None);
        assert_eq!(i.reveal(t + DWELL, Some(2)), None);
        assert_eq!(i.reveal(t + DWELL * 2, None), None);
        assert_eq!(i.reveal(t + DWELL * 3, Some(2)), None);
        assert_eq!(i.reveal(t + DWELL * 4 - Duration::from_millis(1), Some(2)), None);
        assert_eq!(i.reveal(t + DWELL * 4, Some(2)), Some(2));
    }

    #[test]
    fn leaving_then_returning_or_opening_a_menu_resets_grace_period() {
        let t = Instant::now();
        let mut i = Intent::default();
        assert!(!i.conceal(t, false));
        assert!(!i.conceal(t + LEAVE / 2, true));
        assert!(!i.conceal(t + LEAVE, false));
        assert!(i.conceal(t + LEAVE * 2, false));
    }

    #[test]
    fn respects_dpi_corners_explorer_and_negative_coordinates() {
        let m = Monitor { id: 8, name: String::new(), x: -2560, y: -300, w: 2560, h: 1540, scale: 1.5, primary: true };
        let trigger = |x, y| at_edge(&m, m.scale, Edge::Bottom, (x, y));
        assert!(trigger(-130, 1239) && trigger(-130, 1237));
        assert!(!trigger(-130, 1236) && !trigger(-130, 1240) && !trigger(-130, 1299));
        assert!(!trigger(-1, 1239) && !trigger(-2560, 1239) && !trigger(0, 1239));
        assert!(at_edge(&m, 1.0, Edge::Top, (-100, -299)));
        assert!(!at_edge(&m, 1.0, Edge::Top, (-100, -301)));
    }
}
