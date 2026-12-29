//! Settings. Each page is a list of rows; every change applies at once.
use super::bar::{limit, utc};
use super::welcome::mark;
use crate::state::*;
use crate::ui::*;
use smooth_core::config::*;

use smooth_core::i18n::{plural, tr};
use smooth_core::release::{PRODUCT, VERSION};
use smooth_core::usage::seats;
use smooth_core::{rect, Rect};
use std::rc::Rc;

pub const W: f32 = 880.0;
pub const H: f32 = 646.0;
const NAV: f32 = 216.0;
const ROW_PAD: f32 = 16.0;
const ROW_RADIUS: f32 = 10.0;

fn page(p: Page) -> (char, &'static str) {
    match p {
        Page::Find => (g::SEARCH, tr("Find a setting")),
        Page::General => (g::SETTINGS, tr("General")),
        Page::Look => (g::BRUSH, tr("Appearance")),
        Page::Profiles => (g::PICTURE, tr("Style profiles")),
        Page::Motion => (g::SPEED, tr("Animations")),
        Page::Bar => (g::APPS, tr("Bar")),
        Page::Dock => (g::WINDOW, tr("Apps")),
        Page::Home => (g::HOME, tr("Quick actions")),
        Page::Search => (g::SEARCH, tr("Start and search")),
        Page::Alerts => (g::BELL, tr("Notifications")),
        Page::Keys => (g::KEYBOARD, tr("Keys and mouse")),
        Page::Ai => (g::BOLT, tr("AI limits")),
        Page::Feeds => (g::GLOBE, tr("Weather and accounts")),
        Page::Privacy => (g::SHIELD, tr("Privacy")),
        Page::About => (g::INFO, tr("About")),
    }
}

pub(crate) fn pages() -> impl Iterator<Item = Page> + Clone {
    Page::ALL.into_iter().filter(|x| *x != Page::Ai)
}

pub(crate) fn adjacent(page: Page, back: bool) -> Page {
    let count = pages().count();
    let i = pages().position(|p| p == page).unwrap_or(0);
    let next = if back { (i + count - 1) % count } else { (i + 1) % count };
    pages().nth(next).unwrap_or(Page::General)
}

pub fn draw(ui: &mut Ui, p: Page) {
    let c = ui.c;
    let mut a = ui.p.area();
    let rail = a.w < 728.0;
    let mut nav = a.cut_left(if rail { 66.0 } else { NAV }).inset(12.0, 14.0);
    let mut top = nav.cut_top(46.0);
    if ui.st.save_failed {
        let button = top.inset(0.0, 5.0);
        ui.p.fill(button, 10.0, c.warn.alpha(0.13));
        ui.center(if rail { "!" } else { tr("Retry saving") }, button, 13.0, 600, c.warn);
        let tip = tr("Some local changes were not saved. Check free space and permissions, then try again.");
        let s = ui.spot(button, tr("Retry saving"), 10.0, Act::RetrySave);
        s.tip = Some(tip.into());
        s.detail = tip.into();
    } else {
        top.cut_left(8.0);
        mark(ui, top.cut_left(22.0).center(20.0, 20.0));
        if !rail {
            top.cut_left(10.0);
            ui.text("Smooth Win10", top, 15.0, 600, c.text);
        }
    }
    nav.cut_top(6.0);
    let visible = pages();
    let step = (nav.h / visible.clone().count() as f32).min(40.0);
    for x in visible {
        let r = nav.cut_top(step).inset(0.0, 1.5);
        let on = x == p;
        let (gl, name) = page(x);
        if on {
            // Reserve a full outline for keyboard focus. Only the small marker
            // follows the selection when a page changes.
            let h = (r.h * 0.53).clamp(7.0, 18.0);
            ui.p.fill(r, 10.0, c.accent.alpha(0.10));
            ui.out.ring = Some((rect(r.x + 3.0, r.cy() - h * 0.5, 3.0, h), 1.5));
        }
        let spot = ui.spot(r, name, 10.0, Act::Open(What::Settings(x)));
        if on {
            spot.glow = None;
        }
        spot.role = Role::Radio(on);
        if rail {
            spot.tip = Some(name.into());
        }
        let mut q = r.inset(11.0, 0.0);
        ui.p.icon(gl, q.cut_left(18.0), 15.0, if on { c.accent } else { c.dim });
        if !rail {
            q.cut_left(11.0);
            ui.text(name, q, 13.0, if on { 600 } else { 400 }, c.text);
        }
        if x == Page::About && ui.st.update.newer().is_some() {
            ui.p.circle(r.right() - 14.0, r.cy(), 3.5, c.accent);
        }
    }
    ui.p.fill(rect(a.x, a.y + 16.0, 1.0, a.h - 32.0), 0.0, c.line);
    let mut a = a.inset(if rail { 12.0 } else { 26.0 }, 16.0);
    let mut head = a.cut_top(42.0);
    ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::CLOSE, tr("Close"), Act::Close);
    a.cut_top(8.0);
    if p == Page::Find {
        return find::draw(ui, head, a);
    }
    if matches!(p, Page::Look | Page::Profiles | Page::Motion | Page::Bar | Page::Dock) && head.w >= 265.0 {
        styles::history(ui, &mut head);
    }
    if p == Page::Motion {
        motion::preview(ui, &mut head);
    }
    let find = tr("Find a setting");
    let available = head.w - ui.p.measure(page(p).1, 20.0, 600) - 20.0;
    let width = (ui.p.measure(find, 12.0, 400) + 111.0).min(210.0);
    let button = if available >= width && width >= 132.0 {
        let r = head.cut_right(width).center(width - 8.0, 32.0);
        ui.p.fill(r, 10.0, c.card);
        let mut q = r.inset(10.0, 0.0);
        ui.p.icon(g::SEARCH, q.cut_left(18.0), 13.0, c.dim);
        q.cut_left(5.0);
        ui.right("Ctrl+F", q.cut_right(44.0), 11.5, 600, c.faint);
        ui.text(find, q, 12.0, 400, c.dim);
        ui.spot(r, find, 10.0, Act::Open(What::Settings(Page::Find)))
    } else {
        ui.icon_button(head.cut_right(36.0).center(32.0, 32.0), g::SEARCH, find, Act::Open(What::Settings(Page::Find)))
    };
    button.tip = Some(format!("{find} · Ctrl+F"));
    let full_title = page(p).1;
    let title = if ui.p.measure(full_title, 20.0, 600) + 4.0 > head.w {
        match p {
            Page::Profiles => tr("Profiles"),
            Page::Home => tr("Calendar"),
            Page::Search => tr("Start"),
            Page::Feeds => tr("Accounts"),
            _ => full_title,
        }
    } else {
        full_title
    };
    let size = if ui.p.measure(title, 20.0, 600) > head.w { 15.0 } else { 20.0 };
    ui.text(title, head, size, 600, c.text);
    if p == Page::Bar && a.h >= 238.0 && a.w >= 320.0 {
        blocks::preview(ui, a.cut_top(104.0).inset(0.0, 3.0));
    }
    // Measure the page by laying it out without painting.
    let h = {
        let mut l = List { ui, a: rect(0.0, 0.0, a.w, 1e5), dry: true, pixels_only: false, catalog: None };
        rows(&mut l, p);
        1e5 - l.a.h
    };
    // The thumb lives in its own gutter, outside every row and toggle.
    a.w += 10.0;
    ui.out.body = Some((a, h + 12.0));
}

pub fn body(ui: &mut Ui, p: Page) {
    strip(ui, p, false)
}
pub(super) fn strip(ui: &mut Ui, p: Page, pixels_only: bool) {
    if p == Page::Find {
        return find::body(ui, pixels_only);
    }
    let mut a = ui.p.area();
    a.w -= 10.0;
    rows(&mut List { ui, a, dry: false, pixels_only, catalog: None }, p);
}

struct List<'u, 'a, 'p> {
    ui: &'u mut Ui<'a, 'p>,
    a: Rect,
    dry: bool,
    pixels_only: bool,
    catalog: Option<find::Collector>,
}

type Pick<'x> = (&'x str, bool, Change);

impl List<'_, '_, '_> {
    fn needed(&self, r: Rect) -> bool {
        // Preserve the full hit map on the initial pass. Extra strips
        // draw only rows touching their bounds, with room for antialiasing.
        !self.dry && (!self.pixels_only || self.ui.p.sees(r.inset(-2., -2.)))
    }
    fn index(&mut self, title: &str, sub: &str, section: bool) {
        if let Some(catalog) = &mut self.catalog {
            catalog.add(self.a.y, title, sub, section);
        }
    }
    fn section(&mut self, s: &str) {
        self.index(s, "", true);
        self.a.cut_top(8.0);
        let r = self.a.cut_top(28.0);
        if !self.dry {
            self.ui.text(s, r.inset(4.0, 0.0), 12.5, 600, self.ui.c.dim);
        }
    }
    /// Inline controls use the padded content area. A switch uses the entire card.
    fn row(&mut self, title: &str, sub: &str, ctl: f32) -> Option<Rect> {
        let available = self.a.w - ROW_PAD * 2.0;
        // Put a wide control below the text on small displays. Current
        // width, with the navigation rail already removed, is authoritative.
        let stack = ctl > 0.0 && available - ctl < 135.0;
        self.card(title, sub, ctl, stack).map(|r| r.inset(ROW_PAD, 0.0))
    }
    fn card(&mut self, title: &str, sub: &str, ctl: f32, stack: bool) -> Option<Rect> {
        self.index(title, sub, false);
        let width = (self.a.w - ROW_PAD * 2.0 - if stack || ctl == 0.0 { 0.0 } else { ctl + 14.0 }).max(1.0);
        let shared = self.ui.p.shared();
        let height = |s: &str, size: f32, minimum: f32| {
            if s.is_empty() {
                return 0.0;
            }
            if s.len() as f32 * size <= width || shared.measure(s, size, 400, None).0 <= width {
                return minimum;
            }
            shared.measure(s, size, 400, Some(width)).1.ceil().max(minimum)
        };
        let title_h = height(title, 13.5, 20.0);
        let sub_h = height(sub, 12.0, 18.0);
        let text_h = (title_h + sub_h + if sub.is_empty() { 24.0 } else { 18.0 }).max(44.0);
        let tail = if stack { 38.0 } else { 0.0 };
        let r = self.a.cut_top(text_h + tail + 6.0).inset(0.0, 3.0);
        if !self.needed(r) {
            return None;
        }
        let c = self.ui.c;
        self.ui.p.fill(r, ROW_RADIUS, c.card);
        let y = r.y + (text_h - title_h - sub_h) * 0.5;
        let line = rect(r.x + ROW_PAD, y, width, title_h);
        if title_h > 20.0 {
            self.ui.para(title, line, 13.5, c.text);
        } else {
            self.ui.text(title, line, 13.5, 400, c.text);
        }
        if !sub.is_empty() {
            let line = rect(line.x, line.bottom(), width, sub_h);
            if sub_h > 18.0 {
                self.ui.para(sub, line, 12.0, c.dim);
            } else {
                self.ui.text(sub, line, 12.0, 400, c.dim);
            }
        }
        Some(if stack { rect(r.x, r.bottom() - 46.0, r.w, 40.0) } else { r })
    }
    fn toggle(&mut self, title: &str, sub: &str, on: bool, f: fn(&mut Config)) {
        self.switch(title, sub, on, Act::Set(Rc::new(f)));
    }
    fn switch(&mut self, title: &str, sub: &str, on: bool, act: Act) {
        if let Some(r) = self.card(title, sub, 44.0, false) {
            self.ui.toggle(r, ROW_PAD, ROW_RADIUS, on, title, act);
        }
    }
    fn pick(&mut self, title: &str, sub: &str, items: &[Pick]) {
        self.draw_pick(title, sub, items);
        if let Some(catalog) = &mut self.catalog {
            catalog.choices(items);
        }
    }
    fn draw_pick(&mut self, title: &str, sub: &str, items: &[Pick]) {
        let mut max: f32 = 0.0;
        let cells: Vec<_> = items
            .iter()
            .map(|i| {
                let text = self.ui.p.measure(i.0, 12.5, 600);
                max = max.max(text);
                (text + 15.0).max(27.0)
            })
            .collect();
        let ideal = (max + 26.0) * items.len() as f32;
        let width = (self.a.w - 2.0 * ROW_PAD) * 0.62;
        let from = self.ui.out.spots.len();
        let full = cells.iter().sum::<f32>() + 3.0 > width || (self.a.w < 442.0 || items.len() >= 6) && ideal > width;
        let labels = |chunk: &[Pick]| chunk.iter().map(|(l, on, f)| (l.to_string(), *on, Act::Set(f.clone()))).collect::<Vec<_>>();
        if full {
            self.section(title);
            if !sub.is_empty() {
                self.note(sub);
            }
            // Balance the rows and keep every choice reachable with its
            // complete label, including localized effect and language names.
            let count = (1..=items.len()).rev().find(|&n| cells.chunks(n).all(|row| row.iter().sum::<f32>() + 3.0 <= self.a.w)).unwrap_or(1);
            let even = items.len().div_ceil(items.len().div_ceil(count).max(1)).max(1);
            let per_row = if cells.chunks(even).all(|row| row.iter().sum::<f32>() + 3.0 <= self.a.w) { even } else { count };
            for row in items.chunks(per_row) {
                let r = self.a.cut_top(40.0).inset(0.0, 3.0);
                if self.needed(r) {
                    self.ui.segments(r, &labels(row));
                }
            }
        } else {
            let w = ideal.min(width);
            let Some(q) = self.row(title, sub, w) else { return };
            let r = rect(q.right() - w, q.cy() - 17.0, w, 34.0);
            self.ui.segments(r, &labels(items));
        }
        self.ui.out.spots[from..].iter_mut().for_each(|s| s.detail = title.into());
    }
    // Preserve row heights while skipping private or volatile text.
    fn private_button(&mut self, title: &str, sub: &str, label: &str, act: Act) {
        let catalog = self.catalog.take();
        self.button(title, sub, label, act);
        self.catalog = catalog;
    }
    fn button(&mut self, title: &str, sub: &str, label: &str, act: Act) {
        let w = (self.ui.p.measure(label, 13.0, 600) + 32.0).min(self.a.w - ROW_PAD * 2.0);
        if let Some(q) = self.row(title, sub, w) {
            self.ui.button(rect(q.right() - w, q.cy() - 16.0, w, 32.0), None, label, Kind::Normal, act).detail =
                [title, sub].iter().filter(|s| !s.is_empty()).map(|s| s.to_string()).collect::<Vec<_>>().join(", ");
        }
    }
    fn shortcut(&mut self, title: &str, key: &str) {
        let w = (self.ui.p.measure(key, 12.0, 600) + 22.0).clamp(36.0, self.a.w.max(68.0) - ROW_PAD * 2.0);
        let Some(q) = self.row(title, "", w) else {
            if let Some(catalog) = &mut self.catalog {
                catalog.shortcut(key);
            }
            return;
        };
        let face = rect(q.right() - w, q.cy() - 12.0, w, 24.0);
        self.ui.p.fill(face, 7.0, self.ui.c.line);
        self.ui.center(key, face, 12.0, 600, self.ui.c.text);
    }
    fn field(&mut self, title: &str, sub: &str, f: Field, hint: &str) {
        let available = self.a.w - 2.0 * ROW_PAD;
        let w = if available < 270.0 { available } else { available * 0.36 };
        if let Some(q) = self.row(title, sub, w) {
            self.ui.field(rect(q.right() - w, q.cy() - 17.0, w, 34.0), f, hint, None, 13.0);
            if let Some(s) = self.ui.out.spots.last_mut() {
                s.detail = title.into();
            }
        }
    }
    fn note(&mut self, s: &str) {
        let w = self.a.w - 8.0;
        let h = self.ui.p.shared().measure(s, 12.5, 400, Some(w)).1;
        let r = self.a.cut_top(h + 12.0);
        if !self.dry {
            self.ui.para(s, rect(r.x + 4.0, r.y + 4.0, w, h), 12.5, self.ui.c.dim);
        }
    }
}

macro_rules! picks {
    ($cur:expr, $a:ident . $b:ident . $f:ident; $($label:expr => $val:expr),+ $(,)?) => {
        &[$(($label, $cur == $val, Rc::new(|c: &mut Config| c.$a.$b.$f = $val) as Change)),+]
    };
    ($cur:expr, $a:ident . $b:ident; $($label:expr => $val:expr),+ $(,)?) => {
        &[$(($label, $cur == $val, Rc::new(|c: &mut Config| c.$a.$b = $val) as Change)),+]
    };
}

mod blocks;
pub(super) use blocks::glyph as widget_glyph;
pub(crate) mod find;
mod motion;
mod styles;

pub fn island_name(i: Island) -> &'static str {
    match i {
        Island::Status => tr("Clock and status"),
        Island::Tray => tr("Tray icons"),
        Island::Pill => tr("Activity"),
        Island::Apps => tr("Apps"),
        Island::Memory => tr("Memory"),
        Island::Cpu => tr("Processor"),
        Island::Disk => tr("Disks"),
        Island::Network => tr("Network"),
        Island::Ai => tr("AI limits"),
        Island::Github => "GitHub",
        Island::ScreenTime => tr("Screen time"),
        Island::Wallpaper => tr("Wallpaper"),
    }
}

fn middle_label(action: MiddleAction) -> &'static str {
    match action {
        MiddleAction::NewWindow => tr("New window"),
        MiddleAction::Windows => tr("Window previews"),
        MiddleAction::Close => tr("Close all windows"),
        MiddleAction::Off => tr("Off"),
    }
}

fn measurement(l: &mut List) {
    let probe = &l.ui.st.probe;
    let active = probe.active();
    l.section(tr("Resource usage"));
    l.button(
        tr("Measure for 15 seconds"),
        if active { tr("You can close settings and use the bar. Come back here for the results.") } else { tr("Main process only. The results stay in memory until you quit.") },
        if active { tr("Cancel") } else { tr("Measure") },
        Act::Measure(!active),
    );
    // Runtime measurements should not become search keywords.
    if l.catalog.is_some() {
        return;
    }
    if probe.failed {
        l.note(tr("Windows could not provide counters. Try again."));
    }
    let Some(report) = probe.last else {
        return;
    };
    let (a, b) = (report.before, report.after);
    let decimal = |s: String| if smooth_core::i18n::russian() || smooth_core::i18n::polish() { s.replace('.', ",") } else { s };
    let memory = |from: usize, to: usize| {
        let mib = 1024. * 1024.;
        let diff = (to as f64 - from as f64) / mib;
        let delta = if diff.abs() < 0.005 { "0".into() } else { format!("{diff:+.2}") };
        decimal(format!("{:.2}  ({delta})  {}", to as f64 / mib, tr("MiB")))
    };
    let counts = |from: u32, to: u32| if from == to { format!("{to}") } else { format!("{from} → {to}") };
    let cpu = decimal(format!("{:.2}%  ·  {:.1} {}", report.cpu, report.elapsed.as_secs_f64(), tr("sec")));
    l.shortcut(tr("Average CPU"), &cpu);
    l.shortcut(tr("Private memory"), &memory(a.private, b.private));
    l.shortcut(tr("Working set"), &memory(a.resident, b.resident));
    l.shortcut(tr("Icon cache"), &memory(a.icons, b.icons));
    l.shortcut(tr("Handles"), &counts(a.handles, b.handles));
    l.shortcut("GDI", &counts(a.gdi, b.gdi));
    l.shortcut("USER", &counts(a.user, b.user));
    let updates = report.updates;
    l.shortcut(tr("UI updates"), &updates.count.to_string());
    if updates.count > 0 {
        l.shortcut(tr("Longest update"), &decimal(format!("{:.2} {}", updates.longest.as_secs_f64() * 1000., tr("ms"))));
        l.shortcut(tr("Over 16.7 ms"), &updates.slow.to_string());
    }
    l.note(tr("CPU is averaged across all logical processors. Memory changes are in parentheses. UI timings cover preparing updates and exclude the display and GPU."));
}

fn quick_editor(l: &mut List) {
    use super::quick_actions::{columns, label, ROW};
    use smooth_core::quick_actions::{Edit, Tile, MAX};
    let st = l.ui.st;
    let actions = &st.cfg.home.quick_actions;
    let count = actions.items().len();
    l.index(tr("Buttons below notifications"), "", true);
    let mut heading = l.a.cut_top(42.);
    if l.needed(heading) {
        let c = l.ui.c;
        let done = tr("Done");
        let w = (l.ui.p.measure(done, 13., 600) + 22.).min(heading.w * 0.40);
        l.ui.button(heading.cut_right(w).center(w, 30.), None, done, Kind::Normal, Act::Open(What::Home));
        l.ui.right(&format!("{count} / {MAX}"), heading.cut_right(62.).inset(6., 0.), 12., 500, c.dim);
        l.ui.text(tr("Buttons below notifications"), heading.inset(3., 0.), 13., 600, c.text);
    }
    l.note(tr("Drag to reorder. Use − to remove and + to add."));
    let cols = columns(l.a.w);
    let cells = (count + 1).min(MAX);
    let grid = l.a.cut_top(ROW * cells.div_ceil(cols) as f32);
    if l.needed(grid) {
        let mut preview;
        let items = if let Some((tile, to)) = st.quick_drag {
            preview = actions.clone();
            preview.apply(Edit::Move(tile, to));
            preview.items()
        } else {
            actions.items()
        };
        let mut grid = grid;
        for row in 0..cells.div_ceil(cols) {
            for (col, r) in grid.cut_top(62.).columns(cols, 8.).into_iter().enumerate() {
                let index = row * cols + col;
                if index >= cells {
                    break;
                }
                let tile = items.get(index).copied();
                let (glyph, name) = tile.map_or((g::ADD, tr("Add action")), label);
                let edit = Act::Open(What::Menu(Menu::EditQuick(tile)));
                let spot = super::quick::small(l.ui, r, glyph, name, None, edit.clone());
                spot.alt = edit;
                if let Some(t) = tile {
                    spot.detail = format!("{} / {}", index + 1, count);
                    if st.quick_drag.is_some_and(|(current, _)| Some(current) == tile) {
                        l.ui.p.stroke(r.inset(1., 1.), 9., 2., l.ui.c.accent);
                    }
                    {
                        let corner = rect(r.right() - 24., r.y, 24., 24.);
                        let ink = l.ui.c.text;
                        l.ui.p.fill(corner.center(17., 17.), 8.5, l.ui.c.track);
                        l.ui.p.fill(corner.center(8., 1.5), 0.75, ink);
                        let hint = format!("{} · {name}", tr("Remove"));
                        l.ui.spot(corner, &hint, 8., Act::EditQuick(Edit::Remove(t))).tip = Some(hint.clone());
                    }
                }
            }
            grid.cut_top(8.);
        }
    }
    if count < MAX {
        l.section(tr("Available actions"));
        let cols = if l.a.w >= 410. { 2 } else { 1 };
        let mut col = 0;
        let mut row = l.a;
        for tile in Tile::ALL.into_iter().filter(|t| !actions.items().contains(t)) {
            let (glyph, name) = label(tile);
            if col == 0 {
                row = l.a.cut_top(42.);
            }
            if let Some(catalog) = &mut l.catalog {
                catalog.add(row.y, &format!("{} · {name}", tr("Add action")), tr("Quick actions"), false);
            }
            let w = (row.w - 8. * (cols - 1) as f32) / cols as f32;
            let r = rect(row.x + col as f32 * (w + 8.), row.y + 2., w, 38.);
            col = (col + 1) % cols;
            if !l.needed(r) {
                continue;
            }
            let c = l.ui.c;
            l.ui.p.fill(r, 9., c.card);
            let mut line = r.inset(10., 0.);
            l.ui.p.icon(glyph, line.cut_left(18.), 14., c.text);
            l.ui.p.icon(g::ADD, line.cut_right(15.), 12., c.dim);
            l.ui.text(name, line.inset(8., 0.), 12.5, 400, c.text);
            let hint = format!("{} · {name}", tr("Add action"));
            l.ui.spot(r, &hint, 9., Act::EditQuick(Edit::Place(None, tile))).tip = Some(hint.clone());
        }
    } else {
        l.note(tr("All slots are used. Select a button to replace it."));
    }
    if !actions.is_default() {
        l.button(tr("Default quick actions"), tr("Restore the original eight buttons."), tr("Restore"), Act::EditQuick(Edit::Reset));
    }
}

fn rows(l: &mut List, p: Page) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    let replacing = crate::replacement::active();
    match p {
        Page::Find => {}
        Page::General => {
            l.section("Windows");
            let caption = if replacing { tr("Restore") } else { tr("Replace") };
            l.button(crate::replacement::title(), tr("Main display only, until you quit Smooth"), caption, Act::Win10Swap);
            if cfg.bar.edge == Edge::Bottom || cfg.general.replace_on_launch {
                l.toggle(tr("Replace the taskbar on launch"), tr("Also applies at sign-in. Use --try for preview."), cfg.general.replace_on_launch, |c| c.general.replace_on_launch ^= true);
            } else {
                l.row(tr("Replace the taskbar on launch"), tr("Place Smooth at the bottom to replace the taskbar."), 0.0);
            }
            let start = tr("Start with Windows");
            match st.login {
                crate::login::Status::Other => {
                    l.row(start, tr("This startup entry belongs to another copy."), 0.0);
                }
                crate::login::Status::Unavailable => {
                    l.row(start, tr("Startup unavailable. Check access and the path to Smooth."), 0.0);
                }
                status => {
                    let sub = if status == crate::login::Status::Disabled {
                        tr("Disabled by Windows. Enable it in Task Manager → Startup.")
                    } else if cfg.general.replace_on_launch && cfg.bar.edge == Edge::Bottom {
                        tr("At sign-in, replace the main taskbar.")
                    } else {
                        tr("At sign-in, show Smooth alongside Windows.")
                    };
                    l.switch(start, sub, status.registered(), Act::Autostart(!status.registered()));
                }
            }
            l.note(tr("Restore Windows with Ctrl+Alt+F9. Quit with Ctrl+Alt+F10."));
            l.section(tr("General"));
            l.pick(tr("Language"), "", picks!(cfg.general.language, general.language; tr("Automatic") => Lang::Auto, "Русский" => Lang::Ru, "English" => Lang::En, "Polski" => Lang::Pl));

            l.pick(tr("Size"), "", picks!(cfg.general.size, general.size; tr("Small") => Size::Small, tr("Normal") => Size::Normal, tr("Large") => Size::Large, tr("Larger") => Size::Larger));
            l.pick(tr("Clock"), "", picks!(cfg.general.clock, general.clock; tr("Automatic") => Clock::Auto, tr("24 h") => Clock::H24, tr("12 h") => Clock::H12));
            l.pick(
                tr("Scroll speed"),
                tr("Lists in Smooth only. Volume keeps its own step."),
                picks!(cfg.general.scroll_percent,general.scroll_percent;"50%"=>50,"75%"=>75,"100%"=>100,"125%"=>125,"150%"=>150,"200%"=>200),
            );
            if st.look.contrast.is_some() {
                l.row(tr("Increase contrast"), tr("Smooth follows the active Windows contrast theme."), 0.);
            } else {
                l.toggle(tr("Increase contrast"), tr("Solid backgrounds and clearer text. Keeps your theme."), cfg.general.strong_contrast, |c| c.general.strong_contrast ^= true);
            }
            l.toggle(tr("Week starts on Monday"), "", cfg.general.week_starts_monday, |c| c.general.week_starts_monday ^= true);
            let monitor = l.ui.ctx.monitor;
            if let Some(key) = st.display_keys.get(&monitor).filter(|_| st.external_screens.contains(&monitor)).cloned() {
                let allowed = cfg.general.external_brightness.contains(&key);
                l.switch(
                    tr("Brightness on this monitor (DDC/CI)"),
                    tr("Only enable for a compatible external monitor."),
                    allowed,
                    Act::Set(Rc::new(move |c| {
                        let keys = &mut c.general.external_brightness;
                        if keys.contains(&key) {
                            keys.retain(|k| k != &key);
                        } else {
                            if keys.len() >= Bar::MAX_LAYOUTS {
                                keys.remove(0);
                            }
                            keys.push(key.clone());
                        }
                    })),
                );
            }
            l.toggle(tr("Step aside for games"), tr("Hides everything and lets go of the keyboard while a game is full screen"), cfg.games.step_aside, |c| c.games.step_aside ^= true);
        }
        Page::Profiles => styles::rows(l),
        Page::Look => {
            if st.look.contrast.is_some() {
                l.note(tr("Smooth follows the active Windows contrast theme."));
            } else if cfg.general.strong_contrast {
                l.button(tr("High contrast is on"), tr("Your colours and glass will return when it is off."), tr("Turn off"), Act::Set(Rc::new(|c| c.general.strong_contrast = false)));
            }
            l.index(tr("Themes"), "", false);
            themes(l);
            l.pick(tr("Theme"), "", picks!(cfg.look.theme, look.theme; tr("Dark") => Theme::Dark, tr("Light") => Theme::Light, tr("Like Windows") => Theme::Auto));
            theme_slider(l, tr("Module corners"), Slide::Corners);
            background(l);
            accent(l);
            if cfg.look.glass != Glass::Solid && st.look.transparency && !st.strong_contrast() {
                glass_levels(l);
            }
            if st.look.transparency && !st.strong_contrast() {
                let mode = cfg.bar.menu_glass.mode;
                l.section(tr("Menus and settings"));
                l.pick(
                    tr("Menu background"),
                    "",
                    picks!(mode, bar.menu_glass.mode;
                    tr("Match bar") => MenuMode::Follow, tr("Custom") => MenuMode::Custom, tr("Solid") => MenuMode::Solid),
                );
                if mode == MenuMode::Custom {
                    theme_slider(l, tr("Menu density"), Slide::MenuDensity);
                    theme_slider(l, tr("Menu blur"), Slide::MenuBlur);
                }
            }
            theme_slider(l, tr("Colour mix"), Slide::Tone);
            l.toggle(tr("Outline"), "", cfg.look.outline, |c| c.look.outline ^= true);
            personal(l);
            l.section(tr("Text and media"));
            l.field(tr("Typeface"), tr("Name of an installed font; empty for the system one"), Field::Font, "Segoe UI");
            l.toggle(tr("Scroll long titles"), "", cfg.look.marquee, |c| c.look.marquee ^= true);
            l.toggle(tr("Colour from the album cover"), "", cfg.look.album_colour, |c| c.look.album_colour ^= true);
        }
        Page::Motion => {
            l.toggle(tr("Interface animation"), "", cfg.look.animations, |c| c.look.animations ^= true);
            l.toggle(tr("Pause animations in Battery Saver"), tr("Also pauses scrolling titles and the audio visualizer."), cfg.general.pause_on_saver, |c| c.general.pause_on_saver ^= true);
            if st.motion_paused() && st.look.animations && cfg.look.animations {
                l.note(tr("Battery Saver is active. Effects will resume automatically."));
            } else if !st.look.animations {
                l.note(tr("Animation effects are switched off in Windows, so everything appears at once here too."));
            }
            motion::rows(l);
            motion::edge(l);
            l.toggle(tr("Edge indicator"), tr("Visible only when the bar is fully hidden."), cfg.bar.edge_indicator, |c| c.bar.edge_indicator ^= true);
            l.note(tr("Move to the screen edge to reveal the bar over a full-screen window."));
            l.button(
                tr("Restore motion defaults"),
                "",
                tr("Reset effects"),
                Act::Set(Rc::new(|cfg| {
                    let b = Bar::default();
                    cfg.look.animations = true;
                    cfg.look.style = MotionStyle::default();
                    cfg.look.speed = MotionSpeed::default();
                    cfg.bar.edge_indicator = b.edge_indicator;
                    cfg.bar.edge_depth = b.edge_depth;
                    cfg.bar.edge_dwell_ms = b.edge_dwell_ms;
                    cfg.bar.leave_delay_ms = b.leave_delay_ms;
                    cfg.bar.motion = b.motion;
                    cfg.bar.module_motion.clear();
                    cfg.bar.visualizer = b.visualizer;
                    cfg.bar.hover_lift = b.hover_lift;
                    cfg.bar.icon_effect = b.icon_effect;
                    cfg.bar.magnify = b.magnify;
                    cfg.bar.hover_zoom = b.hover_zoom;
                    cfg.bar.animate_launch = b.animate_launch;
                    cfg.bar.window_flight = b.window_flight;
                })),
            );
            if !cfg.look.animations {
                return;
            }
            l.section(tr("General"));
            l.toggle(
                tr("Smooth blur and previews on fast displays"),
                tr("Up to 120 Hz on AC power and 60 Hz on battery. Windows display settings stay unchanged."),
                cfg.general.high_refresh_motion,
                |c| c.general.high_refresh_motion ^= true,
            );
            l.pick(tr("Character"), "", picks!(cfg.look.style, look.style; tr("Springy") => MotionStyle::Springy, tr("Calm") => MotionStyle::Calm));
            l.pick(tr("Speed"), "", picks!(cfg.look.speed, look.speed; tr("Relaxed") => MotionSpeed::Relaxed, tr("Standard") => MotionSpeed::Normal, tr("Snappy") => MotionSpeed::Snappy));
            l.section(tr("Apps"));
            l.toggle(tr("Open from the dock"), tr("Use the dock icon for Windows minimize and restore"), cfg.bar.window_flight, |c| c.bar.window_flight ^= true);
            l.pick(
                tr("Hover lift"),
                "",
                picks!(cfg.bar.hover_lift, bar.hover_lift;
                tr("Off") => 0, tr("Subtle") => 2, tr("Medium") => 4, tr("Strong") => 6),
            );
            l.pick(
                tr("Icon selection"),
                "",
                picks!(cfg.bar.icon_effect, bar.icon_effect;
                tr("Off") => IconEffect::Off, tr("Lift") => IconEffect::Lift, tr("Pulse") => IconEffect::Pulse, tr("Jump") => IconEffect::Jump),
            );
            if st.animates() && cfg.bar.icon_effect != IconEffect::Off {
                l.button(tr("Preview on Start"), "", tr("Try effect"), Act::PreviewIcon);
            }
            l.toggle(tr("Magnify icons"), "", cfg.bar.magnify, |c| c.bar.magnify ^= true);
            if cfg.bar.magnify {
                theme_slider(l, tr("Hover scale"), Slide::HoverZoom);
            }
            if cfg.look.style == MotionStyle::Springy && cfg.bar.icon_effect != IconEffect::Off {
                l.toggle(tr("Animate while launching"), "", cfg.bar.animate_launch, |c| c.bar.animate_launch ^= true);
            }
        }
        Page::Bar => {
            blocks::rows(l);
            l.section(tr("Media player"));
            let player = cfg.bar.show_media && cfg.bar.module_enabled(Island::Pill);
            l.switch(tr("Now playing on the bar"), tr("Click a track to open playback controls"), player, Act::Set(Rc::new(move |cfg| set_player(&mut cfg.bar, !player))));
            if player && cfg.look.animations && st.look.animations {
                l.toggle(tr("Audio visualizer"), tr("Analyse playback locally while the music widget is visible"), cfg.bar.visualizer, |c| c.bar.visualizer ^= true);
            }
            l.section(tr("Position"));
            if cfg.bar.fit_taskbar && cfg.bar.float_on_desktop && cfg.bar.hide == Hide::Never {
                l.pick(tr("Gap above and below"), "", picks!(cfg.bar.window_gap, bar.window_gap; "Windows"=>0,"4"=>4,"6"=>6,"8"=>8,"12"=>12));
                l.note(tr("Applies under maximised windows during replacement. Choose Windows to keep the original work area."));
            }
            l.pick(tr("Side margins"), "", picks!(cfg.bar.side_gap, bar.side_gap; "8"=>8,"12"=>12,"16"=>16,"24"=>24,"32"=>32));
            if !replacing {
                l.pick(tr("Place on the screen"), "", picks!(cfg.bar.edge, bar.edge; tr("Bottom") => Edge::Bottom, tr("Top") => Edge::Top));
            }
            l.toggle(tr("On every screen"), "", cfg.bar.all_screens, |c| c.bar.all_screens ^= true);
            if cfg.bar.all_screens {
                l.pick(
                    tr("Open apps"),
                    tr("On the bar of each screen"),
                    picks!(cfg.bar.apps_on, bar.apps_on; tr("All") => AppsOn::Everywhere, tr("All on main") => AppsOn::MainAndOwn, tr("Only its own") => AppsOn::Own),
                );
            }
            l.toggle(tr("Floating panels"), tr("Open panels without moving the icons on the bar"), cfg.bar.floating_panels, |c| c.bar.floating_panels ^= true);
            l.section(tr("Main modules"));
            for item in [Island::Apps, Island::Status, Island::Pill] {
                let on = cfg.bar.module_enabled(item);
                let subtitle = if item == Island::Pill { tr("Player, timer and banners") } else { "" };
                l.switch(island_name(item), subtitle, on, Act::Set(Rc::new(move |cfg| cfg.bar.show_module(item, !on))));
            }
            l.note(tr("One of Apps or Clock stays available for opening settings."));
            if cfg.bar.module_enabled(Island::Status) {
                l.section(tr("Status indicators"));

                l.toggle(tr("Show the date next to the clock"), "", cfg.bar.show_date, |c| c.bar.show_date ^= true);
                l.toggle(tr("Input language"), tr("Click to switch. Hidden on narrow screens."), cfg.bar.show_language, |c| c.bar.show_language ^= true);
                l.pick(
                    tr("Battery percentage"),
                    "",
                    picks!(cfg.bar.battery_text, bar.battery_text; tr("Inside") => BatteryText::Inside, tr("Beside") => BatteryText::Beside, tr("Hidden") => BatteryText::Hidden),
                );
                l.toggle(tr("Show volume as a percentage"), "", cfg.bar.show_volume, |c| c.bar.show_volume ^= true);
                l.toggle(tr("Custom tray"), tr("Drag icons between the tray and the bar."), cfg.bar.custom_tray, |c| c.bar.custom_tray ^= true);
                if cfg.bar.custom_tray {
                    l.note(tr("Shift + right-click the arrow for the Windows tray. Pins only change in Smooth."));
                }
            }
            l.section(tr("Widget details"));
            if st.bar_order(l.ui.ctx.monitor).contains(&Island::Disk) {
                l.pick(tr("On the disk island"), "", picks!(cfg.bar.disk, bar.disk; tr("Free space") => DiskShows::Free, tr("Activity") => DiskShows::Activity));
                let drive = cfg.bar.disk_letter.map_or_else(|| tr("Automatic").to_string(), |d| format!("{d}:"));
                l.button(tr("Drive on the bar"), &drive, tr("Choose"), Act::Open(What::Widget(Island::Disk)));
            }
            l.pick(tr("Refresh interval"), "", picks!(cfg.bar.stats_seconds, bar.stats_seconds; tr("1 s") => 1, tr("2 s") => 2, tr("5 s") => 5));
        }
        Page::Dock => {
            if let Some(q) = l.row(tr("App icon size"), "", 250.0) {
                let size = cfg.bar.icon_size;
                let width = (q.w - 66.0).clamp(0.0, 132.0);
                let slider = rect(q.right() - width - 66.0, q.cy() - 14.0, width, 28.0);
                let range = Bar::ICON_SIZE_MAX - Bar::ICON_SIZE_MIN;
                l.ui.adjust(slider.center(slider.w, 30.0), (size - Bar::ICON_SIZE_MIN) / range, tr("App icon size"), Slide::IconSize);
                let color = l.ui.c.text;
                l.ui.right(&format!("{} px", size as u32), rect(q.right() - 58.0, q.y, 58.0, q.h), 12.5, 400, color);
            }
            l.pick(tr("Icon spacing"), "", picks!(cfg.bar.slot, bar.slot; tr("Compact") => 38, tr("Normal") => 42, tr("Roomy") => 48));
            l.toggle(tr("Active app highlight"), "", cfg.bar.highlight_active, |c| c.bar.highlight_active ^= true);
            l.pick(
                tr("Running indicator"),
                "",
                picks!(cfg.bar.indicator, bar.indicator;
                tr("Line") => AppIndicator::Line, tr("Dot") => AppIndicator::Dot, tr("Off") => AppIndicator::Off),
            );
            l.section(tr("Running apps"));
            l.toggle(tr("Click again to minimise"), tr("For an app with one window"), cfg.bar.minimize, |c| c.bar.minimize ^= true);
            l.button(tr("Mouse actions"), middle_label(cfg.bar.middle_action()), tr("Configure"), Act::Open(What::Settings(Page::Keys)));
            l.toggle(tr("Jump Lists"), tr("Right-click an app for recent items and shortcuts."), cfg.bar.jump_lists, |c| c.bar.jump_lists ^= true);
            l.toggle(tr("Window previews"), tr("Point to an app to see its windows."), cfg.bar.previews, |c| c.bar.previews ^= true);
            if cfg.bar.previews {
                l.pick(
                    tr("Preview content"),
                    tr("Icons and lists hide window contents. Titles remain visible."),
                    picks!(cfg.bar.window_preview, bar.window_preview;
                    tr("Live view") => WindowPreview::Live, tr("Icons") => WindowPreview::Icons, tr("List") => WindowPreview::List),
                );
                l.toggle(tr("Playback in previews"), tr("Show controls under a player’s windows."), cfg.home.preview_controls(), |c| c.home.preview_media = Some(!c.home.preview_controls()));
            }
            l.toggle(tr("Show names while pointing"), if cfg.bar.previews { tr("Window previews take priority over app names.") } else { "" }, cfg.bar.labels, |c| c.bar.labels ^= true);
            if cfg.bar.previews || cfg.bar.labels {
                l.pick(tr("Hover delay"), "", picks!(cfg.bar.preview_ms, bar.preview_ms; tr("0.2 s") => 200, tr("0.45 s") => 450, tr("0.8 s") => 800));
            }
            for id in &cfg.bar.hidden_apps {
                let k = id.clone();
                l.private_button(&st.app_name(id), tr("Hidden from the bar"), tr("Show again"), Act::Set(Rc::new(move |c| c.bar.hidden_apps.retain(|x| *x != k))));
            }
        }
        Page::Home => {
            quick_editor(l);
            l.section(tr("Calendar and widgets"));
            l.toggle(tr("Media controls"), tr("Show the player in the calendar."), cfg.home.media, |c| c.home.toggle_calendar_media());
            l.toggle(tr("Timer and focus"), "", cfg.home.timer, |c| c.home.timer ^= true);
            l.toggle(tr("To do"), "", cfg.home.todo, |c| c.home.todo ^= true);
            l.toggle(tr("Calendar"), "", cfg.home.calendar, |c| c.home.calendar ^= true);
            if cfg.home.timer {
                l.section(tr("Focus"));
                l.pick(tr("Duration in minutes"), "", picks!(cfg.home.focus_minutes, home.focus_minutes; "15" => 15, "25" => 25, "45" => 45, "60" => 60, "90" => 90));
            }
        }
        Page::Search => {
            l.section(tr("Start"));
            l.toggle(tr("Open Smooth Start with Win"), tr("Only during taskbar replacement. Win shortcuts stay with Windows."), cfg.general.smooth_start, |c| c.general.smooth_start ^= true);
            l.pick(tr("Columns"), "", picks!(cfg.search.columns, search.columns; "4" => 4, "5" => 5, "6" => 6));
            l.toggle(tr("Try the other keyboard layout"), tr("Find apps typed with Russian or English keys."), cfg.search.layout_lookup, |c| c.search.layout_lookup ^= true);
            l.toggle(tr("Show all apps"), tr("Pinned apps and search stay available"), cfg.search.all_apps, |c| c.search.all_apps ^= true);
            if cfg.search.all_apps {
                l.pick(tr("Rows of apps"), tr("Fewer rows on smaller screens"), picks!(cfg.search.rows, search.rows; "2" => 2, "3" => 3, "4" => 4));
            }
            if let Some(q) = l.row(tr("Grid preview"), st.selected_group().map_or("", |g| g.name.as_str()), 152.0) {
                let (cols, pins, apps) = super::start::grid_preview(st, l.ui.ctx);
                let top = pins.div_ceil(cols);
                let rows = top + apps.div_ceil(cols);
                let step = (37.0 / rows.max(1) as f32).min(10.0);
                if rows == 0 {
                    l.ui.p.fill(rect(q.cx() - 10.0, q.cy() - 1.0, 20.0, 2.0), 1.0, l.ui.c.faint);
                }
                for i in 0..rows {
                    let (count, colour) = if i < top { (pins - i * cols, l.ui.c.accent) } else { (apps - (i - top) * cols, l.ui.c.dim) };
                    for j in 0..count.min(cols) {
                        let x = q.right() - 12.0 - 20.0 * (cols - 1 - j) as f32;
                        let y = q.cy() + (i as f32 - (rows - 1) as f32 * 0.5) * step;
                        l.ui.p.fill(rect(x, y - 2.0, 12.0, 4.0), 2.0, colour);
                    }
                }
            }
            l.toggle(tr("Show account name"), "", cfg.search.show_name, |c| c.search.show_name ^= true);
            if cfg.search.show_name {
                l.field(tr("What to call you"), "", Field::Name, st.user.split(' ').next().unwrap_or(""));
            }
            l.section(tr("Search"));
            l.toggle(tr("Web results"), tr("Show links, web shortcuts and search suggestions"), cfg.search.web, |c| c.search.web ^= true);
            if cfg.search.web {
                l.pick(
                    tr("Search the web with"),
                    "",
                    picks!(cfg.search.engine, search.engine; "Google" => Engine::Google, "DuckDuckGo" => Engine::DuckDuckGo, "Bing" => Engine::Bing, "Brave" => Engine::Brave),
                );
            }
            l.note(if cfg.search.web {
                tr("Type a sum to calculate it, “timer 10” to start a timer, “yt”, “gh”, “wiki” or “maps” and a few words to search there.")
            } else {
                tr("Try 2 + 2 or timer 10. Only local results are shown.")
            });
        }
        Page::Alerts => {
            l.toggle(tr("Show Windows notifications in Home"), "", cfg.home.notifications, |c| c.home.notifications ^= true);
            if cfg.home.notifications {
                if st.note_status == NoteStatus::Unavailable {
                    l.button(tr("Could not read notifications"), tr("Check the Windows connection without changing permissions."), tr("Try again"), Act::RefreshNotes);
                } else if st.note_status == NoteStatus::Checking {
                    l.row(tr("Checking notifications…"), "", 0.);
                } else if st.note_status == NoteStatus::Ready {
                    l.button(tr("Windows notifications connected"), tr("Smooth can show messages delivered to the Windows Action Center."), tr("Refresh"), Act::RefreshNotes);
                } else {
                    if st.asked_for_notes {
                        l.button(tr("Windows is not sharing notifications"), "", tr("Open settings"), Act::Url("ms-settings:privacy-notifications".into()));
                    } else {
                        l.button(tr("Windows is not sharing notifications"), "", tr("Allow access"), Act::NotificationAccess);
                    }
                }
                if st.note_status != NoteStatus::Ready {
                    l.note(tr("Missing a message in Win+A? Enable Windows notifications in the app that sends it."));
                }
                let banners = cfg.alerts.in_pill && cfg.bar.module_enabled(Island::Pill);
                l.switch(
                    tr("Banners in Smooth"),
                    tr("Only new notifications"),
                    banners,
                    Act::Set(Rc::new(move |c| {
                        c.alerts.in_pill = !banners;
                        if !banners {
                            c.bar.show_module(Island::Pill, true);
                        }
                    })),
                );
                if banners {
                    if cfg.bar.all_screens {
                        l.toggle(tr("Banners only on the main screen"), tr("Keep notifications off secondary displays. Home stays available on each screen."), cfg.alerts.banners_on_main, |c| {
                            c.alerts.banners_on_main ^= true
                        });
                    }
                    l.toggle(tr("Hide message text on the bar"), tr("Show only the app name. Messages remain visible in Home."), cfg.alerts.hide_banner_text, |c| c.alerts.hide_banner_text ^= true);
                    l.toggle(tr("Window requests attention"), tr("If an app flashes its icon without a Windows notification, show its name once."), cfg.alerts.window_attention, |c| {
                        c.alerts.window_attention ^= true
                    });
                    l.section(tr("Banner preview"));
                    let sample = l.a.cut_top(52.).inset(0., 3.);
                    if l.needed(sample) {
                        super::bar::banner_sample(l.ui, sample);
                    }
                    l.toggle(tr("Do not disturb"), tr("New ones wait quietly in the home panel"), cfg.alerts.do_not_disturb, |c| c.alerts.do_not_disturb ^= true);
                    if !cfg.alerts.do_not_disturb {
                        l.pick(tr("For how long"), "", picks!(cfg.alerts.seconds, alerts.seconds; tr("4 s") => 4, tr("6 s") => 6, tr("10 s") => 10, tr("20 s") => 20));
                    }
                }
                l.note(tr("Right-click a notification in Home to mute banners from that app only."));
                l.note(tr("The trash button clears all notifications in Windows, even those outside the list."));
                if !cfg.alerts.muted.is_empty() {
                    l.section(tr("From other programs"));
                    for id in &cfg.alerts.muted {
                        let k = id.clone();
                        l.private_button(&st.app_name(id), tr("Muted"), tr("Unmute"), Act::Set(Rc::new(move |c| c.alerts.muted.retain(|x| *x != k))));
                    }
                }
            }
            l.section("Windows");
            l.button(tr("Notification settings"), "", tr("Open"), Act::Url("ms-settings:notifications".into()));
            l.button(tr("Windows Action Center"), "Win + A", tr("Open"), Act::OpenActionCentre);
        }
        Page::Keys => {
            l.section(tr("Mouse"));
            let choices = MiddleAction::ALL
                .iter()
                .map(|&action| {
                    let set: Change = Rc::new(move |c: &mut Config| c.bar.choose_middle(action));
                    (middle_label(action), cfg.bar.middle_action() == action, set)
                })
                .collect::<Vec<_>>();
            l.pick(tr("Middle-click on an app"), tr("Only on the bar. Close and preview apply to running apps."), &choices);
            l.toggle(tr("Wheel over the speaker"), tr("Hold Shift for 1% steps. Middle-click to mute."), cfg.bar.wheel_volume, |c| c.bar.wheel_volume ^= true);
            l.pick(tr("Volume step"), "", picks!(cfg.bar.volume_step, bar.volume_step; "1%" => 1, "2%" => 2, "5%" => 5));
            l.toggle(tr("Number pinned apps"), tr("Ctrl+1 to Ctrl+9 opens a pin in the selected Start group."), cfg.search.numbered_pins, |c| c.search.numbered_pins ^= true);
            l.section(tr("In Smooth"));
            l.shortcut(tr("Keys and mouse"), "F1");
            l.shortcut(tr("Next or previous control"), "Tab / Shift+Tab");
            l.shortcut(tr("Context menu"), "Shift+F10");
            l.shortcut(tr("Back or close"), "Esc");
            l.section(tr("Start"));
            l.shortcut(tr("Search"), "Ctrl+F");
            l.shortcut(tr("App index"), "Ctrl+L");
            l.shortcut(tr("Pinned groups"), "Ctrl+G");
            l.shortcut(tr("New group"), "Ctrl+Shift+G");
            l.shortcut(tr("Rename group"), "F2");
            l.shortcut(tr("Change group"), "Ctrl+Tab");
            l.shortcut(tr("Move a pin"), "Ctrl + ← ↑ ↓ →");
            l.section(tr("Settings"));
            l.shortcut(tr("Find a setting"), "Ctrl+F");
            l.shortcut(tr("Change section"), "Ctrl+Tab");
            l.shortcut(tr("Previous section"), "Ctrl+Shift+Tab");
            l.shortcut(tr("Try an animation"), "Ctrl+Enter");
            l.shortcut(tr("Undo or redo a style change"), "Ctrl+Z / Ctrl+Y");
            l.section(tr("After enabling taskbar replacement"));
            l.shortcut(tr("Toggle Windows taskbar"), "Ctrl+Alt+F9");
            l.shortcut(tr("Quit"), "Ctrl+Alt+F10");
            l.note(tr("Win shortcuts, Alt+Tab and volume keys stay with Windows."));
        }
        Page::Ai => {
            l.section(tr("Where the numbers come from"));
            match st.found.t3 {
                Some(n) => {
                    let sub = format!("{} {}", tr("Found:"), plural(n as u64, "account with limits", "accounts with limits", ["konto z limitami", "konta z limitami", "kont z limitami"]));
                    l.toggle("T3 Code", &sub, cfg.ai.t3, |c| c.ai.t3 ^= true)
                }
                None => {
                    l.row("T3 Code", tr("Not on this PC. It knows the limits of all accounts you use in it"), 0.0);
                }
            }
            if st.claude_ready {
                l.row("Claude Code", tr("Connected: limits update while you use it"), 0.0);
            } else {
                l.button("Claude Code", tr("Reads your limits from its status line, never your account"), tr("Connect"), Act::ClaudeSetup);
            }
            l.toggle("Codex", tr("Reads what it writes down on this PC"), cfg.ai.codex, |c| c.ai.codex ^= true);
            for (i, s) in cfg.ai.sources.iter().enumerate() {
                let name = if s.starts_with("https://") { short_url(s) } else { smooth_platform::util::file_stem(s) };
                let sub = match st.found.own.get(i) {
                    Some(0) => tr("No limits in there").to_string(),
                    Some(n) => plural(*n as u64, "account with limits", "accounts with limits", ["konto z limitami", "konta z limitami", "kont z limitami"]),
                    None => String::new(),
                };
                let gone = s.clone();
                l.button(&name, &sub, tr("Remove"), Act::Set(Rc::new(move |c| c.ai.sources.retain(|x| *x != gone))));
            }
            l.field(tr("Something else"), tr("A JSON file or an https:// address"), Field::Limits, "C:\\…\\limits.json");
            l.button(tr("Example of such a file"), tr("Any program or script can write one"), tr("Copy"), Act::Copy(EXAMPLE.into()));
            if !st.accounts.is_empty() {
                l.section(tr("Accounts"));
                for (p, seat) in st.accounts.iter().zip(seats(&cfg.ai, &st.accounts)) {
                    let used = p.main(cfg.ai.number, utc(st)).map_or(String::new(), |w| limit(&cfg.ai, w.used));
                    let sub = if p.maker == p.name { used } else { format!("{}, {used}", p.maker) };
                    let to = |s: Seat| -> Change {
                        let id = p.id.clone();
                        Rc::new(move |c: &mut Config| {
                            c.ai.accounts.insert(id.clone(), s);
                        })
                    };
                    l.pick(&p.name, &sub, &[(tr("On the bar"), Seat::Bar), (tr("In the panel"), Seat::Panel), (tr("Hidden"), Seat::Hidden)].map(|(n, s)| (n, seat == s, to(s))));
                }
            }
            l.section(tr("On the bar"));
            l.pick(
                tr("How much to show"),
                tr("A click always shows everything"),
                picks!(cfg.ai.detail, ai.detail; tr("Only rings") => Detail::Rings, tr("Numbers") => Detail::Numbers, tr("Names too") => Detail::Names),
            );
            l.pick(tr("Numbers and rings show"), "", picks!(cfg.ai.count, ai.count; tr("What is left") => Count::Left, tr("What is used") => Count::Used));
            l.pick(tr("Which limit"), "", picks!(cfg.ai.number, ai.number; tr("The most used") => Number::Fullest, tr("Session") => Number::Session, tr("Week") => Number::Week));
            let on = cfg.bar.order.contains(&Island::Ai);
            l.switch(tr("Show this island"), "", on, Act::Set(Rc::new(move |c| if on { c.bar.order.retain(|x| *x != Island::Ai) } else { c.bar.order.push(Island::Ai) })));
            l.section(tr("Notifications"));
            l.toggle(tr("Tell me about my limits"), tr("When one is nearly used up, and when it is back"), cfg.ai.warn, |c| c.ai.warn ^= true);
        }
        Page::Feeds => {
            l.section(tr("Weather"));
            match &cfg.weather.town {
                Some(t) => l.private_button(&t.name, &t.region, tr("Remove"), Act::Set(Rc::new(|c| c.weather.town = None))),
                None => {
                    l.field(tr("Town"), tr("Weather comes from Open-Meteo once you choose one"), Field::Town, tr("Search for a town"));
                    for t in st.towns.iter().take(6) {
                        l.private_button(&t.name, &t.region, tr("Choose"), Act::Town(t.clone()));
                    }
                }
            }
            l.pick(tr("Units"), "", picks!(cfg.weather.units, weather.units; "°C" => Units::Celsius, "°F" => Units::Fahrenheit));
            l.section(tr("Calendars"));
            for (i, u) in cfg.feeds.calendars.iter().enumerate() {
                l.private_button(
                    &short_url(u),
                    tr("Refreshes every half hour"),
                    tr("Remove"),
                    Act::Set(Rc::new(move |c| {
                        if i < c.feeds.calendars.len() {
                            c.feeds.calendars.remove(i);
                        }
                    })),
                );
            }
            l.field(tr("Add a calendar"), tr("Paste a private .ics URL and press Enter"), Field::Calendar, "https://…");
            l.section(tr("Accounts"));
            l.field("GitHub", tr("Shows public contributions of this user"), Field::Github, tr("User name"));
        }
        Page::Privacy => {
            l.section(tr("What stays here"));
            l.note(tr("Your settings, pins, tasks and calendar entries stay in the local .data folder. Clipboard history and screen time tracking are off."));
            if cfg.home.notifications {
                l.note(tr("Windows notifications stay in memory while enabled. Dismissing a card also removes it from Windows."));
            }
            l.section(tr("What goes online"));
            l.note(tr("Updates are disabled. Configured weather, calendars and GitHub use the network. Web searches open in your browser."));
            l.button(tr("Your data"), "", tr("Open folder"), Act::Url(smooth_platform::util::data_dir().to_string_lossy().into_owned()));
        }
        Page::About => {
            l.section(smooth_core::APP);
            l.row(PRODUCT, &format!("{} {} · Windows 10 x64", tr("Version"), VERSION), 0.0);
            l.note(tr("Free software under the GPL 3.0 licence. An independent project, not connected with Microsoft."));
            l.button(tr("Quit"), tr("The Windows taskbar comes back at once"), tr("Quit"), Act::Quit);
            measurement(l);
        }
    }
}

/// Limits from anywhere, in the format of `usage::own`.
const EXAMPLE: &str = r#"{"name": "Budget", "windows": [{"label": "Tokens", "used": 40, "of": 200, "resets_at": "2027-02-01", "minutes": 43200}]}"#;

fn themes(l: &mut List) {
    use smooth_core::color::{rgb, Color, Palette};
    let st = l.ui.st;
    let presets = crate::material::presets();
    let cols = if l.a.w >= 488.0 {
        6
    } else if l.a.w >= 254.0 {
        3
    } else {
        2
    };
    let rows = presets.len().div_ceil(cols);
    let mut grid = l.a.cut_top(90.0 * rows as f32);
    if !l.needed(grid) {
        return;
    }
    let ui = &mut l.ui;
    let c = ui.c;
    let current = st.cfg.look.skin();
    let width = grid.w / cols as f32;
    let mut row = Rect::default();
    for (i, (name, skin)) in presets.into_iter().enumerate() {
        if i % cols == 0 {
            row = grid.cut_top(90.0).inset(0.0, 3.0);
        }
        let r = row.cut_left(width).inset(2.5, 0.0);
        let selected = current == skin;
        let label = tr(name);
        let dark = match skin.theme {
            Theme::Auto => st.look.dark,
            Theme::Light => false,
            Theme::Dark => true,
        };
        let col = Color::parse(&skin.accent).unwrap_or(st.accent);
        let mut sample = Look::default();
        sample.apply_skin(&skin);
        let sample = crate::material::glass(Palette::new(dark, col, skin.tint), &sample, true);
        ui.p.fill(r, 13.0, if selected { c.raised } else { c.card });
        if selected {
            ui.p.stroke(r.inset(1.0, 1.0), 12.0, 1.6, c.accent);
        }
        let mut inner = r.inset(7.0, 7.0);
        let canvas = inner.cut_top(46.0);
        if skin.theme == Theme::Auto {
            ui.p.fill(canvas, 8.0, rgb(0xaaaaaa));
            ui.p.fill(canvas.inset(3.0, 3.0).cut_left((canvas.w - 6.0) * 0.5), 6.0, rgb(0x343434));
        } else {
            ui.p.fill(canvas, 8.0, if dark { rgb(0x111111) } else { rgb(0xbababa) }.mix(col, f32::from(skin.tone) * 0.004));
        }
        let dock = canvas.center((canvas.w - 8.0).min(76.0), 24.0);
        ui.p.fill(dock, 6.0, sample.solid);
        ui.p.stroke(dock, 6.0, 1.0, sample.rim);
        let step = (dock.w * 0.22).min(15.0);
        let d = step * 0.63;
        for (i, color) in [sample.accent, sample.text, sample.dim].into_iter().enumerate() {
            let item = dock.center(d, d).offset((i as f32 - 1.0) * step, 0.0);
            ui.p.fill(item, d * 0.32, color);
        }
        inner.cut_top(3.0);
        ui.center(label, inner, if width < 92.0 { 11.5 } else { 12.5 }, if selected { 600 } else { 400 }, if selected { c.text } else { c.dim });
        let b = ui.spot(r, label, 13.0, Act::Set(Rc::new(move |cfg| cfg.look.apply_skin(&skin))));
        b.role = Role::Radio(selected);
        b.detail = tr("Theme").into();
    }
}

fn glass_levels(l: &mut List) {
    let st = l.ui.st;
    let (b, look) = (&st.cfg.bar, &st.cfg.look);
    let selected = st.glass_module;
    l.section(tr("Module glass"));
    motion::choose(l, true);
    theme_slider(l, tr("Density"), selected.map_or(Slide::Tint, Slide::ModuleTint));
    if look.glass == Glass::Live {
        theme_slider(l, tr("Blur strength"), Slide::Blur(selected));
    }
    if let Some(i) = selected {
        if b.module_glass.contains_key(&i) {
            l.button(
                tr("Custom values"),
                "",
                tr("Use defaults"),
                Act::Set(Rc::new(move |c| {
                    c.bar.module_glass.remove(&i);
                })),
            );
        } else {
            l.note(tr("Follows the shared values until you change a slider."));
        }
        if !b.enabled_on(l.ui.st.layout_key(l.ui.ctx.monitor), i) {
            l.note(tr("The module will appear when it has content and enough room."));
        }
    } else if b.module_glass.is_empty() {
        l.note(tr("Choose a module to give it its own settings."));
    } else {
        l.button(tr("Keep the shared values only"), "", tr("Apply to all"), Act::Set(Rc::new(|c| c.bar.module_glass.clear())));
    }
}

fn theme_slider(l: &mut List, label: &str, slide: Slide) {
    let Some(units) = slide.visual_value(&l.ui.st.cfg) else { return };
    let suffix = if matches!(slide, Slide::Corners | Slide::IconSize) { " px" } else { "%" };
    let value = slide.range().fraction(f32::from(units));
    let width = (l.a.w * 0.45).min(235.0);
    if let Some(q) = l.row(label, "", width + 60.0) {
        let r = rect(q.right() - width, q.cy() - 12.0, width, 24.0);
        l.ui.right(&format!("{units}{suffix}"), rect(r.x - 64.0, q.y, 52.0, q.h), 12.5, 600, l.ui.c.dim);
        l.ui.adjust(r.center(r.w, 30.0), value, label, slide);
    }
}

fn personal(l: &mut List) {
    let look = &l.ui.st.cfg.look;
    let saved = look.personal.as_ref();
    let current = saved.is_some_and(|s| *s == look.skin());
    let Some(mut q) = l.row(tr("My theme"), "", 225.0) else { return };
    let save = q.cut_right(if saved.is_some() { (q.w * 0.54).min(118.0) } else { 118.0 });
    if current {
        l.ui.center(tr("Saved"), save, 13.0, 600, l.ui.c.dim);
    } else {
        let label = if saved.is_some() { tr("Overwrite") } else { tr("Save theme") };
        l.ui.button(save.center((save.w - 2.0).min(116.0), 32.0), None, label, Kind::Normal, Act::Set(Rc::new(|cfg| cfg.look.personal = Some(cfg.look.skin()))));
        if saved.is_some() {
            q.cut_right(7.0);
            let restore = q.cut_right(q.w.min(98.0));
            l.ui.button(
                restore.center(restore.w, 32.0),
                None,
                tr("Apply"),
                Kind::Normal,
                Act::Set(Rc::new(|cfg| {
                    if let Some(skin) = cfg.look.personal.clone() {
                        cfg.look.apply_skin(&skin);
                    }
                })),
            );
        }
    }
}

fn background(l: &mut List) {
    let st = l.ui.st;
    let current = st.cfg.look.glass;
    l.pick(
        tr("Bar background"),
        "",
        picks!(current, look.glass;
        tr("Blur") => Glass::Live, tr("Glass") => Glass::Clear, tr("Wallpaper") => Glass::Wallpaper, tr("Solid") => Glass::Solid),
    );
    l.note(match current {
        _ if st.strong_contrast() => tr("High contrast is on"),
        Glass::Solid => tr("Opaque surfaces for better contrast."),
        _ if !st.look.transparency => tr("Enable transparency in Windows for translucent surfaces."),
        Glass::Live => tr("Blur stays inside the blocks. The gaps remain clear."),
        Glass::Clear => tr("See the background through each group."),
        Glass::Wallpaper if st.wallpaper.is_none() => tr("No wallpaper found. Using glass."),
        Glass::Wallpaper => tr("Blur the wallpaper inside each group."),
    });
    let bar = &st.cfg.bar;
    l.pick(
        tr("Module tint"),
        "",
        picks!(bar.adaptive_background, bar.adaptive_background;
        tr("Theme colour") => false, tr("Match window") => true),
    );
    if bar.adaptive_background {
        if !crate::replacement::active() {
            l.note(tr("Window tint needs taskbar replacement on the main display."));
        } else if bar.edge != Edge::Bottom || !bar.fit_taskbar || bar.hide != Hide::Never {
            l.note(tr("Choose Automatic or Compact and turn off auto-hide to match the window."));
            l.button(tr("Bar style"), "", tr("Configure"), Act::Open(What::Settings(Page::Bar)));
        } else {
            l.note(tr("Only the glass picks up the window colour. Gaps stay transparent."));
        }
    }
}

fn accent(l: &mut List) {
    let st = l.ui.st;
    let cur = st.cfg.look.accent.clone();
    let step = ((l.a.w - 122.0) / 10.0).clamp(21.0, 31.0);
    let note = match cur.as_str() {
        _ if l.a.w < 540.0 => "",
        "" => tr("Automatic follows the wallpaper"),
        "windows" => tr("As in Windows"),
        crate::material::MONO => tr("Monochrome"),
        hex => hex,
    };
    let wrap = l.a.w < 316.0;
    let cols = if wrap { 5 } else { 10 };
    let mut q = if wrap {
        l.section(tr("Accent"));
        let r = l.a.cut_top(72.0).inset(4.0, 0.0);
        if !l.needed(r) {
            return;
        }
        r
    } else {
        let Some(q) = l.row(tr("Accent"), note, step * 10.0) else { return };
        q
    };
    let c = l.ui.c;
    let choices = ["", "windows", crate::material::MONO, "#7aa2f7", "#a78bfa", "#f472b6", "#fb923c", "#facc15", "#4ade80", "#2dd4bf"];
    let dx = if wrap { q.w / cols as f32 } else { step.min(q.w / cols as f32) };
    let mut row = Rect::default();
    for (i, hex) in choices.iter().enumerate() {
        if i % cols == 0 {
            row = if wrap { q.cut_top(36.0) } else { q.cut_right(dx * cols as f32) };
        }
        let r = row.cut_left(dx).center(dx, 28.0);
        let letter = match *hex {
            "" => "A",
            "windows" => "W",
            _ => "",
        };
        let own = st.look.accent.filter(|_| *hex == "windows").map(|c| smooth_core::color::readable(smooth_core::color::rgb(c)));
        let col = own.or(smooth_core::color::Color::parse(hex)).unwrap_or(st.accent);
        l.ui.p.circle(r.cx(), r.cy(), 10.0, col);
        if !letter.is_empty() {
            l.ui.center(letter, r, 11.0, 600, smooth_core::color::rgb(0x101014));
        }
        if *hex == cur {
            l.ui.p.ring(r.cx(), r.cy(), 12.6, 1.8, 1.0, c.text, c.text);
        }
        let v = hex.to_string();
        let name = match *hex {
            "" => tr("Automatic"),
            "windows" => tr("As in Windows"),
            crate::material::MONO => tr("Monochrome"),
            _ => hex,
        };
        l.ui.spot(r, name, 13.0, Act::Set(Rc::new(move |c| c.look.accent = v.clone()))).role = Role::Radio(*hex == cur);
    }
}

fn short_url(u: &str) -> String {
    let authority = u.split_once("://").map_or("", |(_, rest)| rest).split(['/', '?', '#', '\\']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or("");
    if host.is_empty() {
        "…".into()
    } else {
        format!("{host}/…")
    }
}

fn set_player(bar: &mut Bar, show: bool) {
    if show {
        bar.show_module(Island::Pill, true);
    }
    bar.show_media = show;
}

#[test]
fn hiding_media_preserves_events_and_can_restore_an_old_profile() {
    let mut bar = Bar::default();
    bar.show_module(Island::Pill, false);
    set_player(&mut bar, true);
    assert!(bar.module_enabled(Island::Pill) && bar.show_media);
    set_player(&mut bar, false);
    assert!(bar.module_enabled(Island::Pill) && !bar.show_media);
    assert!(pages().any(|p| p == Page::Alerts));
    assert!(pages().any(|p| p == Page::Keys));
    assert!(!pages().any(|p| p == Page::Ai));
}
#[test]
fn keyboard_settings_follow_the_visible_sidebar_in_both_directions() {
    for p in pages() {
        assert_eq!(adjacent(adjacent(p, false), true), p);
        assert_ne!(adjacent(p, false), Page::Ai);
        assert_ne!(adjacent(p, false), Page::Find);
    }
    assert_eq!(adjacent(Page::About, false), Page::General);
    assert_eq!(adjacent(Page::General, true), Page::About);
}
#[test]
fn calendar_label_omits_private_urls() {
    assert_eq!(short_url("https://user:pass@calendar.test?token=abcd"), "calendar.test/…");
    assert_eq!(short_url("https://calendar.test/path?a=token#fragment"), "calendar.test/…");
    assert_eq!(short_url("private-token"), "…");
}
