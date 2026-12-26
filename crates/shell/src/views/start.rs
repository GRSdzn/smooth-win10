//! Start and search are one panel: typing turns the first into the second.
use crate::state::*;
use crate::ui::*;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};

const PAD: f32 = 18.0;
const WIDTH: f32 = 640.0;
const CHROME: f32 = PAD * 2.0 + 48.0 + 12.0 + 10.0 + 40.0;
// The next tile's clickable rectangle begins 3 units into the next row.
const FADE: f32 = 3.0;

fn columns(st: &State, width: f32) -> usize {
    (width / 88.0).floor().max(1.0).min(st.cfg.search.columns as f32) as usize
}

/// Prefer a whole number of rows. The last label should sit above the scroll fade.
fn grid_height(space: f32, pins: usize, recent: f32, apps: usize, limit: usize) -> f32 {
    let base = CHROME + 30.0;
    let pinned = pins.max(1);
    let room = (space - base).max(0.0);
    let all = pinned as f32 * TILE + recent + if apps > 0 { 34.0 + apps as f32 * TILE } else { 0.0 };
    if all <= room && apps <= limit && pinned <= 3 {
        return base + all;
    }
    let count = ((room - FADE) / TILE).floor().clamp(1.0, 3.0) as usize;
    let top = base + pinned.min(count) as f32 * TILE;
    if pinned > count || top + recent + FADE > space {
        return (top + FADE).min(space);
    }
    let used = top + recent;
    let rows = ((space - used - 34.0 - FADE) / TILE).floor().max(0.0) as usize;
    let shown = apps.min(limit).min(rows);
    (used + if shown > 0 { 34.0 + shown as f32 * TILE } else { 0.0 } + FADE).min(space)
}
const TILE: f32 = 92.0;
pub const ROWS: usize = 7;
const ROW: f32 = 50.0;
/// The card next to the results: its picture, names and button, and a line for everything else that can be done.
const CARD: f32 = 198.0;
const LINE: f32 = 34.0;

/// What is pinned in Start: the user's choice, or else the taskbar's pins.
pub fn pinned(st: &State) -> Vec<String> {
    match &st.cfg.bar.start_pins {
        Some(p) => p.clone(),
        None => st.pins().to_vec(),
    }
}
/// The apps listed below the pins.
fn listed(st: &State) -> &[smooth_platform::apps::App] {
    if st.cfg.search.all_apps {
        &st.apps
    } else {
        &[]
    }
}
fn searching(st: &State) -> bool {
    !st.draft(Field::Search).trim().is_empty()
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    if searching(st) {
        let list = (st.results.len().min(ROWS) as f32 * ROW).max(CARD + 3.0 * LINE);
        // Enough for any of them, so that it stays as it is while going through the list.
        let list = st.results.iter().take(ROWS).map(|h| CARD + h.more.len() as f32 * LINE).fold(list, f32::max);
        return (800.0f32.min(ctx.w - 24.0), PAD + 48.0 + 12.0 + list + 12.0 + 20.0 + PAD);
    }
    let width = WIDTH.min((ctx.w - 24.0).max(1.0));
    let cols = columns(st, width - PAD * 2.0);
    let recents = if recent(st) > 0 { 34.0 + recent(st).div_ceil(2) as f32 * 48.0 } else { 0.0 };
    let height = grid_height(crate::layout::panel_height(st, ctx), pinned(st).len().div_ceil(cols), recents, listed(st).len().div_ceil(cols), st.cfg.search.rows as usize);
    (width, height)
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let top = a.cut_top(48.0);
    let hint = if st.cfg.search.web { tr("Search apps and the web") } else { tr("Search apps and settings") };
    ui.field(top, Field::Search, hint, Some(g::SEARCH), 15.0);
    a.cut_top(12.0);
    if searching(st) {
        return results(ui, a);
    }
    let mut foot = a.cut_bottom(40.0);
    a.cut_bottom(10.0);
    let cols = columns(st, a.w);
    let list = 30.0
        + pinned(st).len().div_ceil(cols).max(1) as f32 * TILE
        + if recent(st) > 0 { 34.0 + recent(st).div_ceil(2) as f32 * 48.0 } else { 0.0 }
        + if listed(st).is_empty() { 0.0 } else { 34.0 + listed(st).len().div_ceil(cols) as f32 * TILE };
    ui.out.body = Some((a, list));

    if st.cfg.search.show_name && foot.w >= 184.0 {
        let me = foot.cut_left((foot.w - 126.0).min(260.0));
        let pic = rect(me.x, me.cy() - 15.0, 30.0, 30.0);
        ui.p.fill(pic, 15.0, c.accent);
        let name = if st.cfg.general.name.trim().is_empty() { &st.user } else { &st.cfg.general.name };
        let initial: String = name.chars().next().unwrap_or('S').to_uppercase().collect();
        ui.center(&initial, pic, 13.5, 600, c.on_accent);
        ui.text(name, rect(pic.right() + 10.0, me.y, me.w - 40.0, me.h), 13.0, 600, c.text);
        ui.spot(me.inset(-4.0, 1.0), tr("Account settings"), 16.0, Act::Url("ms-settings:yourinfo".into()));
    } else if foot.w >= 160.0 {
        let account = foot.cut_left(36.0);
        ui.icon_button(account.center(36.0, 36.0), g::PERSON, tr("Account settings"), Act::Url("ms-settings:yourinfo".into())).tip = Some(tr("Account settings").into());
    }
    for (gl, l, act) in [
        // Behind a menu, so that no single click turns the computer off.
        (g::POWER, tr("Power"), Act::Open(What::Menu(Menu::Power))),
        (g::LOCK, tr("Lock"), Act::Session(Session::Lock)),
        (g::SETTINGS, tr("Windows settings"), Act::Url("ms-settings:".into())),
    ] {
        let b = foot.cut_right(40.0);
        ui.icon_button(b.center(36.0, 36.0), gl, l, act).tip = Some(l.into());
    }
}
#[test]
fn start_height_fits_whole_rows_before_the_scroll_fade() {
    for h in [510.0, 570.0, 700.0, 920.0] {
        for limit in 2..=4 {
            let full = grid_height(h, 1, 0.0, 12, limit);
            let visible = (full - CHROME - 30.0 - TILE - 34.0 - FADE) / TILE;
            assert!(full <= h && visible.fract() == 0.0 && visible >= 1.0 && visible <= limit as f32);
        }
    }
    assert_eq!(grid_height(840.0, 1, 0.0, 0, 3), CHROME + 30.0 + TILE);
    assert_eq!(grid_height(840.0, 1, 0.0, 1, 3), CHROME + 64.0 + TILE * 2.0);
}

fn recent(st: &State) -> usize {
    if st.cfg.search.recent {
        st.recent.len().min(6)
    } else {
        0
    }
}

fn tile(ui: &mut Ui, r: Rect, id: &str) {
    let name = ui.st.app_name(id);
    let q = r.inset(4.0, 3.0);
    let label = rect(q.x + 3.0, q.y + 52.0, q.w - 6.0, 32.0);
    let long = ui.p.measure(&name, 12.0, 400) > label.w;
    let spot = ui.spot(q, &name, 16.0, Act::Launch(id.into()));
    spot.alt = Act::Open(What::Menu(Menu::StartApp(id.into())));
    if long {
        spot.tip = Some(name.clone());
    }
    ui.picture(&IconRef::App(id.into()), rect(q.cx() - 20.0, q.y + 8.0, 40.0, 40.0));
    ui.app_label(&name, label, 12.0);
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    ui.text(tr("Pinned"), a.cut_top(30.0).inset(6.0, 0.0), 13.0, 600, c.dim);
    let cols = columns(st, a.w);
    let pins = pinned(st);
    if pins.is_empty() {
        ui.text(tr("Right-click an app to pin it here"), a.cut_top(TILE).inset(6.0, 0.0), 13.0, 400, c.faint);
    }
    for row in pins.chunks(cols) {
        for (id, r) in row.iter().zip(a.cut_top(TILE).columns(cols, 0.0)) {
            tile(ui, r, id);
        }
    }
    if recent(st) > 0 {
        ui.text(tr("Recent"), a.cut_top(34.0).inset(6.0, 0.0), 13.0, 600, c.dim);
        for row in st.recent[..recent(st)].chunks(2) {
            for ((name, path), mut r) in row.iter().zip(a.cut_top(48.0).columns(2, 6.0)) {
                r = r.inset(2.0, 2.0);
                ui.spot(r, name, 12.0, Act::Url(path.clone())).alt = Act::Open(What::Menu(Menu::File(path.clone())));
                r.cut_left(8.0);
                ui.picture(&IconRef::File(path.clone()), r.cut_left(28.0).center(26.0, 26.0));
                r.cut_left(10.0);
                ui.text(name, r, 12.5, 400, c.text);
            }
        }
    }
    // The list takes a moment after the start.
    if !listed(st).is_empty() {
        ui.text(tr("All apps"), a.cut_top(34.0).inset(6.0, 0.0), 13.0, 600, c.dim);
    }
    for row in listed(st).chunks(cols) {
        for (app, r) in row.iter().zip(a.cut_top(TILE).columns(cols, 0.0)) {
            tile(ui, r, &app.id);
        }
    }
}

fn results(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let mut foot = a.cut_bottom(20.0);
    for (key, what) in [("Enter", tr("Open")), ("Ctrl + Enter", tr("As administrator")), ("↑ ↓", tr("Choose")), ("Esc", tr("Close"))] {
        let w = ui.p.measure(key, 11.0, 600) + 12.0;
        let k = foot.cut_left(w);
        ui.p.fill(k, 6.0, c.track);
        ui.center(key, k, 11.0, 600, c.dim);
        foot.cut_left(7.0);
        let w = ui.p.measure(what, 11.5, 400) + 18.0;
        ui.text(what, foot.cut_left(w), 11.5, 400, c.faint);
    }
    a.cut_bottom(12.0);
    let mut side = a.cut_right(a.w * 0.4);
    a.cut_right(14.0);
    if st.results.is_empty() {
        ui.empty(a, g::SEARCH, tr("Nothing found"), st.draft(Field::Search));
        return;
    }
    for (i, h) in st.results.iter().take(ROWS).enumerate() {
        let r = a.cut_top(ROW);
        let q = r.inset(0.0, 1.5);
        if i == st.selected {
            ui.out.ring = Some((q, 13.0));
        }
        let s = ui.spot(q, &format!("{}. {}", h.title, h.kind), 13.0, Act::Result(i));
        s.role = Role::Radio(i == st.selected);
        s.alt = match (&h.act, &h.icon) {
            (Act::Launch(id), _) => Act::Open(What::Menu(Menu::StartApp(id.clone()))),
            (_, IconRef::File(p)) => Act::Open(What::Menu(Menu::File(p.clone()))),
            _ => Act::None,
        };
        let mut r = q.inset(10.0, 0.0);
        ui.picture(&h.icon, r.cut_left(30.0).center(28.0, 28.0));
        r.cut_left(12.0);
        let w = ui.p.measure(h.kind, 11.5, 400) + 4.0;
        ui.right(h.kind, r.cut_right(w), 11.5, 400, c.faint);
        r.cut_right(8.0);
        if h.sub.is_empty() {
            ui.text(&h.title, r, 13.5, 600, c.text);
        } else {
            ui.text(&h.title, rect(r.x, r.y + 5.0, r.w, 20.0), 13.5, 600, c.text);
            ui.text(&h.sub, rect(r.x, r.y + 24.0, r.w, 17.0), 11.5, 400, c.dim);
        }
    }
    let Some(h) = st.results.get(st.selected) else { return };
    ui.card(side);
    side = side.inset(14.0, 16.0);
    let file = matches!(h.icon, IconRef::File(_));
    let pic = side.cut_top(if file { 76.0 } else { 62.0 });
    match &h.icon {
        IconRef::File(p) => ui.picture(&IconRef::File(format!("preview:{p}")), pic.center(110.0, 72.0)),
        i => ui.picture(i, pic.center(58.0, 58.0)),
    }
    side.cut_top(10.0);
    ui.center(&h.title, side.cut_top(24.0), 16.0, 600, c.text);
    ui.center(if h.sub.is_empty() { h.kind } else { &h.sub }, side.cut_top(20.0), 12.0, 400, c.dim);
    side.cut_top(12.0);
    ui.button(side.cut_top(36.0), None, tr("Open"), Kind::Primary, Act::Result(st.selected));
    for (gl, l, act) in &h.more {
        if side.h < LINE {
            break;
        }
        side.cut_top(2.0);
        let mut r = side.cut_top(32.0);
        let bad = *gl == g::DELETE;
        ui.spot(r, l, 10.0, act.clone());
        r.cut_left(10.0);
        ui.p.icon(*gl, r.cut_left(18.0), 14.0, if bad { c.bad } else { c.dim });
        r.cut_left(10.0);
        ui.text(l, r, 13.0, 400, if bad { c.bad } else { c.text });
    }
}
