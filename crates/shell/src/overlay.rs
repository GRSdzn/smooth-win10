//! One screen: its two windows, the islands and whatever is open above them.
use crate::clips::Flight;
use crate::layout;
use crate::state::*;
use crate::surface::{px, Cx, Place, Surface};
use crate::ui::{Ctx, Spot};
use crate::views;
use crate::win;
use smooth_compose::parts::{Frame, Lens};
use smooth_compose::play::{Carrier, Held, Touch};
use smooth_compose::{Backdrop, Bitmap, Gfx, GlassStyle, Layer, Thumbs};
use smooth_core::config::{Bar, Edge, Entrance, Hide, Island};
use smooth_core::{rect, Rect};
use smooth_motion::Motion;
use smooth_platform::taskbar::Strip;
use smooth_platform::util::Monitor;
use smooth_platform::wins::Landing;
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;

/// Something open on a screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    pub what: What,
    pub monitor: isize,
    /// What it belongs to: an island, a button, the point of a click.
    pub from: Rect,
}

/// A window taken from the bar by its picture, on its way to another place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cargo {
    pub win: WindowTarget,
    /// The pointer, on the desktop, and where on the picture it holds it, in units of the interface.
    pub at: (i32, i32),
    pub grip: (f32, f32),
    /// The part of the desktop where letting go puts it back.
    pub home: Rect,
    /// Where it goes when it is let go now, if anywhere.
    pub to: Option<Landing>,
}

/// Which island a panel grows out of, if it does.
pub fn grows_from(st: &State, w: &What) -> Option<Island> {
    if st.cfg.bar.floating_panels || matches!(w, What::Quick(crate::state::Quick::Tray)) {
        None
    } else {
        panel_owner(w)
    }
}

/// The island that normally expands, even when the panel is set to float.
pub fn panel_owner(w: &What) -> Option<Island> {
    match w {
        What::Code | What::Clips | What::Shot | What::Update | What::Player => Some(Island::Pill),
        What::Start => Some(Island::Apps),
        What::Home | What::Quick(_) => Some(Island::Status),
        _ => None,
    }
}
pub fn in_the_middle(w: &What) -> bool {
    matches!(w, What::Settings(_) | What::Welcome(_) | What::Switcher)
}

/// How much of the bar a screen shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Here,
    /// Only the pill, because it has something to say.
    Pill,
    /// Nothing of it, but there is a panel in the middle of the screen.
    Panel,
    /// Nothing at all, and the window is gone too.
    Gone,
}

/// What decides about that.
#[derive(Clone, Copy, Debug, Default)]
pub struct Scene {
    /// The bar is not wanted right now.
    pub away: bool,
    /// The pointer called it back.
    pub revealed: bool,
    /// Something belonging to the bar is open.
    pub used: bool,
    pub middle: bool,
    pub news: bool,
}
impl Side {
    pub fn of(s: Scene) -> Side {
        match s {
            _ if !s.away || s.revealed || s.used => Side::Here,
            _ if s.news => Side::Pill,
            _ if s.middle => Side::Panel,
            _ => Side::Gone,
        }
    }
    fn takes_edge(self, hide: Hide, kept_off: bool) -> bool {
        hide == Hide::Never && self != Side::Here && !kept_off
    }
    pub fn shows(self, i: Island) -> bool {
        match self {
            Side::Here => true,
            Side::Pill => i == Island::Pill,
            Side::Panel | Side::Gone => false,
        }
    }
}

/// Fitting to rcWork can shrink the DPI scale and trigger another layout as
/// windows move. Auto-hide floats over the work area at the configured size.
fn fit_taskbar(bar: &Bar) -> bool {
    bar.hide == Hide::Never && bar.fit_taskbar
}

/// In auto-hide mode the screen edge and all gaps belong to the window underneath.
/// The passive pointer check in App can still reveal the bar.
fn to_the_edge(bar: &Bar, strip: Option<f32>, height: f32, r: Rect) -> Option<Rect> {
    // A notice can be one row above the taskbar. Extending its target
    // through the gap would turn clicks on the dock into "open message".
    let depth = if bar.edge == Edge::Bottom { height - r.cy() } else { r.cy() };
    let in_row = depth <= (strip.unwrap_or(40.0) + r.h) * 0.5;
    (bar.hide == Hide::Never && (strip.is_some() || bar.compact()) && in_row).then(|| match bar.edge {
        Edge::Bottom => rect(r.x, r.cy(), r.w, height - r.cy()),
        Edge::Top => rect(r.x, 0.0, r.w, r.cy()),
    })
}

#[derive(Default, Clone)]
pub struct Shown {
    pub panel: Option<Panel>,
    pub menu: Option<Panel>,
    pub tip: Option<Panel>,
    /// The colour preview outlives hover and the bar itself.
    pub picker: Option<Panel>,
    /// An island under the pointer while it is being dragged, and the pointer's place.
    pub held: Option<(Island, f32)>,
    pub cargo: Option<Cargo>,
}

/// The layers of a screen, from the top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Menu,
    Sheet,
    Pop,
    Bar(Island),
}

mod air;
mod launch;
mod previews;
use air::{timing, Phase, Pose, Slide};

pub struct Overlay {
    pub m: Monitor,
    pub scale: f32,
    pub ctx: Ctx,
    /// Available height below rcWork, independent of the current island size.
    fitted: Option<f32>,
    pub show: isize,
    pub input: isize,
    gfx: Rc<Gfx>,
    _target: Option<DesktopWindowTarget>,
    _root: ContainerVisual,
    /// The islands, and what opens above them.
    indicator: Frame,
    cue: Option<Rect>,
    demo: Option<Option<Island>>,
    cue_time: Duration,
    bars: ContainerVisual,
    frost: crate::frost::Frost,
    menu_frost: crate::frost::Frost,
    clips: air::ClipClock,
    refresh_hz: u32,
    period: Duration,
    resizing: bool,
    use_frost: bool,
    panels: ContainerVisual,
    touch: Touch,
    style: GlassStyle,
    wall: Option<Layer>,
    lens: Lens,
    thumbs: Thumbs,
    previews: previews::Previews,
    thumbs_at: Option<Instant>,
    strip: Option<Strip>,
    pub bar: Vec<(Island, Surface)>,
    /// What takes each of them over the edge and back.
    carriers: Vec<(Island, Carrier, Option<Slide>)>,
    pop: Option<Surface>,
    sheet: Option<Surface>,
    menu: Option<Surface>,
    tip: Option<Surface>,
    /// The picture under the pointer, and the outline and the shade of the place the window goes to.
    cargo: Option<Surface>,
    target: Option<[Frame; 2]>,
    leaving: Vec<(Surface, Option<Carrier>)>,
    /// Drag previews fading out after a drop, and when to remove them.
    fading_drags: Vec<(ContainerVisual, Instant)>,
    /// Only one screenshot can own the pill. Fading clipboard drags are independent.
    shot_flight: Option<ContainerVisual>,
    /// What is being dragged out of the stash.
    held: Option<Held>,
    tile_ghost: Option<ContainerVisual>,
    region: Vec<crate::frost::Region>,
    input_scratch: Vec<crate::frost::Region>,
    input_at: Instant,
    lost_input: bool,
    pub side: Side,
    /// The pill is out without the others, so it takes the middle of the screen.
    alone: bool,
    /// What was out of sight goes to its new place unseen.
    unseen: bool,
    deferred: u32,
    /// Something is full screen here, and the edge belongs to it.
    kept_off: bool,
    hide_at: Option<Instant>,
}

/// On Windows 10 even a transparent, click-through popup covering a monitor
/// can put the shell in QUNS_BUSY. Leave the last physical column outside
/// both HWNDs. Layout, edge detection and the work area use the full monitor.
fn overlay_size(width: i32, height: i32) -> (i32, i32) {
    (width.saturating_sub(1).max(1), height)
}

impl Overlay {
    pub fn new(gfx: &Rc<Gfx>, st: &State, m: &Monitor) -> Result<Overlay> {
        let (width, height) = overlay_size(m.w, m.h);
        let (show, input) = win::pair(m.x, m.y, width, height)?;
        Self::inside(gfx, st, m, show, input).inspect_err(|_| {
            win::destroy(input);
            win::destroy(show);
        })
    }
    fn inside(gfx: &Rc<Gfx>, st: &State, m: &Monitor, show: isize, input: isize) -> Result<Overlay> {
        let pixels = crate::replacement::strip(m, 1.0, fit_taskbar(&st.cfg.bar));
        let preferred = layout::display_scale(m.scale * st.cfg.general.size.factor(), m.w, m.h);
        let (scale, fitted) = layout::fit_scale(preferred, pixels);
        let c = &gfx.compositor;
        // Not the topmost layer: live pictures of windows go above it.
        let root = c.CreateContainerVisual()?;
        let target = if crate::win10::checking() {
            // Hidden windows still submit visuals to DWM when they have a target.
            None
        } else {
            let attached = unsafe { c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(smooth_platform::util::hwnd(show), false)? };
            attached.SetRoot(&root)?;
            Some(attached)
        };
        let (bars, panels) = (c.CreateContainerVisual()?, c.CreateContainerVisual()?);
        let glow = st.pal.accent;
        let touch = Touch::new(gfx, (620.0 * scale, 150.0 * scale), glow.alpha(0.55))?;

        let indicator = Frame::new(gfx, (m.w as f32, m.h as f32), 0.0, smooth_core::color::Color::WHITE.alpha(0.75))?;
        indicator.outline(gfx, 1.0, smooth_core::color::Color::BLACK.alpha(0.38))?;
        root.Children()?.InsertAtTop(&indicator.visual)?;
        root.Children()?.InsertAtTop(&touch.visual)?;
        root.Children()?.InsertAtTop(&bars)?;
        root.Children()?.InsertAtTop(&panels)?;
        let o = Overlay {
            fitted,
            ctx: Ctx { strip: fitted, apps: 0, monitor: m.id, w: m.w as f32 / scale, h: m.h as f32 / scale },
            m: m.clone(),
            scale,
            show,
            input,
            gfx: gfx.clone(),
            _target: target,
            _root: root,
            indicator,
            cue: None,
            demo: None,
            cue_time: Duration::ZERO,
            bars,
            frost: Default::default(),
            menu_frost: Default::default(),
            clips: Default::default(),
            refresh_hz: m.refresh_rate(),
            period: air::frame_period(60, false),
            resizing: false,
            use_frost: false,
            panels,
            touch,
            style: GlassStyle::new(Backdrop::Solid, scale),
            wall: None,
            lens: Lens::new(gfx)?,
            thumbs: Thumbs::new(show),
            previews: Default::default(),
            thumbs_at: None,
            strip: None,
            bar: vec![],
            carriers: vec![],
            pop: None,
            sheet: None,
            menu: None,
            tip: None,
            cargo: None,
            target: None,
            leaving: vec![],
            fading_drags: vec![],
            shot_flight: None,
            held: None,
            tile_ghost: None,
            region: vec![],
            input_scratch: vec![],
            input_at: Instant::now(),
            lost_input: false,
            side: Side::Here,
            alone: false,
            unseen: false,
            deferred: 0,
            kept_off: false,
            hide_at: None,
        };
        win::visible(show, true);
        win::visible(input, true);
        Ok(o)
    }

    /// Pixels of the window as units of the interface.
    pub fn point(&self, x: i32, y: i32) -> (f32, f32) {
        (x as f32 / self.scale, y as f32 / self.scale)
    }

    /// Glass made of a blurred picture of the wallpaper; `None` for live blur or a plain colour.
    pub fn restyle(&mut self, st: &State, motion: Motion, solid: bool, wall: Option<&Rc<Bitmap>>) -> Result<()> {
        self.wall = None;
        let backdrop = match wall {
            _ if solid => Backdrop::Solid,
            _ if st.cfg.look.glass == smooth_core::config::Glass::Clear => Backdrop::Clear,
            Some(b) => {
                let l = self.gfx.layer()?;
                l.paint(b.w as f32, b.h as f32, 1.0, |p| p.image(b, p.area(), 0.0, 1.0))?;
                l.stretch()?;
                let brush = l.brush().cast()?;
                self.wall = Some(l);
                Backdrop::Wallpaper(brush)
            }
            None if smooth_platform::util::win11() && st.cfg.look.glass == smooth_core::config::Glass::Live => Backdrop::Live,
            None => Backdrop::Clear,
        };
        self.use_frost = !solid && !smooth_platform::util::win11() && st.cfg.look.glass == smooth_core::config::Glass::Live;
        let tint = self.style.tint_rgb;
        self.style = GlassStyle::new(backdrop, self.scale);
        self.style.tint_rgb = tint;
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        for s in self.bar.iter_mut().map(|b| &mut b.1).chain([&mut self.pop, &mut self.sheet, &mut self.menu, &mut self.tip, &mut self.cargo].into_iter().flatten()) {
            s.redo(&cx, &self.style)?;
        }
        self.target = None;
        Ok(())
    }

    /// Test the full floating height, never the currently compressed one.
    /// A size change must not reverse the result of the next intersection test.
    pub fn floating_area(&self, st: &State) -> Option<(i32, i32, i32, i32)> {
        let m = &self.m;
        // A maximised window ends at rcWork even when the new gap is
        // taller than the floating row. Include its last two pixels.
        let floating = views::bar::H + f32::from(st.cfg.bar.edge_gap);
        let h = (floating * self.scale).ceil() as i32;
        let h = h.max((self.fitted? * self.scale).round() as i32 + 2);
        Some((m.x, m.y + m.h - h, m.x + m.w, m.y + m.h))
    }
    #[cfg(test)]
    pub fn blur_regions(&self) -> &[crate::frost::Region] {
        self.frost.shapes()
    }

    pub fn colour_target(&self, window: isize) -> Option<crate::adaptive::Target> {
        let height = (self.ctx.strip? * self.scale).round() as i32;
        (self.m.primary && self.side == Side::Here && !self.kept_off && height > 0).then_some(crate::adaptive::Target {
            window,
            input: self.input,
            left: self.m.x,
            width: self.m.w,
            edge: self.m.y + self.m.h - height,
        })
    }

    /// Colour matching changes the tint on each island. There is deliberately
    /// no full-width backing surface behind the group windows.
    pub fn strip_colour(&mut self, st: &State, colour: Option<u32>) -> Result<()> {
        if self.style.tint_rgb != colour {
            self.style.tint_rgb = colour;
            self.recolour(st, None)?;
        }
        Ok(())
    }

    fn recolour_menus(&self, st: &State) -> Result<()> {
        for s in self.bar.iter().map(|(_, s)| s).chain([&self.pop, &self.sheet, &self.menu].into_iter().flatten()) {
            if !matches!(s.what, What::Island(_)) {
                Surface::menu_style(&s.glass, st, &self.style, self.scale)?;
            }
        }
        Ok(())
    }

    /// Keep pages, icons, scroll position and animation carriers alive while dragging.
    pub fn recolour(&self, st: &State, before: Option<&Bar>) -> Result<()> {
        let bar = &st.cfg.bar;
        for (i, s) in &self.bar {
            if matches!(s.what, What::Island(_)) && before.is_none_or(|old| old.tint_for(*i, st.cfg.look.tint) != bar.tint_for(*i, st.cfg.look.tint) || old.blur_for(*i) != bar.blur_for(*i)) {
                Surface::module_style(&s.glass, st, &self.style, *i)?;
            }
        }
        if before.is_none_or(|old| old.blur != bar.blur || old.menu_glass != bar.menu_glass) {
            self.recolour_menus(st)?;
        }
        Ok(())
    }

    /// Update the tint and DWM coverage independently of the content layer.
    pub fn slider_glass(&self, st: &State, slider: &crate::state::Slide) -> Result<()> {
        for (i, s) in &self.bar {
            let update = match slider {
                crate::state::Slide::ModuleTint(target) => target == i,
                crate::state::Slide::Blur(target) => target.map_or_else(|| st.cfg.bar.module_glass.get(i).is_none_or(|m| m.blur.is_none()), |v| v == *i),
                _ => false,
            };
            if update && matches!(s.what, What::Island(_)) {
                Surface::module_style(&s.glass, st, &self.style, *i)?;
            }
        }
        use crate::state::Slide;
        if matches!(slider, Slide::MenuDensity | Slide::MenuBlur) || matches!(slider, Slide::Blur(None)) && st.cfg.bar.menu_glass.mode == smooth_core::config::MenuMode::Follow {
            self.recolour_menus(st)?;
        }
        Ok(())
    }

    pub fn update_workspace(&mut self, st: &State) -> bool {
        // Always use the actual work area. If Explorer refuses the request
        // the islands must still fit below the last line of the application.
        let free = crate::replacement::strip(&self.m, self.scale, fit_taskbar(&st.cfg.bar));
        if free == self.fitted {
            return false;
        }
        let _ = self.strip_colour(st, None);
        self.fitted = free;
        if free.is_none() {
            self.ctx.strip = None;
        }
        true
    }

    pub fn fit_to_windows(&mut self, occupied: bool) -> bool {
        let next = if occupied { self.fitted } else { None };
        if self.ctx.strip == next {
            return false;
        }
        self.ctx.strip = next;
        true
    }

    /// Keep maximised windows off the bar.
    pub fn has_bar(&self) -> bool {
        !self.bar.is_empty()
    }

    pub fn reserve(&mut self, st: &State, on: bool) {
        if !on {
            self.strip = None;
            return;
        }
        let height = (layout::STRIP * self.scale).round() as i32;
        self.strip.get_or_insert_with(|| Strip::new(self.show, win::STRIP)).set(&self.m, st.cfg.bar.edge == Edge::Top, height);
    }
    /// The part of the monitor the bar needs, down to the edge: `left, top, right, bottom`.
    pub fn area(&self, st: &State) -> (i32, i32, i32, i32) {
        let (height, margin) = layout::bar_metrics(st, self.ctx);
        let (m, h) = (&self.m, ((height + margin) * self.scale).round() as i32);
        match st.cfg.bar.edge {
            Edge::Bottom => (m.x, m.y + m.h - h, m.x + m.w, m.y + m.h),
            Edge::Top => (m.x, m.y, m.x + m.w, m.y + h),
        }
    }
    pub fn refit_previews(&mut self) {
        self.thumbs.refit();
    }
    pub fn trim_previews(&mut self) {
        if !self.previews.moving() && self.cargo.is_none() {
            self.thumbs.trim();
        }
    }
    pub fn forget_strip(&mut self) {
        self.strip = None;
    }

    /// Bring everything on this screen in line with the state.
    #[cfg(test)]
    pub(crate) fn deferred_updates(&self) -> u32 {
        self.deferred
    }

    pub fn refresh_rate(&mut self, st: &State) {
        self.refresh_hz = self.m.refresh_rate();
        self.pace(st);
    }
    fn pace(&mut self, st: &State) {
        let fast = st.cfg.general.high_refresh_motion && st.battery.is_none_or(|b| b.plugged || b.charging);
        self.period = air::frame_period(self.refresh_hz, fast);
    }
    pub fn frame_deadline(&self) -> Option<Instant> {
        self.clips.due.into_iter().chain(self.previews.deadline()).min()
    }

    pub fn refresh(&mut self, st: &State, motion: Motion, shown: &Shown, dirty: u32) -> Result<()> {
        use views::topic;
        self.pace(st);
        // Switching to reduced motion can happen mid-slide, during a delay
        // or in the gap between the two halves of a settings preview.
        if motion.reduced && (self.in_motion() || self.demo.is_some()) {
            self.demo = None;
            self.clips.invalidate();
            for (i, c, slide) in &mut self.carriers {
                let on = self.side.shows(*i);
                Slide::stop(&c.visual, if on { 1.0 } else { 0.0 })?;
                *slide = None;
            }
            for (_, surface) in &self.bar {
                surface.glass.defocus(0.0, true, Duration::ZERO, Duration::ZERO)?;
            }
            if self.hide_at.is_some() {
                self.hide_at = Some(Instant::now());
                self.cue_time = Duration::ZERO;
            }
        }
        // The indicator has its own visual. Once the last carrier is hidden,
        // keep only a bit mask of background changes until a surface is needed.
        const BACKGROUND: u32 = topic::CLOCK
            | topic::AGENDA
            | topic::TIMER
            | topic::NOTES
            | topic::WEATHER
            | topic::APPS
            | topic::ICONS
            | topic::MEDIA
            | topic::SOUND
            | topic::NET
            | topic::STATS
            | topic::LANGUAGE
            | topic::TRAY
            | topic::PRIVACY
            | topic::POWER
            | topic::PLAYERS;
        if self.side == Side::Gone
            && self.hide_at.is_none()
            && !self.bar.is_empty()
            && dirty & !BACKGROUND == 0
            && self.pop.is_none()
            && self.sheet.is_none()
            && self.tip.is_none()
            && self.menu.is_none()
            && self.cargo.is_none()
            && shown.panel.is_none()
            && shown.menu.is_none()
            && shown.picker.is_none()
            && shown.tip.is_none()
            && shown.cargo.is_none()
            && shown.held.is_none()
        {
            self.deferred |= dirty;
            return Ok(());
        }
        self.unseen |= self.deferred != 0;
        self.lens.set_growth(st.cfg.bar.growth())?;
        let dirty = dirty | std::mem::take(&mut self.deferred);
        let sh = self.gfx.shared.clone();
        let mine = |p: &Option<Panel>| p.clone().filter(|p| p.monitor == self.m.id);
        let (panel, menu, tip) = (mine(&shown.panel), mine(&shown.menu), mine(&shown.picker).or_else(|| mine(&shown.tip)));
        let grown = panel.as_ref().and_then(|p| {
            let owner = grows_from(st, &p.what)?;
            // A widget reached from overflow has no owner to grow from.
            if Bar::WIDGETS.contains(&owner) && layout::overflow_widgets(st, &sh, self.ctx).contains(&owner) {
                return None;
            }
            Some((owner, views::size(st, &sh, self.ctx, &p.what)))
        });
        let mut places = layout::islands(st, &sh, &mut self.ctx, grown);
        // Adding a pin changes the width of the whole bar. Keep the switches under the pointer.
        if matches!(panel.as_ref().map(|p| &p.what), Some(What::Quick(Quick::Tray))) {
            let old = self.surface(Slot::Bar(Island::Status)).filter(|s| s.what == What::Quick(Quick::Tray));
            if let (Some(old), Some((_, new))) = (old, places.iter().find(|p| p.0 == Island::Status)) {
                let dx = old.rect.x - new.x;
                places.retain_mut(|(i, r)| {
                    r.x += dx;
                    let margin = layout::side_gap(st, self.ctx);
                    *i == Island::Status || (r.x >= margin && r.right() <= self.ctx.w - margin)
                });
            }
        }
        if self.alone {
            layout::centre_activity(st, &sh, self.ctx, &mut places);
        }
        if let Some((i, x)) = shown.held {
            if let Some(p) = places.iter_mut().find(|p| p.0 == i) {
                p.1.x = x - p.1.w / 2.0;
            }
        }
        let bottom = st.cfg.bar.edge == Edge::Bottom;
        let edge = if bottom { (0.5, 1.0) } else { (0.5, 0.0) };
        let side = self.side;
        let exiting = |i| side.shows(i) && !places.iter().any(|(item, _)| *item == i);
        let departure = if self.bar.iter().any(|(i, _)| exiting(*i)) { self.carry(st, motion, |i| exiting(i).then_some(false)) } else { Duration::ZERO };
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let size = (self.m.w as f32, self.m.h as f32);
        let first = self.bar.is_empty();
        let mut entering = Vec::new();
        let unseen = std::mem::take(&mut self.unseen);

        let mut old = std::mem::take(&mut self.bar);
        for (i, r) in &places {
            let what = panel.as_ref().map(|p| &p.what).filter(|_| grown.is_some_and(|(owner, _)| owner == *i)).cloned().unwrap_or(What::Island(*i));
            match old.iter().position(|b| b.0 == *i) {
                Some(k) => {
                    let (_, mut s) = old.remove(k);
                    let held = shown.held.is_some_and(|h| h.0 == *i);
                    let opens = matches!(s.what, What::Island(_)) && !matches!(what, What::Island(_));
                    // Growing swings a little, going back does not.
                    let spring = match panel {
                        // Returning to the Windows strip must never spring over a status line.
                        None if self.ctx.strip.is_some() && s.rect.y < r.y => None,
                        _ if held || unseen => None,
                        // Move the glass and the slots on the same non-overshooting spring.
                        _ if *i == Island::Apps && matches!((&s.what, &what), (What::Island(_), What::Island(_))) && r.w != s.rect.w => motion.retreat(),
                        None if r.w <= s.rect.w && r.h <= s.rect.h => motion.retreat(),
                        _ => motion.panel(),
                    };
                    if matches!(s.what, What::Island(_)) != matches!(what, What::Island(_)) {
                        s.material(&cx, &self.style, &what)?;
                    }
                    s.update(&cx, &what, *r, dirty, spring)?;
                    if opens || held {
                        // Panels lie above the other islands.
                        if let Some((_, c, _)) = self.carriers.iter().find(|c| c.0 == *i) {
                            self.bars.Children()?.Remove(&c.visual)?;
                            self.bars.Children()?.InsertAtTop(&c.visual)?;
                        }
                    }
                    if *i == Island::Apps {
                        s.page.turn(&cx, panel.as_ref().is_some_and(|p| p.what == What::Start))?;
                    }
                    self.bar.push((*i, s));
                }
                None => {
                    let s = Surface::new(&cx, &self.style, size, &what, *r, edge)?;
                    let c = Carrier::new(&self.gfx, &s.glass)?;
                    self.bars.Children()?.InsertAtTop(&c.visual)?;
                    Slide::set(&c.visual, 0.0)?;
                    s.glass.show()?;
                    if self.side.shows(*i) && !self.previewing(*i) {
                        entering.push(*i);
                    }
                    self.carriers.push((*i, c, None));
                    self.bar.push((*i, s));
                }
            }
        }
        for (i, s) in old {
            s.glass.retire(departure)?;
            let c = self.carriers.iter().position(|c| c.0 == i).map(|k| self.carriers.remove(k).1);
            self.leaving.push((s, c));
        }

        let entrance = if entering.is_empty() { Duration::ZERO } else { self.carry(st, motion, |i| entering.contains(&i).then_some(true)) };
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };

        // What floats: at most one popover, one sheet, one menu, one tooltip.
        let floating = |p: &Option<Panel>, sheet: bool| p.clone().filter(|p| grown.is_none() && in_the_middle(&p.what) == sheet);

        let rect_of = |p: &Panel| {
            let s = views::size(st, &sh, cx.ctx, &p.what);
            match &p.what {
                What::Settings(_) => layout::settings(st, cx.ctx, s),
                w if in_the_middle(w) => layout::middle(cx.ctx, s),
                What::Menu(_) => layout::at(st, cx.ctx, p.from.x, p.from.y, s),
                What::Tip(_) => layout::tooltip(st, cx.ctx, p.from, s),
                w if st.cfg.bar.floating_panels && panel_owner(w).is_some() => layout::popover(st, cx.ctx, (*w != What::Start).then_some(p.from), s),
                _ => layout::above(st, cx.ctx, p.from, s, 10.0),
            }
        };
        let pop = floating(&panel, false);
        self.previews.depart(
            &self.panels,
            &mut self.pop,
            pop.as_ref().map(|p| &p.what),
            motion,
            bottom,
            shown.cargo.is_some() || menu.is_some() || panel.as_ref().is_some_and(|p| in_the_middle(&p.what)),
        );
        let slots = [(&mut self.pop, pop, edge), (&mut self.sheet, floating(&panel, true), (0.5, 0.5)), (&mut self.menu, menu, (0.0, 0.0)), (&mut self.tip, tip, edge)];
        for (slot, want, anchor) in slots {
            match (slot.as_mut(), want) {
                (Some(s), Some(p)) => {
                    let r = rect_of(&p);
                    let jump = matches!(p.what, What::Windows(_)) || matches!(p.what, What::Menu(_)) && s.what != p.what;
                    s.update(&cx, &p.what, r, dirty, if jump { None } else { motion.follow().filter(|_| s.what == p.what).or(motion.panel()) })?;
                }
                (None, Some(p)) => {
                    let r = rect_of(&p);
                    let s = Surface::new(&cx, &self.style, size, &p.what, r, anchor)?;
                    self.panels.Children()?.InsertAtTop(&s.glass.root)?;
                    let at = match &p.what {
                        What::Menu(_) => (p.from.x, p.from.y),
                        What::Start => (r.cx(), if bottom { r.bottom() } else { r.y }),
                        _ if anchor == (0.5, 0.5) => (r.cx(), r.cy()),
                        _ => (p.from.cx(), if bottom { r.bottom() } else { r.y }),
                    };
                    let time = if p.what == What::Switcher { motion.popover().mul_f32(0.6) } else { motion.popover() };
                    if matches!(p.what, What::Windows(_)) {
                        s.glass.show()?;
                        self.previews.arrive(&s, motion, bottom, self.scale);
                    } else {
                        s.glass.pop_in((at.0 * self.scale, at.1 * self.scale), time)?;
                    }
                    *slot = Some(s);
                }
                (Some(_), None) => {
                    let s = slot.take().unwrap();
                    s.glass.pop_out(motion.popover().mul_f32(0.8))?;
                    self.leaving.push((s, None));
                }
                (None, None) => {}
            }
        }
        self.haul(st, motion, shown.cargo.as_ref(), dirty)?;
        if self.cargo.is_none() {
            self.pictures(motion);
        }
        let delay = if first || shown.held.is_some() { Duration::ZERO } else { motion.popover() };
        self.mask(st, delay.max(entrance));
        Ok(())
    }

    /// The picture of a carried window, if any of it is on this screen.
    fn card(&self, c: &Cargo) -> Option<Rect> {
        let (x, y) = self.point(c.at.0 - self.m.x, c.at.1 - self.m.y);
        let (w, h) = views::widgets::PREVIEW;
        let r = rect(x - c.grip.0, y - c.grip.1, w, h);
        (r.right() > 0.0 && r.x < self.ctx.w && r.bottom() > 0.0 && r.y < self.ctx.h).then_some(r)
    }
    pub fn concerns(&self, c: &Cargo) -> bool {
        c.to.is_some_and(|l| l.monitor == self.m.id) || self.card(c).is_some()
    }
    /// The pointer moves with a window, or without one again. Screens next to each other each show
    /// their part of the picture.
    pub fn haul(&mut self, st: &State, motion: Motion, cargo: Option<&Cargo>, dirty: u32) -> Result<()> {
        if cargo.is_none() && self.cargo.is_none() && self.target.is_none() {
            return Ok(());
        }
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let size = (self.m.w as f32, self.m.h as f32);
        let card = cargo.and_then(|c| Some((What::Carried(c.win.hwnd), self.card(c)?)));
        match (self.cargo.as_mut(), &card) {
            (Some(s), Some((what, r))) => s.update(&cx, what, *r, dirty, None)?,
            (None, Some((what, r))) => {
                // At once: it takes the place of what the pointer was on.
                let s = Surface::new(&cx, &self.style, size, what, *r, (0.0, 0.0))?;
                self.panels.Children()?.InsertAtTop(&s.glass.root)?;
                s.glass.show()?;
                self.cargo = Some(s);
            }
            (Some(_), None) => {
                let s = self.cargo.take().unwrap();
                s.glass.pop_out(motion.popover())?;
                self.leaving.push((s, None));
                self.thumbs.clear();
            }
            (None, None) => {}
        }
        if self.cargo.is_some() {
            self.thumbs_at = None;
            let list = self.wanted_pictures();
            self.thumbs.frame(&list);
        }

        let k = self.scale;
        let to = cargo.and_then(|c| c.to).filter(|l| l.monitor == self.m.id).map(|l| l.seen.offset(-self.m.x as f32, -self.m.y as f32).inset(3.0 * k, 3.0 * k));
        match (to, &self.target) {
            (Some(to), t) => {
                if t.is_none() {
                    let accent = st.pal.accent;
                    let f = [Frame::new(&self.gfx, size, (2.0 * k).round(), accent)?, Frame::new(&self.gfx, size, 0.0, accent.alpha(0.12))?];
                    for f in &f {
                        self.panels.Children()?.InsertAtBottom(&f.visual)?;
                    }
                    self.target = Some(f);
                }
                for f in self.target.iter().flatten() {
                    // It opens out of the picture.
                    if let (None, Some((_, r))) = (f.at(), &card) {
                        f.go(px(*r, k), 15.0 * k, None, motion.popover())?;
                    }
                    f.go(to, 11.0 * k, motion.follow(), motion.popover())?;
                }
            }
            (None, Some(t)) => {
                for f in t {
                    f.hide(motion.popover())?;
                }
            }
            (None, None) => {}
        }
        Ok(())
    }
    /// The open popover and what is between it and the edge, on the desktop.
    pub fn nest(&self, st: &State) -> Option<Rect> {
        let r = self.pop.as_ref()?.rect;
        let (dx, dy) = self.page_offset(Slot::Pop);
        let r = r.offset(dx, dy);
        let r = if st.cfg.bar.edge == Edge::Bottom { rect(r.x, r.y, r.w, self.ctx.h - r.y) } else { rect(r.x, 0.0, r.w, r.bottom()) };
        Some(px(r, self.scale).offset(self.m.x as f32, self.m.y as f32))
    }
    /// Live pictures of windows belong to the compositor, not to our glass, so they are placed by hand.
    fn pictures(&mut self, motion: Motion) {
        if self.previews.moving() || self.pop.as_ref().is_some_and(|s| matches!(s.what, What::Windows(_))) {
            self.thumbs_at = None;
            if !self.previews.moving() {
                self.preview_frame(Instant::now());
            }
            return;
        }
        let list = self.wanted_pictures();
        if list.is_empty() {
            self.thumbs.clear();
            self.thumbs_at = None;
        } else if self.thumbs.count() > 0 {
            // A switcher page or filter changed. Never leave the previous
            // page's picture above the title of a different window.
            self.thumbs_at = None;
            self.thumbs.frame(&list);
        } else if self.thumbs_at.is_none() {
            self.thumbs_at = Some(Instant::now() + if self.sheet.is_some() { motion.content_out() / 2 } else { motion.popover() });
        }
    }
    fn wanted_pictures(&self) -> Vec<(isize, Rect, u8)> {
        let k = self.scale;
        [&self.sheet, &self.pop, &self.cargo].into_iter().flatten().flat_map(|s| s.page.out.thumbs.iter().map(move |(h, r)| (*h, px(r.offset(s.rect.x, s.rect.y), k), 255))).collect()
    }

    pub fn in_motion(&self) -> bool {
        self.carriers.iter().any(|(_, _, slide)| slide.is_some_and(|s| matches!(s.phase, Phase::Showing | Phase::Hiding)))
    }

    // Only the Windows 10 blur masks need sampling. Text, icons and tint stay
    // on the compositor. Keep all other pixels, including module gaps, clear.
    fn wants_frost(&self, bar: &Bar) -> bool {
        self.use_frost && self.bar.iter().any(|(i, s)| matches!(s.what, What::Island(_)) && bar.blur_for(*i) > 0)
    }
    fn moving_glass(&mut self, bar: &Bar, now: Instant) {
        // A delayed module keeps its own slot even with zero opacity.
        // Otherwise the centre's HWND jumps to the left on the first side frame.
        let moving = self.in_motion();
        let mut boxes = [(0, 0, 0, 0, 0); Island::ALL.len()];
        let mut alpha = [0; Island::ALL.len()];
        let mut count = 0;
        for (i, s) in self.bar.iter().take(boxes.len()) {
            if !matches!(s.what, What::Island(_)) {
                continue;
            }
            let slide = self.carriers.iter().find(|c| c.0 == *i).and_then(|c| c.2);
            let visible = self.side.shows(*i) && !self.previewing(*i);
            let pose = slide.map_or(if visible { Pose::REST } else { Pose::HIDDEN }, |s| s.sample(now));
            let strength = crate::frost::strength(bar.blur_for(*i));
            if strength == 0 {
                continue;
            }
            let amount = (f32::from(strength) * pose.opacity).round() as u8;
            if amount == 0 && !moving {
                continue;
            }
            let shape = s.glass.shape(now);
            let r = pose.bounds(shape.rect, s.glass.anchor());
            let radius = shape.radius.max(0.0).min(shape.rect.h * 0.5) * pose.sx.min(pose.sy);
            let shape = ((r.x.round() as i32).max(0), (r.y.round() as i32).max(0), (r.right().round() as i32).min(self.m.w), (r.bottom().round() as i32).min(self.m.h), radius.round() as i32);
            if amount != 0 && shape.0 < shape.2 && shape.1 < shape.3 {
                boxes[count] = shape;
                alpha[count] = amount;
            }
            count += 1;
        }
        self.frost.frame(self.show, (self.m.x, self.m.y), &boxes[..count], &alpha[..count]);
    }

    // The carrier scales the module, while a layout spring can move or
    // resize its own glass at the same time (a pin was added, for instance).
    fn moving_layout(&self, now: Instant) -> bool {
        self.bar.iter().any(|(i, s)| self.side.shows(*i) && matches!(s.what, What::Island(_)) && !s.glass.settled(now))
    }

    fn input_pose(&self, i: Island, now: Instant) -> Pose {
        self.carriers.iter().find(|c| c.0 == i).and_then(|c| c.2).map_or(Pose::REST, |s| s.sample(now))
    }

    fn surface_pose(&self, what: &What, now: Instant) -> Pose {
        match what {
            What::Island(i) => self.input_pose(*i, now),
            What::Windows(_) => self.previews.input_pose(self.scale),
            _ => Pose::REST,
        }
    }

    pub fn preview_offset(&self) -> Option<(f32, f32)> {
        self.previews.hit_offset(self.scale)
    }

    pub fn page_offset(&self, slot: Slot) -> (f32, f32) {
        if slot != Slot::Pop {
            return (0., 0.);
        }
        let p = self.previews.input_pose(self.scale);
        (p.x / self.scale, p.y / self.scale)
    }

    fn mask(&mut self, st: &State, delay: Duration) {
        let now = Instant::now();
        self.resizing = self.moving_layout(now);
        self.mask_at(&st.cfg.bar, now, Some(delay));
        self.panel_masks(st, delay);
    }

    // Menus have independent lifetimes. An island sliding away must never
    // recycle a live menu's HWND or leave a rectangle after a menu closes.
    fn panel_masks(&mut self, st: &State, delay: Duration) {
        let alpha = crate::frost::strength(crate::material::finish(st, None).blur);
        if alpha == 0 || smooth_platform::util::win11() {
            self.menu_frost.disable();
            return;
        }
        let mut shapes = [(0, 0, 0, 0, 0); 4];
        let mut n = 0;
        for s in self.bar.iter().filter(|(i, _)| self.side.shows(*i)).map(|(_, s)| s).chain([&self.pop, &self.sheet, &self.menu].into_iter().flatten()) {
            if matches!(s.what, What::Island(_) | What::Carried(_) | What::Tip(_)) || n == shapes.len() {
                continue;
            }
            let target = s.glass.target();
            let r = target.rect;
            let shape = (r.x.round() as i32, r.y.round() as i32, r.right().round() as i32, r.bottom().round() as i32, target.radius.round() as i32);
            if shape.0 >= 0 && shape.1 >= 0 && shape.2 <= self.m.w && shape.3 <= self.m.h && shape.2 > shape.0 && shape.3 > shape.1 {
                shapes[n] = shape;
                n += 1;
            }
        }
        self.menu_frost.update(self.show, (self.m.x, self.m.y), &shapes[..n], &[alpha; 4][..n], delay);
    }

    /// During motion, the blur is driven by moving_glass. Only update the
    /// rounded input region here. Reuse its buffers and skip identical frames.
    fn mask_at(&mut self, bar: &Bar, now: Instant, delay: Option<Duration>) {
        let k = self.scale;
        let mut v = std::mem::take(&mut self.input_scratch);
        v.clear();
        let mut frost = [(0, 0, 0, 0, 0); Island::ALL.len()];
        let mut levels = [0; Island::ALL.len()];
        let mut count = 0;
        let wants_frost = self.wants_frost(bar);
        let blur = delay.is_some() && wants_frost && self.side != Side::Gone && !self.in_motion() && !self.resizing;
        if self.side.takes_edge(bar.hide, self.kept_off) {
            // A thread at the edge brings the bar back.
            let strip = (2.0 * k).round().max(2.0) as i32;
            let y = if bar.edge == Edge::Bottom { self.m.h - strip } else { 0 };
            v.push((0, y, self.m.w, y + strip, 0));
        }
        for s in self.bar.iter().filter(|b| self.side.shows(b.0) && !self.previewing(b.0)).map(|b| &b.1).chain([&self.pop, &self.sheet, &self.menu].into_iter().flatten()) {
            let pose = self.surface_pose(&s.what, now);
            if !pose.accepts_input() {
                continue;
            }
            let island = matches!(s.what, What::Island(_));
            if pose == Pose::REST && island && s.glass.settled(now) {
                if let Some(extra) = to_the_edge(bar, self.ctx.strip, self.ctx.h, s.rect) {
                    let r = px(extra, k);
                    v.push((r.x as i32, r.y as i32, r.right() as i32, r.bottom() as i32, 0));
                }
            }
            let current = if island { s.glass.shape(now) } else { s.glass.target() };
            let r = pose.bounds(current.rect, s.glass.anchor());
            let radius = current.radius.max(0.0).min(current.rect.h * 0.5) * pose.sx.min(pose.sy);
            let shape = (r.x.round() as i32, r.y.round() as i32, r.right().round() as i32, r.bottom().round() as i32, radius.round() as i32);
            if shape.0 >= self.m.w || shape.1 >= self.m.h || shape.2 <= 0 || shape.3 <= 0 {
                continue;
            }
            v.push(shape);
            // Only a resting island gets desktop glass. A panel that grows
            // from a bar slot must be excluded just like a floating panel.
            if blur && shape.2 > shape.0 && shape.3 > shape.1 {
                if let What::Island(i) = s.what {
                    let strength = crate::frost::strength(bar.blur_for(i));
                    if strength > 0 && count < frost.len() {
                        frost[count] = shape;
                        levels[count] = strength;
                        count += 1;
                    }
                }
            }
        }
        if let Some(delay) = delay.filter(|_| !wants_frost || !self.in_motion() && !self.resizing) {
            if !wants_frost {
                self.frost.disable();
            } else {
                self.frost.update(self.show, (self.m.x, self.m.y), &frost[..count], &levels[..count], delay);
            }
        }
        if v == self.region || win::region(self.input, &v) {
            std::mem::swap(&mut self.region, &mut v);
            self.input_at = now;
        } else {
            // The old region may still intercept clicks over an invisible
            // control. Stop accepting input immediately and restore Explorer.
            self.lost_input = true;
            win::visible(self.input, false);
        }
        self.input_scratch = v;
    }

    /// The places whose list changed under its chrome since anyone asked.
    pub fn swapped(&mut self) -> Vec<Slot> {
        let mut out = vec![];
        for (i, s) in &mut self.bar {
            if std::mem::take(&mut s.swapped) {
                out.push(Slot::Bar(*i));
            }
        }
        for (slot, s) in [(Slot::Pop, &mut self.pop), (Slot::Sheet, &mut self.sheet), (Slot::Menu, &mut self.menu)] {
            if let Some(s) = s {
                if std::mem::take(&mut s.swapped) {
                    out.push(slot);
                }
            }
        }
        for s in [&mut self.tip, &mut self.cargo].into_iter().flatten() {
            s.swapped = false;
        }
        out
    }
    pub fn surface(&self, s: Slot) -> Option<&Surface> {
        match s {
            Slot::Menu => self.menu.as_ref(),
            Slot::Sheet => self.sheet.as_ref(),
            Slot::Pop => self.pop.as_ref(),
            Slot::Bar(i) => self.bar.iter().find(|b| b.0 == i).map(|b| &b.1),
        }
    }
    /// Do something to a surface that may paint.
    pub fn with<R>(&mut self, st: &State, motion: Motion, s: Slot, f: impl FnOnce(&Cx, &mut Surface) -> R) -> Option<R> {
        let cx = Cx { gfx: &self.gfx, st, motion, ctx: self.ctx, scale: self.scale, lens: &self.lens };
        let surface = match s {
            Slot::Menu => self.menu.as_mut(),
            Slot::Sheet => self.sheet.as_mut(),
            Slot::Pop => self.pop.as_mut(),
            Slot::Bar(i) => self.bar.iter_mut().find(|b| b.0 == i).map(|b| &mut b.1),
        }?;
        Some(f(&cx, surface))
    }
    /// What is at a point, from the top layer down.
    pub fn hit(&self, st: &State, x: f32, y: f32) -> Option<(Slot, Option<Place>)> {
        // Popups, an expanded group, then resting groups. Keep pointer moves allocation-free.
        let groups = [false, true].into_iter().flat_map(|resting| {
            self.bar.iter().filter(move |(kind, surface)| self.side.shows(*kind) && !self.previewing(*kind) && matches!(surface.what, What::Island(_)) == resting).map(|(kind, _)| Slot::Bar(*kind))
        });
        [Slot::Menu, Slot::Sheet, Slot::Pop].into_iter().chain(groups).find_map(|s| {
            let f = self.surface(s)?;
            let below = || {
                if !matches!(f.what, What::Island(_)) {
                    return None;
                }
                to_the_edge(&st.cfg.bar, self.ctx.strip, self.ctx.h, f.rect)?.contains(x, y).then_some((x - f.rect.x, f.rect.h / 2.0))
            };
            let pose = self.surface_pose(&f.what, self.input_at);
            if !pose.accepts_input() {
                return None;
            }
            if matches!(f.what, What::Island(Island::Apps)) && !f.glass.settled(self.input_at) && f.page.held.is_none() {
                let painted = f.glass.shape(self.input_at).rect;
                let anchor = f.glass.anchor();
                let scale = self.scale;
                let (local, _) = pose.local(painted, anchor, (x * scale, y * scale), (painted.w, painted.h))?;
                let lx = (local + (px(f.rect, scale).w - painted.w) * anchor.0) / scale;
                return Some((s, f.page.moving_slot(lx, scale, st.cfg.bar.slot_width(), self.input_at)));
            }
            let (lx, ly) = if matches!(f.what, What::Island(_)) && (pose != Pose::REST || !f.glass.settled(self.input_at)) {
                let painted = f.glass.shape(self.input_at).rect;
                pose.pinned_local(painted, px(f.rect, self.scale), f.glass.anchor(), (x * self.scale, y * self.scale), (f.rect.w, f.rect.h))?
            } else {
                f.local(x - pose.x / self.scale, y - pose.y / self.scale).or_else(below)?
            };
            // The visual has rounded padding. Vertically project that padding
            // onto the button row as well, so the bottom few pixels never go dead.
            let place = f.page.hit(lx, ly).or_else(|| {
                if matches!(f.what, What::Island(Island::Apps)) {
                    // Share each gap at its midpoint without stretching the icon, focus ring or tooltip.
                    f.page.out.spots.iter().enumerate().min_by(|(_, a), (_, b)| (lx - a.r.cx()).abs().total_cmp(&(lx - b.r.cx()).abs())).map(|(i, _)| Place::Chrome(i))
                } else if matches!(f.what, What::Island(Island::Status)) {
                    f.page.hit(lx, f.rect.h / 2.0)
                } else {
                    None
                }
            });
            Some((s, place))
        })
    }
    pub fn spot(&self, s: Slot, p: Place) -> Option<(&Spot, Rect)> {
        let f = self.surface(s)?;
        let (dx, dy) = self.page_offset(s);
        let spot = f.page.spot(p)?;
        let shift = spot.pic.as_deref().map_or(0.0, |id| f.page.sprite_shift(id, self.input_at) / self.scale);
        Some((spot, f.page.place(p)?.offset(f.rect.x + dx + shift, f.rect.y + dy)))
    }
    pub fn banner_fits_row(&self, st: &State) -> bool {
        let minimum = views::bar::MIN_BANNER;
        let items = self.bar.iter().map(|(i, surface)| (*i, surface.rect));
        layout::notice_lane(st, self.ctx, minimum, items).1 >= minimum
    }

    pub fn island(&self, i: Island) -> Option<Rect> {
        self.bar.iter().find(|b| b.0 == i).map(|b| b.1.rect)
    }

    fn lens_x(&self, x: f32) -> f32 {
        self.surface(Slot::Bar(Island::Apps)).map_or(x * self.scale, |s| s.page.sprite_x((x - s.rect.x) * self.scale))
    }

    /// The pointer is over the apps, at `x` in units of the interface, or no longer there.
    pub fn magnify(&self, x: Option<f32>, motion: Motion) {
        let _ = x.map_or(Ok(()), |x| self.lens.follow(self.lens_x(x))).and_then(|_| self.lens.strength(x.is_some() as u8 as f32, motion.popover()));
    }
    pub fn lens_to(&self, x: f32) {
        let _ = self.lens.follow(self.lens_x(x));
    }

    pub fn levels(&self, v: &[f32; 5], time: Duration) {
        for (_, s) in &self.bar {
            s.page.levels(v, time);
        }
    }
    pub fn has_wave(&self) -> bool {
        self.bar.iter().any(|b| self.side.shows(b.0) && b.1.page.has_wave())
    }

    /// Each carrier owns its compositor animations. No frame-by-frame layout or
    /// change to the work area is necessary while the bar is in flight.
    fn carry(&mut self, st: &State, motion: Motion, which: impl Fn(Island) -> Option<bool>) -> Duration {
        let now = Instant::now();
        self.clips.invalidate();
        let mut longest = Duration::ZERO;
        let (height, gap) = layout::bar_metrics(st, self.ctx);
        let direction = Slide::offset(st.cfg.bar.edge, ((height + gap) * self.scale).ceil(), 0.0);
        let transition = |i, enter| {
            let m = st.cfg.bar.movement(i);
            if enter {
                m.show
            } else {
                m.hide
            }
        };
        let mut list: Vec<_> = self.bar.iter().filter_map(|(i, surface)| Some((*i, surface, which(*i)?))).collect();
        list.sort_by(|a, b| a.1.rect.x.total_cmp(&b.1.rect.x));
        let centre = list.iter().any(|&(i, _, on)| on && i == Island::Apps);
        for (rank, &(i, s, on)) in list.iter().enumerate() {
            let Some((_, c, previous)) = self.carriers.iter_mut().find(|p| p.0 == i) else { continue };
            let t = transition(i, on);
            let interrupt = previous.is_some_and(|p| p.running(now));
            let order = if on { rank } else { list.len() - 1 - rank };
            let (duration, delay) = timing(motion, t, order, interrupt, on && centre && i != Island::Apps);
            // Under a single Dock transform, every position scales about the
            // same screen centre. With mixed effects each module keeps its lane.
            let together = t.effect == Entrance::Dock && list.len() == self.bar.len() && list.iter().all(|(item, _, show)| *show == on && transition(*item, on) == t);
            let x = if together { (self.ctx.w * 0.5 - s.rect.cx()) * 0.08 * self.scale } else { 0.0 };
            let mut slide = Slide::new(*previous, now, on, duration, Pose::hidden(t.effect, x, direction));
            slide.start += delay;
            slide.curve = t.curve;
            let blur = if t.effect == Entrance::Glass && !st.strong_contrast() && matches!(s.what, What::Island(_)) { 4.0 * self.scale } else { 0.0 };
            let _ = s.glass.transition_blur(blur, on, slide.time, delay, interrupt, slide.curve.controls());
            if slide.play(&c.visual, delay, interrupt).is_err() {
                let _ = Slide::stop(&c.visual, slide.to.opacity);
                let _ = s.glass.defocus(0.0, true, Duration::ZERO, Duration::ZERO);
                slide.time = Duration::ZERO;
                slide.start = now;
                slide.advance(now);
            }
            longest = longest.max(slide.start + slide.time - now);
            *previous = Some(slide);
        }
        longest
    }

    pub fn preview(&mut self, st: &State, motion: Motion) -> Option<Duration> {
        if self.side != Side::Here || self.demo.is_some() || motion.reduced {
            return None;
        }
        let target = st.motion_module;
        let matches = |i| target.is_none_or(|t| t == i);
        if !self.bar.iter().any(|b| st.preview_motion_for(b.0)) {
            return None;
        }
        self.demo = Some(target);
        let time = self.carry(st, motion, |i| matches(i).then_some(false));
        self.mask(st, Duration::ZERO);
        Some(time + Duration::from_millis(140))
    }

    pub fn finish_preview(&mut self, st: &State, motion: Motion) {
        let Some(target) = self.demo.take() else { return };
        let side = self.side;
        let time = self.carry(st, motion, |i| (side.shows(i) && target.is_none_or(|t| t == i)).then_some(true));
        self.mask(st, time);
    }

    fn previewing(&self, i: Island) -> bool {
        self.demo.is_some_and(|target| target.is_none_or(|t| t == i))
    }

    pub fn hiding(&self, now: Instant) -> bool {
        self.carriers.iter().any(|(_, _, slide)| slide.is_some_and(|s| s.phase == Phase::Hiding && s.running(now)))
    }

    /// Step aside, or come back.
    pub fn step_aside(&mut self, st: &State, motion: Motion, side: Side) {
        let was = std::mem::replace(&mut self.side, side);
        if was == side {
            return;
        }

        if side.shows(Island::Pill) {
            let alone = side == Side::Pill;
            self.unseen |= !was.shows(Island::Pill) && self.alone != alone;
            self.alone = alone;
        }
        let demo = self.demo.take();
        if side != Side::Gone {
            self.cue = None;
            let _ = self.indicator.hide(Duration::ZERO);
        }
        let time = self.carry(st, motion, |i| {
            let visible = was.shows(i) && !demo.is_some_and(|t| t.is_none_or(|v| v == i));
            Some(side.shows(i)).filter(|on| *on != visible)
        });
        if side == Side::Gone {
            // Gone from the screen altogether, so the system can hand it to the video or the game.
            // Other modules may already be hiding, for example when a
            // notification ends while the side groups are still moving.
            self.hide_at = Some(self.carriers.iter().filter_map(|c| c.2).filter(|s| s.phase == Phase::Hiding).map(|s| s.start + s.time).max().unwrap_or_else(Instant::now));
            if side.takes_edge(st.cfg.bar.hide, self.kept_off) {
                win::raise(self.input);
            }
        } else if was == Side::Gone {
            self.wake();
        }
        self.mask(st, time);
    }

    /// The handle is paint only. The underlying application still owns the
    /// pointer, including both bottom corners and video seek gestures.
    pub fn handle(&mut self, st: &State, motion: Motion, allowed: bool) {
        self.cue_time = motion.content_out();
        let show = allowed && st.cfg.bar.edge_indicator && self.side == Side::Gone;
        if !show {
            if self.cue.take().is_some() {
                let _ = self.indicator.hide(Duration::ZERO);
                if self.side == Side::Gone && self.hide_at.is_none() {
                    win::visible(self.show, false);
                }
            }
            return;
        }
        let k = self.scale;
        let (w, h) = ((72.0 * k).round().min(self.m.w as f32 * 0.35), (3.0 * k).round().max(2.0));
        let y = if st.cfg.bar.edge == Edge::Bottom { self.m.h as f32 - (4.0 * k).round() - h } else { (4.0 * k).round() };
        self.cue = Some(smooth_core::rect(((self.m.w as f32 - w) * 0.5).round(), y, w, h));
        if self.hide_at.is_none() && self.indicator.at().is_none() {
            self.display_handle(motion.content_out());
        }
    }

    fn display_handle(&self, time: Duration) {
        if let Some(r) = self.cue {
            let _ = self.indicator.go(r, r.h * 0.5, None, time);
            win::visible(self.show, true);
            win::raise(self.show);
        }
    }

    pub fn handle_visible(&self) -> bool {
        self.indicator.at().is_some()
    }

    fn wake(&mut self) {
        self.hide_at = None;
        win::visible(self.show, true);
        win::raise(self.show);
        win::raise(self.input);
    }
    /// Leave the edge to what is full screen: neither the pointer nor clicks end up with us there.
    pub fn keep_off(&mut self, st: &State, on: bool) {
        if std::mem::replace(&mut self.kept_off, on) != on {
            self.mask(st, Duration::ZERO);
        }
    }
    /// The pointer touches the edge where the bar is hidden: answer at once.
    pub fn touched(&mut self, st: &State, motion: Motion, x: f32) {
        let time = motion.bloom();
        if st.cfg.bar.hide != Hide::Never || time.is_zero() || self.side == Side::Here {
            return;
        }
        if self.side == Side::Gone {
            self.wake();
            self.hide_at = Some(Instant::now() + time);
        }
        let _ = self.touch.at(x * self.scale, if st.cfg.bar.edge == Edge::Bottom { self.m.h as f32 } else { 0.0 }, time);
    }

    /// Would something of this size show here, with the pointer there on the desktop?
    pub fn touches(&self, (w, h): (f32, f32), at: (i32, i32)) -> bool {
        // As it leans, it takes a little more.
        let (x, y, r) = (at.0 - self.m.x, at.1 - self.m.y, (w.max(h) * self.scale) as i32 + 40);
        x > -r && x < self.m.w + r && y > -r && y < self.m.h + r
    }
    // A single, cached sprite follows the captured pointer. It never takes
    // input or creates a native window, and never reads the desktop.
    pub fn drag_icon(&mut self, st: &State, motion: Motion, id: &str, start: bool, at: (i32, i32)) -> Result<()> {
        use smooth_compose::glass::{fade, zoom};
        use windows_numerics::Vector3;
        let size = if start { 48. } else { 30. };
        let k = self.scale;
        let half = (size * k * 0.5).round();
        if self.tile_ghost.is_none() {
            let root = self.gfx.compositor.CreateContainerVisual()?;
            let layer = self.gfx.layer()?;
            layer.paint(size, size, k, |p| {
                let r = p.area().inset(2., 2.);
                let info = if start { None } else { st.background.iter().find(|i| i.layout_key() == id) };
                let app = info.and_then(|i| i.app.as_deref()).unwrap_or(id);
                if let Some(bitmap) = st.lookup_icon(app, |_| {}) {
                    p.image_fit(&bitmap, r, 1.);
                } else if info.is_some_and(|i| crate::win10::bluetooth_icon(&i.name)) {
                    p.icon(crate::ui::g::BLUETOOTH, r, r.w * 0.9, st.pal.text);
                } else {
                    crate::ui::draw_sprite(p, &st.pal, &crate::ui::Drawn::Window, r);
                }
            })?;
            root.Children()?.InsertAtTop(&layer.visual)?;
            root.SetCenterPoint(Vector3 { X: half, Y: half, Z: 0. })?;
            let time = motion.content_in().min(Duration::from_millis(115));
            fade(&root, Some(0.35), 0.94, time, Duration::ZERO)?;
            zoom(&root, Some(0.82), 1., time)?;
            self.panels.Children()?.InsertAtTop(&root)?;
            self.tile_ghost = Some(root);
        }
        self.tile_ghost.as_ref().unwrap().SetOffset(Vector3 { X: (at.0 - self.m.x) as f32 - half, Y: (at.1 - self.m.y) as f32 - half - (5. * k).round(), Z: 0. })
    }

    pub fn release_icon(&mut self, motion: Motion) {
        let Some(v) = self.tile_ghost.take() else { return };
        let time = motion.content_in().min(Duration::from_millis(95));
        if time.is_zero() {
            let _ = self.panels.Children().and_then(|c| c.Remove(&v));
            return;
        }
        let _ = smooth_compose::glass::fade(&v, None, 0., time, Duration::ZERO);
        let _ = smooth_compose::glass::zoom(&v, None, 0.82, time);
        self.fading_drags.push((v, Instant::now() + time));
    }

    /// Something of the stash hangs on the pointer. Screens next to each other show their part of it.
    pub fn hold(&mut self, motion: Motion, b: &Bitmap, size: (f32, f32), at: (i32, i32), lean: f32) -> Result<()> {
        let k = self.scale;
        if self.held.is_none() {
            if !self.touches(size, at) {
                return Ok(());
            }
            let (w, h) = ((size.0 * k).round(), (size.1 * k).round());
            // By its lower part, so that the place it goes to can be seen.
            let v = Held::new(&self.gfx, b, (w, h), (w / 2.0, h * 0.86), k, motion.follow())?;
            self.panels.Children()?.InsertAtTop(&v.root)?;
            self.held = Some(v);
            // Over windows that stay on top as well.
            self.raise();
        }
        let v = self.held.as_ref().unwrap();
        v.at((at.0 - self.m.x) as f32, (at.1 - self.m.y) as f32)?;
        v.lean(lean, motion.swing())
    }
    /// The button is up. What was held goes into the program below, or is gone at once.
    pub fn let_go(&mut self, motion: Motion, gently: bool) {
        let Some(v) = self.held.take() else { return };
        let time = if gently { motion.popover() } else { Duration::ZERO };
        if !time.is_zero() {
            let _ = v.leave(motion.retreat(), time);
        }
        self.fading_drags.push((v.root, Instant::now() + time));
    }
    pub fn end_flight(&mut self) -> bool {
        let Some(v) = self.shot_flight.take() else { return false };
        let _ = self.panels.Children().and_then(|c| c.Remove(&v));
        true
    }
    /// The picture of a screenshot flies from the pointer into the pill. Says when it is there; `None`
    /// if it cannot go.
    pub fn fly(&mut self, st: &State, motion: Motion, f: &Flight) -> Option<Duration> {
        if st.pill(self.m.id) != Pill::Shot {
            return None;
        }
        let (b, at) = (&f.picture, f.at);
        let time = motion.flight();
        let k = self.scale;
        let pill = self.surface(Slot::Bar(Island::Pill)).filter(|s| !time.is_zero() && self.side.shows(Island::Pill) && matches!(s.what, What::Island(_)))?.rect;
        let to = px(views::bar::shot_place(st)?.offset(pill.x, pill.y), k);
        // As large as the pointer can hold, and all of it on the screen.
        let w = (f.width * k).min(self.m.w as f32 / 3.0);
        let h = w * to.h / to.w;
        let on = |at: i32, size: f32, all: i32| (at as f32 - size / 2.0).clamp(12.0 * k, (all as f32 - size - 12.0 * k).max(12.0 * k));
        let from = rect(on(at.0 - self.m.x, w, self.m.w), on(at.1 - self.m.y, h, self.m.h), w, h);
        let v = smooth_compose::play::fly(&self.gfx, b, k, from, to, views::bar::SHOT_ROUND * k, f.fresh, time).ok()?;
        self.panels.Children().and_then(|c| c.InsertAtTop(&v)).ok()?;
        self.shot_flight = Some(v);
        Some(time)
    }
    /// Something has landed in an island: it gives way for a moment.
    pub fn land(&self, i: Island, motion: Motion) {
        if let Some(s) = self.surface(Slot::Bar(i)).filter(|_| !motion.reduced && self.side.shows(i)) {
            let _ = s.glass.press(true, None).and_then(|_| s.glass.press(false, motion.bounce()));
        }
    }
    /// For games: not even the thread at the edge stays.
    pub fn lost_input(&self) -> bool {
        self.lost_input
    }
    pub fn vanish(&self, gone: bool) {
        win::visible(self.input, !gone && !self.lost_input);
    }

    /// Finish what was scheduled. Returns when to look again.
    pub fn tick(&mut self, now: Instant, bar: &Bar) -> Option<Instant> {
        let mut next: Option<Instant> = None;
        let mut soon = |t: Option<Instant>| {
            if let Some(t) = t {
                next = Some(next.map_or(t, |n| n.min(t)));
            }
        };
        for s in self.bar.iter_mut().map(|b| &mut b.1).chain([&mut self.pop, &mut self.sheet, &mut self.menu, &mut self.tip, &mut self.cargo].into_iter().flatten()) {
            soon(s.tick(now));
        }
        self.leaving.retain_mut(|(s, c)| {
            let t = s.tick(now);
            soon(t);
            // A surface on its way out lives until its glass is hidden.
            let keep = s.glass.leaving();
            if !keep {
                let _ = match c {
                    Some(c) => self.bars.Children().and_then(|k| k.Remove(&c.visual)),
                    None => self.panels.Children().and_then(|k| k.Remove(&s.glass.root)),
                };
            }
            keep
        });
        let mut moved_preview = false;
        if self.previews.moving() {
            let previous = self.preview_offset();
            soon(self.preview_frame(now));
            let offset = self.preview_offset();
            moved_preview = previous != offset;
            if moved_preview {
                crate::uia::preview_at(self.input, offset);
            }
        }
        if self.thumbs_at.is_some_and(|t| now >= t) {
            self.thumbs_at = None;
            let list = self.wanted_pictures();
            self.thumbs.frame(&list);
        }
        soon(self.thumbs_at);
        let moving_shape = self.resizing;
        let animate_glass = (moving_shape || self.in_motion()) && self.wants_frost(bar);
        let mut entering = false;
        let mut frame = None::<Instant>;
        let sample_at = air::next_sample(self.clips.due, now, self.period);
        let mut endpoint = false;
        for slide in self.carriers.iter_mut().filter_map(|(_, _, s)| s.as_mut()) {
            if !matches!(slide.phase, Phase::Showing | Phase::Hiding) {
                continue;
            }
            let showing = slide.phase == Phase::Showing;
            entering |= showing;
            if showing || animate_glass {
                if let Some(t) = slide.next_frame(now, sample_at) {
                    frame = Some(frame.map_or(t, |f| f.min(t)));
                } else {
                    endpoint = true;
                }
            }
            soon(slide.advance(now));
        }
        if moving_shape {
            self.resizing = self.moving_layout(now);
            if self.resizing {
                let deadline = sample_at;
                frame = Some(frame.map_or(deadline, |t| t.min(deadline)));
            } else {
                endpoint = true;
            }
        }
        let sample = self.clips.sample(now, frame, endpoint);
        if sample && animate_glass {
            self.moving_glass(bar, now);
        }
        if moved_preview || sample && (entering || moving_shape) {
            self.mask_at(bar, now, None);
        }
        soon(self.clips.due);
        soon(self.frost.tick(self.show, (self.m.x, self.m.y), now, self.period));
        soon(self.menu_frost.tick(self.show, (self.m.x, self.m.y), now, self.period));
        let panels = &self.panels;
        self.fading_drags.retain(|(v, t)| {
            if now >= *t {
                let _ = panels.Children().and_then(|c| c.Remove(v));
            }
            now < *t
        });
        soon(self.fading_drags.iter().map(|f| f.1).min());
        if self.hide_at.is_some_and(|t| now >= t) {
            self.hide_at = None;
            if self.cue.is_some() {
                self.display_handle(self.cue_time);
            } else {
                win::visible(self.show, false);
            }
        }
        soon(self.hide_at);
        next
    }
    pub fn raise(&self) {
        if self.side != Side::Gone || self.handle_visible() {
            win::raise(self.show);
            self.frost.raise(self.show);
            self.menu_frost.raise(self.show);
            win::raise(self.input);
        } else if !self.kept_off && !self.region.is_empty() {
            win::raise(self.input);
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        self.thumbs.clear();
        self.thumbs.trim();
        // Detach both visual trees before destroying the window they target.
        if let Some(target) = self._target.take() {
            let _ = target.SetRoot(None::<&Visual>);
        }
        self.strip = None;
        crate::uia::forget(self.input);
        crate::drop::refuse(self.input);
        self.frost = Default::default();
        self.menu_frost = Default::default();
        win::destroy(self.input);
        win::destroy(self.show);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smooth_core::config::Transition;
    #[test]
    fn overlay_does_not_claim_fullscreen_or_shorten_the_vertical_edge() {
        for (w, h) in [(2560, 1600), (1366, 768), (1080, 1920), (3840, 2160), (2, 480)] {
            assert_eq!(overlay_size(w, h), (w - 1, h));
        }
        assert_eq!(overlay_size(1, 1), (1, 1));
    }

    #[test]
    fn auto_hide_preserves_the_full_row_and_passes_through_the_edge() {
        for edge in Edge::ALL {
            let r = rect(110.0, if *edge == Edge::Bottom { 750.0 } else { 8.0 }, 170.0, views::bar::H);
            let fixed = Bar { edge: *edge, hide: Hide::Never, fit_taskbar: true, ..Default::default() };
            assert!(fit_taskbar(&fixed));
            assert!(to_the_edge(&fixed, Some(40.0), 800.0, r).is_some());
            let notice = r.offset(0., if *edge == Edge::Bottom { -56. } else { 56. });
            assert!(to_the_edge(&fixed, Some(40.0), 800.0, notice).is_none());
            assert!(to_the_edge(&fixed, None, 800.0, r).is_none());
            assert!(to_the_edge(&Bar::default(), None, 800.0, r).is_none());
            assert!(Side::Gone.takes_edge(fixed.hide, false));
            assert!(!Side::Gone.takes_edge(fixed.hide, true));
            for hide in [Hide::Covered, Hide::Always] {
                let bar = Bar { hide, ..fixed.clone() };
                let (scale, strip) = layout::fit_scale(1.5, fit_taskbar(&bar).then_some(32.0));
                assert_eq!((scale, strip), (1.5, None));
                assert!(to_the_edge(&bar, Some(40.0), 800.0, r).is_none());
                for side in [Side::Here, Side::Pill, Side::Panel, Side::Gone] {
                    assert!(!side.takes_edge(hide, false));
                }
            }
        }
    }

    #[test]
    fn timing_respects_direction_wave_order_and_motion_opt_out() {
        let w = Transition { effect: Entrance::Wave, duration_ms: 320, delay_ms: 50, ..Default::default() };
        let motion = Motion::default();
        let (duration, delay) = timing(motion, w, 2, false, false);
        assert!(duration.abs_diff(Duration::from_millis(320)) < Duration::from_micros(1));
        assert_eq!(delay, Duration::from_millis(120));
        assert_eq!(timing(motion, w, 3, true, false).1, Duration::ZERO);
        for effect in Entrance::ALL {
            let t = Transition { effect: *effect, ..w };
            assert_eq!(timing(Motion { reduced: true, ..motion }, t, 3, false, false), (Duration::ZERO, Duration::ZERO));
            if *effect == Entrance::Off {
                assert_eq!(timing(motion, t, 0, false, false), (Duration::ZERO, Duration::ZERO));
            }
        }
        let start = Instant::now();
        let mut hidden = Slide::new(None, start, false, duration, Pose::HIDDEN);
        hidden.start += delay;
        assert_eq!(hidden.sample(start + delay / 2).opacity, 1.0);
        let turn = Slide::new(Some(hidden), start + delay / 2, true, duration, Pose::HIDDEN);
        assert_eq!(turn.time, Duration::ZERO);
        assert_eq!(turn.to.opacity, 1.0);
    }

    #[test]
    fn slide_is_eased_on_either_edge_at_fractional_dpi() {
        let start = Instant::now();
        let full = Motion::default().popover();
        let hide = Slide::new(None, start, false, full, Pose::HIDDEN);
        let show = Slide::new(Some(hide), start + hide.time, true, full, Pose::HIDDEN);
        for k in [1.0, 1.25, 1.5, 2.0] {
            let distance = ((views::bar::H + layout::MARGIN) * k).ceil();
            assert_eq!(Slide::offset(Edge::Top, distance, hide.to.opacity), -distance);
            assert_eq!(Slide::offset(Edge::Bottom, distance, hide.to.opacity), distance);
            assert_eq!(Slide::offset(Edge::Bottom, distance, show.to.opacity), 0.0);
        }
        for i in 0..=16 {
            let t = full * i / 16;
            let fraction = i as f32 / 16.0;
            let f = fraction * fraction * (3.0 - 2.0 * fraction);
            assert!((hide.sample(hide.start + t).opacity - (1.0 - f)).abs() < 1e-5);
            assert!((show.sample(show.start + t).opacity - f).abs() < 1e-5);
        }
    }

    #[test]
    fn fast_reversals_keep_position_and_slide_speed() {
        let start = Instant::now();
        let time = Duration::from_millis(500);
        let leaving = Slide::new(None, start, false, time, Pose::HIDDEN);
        let turn = start + time / 2;
        let coming = Slide::new(Some(leaving), turn, true, time, Pose::HIDDEN);
        assert_eq!(coming.sample(turn).opacity, leaving.sample(turn).opacity);
        assert_eq!(coming.time, time / 2);
        let again = turn + time / 4;
        let leaving = Slide::new(Some(coming), again, false, time, Pose::HIDDEN);
        assert_eq!(leaving.sample(again).opacity, coming.sample(again).opacity);
        assert_eq!(leaving.time, time * 3 / 4);
        assert_eq!(leaving.sample(again + leaving.time).opacity, 0.0);
        let immediate = Slide::new(Some(Slide::new(None, start, false, time, Pose::HIDDEN)), start, true, time, Pose::HIDDEN);
        assert_eq!(immediate.time, Duration::ZERO);
        assert_eq!(immediate.sample(start).opacity, 1.0);
    }

    #[test]
    fn reduced_motion_also_stops_a_slide_in_progress() {
        let start = Instant::now();
        let full = Motion::default().popover();
        let reduced = Motion { reduced: true, ..Default::default() };
        let hide = Slide::new(None, start, false, full, Pose::HIDDEN);
        let now = start + full / 2;
        let show = Slide::new(Some(hide), now, true, reduced.popover(), Pose::HIDDEN);
        assert_eq!(show.time, Duration::ZERO);
        assert_eq!(show.sample(now).opacity, 1.0);
        assert_eq!(Slide::new(Some(show), now, false, reduced.popover(), Pose::HIDDEN).sample(now).opacity, 0.0);
    }

    #[test]
    fn floating_panels_leave_their_islands_in_place() {
        let look = smooth_platform::util::SystemLook::preview(true);
        let mut st = State::new(Default::default(), look);
        for floating in [false, true, false] {
            st.cfg.bar.floating_panels = floating;
            assert_eq!(grows_from(&st, &What::Home), (!floating).then_some(Island::Status));
            assert_eq!(grows_from(&st, &What::Start), (!floating).then_some(Island::Apps));
            for what in [What::Clips, What::Code, What::Shot, What::Update] {
                assert_eq!(grows_from(&st, &what), (!floating).then_some(Island::Pill));
            }
            assert_eq!(grows_from(&st, &What::Quick(Quick::Main)), (!floating).then_some(Island::Status));
            assert_eq!(grows_from(&st, &What::Widget(Island::Github)), None);
        }
    }
    #[test]
    fn the_bar_leaves_only_when_nobody_needs_it() {
        let away = Scene { away: true, ..Default::default() };
        assert_eq!(Side::of(Scene { news: true, middle: true, ..Default::default() }), Side::Here);
        assert_eq!(Side::of(away), Side::Gone);
        assert_eq!(Side::of(Scene { revealed: true, ..away }), Side::Here);
        assert_eq!(Side::of(Scene { used: true, news: true, ..away }), Side::Here);
        assert_eq!(Side::of(Scene { news: true, middle: true, ..away }), Side::Pill);
        assert_eq!(Side::of(Scene { middle: true, ..away }), Side::Panel);
        assert!(Side::Pill.shows(Island::Pill) && !Side::Pill.shows(Island::Apps));
    }
}
