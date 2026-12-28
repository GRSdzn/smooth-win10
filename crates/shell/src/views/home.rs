//! The pill's main panel: music, timer, things kept, the day.
use super::bar::{greeting, music_color};
use crate::state::*;
use crate::ui::*;
use smooth_compose::Align;
use smooth_core::date::{clock, countdown, minutes};
use smooth_core::i18n::{capital, long_date, month, tr, weekday_short};
use smooth_core::stash::StashKind;
use smooth_core::{rect, Rect};

const W: f32 = 456.0;
const PAD: f32 = 18.0;
const LIST: f32 = 186.0;

fn tabs(st: &State) -> Vec<Tab> {
    let h = &st.cfg.home;
    [(h.stash, Tab::Stash), (h.todo, Tab::Todo), (h.notifications, Tab::Notes)].into_iter().filter(|t| t.0).map(|t| t.1).collect()
}
/// The tab on show; the chosen one may have been switched off.
fn tab(st: &State) -> Option<Tab> {
    let t = tabs(st);
    t.iter().copied().find(|x| *x == st.tab).or(t.first().copied())
}
fn weeks(st: &State) -> usize {
    if !st.month {
        return 1;
    }
    let first = smooth_core::date::Date::new(st.day.y, st.day.m, 1);
    let start = first.week_start(st.cfg.general.week_starts_monday);
    ((first.days() - start.days()) as usize + first.month_len() as usize).div_ceil(7)
}
fn agenda_height(st: &State) -> f32 {
    let n = st.agenda(st.day).len();
    if n == 0 {
        40.0
    } else {
        n.min(4) as f32 * 40.0
    }
}

fn list_height(st: &State, scroll_page: bool) -> f32 {
    if !scroll_page {
        return LIST;
    }
    match tab(st) {
        Some(Tab::Todo) => (42.0 + st.todos.len() as f32 * row_height(Tab::Todo)).max(120.0),
        Some(Tab::Notes) => (st.notes.len() as f32 * row_height(Tab::Notes) + 40.0).max(LIST),
        _ => LIST,
    }
}

fn timer_height(st: &State, ctx: Ctx) -> f32 {
    if st.timer.is_none() && W.min(ctx.w - 24.0) < 436.0 {
        94.0
    } else {
        52.0
    }
}

fn height(st: &State, ctx: Ctx, scroll_page: bool) -> f32 {
    let h = &st.cfg.home;
    let mut y = PAD + 50.0 + 12.0;
    if h.media && st.track.is_some() {
        y += 116.0 + 10.0;
    }
    if h.timer {
        y += timer_height(st, ctx) + 10.0;
    }
    if tab(st).is_some() {
        y += 36.0 + 10.0 + list_height(st, scroll_page) + 10.0;
    }
    if h.calendar {
        y += 34.0 + 22.0 + weeks(st) as f32 * 40.0 + 8.0 + agenda_height(st) + 8.0 + 40.0;
    }
    y + PAD
}

fn scroll_page(st: &State, ctx: Ctx) -> bool {
    height(st, ctx, false) > ctx.h - 90.0
}

const MESSAGE: f32 = 88.0;
const HUB_PAD: f32 = 16.0;
const HEADER: f32 = 44.0;

fn hub_size(st: &State, ctx: Ctx) -> (f32, f32) {
    let rows = if !st.cfg.home.notifications { 0 } else { st.notes.len().min(4) };
    let messages = if rows == 0 { 134.0 } else { rows as f32 * MESSAGE };
    let width = 416.0_f32.min((ctx.w - 24.0).max(1.0));
    let limit = crate::layout::panel_height(st, ctx);
    let controls = super::quick_actions::height(st, limit, width - HUB_PAD * 2.);
    let fixed = HUB_PAD * 2.0 + HEADER + controls;
    let visible = ((limit - fixed) / MESSAGE).floor();
    let messages = if rows > 0 && visible >= 1.0 { messages.min(visible * MESSAGE) } else { messages };
    (width, (fixed + messages).min(limit))
}

fn hub(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(HUB_PAD, HUB_PAD);
    let mut head = a.cut_top(36.0);
    for (glyph, label, act) in [
        (g::SETTINGS, tr("Notification settings"), Act::Open(What::Settings(Page::Alerts))),
        (g::CALENDAR, tr("Calendar and widgets"), Act::HomeOverview),
        (g::WINDOW, tr("Windows Action Center"), Act::OpenActionCentre),
    ] {
        ui.icon_button(head.cut_right(36.0).center(32.0, 32.0), glyph, label, act).tip = Some(label.into());
    }
    clear_button(ui, &mut head);
    let count = st.unread();
    let heading = tr("Notifications");
    let mut title = if count > 0 { format!("{heading}  {count}") } else { heading.into() };
    if count > st.notes.len() {
        let pages = format!("{} / {count}", st.notes.len());
        let long = format!("{heading}  {pages}");
        title = if ui.p.measure(&long, 16., 600) < head.w - 6. { long } else { pages };
    }
    let size = if ui.p.measure(&title, 17., 600) > head.w - 6. { 14.0 } else { 17.0 };
    ui.text(&title, head.inset(3.0, 0.0), size, 600, c.text);
    a.cut_top(HEADER - 36.0);

    let limit = crate::layout::panel_height(st, ui.ctx);
    let controls = super::quick_actions::height(st, limit, a.w);
    let mut foot = a.cut_bottom(controls);
    if st.cfg.home.notifications && st.notes.is_empty() && matches!(st.note_status, NoteStatus::Checking | NoteStatus::Unavailable) {
        if st.note_status == NoteStatus::Unavailable {
            let action = a.cut_bottom(32.);
            if a.h >= 78. {
                ui.empty(a, g::BELL, tr("Could not read notifications"), tr("Open the Windows Action Center with Win+A."));
            }
            ui.button(action, None, tr("Try again"), Kind::Normal, Act::RefreshNotes);
        } else {
            ui.center(tr("Checking notifications…"), a, 13., 400, c.dim);
        }
    } else if !st.cfg.home.notifications || st.note_status == NoteStatus::Denied {
        let (label, act) = if !st.cfg.home.notifications {
            (tr("Notification settings"), Act::Open(What::Settings(Page::Alerts)))
        } else if st.asked_for_notes {
            (tr("Open settings"), Act::Url("ms-settings:privacy-notifications".into()))
        } else {
            (tr("Allow access"), Act::NotificationAccess)
        };
        let row = a.cut_bottom(32.0);
        if a.h >= 78.0 {
            ui.empty(a, g::BELL, tr("Windows is not sharing notifications"), tr("Allow access to show messages here."));
        }
        ui.button(row, Some(g::BELL), label, Kind::Normal, act);
    } else if st.notes.is_empty() {
        if a.h >= 78.0 {
            ui.empty(a, g::BELL, tr("No notifications"), tr("Enjoy the quiet"));
        }
    } else if a.h >= 1.0 {
        ui.out.body = Some((a, st.notes.len() as f32 * MESSAGE));
    }
    foot.cut_top(12.0);
    ui.p.fill(foot.cut_top(1.0), 0.0, c.line);
    foot.cut_top(11.0);
    let overflow = super::quick_actions::draw(ui, &mut foot, limit);
    foot.cut_top(10.0);
    let mut brightness = foot.cut_top(34.0);
    if let Some(display) = super::quick::brightness(st, ui.ctx) {
        let value = brightness.cut_right(52.0);
        ui.right(&super::bar::percent(display.level), value, 12.5, 600, c.dim);
        ui.slider(brightness, display.level, Some(g::SUN), tr("Brightness"), Slide::Brightness(display.monitor));
    } else {
        super::quick::display_shortcut(ui, brightness);
    }
    foot.cut_top(12.0);
    let mut volume = foot.cut_top(34.0);
    if st.sound.device.is_empty() {
        ui.button(volume, Some(g::SETTINGS), tr("No output"), Kind::Normal, Act::Url("ms-settings:sound".into()));
    } else {
        let value = volume.cut_right(52.0);
        ui.right(&super::bar::percent(st.sound.volume), value, 12.5, 600, c.dim);
        ui.slider(volume, st.sound.volume, Some(super::bar::volume_glyph(st)), tr("Volume"), Slide::Volume);
    }
    foot.cut_top(10.0);
    let time = st.clock(minutes(st.now));
    let time_width = ui.p.measure(&time, 13., 600).ceil() + 12.;
    ui.right(&time, foot.cut_right(time_width).inset(3., 0.), 13., 600, c.text);
    let edit = tr("Edit quick actions");
    ui.icon_button(foot.cut_right(32.).center(28., 28.), g::EDIT, edit, Act::QuickEditor).tip = Some(edit.into());
    if let Some(shown) = overflow {
        let more = tr("More quick actions");
        ui.icon_button(foot.cut_right(32.).center(28., 28.), g::MORE, more, Act::Open(What::Menu(Menu::MoreQuick(shown)))).tip = Some(more.into());
    }
    ui.text(&capital(&long_date(st.today())), foot.inset(3.0, 0.0), 12.0, 500, c.dim);
}

fn clear_button(ui: &mut Ui, row: &mut Rect) {
    if ui.st.cfg.home.notifications && ui.st.note_status == NoteStatus::Ready && !ui.st.notes.is_empty() {
        let r = row.cut_right(36.0).center(32.0, 32.0);
        if ui.st.clearing_notes {
            ui.p.icon(g::DELETE, r, 15.0, ui.c.faint);
            return;
        }
        let label = format!("{} · {}", tr("Clear all Windows notifications"), ui.st.unread());
        let spot = ui.icon_button(r, g::DELETE, &label, Act::ClearNotifications);
        spot.tip = Some(label);
    }
}

fn note_card(ui: &mut Ui, note: &smooth_platform::notify::Note, card: Rect, compact: bool, pixels_only: bool) -> Option<Rect> {
    let c = ui.c;
    let swipe = ui.st.note_swipe.filter(|s| s.key == (note.id, note.revision));
    let dx = swipe.map_or(0.0, |s| s.dx);
    let close = rect(card.right() - 31.0, card.y + 5.0, 24.0, 24.0);
    if !pixels_only {
        // Hit targets stay fixed while the content follows the pointer.
        let hit = ui.owned_spot(card, format!("{} · {}. {}", note.app, note.title, note.body), 10.0, Act::NoteOpen(note.id, note.revision));
        hit.alt = Act::Open(What::Menu(Menu::Notification(note.id, note.revision)));
        if swipe.is_some() {
            hit.glow = None;
        }
        let label = tr("Dismiss notification");
        let remove = ui.owned_spot(close, format!("{label} · {} · {}", note.app, note.title), 8.0, Act::NoteRemove(note.id, note.revision));
        remove.tip = Some(label.into());
    }
    if !ui.p.sees(card) {
        return None;
    }
    if dx.abs() >= 26.0 {
        let x = if dx > 0.0 { card.x } else { card.right() - dx.abs() };
        let exposed = rect(x, card.y, dx.abs(), card.h);
        let ready = swipe.is_some_and(NoteSwipe::ready);
        ui.p.fill(exposed.inset(2.0, 0.0), 9.0, c.accent.alpha(if ready { 0.18 } else { 0.06 }));
        ui.p.icon(g::DELETE, exposed, 16.0, if ready { c.accent } else { c.dim });
    }
    let face = card.offset(dx, 0.0);
    if !compact || swipe.is_some() {
        ui.p.fill(face, 10.0, c.card);
    }
    ui.p.icon(g::CLOSE, close.offset(dx, 0.0), 12.0, c.dim);
    Some(face)
}

fn single_line(text: &str) -> std::borrow::Cow<'_, str> {
    if text.contains(['\r', '\n']) {
        text.replace(['\r', '\n'], " ").into()
    } else {
        text.into()
    }
}

pub(super) fn messages(ui: &mut Ui, pixels_only: bool) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    if st.notes.len() as f32 * MESSAGE + HEADER + HUB_PAD * 2.0 + super::quick_actions::height(st, crate::layout::panel_height(st, ui.ctx), a.w) > hub_size(st, ui.ctx).1 {
        a.w -= 8.0;
    }
    for note in &st.notes {
        let card = a.cut_top(MESSAGE).inset(1.0, 3.0);
        let Some(card) = note_card(ui, note, card, false, pixels_only) else { continue };
        let mut r = card.inset(12.0, 8.0);
        let icon = r.cut_left(32.0);
        ui.sender(note, rect(icon.x, icon.y + 2.0, 32.0, 32.0));
        r.cut_left(12.0);
        let mut name = r.cut_top(17.0);
        name.cut_right(24.0);
        ui.right(&ago(st, note.at), name.cut_right(76.0), 11.5, 400, c.faint);
        ui.text(&note.app, name, 11.5, 600, c.dim);
        let title = if note.title.is_empty() { &note.app } else { &note.title };
        ui.text(title, r.cut_top(21.0), 13.0, 600, c.text);
        ui.text(&single_line(&note.body), r, 12.5, 400, c.dim);
    }
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    if !st.home_overview {
        return hub_size(st, ctx);
    }
    (W.min(ctx.w - 24.0), height(st, ctx, scroll_page(st, ctx)).min(ctx.h - 90.0))
}

pub fn draw(ui: &mut Ui) {
    if !ui.st.home_overview {
        return hub(ui);
    }
    if scroll_page(ui.st, ui.ctx) {
        ui.out.body = Some((ui.p.area(), height(ui.st, ui.ctx, true)));
        return;
    }
    content(ui, false);
}

fn content(ui: &mut Ui, scroll_page: bool) {
    let (st, c) = (ui.st, ui.c);
    let h = &st.cfg.home;
    let mut a = ui.p.area().inset(PAD, PAD);
    let mut head = a.cut_top(50.0);
    a.cut_top(12.0);
    ui.icon_button(head.cut_left(36.0).center(32.0, 32.0), g::BACK, tr("Back"), Act::HomeOverview);
    let set = head.cut_right(36.0);
    ui.icon_button(set.center(34.0, 34.0), g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General)));
    if let Some(r) = st.update.newer() {
        let b = head.cut_right(36.0).center(30.0, 30.0);
        ui.p.fill(b, 15.0, c.accent.alpha(0.18));
        ui.p.icon(g::DOWNLOAD, b, 14.0, c.accent);
        ui.spot(b, &tr("Update to {}").replace("{}", &r.version.to_string()), 15.0, Act::Open(What::Update));
        head.cut_right(8.0);
    }
    let time = st.clock(minutes(st.now));
    let w = ui.p.measure(&time, 30.0, 600) + 6.0;
    ui.right(&time, head.cut_right(w), 30.0, 600, c.text);
    head.cut_right(10.0);
    let title = if st.cfg.general.name.trim().is_empty() { tr("Home").to_string() } else { greeting(st) };
    ui.text(&title, rect(head.x, head.y + 2.0, head.w, 26.0), 19.0, 600, c.text);
    ui.text(&capital(&long_date(st.today())), rect(head.x, head.y + 28.0, head.w, 18.0), 12.5, 400, c.dim);

    if h.media && st.track.is_some() {
        media(ui, a.cut_top(116.0));
        a.cut_top(10.0);
    }
    if h.timer {
        timer(ui, a.cut_top(timer_height(st, ui.ctx)));
        a.cut_top(10.0);
    }
    if let Some(on) = tab(st) {
        let items: Vec<_> = tabs(st)
            .into_iter()
            .map(|t| {
                let (name, n) = match t {
                    Tab::Stash => (tr("Stash"), 0),
                    Tab::Todo => (tr("To do"), st.todos.iter().filter(|t| !t.done).count()),
                    Tab::Notes => (tr("Notifications"), st.unread()),
                };
                (if n > 0 { format!("{name}  {n}") } else { name.to_string() }, t == on, Act::Tab(t))
            })
            .collect();
        ui.segments(a.cut_top(36.0), &items);
        a.cut_top(10.0);
        let mut list = a.cut_top(list_height(st, scroll_page));
        a.cut_top(10.0);
        if on == Tab::Todo {
            ui.field(list.cut_bottom(36.0), Field::Todo, tr("Add a to-do"), Some(g::ADD), 13.0);
            list.cut_bottom(6.0);
        }
        if on == Tab::Notes {
            let mut open = list.cut_bottom(32.0);
            clear_button(ui, &mut open);
            ui.button(open, Some(g::BELL), tr("Windows Action Center"), Kind::Normal, Act::OpenActionCentre);
            list.cut_bottom(8.0);
        }
        let rows = rows(st, on);
        if rows == 0 {
            match on {
                Tab::Stash => ui.empty(list, g::STASH, tr("Nothing here yet"), tr("What you copy waits here for you")),
                Tab::Todo => ui.empty(list, g::TODO, tr("All done"), tr("Write down what you must not forget")),
                Tab::Notes if st.note_status == NoteStatus::Unavailable => {
                    let action = list.cut_bottom(32.);
                    ui.empty(list, g::BELL, tr("Could not read notifications"), tr("Open the Windows Action Center with Win+A."));
                    ui.button(action, None, tr("Try again"), Kind::Quiet, Act::RefreshNotes);
                }
                Tab::Notes if st.note_status == NoteStatus::Checking => ui.center(tr("Checking notifications…"), list, 13., 400, c.dim),
                Tab::Notes if st.note_status == NoteStatus::Denied => {
                    let action = list.cut_bottom(32.0);
                    ui.empty(list, g::BELL, tr("Windows is not sharing notifications"), tr("Allow access to show messages here."));
                    let (label, act) = if st.asked_for_notes { (tr("Open settings"), Act::Url("ms-settings:privacy-notifications".into())) } else { (tr("Allow access"), Act::NotificationAccess) };
                    ui.button(action, None, label, Kind::Quiet, act);
                }
                Tab::Notes => ui.empty(list, g::BELL, tr("No notifications"), tr("Enjoy the quiet")),
            }
        } else {
            if scroll_page {
                list_rows(ui, list);
            } else {
                let extra = if on == Tab::Stash { 34.0 } else { 0.0 };
                ui.out.body = Some((list, rows as f32 * row_height(on) + extra));
            }
        }
    }
    if h.calendar {
        calendar(ui, a);
    }
}

/// The left module always owns playback. Opening it does not change the
/// selected tab, notification state or controls of the clock panel.
pub(super) fn player(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let Some(t) = st.track.as_ref() else { return };
    let mut r = ui.p.area().inset(16.0, 12.0);
    let mut top = r.cut_top(62.0);
    let cover = top.cut_left(62.0);
    if let Some(k) = &st.cover {
        ui.p.image(&k.1, cover, 10.0, 1.0);
    } else {
        ui.p.fill(cover, 10.0, c.card);
        ui.picture(&IconRef::App(t.app.clone()), cover.center(36.0, 36.0));
    }
    top.cut_left(12.0);
    let hide = top.cut_right(32.0).center(32.0, 32.0);
    let hint = tr("Hide player on the bar");
    ui.icon_button(hide, g::HIDE, hint, Act::HidePlayer).tip = Some(hint.into());
    top.cut_right(6.0);
    ui.text(&t.title, rect(top.x, top.cy() - 22.0, top.w, 23.0), 14.5, 600, c.text);
    let artist = if t.artist.is_empty() { st.app_name(&t.app) } else { t.artist.clone() };
    ui.text(&artist, rect(top.x, top.cy() + 2.0, top.w, 19.0), 12.5, 400, c.dim);
    let mut line = r.cut_top(34.0);
    if t.duration > 0.0 {
        let now = t.now();
        let width = if t.duration >= 3600.0 { 60.0 } else { 42.0 };
        ui.text(&countdown(now as i64), line.cut_left(width), 11.5, 400, c.dim);
        ui.right(&countdown(t.duration as i64), line.cut_right(width), 11.5, 400, c.dim);
        seek(ui, t, line.inset(6.0, 4.0), music_color(st));
    } else {
        ui.p.fill(line.center(line.w, 1.0), 0.5, c.track);
    }
    use smooth_platform::media::{Button, Cmd};
    let command = |button| Cmd::Control(t.generation, button);
    transport_keys(
        ui,
        r,
        t.playing,
        t.can_prev.then(|| command(Button::Previous)),
        t.can_play_pause.then(|| command(if t.playing { Button::Pause } else { Button::Play })),
        t.can_next.then(|| command(Button::Next)),
    );
    if t.sources > 1 {
        let other = tr("Another player");
        ui.icon_button(r.cut_right(32.0).center(32.0, 32.0), g::CAST, other, Act::Media(Cmd::Other(t.generation))).tip = Some(other.into());
    }
}

fn seek(ui: &mut Ui, t: &smooth_platform::media::Track, line: Rect, tint: smooth_core::color::Color) {
    let bar = rect(line.x, line.cy() - 2.0, line.w, 4.0);
    let v = (t.now() / t.duration).clamp(0.0, 1.0) as f32;
    ui.p.fill(bar, 2.0, ui.c.track);
    ui.p.fill(rect(bar.x, bar.y, (bar.w * v).max(4.0), 4.0), 2.0, tint);
    if t.can_seek {
        ui.p.circle(bar.x + bar.w * v, bar.cy(), 5.0, tint.mix(ui.c.text, 0.3));
        let s = ui.spot(line, tr("Position"), 0.0, Act::Slide(Slide::Seek));
        s.role = Role::Slider;
        s.glow = None;
        s.value = v;
    }
}

fn media(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(t) = &st.track else { return };
    let tint = music_color(st);
    ui.p.fill(r, 10.0, c.card);
    let mut a = r.inset(12.0, 12.0);
    let edge = if a.w < 266.0 { 64.0 } else { 92.0 };
    let cover = a.cut_left(edge).center(edge, edge);
    match &st.cover {
        Some(k) => ui.p.image(&k.1, cover, 13.0, 1.0),
        None => {
            ui.p.fill(cover, 13.0, c.track);
            ui.picture(&IconRef::App(t.app.clone()), cover.center(44.0, 44.0));
        }
    }
    a.cut_left(14.0);
    let mut top = a.cut_top(40.0);
    if t.sources > 1 {
        let b = top.cut_right(30.0);
        ui.icon_button(rect(b.x, b.y, 28.0, 28.0), g::CAST, tr("Another player"), Act::Media(smooth_platform::media::Cmd::Other(t.generation)));
    }
    ui.text(&t.title, rect(top.x, top.y, top.w, 21.0), 14.5, 600, c.text);
    ui.text(if t.artist.is_empty() { tr("Unknown artist") } else { &t.artist }, rect(top.x, top.y + 20.0, top.w, 18.0), 12.5, 400, c.dim);
    let mut keys = a.cut_bottom(32.0);
    let now = t.now();
    if t.duration > 0.0 {
        let line = rect(a.x, a.y + 3.0, a.w, 14.0);
        seek(ui, t, line, tint);
        if keys.w >= 240.0 {
            ui.text(&countdown(now as i64), keys.cut_left(56.0), 11.5, 400, c.dim);
            ui.right(&countdown(t.duration as i64), keys.cut_right(56.0), 11.5, 400, c.dim);
        }
    }
    use smooth_platform::media::{Button, Cmd};
    let command = |button| Cmd::Control(t.generation, button);
    transport_keys(
        ui,
        keys,
        t.playing,
        t.can_prev.then(|| command(Button::Previous)),
        t.can_play_pause.then(|| command(if t.playing { Button::Pause } else { Button::Play })),
        t.can_next.then(|| command(Button::Next)),
    );
}

pub(super) fn transport_keys(
    ui: &mut Ui,
    keys: Rect,
    playing: bool,
    prev: Option<smooth_platform::media::Cmd>,
    toggle: Option<smooth_platform::media::Cmd>,
    next: Option<smooth_platform::media::Cmd>,
) {
    let c = ui.c;
    let m = keys.center(128.0, 32.0);
    let [p, k, n] = [0.0, 48.0, 96.0].map(|x| rect(m.x + x, m.y, 32.0, 32.0));
    if let Some(cmd) = prev {
        ui.icon_button(p, g::PREV, tr("Previous"), Act::Media(cmd));
    }
    if let Some(cmd) = toggle {
        ui.p.circle(k.cx(), k.cy(), 16.0, c.text);
        let ink = if c.dark { smooth_core::color::rgb(0x111114) } else { smooth_core::color::Color::WHITE };
        ui.p.icon(if playing { g::PAUSE } else { g::PLAY }, k, 14.0, ink);
        ui.spot(k, if playing { tr("Pause") } else { tr("Play") }, 16.0, Act::Media(cmd));
    }
    if let Some(cmd) = next {
        ui.icon_button(n, g::NEXT, tr("Next"), Act::Media(cmd));
    }
}

fn timer(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    ui.card(r);
    let mut a = r.inset(10.0, 9.0);
    if let Some(t) = &st.timer {
        let left = t.left().as_secs_f32();
        let ring = a.cut_left(34.0);
        ui.p.ring(ring.cx(), ring.cy(), 13.0, 3.2, left / t.total.max(1) as f32, c.accent, c.track);
        a.cut_left(10.0);
        ui.text(&countdown(left.ceil() as i64), a.cut_left(86.0), 20.0, 600, c.text);
        ui.icon_button(a.cut_right(34.0), g::CLOSE, tr("End"), Act::TimerStop);
        a.cut_right(4.0);
        let (gl, l) = if t.paused.is_some() { (g::PLAY, tr("Resume")) } else { (g::PAUSE, tr("Pause")) };
        ui.icon_button(a.cut_right(34.0), gl, l, Act::TimerPause);
        ui.text(if t.focus { tr("Focus") } else { tr("Timer") }, a, 12.5, 400, c.dim);
        return;
    }
    let stacked = a.h > 40.0;
    let mut keys = if stacked { a.cut_bottom(34.0) } else { a };
    let compact = keys.w < 260.0;
    let focus = keys.cut_right(if compact { 98.0 } else { 118.0 });
    let preset = ((keys.w - 12.0) / 2.0).clamp(0.0, 65.0);
    let m = st.cfg.home.focus_minutes;
    ui.button(focus, (!compact).then_some(g::FOCUS), &format!("{} {m}", tr("Focus")), Kind::Primary, Act::Focus);
    keys.cut_right(6.0);
    let unit = if smooth_core::i18n::russian() { "мин" } else { "min" };
    for n in [15, 5] {
        ui.button(keys.cut_right(preset), None, &format!("{n} {unit}"), Kind::Normal, Act::Timer(n * 60)).label = format!("{} {n} {unit}", tr("Timer"));
        keys.cut_right(6.0);
    }
    a = if stacked { a.cut_top(34.0) } else { keys };
    ui.spot(a, tr("Set a timer"), 10.0, Act::Field(Field::Timer)).role = Role::Field;
    ui.p.icon(g::TIMER, a.cut_left(20.0), 15.0, c.dim);
    a.cut_left(6.0);
    ui.edit(a, Field::Timer, tr("Timer: 1h 30…"), 13.0);
}

fn rows(st: &State, t: Tab) -> usize {
    match t {
        Tab::Stash => st.stash.items.len(),
        Tab::Todo => st.todos.len(),
        Tab::Notes => st.notes.len(),
    }
}
fn row_height(t: Tab) -> f32 {
    match t {
        Tab::Stash => 46.0,
        Tab::Todo => 36.0,
        Tab::Notes => 62.0,
    }
}
pub fn ago(st: &State, utc: i64) -> String {
    let s = (super::bar::utc(st) - utc).max(0);
    match s {
        0..=59 => tr("now").into(),
        60..=3599 if smooth_core::i18n::russian() => format!("{} мин", s / 60),
        3600..=86399 if smooth_core::i18n::russian() => format!("{} ч", s / 3600),
        60..=3599 => format!("{} min", s / 60),
        3600..=86399 => format!("{} h", s / 3600),
        _ => smooth_core::i18n::plural((s / 86400) as u64, "day", "days", ["dzień", "dni", "dni"]),
    }
}

pub fn body(ui: &mut Ui) {
    if !ui.st.home_overview {
        return messages(ui, false);
    }
    if scroll_page(ui.st, ui.ctx) {
        content(ui, true);
    } else {
        list_rows(ui, ui.p.area());
    }
}

fn list_rows(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(t) = tab(st) else { return };
    let h = row_height(t);
    match t {
        Tab::Stash => {
            for i in &st.stash.items {
                let mut r = a.cut_top(h);
                let hit = rect(r.x, r.y + 1.0, r.w, h - 2.0);
                let title = super::clips::title(i);
                let sub = if matches!(i.kind, StashKind::Code { .. }) { super::clips::about(i) } else { String::new() };
                let s = ui.spot(hit, &format!("{}: {title}", tr("Copy")), 12.0, Act::StashCopy(i.id));
                s.alt = Act::Open(What::Menu(Menu::Stash(i.id)));
                s.take = Some(i.id);
                r.cut_left(6.0);
                super::clips::tile(ui, i, r.cut_left(34.0).center(34.0, 34.0), 9.0);
                r.cut_left(10.0);
                ui.icon_button(r.cut_right(30.0).center(28.0, 28.0), g::CLOSE, tr("Delete"), Act::StashDelete(i.id));
                if i.pinned {
                    ui.p.icon(g::PIN, r.cut_right(20.0), 12.0, c.accent);
                }
                ui.right(&ago(st, i.at), r.cut_right(58.0), 11.5, 400, c.faint);
                r.cut_right(8.0);
                if sub.is_empty() {
                    ui.text(&title, r, 13.0, 400, c.text);
                } else {
                    ui.text(&title, rect(r.x, r.y + 5.0, r.w, 20.0), 14.0, 600, c.text);
                    ui.text(&sub, rect(r.x, r.y + 24.0, r.w, 16.0), 11.5, 400, c.dim);
                }
            }
            let [more, clear] = a.center(a.w.min(340.0), 28.0).columns(2, 8.0)[..] else { return };
            ui.button(more, None, tr("Show everything"), Kind::Quiet, Act::Open(What::Clips));
            ui.button(clear, None, tr("Clear everything"), Kind::Quiet, Act::StashClear);
        }
        Tab::Todo => {
            for (i, t) in st.todos.iter().enumerate() {
                let mut r = a.cut_top(h);
                let hit = rect(r.x, r.y + 1.0, r.w, h - 2.0);
                let s = ui.spot(hit, &t.text, 10.0, Act::TodoDone(i));
                s.role = Role::Toggle(t.done);
                r.cut_left(8.0);
                let b = r.cut_left(20.0).center(18.0, 18.0);
                if t.done {
                    ui.p.fill(b, 6.0, c.accent);
                    ui.p.icon(g::CHECK, b, 11.0, c.on_accent);
                } else {
                    ui.p.stroke(b, 6.0, 1.6, c.faint);
                }
                r.cut_left(10.0);
                ui.icon_button(r.cut_right(30.0).center(26.0, 26.0), g::CLOSE, tr("Delete"), Act::TodoDelete(i));
                ui.text(&t.text, r, 13.0, 400, if t.done { c.faint } else { c.text });
            }
        }
        Tab::Notes => {
            for n in &st.notes {
                let hit = a.cut_top(h).inset(0.0, 1.0);
                let Some(mut r) = note_card(ui, n, hit, true, false) else { continue };
                r.cut_left(8.0);
                ui.sender(n, r.cut_left(34.0).center(32.0, 32.0));
                r.cut_left(10.0);
                r.cut_right(34.0);
                ui.right(&ago(st, n.at), rect(r.right() - 60.0, r.y + 8.0, 56.0, 16.0), 11.5, 400, c.faint);
                ui.text(if n.title.is_empty() { &n.app } else { &n.title }, rect(r.x, r.y + 6.0, r.w - 64.0, 20.0), 13.0, 600, c.text);
                let body = single_line(if n.body.is_empty() { &n.app } else { &n.body });
                ui.p.text(&body, rect(r.x, r.y + 25.0, r.w, 32.0), smooth_compose::TextStyle { size: 12.0, weight: 400, align: Align::Left, color: c.dim, wrap: true });
            }
        }
    }
}

fn calendar(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let monday = st.cfg.general.week_starts_monday;
    let today = st.today();
    let mut head = a.cut_top(34.0);
    let step = |n: i64| Act::Day(if st.month { st.day.add_months(n as i32) } else { st.day.add(n * 7) });
    ui.icon_button(head.cut_right(30.0).center(28.0, 28.0), g::RIGHT, tr("Later"), step(1));
    ui.icon_button(head.cut_right(30.0).center(28.0, 28.0), g::LEFT, tr("Earlier"), step(-1));
    if st.day != today {
        ui.button(head.cut_right(68.0).inset(2.0, 3.0), None, tr("Today"), Kind::Normal, Act::Day(today));
    }
    let title = format!("{} {}", month(st.day.m), st.day.y);
    let w = ui.p.measure(&title, 14.0, 600) + 34.0;
    let mut t = head.cut_left(w);
    ui.spot(t.inset(-4.0, 3.0), tr("Whole month"), 9.0, Act::Month).role = Role::Toggle(st.month);
    ui.p.icon(g::DOWN, t.cut_right(20.0), 10.0, c.dim);
    ui.text(&title, t, 14.0, 600, c.text);

    let first = if st.month { smooth_core::date::Date::new(st.day.y, st.day.m, 1) } else { st.day }.week_start(monday);
    let names = a.cut_top(22.0).columns(7, 4.0);
    for (i, r) in names.into_iter().enumerate() {
        ui.center(weekday_short(first.add(i as i64).weekday()).trim_end_matches('.'), r, 11.5, 400, c.faint);
    }
    for week in 0..weeks(st) {
        for (i, r) in a.cut_top(40.0).inset(0.0, 1.0).columns(7, 4.0).into_iter().enumerate() {
            let d = first.add((week * 7 + i) as i64);
            let on = d == st.day;
            let q = r.center(36.0, 36.0);
            if on {
                ui.p.fill(q, 12.0, c.accent);
            } else if d == today {
                ui.p.stroke(q, 12.0, 1.5, c.accent);
            }
            let col = if on {
                c.on_accent
            } else if st.month && d.m != st.day.m {
                c.faint
            } else {
                c.text
            };
            ui.center(&d.d.to_string(), rect(q.x, q.y - 1.0, q.w, q.h - 4.0), 13.5, 600, col);
            let count = st.agenda(d).len().min(3);
            for k in 0..count {
                let n = count as f32;
                ui.p.circle(q.cx() + (k as f32 - (n - 1.0) / 2.0) * 5.0, q.bottom() - 6.5, 1.7, if on { c.on_accent } else { c.accent });
            }
            ui.spot(q, &long_date(d), 12.0, Act::Day(d)).role = Role::Radio(on);
        }
    }
    a.cut_top(8.0);
    let list = st.agenda(st.day);
    if list.is_empty() {
        ui.text(tr("Nothing planned"), a.cut_top(40.0).inset(4.0, 0.0), 13.0, 400, c.dim);
    }
    for (i, (start, end, title, place, own)) in list.iter().take(4).enumerate() {
        let mut r = a.cut_top(40.0).inset(0.0, 2.0);
        ui.p.fill(r, 11.0, c.card);
        let all_day = end - start >= 86400 || minutes(*start) == 0 && (own.is_some() || end > start && minutes(*end) == 0);
        let past = if all_day { st.day < today } else { *end.max(start) < st.now };
        ui.p.fill(rect(r.x + 7.0, r.y + 8.0, 3.0, r.h - 16.0), 1.5, if past { c.faint } else { c.accent });
        r.cut_left(18.0);
        let when = if all_day { tr("All day").to_string() } else { clock(minutes(*start), st.h24()) };
        ui.text(&when, r.cut_left(62.0), 12.5, 600, c.dim);
        if let Some(k) = own {
            ui.icon_button(r.cut_right(32.0).center(26.0, 26.0), g::CLOSE, tr("Delete"), Act::EventDelete(*k));
        }
        if i == 3 && list.len() > 4 {
            ui.right(&format!("+{}", list.len() - 4), r.cut_right(34.0).inset(6.0, 0.0), 12.0, 600, c.dim);
        }
        let w = ui.p.measure(title, 13.0, 400).min(r.w);
        ui.text(title, r, 13.0, 400, if past { c.dim } else { c.text });
        if !place.is_empty() && r.w - w > 60.0 {
            ui.text(place, rect(r.x + w + 10.0, r.y, r.w - w - 18.0, r.h), 12.0, 400, c.faint);
        }
    }
    a.cut_top(8.0);
    let hint = if st.day == today { tr("Add to today: lunch 13:00") } else { tr("Add to this day: lunch 13:00") };
    ui.field(a.cut_top(40.0), Field::Agenda, hint, Some(g::ADD), 13.0);
}
