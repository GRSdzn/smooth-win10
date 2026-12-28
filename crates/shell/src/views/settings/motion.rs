//! Independent entry and exit settings, shared by the live bar and preview.
use super::*;

fn target(i: Option<Island>) -> &'static str {
    match i {
        None => tr("All"),
        Some(Island::Pill) => tr("Activity"),
        Some(Island::Status) => tr("Status area"),
        Some(i) => island_name(i),
    }
}

pub(super) fn choose(l: &mut List, glass: bool) {
    use Island::*;
    let selected = if glass { l.ui.st.glass_module } else { l.ui.st.motion_module };
    let modules = [None, Some(Apps), Some(Status), Some(Pill), Some(Cpu), Some(Memory), Some(Disk), Some(Network), Some(Github), Some(Wallpaper)];
    let per_row = if l.a.w >= 510.0 {
        5
    } else if l.a.w >= 350.0 {
        4
    } else if l.a.w >= 270.0 {
        3
    } else {
        2
    };
    for items in modules.chunks(per_row) {
        let r = l.a.cut_top(38.0).inset(0.0, 2.0);
        if l.needed(r) {
            let v: Vec<_> = items.iter().map(|&i| (target(i).into(), selected == i, if glass { Act::GlassModule(i) } else { Act::MotionModule(i) })).collect();
            l.ui.segments(r, &v);
        }
    }
}

fn change(item: Option<Island>, show: bool, update: impl Fn(&mut Transition) + 'static) -> Change {
    Rc::new(move |cfg| cfg.bar.edit_motion(item, |m| update(if show { &mut m.show } else { &mut m.hide })))
}

fn curve_name(curve: MotionCurve) -> &'static str {
    match curve {
        MotionCurve::Smooth => tr("Smooth"),
        MotionCurve::EaseOut => tr("Slow down"),
        MotionCurve::EaseIn => tr("Speed up"),
        MotionCurve::Linear => tr("Linear"),
    }
}

fn controls(l: &mut List, item: Option<Island>, show: bool, t: Transition) {
    let title = if show { tr("On reveal") } else { tr("On hide") };
    let modes = [("Air Focus", Entrance::AirFocus), ("Glide", Entrance::Glide), ("Glass", Entrance::Glass), ("Wave", Entrance::Wave), ("Dock", Entrance::Dock), (tr("Off"), Entrance::Off)];
    let choices: Vec<_> = modes.into_iter().map(|(name, effect)| (name, t.effect == effect, change(item, show, move |v| v.effect = effect))).collect();
    l.pick(title, "", &choices);
    if t.effect == Entrance::Off {
        return;
    }
    let curves: Vec<_> = MotionCurve::ALL.iter().map(|&curve| (curve_name(curve), curve == t.curve, change(item, show, move |v| v.curve = curve))).collect();
    l.pick(if show { tr("Reveal curve") } else { tr("Hide curve") }, "", &curves);
    let delay = if show && t.effect == Entrance::AirFocus && item != Some(Island::Apps) { tr("Extra delay, ms") } else { tr("Delay, ms") };
    for (name, values, duration) in [(tr("Duration, ms"), [140, 180, 220, 320, 440], true), (delay, [0, 50, 100, 180, 300], false)] {
        let labels = values.map(|v| v.to_string());
        let current = if duration { t.duration_ms } else { t.delay_ms };
        let choices: Vec<_> = labels
            .iter()
            .zip(values)
            .map(|(label, value)| {
                (
                    label.as_str(),
                    value == current,
                    change(item, show, move |v| {
                        if duration {
                            v.duration_ms = value;
                        } else {
                            v.delay_ms = value;
                        }
                    }),
                )
            })
            .collect();
        l.index(name, title, false);
        let slider = Slide::Timing { module: item, show, duration };
        let fraction = slider.range().fraction(f32::from(current));
        let detail = format!("{title} · {name}");
        let stacked = l.a.w < 409.0;
        let wide = l.a.w >= 553.0;
        let mut r = l.a.cut_top(if stacked { 78.0 } else { 50.0 }).inset(0.0, 3.0);
        if l.needed(r) {
            let ui = &mut l.ui;
            ui.p.fill(r, ROW_RADIUS, ui.c.card);
            r = r.inset(ROW_PAD, 0.0);
            let mut line = if stacked { r.cut_top(30.0) } else { r.cut_left(if wide { 177.0 } else { (r.w * 0.49).min(210.0) }) };
            ui.right(&current.to_string(), line.cut_right(36.0), 13.0, 600, ui.c.text);
            ui.text(name, line, 13.0, 400, ui.c.dim);
            if wide || stacked && r.w > 348.0 {
                let mode = r.cut_right(if wide { 196.0 } else { r.w * 0.51 });
                let v: Vec<_> = choices.iter().map(|(s, yes, f)| (s.to_string(), *yes, Act::Set(f.clone()))).collect();
                let start = ui.out.spots.len();
                ui.segments(mode.center(mode.w, 32.0), &v);
                ui.out.spots[start..].iter_mut().for_each(|s| s.detail = detail.clone());
            }
            ui.adjust(r.center(r.w, 30.0), fraction, &detail, slider);
        }
    }
}

/// Times on both tracks share one horizontal scale. A delayed block starts
/// farther right. For Wave the order reverses on exit.
fn timeline(l: &mut List, blocks: &[(Island, Rect)]) {
    if blocks.is_empty() {
        return;
    }
    l.section(tr("Timeline for visible modules"));
    let mut bounds = l.a.cut_top(42.0 + 30.0 * blocks.len() as f32);
    if !l.needed(bounds) {
        return;
    }
    let ui = &mut l.ui;
    let c = ui.c;
    let bar = &ui.st.cfg.bar;
    let centre = blocks.iter().any(|(i, _)| *i == Island::Apps);
    let intervals = |j: usize, i: Island| {
        let m = bar.movement(i);
        [m.show.interval(j, centre && i != Island::Apps), m.hide.interval(blocks.len() - 1 - j, false)]
    };
    let mut end = [0, 0];
    for (j, &(i, _)) in blocks.iter().enumerate() {
        for (total, (_, b)) in end.iter_mut().zip(intervals(j, i)) {
            *total = (*total).max(b);
        }
    }
    let longest = f32::from(end[0].max(end[1]).max(1));
    ui.p.fill(bounds, ROW_RADIUS, c.card);
    bounds = bounds.inset(6.0, 5.0);
    let labels = [tr("On reveal"), tr("On hide")];
    let left = (bounds.w * 0.26).min(138.0);
    let width = (bounds.w - left) / 2.0;
    let mut top = bounds.cut_top(30.0);
    ui.text(tr("Module"), top.cut_left(left).inset(8.0, 0.0), 11.5, 600, c.dim);
    for (label, total) in labels.into_iter().zip(end) {
        let s = format!("{} · {} {}", label, total, tr("ms"));
        ui.center(if ui.p.measure(&s, 11.5, 600) + 4.0 < width { &s } else { label }, top.cut_left(width), 11.5, 600, c.dim);
    }
    for (j, &(i, _)) in blocks.iter().enumerate() {
        let mut r = bounds.cut_top(30.0);
        let selected = ui.st.motion_module == Some(i);
        let text = target(Some(i));
        let times = intervals(j, i);
        let movement = bar.movement(i);
        let tracks = [movement.show, movement.hide];
        let caption = |dir: usize| {
            let t = tracks[dir];
            if t.effect == Entrance::Off {
                format!("{} · {}", labels[dir], tr("Off"))
            } else {
                format!("{} {}–{} {} · {}", labels[dir], times[dir].0, times[dir].1, tr("ms"), curve_name(t.curve))
            }
        };
        let detail = format!("{}  /  {}", caption(0), caption(1));
        let spot = ui.spot(r, text, 9.0, Act::MotionModule((!selected).then_some(i)));
        spot.role = Role::Radio(selected);
        spot.tip = Some(format!("{text} · {detail}"));
        spot.detail = detail;
        if selected {
            ui.p.fill(r, 9.0, c.raised);
        }
        ui.text(text, r.cut_left(left).inset(8.0, 0.0), 12.0, if selected { 600 } else { 400 }, c.text);
        for (dir, (from, to)) in times.into_iter().enumerate() {
            let lane = r.cut_left(width).inset(8.0, 0.0);
            let line = lane.center(lane.w, 16.0);
            if !ui.p.sees(line) {
                continue;
            }
            ui.p.fill(line, 4.0, c.text.alpha(0.055));
            if to > from {
                let dx = line.w / longest;
                let active = rect(line.x + dx * f32::from(from), line.y, dx * f32::from(to - from), line.h);
                let ink = if selected || ui.st.motion_module.is_none() { c.accent } else { c.dim };
                let (y1, y2) = tracks[dir].curve.controls();
                let values = if dir == 0 { [0., y1, y2, 1.] } else { [1., 1. - y1, 1. - y2, 0.] };
                ui.p.fill(active, 4.0, ink.alpha(0.13));
                ui.p.bezier(active.inset(0., 2.0), values, 1.65, ink);
            } else {
                ui.p.fill(line.center(10., 1.5), 0.75, c.dim);
            }
        }
    }
}

pub(super) fn edge(l: &mut List) {
    let b = &l.ui.st.cfg.bar;
    l.section(tr("Screen edge"));
    l.pick(tr("Reveal delay, ms"), "", picks!(b.edge_dwell_ms, bar.edge_dwell_ms; tr("Auto") => None, "0" => Some(0), "100" => Some(100), "200" => Some(200), "350" => Some(350)));
    if b.edge_dwell_ms.is_none() {
        l.note(tr("Auto reveals Air Focus immediately at the edge and waits 95 ms nearby."));
    }
    l.pick(tr("Hide after leaving, ms"), "", picks!(b.leave_delay_ms, bar.leave_delay_ms; "0" => 0, "250" => 250, "450" => 450, "750" => 750, "1200" => 1200));
    l.pick(tr("Edge depth, px"), "", picks!(b.edge_depth, bar.edge_depth; "1" => 1, "2" => 2, "4" => 4, "6" => 6, "8" => 8));
}

/// Keep preview available when the timing controls are below the fold.
pub(super) fn preview(ui: &mut Ui, head: &mut Rect) {
    let st = ui.st;
    if !st.animates() {
        return;
    }
    let mut ctx = ui.ctx;
    let visible = crate::layout::islands(st, ui.p.shared(), &mut ctx, None);
    if !visible.iter().any(|&(i, _)| st.preview_motion_for(i)) {
        return;
    }
    let label = tr("Preview motion");
    let name = st.motion_module.map_or(tr("All modules"), |i| target(Some(i)));
    let width = ui.p.measure(label, 12.5, 600) + 52.0;
    let spot = if head.w > width + 210.0 {
        let r = head.cut_right(width + 8.0);
        ui.button(r.center(width, 32.0), Some(g::PLAY), label, Kind::Normal, Act::PreviewMotion)
    } else {
        ui.icon_button(head.cut_right(36.0).center(32.0, 32.0), g::PLAY, label, Act::PreviewMotion)
    };
    spot.tip = Some(format!("{label} · {name} · Ctrl+Enter"));
    spot.detail = format!("{name} · Ctrl+Enter");
}

pub(super) fn rows(l: &mut List) {
    let st = l.ui.st;
    let bar = &st.cfg.bar;
    let selected = st.motion_module;
    let module = selected.map_or(bar.motion, |i| bar.movement(i));
    let name = selected.map_or(tr("All modules"), |i| target(Some(i)));
    let key = st.layout_key(l.ui.ctx.monitor).map(str::to_owned);
    let visible = selected.is_none_or(|i| bar.enabled_on(key.as_deref(), i));
    let mut ctx = l.ui.ctx;
    let mut blocks = crate::layout::islands(st, l.ui.p.shared(), &mut ctx, None);
    blocks.sort_by(|a, b| a.1.x.total_cmp(&b.1.x));
    let present = selected.is_none_or(|i| blocks.iter().any(|e| e.0 == i));
    l.section(tr("Module transitions"));
    choose(l, false);
    if let Some(i) = selected {
        let hint = if matches!(i, Island::Apps | Island::Status) {
            tr("One of Apps or Clock stays available for opening settings.")
        } else if visible && !present {
            tr("The module will appear when it has content and enough room.")
        } else {
            ""
        };
        l.switch(tr("Show this island"), hint, visible, Act::Set(Rc::new(move |cfg| cfg.bar.show_on(key.as_deref(), i, !visible))));
    } else {
        l.note(tr("Adjust one module or use All to change a setting everywhere."));
    }
    if !st.cfg.look.animations {
        return;
    }
    controls(l, selected, true, module.show);
    l.a.cut_top(5.0);
    controls(l, selected, false, module.hide);
    l.note(tr("Arrow keys adjust timing by 10 ms. Hold Shift for 1 ms steps."));
    timeline(l, &blocks);
    l.note(tr("Air Focus brings the centre back first. Side modules follow after 70 ms."));
    l.note(tr("Glide slides in, Glass comes into focus, Wave staggers modules, Dock moves them together."));
    if let Some(i) = selected {
        if bar.module_motion.contains_key(&i) {
            l.button(
                tr("Use these transitions for every module"),
                name,
                tr("Apply to all"),
                Act::Set(Rc::new(move |cfg| {
                    cfg.bar.motion = cfg.bar.movement(i);
                    cfg.bar.module_motion.clear();
                })),
            );
            l.button(
                name,
                "",
                tr("Reset effects"),
                Act::Set(Rc::new(move |cfg| {
                    cfg.bar.module_motion.remove(&i);
                })),
            );
        }
    } else if !bar.module_motion.is_empty() {
        l.button(tr("Use the same timing everywhere"), "", tr("Apply to all"), Act::Set(Rc::new(|cfg| cfg.bar.module_motion.clear())));
    }
}
