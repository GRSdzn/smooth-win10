//! The panels that open above the smaller islands.
use super::bar::*;
use crate::state::*;
use crate::ui::*;
use smooth_core::config::{Count, Island, Seat, WindowPreview};
use smooth_core::date::{span, Date, DAY};
use smooth_core::i18n::{capital, plural, tr, weekday, weekday_short};
use smooth_core::usage::{seats, Plan, Window};
use smooth_core::{rect, Rect};
use smooth_platform::media::{Button, Cmd, Player};
use smooth_platform::wins::Win;

const PAD: f32 = 18.0;
const TOP: usize = 6;
const STATS_PAD: f32 = 14.0;
const GRAPH: f32 = 58.0;
const PROCESS_ROW: f32 = 32.0;
const DISK_ROW: f32 = 76.;
const TRANSPORT: f32 = 44.0;
/// One window among those of an app.
pub const PREVIEW: (f32, f32) = (192.0, HEADER + 108.0);
pub const SHOT_RADIUS: f32 = 8.0;
const FRAME: f32 = 6.0;
const GUTTER: f32 = 6.0;
const ROW_H: f32 = 32.0;
const HEADER: f32 = 30.0;
const CORNER: f32 = 10.0;

#[derive(Debug)]
struct Grid {
    size: (f32, f32),
    // Zero uses a scrollable window list. The titles and close targets must
    // stay usable even if an app owns hundreds of windows on a small screen.
    cols: usize,
}

fn grid(count: usize, ctx: Ctx, max_height: f32, transport: bool, mode: WindowPreview) -> Grid {
    let n = count.max(1);
    let width = (ctx.w - 2.0 * crate::layout::MARGIN).max(1.0);
    let keys = if transport { TRANSPORT } else { 0.0 };
    let pad = 2.0 * FRAME;
    let available = (width - pad).max(1.0);
    let max_cols = (((available + GUTTER) / (PREVIEW.0 + GUTTER)).floor() as usize).clamp(1, 4);
    let rows = n.div_ceil(max_cols);
    let cols = n.div_ceil(rows);
    let height = (max_height - pad - keys).max(1.0);
    if mode == WindowPreview::List || rows > 2 || available < 184.0 || height < (116.0 + GUTTER) * rows as f32 - GUTTER {
        return Grid { size: (width.min(296.0), (n as f32 * ROW_H + pad + keys).min(max_height)), cols: 0 };
    }
    let h = (PREVIEW.1 + GUTTER) * rows as f32 - GUTTER;
    let w = (PREVIEW.0 + GUTTER) * cols as f32 - GUTTER;
    Grid { size: ((w + pad).min(width), (h + pad + keys).min(max_height)), cols }
}

fn window_grid(st: &State, ctx: Ctx, n: usize, keys: bool) -> Grid {
    let reserve = (crate::layout::tallest(st, ctx) + crate::layout::MARGIN + 16.0).max(90.0);
    grid(n, ctx, (ctx.h - reserve).max(1.0), keys, st.cfg.bar.window_preview)
}

pub fn size(st: &State, ctx: Ctx, w: &What) -> (f32, f32) {
    let max = ctx.h - 90.0;
    match w {
        What::Weather => (400.0, 376.0),
        What::Windows(id) => window_grid(st, ctx, st.windows_on(id, ctx.monitor).len(), preview_player(st, id).is_some()).size,
        What::Widget(i) => match i {
            Island::Memory | Island::Cpu => (298.0, STATS_PAD * 2.0 + 30.0 + GRAPH + 8.0 + 28.0 + TOP as f32 * PROCESS_ROW),
            Island::Network => (340.0, PAD * 2.0 + 30.0 + 150.0 + 66.0),
            Island::Disk => (354.0_f32.min((ctx.w - 24.).max(1.)), (PAD * 2. + 76. + st.stats.disks.len().max(1) as f32 * DISK_ROW).min(max).min(580.)),
            Island::Ai => (404.0, (PAD * 2.0 + 34.0 + if plans(st).next().is_none() { 210.0 } else { plans_height(st) - 10.0 }).min(max).min(620.0)),
            Island::Github => (400.0, 260.0),
            Island::ScreenTime => (350.0, PAD * 2.0 + 40.0 + 60.0 + 118.0 + 8.0 + 6.0 * 38.0),
            Island::Wallpaper => (440.0, 460.0f32.min(max)),
            Island::Apps => {
                let n = st.tasks_on(ctx.monitor).len().saturating_sub(ctx.apps).max(1);
                let cols = app_columns(ctx).min(n);
                (cols as f32 * 84.0 + 24.0, (n.div_ceil(cols) as f32 * 86.0 + 24.0).min(max))
            }
            _ => (300.0, 200.0),
        },
        _ => (300.0, 200.0),
    }
}

fn title(ui: &mut Ui, a: &mut Rect, s: &str, right: &str) {
    let mut h = a.cut_top(24.0);
    a.cut_top(6.0);
    let available = (h.w - ui.p.measure(s, 15., 600) - 12.).max(0.);
    let w = (ui.p.measure(right, 12.5, 400) + 4.).min(available);
    ui.right(right, h.cut_right(w), 12.5, 400, ui.c.dim);
    ui.text(s, h, 15.0, 600, ui.c.text);
}

pub fn draw(ui: &mut Ui, w: &What) {
    let (st, c) = (ui.st, ui.c);
    let pad = if matches!(w, What::Widget(Island::Cpu | Island::Memory)) { STATS_PAD } else { PAD };
    let mut a = ui.p.area().inset(pad, pad);
    let i = match w {
        What::Weather => return weather(ui, a),
        What::Windows(id) => return app_windows(ui, id),
        What::Carried(h) => {
            if let Some(w) = st.wins.iter().find(|w| w.hwnd == *h) {
                preview(ui, w, ui.p.area(), Preview::Carried, None);
            }
            return;
        }
        What::Widget(i) => *i,
        _ => return,
    };
    match i {
        Island::Memory => {
            let s = &st.stats;
            let v = if s.mem_total > 0 { s.mem_used as f32 / s.mem_total as f32 } else { 0.0 };
            title(ui, &mut a, tr("Memory"), &format!("{} / {}", bytes(s.mem_used), bytes(s.mem_total)));
            big(ui, &mut a, v, tr("in use"));
            top(ui, a, true);
        }
        Island::Cpu => {
            title(ui, &mut a, tr("Processor"), "");
            let mut r = a.cut_top(GRAPH);
            a.cut_top(8.0);
            ui.card(r);
            r = r.inset(12.0, 10.0);
            ui.text(&percent(st.stats.cpu), r.cut_left(74.0), 21.0, 600, c.text);
            let h = super::chart_tail::<60>(st.cpu.iter().copied());
            ui.p.chart(r, &h, 2.0, load_color(&c, st.stats.cpu), true);
            top(ui, a, false);
        }
        Island::Network => {
            title(ui, &mut a, tr("Network"), if st.net.name.is_empty() { tr("Not connected") } else { &st.net.name });
            let r = a.cut_top(138.0);
            a.cut_top(12.0);
            ui.card(r);
            let peak = st.traffic.iter().flat_map(|t| [t.0, t.1]).chain([st.stats.down as f32, st.stats.up as f32]).fold(64.0 * 1024.0, f32::max);
            for (k, col) in [(0, c.accent), (1, c.good)] {
                let h = super::chart_tail::<60>(st.traffic.iter().map(|t| if k == 0 { t.0 } else { t.1 } / peak));
                ui.p.chart(rect(r.x + 12., r.y + 24., r.w - 24., r.h - 40.), &h, 2.0, col, k == 0);
            }
            ui.right(&speed(peak as f64), rect(r.x, r.y + 5.0, r.w - 10.0, 14.0), 10.5, 400, c.faint);
            for (r, (l, v, col)) in a.columns(2, 10.0).into_iter().zip([(tr("Download"), st.stats.down, c.accent), (tr("Upload"), st.stats.up, c.good)]) {
                ui.card(r);
                ui.p.circle(r.x + 17.0, r.y + 21.0, 4.0, col);
                ui.text(l, rect(r.x + 28.0, r.y + 11.0, r.w - 34.0, 18.0), 12.0, 400, c.dim);
                ui.text(&speed(v), rect(r.x + 14.0, r.y + 31.0, r.w - 20.0, 22.0), 15.0, 600, c.text);
            }
        }
        Island::Disk => {
            let mut head = a.cut_top(30.);
            if let Some(selected) = st.cfg.bar.disk_letter {
                let key = format!("{selected}:  ·  {}", tr("Choose automatically"));
                let width = (ui.p.measure(&key, 12.5, 600) + 32.).min(head.w * 0.72);
                ui.button(head.cut_right(width), None, &key, Kind::Normal, Act::Set(std::rc::Rc::new(|cfg| cfg.bar.disk_letter = None)));
            }
            ui.text(tr("Disks"), head, 15., 600, c.text);
            a.cut_top(6.);
            ui.button(a.cut_bottom(34.), None, tr("Free up space"), Kind::Normal, Act::Url("ms-settings:storagesense".into()));
            a.cut_bottom(6.);
            if st.stats.disks.is_empty() {
                ui.center(tr("No drives available"), a, 12.5, 400, c.dim);
            } else {
                ui.out.body = Some((a, st.stats.disks.len() as f32 * DISK_ROW));
            }
        }
        Island::Ai => limits(ui, a),
        Island::Github => github(ui, a),
        Island::ScreenTime => screen(ui, a),
        Island::Wallpaper => {
            title(ui, &mut a, tr("Wallpaper"), "");
            a.cut_top(4.0);
            let foot = a.cut_bottom(34.0);
            a.cut_bottom(10.0);
            ui.button(foot, None, tr("Personalisation"), Kind::Normal, Act::Url("ms-settings:personalization-background".into()));
            ui.out.body = Some((a, st.wallpapers.len().div_ceil(3) as f32 * 88.0));
        }
        Island::Apps => {
            let tasks = st.tasks_on(ui.ctx.monitor);
            let remaining = tasks.len().saturating_sub(ui.ctx.apps);
            if remaining == 0 {
                ui.center(tr("All apps"), ui.p.area(), 12.0, 400, c.dim);
            } else {
                let height = remaining.div_ceil(app_columns(ui.ctx)) as f32 * 86.0;
                ui.out.body = Some((ui.p.area().inset(12.0, 12.0), height));
            }
        }
        _ => {}
    }
}

fn big(ui: &mut Ui, a: &mut Rect, v: f32, what: &str) {
    let c = ui.c;
    let r = a.cut_top(GRAPH);
    a.cut_top(8.0);
    ui.card(r);
    let mut q = r.inset(12.0, 0.0);
    let ring = q.cut_left(40.0);
    ui.p.ring(ring.cx(), ring.cy(), 17.5, 4.5, v, load_color(&c, v), c.track);
    q.cut_left(12.0);
    let value = percent(v);
    ui.text(&value, q.cut_left(ui.p.measure(&value, 21.0, 600) + 8.0), 21.0, 600, c.text);
    ui.text(what, q, 12.5, 400, c.dim);
}

/// Small loads with a digit after the point, or everything would be 0%.
fn share(v: f32) -> String {
    let p = v * 100.0;
    let s = if p < 9.95 { format!("{p:.1}%") } else { format!("{p:.0}%") };
    if smooth_core::i18n::polish() || smooth_core::i18n::russian() {
        s.replace('.', ",")
    } else {
        s
    }
}
fn top(ui: &mut Ui, mut a: Rect, memory: bool) {
    let (st, c) = (ui.st, ui.c);
    ui.text(if memory { tr("Takes the most memory") } else { tr("Works the hardest") }, a.cut_top(28.0), 12.5, 600, c.dim);
    if st.top.is_empty() {
        let status = if st.top_pending { tr("Measuring usage…") } else { tr("No process data available") };
        ui.text(status, a.cut_top(PROCESS_ROW), 12.5, 400, c.dim);
        return;
    }
    for p in st.top.iter().take(TOP) {
        let mut r = a.cut_top(PROCESS_ROW);
        ui.picture(&IconRef::App(p.exe.clone()), r.cut_left(24.0).center(20.0, 20.0));
        r.cut_left(8.0);
        ui.right(&if memory { bytes(p.memory) } else { share(p.cpu) }, r.cut_right(70.0), 12.5, 600, c.text);

        ui.text(&st.app_name(&p.exe), r, 13.0, 400, c.text);
    }
}

fn weather(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(w) = &st.weather else { return };
    let town = st.cfg.weather.town.as_ref().map_or("", |t| t.name.as_str());
    let mut h = a.cut_top(64.0);
    ui.p.text(sky_glyph(w.sky, w.day), h.cut_left(60.0), Ui::style(42.0, 400, c.text, smooth_compose::Align::Left));
    h.cut_left(8.0);
    ui.text(&degrees(st, w.temp), h.cut_left(84.0), 38.0, 600, c.text);
    ui.right(town, rect(h.x, h.y + 10.0, h.w, 22.0), 15.0, 600, c.text);
    ui.right(sky_name(w.sky), rect(h.x, h.y + 32.0, h.w, 18.0), 12.5, 400, c.dim);
    a.cut_top(8.0);
    let row = a.cut_top(24.0).columns(3, 4.0);
    for (r, (l, v)) in row.into_iter().zip([
        (tr("Feels like"), degrees(st, w.feels)),
        (tr("Wind"), format!("{:.0} {}", w.wind, if smooth_core::i18n::russian() { "км/ч" } else { "km/h" })),
        (tr("Humidity"), format!("{:.0}%", w.humidity)),
    ]) {
        let lw = ui.p.measure(l, 12.0, 400) + 5.0;
        ui.text(l, r, 12.0, 400, c.faint);
        ui.text(&v, rect(r.x + lw, r.y, r.w - lw, r.h), 12.0, 600, c.dim);
    }
    a.cut_top(10.0);
    let hours = a.cut_top(92.0);
    ui.card(hours);
    for (r, (h, t, s, rain)) in hours.inset(8.0, 8.0).columns(7, 0.0).into_iter().zip(w.hours.iter().step_by(2)) {
        ui.center(&st.clock(*h as i64 * 60), rect(r.x, r.y, r.w, 16.0), 10.8, 400, c.faint);
        ui.p.text(sky_glyph(*s, (6..21).contains(h)), rect(r.x, r.y + 18.0, r.w, 24.0), Ui::style(17.0, 400, c.text, smooth_compose::Align::Center));
        ui.center(&degrees(st, *t), rect(r.x, r.y + 43.0, r.w, 18.0), 13.0, 600, c.text);
        ui.center(&if *rain >= 10.0 { format!("{rain:.0}%") } else { String::new() }, rect(r.x, r.y + 61.0, r.w, 14.0), 10.5, 400, c.accent);
    }
    a.cut_top(10.0);
    let (lo, hi) = w.days.iter().take(5).fold((f32::MAX, f32::MIN), |m, d| (m.0.min(d.1), m.1.max(d.2)));
    for (n, (d, l, h, s)) in w.days.iter().take(5).enumerate() {
        let mut r = a.cut_top(27.0);
        let name = if n == 0 { tr("Today").to_string() } else { capital(weekday(d.weekday())) };
        ui.text(&name, r.cut_left(108.0), 13.0, 400, c.text);
        ui.p.text(sky_glyph(*s, true), r.cut_left(34.0), Ui::style(15.0, 400, c.text, smooth_compose::Align::Center));
        ui.right(&degrees(st, *l), r.cut_left(38.0), 12.5, 400, c.dim);
        ui.right(&degrees(st, *h), r.cut_right(36.0), 12.5, 600, c.text);
        let b = rect(r.x + 10.0, r.cy() - 2.5, r.w - 14.0, 5.0);
        let k = (hi - lo).max(1.0);
        ui.p.fill(b, 2.5, c.track);
        ui.p.fill_gradient(rect(b.x + b.w * (l - lo) / k, b.y, (b.w * (h - l) / k).max(5.0), 5.0), 2.5, &[(0.0, c.accent), (1.0, c.warn)], true);
    }
}
fn sky_name(s: smooth_core::feeds::Sky) -> &'static str {
    use smooth_core::feeds::Sky::*;
    match s {
        Clear => tr("Clear"),
        Partly => tr("Partly cloudy"),
        Cloudy => tr("Cloudy"),
        Fog => tr("Fog"),
        Rain => tr("Rain"),
        Snow => tr("Snow"),
        Storm => tr("Storm"),
    }
}

/// What a limit is on, in words.
pub fn window_name(w: &Window) -> String {
    match w.length / DAY {
        _ if !w.label.is_empty() => &w.label,
        _ if w.length == 0 => tr("Limit"),
        0 | 1 => tr("Session"),
        2..=10 => tr("Week"),
        _ => tr("Month"),
    }
    .to_string()
}
/// The accounts of the panel.
fn plans(st: &State) -> impl Iterator<Item = &Plan> {
    st.accounts.iter().zip(seats(&st.cfg.ai, &st.accounts)).filter(|x| x.1 != Seat::Hidden).map(|x| x.0)
}
const HEAD: f32 = 30.0;
const LIMIT: f32 = 44.0;
const LINE: f32 = 20.0;
/// The worst that is about to happen to an account.
fn trouble(p: &Plan, now: i64) -> Option<String> {
    let soon = p.windows.iter().filter(|w| w.used < 99.5).filter_map(|w| Some((w.runs_out(now)?, w)));
    soon.min_by_key(|s| s.0).map(|(s, w)| format!("{}: {} {}", window_name(w), tr("at this pace runs out in"), span(s)))
}
fn plan_height(p: &Plan, now: i64) -> f32 {
    let lines = trouble(p, now).is_some() as u8 + (p.spare > 0) as u8;
    26.0 + HEAD + p.windows.len() as f32 * LIMIT + lines as f32 * LINE + 10.0
}
fn plans_height(st: &State) -> f32 {
    plans(st).map(|p| plan_height(p, utc(st))).sum()
}

fn limits(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    let gear = rect(a.right() - 26.0, a.y - 3.0, 30.0, 30.0);
    let what = if st.cfg.ai.count == Count::Left { tr("what is left") } else { tr("what is used") };
    let w = ui.p.measure(tr("AI limits"), 15.0, 600) + 9.0;
    ui.text(what, rect(a.x + w, a.y + 1.0, a.w - w - 30.0, 24.0), 12.5, 400, ui.c.faint);
    title(ui, &mut a, tr("AI limits"), "");
    ui.icon_button(gear, g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::Ai)));
    a.cut_top(4.0);
    if plans(st).next().is_none() {
        let foot = a.cut_bottom(36.0);
        ui.empty(a, g::BOLT, tr("No numbers yet"), tr("Choose where they should come from"));
        ui.button(foot, None, tr("Choose sources"), Kind::Normal, Act::Open(What::Settings(Page::Ai)));
        return;
    }
    ui.out.body = Some((a, plans_height(st)));
}
fn plan(ui: &mut Ui, r: Rect, p: &Plan) {
    let (st, c, now) = (ui.st, ui.c, utc(ui.st));
    ui.card(r);
    let mut q = r.inset(15.0, 13.0);
    let mut h = q.cut_top(HEAD).inset(0.0, 1.0);
    h.h = 22.0;
    // The program of that service lends its icon, if it is here.
    let app = st.apps.iter().find(|a| a.name.eq_ignore_ascii_case(&p.maker)).or_else(|| st.apps.iter().find(|a| a.name.starts_with(&p.maker)));
    let icon = h.cut_left(22.0);
    match app {
        Some(a) => ui.picture(&IconRef::App(a.id.clone()), icon),
        None => letter(ui.p, &c, &p.maker, icon),
    }
    h.cut_left(9.0);
    if now - p.seen > 1800 {
        let old = format!("{} {}", tr("Last seen"), span(now - p.seen));
        let w = ui.p.measure(&old, 11.5, 400) + 4.0;
        ui.right(&old, h.cut_right(w), 11.5, 400, c.faint);
    }
    let w = ui.p.measure(&p.name, 14.0, 600).min(h.w) + 7.0;
    ui.text(&p.name, h.cut_left(w), 14.0, 600, c.text);
    if p.name != p.maker {
        ui.text(&p.maker, h, 12.0, 400, c.faint);
    }
    for w in &p.windows {
        let mut l = q.cut_top(LIMIT);
        let w = w.current(now);
        let v = w.used / 100.0;
        let shown = st.cfg.ai.shown(v);
        let mut t = l.cut_top(20.0);
        ui.right(&percent(shown), t.cut_right(42.0), 13.0, 600, if v > 0.8 { load_color(&c, v) } else { c.text });
        let left = w.resets_at - now;
        let when = match left {
            _ if w.resets_at == 0 => String::new(),
            1.. => format!("{} {}", tr("resets in"), span(left)),
            _ => tr("just reset").into(),
        };
        let long = ui.p.measure(&when, 12.0, 400) + 6.0;
        ui.right(&when, t.cut_right(long), 12.0, 400, c.faint);
        ui.text(&window_name(&w), t, 13.0, 400, c.dim);
        let bar = rect(l.x, l.y + 5.0, l.w, 7.0);
        ui.p.fill(bar, 3.5, load_track(&c, v));
        if shown > 0.0 {
            ui.p.fill(rect(bar.x, bar.y, (bar.w * shown.min(1.0)).max(7.0), 7.0), 3.5, load_color(&c, v));
        }
        // Where an even pace would be by now.
        if let Some(g) = w.gone(now) {
            let x = bar.x + bar.w * st.cfg.ai.shown(g);
            ui.p.fill(rect(x.clamp(bar.x + 1.0, bar.right() - 3.0), bar.y - 2.0, 2.0, 11.0), 1.0, c.text.alpha(0.55));
        }
    }
    if let Some(t) = trouble(p, now) {
        ui.text(&t, q.cut_top(LINE), 12.0, 400, c.warn);
    }
    if p.spare > 0 {
        ui.text(
            &plural(p.spare as u64, "reset left to use", "resets left to use", ["reset do wykorzystania", "resety do wykorzystania", "resetów do wykorzystania"]),
            q.cut_top(LINE),
            12.0,
            400,
            c.dim,
        );
    }
}

fn github(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let user = &st.cfg.feeds.github;
    title(ui, &mut a, "GitHub", user);
    if user.is_empty() || st.github.is_empty() {
        ui.empty(rect(a.x, a.y, a.w, a.h - 46.0), g::CODE, if user.is_empty() { tr("Whose contributions?") } else { tr("Nothing to show yet") }, tr("Enter a user name in settings"));
        ui.button(a.cut_bottom(36.0), None, tr("Open settings"), Kind::Normal, Act::Open(What::Settings(Page::Feeds)));
        return;
    }
    let today = st.today();
    let sum = |n: i64| st.github.iter().filter(|d| d.0 > today.add(-n) && d.0 <= today).map(|d| d.2 as u64).sum::<u64>();
    let row = a.cut_top(56.0).columns(3, 8.0);
    for (r, (l, v)) in row.into_iter().zip([(tr("Today"), sum(1)), (tr("Week"), sum(7)), (tr("Streak"), streak(st, today))]) {
        ui.card(r);
        ui.text(&v.to_string(), rect(r.x + 13.0, r.y + 7.0, r.w - 20.0, 24.0), 18.0, 600, c.text);
        ui.text(l, rect(r.x + 13.0, r.y + 31.0, r.w - 20.0, 16.0), 11.5, 400, c.dim);
    }
    a.cut_top(12.0);
    let weeks = 24;
    let first = today.week_start(st.cfg.general.week_starts_monday).add(-(weeks - 1) * 7);
    let cell = (a.w + 3.0) / weeks as f32;
    for d in &st.github {
        let n = d.0.days() - first.days();
        if n >= 0 && d.0 <= today {
            ui.p.fill(rect(a.x + (n / 7) as f32 * cell, a.y + (n % 7) as f32 * cell, cell - 3.0, cell - 3.0), 3.4, level_color(&c, d.1));
        }
    }
    let area = rect(a.x, a.y, a.w, 7.0 * cell);
    ui.spot(area, tr("Open profile"), 6.0, Act::Url(format!("https://github.com/{user}"))).glow = None;
}
fn streak(st: &State, today: Date) -> u64 {
    let n = |d: Date| st.github.iter().find(|x| x.0 == d).map_or(0, |x| x.2);
    // Today does not break the streak until it is over.
    let start = if n(today) > 0 { 0 } else { 1 };
    (start..400i64).take_while(|i| n(today.add(-i)) > 0).count() as u64
}

fn screen(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let today = st.today();
    let day = today.add(st.screen_day);
    let mut h = a.cut_top(34.0);
    a.cut_top(6.0);
    if st.screen_day < 0 {
        ui.icon_button(h.cut_right(30.0).center(28.0, 28.0), g::RIGHT, tr("Next day"), Act::ScreenDay(st.screen_day + 1));
    } else {
        h.cut_right(30.0);
    }
    ui.icon_button(h.cut_right(30.0).center(28.0, 28.0), g::LEFT, tr("Previous day"), Act::ScreenDay(st.screen_day - 1));
    let name = match st.screen_day {
        0 => tr("Today").to_string(),
        -1 => tr("Yesterday").to_string(),
        _ => smooth_core::i18n::long_date(day),
    };
    ui.text(tr("Screen time"), h, 15.0, 600, c.text);
    let mut t = a.cut_top(60.0);
    ui.text(&span(st.screen.total(day)), rect(t.x, t.y, t.w, 34.0), 28.0, 600, c.text);
    ui.text(&name, rect(t.x, t.y + 35.0, t.w, 18.0), 12.5, 400, c.dim);
    t = a.cut_top(118.0);
    a.cut_top(8.0);
    let first = day.week_start(st.cfg.general.week_starts_monday);
    let week: Vec<_> = (0..7).map(|i| first.add(i)).collect();
    let max = week.iter().map(|d| st.screen.total(*d)).max().unwrap_or(0).max(3600) as f32;
    for (d, r) in week.into_iter().zip(t.columns(7, 8.0)) {
        let v = st.screen.total(d) as f32 / max;
        let bar = rect(r.x + 4.0, r.y, r.w - 8.0, r.h - 24.0);
        ui.p.fill(bar, 8.0, c.card);
        let q = rect(bar.x, bar.bottom() - (bar.h * v).max(if v > 0.0 { 8.0 } else { 0.0 }), bar.w, (bar.h * v).max(8.0));
        if v > 0.0 {
            ui.p.fill(q, 8.0, if d == day { c.accent } else { c.accent.alpha(0.38) });
        }
        ui.center(
            weekday_short(d.weekday()).trim_end_matches('.'),
            rect(r.x - 4.0, r.bottom() - 19.0, r.w + 8.0, 16.0),
            11.0,
            if d == day { 600 } else { 400 },
            if d == day { c.text } else { c.faint },
        );
        if d <= today {
            ui.spot(r, &format!("{}: {}", weekday(d.weekday()), span(st.screen.total(d))), 9.0, Act::ScreenDay(d.days() - today.days())).role = Role::Radio(d == day);
        }
    }
    let top = st.screen.top(day, 6);
    if top.is_empty() {
        ui.text(tr("Nothing recorded that day"), a.cut_top(38.0), 13.0, 400, c.faint);
    }
    for (id, s) in top {
        let mut r = a.cut_top(38.0);
        ui.picture(&IconRef::App(id.clone()), r.cut_left(26.0).center(24.0, 24.0));
        r.cut_left(10.0);
        ui.right(&span(s), r.cut_right(74.0), 12.5, 600, c.text);
        ui.text(&st.app_name(&id), r, 13.0, 400, c.text);
    }
}

/// A preview represents the whole app. Never guess between two sessions or use the current player as a fallback.
fn preview_player<'a>(st: &'a State, id: &str) -> Option<&'a Player> {
    if !st.cfg.home.preview_controls() || st.players.is_empty() {
        return None;
    }
    let windows = st.wins.iter().filter_map(|w| Some((st.owner.get(&w.hwnd)?.as_str(), w.aumid.as_str(), w.exe.as_str())));
    let mut matches = st.players.iter().filter(|p| smooth_core::tasks::media_owner(&p.app, windows.clone()) == Some(id));
    let p = matches.next()?;
    (matches.next().is_none() && (p.can_prev || p.can_play_pause || p.can_next)).then_some(p)
}

pub(crate) fn preview_needs_cover(st: &State, id: &str, monitor: isize) -> bool {
    st.cfg.bar.window_preview == WindowPreview::Live && preview_player(st, id).is_some() && st.windows_on(id, monitor).iter().any(|w| w.minimized)
}

/// All windows of one app, as live pictures.
fn app_windows(ui: &mut Ui, id: &str) {
    let st = ui.st;
    let list = st.windows_on(id, ui.ctx.monitor);
    let mut area = ui.p.area().inset(FRAME, FRAME);
    let player = preview_player(st, id);
    let grid = window_grid(st, ui.ctx, list.len(), player.is_some());
    if let Some(p) = player {
        let keys = area.cut_bottom(TRANSPORT).offset(0.0, 3.0);
        let cmd = |b| Cmd::Preview(p.key, b);
        let toggle = if p.playing { Button::Pause } else { Button::Play };
        super::home::transport_keys(ui, keys, p.playing, p.can_prev.then(|| cmd(Button::Previous)), p.can_play_pause.then(|| cmd(toggle)), p.can_next.then(|| cmd(Button::Next)));
    }
    if grid.cols == 0 {
        ui.out.body = Some((area, list.len() as f32 * ROW_H));
        return;
    }
    let rows = list.len().div_ceil(grid.cols).max(1);
    let w = (area.w + GUTTER) / grid.cols as f32 - GUTTER;
    let h = (area.h + GUTTER) / rows as f32 - GUTTER;
    for (n, window) in list.iter().enumerate() {
        let row = n / grid.cols;
        let in_row = (list.len() - row * grid.cols).min(grid.cols);
        let left = area.cx() - (in_row as f32 * (w + GUTTER) - GUTTER) * 0.5;
        let r = rect(left + (n % grid.cols) as f32 * (w + GUTTER), area.y + row as f32 * (h + GUTTER), w, h);
        preview(ui, window, r, Preview::Interactive, player);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Preview {
    Carried,
    Interactive,
    Pixels,
}

fn preview_header_height(r: Rect) -> f32 {
    if r.h <= ROW_H {
        r.h
    } else {
        HEADER
    }
}

/// The title icon starts at x + 8 in an 18 DIP slot. The pointer only
/// lights its baseline, leaving the thumbnail and its full hit area intact.
pub(crate) fn preview_marker(r: Rect) -> Rect {
    let y = r.y + preview_header_height(r) * 0.5;
    rect(r.x + 12., y + 10., 10., 2.)
}

fn preview(ui: &mut Ui, w: &Win, r: Rect, kind: Preview, player: Option<&Player>) {
    let c = ui.c;
    let active = w.hwnd == ui.st.active;
    let compact = r.h <= ROW_H;
    let weight = if active { 600 } else { 500 };
    let mut h = rect(r.x + 8.0, r.y, r.w - 10.0, preview_header_height(r));
    let image = h.cut_left(18.0).center(16.0, 16.0);
    h.cut_left(8.0);
    let close = (kind != Preview::Carried).then(|| h.cut_right(26.0).center(24.0, 24.0));
    if let Some(close) = close {
        h.cut_right(4.0);
        if kind == Preview::Interactive {
            let clipped = ui.p.measure(&w.title, 12.5, weight) > h.w;
            let high_contrast = ui.st.strong_contrast();
            let spot = ui.spot(r, &w.title, CORNER, Act::Window(w.into()));
            if clipped {
                spot.tip = Some(w.title.clone());
            }
            spot.role = Role::Radio(active);
            // No full-card hover or click ripple over live content.
            if !high_contrast {
                spot.glow = None;
            }
            ui.owned_spot(close, format!("{} {}", tr("Close"), w.title), close.h * 0.5, Act::CloseWindow(w.into()));
        }
        if compact && !ui.p.sees(r) {
            return;
        }
        if active {
            // A resting dot expands visually into the hover marker.
            let mark = preview_marker(r);
            ui.p.fill(mark.center(4., 2.), 1., c.accent);
        }
        ui.p.icon(g::CLOSE, close, 12.0, c.dim);
    }
    let owner = ui.st.owner.get(&w.hwnd);
    let icon = owner.map_or(IconRef::Glyph(g::WINDOW), |id| IconRef::App(id.clone()));
    ui.picture(&icon, image);
    ui.text(&w.title, h, 12.5, weight, c.text);
    if compact {
        return;
    }
    // The grid already supplies outer padding and space between windows.
    let inset = if kind == Preview::Carried { FRAME } else { 0.0 };
    let shot = rect(r.x + inset, r.y + HEADER, r.w - 2.0 * inset, r.h - HEADER - inset);
    if shot.h <= 0.0 || shot.w <= 0.0 {
        return;
    }
    // The source is aspect-fitted by DWM. Leave any spare space the
    // colour of the panel itself, including on portrait windows.
    if ui.st.cfg.bar.window_preview != WindowPreview::Live {
        let side = (shot.h - 12.0).min(shot.w - 8.0).clamp(1.0, 52.0);
        ui.picture(&icon, shot.center(side, side));
        return;
    }
    if w.minimized {
        if let (Some(p), Some(t), Some(cover)) = (player, &ui.st.track, &ui.st.cover) {
            if shot.h > 24.0 && p.app.eq_ignore_ascii_case(&t.app) {
                let side = (shot.h - 16.0).min(104.0);
                ui.p.fill(shot, SHOT_RADIUS, music_color(ui.st).alpha(0.12));
                ui.p.image(&cover.1, shot.center(side, side), SHOT_RADIUS, 1.0);
                return;
            }
        }
    }
    // A protected or unavailable source still has a recognizable placeholder.
    // Ask DWM for minimized windows too when it has a retained surface.
    let side = (shot.h - 12.0).clamp(1.0, 36.0);
    ui.picture(&icon, shot.center(side, side));
    ui.out.thumbs.push((w.hwnd, shot));
}

fn app_columns(ctx: Ctx) -> usize {
    (((ctx.w - 40.0) / 84.0).floor() as usize).clamp(1, 5)
}

fn drive_rows(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut list = ui.p.area();
    if st.stats.disks.len() as f32 * DISK_ROW + 2. * PAD + 76. > (ui.ctx.h - 90.).min(580.) {
        list.cut_right(9.);
    }
    for d in &st.stats.disks {
        let row = list.cut_top(DISK_ROW).inset(0., 3.);
        let letter = d.letter;
        let selected = st.cfg.bar.disk_letter == Some(letter);
        ui.p.fill(row, 10., c.card);
        let mut open = row;
        let pin = open.cut_right(42.).center(32., 32.);
        if selected {
            ui.p.fill(pin, 10., c.track);
        }
        let name = if d.label.is_empty() { format!("{} {letter}:", tr("Disk")) } else { format!("{letter}:  ·  {}", d.label) };
        let mut r = open.inset(12., 8.);
        let mut title = r.cut_top(20.);
        let busy = format!("{} {}", percent(d.busy), tr("active"));
        let width = (ui.p.measure(&busy, 11., 400) + 4.).min(title.w * 0.48);
        ui.right(&busy, title.cut_right(width), 11., 400, c.dim);
        title.cut_right(5.);
        ui.text(&name, title, 13., 600, c.text);
        let detail = tr("{} free of {}").replacen("{}", &bytes(d.free), 1).replace("{}", &bytes(d.total));
        ui.text(&detail, r.cut_top(20.), 12., 400, c.dim);
        let bar = r.cut_bottom(5.);
        let used = (1. - d.free as f32 / d.total.max(1) as f32).clamp(0., 1.);
        ui.p.fill(bar, 2.5, c.track);
        if used > 0. {
            ui.p.fill(rect(bar.x, bar.y, (bar.w * used).max(1.), bar.h), 2.5, load_color(&c, used));
        }
        let clipped = ui.p.measure(&name, 13., 600) > title.w;
        let drive = ui.spot(open, &name, 10., Act::Url(format!("{letter}:\\")));
        drive.detail = format!("{detail} · {busy}");
        if clipped {
            drive.tip = Some(name);
        }
        let help = if selected { tr("Choose automatically") } else { tr("Show this drive on the bar") };
        ui.p.icon(g::PIN, pin, 15., if selected { c.accent } else { c.dim });
        let button = ui.spot(pin, &format!("{letter}: {help}"), 10., Act::Set(std::rc::Rc::new(move |cfg| cfg.bar.disk_letter = (!selected).then_some(letter))));
        button.role = Role::Toggle(selected);
        button.tip = Some(help.into());
    }
}

pub(super) fn window_rows(ui: &mut Ui, id: &str, pixels: bool) {
    let mut a = ui.p.area();
    a.w -= 9.0;
    for win in ui.st.windows_on(id, ui.ctx.monitor) {
        let r = a.cut_top(ROW_H).inset(0.0, 1.0);
        if !pixels || ui.p.sees(r) {
            preview(ui, win, r, if pixels { Preview::Pixels } else { Preview::Interactive }, None);
        }
    }
}

pub(super) fn app_rows(ui: &mut Ui, pixels: bool) {
    let st = ui.st;
    let tasks = st.tasks_on(ui.ctx.monitor);
    let rest = &tasks[ui.ctx.apps.min(tasks.len())..];
    let cols = app_columns(ui.ctx);
    for (n, t) in rest.iter().enumerate() {
        let r = rect((n % cols) as f32 * 84.0, (n / cols) as f32 * 86.0, 84.0, 86.0).inset(2.0, 2.0);
        if pixels && !ui.p.sees(r) {
            continue;
        }
        let name = st.app_name(&t.id);
        if !pixels {
            let s = ui.spot(r, &name, 14.0, Act::App(t.id.clone()));
            s.alt = Act::Open(What::Menu(Menu::App(t.id.clone())));
            s.tip = Some(name.clone());
        }
        if !ui.p.sees(r) {
            continue;
        }
        ui.picture(&IconRef::App(t.id.clone()), rect(r.cx() - 18.0, r.y + 5.0, 36.0, 36.0));
        ui.app_label(&name, rect(r.x + 2.0, r.y + 50.0, r.w - 4.0, 32.0), 11.5);
        if !t.windows.is_empty() {
            let col = if st.alert(t) { ui.c.warn } else { ui.c.accent };
            ui.p.fill(rect(r.cx() - 3.0, r.y + 44.0, 6.0, 3.0), 1.5, col);
        }
    }
}

pub fn body(ui: &mut Ui, w: &What) {
    if *w == What::Widget(Island::Disk) {
        return drive_rows(ui);
    }
    if let What::Windows(id) = w {
        return window_rows(ui, id, false);
    }
    if *w == What::Widget(Island::Apps) {
        return app_rows(ui, false);
    }
    let st = ui.st;
    let mut a = ui.p.area();
    if *w == What::Widget(Island::Ai) {
        let all: Vec<_> = plans(st).cloned().collect();
        for p in &all {
            let r = a.cut_top(plan_height(p, utc(st)));
            plan(ui, rect(r.x, r.y, r.w, r.h - 10.0), p);
        }
        return;
    }
    if *w != What::Widget(Island::Wallpaper) {
        return;
    }
    for row in st.wallpapers.chunks(3) {
        for (p, r) in row.iter().zip(a.cut_top(88.0).columns(3, 8.0)) {
            let r = rect(r.x, r.y, r.w, r.h - 8.0);
            match st.icon(&format!("wall:{p}")) {
                Some(b) => ui.p.image(&b, r, 12.0, 1.0),
                None => ui.p.fill(r, 12.0, ui.c.card),
            }
            let name = smooth_platform::util::file_stem(p);
            ui.spot(r, &name, 12.0, Act::Wallpaper(p.clone()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> State {
        let mut st = State::new(Default::default(), smooth_platform::util::SystemLook::preview(true));
        st.owner.insert(1, "Player".into());
        st.wins.push(Win { hwnd: 1, title: "Other.exe".into(), aumid: "Player.Id".into(), exe: r"C:\Apps\Player.exe".into(), pid: 1, minimized: false, monitor: 1 });
        for (key, app) in [(1, "Other.exe"), (2, "player.EXE")] {
            st.players.push(Player { key, app: app.into(), playing: key == 1, can_play_pause: true, can_prev: false, can_next: false });
        }
        st
    }

    #[test]
    fn marker_stays_below_the_icon_and_above_live_content() {
        for h in [ROW_H - 2., 116., PREVIEW.1] {
            for k in [1., 1.25, 1.5, 1.75, 2., 2.5, 3.] {
                let r = rect(8.5, 17.25, 210., h);
                let icon = rect(r.x + 8., r.y, 18., preview_header_height(r)).center(16., 16.);
                let mark = preview_marker(r);
                assert_eq!(mark.cx(), icon.cx());
                let mark = crate::surface::px(mark, k);
                assert!(mark.y > crate::surface::px(icon, k).bottom());
                assert!(mark.bottom() < ((r.y + preview_header_height(r)) * k).round());
                assert!(mark.h >= 2.);
            }
        }
    }

    #[test]
    fn shared_executable_does_not_target_another_profile() {
        let mut st = example();
        st.owner.insert(2, "Work".into());
        st.wins.push(Win { hwnd: 2, aumid: "Work.Id".into(), ..st.wins[0].clone() });
        assert!(preview_player(&st, "Player").is_none());
        assert!(preview_player(&st, "Work").is_none());
        st.players[1].app = "Work.Id".into();
        assert!(preview_player(&st, "Player").is_none());
        assert_eq!(preview_player(&st, "Work").unwrap().key, 2);
    }

    #[test]
    fn preview_targets_the_owner_even_when_paused() {
        let mut st = example();
        assert_eq!(preview_player(&st, "Player").unwrap().key, 2);
        assert!(preview_player(&st, "Unrelated").is_none());
        for name in ["PLAYER.ID", "player", r"C:\Apps\Player.exe"] {
            st.players[1].app = name.into();
            assert_eq!(preview_player(&st, "Player").unwrap().key, 2);
        }
        st.players.pop();
        assert!(preview_player(&st, "Player").is_none());
    }

    #[test]
    fn preview_has_no_controls_for_ambiguous_disabled_or_read_only_sessions() {
        let mut st = example();
        st.players[0].app = "Player.exe".into();
        assert!(preview_player(&st, "Player").is_none());
        st.players.pop();
        st.cfg.home.media = false;
        assert!(preview_player(&st, "Player").is_none());
        st.cfg.home.media = true;
        st.players[0].can_play_pause = false;
        assert!(preview_player(&st, "Player").is_none());
        st.players[0].can_next = true;
        assert!(preview_player(&st, "Player").is_some());
        st.cfg.home.preview_media = Some(false);
        assert!(preview_player(&st, "Player").is_none());
        st.cfg.home.media = false;
        st.cfg.home.preview_media = Some(true);
        assert!(preview_player(&st, "Player").is_some());
    }

    #[test]
    fn previews_fit_and_switch_to_a_list_instead_of_crushing_the_shots() {
        for w in [300.0, 590.0, 768.0, 1366.0, 1920.0] {
            for h in [160.0, 300.0, 600.0] {
                let ctx = Ctx { strip: None, w, h, monitor: 1, apps: 1 };
                for n in 1..=42 {
                    let g = grid(n, ctx, h, true, WindowPreview::Live);
                    assert_eq!(grid(n, ctx, h, true, WindowPreview::Icons).size, g.size);
                    let list = grid(n, ctx, h, true, WindowPreview::List);
                    assert_eq!(list.cols, 0);
                    assert!(list.size.0 <= w - 16. && list.size.1 <= h);
                    assert!(g.size.0 <= w - 16.0 && g.size.1 <= h);
                    if g.cols != 0 {
                        let rows = n.div_ceil(g.cols);
                        assert!(rows <= 2 && n <= 8);
                        assert!((g.size.1 - TRANSPORT - 2.0 * FRAME + GUTTER) / rows as f32 >= 116.0 + GUTTER);
                    }
                }
            }
        }
    }

    #[test]
    fn preview_reserves_one_row_per_app_and_respects_screen_height() {
        let mut st = example();
        let mut ctx = Ctx { strip: None, w: 1366.0, h: 768.0, monitor: 1, apps: 1 };
        let what = What::Windows("Player".into());
        let height = size(&st, ctx, &what).1;
        st.cfg.home.media = false;
        assert_eq!(height, size(&st, ctx, &what).1 + TRANSPORT);
        st.cfg.home.media = true;
        assert_eq!(size(&st, ctx, &what), (204., 150. + TRANSPORT));
        ctx.h = 270.0;
        assert_eq!(size(&st, ctx, &what).1, 180.0);
    }
}
