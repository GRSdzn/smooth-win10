//! What screen readers and other tools see: every screen is a small tree of groups with buttons,
//! switches, sliders and fields in them.
//!
//! The answers come from a copy of what is shown, made after every repaint, so a question never
//! has to wait for the program or look into it halfway through a change.
// The names of the constants come from Windows.
#![allow(non_upper_case_globals)]
use crate::app::App;
use crate::input::FocusTarget;
use crate::overlay::Slot;
use crate::state::{Act, Field, SliderRange, What};
use crate::surface::Place;
use crate::ui::Role;
use crate::win::{self, Ev};
use smooth_core::config::Island;
use smooth_core::Rect;
use smooth_platform::util::{hwnd, id as handle};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::SAFEARRAY;
use windows::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayDestroy, SafeArrayPutElement};
use windows::Win32::System::Variant::{VARIANT, VT_I4};
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

/// What somebody wants from a place.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Press,
    Focus,
    Value(f32),
    Text(String),
}

fn next_serial() -> u64 {
    thread_local! {static SERIAL: Cell<u64>=const {Cell::new(1)};}
    SERIAL.with(|next| {
        let v = next.get();
        next.set(v.wrapping_add(1));
        v
    })
}

fn search_epoch(act: &Act, epoch: u64) -> u64 {
    if matches!(act, Act::Result(_)) {
        epoch
    } else {
        0
    }
}

struct Node {
    id: usize,
    serial: u64,
    owner: u64,
    epoch: u64,
    target: FocusTarget,
    /// The group it is in; 0 for groups.
    parent: usize,
    name: String,
    role: Option<Role>,
    /// In pixels of the window.
    r: Rect,
    value: f32,
    range: SliderRange,
    text: Option<String>,
    secret: bool,
    hidden: bool,
}

#[derive(Default)]
struct Snap {
    nodes: Vec<Node>,
    index: HashMap<usize, usize>,
    field: usize,
    focus: Cell<usize>,
    pop: Cell<Option<(f32, f32)>>,
}
impl Snap {
    fn bounds(&self, n: &Node) -> Option<Rect> {
        if n.id >> 20 == surface_no(Slot::Pop) {
            self.pop.get().map(|(x, y)| n.r.offset(x, y))
        } else {
            Some(n.r)
        }
    }
    fn sync_focus(&self, win: isize, target: Option<(isize, Slot, Place)>) {
        self.focus.set(target.filter(|(h, _, _)| *h == win).map_or(self.field, |(_, slot, p)| encode(slot, p)));
    }
    fn begin(&mut self) {
        self.index.clear();
        self.field = 0;
    }
    fn finish(&mut self) {
        // Drop actions and private strings as soon as the menu closes.
        self.nodes.truncate(self.index.len());
        let target = self.nodes.len().saturating_mul(2).max(64);
        if self.nodes.capacity() > target * 2 {
            self.nodes.shrink_to(target);
        }
        if self.index.capacity() > target * 2 {
            self.index.shrink_to(target);
        }
    }

    /// Keep a provider alive across scrolling and cosmetic redraws. A new
    /// panel, replaced command or search result gets a fresh identity.
    fn bind(&mut self, id: usize, parent: usize, owner: u64, epoch: u64, act: &Act, caption: (&str, &str)) -> &mut Node {
        let (label, detail) = caption;
        let pos = self.index.len();
        self.index.insert(id, pos);
        if self.nodes.get(pos).is_none_or(|n| n.id != id || n.parent != parent || n.owner != owner || n.epoch != epoch || !n.target.matches(act, label, detail)) {
            let node = Node {
                id,
                parent,
                owner,
                epoch,
                serial: next_serial(),
                target: FocusTarget::new(act, label, detail),
                name: String::new(),
                role: None,
                r: Rect::default(),
                value: 0.,
                range: SliderRange::PERCENT,
                text: None,
                secret: false,
                hidden: false,
            };
            if pos == self.nodes.len() {
                self.nodes.push(node)
            } else {
                self.nodes[pos] = node
            }
        }
        &mut self.nodes[pos]
    }
    fn near(&self, me: &Node, by: isize) -> Option<&Node> {
        let pos = *self.index.get(&me.id)?;
        if me.parent != 0 {
            self.nodes.get(pos.checked_add_signed(by)?).filter(|n| n.parent == me.parent)
        } else if by > 0 {
            self.nodes[pos + 1..].iter().find(|n| n.parent == 0)
        } else {
            self.nodes[..pos].iter().rev().find(|n| n.parent == 0)
        }
    }
    fn node(&self, id: usize) -> Option<&Node> {
        self.nodes.get(*self.index.get(&id)?)
    }
    fn kids(&self, id: usize) -> impl DoubleEndedIterator<Item = &Node> {
        self.nodes.iter().filter(move |n| n.parent == id)
    }
}

thread_local! {
    static SNAPS: RefCell<HashMap<isize, Rc<Snap>>> = RefCell::default();
    /// What was chosen in a list last time, so that a change is said once.
    static CHOSEN: RefCell<String> = RefCell::default();
}
fn snap(win: isize) -> Rc<Snap> {
    SNAPS.try_with(|s| s.borrow().get(&win).cloned()).ok().flatten().unwrap_or_default()
}

// Numbers for places: the surface, whether it is the scrolled part, and which one in it.
const GROUP: usize = 0x7ffff;
fn surface_no(s: Slot) -> usize {
    match s {
        Slot::Menu => 1,
        Slot::Sheet => 2,
        Slot::Pop => 3,
        Slot::Bar(i) => 4 + Island::ALL.iter().position(|x| *x == i).unwrap_or(0),
    }
}
fn encode(s: Slot, p: Place) -> usize {
    let (body, n) = match p {
        Place::Chrome(n) => (0, n),
        Place::Body(n) => (1, n),
    };
    surface_no(s) << 20 | body << 19 | (n & 0x3ffff)
}
pub fn decode(id: usize) -> Option<(Slot, Place)> {
    let slot = match id >> 20 {
        1 => Slot::Menu,
        2 => Slot::Sheet,
        3 => Slot::Pop,
        n => Slot::Bar(*Island::ALL.get(n.checked_sub(4)?)?),
    };
    let n = id & 0x3ffff;
    Some((slot, if id >> 19 & 1 == 1 { Place::Body(n) } else { Place::Chrome(n) }))
}

/// Moving a thumbnail does not require copying names or rebuilding the tree.
pub fn preview_at(win: isize, offset: Option<(f32, f32)>) {
    SNAPS.with_borrow(|screens| {
        if let Some(s) = screens.get(&win) {
            s.pop.set(offset);
        }
    });
}

/// Copy what is shown now.
pub fn publish(a: &App) {
    // Copy only data. Do not call UI Automation or dispatch events while
    // building. Each frame reuses storage from the previous snapshot.
    let mut screens = SNAPS.take();
    screens.retain(|win, _| a.screens.iter().any(|s| s.input == *win));
    for s in &a.screens {
        let slot_snap = screens.entry(s.input).or_default();
        if Rc::get_mut(slot_snap).is_none() {
            *slot_snap = Rc::default();
        }
        let out = Rc::get_mut(slot_snap).unwrap();
        out.begin();
        out.pop.set(s.preview_offset());
        let slots = [Slot::Menu, Slot::Sheet, Slot::Pop].into_iter().chain(s.bar.iter().map(|b| Slot::Bar(b.0)));
        for slot in slots {
            let Some(f) = s.surface(slot).filter(|_| !matches!(slot, Slot::Bar(i) if !s.side.shows(i))) else { continue };
            let group = surface_no(slot) << 20 | GROUP;
            let px = |r: Rect| crate::surface::px(r, s.scale);
            let header = out.bind(group, 0, 0, 0, &Act::Open(f.what.clone()), ("", ""));
            header.name = crate::views::title(&a.st, &f.what);
            header.r = px(f.rect);
            let owner = header.serial;
            for p in f.page.reading_order() {
                let (Some(spot), Some(r)) = (f.page.spot(p), f.page.place(p)) else { continue };
                let id = encode(slot, p);
                let field = match spot.act {
                    Act::Field(x) => Some(x),
                    _ => None,
                };
                if field.is_some() && field == a.st.field {
                    out.field = id;
                }
                let epoch = search_epoch(&spot.act, a.st.result_epoch);
                let node = out.bind(id, group, owner, epoch, &spot.act, (&spot.label, &spot.detail));
                node.name.clear();
                node.name.push_str(&spot.label);
                if !spot.detail.is_empty() {
                    node.name.push_str(", ");
                    node.name.push_str(&spot.detail);
                }
                node.role = Some(spot.role);
                node.r = px(r.offset(f.rect.x, f.rect.y));
                node.value = spot.value;
                node.range = if let Act::Slide(slide) = &spot.act { slide.range() } else { SliderRange::PERCENT };
                node.hidden = matches!(p, Place::Body(_)) && !f.page.in_view(r);
                node.secret = field == Some(Field::WifiPassword);
                if let Some(key) = field {
                    let text = node.text.get_or_insert_with(String::new);
                    text.clear();
                    if !node.secret {
                        text.push_str(a.st.draft(key));
                    }
                } else {
                    node.text = None;
                }
            }
        }
        out.finish();
        out.sync_focus(s.input, a.focus);
    }
    SNAPS.set(screens);
    // The keyboard stays in the field while the arrows move through a list: say what is chosen.
    let chosen = match a.panel() {
        Some(What::Settings(crate::state::Page::Find)) => a.st.settings.chosen(),
        Some(What::Start) => a.st.results.get(a.st.selected).map(|h| format!("{}, {}", h.title, h.kind)),
        Some(What::Clips) => a.st.clips.get(a.st.selected).and_then(|id| a.st.stash.get(*id)).map(crate::views::clips::title),
        Some(What::Switcher) => a.st.switch.get(a.st.switch_index).and_then(|h| h.find(&a.st.wins)).map(|w| w.title.clone()),
        _ => None,
    };
    let chosen = chosen.unwrap_or_default();
    if CHOSEN.with_borrow(|c| *c != chosen) {
        announce(a, &chosen);
        CHOSEN.set(chosen);
    }
}
/// Say something that has no place of its own, such as a notification.
pub fn announce(a: &App, text: &str) {
    if text.is_empty() || !listening() {
        return;
    }
    if let Some(s) = a.screens.iter().find(|s| s.m.id == a.st.monitor) {
        let root: IRawElementProviderSimple = Root { win: s.input }.into();
        unsafe {
            let _ = UiaRaiseNotificationEvent(&root, NotificationKind_Other, NotificationProcessing_ImportantMostRecent, &BSTR::from(text), &BSTR::from("smooth"));
        }
    }
}
fn listening() -> bool {
    unsafe { UiaClientsAreListening().as_bool() }
}
/// The keyboard is somewhere else now.
pub fn focused(a: &App) {
    // A mouse click can clear a ring without causing a repaint.
    SNAPS.with_borrow(|screens| {
        for (h, s) in screens {
            s.sync_focus(*h, a.focus);
        }
    });
    let Some((win, slot, p)) = a.focus else { return };
    if listening() {
        publish(a);
        let s = snap(win);
        let Some(n) = s.node(encode(slot, p)) else {
            return;
        };
        let it: IRawElementProviderSimple = Item::at(win, n).into();
        unsafe {
            let _ = UiaRaiseAutomationEvent(&it, UIA_AutomationFocusChangedEventId);
        }
    }
}
/// The window is about to go.
pub fn forget(win: isize) {
    if SNAPS.try_with(|s| s.borrow_mut().remove(&win)).ok().flatten().is_some() {
        unsafe {
            UiaReturnRawElementProvider(hwnd(win), WPARAM(0), LPARAM(0), None);
        }
    }
}

pub fn answer(h: HWND, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    let win = handle(h);
    if l.0 as i32 != UiaRootObjectId || !SNAPS.try_with(|s| s.borrow().contains_key(&win)).unwrap_or(false) {
        return None;
    }
    let root: IRawElementProviderSimple = Root { win }.into();
    Some(unsafe { UiaReturnRawElementProvider(h, w, l, &root) })
}

fn missing() -> Error {
    Error::from_hresult(HRESULT(UIA_E_ELEMENTNOTAVAILABLE as i32))
}
/// "There is none" is not an error, but this is how it is said.
fn nothing<T>() -> Result<T> {
    Err(Error::empty())
}
fn on_screen(win: isize, r: Rect) -> UiaRect {
    let mut w = RECT::default();
    unsafe {
        let _ = GetWindowRect(hwnd(win), &mut w);
    }
    UiaRect { left: (w.left as f32 + r.x) as f64, top: (w.top as f32 + r.y) as f64, width: r.w as f64, height: r.h as f64 }
}
/// Resolve queued actions against the published node and the actual spot.
pub(crate) fn current(win: isize, id: usize, serial: u64, spot: &crate::ui::Spot, epoch: u64) -> bool {
    snap(win).node(id).is_some_and(|node| node.serial == serial && node.role.is_some() && node.epoch == search_epoch(&spot.act, epoch) && node.target.matches(&spot.act, &spot.label, &spot.detail))
}

fn ask(win: isize, id: usize, serial: u64, a: Ask) {
    win::push(Ev::Ask(win, id, serial, a));
    // The question may have come in the middle of waiting; look at the list again.
    win::nudge(win);
}

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IRawElementProviderFragmentRoot)]
struct Root {
    win: isize,
}
impl IRawElementProviderSimple_Impl for Root_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading)
    }
    fn GetPatternProvider(&self, _: UIA_PATTERN_ID) -> Result<IUnknown> {
        nothing()
    }
    fn GetPropertyValue(&self, p: UIA_PROPERTY_ID) -> Result<VARIANT> {
        Ok(match p {
            UIA_NamePropertyId => VARIANT::from(smooth_core::APP),
            UIA_ControlTypePropertyId => VARIANT::from(UIA_PaneControlTypeId.0),
            UIA_IsKeyboardFocusablePropertyId => VARIANT::from(true),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        unsafe { UiaHostProviderFromHwnd(hwnd(self.win)) }
    }
}
impl IRawElementProviderFragment_Impl for Root_Impl {
    fn Navigate(&self, d: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let s = snap(self.win);
        let to = match d {
            NavigateDirection_FirstChild => s.kids(0).next(),
            NavigateDirection_LastChild => s.kids(0).next_back(),
            _ => None,
        };
        to.map(|n| Item::at(self.win, n).into()).ok_or(Error::empty())
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let mut w = RECT::default();
        unsafe { GetWindowRect(hwnd(self.win), &mut w)? };
        Ok(UiaRect { left: w.left as f64, top: w.top as f64, width: (w.right - w.left) as f64, height: (w.bottom - w.top) as f64 })
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn SetFocus(&self) -> Result<()> {
        Ok(())
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Root { win: self.win }.into())
    }
}
impl IRawElementProviderFragmentRoot_Impl for Root_Impl {
    fn ElementProviderFromPoint(&self, x: f64, y: f64) -> Result<IRawElementProviderFragment> {
        let zero = on_screen(self.win, Rect::default());
        let (x, y) = ((x - zero.left) as f32, (y - zero.top) as f32);
        let s = snap(self.win);
        // The groups come from the top layer down, and later places lie above earlier ones.
        let contains = |n: &&Node| s.bounds(n).is_some_and(|r| r.contains(x, y));
        let group = s.kids(0).find(contains);
        let hit = group.map(|g| s.kids(g.id).rfind(|n| !n.hidden && contains(n)).unwrap_or(g));
        hit.map(|n| Item::at(self.win, n).into()).ok_or(Error::empty())
    }
    fn GetFocus(&self) -> Result<IRawElementProviderFragment> {
        let s = snap(self.win);
        s.node(s.focus.get()).map(|n| Item::at(self.win, n).into()).ok_or(Error::empty())
    }
}

#[implement(IRawElementProviderSimple, IRawElementProviderFragment, IInvokeProvider, IToggleProvider, ISelectionItemProvider, IRangeValueProvider, IValueProvider)]
struct Item {
    win: isize,
    id: usize,
    serial: u64,
}
impl Item {
    fn at(win: isize, n: &Node) -> Self {
        Self { win, id: n.id, serial: n.serial }
    }
    fn resolve<'a>(&self, s: &'a Snap) -> Result<&'a Node> {
        s.node(self.id).filter(|n| n.serial == self.serial).ok_or_else(missing)
    }
    fn send(&self, action: Ask) -> Result<()> {
        self.get(|_| ())?;
        ask(self.win, self.id, self.serial, action);
        Ok(())
    }
    fn get<T>(&self, f: impl FnOnce(&Node) -> T) -> Result<T> {
        self.resolve(&snap(self.win)).map(f)
    }
    fn again(&self) -> Item {
        Item { win: self.win, id: self.id, serial: self.serial }
    }
    fn press(&self) -> Result<()> {
        self.send(Ask::Press)
    }
}
impl IRawElementProviderSimple_Impl for Item_Impl {
    fn ProviderOptions(&self) -> Result<ProviderOptions> {
        Ok(ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading)
    }
    fn GetPatternProvider(&self, p: UIA_PATTERN_ID) -> Result<IUnknown> {
        let role = self.get(|n| n.role)?;
        match (p, role) {
            (UIA_InvokePatternId, Some(Role::Button | Role::Radio(_))) => IInvokeProvider::from(self.again()).cast(),
            (UIA_TogglePatternId, Some(Role::Toggle(_))) => IToggleProvider::from(self.again()).cast(),
            (UIA_SelectionItemPatternId, Some(Role::Radio(_))) => ISelectionItemProvider::from(self.again()).cast(),
            (UIA_RangeValuePatternId, Some(Role::Slider)) => IRangeValueProvider::from(self.again()).cast(),
            (UIA_ValuePatternId, Some(Role::Field)) => IValueProvider::from(self.again()).cast(),
            _ => nothing(),
        }
    }
    fn GetPropertyValue(&self, p: UIA_PROPERTY_ID) -> Result<VARIANT> {
        let s = snap(self.win);
        let focus = s.focus.get() == self.id;
        self.resolve(&s).map(|n| match p {
            UIA_NamePropertyId => VARIANT::from(n.name.as_str()),
            UIA_ControlTypePropertyId => VARIANT::from(
                match n.role {
                    None => UIA_GroupControlTypeId,
                    Some(Role::Button) => UIA_ButtonControlTypeId,
                    Some(Role::Toggle(_)) => UIA_CheckBoxControlTypeId,
                    Some(Role::Radio(_)) => UIA_RadioButtonControlTypeId,
                    Some(Role::Slider) => UIA_SliderControlTypeId,
                    Some(Role::Field) => UIA_EditControlTypeId,
                }
                .0,
            ),
            UIA_IsKeyboardFocusablePropertyId => VARIANT::from(n.role.is_some()),
            UIA_HasKeyboardFocusPropertyId => VARIANT::from(focus),
            UIA_IsEnabledPropertyId | UIA_IsControlElementPropertyId | UIA_IsContentElementPropertyId => VARIANT::from(true),
            UIA_IsOffscreenPropertyId => VARIANT::from(n.hidden || s.bounds(n).is_none()),
            UIA_IsPasswordPropertyId => VARIANT::from(n.secret),
            UIA_AutomationIdPropertyId => VARIANT::from(format!("{:x}", n.id).as_str()),
            _ => VARIANT::default(),
        })
    }
    fn HostRawElementProvider(&self) -> Result<IRawElementProviderSimple> {
        nothing()
    }
}
impl IRawElementProviderFragment_Impl for Item_Impl {
    fn Navigate(&self, d: NavigateDirection) -> Result<IRawElementProviderFragment> {
        let s = snap(self.win);
        let me = self.resolve(&s)?;
        let to = match d {
            NavigateDirection_Parent if me.parent == 0 => return Ok(Root { win: self.win }.into()),
            NavigateDirection_Parent => s.node(me.parent),
            NavigateDirection_NextSibling => s.near(me, 1),
            NavigateDirection_PreviousSibling => s.near(me, -1),
            NavigateDirection_FirstChild if me.parent == 0 => s.kids(me.id).next(),
            NavigateDirection_LastChild if me.parent == 0 => s.kids(me.id).next_back(),
            _ => None,
        };
        to.map(|n| Item::at(self.win, n).into()).ok_or(Error::empty())
    }
    fn GetRuntimeId(&self) -> Result<*mut SAFEARRAY> {
        unsafe {
            self.get(|_| ())?;
            let keys = [UiaAppendRuntimeId as i32, self.id as i32, self.serial as i32, (self.serial >> 32) as i32];
            let a = SafeArrayCreateVector(VT_I4, 0, keys.len() as u32);
            if a.is_null() {
                return Err(Error::from_hresult(E_OUTOFMEMORY));
            }
            for (i, v) in keys.iter().enumerate() {
                if let Err(e) = SafeArrayPutElement(a, &(i as i32), v as *const i32 as _) {
                    let _ = SafeArrayDestroy(a);
                    return Err(e);
                }
            }
            Ok(a)
        }
    }
    fn BoundingRectangle(&self) -> Result<UiaRect> {
        let s = snap(self.win);
        self.resolve(&s).map(|n| s.bounds(n).map(|r| on_screen(self.win, r)).unwrap_or_default())
    }
    fn GetEmbeddedFragmentRoots(&self) -> Result<*mut SAFEARRAY> {
        Ok(std::ptr::null_mut())
    }
    fn SetFocus(&self) -> Result<()> {
        self.send(Ask::Focus)
    }
    fn FragmentRoot(&self) -> Result<IRawElementProviderFragmentRoot> {
        Ok(Root { win: self.win }.into())
    }
}
impl IInvokeProvider_Impl for Item_Impl {
    fn Invoke(&self) -> Result<()> {
        self.press()
    }
}
impl IToggleProvider_Impl for Item_Impl {
    fn Toggle(&self) -> Result<()> {
        self.press()
    }
    fn ToggleState(&self) -> Result<ToggleState> {
        self.get(|n| if n.role == Some(Role::Toggle(true)) { ToggleState_On } else { ToggleState_Off })
    }
}
impl ISelectionItemProvider_Impl for Item_Impl {
    fn Select(&self) -> Result<()> {
        self.press()
    }
    fn AddToSelection(&self) -> Result<()> {
        self.press()
    }
    fn RemoveFromSelection(&self) -> Result<()> {
        Ok(())
    }
    fn IsSelected(&self) -> Result<BOOL> {
        self.get(|n| BOOL::from(n.role == Some(Role::Radio(true))))
    }
    fn SelectionContainer(&self) -> Result<IRawElementProviderSimple> {
        nothing()
    }
}
impl IRangeValueProvider_Impl for Item_Impl {
    fn SetValue(&self, v: f64) -> Result<()> {
        let range = self.get(|n| n.range)?;
        if !v.is_finite() || !(f64::from(range.min)..=f64::from(range.max)).contains(&v) {
            return Err(Error::from_hresult(E_INVALIDARG));
        }
        self.send(Ask::Value(range.fraction(v as f32)))
    }
    fn Value(&self) -> Result<f64> {
        self.get(|n| f64::from(n.range.value(n.value)))
    }
    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok(false.into())
    }
    fn Maximum(&self) -> Result<f64> {
        self.get(|n| f64::from(n.range.max))
    }
    fn Minimum(&self) -> Result<f64> {
        self.get(|n| f64::from(n.range.min))
    }
    fn LargeChange(&self) -> Result<f64> {
        self.get(|n| f64::from(n.range.large))
    }
    fn SmallChange(&self) -> Result<f64> {
        self.get(|n| f64::from(n.range.small))
    }
}
impl IValueProvider_Impl for Item_Impl {
    fn SetValue(&self, v: &PCWSTR) -> Result<()> {
        self.send(Ask::Text(unsafe { v.to_string()? }))
    }
    fn Value(&self) -> Result<BSTR> {
        self.get(|n| BSTR::from(n.text.as_deref().unwrap_or_default()))
    }
    fn IsReadOnly(&self) -> Result<BOOL> {
        Ok(false.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn focus_returns_to_the_field_without_a_full_redraw() {
        let s = Snap { field: encode(Slot::Pop, Place::Chrome(0)), ..Default::default() };
        let tray = Slot::Bar(Island::Status);
        let arrow = Place::Chrome(2);
        s.sync_focus(7, Some((7, tray, arrow)));
        assert_eq!(s.focus.get(), encode(tray, arrow));
        s.sync_focus(7, None);
        assert_eq!(s.focus.get(), s.field);
        let empty = Snap::default();
        empty.sync_focus(5, Some((7, tray, arrow)));
        assert_eq!(empty.focus.get(), 0);
    }
    fn catalogue(size: usize) -> Snap {
        let mut s = Snap::default();
        for pos in 0..size {
            let app = format!("App {pos}");
            let n = s.bind(encode(Slot::Pop, Place::Body(pos)), surface_no(Slot::Pop) << 20 | GROUP, 1, 0, &Act::Launch(app.clone()), (&app, ""));
            n.name = app;
            n.role = Some(Role::Button);
            n.hidden = pos >= 18;
        }
        s
    }

    #[test]
    fn preview_coordinates_change_without_rebinding_the_buttons() {
        let mut s = catalogue(2);
        let id = encode(Slot::Pop, Place::Body(0));
        let r = smooth_core::rect(125., 80., 17., 17.);
        s.nodes[0].r = r;
        let other = encode(Slot::Menu, Place::Chrome(0));
        s.bind(other, 0, 0, 0, &Act::Launch("test".into()), ("", "")).r = r;
        let close = s.node(id).unwrap();
        let serial = close.serial;
        for offset in [None, Some((-15., 0.)), Some((-8., 0.)), Some((0., 0.))] {
            s.pop.set(offset);
            assert_eq!(s.bounds(close), offset.map(|(dx, dy)| r.offset(dx, dy)));
            assert_eq!(s.bounds(s.node(other).unwrap()), Some(r));
            assert_eq!(s.node(id).unwrap().serial, serial);
        }
    }

    #[test]
    fn old_providers_cannot_activate_rebound_controls() {
        let mut s = catalogue(600);
        let id = encode(Slot::Pop, Place::Body(0));
        let item = Item::at(1, s.node(id).unwrap());
        let next = Item::at(1, s.near(item.resolve(&s).unwrap(), 1).unwrap());
        assert_eq!(s.near(next.resolve(&s).unwrap(), -1).unwrap().id, item.id);
        let addr = s.nodes.as_ptr();
        s.begin();
        s.bind(id, surface_no(Slot::Pop) << 20 | GROUP, 1, 0, &Act::Launch("App 0".into()), ("Renamed", "")).hidden = true;
        assert!(item.resolve(&s).unwrap().hidden);
        assert_eq!(s.nodes.as_ptr(), addr);
        s.begin();
        s.bind(id, 1, 1, 0, &Act::Launch("Another.exe".into()), ("App 0", ""));
        s.finish();
        assert!(item.resolve(&s).is_err());
        assert!(next.resolve(&s).is_err());
        assert_eq!(s.nodes.len(), 1);
        assert!(s.nodes.capacity() < 600);
        s.begin();
        let hit = Item::at(1, s.bind(id, 1, 1, 1, &Act::Result(0), ("App 0", "")));
        s.begin();
        s.bind(id, 1, 1, 2, &Act::Result(0), ("App 0", ""));
        assert!(hit.resolve(&s).is_err());
        s.begin();
        let field = Item::at(1, s.bind(id, 1, 7, 0, &Act::Field(Field::Search), ("Search", "")));
        s.begin();
        s.bind(id, 1, 8, 0, &Act::Field(Field::Search), ("Search", ""));
        assert!(field.resolve(&s).is_err());
    }
    #[test]
    #[ignore = "synthetic UI Automation navigation timing, no live windows"]
    fn catalogue_navigation() {
        let s = catalogue(600);
        let mut samples = vec![];
        for _ in 0..40 {
            let start = std::time::Instant::now();
            let mut id = encode(Slot::Pop, Place::Body(0));
            let mut count = 0;
            while let Some(n) = s.node(std::hint::black_box(id)) {
                count += 1;
                let Some(next) = s.near(n, 1) else { break };
                id = next.id;
            }
            assert_eq!(count, 600);
            samples.push(start.elapsed());
        }
        samples.sort_unstable();
        println!("UIA 600 siblings, 40 runs median={:?} p95={:?} worst={:?}", samples[19], samples[37], samples[39]);
    }

    #[test]
    fn numbers_lead_back_to_places() {
        let slots = [Slot::Menu, Slot::Sheet, Slot::Pop].into_iter().chain(Island::ALL.iter().map(|i| Slot::Bar(*i)));
        for s in slots {
            for p in [Place::Chrome(0), Place::Chrome(7), Place::Body(0), Place::Body(900)] {
                assert_eq!(decode(encode(s, p)), Some((s, p)));
            }
        }
        assert_eq!(decode(0), None);
    }
}
