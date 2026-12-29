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

pub(crate) fn columns(st: &State, width: f32) -> usize {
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
pub(crate) const TILE: f32 = 92.0;
pub const ROWS: usize = 7;
const ROW: f32 = 50.0;
pub(crate) fn results_per_page(height: f32) -> usize {
    (height / ROW).floor().max(1.0) as usize
}
/// The card next to the results: its picture, names and button, and a line for everything else that can be done.
const CARD: f32 = 198.0;
const LINE: f32 = 34.0;

/// What is pinned in Start: the user's choice, or else the taskbar's pins.
pub fn pinned(st: &State) -> &[String] {
    st.cfg.bar.start_pins.as_deref().unwrap_or_else(|| st.pins())
}
pub(crate) fn reorder(pins: &mut Vec<String>, id: &str, to: usize) -> bool {
    let Some(from) = pins.iter().position(|k| k == id) else { return false };
    if from == to || to >= pins.len() {
        return false;
    }
    let key = pins.remove(from);
    pins.insert(to, key);
    true
}

/// The apps listed below the pins.
fn listed(st: &State) -> &[smooth_platform::apps::App] {
    if st.cfg.search.all_apps {
        &st.apps
    } else {
        &[]
    }
}
/// Use the same character folding as the installed app catalogue. A
/// non-letter opens the symbols and numbers section.
pub(crate) fn initial(name: &str) -> char {
    let c = smooth_core::search::fold(name.trim_start().chars().next().unwrap_or('#'));
    if c.is_alphabetic() {
        c.to_uppercase().next().unwrap_or(c)
    } else {
        '#'
    }
}

pub(super) fn letters(st: &State) -> Vec<char> {
    let mut keys = listed(st).iter().map(|app| initial(&app.name)).collect::<std::collections::BTreeSet<_>>().into_iter().collect::<Vec<_>>();
    // Unicode places Ё before А.
    if let Ok(index) = keys.binary_search(&'Ё') {
        keys.remove(index);
        let after = keys.partition_point(|c| *c <= 'Е');
        keys.insert(after, 'Ё');
    }
    keys
}

#[test]
fn app_index_matches_the_catalogue_including_symbols() {
    for (name, c) in [("", '#'), (" 7-Zip", '#'), ("!App", '#'), ("  Mail", 'M'), ("Łódź", 'L'), ("żuraw", 'Z'), ("ёлка", 'Ё'), ("язык", 'Я'), ("工具", '工')] {
        assert_eq!(initial(name), c);
    }
}

pub(crate) fn searching(st: &State) -> bool {
    st.group_editor.is_none() && !st.draft(Field::Search).trim().is_empty()
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    if st.group_editor.is_some() {
        return (420.0_f32.min((ctx.w - 24.0).max(1.0)), 212.0_f32.min(crate::layout::panel_height(st, ctx)));
    }
    if searching(st) {
        let list = (st.results.len().min(ROWS) as f32 * ROW).max(CARD + 3.0 * LINE);
        // Enough for any of them, so that it stays as it is while going through the list.
        let list = st.results.iter().map(|h| CARD + f32::from(h.action_rows) * LINE).fold(list, f32::max);
        let available = crate::layout::panel_height(st, ctx);
        return (800.0f32.min((ctx.w - 24.0).max(1.0)), (PAD + 48.0 + 12.0 + list + 12.0 + 20.0 + PAD).min(available));
    }
    let (width, height, _, _) = grid_layout(st, ctx);
    (width, height)
}

fn grid_layout(st: &State, ctx: Ctx) -> (f32, f32, usize, f32) {
    let width = WIDTH.min((ctx.w - 24.0).max(1.0));
    let cols = columns(st, width - PAD * 2.0);
    let count = recent(st);
    let recents = if count > 0 { 34.0 + count.div_ceil(2) as f32 * 48.0 } else { 0.0 };
    let height = grid_height(crate::layout::panel_height(st, ctx), visible_pins(st).len().div_ceil(cols), recents, listed(st).len().div_ceil(cols), st.cfg.search.rows as usize);
    (width, height, cols, recents)
}

/// Only complete tiles above the first scroll boundary count in Settings.
pub(super) fn grid_preview(st: &State, ctx: Ctx) -> (usize, usize, usize) {
    let (_, height, cols, recents) = grid_layout(st, ctx);
    let (p, a) = visible_tiles(height, cols, recents, visible_pins(st).len(), listed(st).len());
    (cols, p, a)
}

fn visible_tiles(height: f32, cols: usize, recents: f32, pins: usize, apps: usize) -> (usize, usize) {
    let room = height - CHROME - 30.0;
    let pinned = pins.min(cols * ((room / TILE).floor() as usize));
    let available = room - pins.div_ceil(cols).max(1) as f32 * TILE - recents - 34.0;
    (pinned, apps.min(cols * ((available / TILE).floor() as usize)))
}

#[test]
fn preview_tracks_whole_rows_empty_slots_and_screen_limits() {
    for (space, cols, pins, apps, limit, expected) in
        [(1100., 4, 6, 42, 3, (6, 12)), (1100., 5, 0, 7, 4, (0, 7)), (1100., 6, 23, 55, 2, (18, 0)), (540., 6, 9, 55, 3, (9, 6)), (330., 4, 3, 0, 2, (3, 0)), (210., 4, 3, 2, 2, (0, 0))]
    {
        let h = grid_height(space, usize::div_ceil(pins, cols), 0., usize::div_ceil(apps, cols), limit);
        assert_eq!(visible_tiles(h, cols, 0., pins, apps), expected);
    }
}

pub(crate) fn visible_pins(st: &State) -> &[String] {
    st.selected_group().map_or_else(|| pinned(st), |group| group.pins.as_slice())
}

// The last row grows only while a new pin is actually over the grid.
// Keep the panel size and the installed-app catalogue independent of a drag.
pub(crate) fn pin_rows(st: &State, cols: usize) -> usize {
    let pins = visible_pins(st);
    let insert = matches!(&st.start_drag, Some((key,Some(_))) if !pins.contains(key));
    (pins.len() + usize::from(insert)).div_ceil(cols).max(1)
}

/// Resolve the pointer against the original slots, never an animating icon.
/// A fixed header can accept a pin from anywhere in a long catalogue.
pub(crate) fn drop_slot(area: Rect, scroll: f32, pos: (f32, f32), cols: usize, count: usize, adding: bool) -> (Option<usize>, f32) {
    let (x, y) = pos;
    let slots = count + usize::from(adding);
    if slots == 0 || x < area.x || x >= area.right() || y < area.y - 30. || y >= area.bottom() {
        return (None, 0.);
    }
    if y < area.y {
        return (Some(0), -scroll);
    }
    let top = y - area.y;
    let local = scroll + top;
    let extent = slots.div_ceil(cols) as f32 * TILE;
    let by = if top < 26. && scroll > 0. {
        -scroll.min(26.)
    } else if area.bottom() - y < 26. {
        (extent - scroll - area.h).clamp(0., 18.)
    } else {
        0.
    };
    // When the last row is full, the thin space immediately below it
    // accepts an append. Don't turn the first catalogue row into a target.
    let hit = if adding && count > 0 && count.is_multiple_of(cols) { extent - TILE + 24. } else { extent };
    let col = (((x - area.x) / area.w * cols as f32) as usize).min(cols - 1);
    let i = (local / TILE) as usize * cols + col;
    ((local < hit).then_some(i.min(slots - 1)), by)
}

/// Map each original pin to its transient slot. No cloned catalogue and
/// no preference writes while the pointer moves.
pub(crate) fn projected(index: usize, from: Option<usize>, to: Option<usize>) -> Option<usize> {
    let Some(to) = to else { return Some(index) };
    if from == Some(index) {
        return None;
    }
    let removed = index - usize::from(from.is_some_and(|i| i < index));
    Some(removed + usize::from(removed >= to))
}

#[test]
fn pin_drop_accepts_empty_groups_header_and_wraps_without_stealing_catalogue_clicks() {
    let a = rect(18., 108., 400., 280.);
    let at = |scroll, x, y, n, add| drop_slot(a, scroll, (x, y), 4, n, add);
    assert_eq!(at(0., 80., 126., 0, true), (Some(0), 0.));
    assert_eq!(at(0., 375., 126., 1, true), (Some(1), 0.));
    assert_eq!(at(0., 20., 210., 4, true), (Some(4), 0.));
    assert_eq!(at(0., 20., 256., 4, true), (None, 0.));
    assert_eq!(at(0., 20., 210., 4, false), (None, 0.));
    assert_eq!(at(740., 20., 96., 4, true), (Some(0), -740.));
    assert_eq!(at(740., 20., 111., 4, true), (None, -26.));
    assert_eq!(at(0., 20., 385., 32, false), (Some(12), 18.));
    assert_eq!(at(0., 418., 130., 2, false), (None, 0.));
    assert_eq!(at(0., 17., 96., 2, true), (None, 0.));
}

#[test]
fn projected_positions_match_every_final_order() {
    for n in 0..=17 {
        for from in (0..n).map(Some).chain([None]) {
            for to in 0..n + usize::from(from.is_none()) {
                let mut real = (0..n).collect::<Vec<_>>();
                let held = from.map(|i| real.remove(i)).unwrap_or(n);
                real.insert(to, held);
                for i in 0..n {
                    let expected = real.iter().position(|&id| id == i && id != held);
                    assert_eq!(projected(i, from, Some(to)), expected);
                    assert_eq!(projected(i, from, None), Some(i));
                }
            }
        }
    }
}

/// This header stays above the scroll viewport. No command steals an index
/// from the first row of draggable / keyboard-reorderable tiles.
fn group_header(ui: &mut Ui, mut row: Rect) {
    use crate::start_groups::{Action, Editor};
    let (st, c) = (ui.st, ui.c);
    let name = st.selected_group().map_or_else(|| tr("All pinned"), |group| group.name.as_str());
    if st.start_drag.is_some() {
        let q = row.inset(1., 1.);
        ui.p.fill(q, 9., c.accent.alpha(0.13));
        ui.center(&format!("{}  ·  {name}", tr("Drop here to pin")), q, 13., 600, c.text);
        return;
    }
    let count = visible_pins(st).len();
    let label = format!("{name}  ·  {count}");
    if row.w >= 168.0 && st.cfg.bar.start_groups.len() < smooth_core::groups::MAX_GROUPS {
        let q = row.cut_right(30.0).center(28.0, 28.0);
        let hint = tr("New group");
        let add = ui.icon_button(q, g::ADD, hint, Act::Group(Action::Edit(Editor::default())));
        add.tip = Some(format!("{hint} · Ctrl+Shift+G"));
        add.detail = "Ctrl+Shift+G".into();
        row.cut_right(6.0);
    }
    let width = (ui.p.measure(&label, 13.0, 600) + 35.0).ceil().min(row.w);
    let q = row.cut_left(width).inset(0.0, 1.0);
    let mut text = q.inset(6.0, 0.0);
    ui.p.icon(g::DOWN, text.cut_right(18.0), 10.0, c.dim);
    text.cut_right(3.0);
    ui.text(&label, text, 13.0, 600, c.text);
    let spot = ui.spot(q, &label, 9.0, Act::Open(What::Menu(Menu::Groups(None))));
    spot.tip = Some(format!("{} · Ctrl+G", tr("Pinned groups")));
    spot.detail = format!("{} · Ctrl+G", tr("Pinned groups"));
}

fn group_editor(ui: &mut Ui, editor: &crate::start_groups::Editor) {
    use crate::start_groups::Action;
    use smooth_core::groups::{NameError, MAX_NAME};
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let field = st.draft(Field::GroupName);
    let status = st.cfg.bar.check_group_name(editor.original.as_deref(), field);
    let mut title = a.cut_top(30.0);
    let count = field.trim().chars().count();
    let count_area = title.cut_right(74.0);
    ui.right(&format!("{count} / {MAX_NAME}"), count_area, 12.5, 400, if count > MAX_NAME { c.bad } else { c.dim });
    ui.text(if editor.original.is_some() { tr("Rename group") } else { tr("New group") }, title, 16.0, 600, c.text);
    a.cut_top(10.0);
    ui.field(a.cut_top(42.0), Field::GroupName, tr("Group name"), Some(g::FOLDER), 14.0);
    a.cut_top(8.0);
    let mut buttons = a.cut_bottom(36.0);
    let save = buttons.cut_right((buttons.w * 0.49).min(124.0));
    buttons.cut_right(8.0);
    let cancel = buttons.cut_right(buttons.w.min(124.0));
    let hint = match status {
        Err(NameError::Duplicate) => tr("A group with this name already exists."),
        Err(NameError::Invalid) => tr("Use up to 32 characters on one line."),
        Err(NameError::Full) => tr("You can have up to 12 groups."),
        Err(NameError::Gone) => tr("This group no longer exists."),
        _ if editor.app.is_some() => tr("The app stays in All pinned."),
        _ => tr("Right-click an app to add it to a group."),
    };
    ui.para(hint, a, 12.5, if matches!(status, Ok(()) | Err(NameError::Empty)) { c.dim } else { c.bad });
    ui.button(cancel, None, tr("Cancel"), Kind::Normal, Act::Group(Action::Cancel)).tip = Some("Esc".into());
    if status.is_ok() {
        ui.button(save, None, tr("Save"), Kind::Primary, Act::Group(Action::Save)).tip = Some("Enter".into());
    } else {
        ui.p.fill(save, 14.0, c.track);
        ui.center(tr("Save"), save, 13.0, 600, c.faint);
    }
}

pub fn draw(ui: &mut Ui) {
    if let Some(editor) = ui.st.group_editor.as_ref() {
        return group_editor(ui, editor);
    }
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut top = a.cut_top(48.0);
    if searching(st) {
        let q = top.cut_right(48.0).center(40.0, 40.0);
        ui.icon_button(q, g::CLOSE, tr("Clear search"), Act::ClearSearch).tip = Some(format!("{} · Esc", tr("Clear search")));
    }
    let hint = if st.cfg.search.web { tr("Search apps and the web") } else { tr("Search apps and settings") };
    let index = (!searching(st) && !listed(st).is_empty()).then(|| top.cut_right(58.0));
    ui.field(top, Field::Search, hint, Some(g::SEARCH), 15.0);
    if let Some(b) = index {
        let q = rect(b.right() - 50.0, b.y, 50.0, b.h);
        let title = tr("Jump to a letter");
        ui.p.fill(q, 14.0, c.track);
        ui.center(tr("A–Z"), q, 13.0, 600, c.text);
        let spot = ui.spot(q, title, 14.0, Act::Open(What::Menu(Menu::AppIndex)));
        spot.tip = Some(format!("{title} · Ctrl+L"));
        spot.detail = "Ctrl+L".into();
    }
    a.cut_top(12.0);
    if searching(st) {
        return results(ui, a);
    }
    let mut foot = a.cut_bottom(40.0);
    a.cut_bottom(10.0);
    let cols = columns(st, a.w);
    group_header(ui, a.cut_top(30.0));
    let list = pin_rows(st, cols) as f32 * TILE
        + if recent(st) > 0 { 34.0 + recent(st).div_ceil(2) as f32 * 48.0 } else { 0.0 }
        + if listed(st).is_empty() { 0.0 } else { 34.0 + listed(st).len().div_ceil(cols) as f32 * TILE };
    ui.out.body = Some((a, list));

    if st.cfg.search.show_name && foot.w >= 264.0 {
        let me = foot.cut_left((foot.w - 206.0).min(260.0));
        let pic = rect(me.x, me.cy() - 15.0, 30.0, 30.0);
        ui.p.fill(pic, 15.0, c.accent);
        let name = if st.cfg.general.name.trim().is_empty() { &st.user } else { &st.cfg.general.name };
        let initial: String = name.chars().next().unwrap_or('S').to_uppercase().collect();
        ui.center(&initial, pic, 13.5, 600, c.on_accent);
        ui.text(name, rect(pic.right() + 10.0, me.y, me.w - 40.0, me.h), 13.0, 600, c.text);
        ui.spot(me.inset(-4.0, 1.0), tr("Account settings"), 16.0, Act::Url("ms-settings:yourinfo".into()));
    } else if foot.w >= 240.0 {
        let account = foot.cut_left(36.0);
        ui.icon_button(account.center(36.0, 36.0), g::PERSON, tr("Account settings"), Act::Url("ms-settings:yourinfo".into())).tip = Some(tr("Account settings").into());
    }
    for (gl, l, act) in [
        // Behind a menu, so that no single click turns the computer off.
        (g::POWER, tr("Power"), Act::Open(What::Menu(Menu::Power))),
        (g::BELL, tr("Notifications"), Act::Notifications),
        (g::MORE, tr("Panel menu"), Act::Open(What::Menu(Menu::Bar))),
        (g::LOCK, tr("Lock"), Act::Session(Session::Lock)),
        (g::SETTINGS, tr("Windows settings"), Act::Url("ms-settings:".into())),
    ] {
        if foot.w < 40.0 {
            break;
        }
        let b = foot.cut_right(40.0);
        if matches!(act, Act::Notifications) && st.unread() > 0 {
            ui.p.circle(b.cx() + 9.0, b.cy() - 8.0, 2.7, c.accent);
        }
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

fn tile(ui: &mut Ui, r: Rect, id: &str, name: &str, pin: Option<usize>, pixels_only: bool) {
    let key = pin.filter(|&n| n < 9 && ui.st.cfg.search.numbered_pins).map(|n| n + 1);
    let q = r.inset(4.0, 3.0);
    let label = rect(q.x + 3.0, q.y + 52.0, q.w - 6.0, 32.0);
    let visible = ui.p.sees(q);
    if !pixels_only {
        let long = if visible { ui.p.measure(name, 12.0, 400) > label.w } else { name.len() > 10 };
        let spot = ui.spot(q, name, 10.0, Act::Launch(id.into()));
        spot.alt = Act::Open(What::Menu(Menu::StartApp(id.into())));
        if pin.is_some() {
            spot.drag = Some(id.into());
        }
        if let Some(key) = key {
            spot.detail = format!("Ctrl+{key}");
            spot.tip = Some(format!("{name}  ·  Ctrl+{key}"));
        } else if long {
            spot.tip = Some(name.into());
        }
    }
    // The pinned row has independent composition visuals only during a drag.
    if visible && (pin.is_none() || ui.st.start_drag.is_none()) {
        if let Some(key) = key.filter(|_| q.w >= 76.0) {
            let badge = rect(q.right() - 17.0, q.y + 5.0, 16.0, 16.0);
            ui.p.fill(badge, 5.0, ui.c.card);
            ui.center(&key.to_string(), badge, 10.5, 600, ui.c.dim);
        }
        let image = rect(q.cx() - 20.0, q.y + 8.0, 40.0, 40.0);
        if ui.p.sees(image) {
            let tile = TileIcon::new(ui.st, id, image);
            if let Some(b) = &tile.image {
                ui.p.image_fit(b, image, 1.0);
            } else {
                let fallback = if id.eq_ignore_ascii_case(smooth_platform::apps::LEGACY_EDGE) { Drawn::Browser } else { Drawn::Window };
                draw_sprite(ui.p, &ui.c, &fallback, image);
            }
            ui.out.start_icons.push(tile);
        }
        ui.app_label(name, label, 12.0);
    }
}

pub(crate) fn pin_face(ui: &mut Ui, id: &str) {
    // Shortcut badges belong to slots and are restored on drop.
    tile(ui, ui.p.area(), id, &ui.st.app_name(id), None, true);
}

pub fn body(ui: &mut Ui) {
    grid(ui, false);
}

// Hit targets are global to the page. Extra compositor strips only need pixels.
pub(crate) fn grid(ui: &mut Ui, pixels_only: bool) {
    if searching(ui.st) {
        return result_list(ui, pixels_only);
    }
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    let cols = columns(st, a.w);
    let pins = visible_pins(st);
    let mut pinned_area = a.cut_top(pin_rows(st, cols) as f32 * TILE);
    if pins.is_empty() && st.start_drag.is_none() {
        ui.text(if st.selected_group().is_some() { tr("Drag an app here to add it to this group") } else { tr("Drag an app here to pin it") }, pinned_area.inset(6.0, 0.0), 13.0, 400, c.faint);
    }
    let rows = pins.chunks(cols);
    let range = grid_rows(rows.len(), a.y, ui.p.visible_area(), pixels_only);

    pinned_area.cut_top(range.start as f32 * TILE);
    for (row_index, row) in rows.enumerate().skip(range.start).take(range.len()) {
        let band = pinned_area.cut_top(TILE);
        for (col, (id, r)) in row.iter().zip(band.columns(cols, 0.0)).enumerate() {
            tile(ui, r, id, &st.app_name(id), Some(row_index * cols + col), pixels_only);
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
        let head = a.cut_top(34.0).inset(6.0, 0.0);
        if ui.p.sees(head) {
            ui.text(&format!("{}  ·  {}", tr("All apps"), listed(st).len()), head, 13.0, 600, c.dim);
        }
    }
    // Preserve the full keyboard/accessibility order in the first pass.
    // Subsequent strips jump directly to their visible rows.
    let rows = listed(st).chunks(cols);
    let range = grid_rows(rows.len(), a.y, ui.p.visible_area(), pixels_only);
    a.cut_top(range.start as f32 * TILE);
    for row in rows.skip(range.start).take(range.len()) {
        let band = a.cut_top(TILE);
        for (app, r) in row.iter().zip(band.columns(cols, 0.0)) {
            tile(ui, r, &app.id, &app.name, None, pixels_only);
        }
    }
}

fn grid_rows(rows: usize, top: f32, visible: Rect, pixels_only: bool) -> std::ops::Range<usize> {
    if !pixels_only {
        return 0..rows;
    }
    let from = ((visible.y - top) / TILE).floor() as usize;
    let end = ((visible.bottom() - top) / TILE).ceil() as usize;
    from.min(rows)..end.min(rows)
}

#[test]
fn strips_touch_only_the_visible_rows() {
    let v = |y, h| rect(0.0, y, 600.0, h);
    assert_eq!(grid_rows(600, 150.0, v(0.0, 100.0), true), 0..0);
    assert_eq!(grid_rows(600, 150.0, v(150.0, TILE), true), 0..1);
    assert_eq!(grid_rows(600, 150.0, v(149.0 + TILE, TILE + 2.0), true), 0..3);
    assert_eq!(grid_rows(600, 150.0, v(149.0 + TILE, TILE + 2.0), false), 0..600);
    assert_eq!(grid_rows(1, 150.0, v(400.0, TILE), true), 1..1);
}

/// Hits remain accessible via the full reading order. Pixel-only updates
/// draw exactly the rows intersecting the compositor strip.
fn result_list(ui: &mut Ui, pixels_only: bool) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    a.w = (a.w - 10.0).max(1.0);
    let count = st.results.len();
    let visible = ui.p.visible_area();
    let first = if pixels_only { ((visible.y - a.y) / ROW).floor().max(0.0) as usize } else { 0 };
    let last = if pixels_only { (((visible.bottom() - a.y) / ROW).ceil().max(0.0) as usize).min(count) } else { count };
    a.cut_top(ROW * first as f32);
    for (i, h) in st.results.iter().enumerate().take(last).skip(first) {
        let q = a.cut_top(ROW).inset(0.0, 1.5);
        if !pixels_only {
            if i == st.selected {
                ui.out.ring = Some((q, 10.0));
            }
            let s = ui.spot(q, &format!("{}. {}", h.title, h.kind), 10.0, Act::Result(i));
            s.role = Role::Radio(i == st.selected);
            s.alt = match (&h.act, &h.icon) {
                (Act::Launch(id), _) => Act::Open(What::Menu(Menu::StartApp(id.clone()))),
                (_, IconRef::File(p)) => Act::Open(What::Menu(Menu::File(p.clone()))),
                _ => Act::None,
            };
        }
        if !ui.p.sees(q) {
            continue;
        }
        let mut r = q.inset(10.0, 0.0);
        ui.picture(&h.icon, r.cut_left(30.0).center(28.0, 28.0));
        r.cut_left(12.0);
        let w = ui.p.measure(h.kind, 11.5, 400) + 4.0;
        if r.w - w >= 158.0 {
            ui.right(h.kind, r.cut_right(w), 11.5, 400, c.faint);
            r.cut_right(8.0);
        }
        if h.sub.is_empty() {
            ui.text(&h.title, r, 13.5, 600, c.text);
        } else {
            ui.text(&h.title, rect(r.x, r.y + 5.0, r.w, 20.0), 13.5, 600, c.text);
            ui.text(&h.sub, rect(r.x, r.y + 24.0, r.w, 17.0), 11.5, 400, c.dim);
        }
    }
}

fn results(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    if st.results.is_empty() {
        ui.empty(a, g::SEARCH, tr("Nothing found"), st.draft(Field::Search));
        return;
    }
    let mut foot = a.cut_bottom(20.0);
    let current = format!("{} / {}", st.selected + 1, st.results.len());
    let count_w = ui.p.measure(&current, 12.0, 600) + 12.0;
    ui.right(&current, foot.cut_right(count_w), 12.0, 600, c.dim);
    let open = if matches!(st.results.get(st.selected).map(|h| &h.act), Some(Act::Open(What::Menu(Menu::ConfirmSession(_))))) { tr("Continue…") } else { tr("Open") };
    let Some(h) = st.results.get(st.selected) else { return };
    let actions = crate::search::details(st, h);
    let admin = actions.iter().any(|m| matches!(m.2, Act::Admin(_)));
    for (key, what) in [("Enter", open), ("↑ ↓", tr("Choose")), ("Esc", tr("Clear search")), ("Ctrl + Enter", tr("As administrator"))] {
        let key_w = ui.p.measure(key, 11.0, 600) + 12.0;
        let width = ui.p.measure(what, 11.5, 400) + 18.0;
        if foot.w < key_w + 7.0 + width || key == "Ctrl + Enter" && !admin {
            break;
        }
        let k = foot.cut_left(key_w);
        ui.p.fill(k, 6.0, c.track);
        ui.center(key, k, 11.0, 600, c.dim);
        foot.cut_left(7.0);
        ui.text(what, foot.cut_left(width), 11.5, 400, c.faint);
    }
    a.cut_bottom(12.0);
    let detail = a.w >= 546.0 && a.h >= CARD;
    let mut side = if detail {
        let card = a.cut_right(a.w * 0.4);
        a.cut_right(8.0);
        card
    } else {
        Rect::default()
    };
    ui.out.body = Some((a, st.results.len() as f32 * ROW));
    if !detail {
        return;
    }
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
    ui.button(side.cut_top(36.0), None, open, Kind::Primary, Act::Result(st.selected));
    for (gl, l, act) in &actions {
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
