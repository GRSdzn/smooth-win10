//! Windows and their messages. Queue UI changes for the main loop. Synchronous
//! geometry requests use a standalone value, never a borrow of the app.
use smooth_platform::util::{hwnd, id};
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::*;
use windows::Win32::System::RemoteDesktop::*;
use windows::Win32::System::SystemServices::{GUID_ACDC_POWER_SOURCE, GUID_CONSOLE_DISPLAY_STATE, GUID_POWER_SAVING_STATUS};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

/// Sample modifiers when the input message arrives. Dispatch can be delayed
/// past a key-up, even a change in the foreground window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
}

impl Modifiers {
    pub fn shortcut(self) -> bool {
        self.ctrl && !self.alt
    }
    fn keyboard() -> Self {
        Self { ctrl: held(VK_CONTROL), shift: held(VK_SHIFT), alt: held(VK_MENU) }
    }
    fn mouse(flags: usize, alt: bool) -> Self {
        // MK_CONTROL and MK_SHIFT are in the low word. The high word is
        // the delta for a wheel message.
        Self { ctrl: flags & 8 != 0, shift: flags & 4 != 0, alt }
    }
}

/// What happened, in the order it happened. The first number is the window, points are its pixels.
#[derive(Clone, Debug, PartialEq)]
pub enum Ev {
    SwapTaskbar,
    Move(isize, i32, i32),
    Leave(isize),
    Press(isize, Button, i32, i32, Modifiers),
    Release(isize, Button, i32, i32, Modifiers),
    /// The mouse was taken away in the middle of a drag.
    Lost,
    Wheel(isize, i32, i32, i32, Modifiers),
    HorizontalWheel(isize, i32, i32, i32),
    Key(u16, Modifiers),
    Char(char, Modifiers),
    Active(isize, bool, isize),
    /// The shell hook: code and window.
    Shell(u32, isize),
    InputLanguage,
    Clipboard,
    Settings(u32),
    Display,
    /// Woke up from sleep.
    Resumed,
    /// The screen went on or off, or the session was locked or unlocked.
    Visible(bool),
    Power,
    Explorer,
    /// The session ends; keep what must be kept.
    Ending,
    /// Another instance was started with this request.
    Call(Call),
    /// Files or text dragged over a window; `None` when it leaves.
    Drag(isize, Option<(i32, i32)>),
    Drop(isize, Vec<String>, Option<String>),
    /// A screen reader or another tool wants something from the place with this number.
    Ask(isize, usize, u64, crate::uia::Ask),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    Show = 1,
    Quit = 2,
}

// Lock and display power are independent. Waking a locked monitor must
// not wake the edge timer, or show a banner before the session is unlocked.
#[derive(Clone, Copy, Default)]
struct Presence {
    locked: bool,
    screen_off: bool,
}
impl Presence {
    fn visible(self) -> bool {
        !self.locked && !self.screen_off
    }
    fn update(&mut self, f: impl FnOnce(&mut Self)) -> Option<bool> {
        let before = self.visible();
        f(self);
        (before != self.visible()).then(|| self.visible())
    }
}
fn presence(f: impl FnOnce(&mut Presence)) {
    if let Some(on) = PRESENCE.with_borrow_mut(|state| state.update(f)) {
        push(Ev::Visible(on));
    }
}
#[test]
fn the_display_cannot_unlock_a_session() {
    let mut p = Presence::default();
    assert_eq!(p.update(|s| s.locked = true), Some(false));
    assert_eq!(p.update(|s| s.screen_off = true), None);
    assert_eq!(p.update(|s| s.screen_off = false), None);
    assert_eq!(p.update(|s| s.locked = false), Some(true));
    assert_eq!(p.update(|s| s.screen_off = true), Some(false));
    assert_eq!(p.update(|s| s.locked = false), None);
    assert_eq!(p.update(|s| s.screen_off = false), Some(true));
}

thread_local! {
    static HOST_HANDLE: Cell<isize> = const { Cell::new(0) };
    static PRESENCE: RefCell<Presence> = RefCell::default();
    static QUEUE: RefCell<VecDeque<Ev>> = const { RefCell::new(VecDeque::new()) };
    static TEXT_CURSOR: Cell<bool> = const { Cell::new(false) };
    static HIGH: Cell<u16> = const { Cell::new(0) };
    static CALLED: Cell<bool> = const { Cell::new(false) };
    static WATCHED: Cell<isize> = const { Cell::new(0) };
    static IDS: Cell<[u32; 3]> = const { Cell::new([0; 3]) };
}

pub const WAKE: u32 = WM_APP + 1;
/// Callback of the reserved strips.
pub const STRIP: u32 = WM_APP + 2;

fn enqueue(q: &mut VecDeque<Ev>, e: Ev) {
    if let (Ev::Wheel(a, d, x, y, keys), Some(Ev::Wheel(b, total, u, v, previous))) = (&e, q.back_mut()) {
        if *keys == *previous && *a == *b && *x == *u && *y == *v && d.signum() == total.signum() {
            *total = total.saturating_add(*d);
            return;
        }
    }
    if let (Ev::Move(a, ..), Some(Ev::Move(b, ..))) = (&e, q.back()) {
        if a == b {
            q.pop_back();
        }
    }
    q.push_back(e);
}

#[test]
fn queued_input_preserves_modifiers_and_keeps_wheel_steps_separate() {
    let ctrl = Modifiers { ctrl: true, ..Default::default() };
    let shift = Modifiers { shift: true, ..Default::default() };
    let plain = Modifiers::default();
    let mut q = VecDeque::new();
    for event in [Ev::Key(VK_F.0, ctrl), Ev::Key(VK_RETURN.0, plain), Ev::Key(VK_CONTROL.0, ctrl), Ev::Key(VK_TAB.0, shift)] {
        enqueue(&mut q, event);
    }
    assert!(matches!(q.pop_front(), Some(Ev::Key(_, k)) if k.shortcut()));
    assert!(matches!(q.pop_front(), Some(Ev::Key(_, k)) if !k.shortcut()));
    assert!(matches!(q.pop_front(), Some(Ev::Key(_, k)) if k.shortcut()));
    assert!(matches!(q.pop_front(), Some(Ev::Key(_, k)) if k.shift));
    assert!(!Modifiers { alt: true, ..ctrl }.shortcut());
    assert_eq!(Modifiers::mouse((120 << 16) | 4, false), shift);
    assert_eq!(Modifiers::mouse(8, false), ctrl);
    for keys in [plain, shift, shift, ctrl, plain] {
        enqueue(&mut q, Ev::Wheel(1, 60, 10, 20, keys));
    }
    assert_eq!(q.len(), 4);
    assert_eq!(q[1], Ev::Wheel(1, 120, 10, 20, shift));
}

pub fn push(e: Ev) {
    // Late window messages can arrive while COM is tearing down this thread.
    if QUEUE
        .try_with(|queue| {
            let mut q = queue.borrow_mut();
            enqueue(&mut q, e);
        })
        .is_err()
    {
        return;
    }
    // Many messages are sent, not posted, and `GetMessageW` handles those without returning. A
    // posted one makes it return, so that the event is not left until something else happens.
    if !CALLED.replace(true) {
        unsafe {
            let _ = PostThreadMessageW(GetCurrentThreadId(), WM_NULL, WPARAM(0), LPARAM(0));
        }
    }
}
pub fn next() -> Option<Ev> {
    let e = QUEUE.with_borrow_mut(|q| q.pop_front());
    if e.is_none() {
        CALLED.set(false);
    }
    e
}
/// The pointer over text: a text cursor.
pub fn text_cursor(on: bool) {
    if TEXT_CURSOR.replace(on) != on {
        unsafe {
            if let Ok(c) = LoadCursorW(None, if on { IDC_IBEAM } else { IDC_ARROW }) {
                SetCursor(Some(c));
            }
        }
    }
}

fn call_message() -> u32 {
    unsafe { RegisterWindowMessageW(w!("SmoothShellCall")) }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let me = id(h);
        let host = me == HOST_HANDLE.get();
        let (x, y) = ((l.0 & 0xffff) as i16 as i32, (l.0 >> 16 & 0xffff) as i16 as i32);
        let [shell, explorer, call] = IDS.get();
        let mouse = || Modifiers::mouse(w.0, held(VK_MENU));
        match m {
            WM_MOUSEMOVE => {
                if WATCHED.replace(me) != me {
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                    let _ = TrackMouseEvent(&mut t);
                }
                push(Ev::Move(me, x, y));
            }
            // WM_MOUSELEAVE
            0x02A3 => {
                WATCHED.set(0);
                push(Ev::Leave(me));
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => push(Ev::Press(me, Button::Left, x, y, mouse())),
            WM_RBUTTONDOWN => push(Ev::Press(me, Button::Right, x, y, mouse())),
            WM_MBUTTONDOWN => push(Ev::Press(me, Button::Middle, x, y, mouse())),
            WM_LBUTTONUP => push(Ev::Release(me, Button::Left, x, y, mouse())),
            WM_RBUTTONUP => push(Ev::Release(me, Button::Right, x, y, mouse())),
            WM_MBUTTONUP => push(Ev::Release(me, Button::Middle, x, y, mouse())),
            WM_CAPTURECHANGED => push(Ev::Lost),
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                let mut p = POINT { x, y };
                let _ = ScreenToClient(h, &mut p);
                let delta = (w.0 >> 16) as i16 as i32;
                push(if m == WM_MOUSEHWHEEL { Ev::HorizontalWheel(me, delta, p.x, p.y) } else { Ev::Wheel(me, delta, p.x, p.y, mouse()) });
            }
            WM_SETCURSOR => {
                if let Ok(c) = LoadCursorW(None, if TEXT_CURSOR.get() { IDC_IBEAM } else { IDC_ARROW }) {
                    SetCursor(Some(c));
                }
                return LRESULT(1);
            }
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                // One press is one activation, even if navigation immediately
                // focuses a setting or the first row of another menu.
                if !matches!(VIRTUAL_KEY(w.0 as u16), VK_RETURN | VK_SPACE) || l.0 & (1 << 30) == 0 {
                    push(Ev::Key(w.0 as u16, Modifiers::keyboard()));
                }
                // Alt+F4 must reach nobody, F10 must not open a menu.
                if m == WM_KEYDOWN {
                    return LRESULT(0);
                }
            }
            WM_SYSCOMMAND | WM_CLOSE => return LRESULT(0),
            WM_CHAR => {
                let u = w.0 as u16;
                if (0xD800..0xDC00).contains(&u) {
                    HIGH.set(u);
                } else {
                    let pair = [HIGH.take(), u];
                    let s = if (0xDC00..0xE000).contains(&u) { &pair[..] } else { &pair[1..] };
                    if let Some(Ok(c)) = char::decode_utf16(s.iter().copied()).next() {
                        push(Ev::Char(c, Modifiers::keyboard()));
                    }
                }
            }
            WM_ACTIVATE => {
                push(Ev::Active(me, w.0 & 0xffff != WA_INACTIVE as usize, l.0));
                // This is what gives the window the keyboard.
                return DefWindowProcW(h, m, w, l);
            }
            WM_INPUTLANGCHANGE => {
                push(Ev::InputLanguage);
                return DefWindowProcW(h, m, w, l);
            }
            WM_CLIPBOARDUPDATE => push(Ev::Clipboard),
            // Broadcasts reach every carrier and every glass surface. Only
            // the host handles global signals. Per-window DPI can change alone.
            WM_SETTINGCHANGE if host => push(Ev::Settings(w.0 as u32)),
            WM_SYSCOLORCHANGE | WM_THEMECHANGED if host => push(Ev::Settings(0)),
            WM_DISPLAYCHANGE if host => push(Ev::Display),
            WM_DPICHANGED => push(Ev::Display),
            WM_POWERBROADCAST if host => match w.0 as u32 {
                PBT_APMRESUMEAUTOMATIC => push(Ev::Resumed),
                PBT_POWERSETTINGCHANGE if l.0 != 0 => {
                    let s = &*(l.0 as *const POWERBROADCAST_SETTING);
                    if s.PowerSetting == GUID_CONSOLE_DISPLAY_STATE && s.DataLength > 0 {
                        presence(|state| state.screen_off = s.Data[0] == 0);
                    } else if s.PowerSetting == GUID_ACDC_POWER_SOURCE || s.PowerSetting == GUID_POWER_SAVING_STATUS {
                        push(Ev::Power);
                    }
                }
                _ => push(Ev::Power),
            },
            WM_WTSSESSION_CHANGE => match w.0 as u32 {
                WTS_SESSION_LOCK => presence(|state| state.locked = true),
                WTS_SESSION_UNLOCK => presence(|state| state.locked = false),
                _ => {}
            },
            WM_QUERYENDSESSION if host => {
                push(Ev::Ending);
                return LRESULT(1);
            }
            WM_HOTKEY if w.0 as i32 == crate::replacement::SWAP => push(Ev::SwapTaskbar),
            WM_HOTKEY if w.0 as i32 == crate::replacement::EXIT => push(Ev::Call(Call::Quit)),
            WM_ENDSESSION if host && w.0 != 0 => {
                if crate::replacement::active() {
                    crate::replacement::restore();
                }
                push(Ev::Call(Call::Quit));
            }
            WM_GETOBJECT => {
                if let Some(r) = crate::uia::answer(h, w, l) {
                    return r;
                }
                return DefWindowProcW(h, m, w, l);
            }
            // ABN_FULLSCREENAPP and friends: look at the windows again.
            STRIP if w.0 as u32 == windows::Win32::UI::Shell::ABN_POSCHANGED => push(Ev::Display),
            STRIP => push(Ev::Shell(4, 0)),
            // The request buffer belongs to Windows and is valid only for this call.
            _ if m == shell && shell != 0 && w.0 == HSHELL_GETMINRECT as usize => {
                return if host { crate::minrect::reply(l) } else { LRESULT(0) };
            }
            _ if m == shell && shell != 0 => push(Ev::Shell(w.0 as u32, l.0)),
            _ if host && m == explorer && explorer != 0 => push(Ev::Explorer),
            _ if m == call && call != 0 => push(Ev::Call(if w.0 == Call::Quit as usize { Call::Quit } else { Call::Show })),
            _ => return DefWindowProcW(h, m, w, l),
        }
        LRESULT(0)
    }
}

pub const CLASS: PCWSTR = w!("SmoothShell");
const HOST: PCWSTR = w!("SmoothShellHost");

pub fn register() -> Result<()> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        IDS.set([RegisterWindowMessageW(w!("SHELLHOOK")), RegisterWindowMessageW(w!("TaskbarCreated")), call_message()]);
        for name in [CLASS, HOST] {
            let wc = WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: name, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
            if RegisterClassW(&wc) == 0 {
                return Err(Error::from_thread());
            }
        }
        Ok(())
    }
}

/// A portable copy may only control a host using its own data directory.
fn home() -> HSTRING {
    smooth_platform::util::data_dir().as_os_str().into()
}
/// The OS sends battery changes even while the bar is hidden. No idle polling.
pub struct PowerEvents([Option<HPOWERNOTIFY>; 3]);

pub fn power_events(host: isize) -> PowerEvents {
    let ids = [GUID_CONSOLE_DISPLAY_STATE, GUID_ACDC_POWER_SOURCE, GUID_POWER_SAVING_STATUS];
    PowerEvents(ids.map(|setting| unsafe { RegisterPowerSettingNotification(hwnd(host).into(), &setting, DEVICE_NOTIFY_WINDOW_HANDLE).ok() }))
}

impl Drop for PowerEvents {
    fn drop(&mut self) {
        for &handle in self.0.iter().flatten() {
            let _ = unsafe { UnregisterPowerSettingNotification(handle) };
        }
    }
}

/// The window that hears about the system. Never shown.
pub fn host() -> Result<isize> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, HOST, &home(), WS_POPUP, 0, 0, 0, 0, None, None, Some(hi.into()), None)?;
        HOST_HANDLE.set(id(h));
        let _ = RegisterShellHookWindow(h);
        let _ = WTSRegisterSessionNotification(h, NOTIFY_FOR_THIS_SESSION);
        // Another instance may run without our rights, or with more.
        let _ = ChangeWindowMessageFilterEx(h, call_message(), MSGFLT_ALLOW, None);
        // Clipboard monitoring is disabled in this portable preview.
        Ok(id(h))
    }
}

/// A pair of windows covering one screen: one that shows things and lets every click through,
/// and one that is invisible and takes the clicks, but only where something is shown.
pub fn pair(x: i32, y: i32, w: i32, h: i32) -> Result<(isize, isize)> {
    unsafe {
        let hi = GetModuleHandleW(None)?;
        let common = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST;
        let show = CreateWindowExW(common | WS_EX_TRANSPARENT | WS_EX_LAYERED, CLASS, w!(""), WS_POPUP, x, y, w, h, None, None, Some(hi.into()), None)?;
        SetLayeredWindowAttributes(show, COLORREF(0), 255, LWA_ALPHA).inspect_err(|_| destroy(id(show)))?;
        let input = CreateWindowExW(common, CLASS, &HSTRING::from(smooth_core::APP), WS_POPUP, x, y, w, h, None, None, Some(hi.into()), None).inspect_err(|_| destroy(id(show)))?;
        // Never expose a monitor-sized input surface unless its click
        // region is already empty. Both HWNDs are still hidden here.
        if !region(id(input), &[]) {
            destroy(id(input));
            destroy(id(show));
            return Err(Error::new(E_FAIL, smooth_core::i18n::tr("Windows could not prepare the clickable area of the bar.")));
        }
        for h in [show, input] {
            let on = BOOL(1);
            use windows::Win32::Graphics::Dwm::*;
            if smooth_platform::util::win11() {
                let _ = DwmSetWindowAttribute(h, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, 4);
            }
            // Neither shows up in Win+Tab, and "show desktop" leaves them alone.
            let _ = DwmSetWindowAttribute(h, DWMWA_EXCLUDED_FROM_PEEK, &on as *const _ as _, 4);
        }
        Ok((id(show), id(input)))
    }
}
/// GDI owns an installed region. While constructing it we own every
/// intermediate handle, including on allocation and combination failures.
struct Region(HRGN);
impl Drop for Region {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteObject(self.0.into());
        }
    }
}
impl Region {
    fn allocated(h: HRGN) -> Option<Self> {
        if h.is_invalid() {
            None
        } else {
            Some(Self(h))
        }
    }
    fn build(boxes: &[(i32, i32, i32, i32, i32)]) -> Option<Self> {
        let mut combined: Option<Self> = None;
        for &(l, t, r, b, q) in boxes {
            if r <= l || b <= t {
                continue;
            }
            let radius = q.max(0).min(r.saturating_sub(l) / 2).min(b.saturating_sub(t) / 2);
            // CreateRoundRectRgn drops the last device pixel. Very small
            // radii are a plain rectangle and need no ellipse quantisation.
            let one = Self::allocated(unsafe {
                if radius <= 1 {
                    CreateRectRgn(l, t, r, b)
                } else {
                    CreateRoundRectRgn(l, t, r.checked_add(1)?, b.checked_add(1)?, radius * 2, radius * 2)
                }
            })?;
            if let Some(all) = &combined {
                if unsafe { CombineRgn(Some(all.0), Some(all.0), Some(one.0), RGN_OR) } == RGN_ERROR {
                    return None;
                }
            } else {
                combined = Some(one);
            }
        }
        combined.or_else(|| Self::allocated(unsafe { CreateRectRgn(0, 0, 0, 0) }))
    }
}
pub fn region(input: isize, boxes: &[(i32, i32, i32, i32, i32)]) -> bool {
    let Some(all) = Region::build(boxes) else {
        return false;
    };
    if unsafe { SetWindowRgn(hwnd(input), Some(all.0), false) } == 0 {
        return false;
    }
    std::mem::forget(all);
    true
}

#[test]
fn native_regions_match_the_last_clickable_pixel_and_exclude_gaps() {
    unsafe {
        let empty = Region::build(&[]).unwrap();
        assert!(!PtInRegion(empty.0, 0, 0).as_bool());
        for width in [1, 2, 4, 50, 360] {
            for height in [1, 2, 4, 54, 93] {
                for radius in [0, 1, 2, 10, 27] {
                    let a = Region::build(&[(-2, 3, width - 2, height + 3, radius)]).unwrap();
                    let mut bounds = RECT::default();
                    assert_ne!(GetRgnBox(a.0, &mut bounds), RGN_ERROR);
                    assert_eq!((bounds.left, bounds.top, bounds.right, bounds.bottom), (-2, 3, width - 2, height + 3));
                    assert!(PtInRegion(a.0, width - 3, 3 + height / 2).as_bool());
                    assert!(!PtInRegion(a.0, width - 2, 3 + height / 2).as_bool());
                }
            }
        }
        let modules = Region::build(&[(0, 8, 90, 44, 10), (102, 8, 215, 44, 10)]).unwrap();
        for x in 0..=215 {
            assert_eq!(PtInRegion(modules.0, x, 20).as_bool(), x < 90 || (102..215).contains(&x));
        }
        assert!(!PtInRegion(modules.0, 0, 8).as_bool());
        assert!(!PtInRegion(modules.0, 102, 8).as_bool());
        assert!(Region::build(&[(0, 0, 90, 44, 8), (80, 0, i32::MAX, 46, 8)]).is_none());
    }
}
pub fn visible(h: isize, on: bool) {
    if on && crate::win10::checking() {
        return;
    }
    unsafe {
        let _ = ShowWindow(hwnd(h), if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
    }
}
pub fn raise(h: isize) {
    if crate::win10::checking() {
        return;
    }
    unsafe {
        let _ = SetWindowPos(hwnd(h), Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
    }
}
pub fn destroy(h: isize) {
    unsafe {
        let _ = DestroyWindow(hwnd(h));
    }
}
/// Make the thread that owns a window look at the list of events.
pub fn nudge(h: isize) {
    unsafe {
        let _ = PostMessageW(Some(hwnd(h)), WM_NULL, WPARAM(0), LPARAM(0));
    }
}
/// Does one of our windows hold the mouse?
pub fn captured() -> bool {
    unsafe { !GetCapture().is_invalid() }
}
pub fn capture(h: Option<isize>) {
    if crate::win10::checking() {
        return;
    }
    unsafe {
        match h {
            Some(h) => {
                SetCapture(hwnd(h));
            }
            None => {
                let _ = ReleaseCapture();
            }
        }
    }
}
/// Take the keyboard.
pub fn focus(h: isize) {
    unsafe {
        smooth_platform::util::earn_foreground();
        let _ = SetForegroundWindow(hwnd(h));
        let _ = SetFocus(Some(hwnd(h)));
    }
}
fn held(k: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(k.0 as i32) < 0 }
}
/// Tell the input method where the caret is, so its window opens next to it.
pub fn caret(h: isize, x: i32, y: i32, height: i32) {
    use windows::Win32::UI::Input::Ime::*;
    unsafe {
        let c = ImmGetContext(hwnd(h));
        if !c.is_invalid() {
            let p = POINT { x, y };
            let _ = ImmSetCompositionWindow(c, &COMPOSITIONFORM { dwStyle: CFS_POINT, ptCurrentPos: p, rcArea: Default::default() });
            let _ = ImmSetCandidateWindow(c, &CANDIDATEFORM { dwIndex: 0, dwStyle: CFS_EXCLUDE, ptCurrentPos: p, rcArea: RECT { left: x, top: y, right: x + 1, bottom: y + height } });
            let _ = ImmReleaseContext(hwnd(h), c);
        }
    }
}

/// Whether an instance is running and has come far enough to be spoken to.
pub fn there() -> bool {
    unsafe { FindWindowW(HOST, &home()).is_ok() }
}
/// Send a request to the instance that is already running.
pub fn call(c: Call) -> Option<u32> {
    unsafe {
        let h = FindWindowW(HOST, &home()).ok()?;
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == 0 || pid == ASFW_ANY {
            return None;
        }
        if c == Call::Show {
            let path = smooth_platform::util::process_path(pid);
            if path.as_deref().map(std::path::Path::new).is_some_and(|host| std::env::current_exe().is_ok_and(|exe| exe == host)) {
                let _ = AllowSetForegroundWindow(pid);
            }
        }
        PostMessageW(Some(h), call_message(), WPARAM(c as usize), LPARAM(0)).ok().map(|_| pid)
    }
}
