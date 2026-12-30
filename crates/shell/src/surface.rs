//! A piece of glass together with what is in it. Painting happens only here; everything that
//! moves is handed to the compositor.
use crate::state::{Field, State, What};
use crate::ui::{draw_sprite, Ctx, Drawn, Out, Spot, Ui};
use crate::views;
use smooth_compose::glass::{fade, go, scale, zoom};
use smooth_compose::parts::{glide, soft_edges, Caret, Frame, Lens, Marquee, Wave};
use smooth_compose::play;
use smooth_compose::{Gfx, Glass, GlassStyle, Layer, Shape};
use smooth_core::color::Color;
use smooth_core::config::{Edge, IconEffect, Island};
use smooth_core::{rect, Rect};
use smooth_motion::{Animated, Motion, Spring};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// What painting needs to know.
pub struct Cx<'a> {
    pub gfx: &'a Rc<Gfx>,
    pub st: &'a State,
    pub motion: Motion,
    pub ctx: Ctx,
    pub scale: f32,
    pub lens: &'a Lens,
}

const TILE: f32 = 480.0;
// Compute the sum before rounding at wheel resolution. At the end of
// long catalogues, an f32 sum can accumulate an extra unit on each tick.
fn direct_offset(old: f32, by: f32) -> f32 {
    (((f64::from(old) + f64::from(by)) * 120.0).round() / 120.0) as f32
}

fn moves_pixels(from: f32, to: f32, k: f32) -> bool {
    (from * k).round() != (to * k).round()
}

#[test]
fn subpixel_motion_accumulates_and_turns_back_immediately() {
    for notch in [46.0_f32, 69.0, 92.0, 115.0, 138.0, 184.0] {
        for k in [0.88_f32, 1.0, 1.25, 1.5, 1.75, 2.0] {
            let mut offset = 0.0;
            let mut sent = 0;
            for step in (1..=24000).chain((0..24000).rev()) {
                let to = direct_offset(offset, if (step as f32 * notch / 120.0) > offset { notch / 120.0 } else { -notch / 120.0 });
                if moves_pixels(offset, to, k) {
                    sent += 1;
                }
                offset = to;
                if step % 120 == 0 {
                    assert_eq!(offset, (step / 120) as f32 * notch);
                }
            }
            assert_eq!(offset, 0.0);
            if notch == 46.0 && k == 1.0 {
                assert_eq!(sent, 18400);
            }
        }
    }
}

// Three rows fit a small upload. Keep the same physical size for the
// last tile too, so reversing at the bottom never resizes the surface.
pub(crate) const START_TILE: f32 = 3.0 * views::start::TILE;

fn strip_span(total: f32, scroll: f32, view: f32, tile: f32) -> (i32, i32) {
    let last = ((total / tile).ceil() as i32 - 1).max(0);
    let from = ((scroll / tile - 0.5).floor() as i32).clamp(0, last);
    let to = (((scroll + view) / tile + 0.5).floor() as i32).clamp(from, last);
    (from, to)
}

#[test]
fn start_strips_cover_the_view_in_both_directions() {
    for h in [160.0_f32, 309.0, 529.0, 924.0] {
        let total = START_TILE * 73.0 + 29.0;
        let steps = (total - h) as i32;
        for offset in (0..=steps).chain((0..=steps).rev()).step_by(7) {
            let at = offset as f32;
            let (lo, hi) = strip_span(total, at, h, START_TILE);
            assert!(lo as f32 * START_TILE <= at && (hi + 1) as f32 * START_TILE >= at + h);
            assert!(hi - lo < (h / START_TILE).ceil() as i32 + 2);
            assert!((hi as f32) * START_TILE < total);
        }
    }
}

pub fn px(r: Rect, k: f32) -> Rect {
    let (x, y) = ((r.x * k).round(), (r.y * k).round());
    rect(x, y, (r.right() * k).round() - x, (r.bottom() * k).round() - y)
}

/// One of the clickable places of a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Chrome(usize),
    Body(usize),
}

/// Start can have thousands of entries. On vertically ordered pages, skip
/// everything below the pointer, then stop as soon as the preceding row ends.
/// Floating buttons inside a card can violate bottom order. Keep the original
/// back-to-front hit test for those pages and small menus.
#[derive(Default, Clone, Copy)]
pub(crate) struct Rows(bool);

impl Rows {
    pub fn for_spots(spots: &[Spot]) -> Self {
        Self(
            spots.len() >= 32
                && spots.windows(2).all(|pair| {
                    let (a, b) = (pair[0].r, pair[1].r);
                    a.y <= b.y && a.bottom() <= b.bottom()
                }),
        )
    }

    pub fn hit(self, spots: &[Spot], x: f32, y: f32) -> Option<usize> {
        if !self.0 {
            return spots.iter().rposition(|s| s.r.contains(x, y));
        }
        let end = spots.partition_point(|s| s.r.y <= y);
        for at in (0..end).rev() {
            let r = spots[at].r;
            if r.bottom() <= y {
                break;
            }
            if r.contains(x, y) {
                return Some(at);
            }
        }
        None
    }
}

/// The scrolled part. It is painted in strips, and only the ones near the view exist.
type StartIcons = Vec<crate::ui::TileIcon>;

/// Visible tiles first. Fill any spare slots from one row on either side.
/// Kept strips farther away can wait until the direction changes.
fn request_tiles(strips: &BTreeMap<i32, StartIcons>, scroll: f32, height: f32, cache: &mut crate::icon_cache::IconCache, mut issue: impl FnMut(String, u64)) {
    for padding in [0., views::start::TILE] {
        for tile in strips.values().flatten() {
            if tile.pending.is_empty() || tile.frame.bottom() <= scroll - padding || tile.frame.y >= scroll + height + padding {
                continue;
            }
            for key in &tile.pending {
                if let Some((id, ticket)) = cache.tile(key) {
                    issue(id, ticket);
                    if !cache.available() {
                        return;
                    }
                }
            }
        }
    }
}
#[test]
fn start_reads_the_current_view_then_one_neighbour_and_drops_the_rest() {
    use crate::icon_cache::{IconCache, WORKERS};
    use crate::ui::TileIcon;
    let st = State::new(Default::default(), smooth_platform::util::SystemLook::preview(true));
    let tile = |id: &str, y| TileIcon::new(&st, id, rect(10., y, 40., 40.));
    let mut strips = BTreeMap::new();
    strips.insert(1, vec![tile("far", 0.), tile("near", 320.), tile("duplicate", 390.)]);
    strips.insert(2, vec![tile("duplicate", 390.), tile("visible", 410.), tile("next", 520.), tile("farther", 850.)]);
    assert!(st.wanted.borrow().is_empty());
    let mut cache = IconCache::default();
    let mut records = vec![];
    request_tiles(&strips, 400., 100., &mut cache, |id, ticket| records.push((id, ticket)));
    assert_eq!(records.iter().map(|r| r.0.as_str()).collect::<Vec<_>>(), ["duplicate", "visible", "near", "next"]);
    assert_eq!(records.len(), WORKERS);
    for row in 0..1200 {
        request_tiles(&strips, row as f32, 100., &mut cache, |_, _| panic!("extra work"));
    }
    let (key, ticket) = records.pop().unwrap();
    assert!(cache.finish(&key, ticket, None));
    request_tiles(&strips, 0., 100., &mut cache, |id, ticket| records.push((id, ticket)));
    assert_eq!(records.last().unwrap().0, "far");
    strips.clear();
    for (key, ticket) in records {
        assert!(cache.finish(&key, ticket, None));
    }
    request_tiles(&strips, 0., 100., &mut cache, |_, _| panic!("menu closed"));
    assert!(cache.next_load().is_none() && cache.available());
}

struct PinVisual {
    layer: Layer,
    slot: usize,
}

struct Body {
    // Exists only for the visible rows during a captured Start drag.
    pin_visuals: BTreeMap<usize, PinVisual>,
    pin_target: Option<Frame>,
    start_icons: BTreeMap<i32, StartIcons>,
    rows: Rows,
    clip: ContainerVisual,
    scroller: ContainerVisual,
    strips: BTreeMap<i32, Layer>,
    hover: Frame,
    marker: Option<Frame>,
    ring: Option<Frame>,
    focus: Option<Frame>,
    caret: Option<Caret>,
    thumb: SpriteVisual,
    direct: bool,
    area: Rect,
    total: f32,
    scroll: f32,
    out: Out,
}

impl Body {
    fn new(cx: &Cx, host: &ContainerVisual, area: Rect, total: f32, direct: bool) -> Result<Body> {
        let c = &cx.gfx.compositor;
        let k = cx.scale;
        let a = px(area, k);
        let clip = c.CreateContainerVisual()?;
        clip.SetOffset(Vector3 { X: a.x, Y: a.y, Z: 0.0 })?;
        clip.SetSize(Vector2 { X: a.w, Y: a.h })?;
        clip.SetClip(&c.CreateInsetClip()?)?;
        let scroller = c.CreateContainerVisual()?;
        clip.Children()?.InsertAtTop(&scroller)?;
        let hover = Frame::new(cx.gfx, (a.w, total * k), 0.0, cx.st.pal.glow)?;
        scroller.Children()?.InsertAtTop(&hover.visual)?;
        let thumb = c.CreateSpriteVisual()?;
        thumb.SetBrush(&c.CreateColorBrushWithColor(smooth_compose::glass::ui_color(cx.st.pal.faint))?)?;
        // A persistent indicator makes short settings windows discoverable.
        thumb.SetOpacity(if direct && total > area.h { 0.72 } else { 0.0 })?;
        clip.Children()?.InsertAtTop(&thumb)?;
        host.Children()?.InsertAtTop(&clip)?;
        Ok(Body {
            pin_visuals: BTreeMap::new(),
            pin_target: None,
            start_icons: BTreeMap::new(),
            rows: Rows::default(),
            clip,
            scroller,
            strips: BTreeMap::new(),
            hover,
            marker: None,
            ring: None,
            focus: None,
            caret: None,
            thumb,
            direct,
            area,
            total,
            scroll: 0.0,
            out: Out::default(),
        })
    }
    fn paint(&mut self, cx: &Cx, w: &What, again: bool) -> Result<()> {
        let k = cx.scale;
        let start = matches!(w, What::Start);
        if start && (cx.st.start_drag.is_some() || !self.pin_visuals.is_empty() || self.pin_target.is_some()) {
            self.move_pins(cx)?;
        }
        let tile = if start { START_TILE } else { TILE };
        let (from, to) = strip_span(self.total, self.scroll, self.area.h, tile);
        // Most touchpad deltas stay within the tiles already in the compositor.
        if !again && (from..=to).all(|i| self.strips.contains_key(&i)) {
            return Ok(());
        }
        let kids = self.scroller.Children()?;
        // Keep one neighbour for a quick reversal. Reuse distant tiles,
        // including their composition brushes, for newly exposed rows.
        let mut spare = Vec::new();
        let keep = from - !again as i32..=to + !again as i32;
        let stale: Vec<_> = self.strips.keys().copied().filter(|i| !keep.contains(i)).collect();
        for key in stale {
            if let Some(l) = self.strips.remove(&key) {
                if start && !again {
                    spare.push(l);
                } else {
                    kids.Remove(&l.visual)?;
                }
            }
        }
        self.start_icons.retain(|i, _| self.strips.contains_key(i));
        let mut reuse_targets = !again && !self.out.spots.is_empty();
        for i in from..=to {
            if self.strips.contains_key(&i) && !again {
                continue;
            }
            let y = i as f32 * tile;
            let h = if start { tile } else { tile.min(self.total - y).max(1.0) };
            let fresh = !self.strips.contains_key(&i);
            let recycled = fresh && !spare.is_empty();
            if fresh {
                let layer = match spare.pop() {
                    Some(l) => l,
                    None => cx.gfx.layer()?,
                };
                self.strips.insert(i, layer);
            }
            let l = &self.strips[&i];
            let out = &mut self.out;
            let mut pictures = vec![];
            l.paint(self.area.w, h, k, |p| {
                p.inner(rect(0.0, -y, self.area.w, self.total), |p| {
                    let mut ui = Ui::new(p, cx.st, cx.ctx);
                    if reuse_targets && views::body_pixels(&mut ui, w) {
                        pictures = ui.out.start_icons;
                    } else {
                        views::body(&mut ui, w);
                        pictures = std::mem::take(&mut ui.out.start_icons);
                        self.rows = Rows::for_spots(&ui.out.spots);
                        *out = ui.out;
                        reuse_targets = true;
                    }
                })
            })?;
            if matches!(w, What::Start) {
                self.start_icons.insert(i, pictures);
            }
            if fresh {
                let top = (y * k).round();
                l.visual.SetOffset(Vector3 { X: 0.0, Y: top, Z: 0.0 })?;
                if recycled {
                    smooth_compose::parts::move_soft_edges(l, top)?;
                    continue;
                }
                if self.limit() > 0.0 {
                    let fade = if matches!(w, What::Start | What::Windows(_) | What::Menu(_)) { 6.0 } else { 26.0 };
                    soft_edges(cx.gfx, l, &self.scroller.cast()?, top, self.area.h * k, self.total * k, fade * k)?;
                }
                kids.InsertAtBottom(&l.visual)?;
            }
        }
        for l in spare {
            kids.Remove(&l.visual)?;
        }
        match self.out.ring {
            Some((r, q)) => {
                if self.ring.is_none() {
                    let f = Frame::new(cx.gfx, (self.area.w * k, self.total * k), (2.0 * k).round(), cx.st.pal.accent)?;
                    kids.InsertAtTop(&f.visual)?;
                    self.ring = Some(f);
                }
                self.ring.as_ref().unwrap().go(px(r, k), q * k, cx.motion.follow(), Duration::ZERO)?;
            }
            None => {
                if let Some(f) = self.ring.take() {
                    kids.Remove(&f.visual)?;
                }
            }
        }
        match (self.out.caret, &self.caret) {
            (Some(r), Some(c)) => c.place(px(r, k))?,
            (Some(r), None) => {
                let c = Caret::new(cx.gfx, cx.st.pal.accent)?;
                kids.InsertAtTop(&c.visual)?;
                c.place(px(r, k))?;
                self.caret = Some(c);
            }
            (None, _) => {
                if let Some(c) = self.caret.take() {
                    kids.Remove(&c.visual)?;
                }
            }
        }
        Ok(())
    }
    // Only displaced tiles receive a spring. The underlying strips keep the
    // catalogue, keyboard order and hit boxes fixed until the drop commits.
    fn move_pins(&mut self, cx: &Cx) -> Result<()> {
        use views::start::{columns, pin_face, projected, visible_pins, TILE};
        let kids = self.scroller.Children()?;
        let st = cx.st;
        let pins = visible_pins(st);
        let drag = st.start_drag.as_ref().filter(|_| !views::start::searching(st) && st.group_editor.is_none());
        let from = drag.and_then(|(id, _)| pins.iter().position(|k| k == id));
        let to = drag.and_then(|(_, to)| *to);
        let k = cx.scale;
        let cols = columns(st, self.area.w);
        let width = self.area.w / cols as f32;
        let slot = |i: usize| rect((i % cols) as f32 * width, (i / cols) as f32 * TILE, width, TILE);
        let first = ((self.scroll / TILE) as usize).saturating_sub(1) * cols;
        let end = (((self.scroll + self.area.h) / TILE).ceil() as usize + 1) * cols;
        let range = first..end.min(pins.len());
        self.pin_visuals.retain(|i, item| {
            let keep = drag.is_some() && range.contains(i) && projected(*i, from, to).is_some();
            if !keep {
                let _ = kids.Remove(&item.layer.visual);
            }
            keep
        });
        if let Some(i) = to {
            if self.pin_target.is_none() {
                let frame = Frame::new(cx.gfx, (self.area.w * k, self.total * k), 0., st.pal.accent.alpha(0.18))?;
                kids.InsertAtTop(&frame.visual)?;
                self.pin_target = Some(frame);
            }
            self.pin_target.as_ref().unwrap().go(px(slot(i).inset(5., 4.), k), 10. * k, cx.motion.follow(), cx.motion.content_in())?;
        } else if let Some(frame) = self.pin_target.take() {
            kids.Remove(&frame.visual)?;
        }
        if drag.is_none() {
            return Ok(());
        }
        for i in range {
            let Some(dest) = projected(i, from, to) else { continue };
            let item = match self.pin_visuals.entry(i) {
                std::collections::btree_map::Entry::Vacant(entry) => {
                    let layer = cx.gfx.layer()?;
                    layer.paint(width, TILE, k, |p| pin_face(&mut Ui::new(p, st, cx.ctx), &pins[i]))?;
                    let p = px(slot(i), k);
                    layer.visual.SetOffset(Vector3 { X: p.x, Y: p.y, Z: 0. })?;
                    kids.InsertAtTop(&layer.visual)?;
                    entry.insert(PinVisual { layer, slot: i })
                }
                std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            };
            if item.slot != dest {
                let p = px(slot(dest), k);
                glide(&item.layer.visual, p.x, p.y, cx.motion.follow())?;
                item.slot = dest;
            }
        }
        Ok(())
    }

    // The icon loader replies in batches. A replacement in a different
    // window or a failed lookup must not repaint the entire app catalogue.
    fn update_start_icons(&mut self, cx: &Cx) -> Result<()> {
        for (&i, displayed) in &mut self.start_icons {
            if !displayed.iter_mut().any(|tile| tile.refresh(cx.st)) {
                continue;
            }
            let y = i as f32 * START_TILE;
            self.strips[&i].paint(self.area.w, START_TILE, cx.scale, |p| {
                p.inner(rect(0.0, -y, self.area.w, self.total), |p| {
                    let mut ui = Ui::new(p, cx.st, cx.ctx);
                    views::start::grid(&mut ui, true);
                    *displayed = ui.out.start_icons;
                })
            })?;
        }
        Ok(())
    }

    /// Scroll no further than it takes to see all of `r`.
    fn show(&mut self, cx: &Cx, w: &What, r: Rect) -> Result<()> {
        let spring = cx.motion.follow().map(|s| Spring::new(s.omega, 1.0));
        // Clear of the edges, where everything fades. At the top the heading above it comes along.
        const EDGE: f32 = 24.0;
        if r.y < 60.0 {
            self.go(cx, w, 0.0, spring)
        } else if r.y - EDGE < self.scroll {
            self.go(cx, w, r.y - EDGE, spring)
        } else if r.bottom() + EDGE > self.scroll + self.area.h {
            self.go(cx, w, r.bottom() + EDGE - self.area.h, spring)
        } else {
            Ok(())
        }
    }
    fn limit(&self) -> f32 {
        (self.total - self.area.h).max(0.0)
    }
    // Precision touchpads already supply a continuous sequence of deltas.
    // Avoid starting an animation (even a one-millisecond one) per axis per event.
    fn offset(&self, v: &impl Interface, x: f32, y: f32, spring: Option<Spring>) -> Result<()> {
        if self.direct {
            v.cast::<Visual>()?.SetOffset(Vector3 { X: x, Y: y, Z: 0.0 })
        } else {
            glide(v, x, y, spring)
        }
    }

    fn thumb_rect(&self) -> Rect {
        let h = (self.area.h * self.area.h / self.total.max(1.0)).max(24.0).min(self.area.h);
        let y = (self.area.h - h) * self.scroll / self.limit().max(1.0);
        rect(self.area.w - 5.0, y, 3.0, h)
    }

    /// Put the mark on the right edge where the scrolling has got to.
    fn mark(&self, k: f32, spring: Option<Spring>) -> Result<()> {
        let r = self.thumb_rect();
        self.offset(&self.thumb, (r.x * k).round(), r.y * k, spring)
    }
    fn go(&mut self, cx: &Cx, w: &What, to: f32, spring: Option<Spring>) -> Result<()> {
        let to = to.clamp(0.0, self.limit());
        if to == self.scroll {
            return Ok(());
        }
        let before = self.scroll;
        self.scroll = to;
        if self.direct && !moves_pixels(before, to, cx.scale) && to > 0.0 && to < self.limit() {
            return Ok(());
        }
        self.paint(cx, w, false)?;
        self.offset(&self.scroller, 0.0, -(to * cx.scale).round(), spring)?;
        // Show for a moment where we are.
        self.mark(cx.scale, spring)?;
        if self.direct {
            return Ok(());
        }
        let a = cx.gfx.compositor.CreateScalarKeyFrameAnimation()?;
        for (t, v) in [(0.1, 1.0), (0.6, 1.0), (1.0, 0.0)] {
            a.InsertKeyFrame(t, v)?;
        }
        a.SetDuration(smooth_compose::glass::span(Duration::from_millis(900)))?;
        self.thumb.StartAnimation(h!("Opacity"), &a)
    }
    /// Begin where the page before this one had got to.
    fn resume(&mut self, cx: &Cx, w: &What, at: f32) -> Result<()> {
        self.scroll = at.clamp(0.0, self.limit());
        self.paint(cx, w, false)?;
        self.offset(&self.scroller, 0.0, -(self.scroll * cx.scale).round(), None)?;
        self.mark(cx.scale, None)
    }
}

fn sprite_origin(span: f32, width: f32) -> f32 {
    (span - width) * 0.5
}

// Round the size independently of position so that passing through a fractional
// pixel at e.g. 125% DPI does not resize the bitmap or change its pivot.
fn sprite_rect(r: Rect, scale: f32, origin: f32) -> Rect {
    let (w, h) = ((r.w * scale).round(), (r.h * scale).round());
    rect(origin + (r.cx() * scale - w * 0.5).round(), (r.cy() * scale - h * 0.5).round(), w, h)
}

fn closest_slot(x: f32, slot: f32, centres: impl Iterator<Item = f32>) -> Option<usize> {
    centres.enumerate().map(|(i, centre)| (i, (x - centre).abs())).min_by(|a, b| a.1.total_cmp(&b.1)).filter(|&(_, distance)| distance <= slot * 0.5 + 0.5).map(|(i, _)| i)
}

/// A sprite on screen. A picture has two parts: the outer one glides to its place and grows under
/// the pointer, the picture inside gives way and hops.
struct Live {
    draw: Drawn,
    bounds: Rect,
    carried: bool,
    x: Animated,
    pic: Option<(ContainerVisual, Layer)>,
    // Independent of the layout, magnification and click animations.
    lift: Option<ContainerVisual>,
    pivot_y: f32,
    plate: Option<Frame>,
}

/// What can happen to a picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Poke {
    Down,
    Up,
    Select,
    /// So many units high.
    Hop(f32),
    Dip,
}
/// How far a hop goes when something opens, and when it only comes to the front.
pub const LEAP: f32 = 7.0;
const STEP: f32 = 6.0;

// Only Jump uses the edge for squash and stretch. Lift moves via Offset.Y,
// so its press and release should scale around the same point as hover.
fn icon_pivot(height: f32, edge: Edge, effect: IconEffect, mark: bool) -> f32 {
    if mark || effect != IconEffect::Jump {
        height * 0.5
    } else if edge == Edge::Bottom {
        height
    } else {
        0.0
    }
}

fn activation(effect: IconEffect, poke: Poke) -> Poke {
    match (effect, poke) {
        (IconEffect::Pulse, Poke::Hop(_) | Poke::Dip) => Poke::Select,
        _ => poke,
    }
}

/// One content of the glass. Another panel is a new page fading in; another list under the
/// same chrome keeps this page and cross-fades only the list.
pub struct Page {
    root: ContainerVisual,
    above: ContainerVisual,
    chrome: Layer,
    size: Rect,
    body: Option<Body>,
    hover: Option<Frame>,
    marker: Option<Frame>,
    ring: Option<Frame>,
    focus: Option<Frame>,
    caret: Option<Caret>,
    wave: Option<(Rect, Color, Wave)>,
    marquee: Option<(Rect, String, Marquee)>,
    sprite_span: f32,
    sprites: HashMap<String, Live>,
    raised: Option<String>,
    /// On their way out: from where to take them, and when.
    gone: Vec<(ContainerVisual, Visual, Instant)>,
    turned: bool,
    /// Follows the pointer, so it is not told where to be.
    pub held: Option<String>,
    pub out: Out,
}

/// Keep status feedback centred on the glyph even when neighbouring
/// controls have different hit widths. Whole modules light as a unit.
fn bar_hover(r: Rect, radius: f32, page: Rect, scale: f32) -> (Rect, f32) {
    let target = px(r, scale);
    if target.w >= page.w - 1. && target.h >= page.h - 1. {
        return (target, radius * scale);
    }
    let h = r.h.min(22.);
    let width = if r.w <= 36. { r.w.min(h) } else { (r.w - 4.).max(h) };
    (px(r.center(width, h), scale), radius.min(h * 0.5) * scale)
}

/// Reuse one compositor shape, even in a long scrolling window list.
/// Never sweep the indicator through a neighbouring thumbnail on a grid.
fn show_marker(cx: &Cx, frame: &mut Option<Frame>, host: &ContainerVisual, size: (f32, f32), r: Rect, time: Duration) -> Result<()> {
    if frame.is_none() {
        let f = Frame::new(cx.gfx, size, 0., cx.st.pal.accent)?;
        host.Children()?.InsertAtTop(&f.visual)?;
        *frame = Some(f);
    }
    let f = frame.as_ref().unwrap();
    let old = f.at();
    if old == Some(r) {
        return Ok(());
    }
    let adjacent = old.is_some_and(|a| a.x == r.x && (a.y - r.y).abs() <= 40. * cx.scale);
    f.go(r, r.h * 0.5, cx.motion.follow().filter(|_| adjacent), time)?;
    if old.is_some() && !adjacent && !time.is_zero() {
        fade(&f.visual, Some(0.), 1., time, Duration::ZERO)?;
    }
    Ok(())
}

impl Page {
    fn new(cx: &Cx, glass: &Glass) -> Result<Page> {
        let c = &cx.gfx.compositor;
        let (root, above) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?);
        let chrome = cx.gfx.layer()?;
        root.Children()?.InsertAtTop(&chrome.visual)?;
        glass.content.Children()?.InsertAtTop(&root)?;
        glass.above.Children()?.InsertAtTop(&above)?;
        Ok(Page {
            root,
            above,
            chrome,
            size: Rect::default(),
            body: None,
            hover: None,
            marker: None,
            ring: None,
            focus: None,
            caret: None,
            wave: None,
            marquee: None,
            sprite_span: 0.0,
            sprites: HashMap::new(),
            raised: None,
            gone: vec![],
            turned: false,
            held: None,
            out: Out::default(),
        })
    }

    fn drop_part(&self, v: &impl Interface) {
        if let Ok(v) = v.cast::<Visual>() {
            let _ = self.root.Children().and_then(|c| c.Remove(&v));
        }
    }

    /// The list that was there fades out under the new one, then goes.
    fn retire(&mut self, cx: &Cx, old: Body) -> Result<()> {
        let out = cx.motion.content_out();
        fade(&old.clip, None, 0.0, out, Duration::ZERO)?;
        self.gone.push((self.root.clone(), old.clip.cast()?, Instant::now() + out));
        Ok(())
    }

    // Only the coordinate space spans the monitor. The sprites are small individual
    // visuals. A new dock width must not shift the origin of old or retiring sprites.
    fn pin(&mut self, cx: &Cx, glass: &Glass, w: &What, p: Rect) -> Result<()> {
        glass.pin(&self.root, p.w, p.h)?;
        let span = if matches!(w, What::Island(Island::Apps)) { (cx.ctx.w * cx.scale).round() } else { p.w };
        if (span, p.h) != (self.sprite_span, self.size.h) {
            glass.pin(&self.above, span, p.h)?;
        }
        self.sprite_span = span;
        self.size = p;
        Ok(())
    }

    pub fn sprite_x(&self, x: f32) -> f32 {
        x + sprite_origin(self.sprite_span, self.size.w)
    }

    /// `at`: the glass' target in units of the interface. `swap`: another list under the same
    /// chrome, so the list cross-fades and starts at its top, however alike the two lists are.
    fn paint(&mut self, cx: &Cx, glass: &Glass, w: &What, at: Rect, swap: bool) -> Result<()> {
        let k = cx.scale;
        let p = px(at, k);
        let resized = (p.w, p.h) != (self.size.w, self.size.h);
        if resized {
            self.pin(cx, glass, w, p)?;
            // These are as large as the page.
            for f in [self.hover.take(), self.marker.take(), self.ring.take(), self.focus.take()].into_iter().flatten() {
                self.drop_part(&f.visual);
            }
        }
        let mut out = Out::default();
        self.chrome.paint(at.w, at.h, k, |p| {
            let mut ui = Ui::new(p, cx.st, cx.ctx);
            views::draw(&mut ui, w);
            out = ui.out;
        })?;
        self.out = out;
        self.parts(cx)?;
        self.sprites(cx, if resized { cx.motion.retreat() } else { cx.motion.follow() })?;
        match self.out.body {
            Some((area, total)) => {
                if swap || self.body.as_ref().is_none_or(|b| b.area != area || b.total != total) {
                    let restore = swap || self.body.is_none();
                    let was = self.body.take();
                    let mut b = Body::new(
                        cx,
                        &self.root,
                        area,
                        total,
                        matches!(w, What::Settings(_) | What::Start | What::Windows(_) | What::Home | What::Quick(_) | What::Widget(_) | What::Weather | What::Menu(_)),
                    )?;
                    if swap {
                        b.scroll = 0.0;
                        fade(&b.clip, Some(0.0), 1.0, cx.motion.content_in(), Duration::ZERO)?;
                        if let Some(old) = was {
                            self.retire(cx, old)?;
                        }
                    } else if let Some(old) = was {
                        self.drop_part(&old.clip);
                        b.scroll = old.scroll.clamp(0.0, b.limit());
                        b.offset(&b.scroller, 0.0, -(b.scroll * k).round(), None)?;
                    }
                    // Restore before painting the first visible strips, avoiding
                    // a flash at the top after navigation or a search jump.
                    if let What::Settings(page) = w {
                        if restore {
                            if let Some(y) = cx.st.settings.offsets.get(page) {
                                b.scroll = y.clamp(0.0, b.limit());
                                b.offset(&b.scroller, 0.0, -(b.scroll * k).round(), None)?;
                            }
                        }
                    }
                    // It must be in its place before it is seen for the first time.
                    // Thumb dimensions are constant until this body is rebuilt.
                    let r = b.thumb_rect();
                    b.thumb.SetSize(Vector2 { X: (r.w * k).round(), Y: r.h * k })?;
                    b.mark(k, None)?;
                    self.body = Some(b);
                }
                self.body.as_mut().unwrap().paint(cx, w, true)?;
            }
            None => {
                if let Some(b) = self.body.take() {
                    if swap {
                        self.retire(cx, b)?;
                    } else {
                        self.drop_part(&b.clip);
                    }
                }
            }
        }
        if swap {
            // Places have new numbers: no frame may stay on the place it had.
            self.hover(cx, w, None)?;
            self.focus(cx, w, None)?;
        }
        Ok(())
    }

    fn parts(&mut self, cx: &Cx) -> Result<()> {
        let (k, pal, kids) = (cx.scale, &cx.st.pal, self.root.Children()?);
        let area = (self.size.w, self.size.h);
        match self.out.ring {
            Some((r, q)) => {
                if self.ring.is_none() {
                    let f = Frame::new(cx.gfx, area, (2.0 * k).round(), pal.accent)?;
                    kids.InsertAtTop(&f.visual)?;
                    self.ring = Some(f);
                }
                self.ring.as_ref().unwrap().go(px(r, k), q * k, cx.motion.follow(), Duration::ZERO)?;
            }
            None => {
                if let Some(f) = self.ring.take() {
                    self.drop_part(&f.visual);
                }
            }
        }
        match self.out.wave {
            Some((r, c)) => {
                let r = px(r, k);
                match &mut self.wave {
                    Some((at, col, w)) if *at == r => {
                        if *col != c {
                            *col = c;
                            w.color(cx.gfx, c)?;
                        }
                    }
                    _ => {
                        if let Some(w) = self.wave.take() {
                            self.drop_part(&w.2.visual);
                        }
                        let w = Wave::new(cx.gfx, r, c)?;
                        kids.InsertAtTop(&w.visual)?;
                        self.wave = Some((r, c, w));
                    }
                }
            }
            None => {
                if let Some(w) = self.wave.take() {
                    self.drop_part(&w.2.visual);
                }
            }
        }
        match self.out.marquee.clone() {
            Some((r, t, s)) => {
                let r = px(r, k);
                if self.marquee.as_ref().is_none_or(|m| m.0 != r || m.1 != t) {
                    if let Some(m) = self.marquee.take() {
                        self.drop_part(&m.2.visual);
                    }
                    let m = Marquee::new(cx.gfx, r, k, &t, s)?;
                    kids.InsertAtTop(&m.visual)?;
                    self.marquee = Some((r, t, m));
                }
            }
            None => {
                if let Some(m) = self.marquee.take() {
                    self.drop_part(&m.2.visual);
                }
            }
        }
        match self.out.caret {
            Some(r) => {
                if self.caret.is_none() {
                    let c = Caret::new(cx.gfx, pal.accent)?;
                    kids.InsertAtTop(&c.visual)?;
                    self.caret = Some(c);
                }
                self.caret.as_ref().unwrap().place(px(r, k))?;
            }
            None => {
                if let Some(c) = self.caret.take() {
                    self.drop_part(&c.visual);
                }
            }
        }
        Ok(())
    }

    /// Match the sprites on screen with the ones the view declared: move, change, add, remove.
    fn sprites(&mut self, cx: &Cx, spring: Option<Spring>) -> Result<()> {
        if self.out.sprites.is_empty() && self.sprites.is_empty() {
            return Ok(());
        }
        let k = cx.scale;
        let kids = self.above.Children()?;
        let first = self.sprites.is_empty();
        let now = Instant::now();
        let mut old = std::mem::take(&mut self.sprites);
        self.sprites.reserve(self.out.sprites.len());
        for s in &self.out.sprites {
            let r = sprite_rect(s.r, k, self.sprite_x(0.0));
            let (key, mut live) = old
                .remove_entry(&s.key)
                .unwrap_or_else(|| (s.key.clone(), Live { draw: s.draw.clone(), bounds: Rect::default(), carried: false, x: Animated::new(r.x), pic: None, lift: None, pivot_y: 0.0, plate: None }));
            match &s.draw {
                Drawn::Plate(col, radius) => {
                    if live.plate.is_none() {
                        let f = Frame::new(cx.gfx, (self.sprite_span, self.size.h), 0.0, *col)?;
                        kids.InsertAtBottom(&f.visual)?;
                        live.plate = Some(f);
                    }
                    let d = live.plate.as_ref().unwrap();
                    if live.draw != s.draw {
                        d.color(cx.gfx, *col)?;
                    }
                    d.go(r, radius * k, spring, cx.motion.content_in())?;
                }
                _ => {
                    let fresh = live.pic.is_none();
                    let changed = live.draw != s.draw || (live.bounds.w, live.bounds.h) != (r.w, r.h);
                    if live.pic.is_none() {
                        let (holder, l) = (cx.gfx.compositor.CreateContainerVisual()?, cx.gfx.layer()?);
                        if s.magnify && cx.st.cfg.bar.hover_lift != 0 && !cx.motion.reduced {
                            let lift = cx.gfx.compositor.CreateContainerVisual()?;
                            lift.Children()?.InsertAtTop(&l.visual)?;
                            holder.Children()?.InsertAtTop(&lift)?;
                            live.lift = Some(lift);
                        } else {
                            holder.Children()?.InsertAtTop(&l.visual)?;
                        }
                        kids.InsertAtTop(&holder)?;
                        live.pic = Some((holder, l));
                    }
                    let (holder, l) = live.pic.as_ref().unwrap();
                    if fresh || changed || l.stale() {
                        // Twice the pixels where the picture may grow.
                        let more = if s.magnify { 2.0 } else { 1.0 };
                        l.paint(s.r.w, s.r.h, k * more, |p| {
                            let a = p.area();
                            draw_sprite(p, &cx.st.pal, &s.draw, a)
                        })?;
                        l.stretch()?;
                        l.visual.SetSize(Vector2 { X: r.w, Y: r.h })?;
                        holder.SetSize(Vector2 { X: r.w, Y: r.h })?;
                    }
                    // An effect can change without loading a new bitmap.
                    let pivot = icon_pivot(r.h, cx.st.cfg.bar.edge, cx.st.cfg.bar.icon_effect, s.draw == Drawn::Mark);
                    if fresh || changed || live.pivot_y != pivot {
                        l.visual.SetCenterPoint(Vector3 { X: r.w / 2.0, Y: pivot, Z: 0.0 })?;
                        live.pivot_y = pivot;
                    }
                    if (fresh || changed) && s.magnify {
                        holder.SetCenterPoint(Vector3 { X: r.w / 2.0, Y: r.h / 2.0, Z: 0.0 })?;
                        if cx.st.cfg.bar.magnify && !cx.motion.reduced {
                            let reach = cx.st.cfg.bar.slot_width() * 1.45;
                            cx.lens.attach(&holder.cast()?, reach * k)?;
                        }
                    }
                    if self.held.as_deref() != Some(&s.key) && (live.carried || (live.bounds.x, live.bounds.y) != (r.x, r.y) || fresh) {
                        let movement = spring.filter(|_| !fresh);
                        glide(holder, r.x, r.y, movement)?;
                        live.x.go(now, r.x, movement);
                        live.carried = false;
                    }
                    if fresh && !first {
                        fade(holder, Some(0.0), 1.0, cx.motion.content_in(), Duration::ZERO)?;
                        scale(&l.visual, Some(0.85), 1.0, cx.motion.bounce(), Duration::ZERO)?;
                    }
                }
            }
            live.draw = s.draw.clone();
            live.bounds = r;
            self.sprites.insert(key, live);
        }
        // Finish fading before the neighbours occupy the vacated slot.
        let out = cx.motion.content_out();
        for (key, l) in old {
            if self.raised.as_ref() == Some(&key) {
                self.raised = None;
            }
            let v: Visual = match (&l.pic, &l.plate) {
                (Some((holder, layer)), _) => {
                    if !out.is_zero() {
                        // Leave the pointer lens on the parent undisturbed.
                        zoom(&layer.visual, None, 0.76, out)?;
                    }
                    holder.cast()?
                }
                (_, Some(d)) => d.visual.cast()?,
                _ => continue,
            };
            if out.is_zero() {
                kids.Remove(&v)?;
            } else {
                fade(&v, None, 0.0, out, Duration::ZERO)?;
                self.gone.push((self.above.clone(), v, Instant::now() + out));
            }
        }
        Ok(())
    }
    pub fn sprite_shift(&self, id: &str, now: Instant) -> f32 {
        self.sprites.get(id).map_or(0.0, |s| s.x.value(now) - s.bounds.x)
    }

    /// During a resize the target slots may be half a button or more away from
    /// what the user sees. Leave the gap around a disappearing icon inactive.
    pub fn moving_slot(&self, x: f32, scale: f32, slot: f32, now: Instant) -> Option<Place> {
        let centres = self.out.spots.iter().map(|spot| {
            let dx = spot.pic.as_deref().map_or(0.0, |id| self.sprite_shift(id, now));
            spot.r.cx() + dx / scale
        });
        closest_slot(x, slot, centres).map(Place::Chrome)
    }

    /// Put a held sprite under the pointer.
    pub fn carry(&mut self, key: &str, x: f32, k: f32) -> Result<()> {
        let x = self.sprite_x(x * k);
        if let Some(live) = self.sprites.get_mut(key) {
            if let Some((holder, _)) = &live.pic {
                let left = (x - live.bounds.w * 0.5).round();
                glide(holder, left, live.bounds.y, None)?;
                live.x.set(left);
                live.carried = true;
            }
        }
        Ok(())
    }

    /// Let a picture feel what happened to it.
    pub fn poke(&self, cx: &Cx, key: &str, p: Poke) -> Result<()> {
        let Some((_, l)) = self.sprites.get(key).and_then(|l| l.pic.as_ref()) else { return Ok(()) };
        let up = if cx.st.cfg.bar.edge == Edge::Bottom { cx.scale } else { -cx.scale };
        let v: Visual = l.visual.cast()?;
        let effect = cx.st.cfg.bar.icon_effect;
        match activation(effect, p) {
            _ if cx.motion.reduced || effect == IconEffect::Off => Ok(()),
            Poke::Select => match effect {
                IconEffect::Off => Ok(()),
                IconEffect::Jump if !cx.motion.hop().is_zero() => play::hop(&v, STEP * up, cx.motion.hop()),
                _ => play::select_icon(&v, 3.5 * up, effect == IconEffect::Pulse, cx.motion.popover().mul_f32(1.55)),
            },
            Poke::Down => scale(&v, None, 0.92, cx.motion.feedback(), Duration::ZERO),
            Poke::Up => scale(&v, None, 1.0, cx.motion.bounce(), Duration::ZERO),
            Poke::Hop(_) if cx.motion.hop().is_zero() => scale(&v, None, 1.0, cx.motion.bounce(), Duration::ZERO),
            // A smaller hop takes less time.
            Poke::Hop(high) => play::hop(&v, high * up, cx.motion.hop().mul_f32((high / LEAP).sqrt().min(1.0))),
            Poke::Dip => play::dip(&v, 3.0 * up, cx.motion.bounce()),
        }
    }
    /// The mark lies on its side while Start is open.
    pub fn turn(&mut self, cx: &Cx, on: bool) -> Result<()> {
        if std::mem::replace(&mut self.turned, on) == on {
            return Ok(());
        }
        match self.sprites.values().find(|l| l.draw == Drawn::Mark).and_then(|l| l.pic.as_ref()) {
            Some((_, l)) => go(&l.visual, h!("RotationAngleInDegrees"), None, if on { 45.0 } else { 0.0 }, cx.motion.panel(), Duration::ZERO),
            None => Ok(()),
        }
    }

    /// A place gives way under the finger and lights up from there; `None` when it is let go.
    pub fn press(&mut self, cx: &Cx, p: Place, at: Option<(f32, f32)>) -> Result<()> {
        let k = cx.scale;
        let frame = match p {
            Place::Chrome(_) => self.hover.as_ref(),
            Place::Body(_) => self.body.as_ref().map(|b| &b.hover),
        };
        if let Some(f) = frame {
            let (by, on) = if at.is_some() { (2.0 * k, cx.motion.feedback()) } else { (0.0, cx.motion.bounce()) };
            f.squeeze(by, on)?;
        }
        let time = cx.motion.bloom();
        let Some(((x, y), (r, q))) = at.zip(self.spot(p).and_then(|s| Some((s.r, s.glow?)))).filter(|_| !time.is_zero()) else { return Ok(()) };
        let c = cx.st.pal.glow;
        let light = c.alpha((c.a * 3.2).min(0.5));
        // Above what is painted, below what moves.
        let (host, above, x, y): (_, Visual, _, _) = match (p, &self.body) {
            (Place::Body(_), Some(b)) => (b.scroller.clone(), b.hover.visual.cast()?, x - b.area.x, y - b.area.y + b.scroll),
            _ => (self.root.clone(), self.chrome.visual.cast()?, x, y),
        };
        let v = play::bloom(cx.gfx, px(r, k), q * k, (x * k, y * k), light, time)?;
        host.Children()?.InsertAbove(&v, &above)?;
        self.gone.push((host, v.cast()?, Instant::now() + time));
        Ok(())
    }

    pub fn levels(&self, v: &[f32; 5], time: Duration) {
        if let Some(w) = &self.wave {
            let _ = w.2.set(v, time);
        }
    }
    pub fn has_wave(&self) -> bool {
        self.wave.is_some()
    }

    /// What is at a point of the page. Later spots lie on top of earlier ones.
    pub fn hit(&self, x: f32, y: f32) -> Option<Place> {
        if let Some(b) = self.body.as_ref().filter(|b| b.area.contains(x, y)) {
            let (bx, by) = (x - b.area.x, y - b.area.y + b.scroll);
            return b.rows.hit(&b.out.spots, bx, by).map(Place::Body);
        }
        self.out.spots.iter().rposition(|s| s.r.contains(x, y)).map(Place::Chrome)
    }
    pub fn spot(&self, p: Place) -> Option<&Spot> {
        match p {
            Place::Chrome(i) => self.out.spots.get(i),
            Place::Body(i) => self.body.as_ref()?.out.spots.get(i),
        }
    }
    /// Where a spot is on the page, scrolling included.
    pub fn place(&self, p: Place) -> Option<Rect> {
        let r = self.spot(p)?.r;
        Some(match (p, &self.body) {
            (Place::Body(_), Some(b)) => r.offset(b.area.x, b.area.y - b.scroll),
            _ => r,
        })
    }
    /// Whether something in the scrolled part can be seen.
    pub fn in_view(&self, r: Rect) -> bool {
        self.body.as_ref().is_none_or(|b| r.bottom() > b.area.y + 2.0 && r.y < b.area.bottom() - 2.0)
    }
    /// All places in reading order: what is above the scrolled part, the part itself, the rest.
    pub fn order(&self) -> Vec<Place> {
        self.reading_order().collect()
    }
    /// Accessibility snapshots and lookups do not need an allocated copy
    /// of the order (and typically repeat it for every live update).
    pub fn reading_order(&self) -> impl Iterator<Item = Place> + '_ {
        let chrome = 0..self.out.spots.len();
        let top = self.body.as_ref().map_or(f32::INFINITY, |b| b.area.y);
        let rows = self.body.as_ref().map_or(0, |b| b.out.spots.len());
        chrome
            .clone()
            .filter(move |&i| self.out.spots[i].r.y < top)
            .map(Place::Chrome)
            .chain((0..rows).map(Place::Body))
            .chain(chrome.filter(move |&i| self.out.spots[i].r.y >= top).map(Place::Chrome))
    }
    /// The place of a field's text on the page and the size of its letters.
    pub fn edit(&self, f: Field) -> Option<(Rect, f32)> {
        let find = |o: &Out| o.edits.iter().find(|e| e.0 == f).map(|e| (e.1, e.2));
        find(&self.out).or_else(|| {
            let b = self.body.as_ref()?;
            find(&b.out).map(|(r, s)| (r.offset(b.area.x, b.area.y - b.scroll), s))
        })
    }
    /// The caret on the page, for input methods.
    pub fn caret(&self) -> Option<Rect> {
        self.out.caret.or_else(|| {
            let b = self.body.as_ref()?;
            b.out.caret.map(|r| r.offset(b.area.x, b.area.y - b.scroll))
        })
    }

    pub fn hover(&mut self, cx: &Cx, w: &What, p: Option<Place>) -> Result<()> {
        let k = cx.scale;
        let key = p.and_then(|p| self.spot(p)?.pic.as_ref()).filter(|key| !cx.motion.reduced && self.held.as_ref() != Some(key) && self.sprites.get(*key).is_some_and(|s| s.lift.is_some()));
        if key != self.raised.as_ref() {
            // The zoom transform also scales the child offset.
            let zoom = cx.st.cfg.bar.growth();
            let dy = crate::views::bar::lift(self.size.h / k, &cx.st.cfg.bar) * k / zoom * if cx.st.cfg.bar.edge == Edge::Bottom { -1.0 } else { 1.0 };
            for (id, y) in [(self.raised.as_ref(), 0.0), (key, dy.round())] {
                if let Some(lift) = id.and_then(|id| self.sprites.get(id)?.lift.as_ref()) {
                    go(lift, h!("Offset.Y"), None, y, cx.motion.follow(), Duration::ZERO)?;
                }
            }
            self.raised = key.cloned();
        }
        let glow = p.and_then(|p| {
            let spot = self.spot(p)?;
            let radius = spot.glow?;
            // Keep the full close target for input and keyboard focus.
            let r = if matches!(spot.act, crate::state::Act::CloseWindow(_)) && !cx.st.strong_contrast() { spot.r.center(18., 18.) } else { spot.r };
            Some((p, r, radius))
        });
        let (time, spring) = (cx.motion.content_in().mul_f32(0.6), cx.motion.feedback());
        let marker = p.filter(|_| matches!(w, What::Windows(_))).and_then(|p| {
            let spot = self.spot(p)?;
            (spot.glow.is_none() && matches!(spot.act, crate::state::Act::Window(_))).then(|| (p, px(views::widgets::preview_marker(spot.r), k)))
        });
        // The list marker scrolls with the body. Grid markers stay in chrome.
        if let Some((Place::Chrome(_), r)) = marker {
            show_marker(cx, &mut self.marker, &self.root, (self.size.w, self.size.h), r, time)?;
        } else if let Some(f) = &self.marker {
            f.hide(time)?;
        }
        if let Some(b) = self.body.as_mut() {
            if let Some((Place::Body(_), r)) = marker {
                show_marker(cx, &mut b.marker, &b.scroller, (b.area.w * k, b.total * k), r, time)?;
            } else if let Some(f) = &b.marker {
                f.hide(time)?;
            }
        }
        // Within a list the highlight slides, across the page it does not.
        let near = |f: &Frame, r: Rect| {
            spring.filter(|_| {
                f.at().is_some_and(|a| (a.w - r.w).abs() < 1.0 && (a.cx() - r.cx()).abs().min((a.cy() - r.cy()).abs()) < 1.0 && (a.cx() - r.cx()).hypot(a.cy() - r.cy()) < r.w.max(r.h) * 1.6)
            })
        };
        let mut done = [false; 2];
        match glow {
            Some((Place::Chrome(_), r, q)) => {
                if self.hover.is_none() {
                    let f = Frame::new(cx.gfx, (self.size.w, self.size.h), 0.0, cx.st.pal.glow)?;
                    self.root.Children()?.InsertAbove(&f.visual, &self.chrome.visual)?;
                    self.hover = Some(f);
                }
                let f = self.hover.as_ref().unwrap();
                let (r, q) = if matches!(w, What::Island(_)) && !cx.st.strong_contrast() { bar_hover(r, q, self.size, k) } else { (px(r, k), q * k) };
                f.go(r, q, near(f, r), time)?;
                done[0] = true;
            }
            Some((Place::Body(_), r, q)) => {
                if let Some(b) = &self.body {
                    let r = px(r, k);
                    b.hover.go(r, q * k, near(&b.hover, r), time)?;
                    done[1] = true;
                }
            }
            None => {}
        }
        if let Some(f) = self.hover.as_ref().filter(|_| !done[0]) {
            f.hide(time)?;
        }
        if let Some(b) = self.body.as_ref().filter(|_| !done[1]) {
            b.hover.hide(time)?;
        }
        Ok(())
    }

    /// The frame that shows where the keyboard is.
    pub fn focus(&mut self, cx: &Cx, w: &What, p: Option<Place>) -> Result<()> {
        let target = p.and_then(|p| self.spot(p).map(|s| (p, s.r, s.glow.unwrap_or(10.0))));
        // Leave the active frame in place during telemetry and icon updates.
        // Frame::go skips an identical rectangle without restarting the fade.
        if !matches!(target, Some((Place::Chrome(_), _, _))) {
            if let Some(f) = &self.focus {
                f.hide(Duration::ZERO)?;
            }
        }
        if !matches!(target, Some((Place::Body(_), _, _))) {
            if let Some(f) = self.body.as_ref().and_then(|b| b.focus.as_ref()) {
                f.hide(Duration::ZERO)?;
            }
        }
        let Some((p, r, q)) = target else { return Ok(()) };
        let k = cx.scale;
        let make = |w: f32, h: f32| Frame::new(cx.gfx, (w, h), (2.0 * k).round(), cx.st.pal.text);
        match p {
            Place::Chrome(_) => {
                if self.focus.is_none() {
                    let f = make(self.size.w, self.size.h)?;
                    self.root.Children()?.InsertAtTop(&f.visual)?;
                    self.focus = Some(f);
                }
                self.focus.as_ref().unwrap().go(px(r, k), q * k, None, Duration::ZERO)
            }
            Place::Body(_) => {
                let Some(b) = &mut self.body else { return Ok(()) };
                if b.focus.is_none() {
                    let f = make(b.area.w * k, b.total * k)?;
                    b.scroller.Children()?.InsertAtTop(&f.visual)?;
                    b.focus = Some(f);
                }
                b.focus.as_ref().unwrap().go(px(r, k), q * k, None, Duration::ZERO)?;
                b.show(cx, w, r)
            }
        }
    }

    /// Bring what is selected in the scrolled part into view.
    pub fn reveal(&mut self, cx: &Cx, w: &What) -> Result<()> {
        match self.body.as_mut().and_then(|b| Some((b.out.reveal_to.or_else(|| b.out.ring.map(|x| x.0))?, b))) {
            Some((r, b)) => b.show(cx, w, r),
            None => Ok(()),
        }
    }
    pub fn start_target(&self, st: &State, id: &str, x: f32, y: f32) -> (Option<usize>, f32) {
        use views::start;
        let Some(b) = self.body.as_ref() else { return (None, 0.) };
        let pins = start::visible_pins(st);
        let cols = start::columns(st, b.area.w);
        let new = !pins.iter().any(|k| k == id);
        // Once the insertion row is visible, the whole row accepts the drop.
        if new && start::pin_rows(st, cols) > pins.len().div_ceil(cols).max(1) {
            start::drop_slot(b.area, b.scroll, (x, y), cols, pins.len() + 1, false)
        } else {
            start::drop_slot(b.area, b.scroll, (x, y), cols, pins.len(), new)
        }
    }

    pub fn move_pins(&mut self, cx: &Cx) -> Result<()> {
        if let Some(b) = self.body.as_mut() {
            b.move_pins(cx)?;
        }
        Ok(())
    }

    /// Map the pointer to the row as painted, including the scroll offset.
    pub fn quick_target(&self, x: f32, y: f32) -> Option<(usize, f32)> {
        use crate::state::{Act, Menu};
        self.tile_target(x, y, |s| matches!(s.act, Act::Open(What::Menu(Menu::EditQuick(Some(_))))))
    }
    fn tile_target(&self, x: f32, y: f32, eligible: fn(&Spot) -> bool) -> Option<(usize, f32)> {
        let b = self.body.as_ref().filter(|b| b.area.contains(x, y))?;
        let (x, y) = (x - b.area.x, y - b.area.y + b.scroll);
        let tiles = b.out.spots.iter().filter(|s| eligible(s));
        let first = tiles.clone().next()?.r;
        let last = tiles.clone().next_back()?.r;
        if y < first.y - 4.0 || y > last.bottom() + 4.0 {
            return None;
        }
        let (index, _) = tiles.enumerate().min_by(|(_, a), (_, b)| {
            let distance = |q: Rect| (q.cy() - y).abs() * 1000.0 + (q.cx() - x).abs();
            distance(a.r).total_cmp(&distance(b.r))
        })?;
        let bottom = b.scroll + b.area.h;
        let by = if y - b.scroll < 22.0 {
            (first.y - b.scroll - 4.0).clamp(-10.0, 0.0)
        } else if bottom - y < 22.0 {
            (last.bottom() - bottom + 4.0).clamp(0.0, 10.0)
        } else {
            0.0
        };
        Some((index, by))
    }

    pub fn widget_target(&self, x: f32, y: f32) -> Option<(usize, f32)> {
        let b = self.body.as_ref().filter(|b| b.direct && b.area.contains(x, y))?;
        let (x, y) = (x - b.area.x, y - b.area.y + b.scroll);
        let rows = b.out.spots.iter().filter(|s| s.widget.is_some());
        let first = rows.clone().next()?.r;
        let last = rows.clone().next_back()?.r;
        if x < first.x || x > first.right() || y < first.y - 2.0 || y > last.bottom() + 2.0 {
            return None;
        }
        let (index, _) = rows.enumerate().min_by(|(_, a), (_, b)| (a.r.cy() - y).abs().total_cmp(&(b.r.cy() - y).abs()))?;
        let bottom = b.scroll + b.area.h;
        let delta = if y - b.scroll < 22.0 {
            (first.y - b.scroll).clamp(-8.0, 0.0)
        } else if bottom - y < 22.0 {
            (last.bottom() - bottom).clamp(0.0, 8.0)
        } else {
            0.0
        };
        Some((index, delta))
    }

    pub fn scrollbar(&self) -> Option<(Rect, Rect)> {
        let b = self.body.as_ref().filter(|b| b.direct && b.limit() > 0.0)?;
        let a = b.area;
        let thumb = b.thumb_rect().offset(a.x, a.y);
        Some((rect(a.right() - 10.0, a.y, 14.0, a.h), thumb))
    }

    pub fn drag_scrollbar(&mut self, cx: &Cx, w: &What, top: f32) -> Result<()> {
        if let Some(b) = self.body.as_mut().filter(|b| b.direct) {
            let travel = b.area.h - b.thumb_rect().h;
            if travel > 0.0 {
                b.go(cx, w, (top - b.area.y) / travel * b.limit(), None)?;
            }
        }
        Ok(())
    }

    pub fn scroll_top(&self) -> f32 {
        self.body.as_ref().map_or(0.0, |b| b.scroll)
    }

    #[cfg(test)]
    pub(crate) fn scroll_position(&self) -> (f32, f32, f32) {
        let b = self.body.as_ref().unwrap();
        (b.scroll, b.limit(), -b.scroller.Offset().unwrap().Y)
    }

    pub fn request_start_icons(&self, cache: &mut crate::icon_cache::IconCache, issue: impl FnMut(String, u64)) {
        if let Some(body) = &self.body {
            request_tiles(&body.start_icons, body.scroll, body.area.h, cache, issue);
        }
    }

    pub fn start_pictures(&mut self, cx: &Cx) -> Result<()> {
        if let Some(body) = &mut self.body {
            body.update_start_icons(cx)?;
        }
        Ok(())
    }

    /// Returns whether there was anything to scroll. The pointer may be anywhere on the page.
    pub fn scroll(&mut self, cx: &Cx, w: &What, by: f32) -> Result<bool> {
        let spring = cx.motion.follow().map(|s| Spring::new(s.omega, 1.0));
        match self.body.as_mut().filter(|b| b.limit() > 0.0) {
            Some(b) => {
                // Wheel units are 1/120 of a notch. Preserve exact half-pixel
                // boundaries at fractional DPI across long runs of tiny deltas.
                let at = if b.direct { direct_offset(b.scroll, by) } else { b.scroll + by };
                b.go(cx, w, at, spring).map(|_| true)
            }
            None => Ok(false),
        }
    }

    fn leave(&self, time: Duration) -> Result<()> {
        fade(&self.root, None, 0.0, time, Duration::ZERO)?;
        fade(&self.above, None, 0.0, time, Duration::ZERO)
    }
    fn remove(&self, glass: &Glass) {
        let _ = glass.content.Children().and_then(|c| c.Remove(&self.root));
        let _ = glass.above.Children().and_then(|c| c.Remove(&self.above));
    }
    fn tick(&mut self, now: Instant) -> Option<Instant> {
        // Touching the compositor without need would wake this thread again, forever.
        self.gone.retain(|(host, v, t)| {
            if now >= *t {
                let _ = host.Children().and_then(|c| c.Remove(v));
            }
            now < *t
        });
        self.gone.iter().map(|g| g.2).min()
    }
}

pub struct Surface {
    pub what: What,
    key: views::Key,
    /// The list under the chrome changed since anyone asked: places have new numbers.
    pub swapped: bool,
    pub glass: Glass,
    pub page: Page,
    old: Vec<(Page, Instant)>,
    /// Where it is or is heading, in units of the interface.
    pub rect: Rect,
}

impl Surface {
    /// `anchor`: the point that stays while the glass grows.
    pub fn new(cx: &Cx, style: &GlassStyle, overlay: (f32, f32), what: &What, r: Rect, anchor: (f32, f32)) -> Result<Surface> {
        let glass = Glass::new(cx.gfx, overlay)?;
        Self::apply_material(&glass, cx, style, what)?;
        glass.set_anchor(anchor.0, anchor.1)?;
        let mut s = Surface { what: what.clone(), key: views::key(cx.st, cx.ctx.monitor, what), swapped: false, page: Page::new(cx, &glass)?, glass, old: vec![], rect: r };
        s.glass.move_to(s.shape(cx, r), None)?;
        s.page.paint(cx, &s.glass, what, r, false)?;
        Ok(s)
    }
    fn apply_material(glass: &Glass, cx: &Cx, style: &GlassStyle, what: &What) -> Result<()> {
        if let What::Island(i) = what {
            Self::module_style(glass, cx.st, style, *i)
        } else if matches!(what, What::Tip(_) | What::Carried(_)) {
            glass.style(&GlassStyle::new(smooth_compose::Backdrop::Solid, cx.scale), &cx.st.pal)
        } else {
            Self::menu_style(glass, cx.st, style, cx.scale)
        }
    }

    pub fn menu_style(glass: &Glass, st: &State, style: &GlassStyle, scale: f32) -> Result<()> {
        use smooth_compose::Backdrop;
        use smooth_core::config::Glass as Mode;
        let f = crate::material::finish(st, None);
        let palette = crate::material::surface(st, f, style.tint_rgb);
        let background = match f.glass {
            Mode::Solid => Backdrop::Solid,
            Mode::Wallpaper => style.backdrop.clone(),
            Mode::Live if f.blur > 0 && smooth_platform::util::win11() => Backdrop::Live,
            _ => Backdrop::Clear,
        };
        let menu = GlassStyle::new(background, scale);
        if matches!(menu.backdrop, Backdrop::Live) {
            glass.style(&menu.with_blur(f.blur), &palette)
        } else {
            glass.style(&menu, &palette)
        }
    }

    pub fn module_style(glass: &Glass, st: &State, style: &GlassStyle, i: smooth_core::config::Island) -> Result<()> {
        let f = crate::material::finish(st, Some(i));
        let palette = crate::material::surface(st, f, style.tint_rgb);
        if matches!(style.backdrop, smooth_compose::Backdrop::Live) {
            glass.style(&style.with_blur(f.blur), &palette)
        } else {
            glass.style(style, &palette)
        }
    }

    pub fn material(&self, cx: &Cx, style: &GlassStyle, what: &What) -> Result<()> {
        Self::apply_material(&self.glass, cx, style, what)
    }
    fn shape(&self, cx: &Cx, r: Rect) -> Shape {
        Shape { rect: px(r, cx.scale), radius: views::radius(&self.what, r.h, &cx.st.cfg.bar) * cx.scale }
    }
    /// Show `what` at `r`. Paints only when `dirty` touches what is shown.
    pub fn update(&mut self, cx: &Cx, what: &What, r: Rect, dirty: u32, spring: Option<Spring>) -> Result<()> {
        let key = views::key(cx.st, cx.ctx.monitor, what);
        let mut change = views::change(&self.key, &key);
        let other = self.what != *what;
        if change == views::Change::InPlace && other && !views::flows(&self.what, what) {
            change = views::Change::Page;
        }
        self.what = what.clone();
        let sized = (px(r, cx.scale).w, px(r, cx.scale).h) != (self.page.size.w, self.page.size.h);
        if change == views::Change::Content {
            // The chrome is painted again where it stands; only the list cross-fades.
            self.key = key;
            self.swapped = true;
            self.page.paint(cx, &self.glass, what, r, true)?;
        } else if change == views::Change::Page {
            self.key = key;
            let ring = self.page.ring.as_ref().and_then(|f| f.at());
            let mut next = Page::new(cx, &self.glass)?;
            // The selection frame crosses over from the old page.
            if let Some(at) = ring {
                let f = Frame::new(cx.gfx, (px(r, cx.scale).w, px(r, cx.scale).h), (2.0 * cx.scale).round(), cx.st.pal.accent)?;
                f.go(at, 12.0 * cx.scale, None, Duration::ZERO)?;
                next.root.Children()?.InsertAtTop(&f.visual)?;
                next.pin(cx, &self.glass, what, px(r, cx.scale))?;
                next.ring = Some(f);
            }
            next.paint(cx, &self.glass, what, r, false)?;
            let (out, into) = (cx.motion.content_out(), cx.motion.content_in());
            if !into.is_zero() {
                let (ax, ay) = self.glass.anchor();
                for v in [&next.root, &next.above] {
                    fade(v, Some(0.0), 1.0, into, out.mul_f32(0.5))?;
                    // It opens up together with the glass.
                    let span = if v == &next.above { next.sprite_span } else { next.size.w };
                    v.SetCenterPoint(Vector3 { X: span * ax, Y: next.size.h * ay, Z: 0.0 })?;
                    zoom(v, Some(0.985), 1.0, into)?;
                }
            }
            let was = std::mem::replace(&mut self.page, next);
            was.leave(out)?;
            self.old.push((was, Instant::now() + out));
        } else if !sized
            && !other
            && matches!(what, What::Start)
            && !views::start::searching(cx.st)
            && !cx.st.cfg.search.recent
            && dirty & views::topics(what) == views::topic::ICONS
            && self.page.body.is_some()
        {
            self.page.start_pictures(cx)?;
        } else if sized || other || dirty & views::topics(what) != 0 {
            self.page.paint(cx, &self.glass, what, r, false)?;
        }
        self.rect = r;
        self.glass.move_to(self.shape(cx, r), spring)
    }
    /// Colours or sizes changed: start over, without a transition.
    pub fn redo(&mut self, cx: &Cx, style: &GlassStyle) -> Result<()> {
        self.material(cx, style, &self.what)?;
        for (p, _) in self.old.drain(..) {
            p.remove(&self.glass);
        }
        let mut next = Page::new(cx, &self.glass)?;
        next.paint(cx, &self.glass, &self.what, self.rect, false)?;
        if let (Some(b), Some(old)) = (&mut next.body, &self.page.body) {
            b.resume(cx, &self.what, old.scroll)?;
        }
        std::mem::replace(&mut self.page, next).remove(&self.glass);
        Ok(())
    }
    /// A point of the overlay as a point of the page, if it is on this glass.
    pub fn local(&self, x: f32, y: f32) -> Option<(f32, f32)> {
        self.rect.contains(x, y).then_some((x - self.rect.x, y - self.rect.y))
    }
    pub fn tick(&mut self, now: Instant) -> Option<Instant> {
        let glass = &self.glass;
        self.old.retain(|(p, t)| {
            if now >= *t {
                p.remove(glass);
            }
            now < *t
        });
        let a = self.glass.tick(now).ok().flatten();
        let b = self.page.tick(now);
        self.old.iter().map(|o| o.1).chain(a).chain(b).min()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_a_slot_keeps_the_old_icon_still_and_the_neighbours_in_step_with_the_glass() {
        use smooth_motion::Speed;
        for k in [1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0] {
            for speed in [Speed::Relaxed, Speed::Normal, Speed::Snappy] {
                let motion = Motion { speed, ..Motion::default() };
                let span = 2560.;
                let slot = 43.0 * k;
                let width = |n: usize| ((n as f32 * 43.0 + 8.0) * k).round();
                let icon = |i: usize, n: usize| {
                    let x = 4.0 + 43.0 * (i as f32 + 0.5);
                    sprite_rect(rect(x - 13.0, 6., 26., 26.), k, sprite_origin(span, width(n)))
                };
                for closed in [1, 4, 7] {
                    let start = Instant::now();
                    let mut glass = Animated::new(width(8));
                    glass.go(start, width(7), motion.retreat());
                    let outgoing = icon(closed, 8);
                    for i in 0..8 {
                        if i == closed {
                            continue;
                        }
                        let old = icon(i, 8);
                        let new = icon(if i < closed { i } else { i - 1 }, 7);
                        assert_eq!((old.w, old.h), (new.w, new.h));
                        let mut x = Animated::new(old.cx());
                        x.go(start, new.cx(), motion.retreat());
                        for ms in [0, 8, 16, 40, 80, 120, 200, 320, 550] {
                            let t = start + Duration::from_millis(ms);
                            let delta = (width(8) - glass.value(t)) * 0.5;
                            let travel = if i < closed { delta } else { -delta };
                            assert!((x.value(t) - old.cx() - travel).abs() <= 1.5);
                            if ms == 0 {
                                assert_eq!(x.value(t), old.cx());
                                assert!((outgoing.cx() - x.value(t)).abs() >= slot - 1.0);
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn closing_gap_does_not_activate_a_neighbour() {
        let start = Instant::now();
        let mut left = Animated::new(20.);
        let mut right = Animated::new(100.);
        left.go(start, 40., Motion::default().retreat());
        right.go(start, 80., Motion::default().retreat());
        for ms in [0, 8, 24, 40, 80, 120, 320] {
            let t = start + Duration::from_millis(ms);
            let centres = [left.value(t), right.value(t)];
            let hit = |x| closest_slot(x, 40., centres.into_iter());
            assert_eq!(hit(centres[0]), Some(0));
            assert_eq!(hit(centres[1]), Some(1));
            if ms < 80 {
                assert_eq!(hit(60.), None);
            }
        }
        assert_eq!(closest_slot(25., 40., [40., 80.].into_iter()), Some(0));
    }

    #[test]
    fn repeated_closes_preserve_velocity_and_reduced_motion_settles_immediately() {
        let start = Instant::now();
        let mut x = Animated::new(sprite_origin(1920., 480.));
        let spring = Motion::default().retreat();
        x.go(start, sprite_origin(1920., 440.), spring);
        let next = start + Duration::from_millis(45);
        let before = x.at(next);
        x.go(next, sprite_origin(1920., 400.), spring);
        assert_eq!(before, x.at(next));
        let reduced = Motion { reduced: true, ..Motion::default() };
        x.go(next, sprite_origin(1920., 360.), reduced.retreat());
        assert_eq!(x.at(next), (780., 0.));
        assert!(reduced.content_out().is_zero());
    }

    #[test]
    fn bar_feedback_keeps_the_same_centre_and_never_extends_past_its_hit_box() {
        for k in [1., 1.25, 1.5, 1.75, 2., 2.5, 3.] {
            let page = px(rect(0., 0., 328., 46.), k);
            let area = rect(0., 0., 328., 46.);
            assert_eq!(bar_hover(area, 10., page, k).0, page);
            for w in [20., 26., 30., 36., 48., 93.] {
                let r = rect(11.25, 8., w, 30.);
                let target = px(r, k);
                let (fill, rad) = bar_hover(r, 10., page, k);
                assert!((fill.cx() - target.cx()).abs() <= 0.5 && (fill.cy() - target.cy()).abs() <= 0.5);
                assert!(fill.x >= target.x && fill.right() <= target.right() && fill.y >= target.y && fill.bottom() <= target.bottom());
                assert!(rad <= fill.h / 2.);
                assert!(fill.h <= (22. * k).ceil());
            }
        }
    }

    #[test]
    fn pulse_keeps_the_icon_center_through_click_launch_and_minimize() {
        for edge in [Edge::Top, Edge::Bottom] {
            for h in [25.0, 37.0, 48.0] {
                let pivot = icon_pivot(h, edge, IconEffect::Pulse, false);
                for scale in [0.86, 0.92, 1.13, 1.0] {
                    assert_eq!(pivot + (h * 0.5 - pivot) * scale, h * 0.5);
                }
            }
        }
        for event in [Poke::Select, Poke::Hop(LEAP), Poke::Dip] {
            assert_eq!(activation(IconEffect::Pulse, event), Poke::Select);
        }
        for press in [Poke::Down, Poke::Up] {
            assert_eq!(activation(IconEffect::Pulse, press), press);
        }
    }

    #[test]
    fn explicit_motion_keeps_its_anchor_and_launch_effect() {
        for effect in [IconEffect::Lift, IconEffect::Jump] {
            let jumps = effect == IconEffect::Jump;
            assert_eq!(icon_pivot(40.0, Edge::Bottom, effect, false), if jumps { 40.0 } else { 20.0 });
            assert_eq!(icon_pivot(40.0, Edge::Top, effect, false), if jumps { 0.0 } else { 20.0 });
            assert_eq!(icon_pivot(40.0, Edge::Bottom, effect, true), 20.0);
            for event in [Poke::Select, Poke::Hop(LEAP), Poke::Dip] {
                assert_eq!(activation(effect, event), event);
            }
        }
    }
}
