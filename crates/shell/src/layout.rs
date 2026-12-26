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

/// A Windows taskbar is usually shorter than the floating preview. Preserve
/// the configured DPI of popups and text, and fit only the resting row.
pub fn bar_metrics(ctx: Ctx) -> (f32, f32) {
    let Some(strip) = ctx.strip else { return (bar::H, MARGIN) };
    // Keep an equal visible gap on the four outer edges even on short taskbars.
    let height = (strip - 8.0).clamp(28.0, bar::H).min(strip);
    (height, ((strip - height) / 2.0).clamp(0.0, MARGIN))
}

/// On unusually small taskbars the requested scale can leave less room
/// than our minimum button height. Bound it before computing any positions.
pub fn fit_scale(preferred: f32, free_px: Option<f32>) -> (f32, Option<f32>) {
    let Some(px) = free_px else { return (preferred, None) };
    let scale = preferred.min(px / 28.0);
    (scale, Some(px / scale))
}

fn tallest(st: &State, ctx: Ctx) -> f32 {
    let (h, gap) = bar_metrics(ctx);
    gap + if bar::pill_height(st) > bar::H { bar::pill_height(st) } else { h }
}

/// Keep Start and its apps centred on the display, independently of the clock,
/// media title or performance indicators. Reserve equal space on both sides.
pub fn islands(st: &State, sh: &Shared, ctx: &mut Ctx, grown: Option<(Island, (f32, f32))>) -> Vec<(Island, Rect)> {
    use Island::*;
    let mut left = Vec::new();
    let mut right = Vec::new();
    let mut status = Item { kind: Status, w: bar::size(st, sh, *ctx, Status).0 };
    for &kind in &st.cfg.bar.order {
        if matches!(kind, Apps | Status) || kind == Pill && st.pill() == crate::state::Pill::Idle && !matches!(grown, Some((Pill, _))) {
            continue;
        }
        let item = Item { kind, w: bar::size(st, sh, *ctx, kind).0 };
        if item.w > 0.0 {
            if kind == Tray {
                right.push(item);
            } else {
                left.push(item);
            }
        }
    }
    let count = st.tasks_on(ctx.monitor).len();
    let (height, margin) = bar_metrics(*ctx);
    let start = height;
    let usable = (ctx.w - margin * 2.0).max(0.0);
    let extent = |items: &[Item<Island>]| items.iter().map(|p| p.w + GAP).sum::<f32>();
    // Leave room for Start and the overflow button even on a narrow portrait display.
    let minimum = start + if count > 0 { st.cfg.bar.slot_width() } else { 0.0 };
    status.w = status.w.min((usable - minimum - GAP).max(1.0));
    right.push(status);
    let room = loop {
        let (l, r) = (extent(&left), extent(&right));
        let symmetric = usable - 2.0 * l.max(r);
        let target = start + st.cfg.bar.slot_width() * count.min(7) as f32;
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
    let app_w = bar::size(st, sh, *ctx, Apps).0;
    let lo = margin + extent(&left);
    let hi = ctx.w - margin - extent(&right) - app_w;
    let app_x = ((ctx.w - app_w) * 0.5).clamp(lo, hi.max(lo));
    let mut placed = Vec::with_capacity(left.len() + right.len() + 1);
    let mut x = margin;
    for item in left {
        placed.push(Placed { kind: item.kind, x, w: item.w });
        x += item.w + GAP;
    }
    placed.push(Placed { kind: Apps, x: app_x, w: app_w });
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
                Some((i, s)) if i == p.kind => s.1.min(ctx.h - 2.0 * margin),
                _ if p.kind == Pill && bar::pill_height(st) > bar::H => bar::pill_height(st),
                _ => height,
            };
            (p.kind, rect(p.x, if bottom { ctx.h - margin - h } else { margin }, p.w, h))
        })
        .collect()
}

fn popup_inset(st: &State, ctx: Ctx) -> f32 {
    tallest(st, ctx) + if st.cfg.bar.magnify { 16.0 } else { 10.0 }
}

/// Use the same height budget for Start's grid and its final surface.
pub fn panel_height(st: &State, ctx: Ctx) -> f32 {
    let reserved = if st.cfg.bar.floating_panels { popup_inset(st, ctx) + MARGIN } else { bar_metrics(ctx).1 * 2.0 };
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
/// A menu at a point: beside the pointer, or next to the bar, never off the screen.
pub fn at(st: &State, ctx: Ctx, x: f32, y: f32, s: (f32, f32)) -> Rect {
    let bottom = st.cfg.bar.edge == Edge::Bottom;
    if if bottom { y > ctx.h - STRIP } else { y < STRIP } {
        return above(st, ctx, rect(x, if bottom { ctx.h - STRIP } else { STRIP }, 0.0, 0.0), s, 4.0);
    }
    let top = if y + s.1 > ctx.h - MARGIN { y - s.1 } else { y };
    rect(x.clamp(MARGIN, (ctx.w - s.0 - MARGIN).max(MARGIN)), top.clamp(MARGIN, (ctx.h - s.1 - MARGIN).max(MARGIN)), s.0, s.1)
}
pub fn middle(ctx: Ctx, s: (f32, f32)) -> Rect {
    rect(((ctx.w - s.0) / 2.0).round(), ((ctx.h - s.1) / 2.0 - 12.0).max(MARGIN).round(), s.0, s.1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_compose::Gfx;
    fn screen(w: f32, h: f32) -> (Ctx, State) {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, polish: false, accent: None };
        (Ctx { strip: None, apps: 0, monitor: 0, w, h }, State::new(Default::default(), look))
    }
    fn shared() -> Shared {
        Gfx::fonts().unwrap()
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
            assert_eq!(r.bottom(), ctx.h - MARGIN - bar::PILL_H - 10.0);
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
            assert!(first.x >= MARGIN && (w - MARGIN - last.right()).abs() <= 1.0, "{first:?} {last:?} on {w}");
            assert!(v.windows(2).all(|p| p[0].1.right() + GAP <= p[1].1.x));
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
                    assert!((w - status.1.right() - MARGIN).abs() < 0.01);
                    assert!(v.iter().all(|(i, r)| *i != Island::Pill && r.cy() == apps.cy() && r.x >= MARGIN));
                    assert!(v.windows(2).all(|p| p[0].1.right() + GAP <= p[1].1.x + 0.01), "{w} {count} {v:?}");
                    if w >= 600.0 {
                        assert!((apps.cx() - w / 2.0).abs() <= 0.51, "{w} {count} {v:?}");
                    }
                    assert_eq!(apps.w, bar::H + st.cfg.bar.slot_width() * (ctx.apps + usize::from(ctx.apps < count)) as f32);
                }
            }
        }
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
        assert_eq!(bar_metrics(ctx), (32.0, 4.0));
    }

    #[test]
    fn outer_margins_and_start_are_symmetric_in_both_modes() {
        let sh = shared();
        for width in [540.0, 1280.0, 1706.667] {
            let (mut ctx, mut st) = screen(width, 900.0);
            st.cfg.bar.order = vec![Island::Cpu, Island::Apps, Island::Status];
            for strip in [None, Some(28.0), Some(40.0), Some(32.0), Some(46.0), Some(58.0)] {
                ctx.strip = strip;
                let (height, gap) = bar_metrics(ctx);
                for edge in [Edge::Bottom, Edge::Top] {
                    st.cfg.bar.edge = edge;
                    let row = islands(&st, &sh, &mut ctx, None);
                    let status = row.last().unwrap().1;
                    assert!((width - status.right() - gap).abs() < 0.01);
                    if let Some((_, cpu)) = row.iter().find(|p| p.0 == Island::Cpu) {
                        assert_eq!(cpu.x, gap);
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
        assert_eq!(bar_metrics(ctx), (bar::H, MARGIN));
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
