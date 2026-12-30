//! The mouse and the keyboard.
use crate::acts::At;
use crate::app::{App, Tick};
use crate::overlay::{Cargo, Panel, Side, Slot};
use crate::start_groups::{Action as GroupAction, Editor as GroupEditor};
use crate::state::*;
use crate::surface::{Place, Poke};
use crate::ui::Role;
use crate::uia::Ask;
use crate::views::topic;
use crate::win::{self, Button, Ev, Modifiers};
use smooth_core::config::{Bar, Island, MiddleAction};
use smooth_core::edit::{Move, TextBox};
use smooth_core::i18n::tr;
use smooth_core::layout::{drop_index, move_item};
use smooth_core::{rect, Rect};
use smooth_platform::{audio, clipboard, keys, util, wins};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

fn copy_selection(field: Field, text: &mut TextBox, cut: bool, write: impl FnOnce(String) -> bool) {
    // Don't even produce a copy of a password. A failed cut keeps its selection.
    if field != Field::WifiPassword && text.anchor != text.caret && write(text.selected()) && cut {
        text.insert("");
    }
}

/// Preserve partial wheel deltas only within one continuous gesture.
#[derive(Default)]
pub struct WheelSteps {
    last: Option<(Instant, isize, Slot, u8)>,
    delta: i32,
}
impl WheelSteps {
    fn turn(&mut self, now: Instant, window: isize, slot: Slot, delta: i32, step: u8) -> i32 {
        if self.last.is_none_or(|(t, h, s, p)| (window, slot, step) != (h, s, p) || now.duration_since(t) > Duration::from_millis(300)) || self.delta.signum() != delta.signum() {
            self.delta = 0;
        }
        self.last = Some((now, window, slot, step));
        self.delta += delta;
        let ticks = self.delta / 120;
        self.delta %= 120;
        ticks * i32::from(step)
    }
}

fn app_middle(action: MiddleAction, id: String, targets: Arc<[WindowTarget]>) -> Act {
    let running = !targets.is_empty();
    match action {
        MiddleAction::NewWindow => Act::NewWindow(id),
        MiddleAction::Close if running => Act::CloseApp(id, targets),
        MiddleAction::Windows if running => Act::Windows(id),
        _ => Act::None,
    }
}
// Resolve the middle button at both ends of a gesture. A changed
// preference, application or window group invalidates the original press.
fn bind_middle(st: &State, monitor: isize, slot: Slot, button: Button, act: &mut Act) {
    if let (Button::Middle, Slot::Bar(Island::Apps), Act::App(id)) = (button, slot, &*act) {
        *act = app_middle(st.cfg.bar.middle_action(), id.clone(), st.window_targets(id, monitor));
    }
}
fn numbered_pin(key: VIRTUAL_KEY, mods: Modifiers, pins: &[String]) -> Option<&str> {
    if !mods.shortcut() || mods.shift || !(VK_1.0..=VK_9.0).contains(&key.0) {
        return None;
    }
    pins.get(usize::from(key.0 - VK_1.0)).map(String::as_str)
}

fn tray_gesture(act: Act, mods: Modifiers) -> Act {
    match act {
        Act::Background(id) if mods.shortcut() => Act::DoubleBackground(id),
        other => other,
    }
}

fn wheel_target(act: &Act) -> bool {
    matches!(act, Act::Toggle(What::Quick(Quick::Volume)) | Act::Slide(Slide::Volume))
}

#[derive(Clone, Copy)]
pub enum Reorder {
    Block(Island),
    Quick(smooth_core::quick_actions::Tile),
}
impl Reorder {
    fn page(self) -> Page {
        match self {
            Self::Block(_) => Page::Bar,
            Self::Quick(_) => Page::Home,
        }
    }
}

/// What the held mouse button is doing. Screens are given by their input window.
pub enum Grab {
    None,
    /// Pressed on a place; it counts when released on the same one.
    Press {
        win: isize,
        slot: Slot,
        place: Place,
        /// Do not complete a press on a different audio device.
        output: Option<String>,
        target: FocusTarget,
        results: Option<u64>,
        note: Option<(u32, i64, bool)>,
        button: Button,
        x: f32,
        y: f32,
        drag: Option<String>,
        take: Option<u64>,
    },
    /// The slider and its box, and whether it is one of the thick ones.
    Slide(Slide, Rect, bool),
    Text(Field, Slot),
    /// A list scrollbar and the grab point relative to the thumb.
    Scroll(isize, Slot, f32),
    /// Captured settings handle, independent of the actual desktop bar.
    Widget(isize, Reorder),
    Tile {
        win: isize,
        slot: Slot,
        key: String,
        start: bool,
        opened_tray: bool,
    },
    /// An app being moved along the bar.
    App(String, isize),
    Island(Island),
    /// A window hanging on the pointer by its picture.
    Window,
}

/// Content is refreshed between pointer down and up, and between keyboard
/// events. A position alone cannot identify its action, even on the same page.
#[derive(Debug)]
pub(crate) enum FocusTarget {
    Label(std::mem::Discriminant<Act>, String, String),
    Key(std::mem::Discriminant<Act>, String),
    Number(std::mem::Discriminant<Act>, u128),
    Panel(std::mem::Discriminant<Act>, What),
    Slider(Slide),
    Field(Field),
    Jump(String, std::sync::Arc<smooth_platform::jump::Entry>),
    End(std::sync::Arc<EndRequest>),
    CloseApp(String, Arc<[WindowTarget]>),
    Media(smooth_platform::media::Cmd),
    Quick(smooth_core::quick_actions::Edit),
    Vpn(Arc<smooth_platform::vpn::Profile>),
}
impl FocusTarget {
    fn key(act: &Act) -> Option<&str> {
        match act {
            Act::Win10Tray => Some(""),
            Act::Background(id)
            | Act::DoubleBackground(id)
            | Act::BackgroundMenu(id)
            | Act::PinBackground(id)
            | Act::SetTrayDouble(id, _)
            | Act::Promoted(id)
            | Act::App(id)
            | Act::Launch(id)
            | Act::Windows(id)
            | Act::Admin(id)
            | Act::NewWindow(id)
            | Act::Pin(id)
            | Act::Unpin(id)
            | Act::ChooseIcon(id)
            | Act::ResetIcon(id)
            | Act::HideApp(id)
            | Act::EndTask(id)
            | Act::Uninstall(id)
            | Act::Output(id)
            | Act::Agent(id) => Some(id),
            _ => None,
        }
    }
    fn number(act: &Act) -> Option<u128> {
        Some(match *act {
            Act::Window(h) | Act::CloseWindow(h) => (u128::from(h.pid) << 64) | u128::from(h.hwnd as u64),
            Act::NoteOpen(id, v) | Act::NoteDismiss(id, v) | Act::NoteRemove(id, v) | Act::MuteSender(id, v, _) => (u128::from(id) << 64) | u128::from(v as u64),
            Act::Paste(id) | Act::StashCopy(id) | Act::StashPin(id) | Act::StashDelete(id) => u128::from(id),
            Act::Plan(id) => id,
            _ => return None,
        })
    }
    pub(crate) fn new(act: &Act, label: &str, detail: &str) -> Self {
        let kind = std::mem::discriminant(act);
        match act {
            Act::Slide(slider) => Self::Slider(slider.clone()),
            Act::Field(field) => Self::Field(*field),
            Act::Jump(id, row) => Self::Jump(id.clone(), row.clone()),
            Act::ConfirmEnd(request) => Self::End(request.clone()),
            Act::CloseApp(id, targets) => Self::CloseApp(id.clone(), targets.clone()),
            Act::Media(cmd) => Self::Media(*cmd),
            Act::EditQuick(edit) => Self::Quick(*edit),
            Act::Vpn(p) => Self::Vpn(p.clone()),
            Act::Toggle(what) | Act::Open(what) => Self::Panel(kind, what.clone()),
            _ => {
                if let Some(id) = Self::key(act) {
                    Self::Key(kind, id.to_owned())
                } else if let Some(id) = Self::number(act) {
                    Self::Number(kind, id)
                } else {
                    Self::Label(kind, label.to_owned(), detail.to_owned())
                }
            }
        }
    }
    pub(crate) fn matches(&self, act: &Act, label: &str, detail: &str) -> bool {
        match self {
            Self::Key(kind, id) => *kind == std::mem::discriminant(act) && Self::key(act) == Some(id.as_str()),
            Self::Number(kind, id) => *kind == std::mem::discriminant(act) && Self::number(act) == Some(*id),
            Self::Panel(kind, w) => *kind == std::mem::discriminant(act) && matches!(act,Act::Toggle(x)|Act::Open(x) if x==w),
            Self::Slider(old) => matches!(act,Act::Slide(s) if old==s),
            Self::Field(old) => matches!(act,Act::Field(f) if old==f),
            Self::Media(cmd) => matches!(act,Act::Media(c) if c==cmd),
            Self::Quick(edit) => matches!(act,Act::EditQuick(current) if current==edit),
            Self::Vpn(p) => matches!(act,Act::Vpn(current) if current==p),
            Self::End(origin) => matches!(act,Act::ConfirmEnd(request) if std::sync::Arc::ptr_eq(origin,request)),
            Self::CloseApp(id, targets) => matches!(act, Act::CloseApp(next, group) if id == next && targets == group),
            Self::Jump(id, row) => matches!(act,Act::Jump(next,entry) if next==id && std::sync::Arc::ptr_eq(row,entry)),
            Self::Label(kind, old, sub) => *kind == std::mem::discriminant(act) && old == label && sub == detail,
        }
    }
}

/// Pointer travel that turns a click into a drag.
const APP_DRAG: f32 = 5.0;
const ISLAND_DRAG: f32 = 9.0;
const TAKE_DRAG: f32 = 6.0;
/// A click on a preview may be a hurried one.
const WINDOW_DRAG: f32 = 14.0;
/// How far one notch of the wheel scrolls.
fn wheel_distance(delta: i32, speed: u8) -> f32 {
    // At 100% a full notch is one 92-DIP row. Never quantize a fine
    // touchpad movement into a complete row or a keyboard action.
    -(delta as f32) * (92.0 * f32::from(speed) / 12000.0)
}

#[test]
fn fine_scroll_and_a_full_wheel_step_move_the_same_distance() {
    for speed in [50, 75, 100, 125, 150, 200] {
        let full = wheel_distance(-120, speed);
        assert!((full - 92.0 * f32::from(speed) / 100.0).abs() < 0.001);
        assert!((wheel_distance(-1, speed) * 120.0 - full).abs() < 0.001);
        assert_eq!(full, -wheel_distance(120, speed));
        assert!(wheel_distance(i32::MIN, speed).is_finite());
    }
}

impl App {
    fn index(&self, win: isize) -> Option<usize> {
        self.screens.iter().position(|s| s.input == win)
    }

    pub fn input(&mut self, e: Ev) {
        match e {
            Ev::Move(h, x, y) => self.moved(h, x, y),
            Ev::Leave(h) => {
                if self.scrolling.as_ref().is_some_and(|(win, _, _)| *win == h) {
                    self.scrolling = None;
                }
                if self.st.note_swipe.is_some_and(|s| s.pad) {
                    self.cancel_note_swipe();
                }
                self.turned = WheelSteps::default();
                // Automatic checks only pretend to have a pointer, so Windows says it is not here.
                if matches!(self.grab, Grab::None) && !self.run.hands_off {
                    if let Some(n) = self.index(h) {
                        self.point(n, None);
                    }
                }
            }
            Ev::Press(h, b, x, y, mods) => self.press(h, b, x, y, mods),
            Ev::Release(h, b, x, y, mods) => self.release(h, b, x, y, mods),
            // Letting go ourselves also reports this, perhaps after the next press.
            Ev::Lost if !win::captured() => self.let_go(),
            Ev::HorizontalWheel(h, d, x, y) => self.note_pan(h, d, x, y),
            Ev::Wheel(h, d, x, y, mods) => {
                if self.panel() == Some(&What::Home) && d != 0 && matches!(self.grab, Grab::None) {
                    // A diagonal two-finger scroll must never delete a row.
                    self.cancel_note_swipe();
                    self.later(Tick::EndNoteSwipe, 180);
                }
                self.wheel(h, d, x, y, mods);
            }
            Ev::Key(k, mods) => self.key_down(k, mods),
            Ev::Char(c, mods) => self.typed(c, mods),
            _ => {}
        }
    }

    // The mouse.

    /// The pointer moved on screen `n`; if the bar is away, see whether it is being called.
    fn at_the_edge(&mut self, n: usize) {
        // Fullscreen reveal is passive. Never intercept a click on video controls.
        if self.screens[n].side == Side::Here || self.waiting(Tick::Reveal) || self.covered.contains(&self.screens[n].m.id) {
            return;
        }
        let x = self.screens[n].point(self.last.0 - self.screens[n].m.x, 0).0;
        self.screens[n].touched(&self.st, self.motion, x);
        self.poll_edge(Instant::now());
    }
    fn moved(&mut self, h: isize, x: i32, y: i32) {
        let Some(n) = self.index(h) else { return };
        let pos = (self.screens[n].m.x + x, self.screens[n].m.y + y);
        self.last = pos;
        if self.switch_cursor.is_some() && pointer_moved(&mut self.switch_cursor, pos) && matches!(self.hover, Some((_, Slot::Sheet, _))) {
            // Re-evaluate hover if a synthetic move already cached the spot under the still cursor.
            self.hover = None;
        }
        if matches!(self.grab, Grab::Window) {
            return self.haul();
        }
        self.at_the_edge(n);
        let (x, y) = self.screens[n].point(x, y);
        match &self.grab {
            Grab::None => {
                // Some touchpads interleave motion messages with precision
                // wheel deltas. Don't animate a new hover for every row.
                if let Some((win, slot, what)) = &self.scrolling {
                    if *win == h
                        && self.screens[n].surface(*slot).is_some_and(|s| &s.what == what && s.rect.contains(x, y))
                        && self.screens[n].hit(&self.st, x, y).is_some_and(|(active, _)| active == *slot)
                    {
                        return;
                    }
                    self.scrolling = None;
                }
                self.point(n, Some((x, y)));
                self.point_clip();
            }
            Grab::Press { win, note: Some((id, at, false)), x: px, y: py, button: Button::Left, .. } if *win == h => {
                let (dx, dy) = (x - px, y - py);
                if dx.hypot(dy) >= 8.0 || self.st.note_swipe.is_some() {
                    let distance = if dx.abs() > 1.5 * dy.abs() { dx } else { 0.0 };
                    self.move_note((*id, *at), distance, false);
                }
            }
            Grab::Press { slot, place, x: px, y: py, take: Some(id), button: Button::Left, .. } => {
                if (x - px).hypot(y - py) > TAKE_DRAG {
                    let (id, slot, place, scale) = (*id, *slot, *place, self.screens[n].scale);
                    self.grab = Grab::None;
                    self.feel(n, slot, place, None);
                    self.point(n, None);
                    self.take_out(id, scale);
                }
            }
            Grab::Press { win, slot: Slot::Sheet, place, x: px, y: py, target: FocusTarget::Panel(_, What::Menu(Menu::EditQuick(Some(tile)))), button: Button::Left, .. }
                if *win == h && (x - px).hypot(y - py) > APP_DRAG && self.panel() == Some(&What::Settings(Page::Home)) =>
            {
                let (place, tile) = (*place, *tile);
                self.hide_tip();
                self.feel(n, Slot::Sheet, place, None);
                self.point(n, None);
                self.reveal = false;
                self.grab = Grab::Widget(h, Reorder::Quick(tile));
                self.drag_widget(false);
            }
            Grab::Press { win: origin, slot, place, x: px, y: py, drag, button, target, .. } => {
                let far = (x - px).hypot(y - py);
                if *button != Button::Left {
                    return;
                }
                // Catalogue tiles keep their normal click and keyboard identity.
                // Promote a verified launch target only after crossing the drag threshold.
                let tile = drag.clone().or_else(|| {
                    if *origin != h
                        || far <= APP_DRAG
                        || self.panel() != Some(&What::Start)
                        || crate::views::start::searching(&self.st)
                        || self.st.group_editor.is_some()
                        || !self.screens[n].surface(*slot).is_some_and(|s| s.what == What::Start)
                    {
                        return None;
                    }
                    let (spot, _) = self.screens[n].spot(*slot, *place)?;
                    let Act::Launch(id) = &spot.act else { return None };
                    target.matches(&spot.act, &spot.label, &spot.detail).then(|| id.clone())
                });
                match (slot, tile) {
                    (_, Some(key)) if far > APP_DRAG && self.screens[n].surface(*slot).is_some_and(|s| matches!(s.what, What::Start | What::Quick(Quick::Tray) | What::Island(Island::Status))) => {
                        let (slot, place) = (*slot, *place);
                        let start = self.panel() == Some(&What::Start) && self.screens[n].surface(slot).is_some_and(|s| s.what == What::Start);
                        self.hide_tip();
                        self.feel(n, slot, place, None);
                        self.point(n, None);
                        self.reveal = false;
                        // A drag from the bar needs a destination even when the
                        // user hasn't opened the hidden-icons grid first.
                        let opened_tray = slot == Slot::Bar(Island::Status) && self.st.tray.is_empty() && self.st.cfg.bar.custom_tray && (self.panel().is_none() || self.soft);
                        if opened_tray {
                            let s = &self.screens[n];
                            let anchor = s.spot(slot, place).map(|(_, r)| r);
                            self.open(What::Quick(Quick::Tray), Some(s.m.id), anchor);
                        }
                        self.grab = Grab::Tile { win: h, slot, key, start, opened_tray };
                        self.drag_tile(false);
                    }
                    (Slot::Bar(Island::Apps), Some(key)) if far > APP_DRAG => {
                        let place = *place;
                        self.hide_tip();
                        self.feel(n, Slot::Bar(Island::Apps), place, None);
                        self.grab = Grab::App(key, h);
                        self.drag_app(n, x);
                    }
                    (Slot::Bar(i), None) if far > ISLAND_DRAG && !i.fixed() && self.shown.panel.is_none() => {
                        let i = *i;
                        let place = *place;
                        self.hide_tip();
                        self.feel(n, Slot::Bar(i), place, None);
                        self.grab = Grab::Island(i);
                        self.drag_island(n, i, x);
                    }
                    (Slot::Pop, None) if far > WINDOW_DRAG && matches!(self.panel(), Some(What::Windows(_))) => {
                        let (place, px, py) = (*place, *px, *py);
                        let Some((spot, r)) = self.screens[n].spot(Slot::Pop, place) else { return };
                        let Act::Window(win) = spot.act else { return };
                        if *origin != h || !target.matches(&spot.act, &spot.label, &spot.detail) || !win.current(&self.st.wins) {
                            return;
                        }
                        let home = self.screens[n].nest(&self.st).unwrap_or_default();
                        self.feel(n, Slot::Pop, place, None);
                        self.close(false);
                        self.point(n, None);
                        // An earlier press does not count.
                        util::pressed(VK_ESCAPE);
                        self.grab = Grab::Window;
                        self.shown.cargo = Some(Cargo { win, at: self.last, grip: (px - r.x, py - r.y), home, to: None });
                        self.haul();
                    }
                    _ => {}
                }
            }
            Grab::Slide(s, r, thick) => {
                let (s, r, thick) = (s.clone(), *r, *thick);
                self.slide(&s, r, thick, x);
            }
            Grab::Tile { win, .. } => {
                if h == *win {
                    self.drag_tile(false);
                }
            }
            Grab::Widget(win, _) => {
                if h == *win {
                    self.drag_widget(false);
                }
            }
            Grab::Scroll(win, slot, offset) => {
                if h == *win {
                    self.scroll_list(n, *slot, y - *offset);
                }
            }
            Grab::Text(f, slot) => {
                let (f, slot) = (*f, *slot);
                self.place_caret(n, slot, f, x, true);
            }
            Grab::App(..) => self.drag_app(n, x),
            Grab::Island(i) => {
                let i = *i;
                self.drag_island(n, i, x);
            }
            Grab::Window => {}
        }
    }

    /// The window on the pointer follows it, and where it would go is marked.
    pub fn haul(&mut self) {
        let Some(mut c) = self.shown.cargo else { return };
        // The keyboard belongs to another program, so nobody tells us about its keys.
        self.later(Tick::Haul, 60);
        if util::pressed(VK_ESCAPE) || c.win.find(&self.st.wins).is_none() || !wins::exists(c.win.hwnd) {
            win::capture(None);
            return self.let_go();
        }
        c.at = self.last;
        let (x, y) = c.at;
        let glass = |s: &crate::overlay::Overlay| {
            let (x, y) = s.point(x - s.m.x, y - s.m.y);
            s.hit(&self.st, x, y).is_some()
        };
        let back = c.home.contains(x as f32, y as f32) || self.screens.iter().any(glass);
        c.to = if back { None } else { wins::landing(c.win.hwnd, x, y) };
        self.shown.cargo = Some(c);
        if self.dirty == 0 {
            // Nothing else has changed, so there is no need to look at everything.
            self.aside();
            for s in &mut self.screens {
                if s.haul(&self.st, self.motion, Some(&c), 0).is_err() {
                    self.dirty |= topic::VIEW;
                }
            }
        }
    }
    fn drop_window(&mut self) {
        self.dirty |= topic::VIEW;
        let Some((win, to)) = self.shown.cargo.take().and_then(|c| Some((c.win, c.to?))) else { return };
        if !win.current(&self.st.wins) {
            self.after(Tick::Windows, 0);
            return;
        }
        if wins::move_to(win.hwnd, &to) {
            if !self.run.hands_off && win.current(&self.st.wins) {
                wins::front(win.hwnd);
            }
            self.after(Tick::Windows, 200);
        } else {
            self.say(tr("This window stays where it is"), tr("It runs as administrator, so Windows does not let others move it."));
        }
    }

    /// The pointer is at a point of screen `n`, or has left it.
    pub fn point(&mut self, n: usize, at: Option<(f32, f32)>) {
        let win = self.screens[n].input;
        let hit = at.and_then(|(x, y)| self.screens[n].hit(&self.st, x, y)).map(|(s, p)| (win, s, p));
        self.pointer = at.map(|(x, y)| (win, x, y));
        let over_apps = self.st.cfg.bar.magnify && !self.motion.reduced && matches!(hit, Some((_, Slot::Bar(Island::Apps), _)));
        if hit == self.hover {
            // Entering an icon directly from the reveal strip can keep the
            // same hit target. Honour the configured delay once on the bar.
            if self.revealed.is_some()
                && self.shown.panel.is_none()
                && matches!(hit, Some((_, Slot::Bar(Island::Apps), Some(_))))
                && self.waiting(Tick::Tip)
                && at.is_some_and(|(x, y)| self.screens[n].island(Island::Apps).is_some_and(|r| r.contains(x, y)))
            {
                self.after(Tick::Tip, self.st.cfg.bar.preview_ms);
            }
            if let (true, Some((x, _))) = (over_apps, at) {
                self.screens[n].lens_to(x);
            }
            return;
        }
        let was = std::mem::replace(&mut self.hover, hit);
        // Another surface than before: that one loses its highlight.
        if let Some((w, slot, _)) = was.filter(|w| hit.is_none_or(|h| (h.0, h.1) != (w.0, w.1))) {
            if let Some(k) = self.index(w) {
                let _ = self.screens[k].with(&self.st, self.motion, slot, |cx, s| s.page.hover(cx, &s.what, None));
                if slot == Slot::Bar(Island::Apps) && self.st.cfg.bar.magnify && !self.motion.reduced {
                    self.screens[k].magnify(None, self.motion);
                }
            }
        }
        if let Some((_, slot, place)) = hit {
            let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.hover(cx, &s.what, place));
            if over_apps {
                if matches!(was, Some((w, Slot::Bar(Island::Apps), _)) if w == win) {
                    if let Some((x, _)) = at {
                        self.screens[n].lens_to(x);
                    }
                } else {
                    self.screens[n].magnify(at.map(|a| a.0), self.motion);
                }
            }
        }
        let spot = hit.and_then(|(_, s, p)| self.screens[n].spot(s, p?)).map(|(s, _)| s.clone());
        win::text_cursor(spot.as_ref().is_some_and(|s| s.role == Role::Field));
        // Pointing chooses in the switcher only after the cursor has moved.
        if let (Some(What::Switcher), Some(Act::Window(w))) = (self.panel(), spot.as_ref().map(|s| &s.act)) {
            if self.switch_cursor.is_none() {
                if let Some(i) = self.st.switch.iter().position(|x| x == w).filter(|i| *i != self.st.switch_index) {
                    self.st.switch_index = i;
                    self.dirty |= topic::VIEW;
                }
            }
        }
        self.previews(hit, spot.map(|s| (s.act, s.tip)));
    }

    /// Tooltips, and pictures of an app's windows when pointing at it.
    fn previews(&mut self, hit: Option<(isize, Slot, Option<Place>)>, spot: Option<(Act, Option<String>)>) {
        self.hide_tip();
        // Hovering a close control or a media key must not hide its own preview.
        if self.soft && matches!(self.panel(), Some(What::Windows(_))) && matches!(hit, Some((_, Slot::Pop, _))) {
            self.cancel(Tick::Unhover);
            if matches!(spot, Some((Act::Window(_), Some(_)))) {
                self.after(Tick::Tip, self.st.cfg.bar.preview_ms);
            }
            return;
        }
        // Whoever has just called the bar is still looking for something, not pointing at it.
        let calling = self.revealed.is_some() && self.screens.iter().any(|s| crate::reveal::at_edge(&s.m, s.scale, self.st.cfg.bar.edge, self.st.cfg.bar.edge_depth, self.pointer()));
        let rest = if calling { 1000 } else { self.st.cfg.bar.preview_ms };
        let windows = match &spot {
            Some((Act::App(id), _)) if self.st.cfg.bar.previews && matches!(hit, Some((_, Slot::Bar(_), _))) => self.st.tasks.iter().any(|t| t.id == *id && !t.windows.is_empty()).then_some(id),
            _ => None,
        };
        if self.soft {
            let over_it = matches!(hit, Some((_, s, _)) if s == Slot::Pop || matches!(s, Slot::Bar(i) if self.panel().and_then(crate::overlay::panel_owner) == Some(i)));
            let same_screen = hit.and_then(|(win, _, _)| self.index(win)).is_some_and(|n| self.shown.panel.as_ref().is_some_and(|p| p.monitor == self.screens[n].m.id));
            match (windows, self.panel()) {
                (Some(a), Some(What::Windows(b))) if a == b && same_screen => self.cancel(Tick::Unhover),
                // Coalesce a quick sweep. Returning to the original icon cancels the queued switch.
                (Some(_), Some(What::Windows(_))) => {
                    self.cancel(Tick::Unhover);
                    self.after(Tick::Tip, if self.motion.reduced { 0 } else { 45 });
                }
                _ if over_it => self.cancel(Tick::Unhover),
                (None, Some(What::Windows(_))) if matches!(hit, Some((_, Slot::Bar(Island::Apps), _))) => self.after(Tick::Unhover, 100),
                (None, Some(What::Windows(_))) => self.after(Tick::Unhover, 340),
                _ => self.after(Tick::Unhover, 260),
            }
            if windows.is_none() && spot.as_ref().is_some_and(|s| s.1.is_some()) {
                self.after(Tick::Tip, rest);
            }
        } else if self.shown.panel.is_none() && matches!(spot, Some((Act::Open(What::Shot), _))) {
            // Long enough for a pointer that only passes by.
            self.after(Tick::Tip, 140);
        } else if windows.is_some() && self.shown.panel.is_none() || windows.is_none() && spot.is_some_and(|s| s.1.is_some()) {
            self.after(Tick::Tip, rest);
        }
    }
    fn hide_tip(&mut self) {
        self.cancel(Tick::Tip);
        if self.shown.tip.take().is_some() {
            self.dirty |= topic::VIEW;
        }
    }
    /// The pointer has rested on something long enough.
    pub fn show_tip(&mut self) {
        let Some((win, slot, Some(place))) = self.hover else { return };
        let Some(n) = self.index(win) else { return };
        if !matches!(self.grab, Grab::None) || self.shown.menu.is_some() {
            return;
        }
        let Some((s, r)) = self.screens[n].spot(slot, place).map(|(s, r)| (s.clone(), r)) else { return };
        let mon = self.screens[n].m.id;
        if let (Act::App(id), Slot::Bar(_)) = (&s.act, slot) {
            if self.st.cfg.bar.previews && !self.st.windows_on(id, mon).is_empty() {
                if self.soft || self.shown.panel.is_none() {
                    self.open_soft(What::Windows(id.clone()), mon, r);
                }
                return;
            }
        }
        if matches!(s.act, Act::Open(What::Shot)) && self.shown.panel.is_none() {
            return self.open_soft(What::Shot, mon, r);
        }
        if let Some(t) = s.tip.filter(|t| !t.is_empty()) {
            if self.soft && !(slot == Slot::Pop && matches!(self.panel(), Some(What::Windows(_)))) {
                self.close(false);
            }
            self.shown.tip = Some(Panel { what: What::Tip(t), monitor: mon, from: r.offset(s.tip_dx, 0.0) });
            self.dirty |= topic::VIEW;
        }
    }

    fn press(&mut self, h: isize, button: Button, x: i32, y: i32, mods: Modifiers) {
        self.scrolling = None;
        self.cancel_note_swipe();
        if matches!(self.grab, Grab::Widget(..) | Grab::Tile { .. }) {
            self.cancel_widget_drag();
            return;
        }
        let Some(n) = self.index(h) else { return };
        if matches!(self.grab, Grab::Window) {
            // Any other button means "never mind".
            win::capture(None);
            return self.let_go();
        }
        let (x, y) = self.screens[n].point(x, y);
        self.point(n, Some((x, y)));
        self.hide_tip();
        self.show_focus(None);
        let hit = self.screens[n].hit(&self.st, x, y);
        if self.shown.menu.is_some() && !matches!(hit, Some((Slot::Menu, _))) {
            self.close_menu();
            // The menu was in the way of whatever is under it: this click only closed it.
            return;
        }
        let Some((slot, place)) = hit else { return };
        if button == Button::Left {
            if let Some(s) = self.screens[n].surface(slot) {
                if let Some((track, thumb)) = s.page.scrollbar() {
                    let (dx, dy) = self.screens[n].page_offset(slot);
                    let (lx, ly) = (x - s.rect.x - dx, y - s.rect.y - dy);
                    if track.contains(lx, ly) {
                        let offset = if (thumb.y..=thumb.bottom()).contains(&ly) { ly - thumb.y } else { thumb.h * 0.5 };
                        self.point(n, None);
                        self.reveal = false;
                        win::capture(Some(h));
                        self.grab = Grab::Scroll(h, slot, offset);
                        self.scroll_list(n, slot, y - offset);
                        return;
                    }
                }
            }
        }
        let Some((mut spot, r)) = place.and_then(|p| self.screens[n].spot(slot, p)).map(|(s, r)| (s.clone(), r)) else {
            // On an empty part of the bar the right button still means the bar's menu.
            if self.is_island(n, slot) && button == Button::Right {
                self.open_menu(What::Menu(Menu::Bar), self.screens[n].m.id, x, y);
            } else {
                self.set_field(self.home_field());
            }
            return;
        };
        let place = place.unwrap();
        bind_middle(&self.st, self.screens[n].m.id, slot, button, &mut spot.act);
        if slot == Slot::Sheet && button == Button::Left {
            if let Some((item, _)) = spot.widget.filter(|(_, grip)| grip.contains(x - r.x + spot.r.x, y - r.y + spot.r.y)) {
                self.point(n, None);
                self.reveal = false;
                win::capture(Some(h));
                self.grab = Grab::Widget(h, Reorder::Block(item));
                self.last = (self.screens[n].m.x + (x * self.screens[n].scale).round() as i32, self.screens[n].m.y + (y * self.screens[n].scale).round() as i32);
                self.drag_widget(false);
                return;
            }
        }
        // A tray right-click hands focus over on release, after the click is confirmed.
        if button != Button::Right || !matches!(spot.alt, Act::TrayMenu(_)) {
            self.resume_tray_input(h);
        }
        // Using a panel that opened by itself makes it stay, and gives it the keyboard.
        if self.soft && button == Button::Left && matches!(spot.act, Act::Field(_)) {
            self.keep_open(h);
        }
        win::capture(Some(h));
        self.grab = match (&spot.act, button) {
            (Act::Slide(s), Button::Left) => {
                let thick = spot.r.h > 26.0;
                self.st.style_history.drag(s.visual());
                self.slide(s, r, thick, x);
                Grab::Slide(s.clone(), r, thick)
            }
            (Act::Field(f), Button::Left) => {
                self.set_field(Some(*f));
                self.place_caret(n, slot, *f, x, mods.shift);
                Grab::Text(*f, slot)
            }
            _ => {
                self.feel(n, slot, place, Some((x, y)));
                let output = (matches!(spot.act, Act::Mute | Act::MuteApp(..) | Act::VolumeStep(_) | Act::Output(_)) || (button == Button::Middle && wheel_target(&spot.act)))
                    .then(|| self.st.sound.device.clone());
                Grab::Press {
                    win: h,
                    slot,
                    place,
                    target: FocusTarget::new(&spot.act, &spot.label, &spot.detail),
                    results: (self.panel() == Some(&What::Start) && !self.st.results.is_empty()).then_some(self.st.result_epoch),
                    note: self.note_identity(slot, &spot.act),
                    output,
                    button,
                    x,
                    y,
                    drag: spot.drag.clone(),
                    take: spot.take,
                }
            }
        };
    }
    /// What was pressed gives way and lights up at that point; `None` when it is let go.
    fn feel(&mut self, n: usize, slot: Slot, place: Place, at: Option<(f32, f32)>) {
        let (dx, dy) = self.screens[n].page_offset(slot);
        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
            s.page.press(cx, place, at.map(|(x, y)| (x - s.rect.x - dx, y - s.rect.y - dy)))?;
            match s.page.spot(place).and_then(|p| p.pic.as_ref()) {
                Some(key) => s.page.poke(cx, key, if at.is_some() { Poke::Down } else { Poke::Up }),
                None => Ok(()),
            }
        });
    }
    /// A panel that has grown out of an island takes its place, but is not the bar.
    fn is_island(&self, n: usize, slot: Slot) -> bool {
        matches!(slot, Slot::Bar(_)) && matches!(self.screens[n].surface(slot).map(|s| &s.what), Some(What::Island(_)))
    }

    fn release(&mut self, h: isize, button: Button, x: i32, y: i32, mods: Modifiers) {
        let Some(n) = self.index(h) else { return };
        if matches!(self.grab, Grab::Window | Grab::Scroll(..) | Grab::Widget(..) | Grab::Tile { .. }) {
            self.moved(h, x, y);
        }
        let (x, y) = self.screens[n].point(x, y);
        let monitor = self.screens[n].m.id;
        let grab = std::mem::replace(&mut self.grab, Grab::None);
        win::capture(None);
        match grab {
            Grab::Press { win, slot, place, output, target, results, note, drag, button: b, x: px, y: py, .. } if win == h && b == button => {
                self.feel(n, slot, place, None);
                let was_drag = self.st.note_swipe.is_some();
                self.cancel_note_swipe();
                let hit = self.screens[n].hit(&self.st, x, y);
                let Some((mut spot, from)) = self.screens[n].spot(slot, place).map(|(s, r)| (s.clone(), r)) else { return };
                bind_middle(&self.st, monitor, slot, button, &mut spot.act);
                if results.is_some_and(|epoch| epoch != self.st.result_epoch) || note != self.note_identity(slot, &spot.act) {
                    return;
                }
                if let (Button::Left, Some((id, at, false))) = (button, note) {
                    let (dx, dy) = (x - px, y - py);
                    if was_drag || dx.hypot(dy) >= 8.0 {
                        if dx.abs() >= NoteSwipe::LIMIT && dx.abs() > 1.5 * dy.abs() {
                            self.dismiss_from_center(Some((id, at)));
                        }
                        return;
                    }
                }
                // The page may have changed in the meantime; then this is a different button.
                if hit != Some((slot, Some(place))) || drag != spot.drag || !target.matches(&spot.act, &spot.label, &spot.detail) || output.is_some_and(|id| id != self.st.sound.device) {
                    return;
                }
                let at = At { monitor, slot, from, x, y };
                match button {
                    Button::Left => {
                        if matches!(spot.act, Act::Toggle(What::Start)) {
                            if let Some(key) = &spot.pic {
                                self.poke(key, Poke::Select);
                            }
                        }
                        self.act(tray_gesture(spot.act, mods), at);
                    }
                    Button::Right => {
                        // The menu is about this one, so the card next to the results should be too.
                        if let Act::Result(i) = spot.act {
                            self.st.result_chosen = true;
                            self.st.selected = i;
                            self.dirty |= topic::SEARCH;
                        }
                        let act = match (&spot.alt, slot) {
                            (Act::None, _) if self.is_island(n, slot) => Act::Open(What::Menu(Menu::Bar)),
                            (Act::BackgroundMenu(_) | Act::Open(What::Menu(Menu::Status(StatusPart::Tray))), _) if mods.shift => Act::NativeTray,
                            (Act::BackgroundMenu(id), _) if mods.shortcut() => Act::Open(What::Menu(Menu::TrayIcon(id.clone()))),
                            (Act::TrayMenu(i), _) if mods.shift => {
                                let Some(icon) = self.st.tray.get(*i) else { return };
                                let pid = smooth_platform::tray::owner_pid(icon);
                                let end = wins::TaskIdentity::snapshot(icon.hwnd, pid)
                                    .map(|target| std::sync::Arc::new(EndRequest { name: smooth_platform::util::file_stem(target.image()), targets: vec![target] }));
                                Act::Open(What::Menu(Menu::Tray(end, icon.pin_key.clone())))
                            }
                            _ => spot.alt,
                        };
                        self.act(act, at);
                    }
                    Button::Middle => match spot.act {
                        Act::Toggle(What::Quick(Quick::Volume)) => self.mute(),
                        Act::NewWindow(_) | Act::Windows(_) | Act::CloseApp(..) if slot == Slot::Bar(Island::Apps) => self.act(spot.act, at),
                        Act::App(id) => self.act(Act::NewWindow(id), at),
                        Act::Background(key) | Act::Promoted(key) | Act::PinBackground(key) | Act::Open(What::Menu(Menu::TrayIcon(key))) => self.act(Act::PinBackground(key), at),
                        Act::Window(w) => self.act(Act::CloseWindow(w), at),
                        _ => {}
                    },
                }
            }
            Grab::Press { slot, place, .. } => {
                self.cancel_note_swipe();
                self.feel(n, slot, place, None);
            }
            Grab::Slide(s, ..) => self.slide_end(&s),
            Grab::App(id, _) => self.drop_app(n, &id),
            Grab::Island(..) => {
                self.shown.held = None;
                self.dirty |= topic::VIEW;
            }
            Grab::Tile { win, key, start, opened_tray, .. } => {
                self.cancel(Tick::WidgetScroll);
                if let Some(index) = self.index(win) {
                    self.screens[index].release_icon(self.motion);
                }
                let pins = self.st.start_drag.take();
                let tray = self.st.tray_drag.take();
                self.dirty |= topic::VIEW | topic::TRAY;
                if win == h && button == Button::Left {
                    if start && self.panel() == Some(&What::Start) {
                        if let Some((_, Some(to))) = pins.filter(|(k, _)| *k == key) {
                            self.drop_start_pin(&key, to);
                        }
                    } else if let Some((_, Some(target))) = tray.filter(|(k, _)| *k == key) {
                        let width = self.screens[n].ctx.w;
                        match target {
                            TrayDrop::At(position) => self.order_tray(&key, &position, width),
                            TrayDrop::Hide => self.pin_background(&key, false, width),
                            TrayDrop::Pin => self.pin_background(&key, true, width),
                        }
                    }
                }
                if opened_tray && self.panel() == Some(&What::Quick(Quick::Tray)) {
                    self.close(true);
                }
            }
            Grab::Widget(win, item) => {
                self.cancel(Tick::WidgetScroll);
                let block = self.st.widget_drag.take();
                let quick = self.st.quick_drag.take();
                self.dirty |= topic::VIEW;
                if win == h && button == Button::Left && self.panel() == Some(&What::Settings(item.page())) {
                    match item {
                        Reorder::Block(block_id) => {
                            if let Some((_, to)) = block.filter(|(i, _)| *i == block_id) {
                                let key = self.st.layout_key(self.st.monitor).map(str::to_owned);
                                self.set(|c| c.bar.move_on(key.as_deref(), block_id, to));
                            }
                        }
                        Reorder::Quick(tile) => {
                            if let Some((_, to)) = quick.filter(|(i, _)| *i == tile) {
                                self.set(|c| {
                                    c.home.quick_actions.apply(smooth_core::quick_actions::Edit::Move(tile, to));
                                });
                            }
                        }
                    }
                }
            }
            Grab::Window => self.drop_window(),
            _ => {}
        }
        // What was pressed may have taken the bar off this screen.
        if let Some(n) = self.screens.iter().position(|s| s.m.id == monitor) {
            self.point(n, Some((x, y)));
        }
    }
    /// The button was released where we could not see it.
    pub fn let_go(&mut self) {
        self.cancel_note_swipe();
        match std::mem::replace(&mut self.grab, Grab::None) {
            Grab::None => {}
            Grab::Press { win, slot, place, .. } => {
                if let Some(n) = self.index(win) {
                    self.feel(n, slot, place, None);
                }
            }
            Grab::Slide(s, ..) => self.slide_end(&s),
            Grab::App(id, win) => {
                if let Some(n) = self.index(win) {
                    self.drop_app(n, &id);
                }
            }
            Grab::Island(..) => {
                self.shown.held = None;
                self.dirty |= topic::VIEW;
            }
            Grab::Window => {
                self.shown.cargo = None;
                self.dirty |= topic::VIEW;
            }
            Grab::Tile { win, opened_tray, .. } => {
                self.cancel(Tick::WidgetScroll);
                if let Some(index) = self.index(win) {
                    self.screens[index].release_icon(self.motion);
                }
                self.st.start_drag = None;
                self.st.tray_drag = None;
                self.dirty |= topic::VIEW | topic::TRAY;
                if opened_tray && self.panel() == Some(&What::Quick(Quick::Tray)) {
                    self.close(true);
                }
            }
            Grab::Widget(..) => {
                self.cancel(Tick::WidgetScroll);
                self.st.widget_drag = None;
                self.st.quick_drag = None;
                self.dirty |= topic::VIEW;
            }
            Grab::Text(..) | Grab::Scroll(..) => {}
        }
    }

    fn slide(&mut self, s: &Slide, r: Rect, thick: bool, x: f32) {
        let v = if thick { (x - r.x - r.h / 2.0) / (r.w - r.h).max(1.0) } else { (x - r.x) / r.w.max(1.0) };
        self.slide_to(s, v.clamp(0.0, 1.0));
    }
    pub fn slide_to(&mut self, s: &Slide, v: f32) {
        if !v.is_finite() {
            return;
        }
        let v = v.clamp(0.0, 1.0);
        match s {
            Slide::Volume => {
                if self.st.sound.device.is_empty() || !v.is_finite() {
                    return;
                }
                let v = (v.clamp(0.0, 1.0) * 100.0).round() / 100.0;
                if self.st.sound.volume == v {
                    return;
                }
                self.hide_tip();
                self.st.sound.volume = v;
                let _ = self.to.audio.send(audio::Cmd::Volume(self.st.sound.device.clone(), v));
                self.dirty |= topic::SOUND;
            }
            Slide::App(exe) => {
                if self.st.sound.device.is_empty() || !v.is_finite() {
                    return;
                }
                let v = v.clamp(0.0, 1.0);
                for x in self.st.sound.sessions.iter_mut().filter(|x| x.exe == *exe) {
                    x.volume = v;
                }
                let _ = self.to.audio.send(audio::Cmd::Session(self.st.sound.device.clone(), exe.clone(), v));
                self.dirty |= topic::SOUND;
            }
            Slide::Brightness(m) => {
                let level = (v * 100.).round() / 100.;
                if let Some(screen) = self.st.screens.iter_mut().find(|x| x.monitor == *m && x.level != level) {
                    if self.to.light.set(*m, level) {
                        screen.level = level;
                        self.dirty |= topic::SOUND;
                    }
                }
            }
            Slide::Seek => {
                if let Some(t) = &mut self.st.track {
                    (t.position, t.at) = (t.duration * v as f64, Instant::now());
                    self.dirty |= topic::POSITION;
                }
            }
            Slide::Timing { module, show, duration } => {
                let ms = s.range().value(v);
                let read = |m: &smooth_core::config::ModuleMotion| {
                    let t = if *show { m.show } else { m.hide };
                    if *duration {
                        t.duration_ms
                    } else {
                        t.delay_ms
                    }
                };
                let b = &self.st.cfg.bar;
                let unchanged = match module {
                    Some(i) => read(&b.movement(*i)) == ms,
                    None => read(&b.motion) == ms && b.module_motion.values().all(|m| read(m) == ms),
                };
                if unchanged {
                    return;
                }
                self.st.style_history.before_slider(&self.st.cfg);
                self.st.cfg.bar.edit_motion(*module, |m| {
                    let t = if *show { &mut m.show } else { &mut m.hide };
                    if *duration {
                        t.duration_ms = ms;
                    } else {
                        t.delay_ms = ms;
                    }
                });
                self.unsaved.config = true;
                self.later(Tick::Save, 400);
                self.dirty |= topic::VIEW;
            }
            Slide::Tint => self.set(|c| c.look.tint = 0.3 + 0.65 * v),
            Slide::ModuleTint(_) | Slide::Blur(_) | Slide::MenuDensity | Slide::MenuBlur | Slide::Corners | Slide::HoverZoom => {
                let value = s.range().value(v);
                if s.visual_value(&self.st.cfg) == Some(value) {
                    return;
                }
                self.st.style_history.before_slider(&self.st.cfg);
                let b = &mut self.st.cfg.bar;
                match s {
                    Slide::ModuleTint(i) => b.module_glass.entry(*i).or_default().density = Some(value as u8),
                    Slide::Blur(Some(i)) => b.module_glass.entry(*i).or_default().blur = Some(value as u8),
                    Slide::Blur(None) => b.blur = value as u8,
                    Slide::MenuDensity => b.menu_glass.density = value as u8,
                    Slide::MenuBlur => b.menu_glass.blur = value as u8,
                    Slide::Corners => b.corner_radius = value as u8,
                    Slide::HoverZoom => b.hover_zoom = (value - 100) as u8,
                    _ => unreachable!(),
                }
                if matches!(s, Slide::ModuleTint(_) | Slide::Blur(_) | Slide::MenuDensity | Slide::MenuBlur) {
                    for screen in &self.screens {
                        if screen.slider_glass(&self.st, s).is_err() {
                            self.after(Tick::Restyle, 25);
                            break;
                        }
                    }
                }
                self.unsaved.config = true;
                self.later(Tick::Save, 400);
                self.dirty |= if matches!(s, Slide::Corners) { topic::ALL } else { topic::VIEW };
            }
            Slide::Tone => self.set(|c| c.look.tone = (100.0 * v).round() as u8),
            Slide::IconSize => self.set(|c| c.bar.icon_size = (Bar::ICON_SIZE_MIN + (Bar::ICON_SIZE_MAX - Bar::ICON_SIZE_MIN) * v).round()),
        }
    }
    fn slide_end(&mut self, s: &Slide) {
        self.st.style_history.drag(false);
        if matches!(s, Slide::Volume | Slide::App(_)) {
            let _ = self.to.audio.send(audio::Cmd::Confirm);
        }
        if matches!(s, Slide::Brightness(_)) {
            self.confirm_brightness();
        }
        // A song is moved once, when the finger lifts.
        if let (Slide::Seek, Some(t)) = (s, &self.st.track) {
            let _ = self.to.media.send(smooth_platform::media::Cmd::Seek(t.generation, t.position));
        }
    }

    fn drag_app(&mut self, n: usize, x: f32) {
        let Grab::App(id, _) = &self.grab else { return };
        let id = id.clone();
        let scale = self.screens[n].scale;
        let _ = self.screens[n].with(&self.st, self.motion, Slot::Bar(Island::Apps), |_, s| {
            s.page.held = Some(id.clone());
            s.page.carry(&id, x - s.rect.x, scale)
        });
        // The others make room.
        let Some(s) = self.screens[n].surface(Slot::Bar(Island::Apps)) else { return };
        let centres: Vec<(String, f32)> = s.page.out.spots.iter().filter_map(|p| Some((p.drag.clone()?, p.r.cx() + s.rect.x))).collect();
        let Some(from) = centres.iter().position(|c| c.0 == id) else { return };
        let to = drop_index(&centres.iter().map(|c| c.1).collect::<Vec<_>>(), from, x);
        if to != from {
            let place = |st: &State, k: &str| st.order.iter().position(|o| o == k);
            if let (Some(a), Some(b)) = (place(&self.st, &id), place(&self.st, &centres[to].0)) {
                move_item(&mut self.st.order, a, b);
                // Only the order changes during a drag. Avoid enumerating
                // windows and resolving their app identities on pointer moves.
                let order = &self.st.order;
                self.st.tasks.sort_unstable_by_key(|task| order.iter().position(|v| v == &task.id).unwrap_or(usize::MAX));
                self.dirty |= topic::APPS;
            }
        }
    }
    fn drop_app(&mut self, n: usize, _id: &str) {
        let _ = self.screens[n].with(&self.st, self.motion, Slot::Bar(Island::Apps), |_, s| s.page.held = None);
        self.dirty |= topic::APPS;
        let pins: Vec<String> = self.st.order.iter().filter(|o| self.st.pins().contains(o)).cloned().collect();
        if pins != self.st.pins() {
            self.set(|c| c.bar.pins = Some(pins));
        }
    }
    fn drag_island(&mut self, n: usize, i: Island, x: f32) {
        self.shown.held = Some((i, x));
        self.dirty |= topic::VIEW;
        // The first island to the right of the pointer comes after it.
        let next = self.screens[n].bar.iter().filter(|b| b.0 != i && b.1.rect.cx() > x).min_by(|a, b| a.1.rect.x.total_cmp(&b.1.rect.x)).map(|b| b.0);
        let monitor = self.screens[n].m.id;
        let mut order = self.st.bar_order(monitor).to_vec();
        order.retain(|o| *o != i);
        let at = next.and_then(|k| order.iter().position(|o| *o == k)).unwrap_or(order.len());
        order.insert(at, i);
        if order != self.st.bar_order(monitor) {
            let key = self.st.layout_key(monitor).map(str::to_owned);
            self.set(|c| {
                if let Some(slot) = c.bar.order_mut(key.as_deref()) {
                    *slot = order;
                }
            });
        }
    }

    fn drag_tile(&mut self, scroll: bool) {
        let Grab::Tile { win, slot, key, start, .. } = &self.grab else { return };
        let (win, slot, start) = (*win, *slot, *start);
        let Some(n) = self.index(win) else { return self.cancel_widget_drag() };
        if !scroll {
            let _ = self.screens[n].drag_icon(&self.st, self.motion, key, start, self.last);
        }
        let o = &self.screens[n];
        let (x, y) = o.point(self.last.0 - o.m.x, self.last.1 - o.m.y);
        if start {
            use crate::views::start;
            if self.panel() != Some(&What::Start) || self.st.group_editor.is_some() || start::searching(&self.st) {
                return self.cancel_widget_drag();
            }
            let target = |s: &crate::surface::Surface| s.page.start_target(&self.st, key, x - s.rect.x, y - s.rect.y);
            let Some(surface) = o.surface(slot).filter(|s| s.what == What::Start) else { return self.cancel_widget_drag() };
            let (mut dest, mut by) = target(surface);
            if by != 0. && (scroll || by < -26.) {
                let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.scroll(cx, &s.what, by));
                (dest, by) = self.screens[n].surface(slot).map(target).unwrap_or_default();
            }
            match &mut self.st.start_drag {
                Some((_, old)) if *old == dest => {}
                Some((_, old)) => {
                    let crosses = old.is_some() != dest.is_some();
                    *old = dest;
                    if crosses && !start::visible_pins(&self.st).contains(key) {
                        self.dirty |= topic::VIEW;
                    } else {
                        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.move_pins(cx));
                    }
                }
                None => {
                    self.st.start_drag = Some((key.clone(), dest));
                    self.dirty |= topic::VIEW;
                }
            }
            if by != 0. {
                // Keep the first deadline even on a high-rate touchpad.
                if !self.waiting(Tick::WidgetScroll) {
                    self.after(Tick::WidgetScroll, 20);
                }
            } else {
                self.cancel(Tick::WidgetScroll);
            }
        } else {
            let bar = o.surface(Slot::Bar(Island::Status)).filter(|s| s.what == What::Island(Island::Status));
            let visible = bar.is_some_and(|s| s.page.out.spots.iter().any(|spot| spot.drag.as_ref() == Some(key)));
            let on = bar.is_some_and(|s| s.rect.inset(-4.0, -4.0).contains(x, y));
            let arrow = on && bar.is_some_and(|s| s.page.out.spots.iter().any(|spot| matches!(spot.act, Act::Win10Tray) && spot.r.inset(-2.0, -2.0).contains(x - s.rect.x, y - s.rect.y)));
            let list = o.surface(Slot::Pop).filter(|s| s.what == What::Quick(Quick::Tray) && s.rect.contains(x, y));
            let body = slot == Slot::Bar(Island::Status) && list.is_some();
            let destination = bar.and_then(|s| {
                s.page.out.spots.iter().find_map(|spot| {
                    let other = spot.drag.as_deref()?;
                    (other != key && spot.r.contains(x - s.rect.x, y - s.rect.y)).then_some(other)
                })
            });
            let pin = tray_destination(visible, arrow, body, on, destination);
            if self.st.tray_drag.as_ref().is_none_or(|(id, target)| id != key || *target != pin) {
                self.st.tray_drag = Some((key.clone(), pin));
                self.dirty |= topic::TRAY;
            }
        }
    }

    pub(crate) fn cancel_widget_drag(&mut self) {
        if matches!(self.grab, Grab::Widget(..) | Grab::Tile { .. }) {
            win::capture(None);
            self.let_go();
        }
    }

    pub(crate) fn drag_widget(&mut self, scroll: bool) {
        if matches!(self.grab, Grab::Tile { .. }) {
            return self.drag_tile(scroll);
        }
        let Grab::Widget(win, item) = self.grab else { return };
        self.cancel(Tick::WidgetScroll);
        let Some(n) = self.index(win) else { return self.cancel_widget_drag() };
        if self.panel() != Some(&What::Settings(item.page())) {
            return self.cancel_widget_drag();
        }
        let o = &self.screens[n];
        let (x, y) = o.point(self.last.0 - o.m.x, self.last.1 - o.m.y);
        let target = |s: &crate::surface::Surface| match item {
            Reorder::Block(_) => s.page.widget_target(x - s.rect.x, y - s.rect.y),
            Reorder::Quick(_) => s.page.quick_target(x - s.rect.x, y - s.rect.y),
        };
        let mut dest = o.surface(Slot::Sheet).and_then(target);
        if scroll {
            if let Some((_, by)) = dest.filter(|(_, dy)| *dy != 0.0) {
                let _ = self.screens[n].with(&self.st, self.motion, Slot::Sheet, |cx, s| s.page.scroll(cx, &s.what, by));
                dest = self.screens[n].surface(Slot::Sheet).and_then(target);
            }
        }
        if dest.is_some_and(|(_, dy)| dy != 0.0) {
            self.after(Tick::WidgetScroll, 24);
        }
        let changed = match item {
            Reorder::Block(id) => {
                let preview = dest.map(|(index, _)| (id, index));
                std::mem::replace(&mut self.st.widget_drag, preview) != preview
            }
            Reorder::Quick(tile) => {
                let preview = dest.map(|(index, _)| (tile, index));
                std::mem::replace(&mut self.st.quick_drag, preview) != preview
            }
        };
        if changed {
            self.dirty |= topic::VIEW;
        }
    }

    fn scroll_list(&mut self, n: usize, slot: Slot, top: f32) {
        let (_, dy) = self.screens[n].page_offset(slot);
        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.drag_scrollbar(cx, &s.what, top - s.rect.y - dy));
        self.later(Tick::ScrollEnd, 100);
    }

    fn note_identity(&self, slot: Slot, act: &Act) -> Option<(u32, i64, bool)> {
        if !matches!(slot, Slot::Pop | Slot::Bar(Island::Status)) || self.panel() != Some(&What::Home) {
            return None;
        }
        match *act {
            Act::NoteOpen(id, version) => Some((id, version, false)),
            Act::NoteRemove(id, at) => Some((id, at, true)),
            _ => None,
        }
    }

    fn move_note(&mut self, key: (u32, i64), dx: f32, pad: bool) {
        self.st.note_swipe = Some(NoteSwipe { key, dx: dx.clamp(-144.0, 144.0), pad });
        self.after(Tick::NoteFrame, 12);
    }

    pub(crate) fn cancel_note_input(&mut self) {
        let pressed = match self.grab {
            Grab::Press { note: Some(_), .. } => true,
            Grab::Press { win, slot, place, .. } => self.index(win).and_then(|n| self.screens[n].spot(slot, place)).is_some_and(|(s, _)| matches!(s.act, Act::ClearNotifications)),
            _ => false,
        };
        if pressed {
            self.let_go();
            win::capture(None);
        } else {
            self.cancel_note_swipe();
        }
    }

    pub(crate) fn cancel_note_swipe(&mut self) {
        self.cancel(Tick::EndNoteSwipe);
        if self.st.note_swipe.take().is_some() {
            self.cancel(Tick::NoteFrame);
            self.dirty |= topic::NOTES;
        }
    }

    // WM_MOUSEHWHEEL includes inertial deltas. One uninterrupted gesture
    // can target one notification only, and reversing it cancels the action.
    fn note_pan(&mut self, h: isize, delta: i32, x: i32, y: i32) {
        if delta == 0 || !matches!(self.grab, Grab::None) || self.panel() != Some(&What::Home) || self.shown.menu.is_some() {
            return;
        }
        let Some(n) = self.index(h) else { return };
        let screen = &self.screens[n];
        let (x, y) = screen.point(x, y);
        let key = screen.hit(&self.st, x, y).and_then(|(slot, place)| self.note_identity(slot, &screen.spot(slot, place?)?.0.act)).map(|(id, at, _)| (id, at));
        let current = self.st.note_swipe;
        let blocked = self.waiting(Tick::EndNoteSwipe) && current.is_none();
        if key.is_none() || current.is_some_and(|swipe| Some(swipe.key) != key) {
            self.cancel_note_swipe();
        } else if let Some(key) = key.filter(|_| !blocked) {
            self.hide_tip();
            self.move_note(key, current.map_or(0.0, |s| s.dx) + delta as f32 * 0.5, true);
        }
        self.later(Tick::EndNoteSwipe, 180);
    }

    pub(crate) fn finish_note_pan(&mut self) {
        if let Some(s) = self.st.note_swipe.filter(|s| s.pad) {
            self.cancel_note_swipe();
            if s.ready() && self.shown.menu.is_none() {
                self.dismiss_from_center(Some(s.key));
            }
        }
    }

    /// Re-evaluate the single row under the pointer once the gesture stops.
    pub(crate) fn finish_scroll(&mut self) {
        let Some((h, slot, what)) = self.scrolling.take() else {
            return;
        };
        if !matches!(self.grab, Grab::None) || self.pointer.is_some() || self.focus.is_some() {
            return;
        }
        let Some(n) = self.index(h) else {
            return;
        };
        let s = &self.screens[n];
        if s.surface(slot).is_none_or(|f| f.what != what) {
            return;
        }
        let (x, y) = self.pointer();
        let pos = s.point(x - s.m.x, y - s.m.y);
        if s.hit(&self.st, pos.0, pos.1).is_some_and(|(active, _)| active == slot) {
            self.point(n, Some(pos));
        }
    }

    fn wheel(&mut self, h: isize, delta: i32, x: i32, y: i32, mods: Modifiers) {
        let Some(n) = self.index(h) else { return };
        let (x, y) = self.screens[n].point(x, y);
        let Some((slot, place)) = self.screens[n].hit(&self.st, x, y) else {
            self.turned = WheelSteps::default();
            return;
        };
        let speaker = place.and_then(|p| self.screens[n].spot(slot, p)).is_some_and(|(spot, _)| wheel_target(&spot.act));
        if speaker && self.st.cfg.bar.wheel_volume && !self.st.sound.device.is_empty() && matches!(self.grab, Grab::None) && !mods.ctrl && !mods.alt {
            let step = if mods.shift { 1 } else { self.st.cfg.bar.volume_step };
            let steps = self.turned.turn(Instant::now(), h, slot, delta, step);
            if steps != 0 {
                self.volume(steps);
            }
            return;
        }
        if slot == Slot::Sheet && self.panel() == Some(&What::Switcher) && matches!(self.grab, Grab::None) {
            let steps = self.turned.turn(Instant::now(), h, slot, delta, 1);
            if steps != 0 {
                self.choose(-(steps as isize));
            }
            return;
        }
        self.turned = WheelSteps::default();
        let Some(surface) = self.screens[n].surface(slot) else { return };
        if matches!(surface.what, What::Island(_)) {
            return;
        }
        // A hover preview must keep its own close timer cancelled.
        let direct = !self.soft && surface.page.scrollbar().is_some();
        if direct {
            if delta == 0 || !matches!(self.grab, Grab::None) {
                return;
            }
            if self.scrolling.as_ref().is_none_or(|(win, owner, what)| (*win, *owner) != (h, slot) || *what != surface.what) {
                self.scrolling = Some((h, slot, surface.what.clone()));
            }
            // A later telemetry repaint must not reveal the previously tabbed row.
            if self.focus.is_some_and(|(win, slot_, _)| win == h && slot_ == slot) {
                self.show_focus(None);
            }
            self.reveal = false;
            // Do not chase each row with a new hover and tooltip during a swipe.
            self.point(n, None);
        }
        let scrolled = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.scroll(cx, &s.what, wheel_distance(delta, cx.st.cfg.general.scroll_percent)));
        if matches!(scrolled, Some(Ok(true))) || direct {
            self.later(Tick::ScrollEnd, 100);
        }
        if direct {
            return;
        }
        self.hover = None;
        self.point(n, Some((x, y)));
        self.point_clip();
    }
    /// Louder or quieter, and show how much.
    pub fn volume(&mut self, steps: i32) {
        if self.st.sound.device.is_empty() {
            return;
        }
        let _ = self.to.audio.send(audio::Cmd::Step(self.st.sound.device.clone(), steps));
        self.st.sound.volume = (self.st.sound.volume + steps as f32 / 100.0).clamp(0.0, 1.0);
        self.volume_shown();
    }
    pub fn mute(&mut self) {
        if self.st.sound.device.is_empty() {
            return;
        }
        self.st.sound.muted ^= true;
        let _ = self.to.audio.send(audio::Cmd::Mute(self.st.sound.device.clone(), self.st.sound.muted));
        self.volume_shown();
    }
    fn volume_shown(&mut self) {
        self.hide_tip();
        self.st.volume_until = (!matches!(self.panel(), Some(What::Quick(Quick::Volume | Quick::Main | Quick::Sound)))).then(|| Instant::now() + Duration::from_millis(1500));
        self.dirty |= topic::SOUND | topic::PILL;
    }

    // Text.

    /// The field that has the caret when nothing else does.
    fn home_field(&self) -> Option<Field> {
        match self.panel()? {
            What::Start if self.st.group_editor.is_some() => Some(Field::GroupName),
            What::Start => Some(Field::Search),
            What::Settings(Page::Find) => Some(Field::Find),
            What::Clips => Some(Field::Clips),
            What::Switcher if self.st.local_switcher => Some(Field::Filter),
            _ => None,
        }
    }
    pub fn set_field(&mut self, f: Option<Field>) {
        if self.st.field == f {
            return;
        }
        self.commit_field();
        self.st.field = f;
        if let Some(f) = f {
            self.st.drafts.entry(f).or_default();
        }
        self.dirty |= topic::EDIT;
    }
    fn place_caret(&mut self, n: usize, slot: Slot, f: Field, x: f32, select: bool) {
        let Some((left, size)) = self.screens[n].surface(slot).and_then(|s| s.page.edit(f).map(|(r, q)| (r.x + s.rect.x, q))) else { return };
        let sh = self.gfx.shared.clone();
        let Some(t) = self.st.drafts.get_mut(&f) else { return };
        let masked = (f == Field::WifiPassword).then(|| "•".repeat(t.len()));
        let position = sh.char_at(masked.as_deref().unwrap_or(&t.text), size, 400, x - left);
        t.place(position, select);
        self.dirty |= topic::EDIT;
    }
    /// Typing into a field; `true` when it changed the text.
    fn edit_key(&mut self, f: Field, k: VIRTUAL_KEY, ctrl: bool, shift: bool) -> bool {
        let host = self.link_host();
        let t = self.st.drafts.entry(f).or_default();
        let bytes = t.text.len();
        let mut pasted = false;
        match k {
            VK_LEFT => t.go(if ctrl { Move::WordLeft } else { Move::Left }, shift),
            VK_RIGHT => t.go(if ctrl { Move::WordRight } else { Move::Right }, shift),
            VK_HOME => t.go(Move::Start, shift),
            VK_END => t.go(Move::End, shift),
            VK_BACK => t.delete(if ctrl { Move::WordLeft } else { Move::Left }),
            VK_DELETE => t.delete(if ctrl { Move::WordRight } else { Move::Right }),
            VK_A if ctrl => t.select_all(),
            VK_C | VK_X | VK_INSERT if ctrl => copy_selection(f, t, k == VK_X, |s| clipboard::write(host, &clipboard::Clip::Text(s))),
            VK_V if ctrl => {
                if let Some(s) = clipboard::read_text(host) {
                    pasted = t.insert_changed(&s);
                }
            }
            _ => return false,
        }
        let changed = pasted || bytes != t.text.len();
        self.dirty |= topic::EDIT;
        changed
    }
    fn typed(&mut self, c: char, mods: Modifiers) {
        if c.is_control() || mods.shortcut() {
            return;
        }
        if self.app_index_open() && (c.is_alphanumeric() || c == '#') {
            let letter = crate::views::start::initial(c.encode_utf8(&mut [0; 4]));
            if self.st.apps.iter().any(|a| crate::views::start::initial(&a.name) == letter) {
                self.close_menu();
                self.start_letter = Some(letter);
            }
            return;
        }
        if self.shown.menu.is_some() || c == ' ' && (self.start_letter.is_some() || self.focus.is_some()) {
            return;
        }
        if self.st.field.is_none() {
            self.set_field(self.home_field());
        }
        let Some(f) = self.st.field else { return };
        self.show_focus(None);
        let changed = self.st.drafts.entry(f).or_default().insert_changed(c.encode_utf8(&mut [0; 4]));
        self.dirty |= topic::EDIT;
        if changed {
            self.edited(f);
        }
    }
    /// The text of a field is different now.
    pub fn edited(&mut self, f: Field) {
        match f {
            Field::Find => {
                self.st.settings.selected = 0;
                self.reveal = true;
                self.dirty |= topic::VIEW;
            }
            Field::Search => {
                (self.st.results, self.st.selected) = (crate::search::results(&self.st, self.st.draft(f)), 0);
                self.st.result_chosen = false;
                self.st.result_epoch = self.st.result_epoch.wrapping_add(1);
                self.reveal = !self.st.results.is_empty();
                self.cancel(Tick::Files);
                if self.st.cfg.search.files && self.st.draft(f).trim().chars().nth(1).is_some() {
                    self.after(Tick::Files, 120);
                }
                self.dirty |= topic::SEARCH;
            }
            Field::Town => {
                self.link.invalidate(crate::jobs::Feed::Towns);
                self.st.towns.clear();
                self.dirty |= topic::VIEW;
                self.later(Tick::Towns, 350);
            }
            Field::Filter => self.filter_switcher(),
            Field::Clips => self.first_clip(),
            _ => {}
        }
    }

    // The keyboard.

    fn move_pin(&mut self, key: VIRTUAL_KEY) -> bool {
        let Some((win, slot, Place::Body(from))) = self.focus else {
            return false;
        };
        let Some(n) = self.index(win) else {
            return false;
        };
        let Some(s) = self.screens[n].surface(slot) else {
            return false;
        };
        let Some((area, _)) = s.page.out.body else {
            return false;
        };
        let pins = crate::views::start::visible_pins(&self.st);
        let Some(id) = pins.get(from) else {
            return false;
        };
        if s.page.spot(Place::Body(from)).and_then(|b| b.drag.as_ref()) != Some(id) {
            return false;
        }
        let cols = crate::views::start::columns(&self.st, area.w);
        let to = pin_target(from, pins.len(), cols, key);
        let id = id.clone();
        if self.reorder_pins(&id, to) {
            // check_focus revalidates the stable app ID after repaint.
            self.focus = Some((win, slot, Place::Body(to)));
        }
        true
    }

    fn app_index_open(&self) -> bool {
        matches!(self.shown.menu.as_ref().map(|m| &m.what), Some(What::Menu(Menu::AppIndex)))
    }
    fn open_start_menu(&mut self, menu: Menu) {
        let Some((n, slot)) = self.front() else { return };
        let screen = &self.screens[n];
        let Some(s) = screen.surface(slot) else { return };
        let Some(i) = s.page.out.spots.iter().position(|b| matches!(&b.act, Act::Open(What::Menu(m)) if m == &menu)) else { return };
        let Some((_, r)) = screen.spot(slot, Place::Chrome(i)) else { return };
        self.open_menu(What::Menu(menu), screen.m.id, r.x, r.bottom());
    }

    /// The popup may close in the same frame as the catalogue changes.
    /// Resolve the new target from the visible list, never a saved index.
    fn jump_to_letter(&mut self, letter: char) {
        if self.shown.menu.is_some() || self.panel() != Some(&What::Start) || crate::views::start::searching(&self.st) {
            return;
        }
        let Some((n, slot)) = self.front() else { return };
        let Some(s) = self.screens[n].surface(slot) else { return };
        if s.what != What::Start {
            return;
        }
        let Some(place) = s
            .page
            .reading_order()
            .find(|p| matches!(p, Place::Body(_)) && s.page.spot(*p).is_some_and(|b| matches!(b.act, Act::Launch(_)) && b.drag.is_none() && crate::views::start::initial(&b.label) == letter))
        else {
            return;
        };
        let by = s.page.spot(place).unwrap().r.y - 28.0 - s.page.scroll_top();
        self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.scroll(cx, &s.what, by));
        self.focus_on(n, slot, place);
    }

    fn page_key(&mut self, key: VIRTUAL_KEY) -> bool {
        let Some((n, slot)) = self.front() else {
            return false;
        };
        let Some((area, total)) = self.screens[n].surface(slot).and_then(|s| s.page.out.body) else {
            return false;
        };
        if total <= area.h {
            return false;
        }
        let amount = match key {
            VK_HOME => -total,
            VK_END => total,
            VK_PRIOR => -area.h * 0.9,
            VK_NEXT => area.h * 0.9,
            _ => return false,
        };
        self.show_focus(None);
        self.reveal = false;
        self.point(n, None);
        self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.scroll(cx, &s.what, amount));
        crate::uia::publish(self);
        true
    }

    fn key_down(&mut self, k: u16, mods: Modifiers) {
        self.scrolling = None;
        let k = VIRTUAL_KEY(k);
        if self.st.note_swipe.is_some() || matches!(self.grab, Grab::Press { note: Some(_), .. }) {
            self.let_go();
            win::capture(None);
            if k == VK_ESCAPE {
                return;
            }
        }
        if matches!(self.grab, Grab::Widget(..) | Grab::Tile { .. }) {
            if k == VK_ESCAPE {
                self.cancel_widget_drag();
            }
            return;
        }
        let (ctrl, shift) = (mods.shortcut(), mods.shift);
        if mods.alt && matches!(k, VK_RETURN | VK_SPACE) {
            return;
        }
        if self.shown.panel.is_none() && self.shown.menu.is_none() {
            return;
        }
        let menu = self.shown.menu.is_some();
        let start = !menu && self.panel() == Some(&What::Start);
        let searching = self.panel() == Some(&What::Start) && crate::views::start::searching(&self.st);
        let editing = start && self.st.group_editor.is_some();
        let grid = start && !editing && !searching;
        // These are panel-local shortcuts. Never register them with the OS,
        // displace a pending confirmation or interrupt a drag or text editor.
        let local = !menu
            && !self.soft
            && !editing
            && !mods.alt
            && matches!(self.grab, Grab::None)
            && self.st.profile_prompt.is_none()
            && !matches!(self.st.transfer.status, crate::preferences::FileStatus::Preview(_));
        if local {
            if self.st.local_switcher && self.panel() == Some(&What::Switcher) && self.window_list_key(k, ctrl, shift) {
                return;
            }
            if k == VK_F1
                && !ctrl
                && !shift
                && matches!(self.st.field, None | Some(Field::Search | Field::Find))
                && (grid || matches!(self.panel(), Some(What::Settings(_) | What::Player | What::Home | What::Quick(Quick::Main))))
            {
                if self.panel() != Some(&What::Settings(Page::Keys)) {
                    self.open(What::Settings(Page::Keys), None, None);
                }
                return;
            }
            if k == VK_TAB && ctrl {
                if let Some(What::Settings(page)) = self.panel() {
                    let root = if *page == Page::Find { self.st.settings.last.unwrap_or(Page::General) } else { *page };
                    self.open(What::Settings(crate::views::settings::adjacent(root, shift)), None, None);
                    return;
                }
            }
            if grid && self.st.cfg.search.numbered_pins {
                if let Some(id) = numbered_pin(k, mods, crate::views::start::visible_pins(&self.st)) {
                    self.act(Act::Launch(id.into()), self.keyboard());
                    return;
                }
            }
        }
        match k {
            VK_ESCAPE if menu => return self.close_menu(),
            VK_ESCAPE if editing => return self.start_group_action(GroupAction::Cancel),
            VK_RETURN if ctrl && !shift && !menu && self.panel() == Some(&What::Settings(Page::Motion)) => return self.act(Act::PreviewMotion, self.keyboard()),
            VK_RETURN if editing && self.focus.is_none() => return self.start_group_action(GroupAction::Save),
            VK_G if ctrl && grid && shift && self.st.cfg.bar.start_groups.len() < smooth_core::groups::MAX_GROUPS => return self.start_group_action(GroupAction::Edit(GroupEditor::default())),
            VK_G if ctrl && grid => return self.open_start_menu(Menu::Groups(None)),
            VK_TAB if ctrl && grid && !self.st.cfg.bar.start_groups.is_empty() => return self.start_group_action(GroupAction::Select(self.st.next_group(shift))),
            VK_F2 if grid && self.st.selected_group().is_some() => return self.start_group_action(GroupAction::Edit(GroupEditor { original: self.st.start_group.clone(), app: None })),
            VK_F if ctrl && !menu && matches!(self.panel(), Some(What::Settings(_))) => {
                if self.panel() != Some(&What::Settings(Page::Find)) {
                    self.open(What::Settings(Page::Find), None, None);
                }
                self.show_focus(None);
                self.set_field(Some(Field::Find));
                self.st.drafts.entry(Field::Find).or_default().select_all();
                self.dirty |= topic::EDIT;
                return;
            }
            VK_ESCAPE if self.panel() == Some(&What::Settings(Page::Find)) => {
                if self.st.draft(Field::Find).is_empty() {
                    self.open(What::Settings(self.st.settings.last.unwrap_or(Page::General)), None, None);
                } else {
                    self.show_focus(None);
                    self.st.drafts.insert(Field::Find, TextBox::default());
                    self.set_field(Some(Field::Find));
                    self.edited(Field::Find);
                }
                return;
            }
            VK_UP | VK_DOWN | VK_HOME | VK_END | VK_PRIOR | VK_NEXT
                if self.panel() == Some(&What::Settings(Page::Find)) && !menu && self.focus.is_none() && (ctrl || !matches!(k, VK_HOME | VK_END)) =>
            {
                let count = self.st.settings.count(self.st.draft(Field::Find));
                let rows = self.front().and_then(|(i, slot)| self.screens[i].surface(slot)?.page.out.body).map_or(1, |(area, _)| (area.h / 52.0).floor().max(1.0) as usize);
                self.st.settings.selected = result_index(self.st.settings.selected, count, rows, k);
                self.reveal = true;
                self.dirty |= topic::VIEW;
                return;
            }
            VK_ESCAPE if !menu && self.panel() == Some(&What::Settings(Page::Profiles)) && matches!(self.st.transfer.status, crate::preferences::FileStatus::Preview(_)) => {
                self.st.transfer.cancel();
                self.dirty |= topic::VIEW;
                return;
            }
            VK_ESCAPE if self.st.profile_prompt.is_some() => {
                self.st.profile_prompt = None;
                self.dirty |= topic::VIEW;
                return;
            }
            VK_Z | VK_Y
                if ctrl
                    && !menu
                    && self.st.field.is_none()
                    && matches!(self.grab, Grab::None)
                    && matches!(self.panel(), Some(What::Settings(Page::Profiles | Page::Look | Page::Motion | Page::Bar | Page::Dock))) =>
            {
                return self.style_step(k == VK_Y || shift)
            }
            VK_ESCAPE => {
                match self.st.field {
                    Some(f) if !self.st.draft(f).is_empty() && matches!(f, Field::Search | Field::Filter | Field::Clips) => {
                        self.st.drafts.insert(f, TextBox::default());
                        self.dirty |= topic::EDIT;
                        self.edited(f);
                    }
                    Some(Field::WifiPassword) => {
                        self.set_field(None);
                        self.forget_password();
                        self.dirty |= topic::VIEW;
                    }
                    _ => self.close(true),
                }
                return;
            }
            _ if self.clips_key(k, ctrl) => return,
            VK_TAB => return self.step(if shift { -1 } else { 1 }),
            VK_L if ctrl && grid => return self.open_start_menu(Menu::AppIndex),
            VK_UP | VK_DOWN | VK_LEFT | VK_RIGHT if self.app_index_open() => {
                if self.focus.is_none() {
                    return self.step(1);
                }
                return match k {
                    VK_UP => self.go(0., -1.),
                    VK_DOWN => self.go(0., 1.),
                    VK_LEFT => self.go(-1., 0.),
                    _ => self.go(1., 0.),
                };
            }
            VK_UP | VK_DOWN if menu => return self.step(if k == VK_UP { -1 } else { 1 }),
            VK_F if ctrl && start => {
                if editing {
                    self.start_group_action(GroupAction::Cancel);
                }
                self.show_focus(None);
                self.set_field(Some(Field::Search));
                self.st.drafts.entry(Field::Search).or_default().select_all();
                self.dirty |= topic::EDIT;
                return;
            }
            VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN if ctrl && grid && self.move_pin(k) => return,
            VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT | VK_HOME | VK_END if searching && !menu && self.focus.is_none() && (ctrl || !matches!(k, VK_HOME | VK_END)) => {
                let n = self.st.results.len();
                if n > 0 {
                    let page = self.front().and_then(|(i, slot)| self.screens[i].surface(slot)?.page.out.body).map_or(1, |(area, _)| crate::views::start::results_per_page(area.h));
                    self.st.selected = result_index(self.st.selected, n, page, k);
                    self.st.result_chosen = true;
                    self.reveal = true;
                    self.dirty |= topic::SEARCH;
                }
                return;
            }
            VK_HOME | VK_END | VK_PRIOR | VK_NEXT if !menu && !searching && (self.st.field.is_none() || self.st.field == Some(Field::Search)) && self.page_key(k) => return,
            // The context menu owns input, including a held Enter. It must
            // never submit the search or edit the field underneath.
            _ if menu && self.focus.is_none() => return,
            VK_RETURN if self.focus.is_none() => {
                if searching {
                    let hit = self.st.results.get(self.st.selected).cloned();
                    if let Some(h) = hit {
                        let admin = if ctrl { crate::search::details(&self.st, &h).into_iter().map(|m| m.2).find(|a| matches!(a, Act::Admin(_))) } else { None };
                        let mut at = self.keyboard();
                        if let Some((n, slot)) = self.front() {
                            if let Some((_, r)) = self.screens[n].spot(slot, Place::Body(self.st.selected)) {
                                at.x = r.cx();
                                at.y = r.cy();
                                at.from = r;
                            }
                        }
                        self.act(admin.unwrap_or(h.act), at);
                    }
                } else if let Some(f) = self.st.field {
                    self.submit(f);
                } else if let Some(What::Welcome(n)) = self.panel() {
                    let next = if *n < 2 { Act::Open(What::Welcome(n + 1)) } else { Act::Close };
                    self.act(next, self.keyboard());
                }
                return;
            }
            VK_RETURN | VK_SPACE if self.focus.is_some() => return self.press_focus(false, mods),
            VK_APPS | VK_F10 if (k == VK_APPS || shift) && !menu => return self.press_focus(true, mods),
            _ => {}
        }
        if let (Some(f), None) = (self.st.field, self.focus) {
            if self.edit_key(f, k, ctrl, shift) {
                self.edited(f);
            }
            if !matches!(k, VK_UP | VK_DOWN) {
                return;
            }
        }
        match k {
            VK_LEFT | VK_RIGHT if self.nudge(if k == VK_LEFT { -0.05 } else { 0.05 }, shift) => {}
            VK_LEFT => self.go(-1.0, 0.0),
            VK_RIGHT => self.go(1.0, 0.0),
            VK_UP => self.go(0.0, -1.0),
            VK_DOWN => self.go(0.0, 1.0),
            _ => {}
        }
    }
    /// An action started from the keyboard happens on the open panel.
    pub fn keyboard(&self) -> At {
        let monitor = self.shown.panel.as_ref().map_or(self.st.monitor, |p| p.monitor);
        let r = self.screens.iter().find(|s| s.m.id == monitor).and_then(|s| s.island(Island::Pill)).unwrap_or_default();
        At { monitor, slot: Slot::Pop, from: r, x: r.cx(), y: r.y }
    }
    /// The surface that has the keyboard.
    pub fn front(&self) -> Option<(usize, Slot)> {
        let p = self.shown.menu.as_ref().or(self.shown.panel.as_ref())?;
        let n = self.screens.iter().position(|s| s.m.id == p.monitor)?;
        let slot = [Slot::Menu, Slot::Sheet, Slot::Pop].into_iter().find(|s| self.screens[n].surface(*s).is_some());
        Some((n, slot.or_else(|| crate::overlay::grows_from(&self.st, &p.what).map(Slot::Bar))?))
    }
    /// Move the focus along the reading order.
    fn step(&mut self, by: isize) {
        let Some((n, slot)) = self.front() else { return };
        let Some(s) = self.screens[n].surface(slot) else { return };
        let all = s.page.order();
        if all.is_empty() {
            return;
        }
        let now = self.focus.filter(|f| f.1 == slot).and_then(|f| all.iter().position(|p| *p == f.2));
        let next = match now {
            Some(i) => (i as isize + by).rem_euclid(all.len() as isize) as usize,
            None if by > 0 && s.what == What::Quick(Quick::Tray) => {
                let at = first_tray(s.page.reading_order().filter_map(|p| Some((p, &s.page.spot(p)?.act))));
                at.and_then(|p| all.iter().position(|v| *v == p)).unwrap_or(0)
            }
            None if by < 0 => all.len() - 1,
            // From a field to what comes after it.
            None => {
                let field = self.st.field.and_then(|f| all.iter().position(|p| matches!(s.page.spot(*p).map(|s| &s.act), Some(Act::Field(g)) if *g == f)));
                field.map_or(0, |i| (i + 1) % all.len())
            }
        };
        self.focus_on(n, slot, all[next]);
    }
    /// Move the focus to the nearest place in a direction.
    fn go(&mut self, dx: f32, dy: f32) {
        let Some((n, slot)) = self.front() else { return };
        let Some(s) = self.screens[n].surface(slot) else { return };
        let all: Vec<(Place, Rect)> = s.page.reading_order().filter_map(|p| Some((p, s.page.place(p)?))).collect();
        let here = match self.focus.filter(|f| f.1 == slot).and_then(|f| s.page.place(f.2)) {
            Some(r) => r,
            None => match self.st.field.and_then(|f| s.page.edit(f)) {
                Some((r, _)) => r,
                None => return self.step(1),
            },
        };
        let best = all
            .into_iter()
            .filter_map(|(p, r)| {
                let (ox, oy) = (r.cx() - here.cx(), r.cy() - here.cy());
                let (along, across) = if dx != 0.0 { (ox * dx, (oy.abs() - (r.h + here.h) / 2.0).max(0.0)) } else { (oy * dy, (ox.abs() - (r.w + here.w) / 2.0).max(0.0)) };
                let edge = if dx != 0.0 { along - (r.w + here.w) / 2.0 } else { along - (r.h + here.h) / 2.0 };
                (edge > -4.0 && along > 1.0).then(|| (p, edge.max(0.0) + across * 3.0 + if dx != 0.0 { oy.abs() } else { ox.abs() } * 0.2))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((p, _)) = best {
            self.focus_on(n, slot, p);
        }
    }
    fn focus_on(&mut self, n: usize, slot: Slot, p: Place) {
        let act = self.screens[n].spot(slot, p).map(|s| s.0.act.clone());
        if let Some(Act::Field(f)) = act {
            // A field shows its own caret.
            self.show_focus(None);
            self.set_field(Some(f));
            return;
        }
        if self.st.field.is_some() && self.st.field != self.home_field() {
            self.set_field(None);
        }
        self.show_focus(Some((self.screens[n].input, slot, p)));
    }
    /// One transition owns both the keyboard target and its composition
    /// visual. The bar survives popup changes so dropping the ID alone
    /// would leave an orphaned outline on the previous button.
    pub fn show_focus(&mut self, f: Option<(isize, Slot, Place)>) {
        let changed = self.focus != f;
        if !changed && f.is_none() {
            return;
        }
        if let Some((w, slot, _)) = self.focus.filter(|o| f.is_none_or(|n| (n.0, n.1) != (o.0, o.1))) {
            if let Some(n) = self.index(w) {
                let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.focus(cx, &s.what, None));
            }
        }
        self.focus = f;
        if changed {
            self.focus_target = None;
        }
        if let Some((w, slot, p)) = f {
            if let Some(n) = self.index(w) {
                let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.focus(cx, &s.what, Some(p)));
                if changed {
                    self.focus_target = self.screens[n].spot(slot, p).map(|(s, _)| FocusTarget::new(&s.act, &s.label, &s.detail));
                }
            }
        }
        if changed {
            crate::uia::focused(self);
        }
    }
    fn press_focus(&mut self, menu: bool, mods: Modifiers) {
        let Some((w, slot, p)) = self.focus else { return };
        let Some(n) = self.index(w) else { return };
        let Some((s, r)) = self.screens[n].spot(slot, p).map(|(s, r)| (s.clone(), r)) else { return };
        // Shift+F10 opens the normal menu, never the Shift+right click action (End task).
        let act = if menu {
            match &s.alt {
                Act::BackgroundMenu(id) if mods.shortcut() => Act::Open(What::Menu(Menu::TrayIcon(id.clone()))),
                _ => s.alt,
            }
        } else {
            tray_gesture(s.act, mods)
        };
        let (x, y) = if matches!(act, Act::Tray(_) | Act::TrayMenu(_)) { r.center_point() } else { (r.x, r.bottom()) };
        self.act(act, At { monitor: self.screens[n].m.id, slot, from: r, x, y });
    }
    /// Arrow keys on a slider change it.
    fn nudge(&mut self, by: f32, shift: bool) -> bool {
        let Some((w, slot, p)) = self.focus else { return false };
        let Some(n) = self.index(w) else { return false };
        let Some((Act::Slide(s), v)) = self.screens[n].spot(slot, p).map(|(s, _)| (s.act.clone(), s.value)) else { return false };
        if s == Slide::Volume {
            let step = if shift { 1 } else { i32::from(self.st.cfg.bar.volume_step) };
            self.volume(if by > 0.0 { step } else { -step });
            return true;
        }
        let r = s.range();
        let delta = if shift {
            1
        } else if matches!(s, Slide::Timing { .. }) {
            r.large
        } else {
            r.small
        };
        // Several key events can arrive before the next paint.
        let current = s.visual_value(&self.st.cfg).unwrap_or_else(|| r.value(v));
        let next = r.fraction(f32::from(current) + by.signum() * f32::from(delta));
        self.slide_to(&s, next);
        self.slide_end(&s);
        true
    }
    pub fn focus_setting(&mut self) {
        let Some((page, y)) = self.st.settings.focus.take() else { return };
        if self.panel() != Some(&What::Settings(page)) || self.shown.menu.is_some() {
            return;
        }
        let Some((n, slot)) = self.front() else { return };
        let Some(s) = self.screens[n].surface(slot) else { return };
        let place = s.page.reading_order().find(|p| matches!(p, Place::Body(_)) && s.page.spot(*p).is_some_and(|b| (y..y + 94.0).contains(&b.r.cy())));
        if let Some(p) = place {
            self.focus_on(n, slot, p);
        }
    }
    /// After repainting: places have new numbers or are gone, and pages may be new.
    pub fn check_focus(&mut self) {
        // A list changed under its chrome: a place kept by number would be another control.
        let swapped: Vec<(isize, Slot)> = self.screens.iter_mut().flat_map(|s| s.swapped().into_iter().map(move |slot| (s.input, slot))).collect();
        if let Some((w, slot, p)) = self.focus {
            let same = self
                .index(w)
                .and_then(|n| self.screens[n].spot(slot, p))
                .is_some_and(|(spot, _)| self.focus_target.as_ref().is_some_and(|target| target.matches(&spot.act, &spot.label, &spot.detail)));
            if !same {
                self.show_focus(None);
            }
        }
        if self.hover.is_some_and(|h| swapped.contains(&(h.0, h.1))) {
            self.hover = None;
        }
        if let Some(letter) = self.start_letter.take() {
            self.jump_to_letter(letter);
        }
        if std::mem::take(&mut self.focus_tray) && self.panel() == Some(&What::Quick(Quick::Main)) && self.shown.menu.is_none() {
            if let Some((n, slot)) = self.front() {
                let p = self.screens[n].surface(slot).and_then(|s| first_tray(s.page.reading_order().filter_map(|p| Some((p, &s.page.spot(p)?.act)))));
                if let Some(p) = p {
                    self.focus_on(n, slot, p);
                }
            }
        } else if self.focus.is_some() {
            // The same control can move after a resize. Reposition its
            // outline without raising another accessibility focus event.
            self.show_focus(self.focus);
        }
        if let (Some((w, x, y)), Grab::None) = (self.pointer, &self.grab) {
            if let Some(n) = self.index(w) {
                let over = self.hover;
                let hit = self.screens[n].hit(&self.st, x, y).map(|(s, p)| (w, s, p));
                let changed_owner = match (self.panel(), hit) {
                    (Some(What::Windows(id)), Some((_, Slot::Bar(Island::Apps), Some(p)))) if self.soft => {
                        let spot = self.screens[n].spot(Slot::Bar(Island::Apps), p);
                        !matches!(spot,Some((s,_)) if matches!(&s.act,Act::App(next) if next==id))
                    }
                    _ => false,
                };
                if changed_owner && !self.waiting(Tick::Tip) && !self.waiting(Tick::Unhover) {
                    self.hover = None;
                    self.point(n, Some((x, y)));
                } else if hit == over {
                    if let Some((_, slot, place)) = over {
                        let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| s.page.hover(cx, &s.what, place));
                        // A track, window list or charge level can change without moving the mouse.
                        if let (Some(p), Some(tip)) = (place, self.shown.tip.as_mut()) {
                            if let Some((spot, r)) = self.screens[n].spot(slot, p) {
                                if let Some(label) = spot.tip.as_ref() {
                                    let anchor = r.offset(spot.tip_dx, 0.0);
                                    if tip.from != anchor || !matches!(&tip.what, What::Tip(text) if text == label) {
                                        tip.from = anchor;
                                        tip.what = What::Tip(label.clone());
                                        self.dirty |= topic::VIEW;
                                    }
                                } else {
                                    self.hide_tip();
                                }
                            }
                        }
                    }
                } else {
                    self.point(n, Some((x, y)));
                }
            }
        }
        if self.st.field.is_some() {
            if let Some((n, slot)) = self.front() {
                let s = &self.screens[n];
                if let Some(r) = s.surface(slot).and_then(|f| Some(f.page.caret()?.offset(f.rect.x, f.rect.y))) {
                    let r = crate::surface::px(r, s.scale);
                    win::caret(s.input, r.x as i32, r.y as i32, r.h as i32);
                }
            }
        }
    }

    // Keys pressed anywhere, from the hook.

    pub fn key(&mut self, k: keys::Key) {
        use keys::Key;
        let toggle = |a: &mut App, w: What| {
            if a.panel() == Some(&w) && !a.soft {
                a.close(true)
            } else {
                a.open(w, Some(a.here()), None)
            }
        };
        match k {
            Key::Win | Key::Search => toggle(self, What::Start),
            Key::ScreenClip => {
                if self.smooth_start_active() {
                    self.open_screen_clip();
                }
            }
            Key::Clips => toggle(self, What::Clips),
            Key::Quick => toggle(self, What::Quick(Quick::Main)),
            Key::Tray => {
                self.open(What::Quick(Quick::Main), Some(self.here()), None);
                // The icons only have places once Quick settings has been painted.
                self.focus_tray = true;
            }
            Key::App(n, new) => {
                // Counted along the bar of the main screen, whatever the others show.
                let at = At { monitor: self.st.main, ..self.keyboard() };
                if let Some(id) = self.st.tasks_on(at.monitor).get(n).map(|t| t.id.clone()) {
                    self.act(if new { Act::NewWindow(id) } else { Act::App(id) }, at);
                }
            }
            Key::VolumeUp => self.volume(2),
            Key::VolumeDown => self.volume(-2),
            Key::Mute => self.mute(),
            Key::Switch(back) => {
                if self.st.local_switcher {
                    self.end_switch();
                }
                if self.switch_all.is_empty() {
                    self.refresh_windows(false);
                    self.switch_all = self.st.wins.iter().map(WindowTarget::from).collect();
                    self.st.switch = self.switch_all.clone();
                    self.st.switch_index = 0;
                    self.st.drafts.remove(&Field::Filter);
                    // A quick press switches at once, without showing anything.
                    self.after(Tick::Switcher, 90);
                }
                self.choose(if back { -1 } else { 1 });
            }
            Key::SwitchKey(k) if !self.st.local_switcher && !self.switch_all.is_empty() => self.switch_key(VIRTUAL_KEY(k)),
            Key::SwitchKey(_) => {}
            Key::SwitchDone if self.st.local_switcher => {}
            Key::SwitchDone => {
                let to = self.st.switch.get(self.st.switch_index).copied();
                self.end_switch();
                if let Some(h) = to {
                    self.activate_target(h);
                }
            }
        }
    }
    fn choose(&mut self, by: isize) {
        let n = self.st.switch.len();
        if n > 0 {
            self.select_switcher((self.st.switch_index as isize + by).rem_euclid(n as isize) as usize);
        }
    }
    /// An ordinary focused panel. No global Alt+Tab hook or injected keys.
    pub(crate) fn window_list(&mut self, monitor: Option<isize>) {
        self.cancel_switcher();
        self.refresh_windows(false);
        self.st.local_switcher = true;
        self.switch_all.extend(self.st.wins.iter().map(WindowTarget::from));
        self.st.update_switch_filter(&self.switch_all, false);
        self.open(What::Switcher, monitor, None);
        self.set_field(Some(Field::Filter));
    }

    fn window_list_key(&mut self, k: VIRTUAL_KEY, ctrl: bool, shift: bool) -> bool {
        let activate = |a: &mut Self, index: usize| {
            if let Some(window) = a.st.switch.get(index).copied() {
                a.act(Act::Window(window), a.keyboard());
            }
        };
        match k {
            VK_F if ctrl && !shift => {
                self.show_focus(None);
                self.set_field(Some(Field::Filter));
                self.st.drafts.entry(Field::Filter).or_default().select_all();
                self.dirty |= topic::EDIT;
            }
            VIRTUAL_KEY(0x31..=0x39) if ctrl && !shift => {
                if let Some(i) = self.switch_grid().and_then(|g| g.number((k.0 - VK_1.0) as usize)) {
                    activate(self, i);
                }
            }
            VK_PRIOR | VK_NEXT => {
                self.show_focus(None);
                self.go_switcher(k == VK_NEXT, true);
            }
            VK_HOME | VK_END if ctrl => {
                self.show_focus(None);
                self.select_switcher(if k == VK_HOME { 0 } else { self.st.switch.len().saturating_sub(1) });
            }
            _ if self.focus.is_some() => return false,
            VK_UP | VK_DOWN => self.go_switcher(k == VK_DOWN, false),
            VK_LEFT | VK_RIGHT if !shift && self.st.draft(Field::Filter).is_empty() => self.choose(if k == VK_LEFT { -1 } else { 1 }),
            VK_TAB if ctrl => self.choose(if shift { -1 } else { 1 }),
            VK_RETURN => activate(self, self.st.switch_index),
            _ => return false,
        }
        true
    }

    pub fn open_switcher(&mut self) {
        if keys::SWITCHING.load(Relaxed) && !self.switch_all.is_empty() {
            self.open(What::Switcher, Some(self.here()), None);
        }
    }
    pub(crate) fn cancel_switcher(&mut self) {
        self.cancel(Tick::Switcher);
        keys::SWITCHING.store(false, Relaxed);
        self.st.switch.clear();
        self.st.switch_index = 0;
        self.st.local_switcher = false;
        self.st.drafts.remove(&Field::Filter);
        self.switch_all.clear();
        self.switch_cursor = None;
    }
    pub fn end_switch(&mut self) {
        if self.panel() == Some(&What::Switcher) {
            self.close(false);
        } else {
            self.cancel_switcher();
        }
    }
    fn switch_key(&mut self, k: VIRTUAL_KEY) {
        let filter = !self.st.draft(Field::Filter).is_empty();
        match k {
            VK_ESCAPE => return self.end_switch(),
            VK_LEFT => return self.choose(-1),
            VK_RIGHT => return self.choose(1),
            VK_UP | VK_DOWN => return self.go_switcher(k == VK_DOWN, false),
            VK_PRIOR | VK_NEXT => return self.go_switcher(k == VK_NEXT, true),
            VK_HOME => return self.select_switcher(0),
            VK_END => return self.select_switcher(self.st.switch.len().saturating_sub(1)),
            VK_DELETE => {
                if let Some(h) = self.st.switch.get(self.st.switch_index).copied() {
                    if self.panel() != Some(&What::Switcher) {
                        // An early Delete before the first frame cannot target
                        // a window the user has not seen yet.
                        return;
                    }
                    self.close_current(h);
                    self.st.switch.retain(|x| *x != h);
                    self.switch_all.retain(|x| *x != h);
                    self.st.switch_index = self.st.switch_index.min(self.st.switch.len().saturating_sub(1));
                    self.dirty |= topic::VIEW;
                }
                return;
            }
            VK_RETURN => return self.key(keys::Key::SwitchDone),
            VIRTUAL_KEY(0x31..=0x39) if !filter => {
                let digit = (k.0 - VK_1.0) as usize;
                if let Some(i) = self.switch_grid().and_then(|g| g.number(digit)) {
                    self.st.switch_index = i;
                    self.key(keys::Key::SwitchDone);
                }
                return;
            }
            VK_BACK => self.st.drafts.entry(Field::Filter).or_default().delete(Move::Left),
            _ => {
                let c = unsafe { char::from_u32(MapVirtualKeyW(k.0 as u32, MAPVK_VK_TO_CHAR) & 0xffff) };
                let Some(c) = c.filter(|c| c.is_alphanumeric() || *c == ' ') else { return };
                self.st.drafts.entry(Field::Filter).or_default().insert(&c.to_lowercase().to_string());
            }
        }
        self.filter_switcher();
    }
    fn switch_grid(&self) -> Option<crate::views::switcher::Grid> {
        let monitor = self.shown.panel.as_ref().filter(|p| p.what == What::Switcher).map_or_else(|| self.here(), |p| p.monitor);
        let s = self.screens.iter().find(|s| s.m.id == monitor).or_else(|| self.screens.first())?;
        Some(crate::views::switcher::layout(&self.st, s.ctx))
    }
    fn select_switcher(&mut self, i: usize) {
        if i < self.st.switch.len() && self.st.switch_index != i {
            self.st.switch_index = i;
            // Do not let a synthetic pointer event reselect the same spot
            // after a page change until the user actually moves the mouse.
            self.switch_cursor = Some(self.pointer());
            self.hide_tip();
            self.dirty |= topic::VIEW;
        }
    }
    pub(crate) fn go_switcher(&mut self, down: bool, page: bool) {
        if let Some(g) = self.switch_grid() {
            self.select_switcher(g.move_by(self.st.switch_index, down, page));
        }
    }
    fn filter_switcher(&mut self) {
        self.st.update_switch_filter(&self.switch_all, false);
        self.switch_cursor = Some(self.pointer());
        self.hide_tip();
        self.dirty |= topic::VIEW | topic::EDIT;
        if self.waiting(Tick::Switcher) {
            self.later(Tick::Switcher, 0);
        }
    }

    /// Put a panel that opened by itself under the user's control.
    fn keep_open(&mut self, h: isize) {
        self.soft = false;
        self.cancel(Tick::Unhover);
        if !self.run.hands_off {
            win::focus(h);
        }
    }

    // Dragging from other programs.

    pub fn dragged(&mut self, h: isize, at: Option<(i32, i32)>) {
        if !self.run.accepts_drops(&self.st.cfg) {
            return;
        }
        let Some(n) = self.index(h) else { return };
        match at {
            Some((x, y)) => {
                self.at_the_edge(n);
                let (x, y) = self.screens[n].point(x, y);
                let on_pill = matches!(self.screens[n].hit(&self.st, x, y), Some((Slot::Bar(Island::Pill), _)));
                if on_pill && self.shown.panel.is_none() && self.st.cfg.home.stash {
                    (self.st.tab, self.st.day) = (Tab::Stash, self.st.today());
                    if let (m, Some(r)) = (self.screens[n].m.id, self.screens[n].island(Island::Pill)) {
                        self.open_soft(What::Home, m, r);
                    }
                }
                self.cancel(Tick::Unhover);
            }
            None => self.after(Tick::Unhover, 350),
        }
    }
    pub fn dropped(&mut self, _h: isize, files: Vec<String>, text: Option<String>) {
        if !self.run.accepts_drops(&self.st.cfg) {
            return;
        }
        use smooth_core::stash::StashKind;
        if !files.is_empty() {
            self.keep(StashKind::Files(files));
        } else if let Some(t) = text.filter(|t| !t.trim().is_empty()) {
            self.keep(StashKind::Text(t));
        }
        self.after(Tick::Unhover, 1200);
    }
    /// Asked for by a screen reader.
    pub fn asked(&mut self, h: isize, id: usize, serial: u64, what: Ask) {
        let Some((slot, place)) = crate::uia::decode(id) else { return };
        let Some(n) = self.index(h) else { return };
        if matches!(slot,Slot::Bar(i) if !self.screens[n].side.shows(i)) {
            return;
        }
        let Some((s, r)) = self.screens[n].spot(slot, place).map(|(s, r)| (s.clone(), r)) else { return };
        if !crate::uia::current(h, id, serial, &s, self.st.result_epoch) {
            return;
        }
        let view = self.screens[n].surface(slot).map(|s| &s.what);
        if match slot {
            Slot::Menu => self.shown.menu.as_ref().map(|m| &m.what) != view,
            Slot::Sheet | Slot::Pop => self.shown.menu.is_some() || self.panel() != view,
            Slot::Bar(_) => false,
        } {
            return;
        }
        match (what, &s.act) {
            (Ask::Focus, _) => self.focus_on(n, slot, place),
            (Ask::Value(v), Act::Slide(x)) => {
                self.slide_to(x, v);
                self.slide_end(x);
            }
            (Ask::Text(t), Act::Field(f)) => {
                self.set_field(Some(*f));
                self.st.drafts.insert(*f, TextBox::new(&t));
                self.dirty |= topic::EDIT;
                self.edited(*f);
            }
            (Ask::Press, _) => self.act(s.act, At { monitor: self.screens[n].m.id, slot, from: r, x: r.x, y: r.bottom() }),
            _ => {}
        }
    }

    /// Keep the preview clear of the sampled pixel.
    pub fn cursor_tip(&mut self, text: String, x: i32, y: i32) {
        let id = util::monitor_at(x, y);
        let Some(s) = self.screens.iter().find(|s| s.m.id == id) else { return };
        let (ux, uy) = s.point(x - s.m.x, y - s.m.y);
        let side = if ux + 180.0 > s.ctx.w { -90.0 } else { 90.0 };
        self.shown.picker = Some(Panel { what: What::Tip(text), monitor: id, from: rect(ux + side - 20.0, uy + 10.0, 40.0, 20.0) });
        self.dirty |= topic::VIEW;
    }
}

fn result_index(current: usize, count: usize, page: usize, key: VIRTUAL_KEY) -> usize {
    let last = count.saturating_sub(1);
    let at = current.min(last);
    match key {
        VK_UP if at == 0 => last,
        VK_DOWN if at == last => 0,
        VK_UP => at - 1,
        VK_DOWN => at + 1,
        VK_PRIOR => at.saturating_sub(page),
        VK_NEXT => at.saturating_add(page).min(last),
        VK_HOME => 0,
        VK_END => last,
        _ => at,
    }
}

fn pin_target(current: usize, count: usize, cols: usize, key: VIRTUAL_KEY) -> usize {
    let last = count.saturating_sub(1);
    match key {
        VK_UP if current >= cols => current - cols,
        VK_DOWN if cols != 0 && current / cols < last / cols => current.saturating_add(cols).min(last),
        VK_LEFT => current.saturating_sub(1),
        VK_RIGHT => current.saturating_add(1).min(last),
        _ => current,
    }
}

#[test]
fn start_keys_reach_the_last_result_and_reorder_an_incomplete_grid() {
    assert_eq!(result_index(6, 202, 7, VK_DOWN), 7);
    assert_eq!(result_index(0, 202, 7, VK_UP), 201);
    assert_eq!(result_index(201, 202, 7, VK_DOWN), 0);
    assert_eq!(result_index(198, 202, 6, VK_NEXT), 201);
    assert_eq!(result_index(7, 202, 6, VK_PRIOR), 1);
    assert_eq!(result_index(3, 202, 6, VK_END), 201);
    assert_eq!(result_index(3, 0, 6, VK_DOWN), 0);
    assert_eq!(pin_target(5, 8, 6, VK_DOWN), 7);
    assert_eq!(pin_target(3, 8, 6, VK_UP), 3);
    assert_eq!(pin_target(6, 8, 6, VK_UP), 0);
    assert_eq!(pin_target(7, 8, 6, VK_RIGHT), 7);
}

fn first_tray<'a>(mut spots: impl Iterator<Item = (Place, &'a Act)>) -> Option<Place> {
    spots.find_map(|(p, a)| matches!(a, Act::Tray(_) | Act::Background(_) | Act::Promoted(_)).then_some(p))
}

fn tray_destination(visible: bool, toggle: bool, body: bool, on: bool, destination: Option<&str>) -> Option<TrayDrop> {
    if toggle {
        Some(if visible { TrayDrop::Hide } else { TrayDrop::Pin })
    } else if let Some(id) = destination {
        Some(TrayDrop::At(id.into()))
    } else if visible && body {
        Some(TrayDrop::Hide)
    } else if !visible && on {
        Some(TrayDrop::Pin)
    } else {
        None
    }
}

#[test]
fn moving_an_icon_ignores_chrome_and_empty_space_and_preserves_neighbors() {
    assert_eq!(tray_destination(true, false, false, false, None), None);
    assert_eq!(tray_destination(true, false, true, false, None), Some(TrayDrop::Hide));
    assert_eq!(tray_destination(true, true, false, true, None), Some(TrayDrop::Hide));
    assert_eq!(tray_destination(false, true, false, false, None), Some(TrayDrop::Pin));
    assert_eq!(tray_destination(false, false, false, true, None), Some(TrayDrop::Pin));
    for shown in [true, false] {
        assert_eq!(tray_destination(shown, false, false, true, Some("neighbor")), Some(TrayDrop::At("neighbor".into())));
    }
    let buttons = [(Place::Chrome(0), Act::NativeTray), (Place::Body(0), Act::PinBackground("x".into())), (Place::Body(1), Act::Background("x".into()))];
    assert_eq!(first_tray(buttons.iter().map(|(p, a)| (*p, a))), Some(Place::Body(1)));
}

fn pointer_moved(origin: &mut Option<(i32, i32)>, at: (i32, i32)) -> bool {
    match *origin {
        Some(start) if (at.0 - start.0).abs().max((at.1 - start.1).abs()) <= 4 => false,
        Some(_) => {
            *origin = None;
            true
        }
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeric_shortcuts_respect_the_visible_order_and_do_not_handle_altgr() {
        let mut pins: Vec<_> = (1..=10).map(|i| format!("app-{i}")).collect();
        let ctrl = Modifiers { ctrl: true, ..Default::default() };
        assert_eq!(numbered_pin(VK_1, ctrl, &pins), Some("app-1"));
        assert_eq!(numbered_pin(VK_9, ctrl, &pins), Some("app-9"));
        pins.swap(0, 9);
        assert_eq!(numbered_pin(VK_1, ctrl, &pins), Some("app-10"));
        assert_eq!(numbered_pin(VK_0, ctrl, &pins), None);
        assert_eq!(numbered_pin(VK_4, ctrl, &pins[..3]), None);
        for mods in [Modifiers::default(), Modifiers { alt: true, ..ctrl }, Modifiers { shift: true, ..ctrl }] {
            assert_eq!(numbered_pin(VK_1, mods, &pins), None);
        }
    }

    #[test]
    fn disabled_and_stopped_middle_click_targets_do_nothing() {
        let one = || Arc::from([WindowTarget { hwnd: 2, pid: 3 }]);
        for action in [MiddleAction::Windows, MiddleAction::Close, MiddleAction::Off] {
            assert!(matches!(app_middle(action, "id".into(), Arc::from([])), Act::None));
        }
        assert!(matches!(app_middle(MiddleAction::Off, "id".into(), one()), Act::None));
        assert!(matches!(app_middle(MiddleAction::NewWindow, "id".into(), Arc::from([])), Act::NewWindow(_)));
        assert!(matches!(app_middle(MiddleAction::Windows, "id".into(), one()), Act::Windows(_)));
        assert!(matches!(app_middle(MiddleAction::Close, "id".into(), one()), Act::CloseApp(..)));
    }

    #[test]
    fn vpn_button_tracks_the_exact_profile_and_active_session() {
        use smooth_platform::vpn::{Profile, Status};
        let action = |id, status| Act::Vpn(Arc::new(Profile { name: "Office".into(), id, shared: false, status }));
        let click = FocusTarget::new(&action(4, Status::Offline), "Connect", "");
        assert!(click.matches(&action(4, Status::Offline), "Connect", ""));
        assert!(!click.matches(&action(5, Status::Offline), "Connect", ""));
        assert!(!click.matches(&action(4, Status::Online(12)), "Connect", ""));
        let previous = FocusTarget::new(&action(4, Status::Online(11)), "Disconnect", "");
        assert!(!previous.matches(&action(4, Status::Online(12)), "Disconnect", ""));
    }

    #[test]
    fn tray_focus_cannot_jump_to_another_button_at_the_same_position() {
        let arrow = FocusTarget::new(&Act::Win10Tray, "Hidden", "");
        assert!(arrow.matches(&Act::Win10Tray, "Hidden", ""));
        assert!(!arrow.matches(&Act::Background("first".into()), "Hidden", ""));
        let icon = FocusTarget::new(&Act::Background("first".into()), "Chat", "");
        assert!(icon.matches(&Act::Background("first".into()), "Chat (1)", ""));
        assert!(!icon.matches(&Act::Background("second".into()), "Chat", ""));
        assert!(!icon.matches(&Act::Win10Tray, "Chat", ""));
        assert!(!icon.matches(&Act::PinBackground("first".into()), "Chat", ""));
    }

    #[test]
    fn keep_the_same_tab_but_never_activate_a_replacement_app() {
        let control = FocusTarget::new(&Act::Close, "Close", "");
        assert!(control.matches(&Act::Close, "Close", ""));
        assert!(!control.matches(&Act::Close, "Another label", ""));
        let item = FocusTarget::new(&Act::Launch("one".into()), "Editor", "");
        assert!(!item.matches(&Act::Launch("two".into()), "Editor", ""));
    }

    #[test]
    fn cut_needs_a_successful_copy_and_skips_passwords_entirely() {
        let mut text = TextBox::new("one 👁");
        text.select_all();
        copy_selection(Field::WifiPassword, &mut text, true, |_| panic!("password copied"));
        copy_selection(Field::Find, &mut text, true, |_| false);
        assert_eq!(text.selected(), "one 👁");
        copy_selection(Field::Find, &mut text, false, |s| s == "one 👁");
        assert_eq!(text.selected(), "one 👁");
        copy_selection(Field::Find, &mut text, true, |s| s == "one 👁");
        assert!(text.is_empty());
    }
    #[test]
    fn preview_actions_cannot_cross_sessions_or_tracks() {
        use smooth_platform::media::{Button, Cmd};
        for new in [Cmd::Preview(5, Button::Next), Cmd::Control(5, Button::Next), Cmd::Preview(4, Button::Pause)] {
            let original = Act::Media(Cmd::Preview(4, Button::Next));
            let hit = FocusTarget::new(&original, "Next", "");
            assert!(hit.matches(&original, "Next", ""));
            assert!(!hit.matches(&Act::Media(new), "Next", ""));
        }
        let hit = FocusTarget::new(&Act::Media(Cmd::Control(8, Button::Pause)), "Pause", "");
        assert!(!hit.matches(&Act::Media(Cmd::Control(9, Button::Pause)), "Pause", ""));
    }
    #[test]
    fn closing_a_group_never_expands_after_the_press() {
        let mut st = State::new(Default::default(), smooth_platform::util::SystemLook::preview(true));
        st.cfg.bar.choose_middle(MiddleAction::Close);
        let app = "editor";
        let action = |st: &State, button| {
            let mut act = Act::App(app.into());
            bind_middle(st, 1, Slot::Bar(Island::Apps), button, &mut act);
            act
        };
        let open = |st: &mut State, hwnd| {
            st.wins.push(wins::Win { hwnd, title: "Doc".into(), aumid: app.into(), exe: String::new(), pid: 8, minimized: false, monitor: 1 });
            st.owner.insert(hwnd, app.to_string());
        };
        open(&mut st, 1);
        assert!(matches!(action(&st, Button::Left), Act::App(_)));
        assert!(matches!(action(&st, Button::Right), Act::App(_)));
        let old = FocusTarget::new(&action(&st, Button::Middle), "", "");
        let menu = |st: &State| Act::CloseApp(app.into(), st.window_targets(app, 1));
        assert!(old.matches(&menu(&st), "", ""));
        open(&mut st, 2);
        assert!(!old.matches(&action(&st, Button::Middle), "", ""));
        let group = FocusTarget::new(&menu(&st), "", "");
        st.wins.reverse();
        assert!(group.matches(&menu(&st), "", ""));
        st.wins[0].pid += 1;
        assert!(!group.matches(&menu(&st), "", ""));
        st.wins.remove(0);
        assert!(!group.matches(&menu(&st), "", ""));
        assert!(old.matches(&menu(&st), "", ""));
        st.cfg.bar.choose_middle(MiddleAction::NewWindow);
        assert!(!old.matches(&action(&st, Button::Middle), "", ""));
        assert_ne!(crate::views::topics(&What::Menu(Menu::App(app.into()))) & topic::APPS, 0);
    }
    #[test]
    fn end_confirmation_is_bound_to_one_question() {
        let question = || Act::ConfirmEnd(std::sync::Arc::new(EndRequest { name: "Editor".into(), targets: vec![] }));
        let original = question();
        let target = FocusTarget::new(&original, "End task", "");
        assert!(target.matches(&original, "End task", ""));
        assert!(!target.matches(&question(), "End task", ""));
    }
    #[test]
    fn refresh_between_press_and_release_keeps_the_exact_target() {
        let f = |act| FocusTarget::new(&act, "A", "");
        let first = WindowTarget { hwnd: 1, pid: 7 };
        let other = WindowTarget { hwnd: 2, ..first };
        let reused = WindowTarget { pid: 9, ..first };
        assert!(!f(Act::CloseWindow(first)).matches(&Act::CloseWindow(other), "A", ""));
        assert!(!f(Act::Window(first)).matches(&Act::CloseWindow(first), "A", ""));
        assert!(!f(Act::CloseWindow(first)).matches(&Act::CloseWindow(reused), "A", ""));
        assert!(!f(Act::Window(first)).matches(&Act::Window(reused), "A", ""));
        assert!(f(Act::Window(first)).matches(&Act::Window(first), "New tab title", ""));
        assert!(!f(Act::NoteRemove(3, -33)).matches(&Act::NoteRemove(3, 42), "A", ""));
        assert!(!f(Act::Toggle(What::Start)).matches(&Act::Toggle(What::Home), "A", ""));
        assert!(!f(Act::Close).matches(&Act::Quit, "A", ""));
        assert!(f(Act::Slide(Slide::Corners)).matches(&Act::Slide(Slide::Corners), "10 px", ""));
        assert!(!f(Act::Slide(Slide::Blur(None))).matches(&Act::Slide(Slide::Blur(Some(Island::Cpu))), "A", ""));
        let set = Act::Set(std::rc::Rc::new(|_| {}));
        assert!(!FocusTarget::new(&set, "Off", "Motion").matches(&set, "Off", "Blur"));
    }

    #[test]
    fn wheel_deltas_stay_with_the_same_gesture() {
        let mut wheel = WheelSteps::default();
        let t = Instant::now();
        let speaker = Slot::Bar(Island::Status);
        for amount in [15, 30, 45] {
            assert_eq!(wheel.turn(t, 1, speaker, amount, 2), 0);
        }
        assert_eq!(wheel.turn(t, 1, speaker, 30, 2), 2);
        assert_eq!(wheel.turn(t, 1, speaker, -240, 2), -4);
        for (window, slot, delta, step) in [(1, speaker, 90, 2), (1, speaker, -90, 2), (1, speaker, -90, 1), (2, speaker, -90, 1), (2, Slot::Pop, -90, 1)] {
            assert_eq!(wheel.turn(t, window, slot, delta, step), 0);
        }
        assert_eq!(wheel.turn(t + Duration::from_secs(1), 2, Slot::Pop, -90, 1), 0);
        assert_eq!(wheel.turn(t + Duration::from_secs(1), 2, Slot::Pop, -30, 1), -1);
        assert_eq!(wheel.turn(t + Duration::from_secs(1), 2, Slot::Pop, 120, 5), 5);
    }

    #[test]
    fn only_the_speaker_and_master_slider_adjust_sound() {
        assert!(wheel_target(&Act::Toggle(What::Quick(Quick::Volume))));
        assert!(wheel_target(&Act::Slide(Slide::Volume)));
        for act in [Act::Toggle(What::Home), Act::Toggle(What::Quick(Quick::Power)), Act::Toggle(What::Quick(Quick::Main)), Act::NextInputLanguage, Act::Slide(Slide::App("test".into()))] {
            assert!(!wheel_target(&act));
        }
    }

    #[test]
    fn win_b_skips_controls_and_hidden_icons() {
        let controls = [(Place::Chrome(0), &Act::Wifi(true))];
        assert_eq!(first_tray(controls.into_iter()), None);
        let icons = [(Place::Chrome(1), &Act::Tray(3)), (Place::Chrome(2), &Act::Tray(6))];
        assert_eq!(first_tray(controls.into_iter().chain(icons)), Some(Place::Chrome(1)));
    }

    #[test]
    fn switcher_ignores_still_cursor_until_it_moves() {
        let mut origin = Some((500, 300));
        assert!(!pointer_moved(&mut origin, (500, 300)));
        assert!(!pointer_moved(&mut origin, (504, 297)));
        assert_eq!(origin, Some((500, 300)));
        assert!(pointer_moved(&mut origin, (505, 300)));
        assert_eq!(origin, None);
        assert!(pointer_moved(&mut origin, (500, 300)));
    }
}
