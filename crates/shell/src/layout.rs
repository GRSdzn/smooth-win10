//! Where the islands of one screen go.
use crate::state::State;
use crate::ui::Ctx;
use crate::views::bar;
use smooth_compose::painter::Shared;
use smooth_core::config::{Edge, Island};
use smooth_core::layout::{fit_apps, Item, Placed};
use smooth_core::{rect, Rect};

pub const GAP: f32 = 8.0;
pub const MARGIN: f32 = 8.0;
/// The strip kept free for the bar.
pub const STRIP: f32 = bar::PILL_H + MARGIN * 2.0 - 4.0;

/// Total desired height, in physical pixels. Explorer reserves only the
/// difference from its own taskbar. Floating and auto-hide never resize windows.
pub fn requested_height(bar: &smooth_core::config::Bar, scale: f32) -> i32 {
    if bar.fit_taskbar && bar.float_on_desktop && bar.edge == Edge::Bottom && bar.hide == smooth_core::config::Hide::Never && bar.window_gap > 0 {
        (bar::H * scale).round() as i32 + 2 * (f32::from(bar.window_gap) * scale).round() as i32
    } else {
        0
    }
}

/// A Windows taskbar is usually shorter than the floating preview. Preserve
/// the configured DPI of popups and text, and fit only the resting row.
pub fn bar_metrics(st: &State, ctx: Ctx) -> (f32, f32) {
    // Compact mode is useful in preview too, where Explorer owns its real strip.
    let settings = &st.cfg.bar;
    let Some(strip) = ctx.strip.or_else(|| settings.compact().then_some(40.0)) else {
        return (bar::H, f32::from(settings.edge_gap));
    };
    // Equal top and bottom gaps even when the real strip is shorter
    // than requested, or the desktop uses a fractional scale.
    let max_height = if settings.compact() { 32.0 } else { bar::H };
    let height = (strip - 8.0).clamp(28.0, max_height).min(strip);
    (height, (strip - height) * 0.5)
}

/// Horizontal margins must not collapse when the reserved Windows strip is short.
pub fn side_gap(st: &State, ctx: Ctx) -> f32 {
    f32::from(st.cfg.bar.side_gap).min((ctx.w * 0.05).max(MARGIN))
}

/// Keep the same minimum viewport as the compact settings and menu
/// layouts. This limit is per display and never changes the saved zoom.
pub fn display_scale(preferred: f32, w: i32, h: i32) -> f32 {
    let preferred = if preferred.is_finite() && preferred > 0.0 { preferred } else { 1.0 };
    preferred.min((w as f32 / 320.0).min(h as f32 / 440.0).max(0.5))
}

/// On unusually small taskbars the requested scale can leave less room
/// than our minimum button height. Bound it before computing any positions.
pub fn fit_scale(preferred: f32, free_px: Option<f32>) -> (f32, Option<f32>) {
    let Some(px) = free_px.filter(|px| px.is_finite() && *px >= 16.0) else { return (preferred, None) };
    let scale = preferred.min(px / 28.0);
    (scale, Some(px / scale))
}

pub(crate) fn tallest(st: &State, ctx: Ctx) -> f32 {
    let (h, gap) = bar_metrics(st, ctx);
    gap + h
}

/// Keep Start and its apps centred on the display, independently of the clock,
/// media title or performance indicators. Reserve equal space on both sides.
pub fn islands(st: &State, sh: &Shared, ctx: &mut Ctx, grown: Option<(Island, (f32, f32))>) -> Vec<(Island, Rect)> {
    let mut row = islands_for(st, sh, ctx, grown, st.bar_order(ctx.monitor), &mut Measurements::new(st, *ctx));
    if st.cfg.bar.module_enabled(Island::Pill) && !matches!(grown, Some((Island::Pill, _))) {
        if let Some(activity) = st.notice(ctx.monitor) {
            place_notice(st, sh, *ctx, &mut row, activity == crate::state::Pill::Toast);
        }
    }
    row
}

/// Space once the resting player has lent its position to a short-lived
/// notification. Never move a target under the cursor to make room.
pub fn notice_lane(st: &State, ctx: Ctx, minimum: f32, items: impl Iterator<Item = (Island, Rect)>) -> (f32, f32) {
    let margin = side_gap(st, ctx);
    let mut start = margin;
    let mut end = ctx.w - margin;
    let mut previous = None;
    for (i, r) in items {
        match i {
            Island::Pill => previous = Some((start, end)),
            Island::Apps | Island::Tray | Island::Status => end = end.min(r.x - GAP),
            _ => start = start.max(r.right() + GAP),
        }
        if i != Island::Pill {
            if let Some((x, stop)) = &mut previous {
                if r.x >= *x {
                    *stop = stop.min(r.x - GAP);
                }
            }
        }
    }
    if let Some((x, stop)) = previous {
        if stop - x >= minimum || stop - x >= end - start {
            return (x, stop - x);
        }
    }
    (start, end - start)
}

fn place_notice(st: &State, sh: &Shared, ctx: Ctx, placed: &mut Vec<(Island, Rect)>, banner: bool) {
    let (w, h) = bar::size(st, sh, ctx, Island::Pill);
    if w <= 0.0 {
        return;
    }
    let bottom = st.cfg.bar.edge == Edge::Bottom;
    let margin = side_gap(st, ctx);
    let minimum = if banner { bar::MIN_BANNER } else { w };
    let (x, room) = notice_lane(st, ctx, minimum, placed.iter().copied());
    let r = if room >= minimum {
        let gap = bar_metrics(st, ctx).1;
        rect(x, if bottom { ctx.h - gap - h } else { gap }, w.min(room.floor()), h)
    } else {
        let width = w.min((ctx.w - margin * 2.).max(1.));
        let x = if ctx.w < 700.0 { (ctx.w - width) * 0.5 } else { margin };
        let inset = popup_inset(st, ctx);
        rect(x, if bottom { ctx.h - inset - h } else { inset }, width, h)
    };
    placed.retain(|(kind, _)| *kind != Island::Pill);
    let index = placed.partition_point(|(_, item)| item.x < r.x);
    placed.insert(index, (Island::Pill, r));
}

/// A notification can appear alone while both sides of the dock are hidden.
/// Use its own width in that state, even on a narrow portrait monitor on
/// which the full row could not show the activity module at all.
pub fn centre_activity(st: &State, sh: &Shared, ctx: Ctx, placed: &mut Vec<(Island, Rect)>) {
    if !st.cfg.bar.module_enabled(Island::Pill) || st.pill(ctx.monitor) == crate::state::Pill::Idle {
        return;
    }
    let (h, gap) = bar_metrics(st, ctx);
    let width = bar::size(st, sh, ctx, Island::Pill).0.min((ctx.w - 2.0 * side_gap(st, ctx)).max(1.0));
    if width <= 0.0 {
        return;
    }
    let y = if st.cfg.bar.edge == Edge::Bottom { ctx.h - gap - h } else { gap };
    let frame = rect(((ctx.w - width) * 0.5).round(), y, width, h);
    if let Some((_, b)) = placed.iter_mut().find(|p| p.0 == Island::Pill) {
        *b = frame;
    } else {
        placed.push((Island::Pill, frame));
    }
}

/// Only run when opening a panel menu. A disabled widget never reappears
/// here. Keep the order of the editor and use this monitor's actual budget.
pub fn overflow_widgets(st: &State, sh: &Shared, mut ctx: Ctx) -> Vec<Island> {
    let placed = islands(st, sh, &mut ctx, None);
    st.bar_order(ctx.monitor).iter().copied().filter(|i| smooth_core::config::Bar::WIDGETS.contains(i) && !st.cfg.bar.hidden_modules.contains(i) && !placed.iter().any(|(v, _)| v == i)).collect()
}

/// Share measured text and the task count between all forecasts in a
/// single settings paint. Never reuse this across monitors or frames.
pub struct Measurements {
    count: usize,
    widths: [Option<f32>; Island::ALL.len()],
}

impl Measurements {
    pub fn new(st: &State, ctx: Ctx) -> Self {
        Self { count: st.task_count_on(ctx.monitor), widths: [None; Island::ALL.len()] }
    }

    /// The optional "compact widgets" forecast only remeasures the left widgets.
    pub fn narrow(&self, st: &State, sh: &Shared, mut ctx: Ctx) -> Vec<(Island, Rect)> {
        let mut sizes = Self { count: self.count, widths: self.widths };
        for i in smooth_core::config::Bar::WIDGETS {
            if st.bar_order(ctx.monitor).contains(&i) {
                sizes.widths[i as usize] = Some(bar::narrow_width(st, sh, ctx, i));
            }
        }
        let order = st.editor_order(ctx.monitor);
        islands_for(st, sh, &mut ctx, None, &order, &mut sizes)
    }
}

/// The settings editor uses the same placement rules, including app overflow,
/// media events and the actual measured width of the clock.
pub fn islands_for(st: &State, sh: &Shared, ctx: &mut Ctx, grown: Option<(Island, (f32, f32))>, order: &[Island], measured: &mut Measurements) -> Vec<(Island, Rect)> {
    use Island::*;
    let mut width =
        |i: Island| *measured.widths[i as usize].get_or_insert_with(|| if i == Pill && !matches!(grown, Some((Pill, _))) { bar::resting_width(st, sh, *ctx) } else { bar::size(st, sh, *ctx, i).0 });
    let mut left = Vec::new();
    let mut right = Vec::new();
    let shown = |kind| !st.cfg.bar.hidden_modules.contains(&kind) || matches!(grown, Some((i,_)) if i == kind);
    let mut status = Item { kind: Status, w: width(Status) };
    for &kind in order {
        if !shown(kind) || matches!(kind, Apps | Status) {
            continue;
        }
        let item = Item { kind, w: width(kind) };
        if item.w > 0.0 {
            if kind == Tray {
                right.push(item);
            } else {
                left.push(item);
            }
        }
    }
    let count = if shown(Apps) { measured.count } else { 0 };
    let (height, vertical) = bar_metrics(st, *ctx);
    let margin = side_gap(st, *ctx);
    let start = if shown(Apps) { bar::dock_span(height, &st.cfg.bar) } else { 0.0 };
    let usable = (ctx.w - margin * 2.0).max(0.0);
    let extent = |items: &[Item<Island>]| items.iter().map(|p| p.w + GAP).sum::<f32>();
    // Leave room for Start and the overflow button even on a narrow portrait display.
    let minimum = start + if count > 0 { st.cfg.bar.slot_width() } else { 0.0 };
    status.w = status.w.min((usable - minimum - GAP).max(1.0));
    if shown(Status) {
        right.push(status);
    }
    // Reserve room for the centre and the clock first. Keep scanning the
    // left column after an oversized widget: a smaller one may still fit.
    let target = start + st.cfg.bar.slot_width() * count.min(7) as f32;

    if right.len() == 1 {
        let clock = extent(&right);
        let budget = ((usable - target) * 0.5).max(clock).min(usable - clock - minimum);
        let mut free = budget - left.iter().filter(|i| i.kind.fixed()).map(|i| i.w + GAP).sum::<f32>();
        left.retain(|i| {
            if i.kind.fixed() {
                return true;
            }
            if i.w + GAP > free {
                return false;
            }
            free -= i.w + GAP;
            true
        });
    }
    let room = loop {
        let (l, r) = (extent(&left), extent(&right));
        let symmetric = usable - 2.0 * l.max(r);
        if symmetric >= target {
            break symmetric;
        }
        if l > r {
            if let Some(i) = left.iter().rposition(|i| !i.kind.fixed()) {
                left.remove(i);
                continue;
            }
        }
        if r >= l && right.len() > 1 {
            right.remove(0);
            continue;
        }
        if symmetric >= minimum {
            break symmetric;
        }
        if l + r + minimum <= usable {
            break usable - l - r;
        }
        if let Some(i) = left.iter().rposition(|i| !i.kind.fixed()) {
            left.remove(i);
        } else if right.len() > 1 {
            right.remove(0);
        } else {
            left.clear();
            break usable - r;
        }
    };
    ctx.apps = fit_apps(count, st.cfg.bar.slot_width(), start, room);
    let app_w = (start + st.cfg.bar.slot_width() * (ctx.apps + usize::from(ctx.apps < count)) as f32).ceil();
    let lo = margin + extent(&left);
    let hi = ctx.w - margin - extent(&right) - app_w;
    let app_x = ((ctx.w - app_w) * 0.5).clamp(lo, hi.max(lo));
    let mut placed = Vec::with_capacity(left.len() + right.len() + 1);
    let mut x = margin;
    for item in left {
        placed.push(Placed { kind: item.kind, x, w: item.w });
        x += item.w + GAP;
    }
    if shown(Apps) {
        placed.push(Placed { kind: Apps, x: app_x, w: app_w });
    }
    x = ctx.w - margin - extent(&right) + GAP;
    for item in right {
        placed.push(Placed { kind: item.kind, x, w: item.w });
        x += item.w + GAP;
    }
    if let Some((kind, size)) = grown {
        // Expand inwards. Leave distant buttons under the pointer.
        let w = size.0.min(usable);
        if let Some(p) = placed.iter_mut().find(|p| p.kind == kind) {
            let x = match kind {
                Status | Tray => p.x + p.w - w,
                Apps => (ctx.w - w) * 0.5,
                _ => p.x,
            };
            p.x = x.clamp(margin, (ctx.w - margin - w).max(margin));
            p.w = w;
            let x = p.x;
            placed.retain(|p| p.kind == kind || p.x + p.w + GAP <= x || p.x >= x + w + GAP);
        }
    }
    let bottom = st.cfg.bar.edge == Edge::Bottom;
    placed
        .into_iter()
        .map(|p| {
            let h = match grown {
                Some((i, s)) if i == p.kind => s.1.min(ctx.h - 2.0 * vertical),

                _ => height,
            };
            (p.kind, rect(p.x, if bottom { ctx.h - vertical - h } else { vertical }, p.w, h))
        })
        .collect()
}

fn popup_inset(st: &State, ctx: Ctx) -> f32 {
    tallest(st, ctx) + if st.cfg.bar.magnify { 16.0 } else { 10.0 }
}

/// Use the same height budget for Start's grid and its final surface.
pub fn panel_height(st: &State, ctx: Ctx) -> f32 {
    let reserved = if st.cfg.bar.floating_panels { popup_inset(st, ctx) + MARGIN } else { bar_metrics(st, ctx).1 * 2.0 };
    (ctx.h - reserved).max(1.0)
}

/// Keep the whole row clear, even when a notification makes the pill taller.
/// Start and search have no button anchor. They follow the monitor centre.
pub fn popover(st: &State, ctx: Ctx, anchor: Option<Rect>, size: (f32, f32)) -> Rect {
    let inset = popup_inset(st, ctx);
    let w = size.0.min((ctx.w - 2.0 * MARGIN).max(1.0));
    let h = size.1.min((ctx.h - inset - MARGIN).max(1.0));
    let cx = anchor.map_or(ctx.w * 0.5, |r| r.cx());
    let x = (cx - w / 2.0).clamp(MARGIN, (ctx.w - w - MARGIN).max(MARGIN));
    let y = if st.cfg.bar.edge == Edge::Bottom { ctx.h - inset - h } else { inset };
    rect(x, y, w, h)
}

/// A panel of size `s` that floats next to `from`, away from the edge.
pub fn above(st: &State, ctx: Ctx, from: Rect, s: (f32, f32), gap: f32) -> Rect {
    let x = (from.cx() - s.0 / 2.0).clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN));
    let bottom = ctx.h - tallest(st, ctx);
    let y = if st.cfg.bar.edge == Edge::Bottom { from.y.min(bottom + 3.0) - gap - s.1 } else { from.bottom().max(tallest(st, ctx) - 3.0) + gap };
    rect(x, y.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
/// Anchor a bar hint to its symbol and to the outer edge of the row.
pub fn tooltip(st: &State, ctx: Ctx, mut from: Rect, size: (f32, f32)) -> Rect {
    let (h, gap) = bar_metrics(st, ctx);
    let y = if st.cfg.bar.edge == Edge::Bottom { ctx.h - gap - h } else { gap };
    if (from.cy() - (y + h / 2.0)).abs() < 1.0 {
        from.y = y;
        from.h = h;
    }
    let width = size.0.min((ctx.w - MARGIN * 2.0).max(1.0));
    above(st, ctx, from, (width, size.1), GAP)
}

/// A menu at a point: beside the pointer, or next to the bar, never off the screen.
pub fn at(st: &State, ctx: Ctx, x: f32, y: f32, s: (f32, f32)) -> Rect {
    let bottom = st.cfg.bar.edge == Edge::Bottom;
    let strip = tallest(st, ctx) + 4.0;
    if if bottom { y > ctx.h - strip } else { y < strip } {
        return above(st, ctx, rect(x, if bottom { ctx.h - strip } else { strip }, 0.0, 0.0), s, 4.0);
    }
    let top = if y + s.1 > ctx.h - MARGIN { y - s.1 } else { y };
    rect(x.clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN)), top.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
pub fn middle(ctx: Ctx, s: (f32, f32)) -> Rect {
    rect(((ctx.w - s.0) / 2.0).round(), ((ctx.h - s.1) / 2.0 - 12.0).max(MARGIN).round(), s.0, s.1)
}

/// Keep the editor still when the gap changes, with the largest normal row
/// fully visible even on short screens. A temporary toast may be taller.
pub fn settings(st: &State, ctx: Ctx, s: (f32, f32)) -> Rect {
    let mut r = middle(ctx, s);
    let room = bar::H + 32.0 + MARGIN;
    r.y = match st.cfg.bar.edge {
        Edge::Bottom => r.y.min(ctx.h - room - s.1).max(MARGIN),
        Edge::Top => r.y.max(room).min(ctx.h - s.1 - MARGIN),
    };
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_compose::Gfx;
    fn screen(w: f32, h: f32) -> (Ctx, State) {
        let look = smooth_platform::util::SystemLook::preview(true);
        (Ctx { strip: None, apps: 0, monitor: 0, w, h }, State::new(Default::default(), look))
    }
    fn shared() -> Shared {
        Gfx::fonts().unwrap()
    }
    #[test]
    fn primary_only_alerts_do_not_cost_space_or_expire_due_to_a_secondary_display() {
        let sh = shared();
        let (mut second, mut st) = screen(1024., 768.);
        st.main = 12;
        second.monitor = 7;
        st.monitor = second.monitor;
        st.cfg.bar.all_screens = true;
        st.cfg.alerts.banners_on_main = true;
        let idle = islands(&st, &sh, &mut second, None);
        let sample = st.banner_sample().unwrap();
        st.toast = Some(sample);
        assert!(st.can_deliver_on(12, false, None));
        assert!(st.can_deliver_on(12, true, Some(12)));
        assert!(!st.can_deliver_on(12, true, Some(7)));
        assert!(!st.can_deliver_on(7, false, Some(7)));
        assert_eq!(islands(&st, &sh, &mut second, None), idle);
        let mut alone = vec![];
        centre_activity(&st, &sh, second, &mut alone);
        assert!(alone.is_empty());
        assert_eq!(st.pill(12), crate::state::Pill::Toast);
        st.main = 7;
        assert!(st.can_deliver_on(7, false, None));
        assert_eq!(st.pill(7), crate::state::Pill::Toast);
        assert_eq!(st.pill(12), crate::state::Pill::Idle);
        st.cfg.alerts.banners_on_main = false;
        assert_eq!(st.pill(12), crate::state::Pill::Toast);
    }

    #[test]
    fn temporary_readouts_never_move_an_application_or_other_widget() {
        use std::time::{Duration, Instant};
        let sh = shared();
        let other = |items: &[(Island, Rect)]| items.iter().copied().filter(|(i, _)| *i != Island::Pill).collect::<Vec<_>>();
        for width in [320., 360., 480., 640., 720., 900., 1024., 1280., 1366., 1706.667, 2048.] {
            let (mut ctx, mut st) = screen(width, 768.);
            st.tasks = (0..24).map(|i| smooth_core::tasks::Task { id: format!("item{i}"), windows: vec![], pinned: true }).collect();
            st.cfg.bar.order = vec![Island::Cpu, Island::Pill, Island::Memory, Island::Apps, Island::Status];
            let mut sample = st.banner_sample().unwrap();
            sample.note.body = "example ".repeat(120);
            for timer in [false, true] {
                st.timer = timer.then(|| crate::state::Timer { total: 300, ends: Instant::now() + Duration::from_secs(300), paused: None, focus: false });
                for edge in [Edge::Top, Edge::Bottom] {
                    st.cfg.bar.edge = edge;
                    for strip in [None, Some(28.), Some(40.), Some(68.)] {
                        ctx.strip = strip;
                        let base = islands(&st, &sh, &mut ctx, None);
                        let app_count = ctx.apps;
                        st.toast = Some(sample.clone());
                        for volume in [false, true] {
                            st.volume_until = volume.then(|| Instant::now() + Duration::from_secs(60));
                            let row = islands(&st, &sh, &mut ctx, None);
                            assert_eq!(other(&row), other(&base));
                            assert_eq!(ctx.apps, app_count);
                            let mut notices = row.iter().filter(|(i, _)| *i == Island::Pill);
                            let r = notices.next().unwrap().1;
                            assert!(notices.next().is_none());
                            assert!(volume || r.w >= bar::MIN_BANNER);
                            assert!(r.x >= 0. && r.right() <= width && r.y >= 0. && r.bottom() <= ctx.h);
                            for (_, item) in other(&row) {
                                assert!(
                                    item.right() + GAP <= r.x + 0.01 || r.right() + GAP <= item.x + 0.01 || item.bottom() + GAP <= r.y || r.bottom() + GAP <= item.y,
                                    "overlap {item:?} {r:?} width={width}"
                                );
                            }
                        }
                        st.toast = None;
                        st.volume_until = None;
                        assert_eq!(base, islands(&st, &sh, &mut ctx, None));
                    }
                }
            }
        }
    }

    #[test]
    fn narrow_notification_still_shows_while_the_remaining_bar_is_hidden() {
        use crate::state::{To, Toast};
        let sh = shared();
        for width in [320., 360., 480., 680., 1366.] {
            let (mut ctx, mut st) = screen(width, 768.);
            let note = smooth_platform::notify::Note { id: 8, app: "Chat".into(), aumid: "demo".into(), title: "test".into(), body: "long ".repeat(120), at: 1, revision: 1, face: None, link: None };
            st.toast = Some(Toast { note, until: std::time::Instant::now() + std::time::Duration::from_secs(60), to: To::Sender });
            for edge in [Edge::Top, Edge::Bottom] {
                st.cfg.bar.edge = edge;
                let mut row = islands(&st, &sh, &mut ctx, None);
                if width == 320. {
                    let pill = row.iter().find(|(i, _)| *i == Island::Pill).unwrap().1;
                    assert!(row.iter().all(|(i, r)| *i == Island::Pill || r.bottom() + GAP <= pill.y || pill.bottom() + GAP <= r.y));
                }
                centre_activity(&st, &sh, ctx, &mut row);
                let mut items = row.iter().filter(|(i, _)| *i == Island::Pill);
                let r = items.next().unwrap().1;
                assert!(items.next().is_none());
                assert!((r.cx() - width / 2.).abs() <= 0.5);
                assert!(r.x >= side_gap(&st, ctx) - 0.5 && r.right() <= width - side_gap(&st, ctx) + 0.5);
                assert_eq!(r.y < ctx.h / 2., edge == Edge::Top);
            }
            st.cfg.bar.show_module(Island::Pill, false);
            let mut row = vec![];
            centre_activity(&st, &sh, ctx, &mut row);
            assert!(row.is_empty());
        }
    }

    #[test]
    fn only_enabled_unplaced_widgets_go_to_the_menu() {
        let sh = shared();
        let (mut ctx, mut st) = screen(560., 600.);
        st.cfg.bar.show_module(Island::Memory, true);
        st.cfg.bar.show_module(Island::Disk, true);
        st.cfg.bar.show_module(Island::Cpu, false);
        st.cfg.bar.show_module(Island::Network, true);
        let narrow = overflow_widgets(&st, &sh, ctx);
        assert!(!narrow.is_empty() && !narrow.contains(&Island::Cpu));
        for w in [480., 720., 920., 1366., 3840.] {
            ctx.w = w;
            let hidden = overflow_widgets(&st, &sh, ctx);
            let live = islands(&st, &sh, &mut ctx, None);
            for item in [Island::Disk, Island::Network, Island::Memory] {
                assert_ne!(hidden.contains(&item), live.iter().any(|(i, _)| *i == item));
            }
            if w == 3840. {
                assert!(hidden.is_empty());
            }
        }
    }

    #[test]
    fn hidden_module_has_no_reserved_slot_or_click_target() {
        let (mut ctx, mut st) = screen(1366.0, 768.0);
        let sh = shared();
        st.cfg.bar.show_module(Island::Status, false);
        let v = islands(&st, &sh, &mut ctx, None);
        assert!(!v.iter().any(|e| e.0 == Island::Status));
        assert_eq!(v.iter().find(|e| e.0 == Island::Apps).unwrap().1.cx(), ctx.w / 2.0);
        st.cfg.bar.show_module(Island::Apps, false);
        let v = islands(&st, &sh, &mut ctx, None);
        assert!(v.iter().any(|e| e.0 == Island::Status));
        assert!(!v.iter().any(|e| e.0 == Island::Apps));
    }

    #[test]
    fn tray_only_takes_space_for_visible_pins() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1920.0, 1080.0);
        let original = islands(&st, &sh, &mut ctx, None);
        st.cfg.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(islands(&st, &sh, &mut ctx, None), original);
        let mut icon = smooth_platform::tray::Icon::default();
        icon.pin_key = "app:chat:1".into();
        icon.image = Some(smooth_platform::image::Pixels { w: 1, h: 1, bgra: vec![255; 4] }.into());
        st.tray.push(icon);
        let shown = islands(&st, &sh, &mut ctx, None);
        assert!(shown.iter().any(|(i, r)| *i == Island::Tray && r.w > 0.0));
        st.tray[0].hidden = true;
        assert_eq!(islands(&st, &sh, &mut ctx, None), original);
        st.tray[0].hidden = false;
        assert_eq!(islands(&st, &sh, &mut ctx, None), shown);
        for i in 2..=30 {
            let mut other = st.tray[0].clone();
            other.pin_key = format!("app:chat:{i}");
            st.cfg.bar.toggle_tray_pin(&other.pin_key);
            st.tray.push(other);
        }
        let width = bar::size(&st, &sh, ctx, Island::Tray).0;
        assert!(width > 42.0 && width <= ctx.w * 0.2);
    }

    #[test]
    fn neighbours_make_room_for_an_open_panel() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (2560.0, 1440.0), (1366.0, 768.0), (1080.0, 1920.0)] {
            for grown in [None, Some((Island::Pill, (456.0, 700.0))), Some((Island::Status, (384.0, 500.0)))] {
                let (mut ctx, st) = screen(w, h);
                let v = islands(&st, &sh, &mut ctx, grown);
                assert_eq!(v.iter().any(|i| i.0 == Island::Pill), matches!(grown, Some((Island::Pill, _))));
                if let Some((i, s)) = grown {
                    let r = v.iter().find(|x| x.0 == i).unwrap().1;
                    assert_eq!((r.w, r.h), s);
                }
                for (i, r) in &v {
                    assert!(r.x >= 0.0 && r.right() <= w && r.y >= 0.0 && r.bottom() <= h, "{i:?} {r:?} on {w}x{h}");
                }
            }
        }
    }
    #[test]
    fn popovers_clear_the_bar_on_both_edges() {
        let sh = shared();
        for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (800.0, 600.0), (540.0, 960.0)] {
            let (mut ctx, mut st) = screen(w, h);
            for edge in [Edge::Bottom, Edge::Top] {
                st.cfg.bar.edge = edge;
                let row = islands(&st, &sh, &mut ctx, None);
                for (_, from) in &row {
                    for size in [(640.0, 740.0), (800.0, 478.0), (384.0, 500.0)] {
                        let r = popover(&st, ctx, Some(*from), size);
                        assert!(r.x >= MARGIN && r.right() <= w - MARGIN && r.y >= MARGIN && r.bottom() <= h - MARGIN, "{r:?} on {w}x{h}");
                        for (_, island) in &row {
                            match edge {
                                Edge::Bottom => assert!(r.bottom() + 10.0 <= island.y),
                                Edge::Top => assert!(r.y >= island.bottom() + 10.0),
                            }
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn start_and_search_are_centred_on_the_monitor() {
        let (ctx, mut st) = screen(1920.0, 1080.0);
        st.cfg.bar.magnify = false;
        for size in [(640.0, 615.0), (800.0, 478.0)] {
            let r = popover(&st, ctx, None, size);
            assert_eq!((r.w, r.h), size);
            assert_eq!(r.cx(), ctx.w / 2.0);
            assert_eq!(r.bottom(), ctx.h - f32::from(st.cfg.bar.edge_gap) - bar::PILL_H - 10.0);
        }
    }
    #[test]
    fn a_full_bar_gives_up_widgets_before_apps() {
        let sh = shared();
        let mut st = screen(0.0, 0.0).1;
        st.cfg.bar.order = Island::ALL.to_vec();
        for w in [1920.0, 1366.0, 1080.0, 800.0] {
            let mut ctx = screen(w, 900.0).0;
            let v = islands(&st, &sh, &mut ctx, None);
            for must in [Island::Status, Island::Apps] {
                assert!(v.iter().any(|i| i.0 == must), "{must:?} on {w}");
            }
            let (first, last) = (v[0].1, v[v.len() - 1].1);
            assert!(first.x >= MARGIN && (w - side_gap(&st, ctx) - last.right()).abs() <= 1.0, "{first:?} {last:?} on {w}");
            assert!(v.windows(2).all(|p| p[0].1.right() + GAP <= p[1].1.x));
        }
    }
    #[test]
    fn even_the_largest_start_and_tray_buttons_fit_the_available_row() {
        let sh = shared();
        let (mut ctx, mut st) = screen(320.0, 780.0);
        st.cfg.bar.slot = 48;
        st.cfg.bar.icon_size = 32.0;
        st.cfg.bar.hover_zoom = 20;
        st.cfg.bar.magnify = true;
        st.cfg.bar.side_gap = 32;
        st.cfg.bar.show_language = true;
        st.cfg.bar.show_volume = true;
        st.input_language.1 = "ENG".into();
        st.battery = Some(smooth_platform::power::Battery { plugged: true, charging: false, saver: false, minutes: None, percent: 100 });
        st.promoted = (0..5).map(|id| format!("p{id}")).collect();
        st.tasks = (0..12).map(|i| smooth_core::tasks::Task { id: format!("item{i}"), windows: vec![], pinned: true }).collect();
        for width in [320., 328., 352., 360., 384., 400., 410., 440., 480., 560., 600., 720., 870., 1024., 1280., 1706.667] {
            ctx.w = width;
            for strip in [None, Some(28.0), Some(40.0)] {
                ctx.strip = strip;
                for format in [smooth_core::config::Clock::H12, smooth_core::config::Clock::H24] {
                    st.cfg.general.clock = format;
                    for hour in [8, 11, 12, 16, 20] {
                        st.now = st.today().at(hour * 60 + 59);
                        let row = islands(&st, &sh, &mut ctx, None);
                        let expected = bar::size(&st, &sh, ctx, Island::Status);
                        let status = row.iter().find(|p| p.0 == Island::Status).unwrap().1;
                        assert!(expected.0 <= status.w + 0.1, "{width} {strip:?} {format:?} {hour}: {expected:?} vs {status:?}");
                        assert!(row.windows(2).all(|p| p[0].1.right() + GAP <= p[1].1.x + 0.01));
                    }
                }
            }
        }
    }

    #[test]
    fn apps_and_status_keep_their_anchors_across_widths_and_dpi() {
        let sh = shared();
        for screen_px in [800, 1280, 1366, 1920, 2560, 3840] {
            for scale in [1.0, 1.25, 1.5, 2.0] {
                let w = screen_px as f32 / scale;
                let (mut ctx, mut st) = screen(w, 768.0);
                for count in [0, 1, 6, 13, 48] {
                    st.tasks = (0..count).map(|n| smooth_core::tasks::Task { id: format!("app{n}"), windows: vec![], pinned: true }).collect();
                    let v = islands(&st, &sh, &mut ctx, None);
                    let apps = v.iter().find(|p| p.0 == Island::Apps).unwrap().1;
                    let status = v.last().unwrap();
                    assert_eq!(status.0, Island::Status);
                    assert!((w - status.1.right() - side_gap(&st, ctx)).abs() < 0.01);
                    assert!(v.iter().all(|(i, r)| *i != Island::Pill && r.cy() == apps.cy() && r.x >= MARGIN));
                    assert!(v.windows(2).all(|p| p[0].1.right() + GAP <= p[1].1.x + 0.01), "{w} {count} {v:?}");
                    if w >= 600.0 {
                        assert!((apps.cx() - w / 2.0).abs() <= 0.51, "{w} {count} {v:?}");
                    }
                    assert_eq!(apps.w, bar::dock_span(bar::H, &st.cfg.bar) + st.cfg.bar.slot_width() * (ctx.apps + usize::from(ctx.apps < count)) as f32);
                }
            }
        }
    }

    #[test]
    fn display_scale_preserves_normal_desktops_and_bounds_small_viewports() {
        for (w, h) in [(320, 440), (640, 480), (800, 600), (1024, 728), (1366, 728), (1080, 1920), (1280, 720), (2560, 1600), (3840, 2160), (7680, 4320)] {
            for zoom in [0.8, 1.0, 1.25, 1.5, 1.75, 2., 2.5, 3., 4., 5.] {
                let scale = display_scale(zoom, w, h);
                assert!(scale <= zoom && scale >= 0.5);
                assert!(w as f32 / scale >= 319.99 && h as f32 / scale >= 439.99);
                if w as f32 / zoom >= 320. && h as f32 / zoom >= 440. {
                    assert_eq!(scale, zoom);
                }
            }
        }
        for invalid in [0., -1., f32::NAN, f32::INFINITY] {
            assert_eq!(display_scale(invalid, 1920, 1080), 1.);
            assert_eq!(fit_scale(1.5, Some(invalid)), (1.5, None));
        }
        assert_eq!(fit_scale(1.5, Some(2.)), (1.5, None));
    }
    #[test]
    fn short_windows_strips_keep_usable_buttons_below_maximised_windows() {
        for scale in [1.0, 1.25, 1.5, 2.0, 2.5] {
            assert_eq!(fit_scale(scale, None), (scale, None));
            for pixels in [16.0, 27.0, 36.0, 40.0, 48.0, 60.0, 96.0] {
                let (factor, strip) = fit_scale(scale, Some(pixels));
                assert!(factor <= scale && factor > 0.0);
                assert!(strip.unwrap() >= 27.999);
                assert!((strip.unwrap() * factor - pixels).abs() < 0.01);
            }
        }
        let (mut ctx, _) = screen(1706.667, 1066.667);
        ctx.strip = Some(40.0);
        let mut st = screen(1706.667, 1066.667).1;
        assert_eq!(requested_height(&st.cfg.bar, 1.5), 0);
        st.cfg.bar.hide = smooth_core::config::Hide::Never;
        assert_eq!(bar_metrics(&st, ctx), (32.0, 4.0));
        assert_eq!(requested_height(&st.cfg.bar, 1.5), 87);
        ctx.strip = Some(58.0);
        assert_eq!(bar_metrics(&st, ctx), (42.0, 8.0));
        st.cfg.bar.window_gap = 0;
        assert_eq!(requested_height(&st.cfg.bar, 1.5), 0);
        st.cfg.bar.window_gap = 12;
        st.cfg.bar.fitted(false);
        assert_eq!(requested_height(&st.cfg.bar, 1.5), 0);
        st.cfg.bar.floating();
        assert_eq!(requested_height(&st.cfg.bar, 1.5), 0);
        st.cfg.bar.fitted(true);
        st.cfg.bar.hide = smooth_core::config::Hide::Covered;
        assert_eq!(requested_height(&st.cfg.bar, 1.5), 0);
    }

    #[test]
    fn tooltips_use_the_icon_centre_and_a_common_vertical_gap() {
        let (mut ctx, mut st) = screen(1706.667, 1066.667);
        ctx.strip = Some(58.0);
        for edge in [Edge::Top, Edge::Bottom] {
            st.cfg.bar.edge = edge;
            let y = if edge == Edge::Top { 8.0 } else { ctx.h - 50.0 };
            for height in [17.0, 28.0, 30.0, 35.0, 42.0] {
                let key = rect(761.0, y + 21.0 - height / 2.0, 31.0, height);
                let tip = tooltip(&st, ctx, key, (111.0, 30.0));
                assert!((tip.cx() - key.cx()).abs() < 0.01);
                let separation = if edge == Edge::Top { tip.y - y - 42.0 } else { y - tip.bottom() };
                assert!((separation - GAP).abs() < 0.01);
                for x in [0.0, ctx.w - key.w] {
                    let placed = tooltip(&st, ctx, rect(x, key.y, key.w, height), (430.0, 30.0));
                    assert!(placed.x >= MARGIN && placed.right() <= ctx.w - MARGIN + 0.01);
                }
            }
        }
    }

    #[test]
    fn outer_margins_and_start_are_symmetric_in_both_modes() {
        let sh = shared();
        for width in [540.0, 1280.0, 1706.667] {
            let (mut ctx, mut st) = screen(width, 900.0);
            st.cfg.bar.order = vec![Island::Cpu, Island::Apps, Island::Status];
            for strip in [None, Some(28.0), Some(40.0), Some(32.0), Some(46.0), Some(58.0), Some(66.0)] {
                ctx.strip = strip;
                let (height, gap) = bar_metrics(&st, ctx);
                for edge in [Edge::Bottom, Edge::Top] {
                    st.cfg.bar.edge = edge;
                    let row = islands(&st, &sh, &mut ctx, None);
                    let status = row.last().unwrap().1;
                    assert!((width - status.right() - side_gap(&st, ctx)).abs() < 0.01);
                    if let Some((_, cpu)) = row.iter().find(|p| p.0 == Island::Cpu) {
                        assert_eq!(cpu.x, side_gap(&st, ctx));
                    }
                    assert!((if edge == Edge::Bottom { ctx.h - status.bottom() } else { status.y } - gap).abs() < 0.01);
                    assert_eq!(status.h, height);
                    for size in [(640.0, 615.0), (800.0, 478.0)] {
                        let grown = islands(&st, &sh, &mut ctx, Some((Island::Apps, size)));
                        let menu = grown.iter().find(|p| p.0 == Island::Apps).unwrap().1;
                        assert!((menu.cx() - width * 0.5).abs() < 0.01);
                        assert!((popover(&st, ctx, None, size).cx() - width * 0.5).abs() < 0.01);
                    }
                }
            }
        }
    }

    #[test]
    fn reserved_row_is_below_maximised_windows_and_buttons_never_overlap() {
        let sh = shared();
        let (mut ctx, mut st) = screen(1706.667, 1066.667);
        st.tasks = (0..32).map(|i| smooth_core::tasks::Task { id: format!("item{i}"), windows: vec![], pinned: true }).collect();
        for size in [0.88, 1.0, 1.14, 1.3] {
            for width in [38, 42, 48] {
                st.cfg.bar.slot = width;
                st.cfg.bar.magnify = true;
                st.cfg.bar.icon_size = 32.0;
                ctx.strip = Some(40.0 / size);
                let items = islands(&st, &sh, &mut ctx, None);
                let apps = items.iter().find(|i| i.0 == Island::Apps).unwrap().1;
                assert!((apps.cx() - ctx.w / 2.0).abs() <= 0.51);
                assert!(items.iter().all(|(_, r)| r.y >= ctx.h - ctx.strip.unwrap() && r.bottom() <= ctx.h && r.cy() == apps.cy()));
                assert!(items.windows(2).all(|p| p[0].1.right() + GAP <= p[1].1.x + 0.01));
                assert!(popover(&st, ctx, None, (640.0, 640.0)).bottom() < apps.y);
            }
        }
        ctx.strip = None;
        assert_eq!(bar_metrics(&st, ctx), (bar::H, f32::from(st.cfg.bar.edge_gap)));
    }

    #[test]
    fn editor_stays_clear_of_both_edges_while_adjusting_the_gap() {
        let sh = shared();
        for height in [440.0, 550.0, 768.0, 1066.667] {
            let (mut ctx, mut st) = screen(1200.0, height);
            let size = (880.0, (height - 90.0).min(646.0));
            for edge in [Edge::Top, Edge::Bottom] {
                st.cfg.bar.edge = edge;
                let sheet = settings(&st, ctx, size);
                assert!(sheet.y >= MARGIN && sheet.bottom() <= ctx.h - MARGIN);
                for gap in [8, 12, 16, 24, 32] {
                    st.cfg.bar.edge_gap = gap;
                    assert_eq!(settings(&st, ctx, size), sheet);
                    for (_, r) in islands(&st, &sh, &mut ctx, None) {
                        assert!(r.bottom() + MARGIN <= sheet.y || sheet.bottom() + MARGIN <= r.y);
                    }
                }
            }
        }
    }

    #[test]
    fn panels_and_menus_stay_on_the_screen() {
        let (ctx, st) = screen(1366.0, 768.0);
        for x in [0.0, 700.0, 1366.0] {
            let r = above(&st, ctx, rect(x, 720.0, 40.0, 40.0), (400.0, 600.0), 10.0);
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.y >= MARGIN && r.bottom() < 720.0);
            let r = at(&st, ctx, x, 767.0, (200.0, 300.0));
            assert!(r.x >= MARGIN && r.right() <= ctx.w - MARGIN && r.bottom() <= ctx.h);
        }
    }
}
