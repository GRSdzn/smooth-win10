//! Three explicit local style slots. Previews are drawn from settings only.
//! No screenshots, sampled application colours, app names or pin IDs.
use super::*;
use smooth_core::color::{rgb, Color, Palette};
use smooth_core::style::{Slot as Profile, Style};

pub(super) fn history(ui: &mut Ui, head: &mut Rect) {
    let h = &ui.st.style_history;
    head.cut_right(8.0);
    for (enabled, glyph, name, key, act) in [(h.can_redo(), g::REDO, tr("Redo style change"), "Ctrl+Y", Act::StyleRedo), (h.can_undo(), g::UNDO, tr("Undo style change"), "Ctrl+Z", Act::StyleUndo)] {
        let r = head.cut_right(36.0).center(32.0, 32.0);
        if enabled {
            let spot = ui.icon_button(r, glyph, name, act);
            spot.tip = Some(format!("{name} · {key}"));
            spot.detail = key.to_string();
        } else {
            ui.p.icon(glyph, r, 15.0, ui.c.faint.alpha(0.42));
        }
    }
}

fn thumb(ui: &Ui, r: Rect, style: &Style) {
    let dark = match style.skin.theme {
        Theme::Auto => ui.st.look.dark,
        Theme::Dark => true,
        Theme::Light => false,
    };
    let accent = Color::parse(&style.skin.accent).unwrap_or(ui.st.accent);
    let mut look = Look::default();
    look.apply_skin(&style.skin);
    let base = Palette::new(dark, accent, look.tint);
    let enabled = |i: Island| style.order.contains(&i) && !style.hidden_modules.contains(&i);
    let bg = if dark { rgb(0x151515) } else { rgb(0xd0d0d0) };
    ui.p.fill(r, 10.0, bg.mix(accent, 0.07));
    ui.p.stroke(r.inset(0.5, 0.5), 9.5, 1.0, ui.c.faint.alpha(0.30));
    let lane = r.inset(8.0, 6.0);
    let k = lane.w / 142.0;
    let h = (style.icon_size * 0.36 + 6.0).min(lane.h * 0.42);
    let y = lane.bottom() - h - (f32::from(style.edge_gap) * 0.18).min(6.0);
    let paint = |i: Island, x: f32, w: f32| {
        let b = rect(lane.x + k * x, y, w * k, h);
        let density = style.module_glass.get(&i).and_then(|v| v.density).map_or(look.tint, |v| 0.3 + 0.0065 * f32::from(v));
        let blur = style.module_glass.get(&i).and_then(|v| v.blur).unwrap_or(style.blur);
        let p = crate::material::paint(base, &look, look.glass, density, blur);
        let radius = (f32::from(style.corner_radius) * h / crate::views::bar::H).min(b.w * 0.5);
        ui.p.fill(b, radius, p.tint.0);
        ui.p.stroke(b, radius, 0.8, p.rim);
        (b, p)
    };
    let left: Vec<_> = style.order.iter().copied().filter(|i| enabled(*i) && *i != Island::Apps && *i != Island::Status).take(4).collect();
    for (n, i) in left.iter().copied().enumerate() {
        let pitch = 42.0 / left.len() as f32;
        let (b, p) = paint(i, n as f32 * pitch, pitch - 2.0);
        ui.p.circle(b.cx(), b.cy(), (b.w * 0.24).min(2.5), p.dim);
    }
    if enabled(Island::Apps) {
        let (b, p) = paint(Island::Apps, 47.0, 48.0);
        let step = (b.w / 5.0).min(10.0);
        let d = step * 0.66;
        for i in 0..4 {
            ui.p.fill(b.center(d, d).offset((i as f32 - 1.5) * step, 0.0), d * 0.28, if i == 0 { p.accent } else { p.text });
        }
    }
    if enabled(Island::Status) {
        let (b, p) = paint(Island::Status, 108.0, 34.0);
        ui.p.fill(b.center(b.w * 0.52, 2.4), 1.2, p.text);
    }
}

fn action(ui: &mut Ui, row: &mut Rect, name: &str, detail: &str, primary: bool, act: Act) {
    let w = (ui.p.measure(name, 13.0, 600) + 26.0).min(row.w);
    let r = row.cut_right(w);
    ui.button(r.center(w, 32.0), None, name, if primary { Kind::Primary } else { Kind::Normal }, act).detail = detail.into();
    row.cut_right(8.0);
}

fn slot(l: &mut List, slot: Profile) {
    let compact = l.a.w < 496.0;
    let narrow = l.a.w < 300.0;
    let r =
        l.a.cut_top(if narrow {
            178.0
        } else if compact {
            122.0
        } else {
            116.0
        })
        .inset(0.0, 4.0);
    if !l.needed(r) {
        return;
    }
    let ui = &mut l.ui;
    let st = ui.st;
    let c = ui.c;
    let style = st.cfg.profiles.get(&slot);
    let active = style.is_some_and(|s| s.matches(&st.cfg));
    ui.p.fill(r, 12.0, c.card);
    if active {
        ui.p.stroke(r.inset(0.75, 0.75), 11.25, 1.5, c.accent);
    }
    let mut content = r.inset(14.0, 12.0);
    let label = format!("{} {}", tr("Profile"), slot.label());
    let mut actions = content.cut_bottom(if narrow { 74.0 } else { 34.0 });
    let mut title = content;
    if !compact {
        let swatch = title.cut_left(148.0);
        let swatch = rect(swatch.x, swatch.y, swatch.w, r.h - 24.0);
        if let Some(s) = style {
            thumb(ui, swatch, s);
        } else {
            ui.p.fill(swatch, 10.0, c.well);
            ui.p.icon(g::ADD, swatch.center(22.0, 22.0), 20.0, c.faint);
            ui.spot(swatch, tr("Save current style"), 10.0, Act::SaveProfile(slot)).detail = label.clone();
        }
        title.cut_left(16.0);
        actions.cut_left(164.0);
    }
    let mut head = title.cut_top(22.0);
    if active {
        ui.right(tr("In use"), head.cut_right(if narrow { head.w * 0.46 } else { 116.0 }), 12.5, 600, c.accent);
    }
    ui.text(&label, head, 15.0, 600, c.text);
    if let Some((_, delete)) = st.profile_prompt.filter(|p| p.0 == slot) {
        ui.para(if delete { tr("Delete this saved style?") } else { tr("Replace this saved style?") }, title, 12.5, c.warn);
        if narrow {
            action(ui, &mut actions.cut_top(36.0), if delete { tr("Delete") } else { tr("Overwrite") }, &label, true, Act::ConfirmProfile);
        } else {
            action(ui, &mut actions, if delete { tr("Delete") } else { tr("Overwrite") }, &label, true, Act::ConfirmProfile);
        }
        action(ui, &mut actions, tr("Cancel"), &label, false, Act::CancelProfile);
    } else if let Some(s) = style {
        let theme = theme_name(s.skin.theme);
        let effect = if s.animations { effect_name(s.module_motion.get(&Island::Apps).unwrap_or(&s.motion).show.effect) } else { tr("Off") };
        let info = format!("{theme}  ·  {} px  ·  {effect}", s.icon_size);
        ui.para(&info, title, 12.5, c.dim);
        let mut upper = if narrow { actions.cut_top(36.0) } else { actions };
        let remove = upper.cut_left(32.0).center(32.0, 32.0);
        let spot = ui.icon_button(remove, g::DELETE, tr("Delete profile"), Act::DeleteProfile(slot));
        spot.detail = label.clone();
        spot.tip = Some(tr("Delete profile").into());
        if !active {
            action(ui, &mut upper, tr("Apply"), &label, true, Act::ApplyProfile(slot));
            if !narrow {
                actions = upper;
            }
            action(ui, &mut actions, tr("Overwrite"), &label, false, Act::SaveProfile(slot));
        }
    } else {
        ui.text(tr("Empty slot"), title, 12.5, 400, c.dim);
        action(ui, &mut actions, tr("Save current style"), &label, false, Act::SaveProfile(slot));
    }
}

fn theme_name(t: Theme) -> &'static str {
    match t {
        Theme::Dark => tr("Dark"),
        Theme::Light => tr("Light"),
        Theme::Auto => tr("Like Windows"),
    }
}

fn effect_name(t: Entrance) -> &'static str {
    match t {
        Entrance::AirFocus => "Air Focus",
        Entrance::Glide => "Glide",
        Entrance::Glass => "Glass",
        Entrance::Wave => "Wave",
        Entrance::Dock => "Dock",
        Entrance::Off => tr("Off"),
    }
}

// These are static comparison rows. The only commit point is Apply, above
// the list, so even a long list of changed modules can be dismissed easily.
fn preview_values(l: &mut List, incoming: &Style) {
    let current = Style::capture(&l.ui.st.cfg);
    let mut row = |name: &str, a: String, b: String| {
        if a != b {
            let value = format!("{a} → {b}");
            l.row(name, &value, 0.0);
        }
    };
    row(tr("Theme"), theme_name(current.skin.theme).into(), theme_name(incoming.skin.theme).into());
    let glass = |g: Glass| {
        match g {
            Glass::Live => tr("Blur"),
            Glass::Clear => tr("Glass"),
            Glass::Solid => tr("Solid"),
            Glass::Wallpaper => tr("Wallpaper"),
        }
        .to_owned()
    };
    row(tr("Background"), glass(current.skin.glass), glass(incoming.skin.glass));
    let on = |value| if value { tr("On") } else { tr("Off") }.to_owned();
    row(tr("Animations"), on(current.animations), on(incoming.animations));
    macro_rules! field {
        ($title:expr,$field:ident,$unit:literal) => {
            row($title, format!(concat!("{}", $unit), current.$field), format!(concat!("{}", $unit), incoming.$field));
        };
    }
    field!(tr("App icon size"), icon_size, " px");
    field!(tr("Edge gap"), edge_gap, " px");
    field!(tr("Blur strength"), blur, "%");
    let menus = |m: MenuGlass| match m.mode {
        MenuMode::Follow => tr("Match bar").to_owned(),
        MenuMode::Solid => tr("Solid").to_owned(),
        MenuMode::Custom => format!("{} {}% · {} {}%", tr("Density"), m.density, tr("Blur"), m.blur),
    };
    row(tr("Menus and settings"), menus(current.menu_glass), menus(incoming.menu_glass));
    field!(tr("Module corners"), corner_radius, " px");
    field!(tr("Edge depth, px"), edge_depth, "");
    field!(tr("Hide after leaving, ms"), leave_delay_ms, "");
    let order = |s: &Style| s.order.iter().filter(|i| !s.hidden_modules.contains(i)).map(|&i| island_name(i)).collect::<Vec<_>>().join(" · ");
    row(tr("Layout"), order(&current), order(incoming));
    let transition = |t: Transition| {
        if t.effect == Entrance::Off {
            tr("Off").to_string()
        } else {
            format!("{} · {} + {} {}", effect_name(t.effect), t.duration_ms, t.delay_ms, tr("ms"))
        }
    };
    for key in std::iter::once(None).chain(Island::ALL.iter().copied().map(Some)) {
        if key.is_some_and(|k| !current.module_motion.contains_key(&k) && !incoming.module_motion.contains_key(&k)) {
            continue;
        }
        let get = |s: &Style| key.and_then(|m| s.module_motion.get(&m)).copied().unwrap_or(s.motion);
        let before = get(&current);
        let after = get(incoming);
        let name = key.map_or(tr("All modules"), island_name);
        for (title, a, b) in [(tr("On reveal"), before.show, after.show), (tr("On hide"), before.hide, after.hide)] {
            if a != b {
                row(&format!("{name} · {title}"), transition(a), transition(b));
            }
        }
    }
}

fn differences(st: &State, incoming: &Style) -> String {
    let current = Style::capture(&st.cfg);
    let mut groups = Vec::new();
    macro_rules! compare {
        ($title:expr; $($key:ident),+) => {
            if $(current.$key != incoming.$key)||+ { groups.push($title); }
        }
    }
    compare!(tr("Appearance");skin,album_colour,corner_radius,blur,module_glass,menu_glass);
    compare!(tr("Layout");order,hidden_modules,compact_widgets,slot,edge_gap,side_gap,show_date,show_volume,show_language,battery_text,show_media,disk);
    compare!(tr("Apps");labels,indicator,highlight_active,icon_size);
    compare!(tr("Animations");animations,style,speed,marquee,magnify,hover_lift,hover_zoom,icon_effect,animate_launch,window_flight,motion,module_motion);
    compare!(tr("Screen edge");edge_indicator,edge_depth,edge_dwell_ms,leave_delay_ms);
    groups.join(" · ")
}

fn transfer(l: &mut List) {
    use crate::preferences::FileStatus;
    use smooth_core::style_file::Problem;
    let st = l.ui.st;
    let help = tr("Use SmoothStyle.json in the .data folder next to SmoothWin10.exe.");
    if matches!(st.transfer.status, FileStatus::Idle | FileStatus::Waiting) && l.a.w >= 350.0 {
        let waiting = matches!(st.transfer.status, FileStatus::Waiting);
        let sub = if waiting { tr("Checking the style file…") } else { help };
        let ctl = [tr("Import"), tr("Export")].into_iter().map(|name| l.ui.p.measure(name, 13.0, 600) + 34.0).sum();
        if let Some(mut r) = l.row(tr("Style file"), sub, ctl) {
            if !waiting {
                action(l.ui, &mut r, tr("Import"), tr("Review a style before applying"), false, Act::ReadStyleFile);
                action(l.ui, &mut r, tr("Export"), tr("Save style to a file"), false, Act::WriteStyleFile);
            }
        }
        return;
    }
    l.section(tr("Style file"));
    l.note(help);
    match &st.transfer.status {
        FileStatus::Preview(incoming) => {
            let changes = differences(st, incoming);
            let same = changes.is_empty();
            if same {
                l.note(tr("This file matches the current style."));
            } else {
                let desc = format!("{} · {changes}", tr("Will change"));
                l.note(&desc);
                let mut lane = l.a.cut_top(84.0).inset(0.0, 4.0);
                if !l.dry {
                    let w = (lane.w - 12.0) * 0.5;
                    let mut left = lane.cut_left(w);
                    let mut right = lane.cut_right(w);
                    let ui = &l.ui;
                    ui.text(tr("Current style"), left.cut_top(22.0), 12.5, 600, ui.c.dim);
                    ui.text(tr("From file"), right.cut_top(22.0), 12.5, 600, ui.c.dim);
                    thumb(ui, left, &Style::capture(&st.cfg));
                    thumb(ui, right, incoming);
                }
            }
            let mut r = l.a.cut_top(42.0);
            if !l.dry {
                if !same {
                    action(l.ui, &mut r, tr("Apply"), &changes, true, Act::ApplyStyleFile);
                }
                action(l.ui, &mut r, tr("Cancel"), tr("Style file"), false, Act::CloseStyleFile);
            }
            if !same {
                preview_values(l, incoming);
            }
            return;
        }
        FileStatus::Waiting => {
            l.note(tr("Checking the style file…"));
            return;
        }
        FileStatus::Saved => l.note(tr("Saved SmoothStyle.json. Move it before exporting another style.")),
        FileStatus::Failed(e) => l.note(match e {
            Problem::Exists => tr("SmoothStyle.json already exists. Move it to keep both styles."),
            Problem::Missing => tr("Put SmoothStyle.json in .data, then try again."),
            Problem::UnknownVersion => tr("A different version of Smooth is needed to read this style."),
            Problem::Invalid => tr("Invalid style. Check the file format and the 32 KB limit."),
            Problem::Unavailable => tr("Cannot access the style file. Check permissions and free space."),
        }),
        FileStatus::Idle => {}
    }
    l.button(tr("Save style to a file"), "", tr("Export"), Act::WriteStyleFile);
    l.button(tr("Review a style before applying"), "", tr("Import"), Act::ReadStyleFile);
}

pub(super) fn rows(l: &mut List) {
    if matches!(l.ui.st.transfer.status, crate::preferences::FileStatus::Preview(_)) && l.catalog.is_none() {
        transfer(l);
        return;
    }
    l.note(tr("Save colours, glass, layout and motion together. Pins and Windows settings stay as they are."));
    for p in Profile::ALL {
        slot(l, p);
    }
    l.note(tr("Undo with Ctrl+Z and redo with Ctrl+Y. History lasts until you quit Smooth."));
    transfer(l);
}
