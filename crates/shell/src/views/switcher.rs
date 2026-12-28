//! Window switcher. Keep the card and button sizes usable on a crowded screen.
//! Only the visible page owns thumbnail registrations.
use crate::state::*;
use crate::ui::*;
use smooth_core::config::WindowPreview;
use smooth_core::i18n::tr;
use smooth_core::rect;

const PAD: f32 = 16.0;
const HEAD: f32 = 32.0;
const FILTER: f32 = 40.;
const FOOT: f32 = 40.;
const CORNER: f32 = 10.;

#[derive(Clone, Copy, Debug)]
pub struct Grid {
    cols: usize,
    rows: usize,
    first: usize,
    len: usize,
    w: f32,
    h: f32,
}

impl Grid {
    fn capacity(self) -> usize {
        self.cols * self.rows
    }
    fn pages(self) -> usize {
        self.len.div_ceil(self.capacity())
    }
    fn footer(self) -> f32 {
        if self.pages() > 1 {
            FOOT
        } else {
            0.
        }
    }
    pub fn number(self, local: usize) -> Option<usize> {
        (local < self.capacity() && self.first + local < self.len).then_some(self.first + local)
    }
    pub fn move_by(self, selected: usize, down: bool, page: bool) -> usize {
        let step = if page { self.capacity() } else { self.cols };
        if !down {
            return selected.checked_sub(step).unwrap_or(selected);
        }
        let next = selected / step * step + step;
        if next >= self.len {
            selected
        } else {
            (selected + step).min(self.len - 1)
        }
    }
}

fn grid(len: usize, selected: usize, filter: bool, ctx: Ctx) -> Grid {
    let n = len.max(1);
    let width = (ctx.w * 0.90 - 2. * PAD).max(1.);
    let height = (ctx.h * 0.80 - 2. * PAD - if filter { FILTER } else { 0. }).max(1.);
    let max_cols = (width / 174.).floor().clamp(1., 4.) as usize;
    let max_rows = |h: f32| (h / 122.).floor().clamp(1., 3.) as usize;
    let paged = n > max_cols * max_rows(height);
    let room = if paged { (height - FOOT).max(1.) } else { height };
    let rows = max_rows(room);
    let count = n.min(max_cols * rows);
    let tile = |cols: usize| (width / cols as f32).min(330.).min((room / count.div_ceil(cols) as f32 - HEAD) * 1.6).max(1.);
    let range = count.div_ceil(rows)..=count.min(max_cols);
    let most = range.clone().map(tile).fold(0., f32::max);
    let shape = |cols: usize| {
        let rows = count.div_ceil(cols);
        let wide = cols as f32 * most / (rows as f32 * (most / 1.6 + HEAD));
        (wide / 2.2).ln().abs() + 0.3 * (cols * rows - count) as f32
    };
    let cols = range.filter(|c| tile(*c) > most - 0.5).min_by(|a, b| shape(*a).total_cmp(&shape(*b))).unwrap_or(1);
    let rows = count.div_ceil(cols);
    let capacity = cols * rows;
    let first = selected.min(n - 1) / capacity * capacity;
    let w = tile(cols);
    Grid { cols, rows, first, len, w, h: w / 1.6 + HEAD }
}

fn list(len: usize, selected: usize, filter: bool, ctx: Ctx) -> Grid {
    let n = len.max(1);
    let room = ctx.h * 0.8 - 2. * PAD - if filter { FILTER } else { 0. };
    let fit = |h: f32| (h / 44.).floor().clamp(1., 12.) as usize;
    let rows = if n > fit(room) { fit(room - FOOT) } else { n };
    let first = selected.min(n - 1) / rows * rows;
    Grid { cols: 1, rows, first, len, w: (ctx.w - 2. * PAD - 24.).clamp(1., 520.), h: 44. }
}

pub fn layout(st: &State, ctx: Ctx) -> Grid {
    let arrange = if st.cfg.bar.window_preview == WindowPreview::List { list } else { grid };
    arrange(st.switch.len(), st.switch_index, st.local_switcher || !st.draft(Field::Filter).is_empty(), ctx)
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    let filter = if !st.local_switcher && st.draft(Field::Filter).is_empty() { 0. } else { FILTER };
    if st.switch.is_empty() {
        return ((ctx.w - 24.).clamp(1., 380.), 130. + filter);
    }
    let g = layout(st, ctx);
    ((g.cols as f32 * g.w + 2. * PAD).max(260.).min(ctx.w - 16.), g.rows as f32 * g.h + 2. * PAD + filter + g.footer())
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let filter = !st.draft(Field::Filter).is_empty();
    let g = layout(st, ui.ctx);
    let compact = st.cfg.bar.window_preview == WindowPreview::List;
    let small = g.w < 195.;
    if st.local_switcher || filter {
        let mut f = a.cut_top(FILTER).inset(0., 3.);
        if st.local_switcher {
            ui.icon_button(f.cut_right(36.).center(32., 32.), g::CLOSE, tr("Close"), Act::Close);
        }
        if small && st.local_switcher && !st.switch.is_empty() && f.w >= 202. {
            let last = (g.len - g.first).min(g.capacity()).min(9);
            let keys = if last == 1 { "Ctrl+1".to_string() } else { format!("Ctrl+1–{last}") };
            ui.right(&keys, f.cut_right(62.).inset(5., 0.), 10.5, 500, c.dim);
        }
        ui.p.icon(g::SEARCH, f.cut_left(28.0), 14.0, c.dim);
        ui.edit(f, Field::Filter, tr("Find a window"), 14.0);
    }
    if st.switch.is_empty() {
        return ui.empty(a, g::WINDOW, tr("No windows"), if filter { tr("Nothing matches") } else { "" });
    }
    if g.pages() > 1 {
        let mut footer = a.cut_bottom(FOOT).center(180., 34.);
        let prev = footer.cut_left(32.);
        let next = footer.cut_right(32.);
        let page = g.first / g.capacity() + 1;
        if page > 1 {
            ui.icon_button(prev, g::LEFT, tr("Previous page"), Act::SwitchPage(false));
        }
        if page < g.pages() {
            ui.icon_button(next, g::RIGHT, tr("Next page"), Act::SwitchPage(true));
        }
        ui.center(&format!("{page}  /  {}", g.pages()), footer, 12.5, 600, c.dim);
    }
    let left = a.cx() - g.cols as f32 * g.w / 2.;
    for (i, window) in st.switch[g.first..].iter().take(g.capacity()).enumerate() {
        let Some(win) = window.find(&st.wins) else { continue };
        let id = st.owner.get(&window.hwnd).cloned().unwrap_or_default();
        let r = rect(left + (i % g.cols) as f32 * g.w, a.y + (i / g.cols) as f32 * g.h, g.w, g.h).inset(4., 4.);
        let on = i + g.first == st.switch_index;
        if on {
            ui.out.ring = Some((r, CORNER));
        }
        let mut t = rect(r.x + 10., if compact { r.cy() - 11. } else { r.y + 5. }, r.w - 18., 22.);
        ui.picture(&IconRef::App(id.clone()), t.cut_left(18.).center(17., 17.));
        t.cut_left(7.);
        if i < 9 && (!filter || st.local_switcher) {
            if st.local_switcher && !small {
                ui.center(&format!("Ctrl+{}", i + 1), t.cut_right(42.), 10.5, 600, c.dim);
            } else {
                ui.center(&(i + 1).to_string(), t.cut_right(16.), 11., 600, c.dim);
            }
        }
        let weight = if on { 600 } else { 400 };
        let title = if win.title.trim().is_empty() { st.app_name(&id) } else { win.title.clone() };
        ui.text(&title, t, 12., weight, if on { c.text } else { c.dim });
        let tip = (ui.p.measure(&title, 12., weight) > t.w).then(|| title.clone());
        let s = ui.owned_spot(r, title, CORNER, Act::Window(*window));
        s.role = Role::Radio(on);
        s.glow = None;
        s.tip = tip;
        if compact {
            continue;
        }
        let shot = rect(r.x + 7., r.y + 30., r.w - 14., r.h - 37.);
        if shot.w < 1. || shot.h < 1. {
            continue;
        }
        ui.p.fill(shot, 8., c.card);
        let side = (shot.h.min(shot.w) - 8.).clamp(1., 48.);
        ui.picture(&IconRef::App(id), shot.center(side, side));
        if !win.minimized && st.cfg.bar.window_preview == WindowPreview::Live {
            ui.out.thumbs.push((window.hwnd, shot));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_pages_keep_the_selection_visible_on_any_monitor() {
        for (w, h) in [(320., 380.), (480., 640.), (800., 480.), (1366., 768.), (1080., 1920.), (2560., 1440.), (5120., 2160.)] {
            let ctx = Ctx { strip: None, apps: 0, monitor: 0, w, h };
            for n in (1..=64).chain([127, 512, 1200]) {
                for filter in [true, false] {
                    let first = grid(n, 0, filter, ctx);
                    for i in 0..n {
                        let g = grid(n, i, filter, ctx);
                        assert_eq!((first.cols, first.rows, first.w, first.h), (g.cols, g.rows, g.w, g.h));
                        assert!((1..=12).contains(&g.capacity()));
                        assert!(g.w >= 150. && g.h >= 120., "{g:?} on {w}x{h}");
                        assert!(g.cols as f32 * g.w + 2. * PAD <= w);
                        assert!(g.rows as f32 * g.h + 2. * PAD + g.footer() + if filter { FILTER } else { 0. } <= h * 0.81);
                        assert_eq!(g.number(i - g.first), Some(i));
                        assert_eq!(g.number(g.capacity()), None);
                        assert!(g.move_by(i, true, true) < n && g.move_by(i, false, false) < n);
                    }
                }
            }
        }
    }
    #[test]
    fn list_mode_fits_a_page_without_thumbnail_space() {
        for (w, h) in [(320., 380.), (480., 640.), (960., 620.), (1920., 1080.)] {
            let ctx = Ctx { strip: None, apps: 0, monitor: 0, w, h };
            for n in 1..=49 {
                for i in 0..n {
                    let g = list(n, i, true, ctx);
                    assert_eq!(g.cols, 1);
                    assert!((1..=12).contains(&g.capacity()));
                    assert!(g.w + PAD * 2. <= w);
                    assert!(g.rows as f32 * g.h + g.footer() + FILTER + PAD * 2. <= h * 0.81);
                    assert_eq!(g.number(i - g.first), Some(i));
                    assert_eq!(g.move_by(i, true, false), (i + 1).min(n - 1));
                }
            }
        }
    }

    #[test]
    fn navigation_across_an_incomplete_last_page() {
        let ctx = Ctx { strip: None, apps: 0, monitor: 0, w: 1920., h: 1080. };
        let g = grid(28, 17, false, ctx);
        assert_eq!((g.first, g.number(5), g.pages()), (12, Some(17), 3));
        assert_eq!(g.move_by(17, true, true), 27);
        assert_eq!(g.move_by(17, false, true), 5);
        assert_eq!(g.move_by(23, true, false), 27);
        assert_eq!(grid(28, 27, false, ctx).number(4), None);
    }

    #[test]
    fn wide_rather_than_tall() {
        let ctx = Ctx { strip: None, apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
        let cols = |n| grid(n, 0, false, ctx).cols;
        assert_eq!((cols(1), cols(2), cols(3), cols(4)), (1, 2, 3, 2));
        assert_eq!((cols(5), cols(6), cols(7), cols(8), cols(9)), (3, 3, 4, 4, 3));
    }
}
