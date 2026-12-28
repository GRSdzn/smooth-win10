//! The preview and every "will fit" answer use the live monitor and real layout.
use super::*;
use crate::layout;
use smooth_compose::painter::Shared;

pub(crate) fn glyph(i: Island) -> char {
    match i {
        Island::Cpu => g::CPU,
        Island::Disk => g::DISK,
        Island::Network => g::GLOBE,
        Island::Github => g::CODE,
        Island::Wallpaper => g::PICTURE,
        _ => g::SPEED,
    }
}

fn widgets(order: &[Island]) -> Vec<Island> {
    order.iter().copied().filter(|i| Bar::WIDGETS.contains(i)).collect()
}

fn visible(placed: &[(Island, Rect)], i: Island) -> bool {
    placed.iter().any(|(kind, _)| *kind == i)
}

fn fits(st: &State, sh: &Shared, mut ctx: Ctx, item: Island, first: bool, measurements: &mut layout::Measurements) -> bool {
    let mut order = st.editor_order(ctx.monitor).into_owned();
    if !order.contains(&item) {
        order.push(item);
    }
    if first {
        Bar::move_widget_in(&mut order, item, 0);
    }
    visible(&layout::islands_for(st, sh, &mut ctx, None, &order, measurements), item)
}

/// Widths and gaps use display units. Enlarge the vertical dimension of the
/// miniature so that an individual app is still recognizable on wide screens.
pub(super) fn preview(ui: &mut Ui, card: Rect) {
    let (st, c) = (ui.st, ui.c);
    let mut ctx = ui.ctx;
    let order = st.editor_order(ctx.monitor);
    let mut sizes = layout::Measurements::new(st, ctx);
    let placed = layout::islands_for(st, ui.p.shared(), &mut ctx, None, &order, &mut sizes);
    let enabled = widgets(&order);
    let shown = enabled.iter().filter(|i| visible(&placed, **i)).count();
    let hidden = enabled.len() - shown;
    let tasks = st.tasks_on(ctx.monitor);
    let (height, gap) = layout::bar_metrics(st, ctx);
    let mut a = card.inset(14.0, 8.0);
    ui.p.fill(card, 16.0, c.card);
    let mut head = a.cut_top(23.0);
    let summary = if hidden != 0 {
        format!("{} · {hidden}", tr("Out of space"))
    } else {
        format!("{} · {}", tr("Apps"), if ctx.apps < tasks.len() { format!("{}/{}", ctx.apps, tasks.len()) } else { tasks.len().to_string() })
    };
    let width = (ui.p.measure(&summary, 12.5, 600) + 4.0).min(head.w * 0.52);
    ui.right(&summary, head.cut_right(width), 12.5, 600, if hidden > 0 { c.warn } else { c.dim });
    ui.text(&format!("{}   {shown}/{}", tr("Widgets on this screen"), enabled.len()), head, 13.0, 600, c.text);
    a.cut_top(4.0);
    ui.p.fill(a, 10.0, c.well);
    let k = a.w / ctx.w.max(1.0);
    let h = (height * 2.0 / 3.0).round();
    let inset = (gap * 0.67).min(a.h - h - 2.0).max(2.0);
    let y = if st.cfg.bar.edge == Edge::Bottom { a.bottom() - h - inset } else { a.y + inset };
    if ctx.strip.is_some() && st.cfg.bar.edge == Edge::Bottom {
        let edge = y - inset;
        if edge > a.y + 2.0 {
            ui.p.fill(rect(a.x + 1.0, a.y + 1.0, a.w - 2.0, edge - a.y - 1.0), 5.0, c.card);
            ui.p.fill(rect(a.x + 4.0, edge - 1.0, a.w - 8.0, 1.0), 0.5, c.line);
        }
    }

    for (i, q) in placed {
        let r = rect(a.x + q.x * k, y, (q.w * k).max(1.0), h);
        let radius = (r.w.min(r.h) / 2.0).min(st.cfg.bar.radius(height) * h / height);
        let num = enabled.iter().position(|v| *v == i);
        ui.p.fill(r, radius, if num.is_some() { c.accent.alpha(if c.dark { 0.24 } else { 0.20 }) } else { c.raised });
        if st.widget_drag.is_some_and(|(item, _)| item == i) {
            ui.p.stroke(r.inset(0.7, 0.7), (radius - 0.7).max(0.0), 1.4, c.accent);
        }
        if let Some(n) = num {
            if r.w >= 10.0 {
                let mut label = r;
                if r.w >= 35.0 {
                    label = r.center(30.0, h);
                    ui.p.icon(glyph(i), label.cut_left(16.0), 11.5, c.text);
                }
                ui.center(&(n + 1).to_string(), label, 11.0, 600, c.text);
            }
            continue;
        }
        match i {
            Island::Apps => {
                let scale = st.cfg.bar.slot_width() * k;
                let start = crate::views::bar::dock_span(height, &st.cfg.bar) * 0.5 * k;
                let size = (scale * 0.78).min(h - 6.0).min(18.0).min(start * 1.7);
                let cell = |n: usize| rect(r.x + start + scale * n as f32 - size / 2.0, r.cy() - size / 2.0, size, size);
                mark(ui, cell(0));
                for (n, t) in tasks.iter().take(ctx.apps).enumerate() {
                    ui.picture(&IconRef::App(t.id.clone()), cell(n + 1));
                }
                if ctx.apps < tasks.len() {
                    ui.p.icon(g::MORE, cell(ctx.apps + 1), size.min(12.0), c.text);
                }
            }
            Island::Status => {
                let time = st.clock(smooth_core::date::minutes(st.now));
                let mut right = r.inset(5.0, 0.0);
                if right.w >= ui.p.measure(&time, 11.0, 600) + 3.0 {
                    let clock = right.cut_right(ui.p.measure(&time, 11.0, 600) + 2.0);
                    ui.right(&time, clock, 11.0, 600, c.text);
                }
                if right.w > 18.0 {
                    ui.p.icon(g::VOLUME[2], right.cut_right(16.0), 11.0, c.dim);
                }
                if right.w > 14.0 {
                    ui.p.icon(g::WIFI[4], right.cut_right(14.0), 11.0, c.dim);
                }
            }
            _ if r.w >= 14.0 => ui.p.icon(g::MORE, r, 12.0, c.dim),
            _ => {}
        }
    }
}

fn action(key: Option<&str>, i: Island, index: usize) -> Act {
    let key = key.map(str::to_owned);
    Act::Set(Rc::new(move |cfg| {
        cfg.bar.show_on(key.as_deref(), i, true);
        cfg.bar.move_on(key.as_deref(), i, index);
    }))
}

pub(super) fn rows(l: &mut List) {
    let st = l.ui.st;
    let bar = &st.cfg.bar;
    l.pick(
        tr("Bar style"),
        "",
        &[
            (tr("Automatic"), bar.fit_taskbar && bar.float_on_desktop, Rc::new(|c| c.bar.fitted(true))),
            (tr("Floating"), !bar.fit_taskbar, Rc::new(|c| c.bar.floating())),
            (tr("Compact bar"), bar.compact(), Rc::new(|c| c.bar.fitted(false))),
        ],
    );
    if bar.compact() {
        l.note(tr("A shorter bar with a small fixed gap. Choose Floating for more space."));
    } else {
        l.pick(if bar.fit_taskbar && bar.hide == Hide::Never { tr("Desktop gap") } else { tr("Edge gap") }, "", picks!(bar.edge_gap, bar.edge_gap; "8"=>8,"12"=>12,"16"=>16,"24"=>24,"32"=>32));
        if bar.fit_taskbar && bar.hide == Hide::Never {
            l.note(tr("When replacing Windows, the bar floats on the desktop and fits below windows."));
        }
    }
    l.pick(tr("Hide by itself"), "", picks!(bar.hide, bar.hide; tr("Never") => Hide::Never, tr("When in the way") => Hide::Covered, tr("Always") => Hide::Always));
    if bar.hide != Hide::Never {
        l.note(&format!("{}. {}", tr("Hold at the edge to reveal"), tr("In replacement mode, maximized windows reach the bottom edge.")));
    } else if !bar.fit_taskbar {
        l.note(tr("Choose Automatic to keep the bottom of windows visible."));
    }
    if let Some(key) = st.display_keys.get(&l.ui.ctx.monitor) {
        let local = bar.display_layouts.contains_key(key);
        if local || bar.display_layouts.len() < Bar::MAX_LAYOUTS {
            let display = key.clone();
            let hint = if local { tr("Turn off to return to the shared layout. Undo restores this one.") } else { tr("Choose widgets, their order and compact size independently on this screen.") };
            l.switch(tr("Separate widgets on this display"), hint, local, Act::Set(Rc::new(move |cfg| cfg.bar.own_layout(&display, !local))));
        }
    }
    let (heading, step) = widget_metrics(l.a.w);
    if let Some(index) = l.catalog.as_mut() {
        let active = widgets(&st.editor_order(l.ui.ctx.monitor));
        let others = Bar::WIDGETS.into_iter().filter(|i| !active.contains(i));
        index.add(l.a.y, tr("Compact widgets"), "", false);
        for (n, item) in active.iter().copied().chain(others).enumerate() {
            index.add(l.a.y + heading + step * n as f32, island_name(item), tr("Widgets"), false);
        }
    }
    let title = l.a.cut_top(heading).inset(5.0, 0.0);
    if !l.needed(rect(title.x, title.y, title.w, heading + step * Bar::WIDGETS.len() as f32)) {
        l.a.cut_top(step * Bar::WIDGETS.len() as f32);
    } else {
        widget_rows(l, title);
    }
    l.a.cut_top(8.0);
    l.note(tr("Higher items appear farther left. Move a hidden item up or use compact widgets. Apps and the clock stay in place."));
}

fn widget_metrics(width: f32) -> (f32, f32) {
    let heading = if width < 426.0 { 66.0 } else { 34.0 };
    (heading, if width < 352.0 { 72.0 } else { 40.0 })
}
fn widget_rows(l: &mut List, mut title: Rect) {
    let st = l.ui.st;
    let bar = &st.cfg.bar;
    let mut ctx = l.ui.ctx;
    let key = st.layout_key(ctx.monitor);
    let compact_widgets = bar.compact_on(key);
    let order = st.editor_order(ctx.monitor);
    let enabled = widgets(&order);
    let sh = l.ui.p.shared();
    let mut measurements = layout::Measurements::new(st, ctx);
    let current = layout::islands_for(st, sh, &mut ctx, None, &order, &mut measurements);
    let label = tr("Compact widgets");
    let mut caption = label.to_string();
    let shown = enabled.iter().filter(|i| visible(&current, **i)).count();
    if !compact_widgets && shown < enabled.len() {
        let compact = measurements.narrow(st, sh, ctx);
        let count = enabled.iter().filter(|i| visible(&compact, **i)).count();
        if count > shown {
            caption = format!("{label}  →  {count}/{}", enabled.len());
        }
    }
    let control = if title.h > 40.0 { title.cut_bottom(34.0) } else { title.cut_right((l.ui.p.measure(&caption, 12.5, 600) + 58.0).min(title.w * 0.59)) };
    let heading = if st.widget_drag.is_some() {
        tr("Release to move · Esc to cancel")
    } else if enabled.len() > 1 {
        tr("Drag the handles to reorder")
    } else {
        tr("Left widgets in display order")
    };
    l.ui.text(heading, title, 12.5, 600, l.ui.c.dim);
    l.ui.text(&caption, rect(control.x, control.y, control.w - 49.0, control.h), 12.5, 600, l.ui.c.text);
    let display = key.map(str::to_owned);
    l.ui.toggle(control, 0.0, 9.0, compact_widgets, label, Act::Set(Rc::new(move |c| c.bar.compact_on_set(display.as_deref(), !compact_widgets))));
    if caption != label {
        l.ui.out.spots.last_mut().unwrap().detail = caption;
    }
    let disabled = Bar::WIDGETS.into_iter().filter(|i| !enabled.contains(i));
    for (n, i) in enabled.iter().copied().chain(disabled).enumerate() {
        let row = l.a.cut_top(widget_metrics(l.a.w).1).inset(0.0, 2.0);
        if !l.needed(row) {
            continue;
        }
        let on = n < enabled.len();
        let show = if on { visible(&current, i) } else { fits(st, sh, ctx, i, false, &mut measurements) };
        let name = island_name(i);
        let label = match (on, show) {
            (true, true) => tr("Visible here"),
            (true, false) => tr("In panel menu"),
            (false, true) => tr("Will fit"),
            (false, false) => tr("Will not fit"),
        };
        let ui = &mut l.ui;
        let c = ui.c;
        let grabbed = st.widget_drag.is_some_and(|(item, _)| item == i);
        ui.p.fill(
            row,
            12.0,
            if grabbed {
                c.accent.alpha(0.14)
            } else if on && !show {
                c.warn.alpha(0.13)
            } else {
                c.card
            },
        );
        if grabbed {
            ui.p.stroke(row.inset(0.8, 0.8), 11.2, 1.6, c.accent);
        }
        let compact = row.h > 48.0;
        let mut r = if compact { rect(row.x, row.y, row.w, 34.0) } else { row };
        let mut footer = rect(row.x + 10.0, row.y + 34.0, row.w - 20.0, 32.0);
        let mut toggle = r;
        r = r.inset(if compact { 9.0 } else { 12.0 }, 0.0);
        let mut controls = if compact { footer.cut_right(82.0) } else { r.cut_right(88.0) };
        if !compact {
            toggle.w = controls.x - row.x;
        }
        r.cut_right(if compact { 48.0 } else { 58.0 });
        let offer = !show && (!on || n > 0) && fits(st, sh, ctx, i, true, &mut measurements);
        let both = offer && on && row.w >= 510.0;
        let first = if both {
            toggle = toggle.cut_right(58.0);
            r.cut_right(88.0)
        } else {
            controls
        };
        let handle = if enabled.len() > 1 {
            let dots = r.cut_left(22.0);
            if on {
                let col = if grabbed { c.accent } else { c.dim };
                for dx in [-2.4, 2.4] {
                    for dy in [-5.0, 0.0, 5.0] {
                        ui.p.circle(dots.x + 5.0 + dx, dots.cy() + dy, 1.35, col);
                    }
                }
            }
            on.then_some(rect(row.x, row.y, r.x - row.x + 27.0, row.h))
        } else {
            None
        };
        let badge = r.cut_left(24.0).center(23.0, 23.0);
        if on {
            ui.p.fill(badge, 7.5, if show { c.accent.alpha(0.20) } else { c.warn.alpha(0.20) });
            ui.center(&(n + 1).to_string(), badge, 12.0, 600, if show { c.text } else { c.warn });
        } else {
            ui.p.icon(glyph(i), badge, 15.0, c.dim);
        }
        r.cut_left(10.0);
        let status = if compact {
            footer
        } else if r.w < 214.0 {
            r.cut_top(1.0);
            let name = r.cut_top(20.0);
            let status = r;
            r = name;
            status
        } else {
            r.cut_right((r.w * 0.48).min(170.0))
        };
        ui.text(name, r, 13.5, if on { 600 } else { 400 }, if on { c.text } else { c.dim });
        ui.text(label, status, 12.0, 400, if !show { c.warn } else { c.dim });
        if offer {
            let s = ui.button(first.inset(2.0, if compact { 2.0 } else { 5.0 }), None, tr("Put first"), Kind::Normal, action(key, i, 0));
            s.detail = name.into();
            s.tip = Some(format!("{} · {name}", tr("Put first")));
        }
        if on && (!offer || both) {
            for (dst, gl, desc) in [(n.checked_sub(1), g::UP, tr("Move earlier")), ((n + 1 < enabled.len()).then_some(n + 1), g::DOWN, tr("Move later"))] {
                let button = controls.cut_left(40.0).center(32.0, 32.0);
                if let Some(to) = dst {
                    let label = format!("{desc} · {name}");
                    let s = ui.icon_button(button, gl, &label, action(key, i, to));
                    s.tip = Some(label);
                }
            }
        }
        let display = key.map(str::to_owned);
        ui.toggle(toggle, 10.0, 10.0, on, name, Act::Set(Rc::new(move |c| c.bar.show_on(display.as_deref(), i, !on))));
        let spot = ui.out.spots.last_mut().unwrap();
        spot.detail = label.into();
        if let Some(grip) = handle {
            spot.widget = Some((i, grip));
            spot.tip = Some(tr("Drag the handles to reorder").into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_compose::Gfx;
    use smooth_core::tasks::Task;

    fn sample() -> State {
        let look = smooth_platform::util::SystemLook::preview(true);
        let mut st = State::new(Default::default(), look);
        st.tasks = (0..8).map(|id| Task { id: format!("app{id}"), windows: vec![], pinned: true }).collect();
        st
    }

    #[test]
    fn forecast_matches_enabling_and_moving_widgets() {
        let sh = Gfx::fonts().unwrap();
        let mut st = sample();
        for w in [600.0, 800.0, 1024.0, 1200.0, 1366.0, 1706.667, 1920.0, 2560.0, 3840.0] {
            for compact in [false, true] {
                for gap in [8, 16, 32] {
                    let mut ctx = Ctx { strip: None, apps: 0, monitor: 0, w, h: 900.0 };
                    st.cfg.bar = Bar { compact_widgets: compact, edge_gap: gap, ..Default::default() };
                    for i in Bar::WIDGETS {
                        let mut measured = layout::Measurements::new(&st, ctx);
                        let expect = fits(&st, &sh, ctx, i, false, &mut measured);
                        st.cfg.bar.widget(i, true);
                        let row = layout::islands(&st, &sh, &mut ctx, None);
                        let apps = row.iter().find(|p| p.0 == Island::Apps).unwrap().1;
                        assert_eq!(apps.w, crate::views::bar::size(&st, &sh, ctx, Island::Apps).0);
                        assert_eq!(visible(&row, i), expect, "{w}, {i:?}");
                        assert!(row.windows(2).all(|p| p[0].1.right() + layout::GAP <= p[1].1.x + 0.01));
                        let expect = fits(&st, &sh, ctx, i, true, &mut measured);
                        let original = st.cfg.bar.order.clone();
                        st.cfg.bar.move_widget(i, 0);
                        assert_eq!(visible(&layout::islands(&st, &sh, &mut ctx, None), i), expect);
                        st.cfg.bar.order = original;
                    }
                }
            }
        }
    }

    #[test]
    fn screen_layout_tracks_the_device_when_monitors_are_reordered() {
        let sh = Gfx::fonts().unwrap();
        let mut st = sample();
        let key = "1234567890abcdef";
        st.monitor = 1;
        st.display_keys.insert(1, key.into());
        st.cfg.bar.order = vec![Island::Cpu, Island::Apps, Island::Status, Island::Pill];
        st.cfg.bar.own_layout(key, true);
        st.cfg.bar.show_on(Some(key), Island::Memory, true);
        st.cfg.bar.show_on(Some(key), Island::Cpu, false);
        st.cfg.bar.compact_on_set(Some(key), true);
        for id in [1, 2] {
            if id == 2 {
                st.display_keys.remove(&1);
                st.display_keys.insert(2, key.into());
                st.monitor = 2;
            }
            for monitor in [0, 1, 2] {
                let mut ctx = Ctx { strip: None, apps: 0, monitor, w: 2560.0, h: 900.0 };
                let row = layout::islands(&st, &sh, &mut ctx, None);
                assert_eq!(visible(&row, Island::Cpu), monitor != id);
                assert_eq!(visible(&row, Island::Memory), monitor == id);
                assert_eq!(st.cfg.bar.compact_on(st.layout_key(monitor)), monitor == id);
                assert!(layout::overflow_widgets(&st, &sh, ctx).is_empty());
                if monitor == id {
                    let memory = row.iter().find(|p| p.0 == Island::Memory).unwrap().1;
                    assert_eq!(memory.w, crate::views::bar::narrow_width(&st, &sh, ctx, Island::Memory));
                }
                for w in [600.0, 1024.0, 1706.667] {
                    let mut view = Ctx { w, ..ctx };
                    let mut measured = layout::Measurements::new(&st, view);
                    let item = if monitor == id { Island::Memory } else { Island::Cpu };
                    let expect = fits(&st, &sh, view, item, false, &mut measured);
                    assert_eq!(visible(&layout::islands(&st, &sh, &mut view, None), item), expect);
                }
            }
        }
        st.cfg.bar.own_layout(key, false);
        assert_eq!(st.bar_order(2), st.bar_order(0));
    }

    #[test]
    fn compact_badge_anticipates_the_actual_layout() {
        let sh = Gfx::fonts().unwrap();
        let mut st = sample();
        for i in Bar::WIDGETS {
            st.cfg.bar.widget(i, true);
        }
        for w in [480.0, 600.0, 900.0, 1200.0, 1366.0, 1706.667, 1920.0, 2560.0] {
            for strip in [None, Some(40.0)] {
                let mut ctx = Ctx { strip, apps: 0, monitor: 0, w, h: 900.0 };
                st.cfg.bar.compact_widgets = false;
                let mut m = layout::Measurements::new(&st, ctx);
                layout::islands_for(&st, &sh, &mut ctx, None, &st.cfg.bar.order, &mut m);
                let predicted = m.narrow(&st, &sh, ctx);
                st.cfg.bar.compact_widgets = true;
                assert_eq!(predicted, layout::islands(&st, &sh, &mut ctx, None));
            }
        }
    }

    #[test]
    fn narrow_widgets_recover_space_and_small_widgets_can_use_a_remainder() {
        let sh = Gfx::fonts().unwrap();
        let mut st = sample();
        for i in Bar::WIDGETS {
            st.cfg.bar.widget(i, true);
        }
        let mut ctx = Ctx { strip: None, apps: 0, monitor: 0, w: 1706.667, h: 900.0 };
        let full = layout::islands(&st, &sh, &mut ctx, None);
        st.cfg.bar.compact_widgets = true;
        let small = layout::islands(&st, &sh, &mut ctx, None);
        assert!(small.len() > full.len());
        assert!(Bar::WIDGETS.iter().all(|i| visible(&small, *i)));
        st.cfg.bar.compact_widgets = false;
        let uses_remainder = (850..1550).step_by(10).any(|w| {
            ctx.w = w as f32;
            let row = layout::islands(&st, &sh, &mut ctx, None);
            !visible(&row, Island::Network) && visible(&row, Island::Wallpaper)
        });
        assert!(uses_remainder);
    }
}
