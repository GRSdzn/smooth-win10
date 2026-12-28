//! Windows 10 preview. Keep Explorer and the portable build independent.
use smooth_core::config::{Agents, Config, Island};

pub fn checking() -> bool {
    static CHECKING: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    cfg!(test) || *CHECKING.get_or_init(|| std::env::args_os().nth(1).is_some_and(|v| v == "--check-graphics" || v == "--smoke-test"))
}

use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;

pub struct Overflow {
    explorer: u32,
    bounds: RECT,
    centre: i32,
    edge: i32,
    attempts: u8,
    monitor: isize,
    foreground: isize,
    opened: bool,
    button: isize,
}

fn popup(explorer: u32) -> Option<HWND> {
    unsafe {
        let h = FindWindowW(w!("NotifyIconOverflowWindow"), None).ok()?;
        let mut owner = 0;
        GetWindowThreadProcessId(h, Some(&mut owner));
        (owner == explorer && IsWindowVisible(h).as_bool()).then_some(h)
    }
}

fn placement(bounds: RECT, centre: i32, edge: i32, w: i32, h: i32) -> Option<(i32, i32)> {
    if w <= 0 || h <= 0 || w > bounds.right - bounds.left || h > bounds.bottom - bounds.top {
        return None;
    }
    Some(((centre - w / 2).clamp(bounds.left, bounds.right - w), (edge - h).clamp(bounds.top, bounds.bottom - h)))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PopupState {
    Wait(u64),
    Closed,
    Failed,
}

fn belongs(h: HWND, explorer: u32) -> bool {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    pid == explorer && explorer != 0
}

fn chevron(area: HWND, explorer: u32) -> Option<HWND> {
    let mut previous = None;
    unsafe {
        while let Ok(button) = FindWindowExW(Some(area), previous, w!("Button"), None) {
            previous = Some(button);
            if belongs(button, explorer) && GetDlgCtrlID(button) == 1502 && GetWindowLongW(button, GWL_STYLE) as u32 & WS_VISIBLE.0 != 0 {
                return Some(button);
            }
        }
    }
    None
}

impl Overflow {
    pub fn toggle(s: &crate::overlay::Overlay, anchor: smooth_core::Rect) -> Option<Self> {
        let m = &s.m;
        let gap = (crate::layout::GAP * s.scale).round() as i32;
        let top = s.island(Island::Status).map_or(anchor.y, |r| r.y);
        let edge = m.y + (top * s.scale).round() as i32 - gap;
        let bounds = RECT { left: m.x + gap, right: m.x + m.w - gap, top: m.y + gap, bottom: m.y + m.h - gap };
        let centre = m.x + (anchor.cx() * s.scale).round() as i32;
        for bar in smooth_platform::taskbar::explorer_bars() {
            unsafe {
                let Ok(area) = FindWindowExW(Some(bar), None, w!("TrayNotifyWnd"), None) else { continue };
                let mut explorer = 0;
                GetWindowThreadProcessId(bar, Some(&mut explorer));
                if !belongs(area, explorer) || !tray_owner(explorer) {
                    continue;
                }
                let Some(b) = chevron(area, explorer) else { continue };
                let closing = popup(explorer).is_some();
                let foreground = GetForegroundWindow().0 as isize;
                // Smooth's buttons use MA_NOACTIVATE. Let Explorer activate its own
                // popup on this user gesture, including over a full-screen window.
                if !closing {
                    let _ = AllowSetForegroundWindow(explorer);
                }
                PostMessageW(Some(b), BM_CLICK, WPARAM(0), LPARAM(0)).ok()?;
                let attempts = if !closing && crate::replacement::active() { 24 } else { 0 };
                return Some(Self { explorer, bounds, centre, edge, attempts, monitor: m.id, foreground, opened: false, button: b.0 as isize });
            }
        }
        None
    }

    /// Keep a link to this particular native flyout until Explorer dismisses it.
    /// The bar must stay reachable as the pointer crosses the gap into the icons.
    pub fn holds(&self, monitor: isize) -> bool {
        self.monitor == monitor && (self.opened || self.attempts > 0)
    }

    pub fn poll(&mut self) -> PopupState {
        if !crate::replacement::active() || !self.holds(self.monitor) {
            return PopupState::Closed;
        }
        let Some(h) = popup(self.explorer) else {
            if self.opened {
                return PopupState::Closed;
            }
            self.attempts -= 1;
            if self.attempts == 0 {
                return PopupState::Failed;
            }
            if self.attempts == 12 {
                // BM_CLICK can be ignored on an inactive parent. Send a single
                // button notification only if the original control still exists.
                unsafe {
                    let button = HWND(self.button as _);
                    if let Ok(area) = GetParent(button) {
                        if belongs(area, self.explorer) && chevron(area, self.explorer) == Some(button) && GetForegroundWindow().0 as isize == self.foreground {
                            let _ = PostMessageW(Some(area), WM_COMMAND, WPARAM(1502), LPARAM(self.button));
                        }
                    }
                }
            }
            return PopupState::Wait(20);
        };
        let mut r = RECT::default();
        unsafe {
            if GetWindowRect(h, &mut r).is_err() {
                return PopupState::Closed;
            }
            if let Some((x, y)) = placement(self.bounds, self.centre, self.edge, r.right - r.left, r.bottom - r.top) {
                if !self.opened || (r.left, r.top) != (x, y) {
                    let _ = SetWindowPos(h, Some(HWND_TOP), x, y, 0, 0, SWP_ASYNCWINDOWPOS | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER);
                }
                if !self.opened && GetForegroundWindow().0 as isize == self.foreground {
                    let _ = SetForegroundWindow(h);
                }
                self.opened = true;
            } else if !self.opened {
                self.attempts -= 1;
                return if self.attempts == 0 { PopupState::Failed } else { PopupState::Wait(20) };
            }
        }
        // Fast only during initial placement. No timer runs with the menu closed.
        self.attempts = self.attempts.saturating_sub(1);
        PopupState::Wait(if self.attempts > 20 { 20 } else { 125 })
    }
}

/// Ask the two Explorer toolbars for their own buttons. An application
/// doesn't need a Start shortcut to be usable from the tray.
// A read or press only belongs to the current desktop session. Workers
// receive weak handles. They cannot keep an old session alive on their own.
#[derive(Default)]
pub struct TraySession(std::sync::Arc<()>);

pub struct TrayPermit(std::sync::Weak<()>);

impl TraySession {
    pub fn permit(&self) -> TrayPermit {
        TrayPermit(std::sync::Arc::downgrade(&self.0))
    }
}
impl TrayPermit {
    pub fn active(&self) -> bool {
        self.0.strong_count() != 0
    }
}

fn is_system_explorer(folder: &str, path: &str) -> bool {
    !folder.is_empty() && path.rsplit_once('\\').is_some_and(|(directory, name)| directory.eq_ignore_ascii_case(folder.trim_end_matches('\\')) && name.eq_ignore_ascii_case("explorer.exe"))
}

/// The native taskbar classes alone do not identify the user's shell.
fn tray_owner(pid: u32) -> bool {
    use windows::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;
    if pid == 0 || !belongs(unsafe { GetShellWindow() }, pid) {
        return false;
    }
    let mut folder = [0u16; 512];
    let len = unsafe { GetSystemWindowsDirectoryW(Some(&mut folder)) } as usize;
    if len == 0 || len >= folder.len() {
        return false;
    }
    let folder = String::from_utf16_lossy(&folder[..len]);
    smooth_platform::util::process_path(pid).is_some_and(|p| is_system_explorer(&folder, &p))
}

#[test]
fn the_shell_must_be_the_system_copy_and_a_new_session_cannot_revive_old_buttons() {
    assert!(is_system_explorer(r"D:\Windows", r"d:\Windows\Explorer.EXE"));
    assert!(is_system_explorer(r"D:\Windows\", r"D:\WINDOWS\explorer.exe"));
    for fake in [r"D:\Tools\explorer.exe", r"D:\Windows\Tools\explorer.exe", r"D:\Windows\MyExplorer.exe", "Explorer.exe"] {
        assert!(!is_system_explorer(r"D:\Windows", fake));
    }
    let session = TraySession::default();
    let old_click = session.permit();
    let old_list = session.permit();
    assert!(old_click.active() && old_list.active());
    drop(session);
    let next = TraySession::default();
    assert!(!old_click.active() && !old_list.active() && next.permit().active());
}

fn tray_toolbar(primary: bool) -> Option<(HWND, u32)> {
    unsafe {
        let bars = smooth_platform::taskbar::explorer_bars();
        let host = if primary {
            bars.iter().find_map(|bar| {
                let area = FindWindowExW(Some(*bar), None, w!("TrayNotifyWnd"), None).ok()?;
                FindWindowExW(Some(area), None, w!("SysPager"), None).ok()
            })?
        } else {
            FindWindowW(w!("NotifyIconOverflowWindow"), None).ok()?
        };
        let tb = FindWindowExW(Some(host), None, w!("ToolbarWindow32"), None).ok()?;
        let mut pid = 0;
        GetWindowThreadProcessId(host, Some(&mut pid));
        (belongs(tb, pid) && tray_owner(pid) && GetDlgCtrlID(tb) == 1504 && bars.into_iter().any(|bar| belongs(bar, pid))).then_some((tb, pid))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BackgroundIcon {
    pub key: String,
    pub name: String,
    pub app: Option<String>,
}

impl BackgroundIcon {
    fn primary(&self) -> bool {
        self.key.starts_with("primary:")
    }

    /// Keep pin preferences from earlier builds, while the actual button
    /// stays identified by its toolbar, product label and occurrence.
    pub fn layout_key(&self) -> &str {
        if self.primary() {
            self.app.as_deref().unwrap_or(&self.key)
        } else {
            &self.key
        }
    }
}

fn label_hash(name: &str) -> u64 {
    name.bytes().fold(0xcbf29ce484222325_u64, |v, b| (v ^ b as u64).wrapping_mul(0x100000001b3))
}

fn icon_key(name: &str, occurrence: usize, primary: bool) -> String {
    // Tooltip contents must never enter config.toml. Only store a stable
    // local identifier for a layout preference. Recheck the label on invoke.
    let hash = label_hash(&name.to_lowercase());
    let area = if primary { "primary" } else { "overflow" };
    format!("{area}:{hash:016x}:{occurrence}")
}

pub fn background(permit: &TrayPermit) -> Vec<BackgroundIcon> {
    let mut list = Vec::new();
    for primary in [false, true] {
        visit_background(permit, primary, |_, icon| {
            list.push(icon);
            false
        });
    }
    list
}

fn unavailable(a: &windows::Win32::UI::Accessibility::IAccessible, child: &windows::Win32::System::Variant::VARIANT) -> bool {
    // Explorer leaves a hidden mirror of some overflow buttons in SysPager.
    // The toolbar window itself may be hidden, so test the individual child.
    const UNAVAILABLE_OR_HIDDEN: u32 = 0x1 | 0x8000 | 0x10000;
    unsafe { a.get_accState(child) }.ok().and_then(|state| u32::try_from(&state).ok()).is_some_and(|s| s & UNAVAILABLE_OR_HIDDEN != 0)
}
pub fn bluetooth_icon(name: &str) -> bool {
    // An app may mention a Bluetooth device in its status text.
    matches!(product(name).as_deref(), Some("bluetooth" | "bluetooth devices" | "устройства bluetooth" | "urządzenia bluetooth"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Button {
    toolbar: isize,
    owner: u32,
    index: i32,
    label: u64,
    x: i32,
    y: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gesture {
    Left,
    Double,
    Right,
}

impl Button {
    fn send(self, permit: &TrayPermit, gesture: Gesture) -> bool {
        use windows::Win32::Foundation::POINT;
        use windows::Win32::Graphics::Gdi::ScreenToClient;
        let h = HWND(self.toolbar as _);
        let mut p = POINT { x: self.x, y: self.y };
        let mut client = RECT::default();
        unsafe {
            if !permit.active()
                || checking()
                || !tray_owner(self.owner)
                || !belongs(h, self.owner)
                || GetDlgCtrlID(h) != 1504
                || !ScreenToClient(h, &mut p).as_bool()
                || GetClientRect(h, &mut client).is_err()
                || p.x < 0
                || p.y < 0
                || p.x >= client.right
                || p.y >= client.bottom
                || p.x > 32767
                || p.y > 32767
            {
                return false;
            }
            let point = LPARAM((p.x | (p.y << 16)) as isize);
            let (down, up, button) = match gesture {
                Gesture::Left => (WM_LBUTTONDOWN, WM_LBUTTONUP, 1),
                Gesture::Double => (WM_LBUTTONDBLCLK, WM_LBUTTONUP, 1),
                Gesture::Right => (WM_RBUTTONDOWN, WM_RBUTTONUP, 2),
            };
            if !permit.active() {
                return false;
            }
            let _ = AllowSetForegroundWindow(self.owner);
            PostMessageW(Some(h), down, WPARAM(button), point).is_ok() && PostMessageW(Some(h), up, WPARAM(0), point).is_ok()
        }
    }
}

fn locate(permit: &TrayPermit, wanted: &BackgroundIcon) -> Option<Button> {
    let mut button = None;
    let confirmed = visit_background(permit, wanted.primary(), |b, icon| {
        if icon.key != wanted.key || icon.name != wanted.name {
            return false;
        }
        button = Some(b);
        true
    });
    if confirmed {
        button
    } else {
        None
    }
}

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

static TRAY_SEQUENCE: AtomicUsize = AtomicUsize::new(0);

type Focus = (isize, u32);
fn focus(window: isize) -> Focus {
    (window, smooth_platform::wins::pid(HWND(window as _)))
}

#[derive(Clone, Copy)]
pub struct TrayAction {
    gesture: Gesture,
    sequence: usize,
    at: Instant,
    foreground: Focus,
    before: Option<Focus>,
}

#[derive(Clone, Copy)]
struct Press {
    sequence: usize,
    at: Instant,
    button: Button,
    completed: bool,
    foreground: Focus,
}

#[derive(PartialEq, Eq)]
enum Delivery {
    Failed,
    First,
    Complete,
}

impl Press {
    // A real second press can arrive before or after an automatic double.
    fn next(self, action: &TrayAction, button: Button, interval: Duration) -> Option<Gesture> {
        if self.sequence.wrapping_add(1) != action.sequence || self.button != button || action.at.saturating_duration_since(self.at) >= interval {
            return Some(Gesture::Left);
        }
        (!self.completed && self.foreground == action.before.unwrap_or(action.foreground)).then_some(Gesture::Double)
    }
}

impl TrayAction {
    /// Capture on the UI thread, including for actions handled by Smooth.
    /// A later press cancels pending work even if COM workers run out of order.
    pub fn capture(right: bool, double: bool, before: isize) -> Self {
        let sequence = TRAY_SEQUENCE.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        let foreground = focus(smooth_platform::wins::foreground());
        let before = (foreground.1 == std::process::id() && before != 0).then(|| focus(before)).filter(|p| p.1 != 0);
        let gesture = if right {
            Gesture::Right
        } else if double {
            Gesture::Double
        } else {
            Gesture::Left
        };
        Self { gesture, sequence, at: Instant::now(), foreground, before }
    }

    fn current(&mut self, sequence: usize, foreground: Focus) -> bool {
        if self.sequence != sequence || foreground.1 == 0 {
            return false;
        }
        // Closing our own flyout can restore the previous foreground once.
        if self.before == Some(foreground) {
            self.foreground = foreground;
            self.before = None;
        }
        self.foreground == foreground
    }

    fn post(self, permit: &TrayPermit, button: Button, gesture: Gesture) -> Delivery {
        static LAST: std::sync::Mutex<Option<Press>> = std::sync::Mutex::new(None);
        let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
        if self.sequence != TRAY_SEQUENCE.load(Ordering::Relaxed) {
            return Delivery::Complete;
        }
        let mut event = gesture;
        if self.gesture == Gesture::Left && gesture == Gesture::Left {
            if let Some(previous) = last.take() {
                let Some(next) = previous.next(&self, button, smooth_platform::tray::double_click_time()) else { return Delivery::Complete };
                event = next;
            }
        }
        if !button.send(permit, event) {
            return Delivery::Failed;
        }
        *last = (self.gesture == Gesture::Left && event == gesture).then_some(Press {
            sequence: self.sequence,
            at: self.at,
            button,
            completed: event == Gesture::Double,
            foreground: self.before.unwrap_or(self.foreground),
        });
        if event == Gesture::Left {
            Delivery::First
        } else {
            Delivery::Complete
        }
    }

    /// COM worker. The path only identifies a window to observe. Only
    /// Explorer can dispatch clicks, never launch or focus by tooltip.
    pub fn invoke(self, permit: &TrayPermit, wanted: &BackgroundIcon, exe: Option<&str>) -> bool {
        use smooth_platform::wins;
        let mut action = self;
        let mut current = || permit.active() && action.at.elapsed() < Duration::from_secs(1) && action.current(TRAY_SEQUENCE.load(Ordering::Relaxed), focus(wins::foreground()));
        if !current() {
            return true;
        }
        let active = self.before.unwrap_or(self.foreground).1;
        let observe = || exe.and_then(|path| wins::tray_window(path, active));
        let window = if self.gesture == Gesture::Left { observe() } else { None };
        dispatch(
            self.gesture,
            current,
            || locate(permit, wanted),
            |b, g| self.post(permit, b, g),
            || {
                let Some(w) = window else { return false };
                let delay = smooth_platform::tray::double_click_time() / 3;
                std::thread::sleep(delay.clamp(Duration::from_millis(70), Duration::from_millis(160)));
                w.unchanged() && observe() == window
            },
            || window.is_some_and(|w| w.unchanged()),
        )
    }
}

/// Cancellation is a handled gesture, not a delivery error. Both explicit
/// and automatic doubles re-resolve the physical button and check focus.
fn dispatch(
    gesture: Gesture,
    mut current: impl FnMut() -> bool,
    mut find: impl FnMut() -> Option<Button>,
    mut post: impl FnMut(Button, Gesture) -> Delivery,
    retry: impl FnOnce() -> bool,
    unchanged: impl FnOnce() -> bool,
) -> bool {
    if !current() {
        return true;
    }
    let button = find();
    if !current() {
        return true;
    }
    let Some(button) = button else { return false };
    let first = if gesture == Gesture::Right { Gesture::Right } else { Gesture::Left };
    match post(button, first) {
        Delivery::Failed => return false,
        Delivery::First => {}
        Delivery::Complete => return true,
    }
    let auto = gesture == Gesture::Left;
    if auto && (!current() || !retry()) {
        return true;
    }
    if !current() || find() != Some(button) {
        return true;
    }
    if (auto && !unchanged()) || !current() {
        return true;
    }
    post(button, Gesture::Double) != Delivery::Failed
}

// Enumerate even while the flyout is hidden. Keep the COM interface local
// to this visit and re-resolve the physical button before each gesture.
fn visit_background(permit: &TrayPermit, primary: bool, mut visit: impl FnMut(Button, BackgroundIcon) -> bool) -> bool {
    use windows::core::Interface;
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::UI::Accessibility::{AccessibleObjectFromWindow, IAccessible};
    if checking() || !permit.active() {
        return false;
    }
    unsafe {
        let Some((tb, pid)) = tray_toolbar(primary) else { return false };
        let mut ptr = std::ptr::null_mut();
        if AccessibleObjectFromWindow(tb, OBJID_CLIENT.0 as u32, &IAccessible::IID, &mut ptr).is_err() || ptr.is_null() {
            return false;
        }
        let a = IAccessible::from_raw(ptr);
        let mut counts = std::collections::HashMap::<String, usize>::new();
        for i in 1..=a.accChildCount().unwrap_or(0).min(64) {
            if !permit.active() {
                return false;
            }
            let child = VARIANT::from(i);
            if unavailable(&a, &child) {
                continue;
            }
            let (mut x, mut y, mut w, mut h) = (0, 0, 0, 0);
            if a.accLocation(&mut x, &mut y, &mut w, &mut h, &child).is_err() || w <= 0 || h <= 0 {
                continue;
            }
            let Ok(label) = a.get_accName(&child) else { continue };
            let text = label.to_string();
            let name: String = text.lines().next().unwrap_or("").trim().chars().filter(|c| !c.is_control()).take(96).collect();
            if name.is_empty() {
                continue;
            }
            let tag = product(&name).unwrap_or_else(|| name.to_lowercase());
            let n = counts.entry(tag.clone()).or_default();
            let key = icon_key(&tag, *n, primary);
            *n += 1;
            let button = Button { toolbar: tb.0 as isize, owner: pid, index: i, label: label_hash(&text), x: x.saturating_add(w / 2), y: y.saturating_add(h / 2) };
            if visit(button, BackgroundIcon { key, name, app: None }) {
                // MSAA exposes mutable child indices. Recheck the selected
                // child after resolving its label, including its full bounds.
                let bounds = (x, y, w, h);
                return !unavailable(&a, &child) && a.accLocation(&mut x, &mut y, &mut w, &mut h, &child).is_ok() && (x, y, w, h) == bounds && a.get_accName(&child).is_ok_and(|s| s == label);
            }
        }
    }
    false
}

pub fn resolve_icons(st: &crate::state::State, icons: &mut [BackgroundIcon]) -> Vec<String> {
    let mut promoted = Vec::new();
    for icon in icons {
        let Some(name) = product(&icon.name) else { continue };
        icon.app = promoted_apps(st, std::slice::from_ref(&name)).into_iter().next();
        if icon.primary() {
            if let Some(id) = &icon.app {
                if promoted.contains(id) {
                    // Another button, same process. Keep a distinct native action.
                    icon.app = None;
                } else {
                    promoted.push(id.clone());
                }
            }
        } else if icon.app.is_none() {
            let mut programs = st.wins.iter().filter(|w| !w.exe.is_empty() && smooth_platform::util::file_stem(&w.exe).to_lowercase() == name);
            if let Some(w) = programs.next().filter(|w| programs.all(|p| p.exe.eq_ignore_ascii_case(&w.exe))) {
                icon.app = Some(w.exe.clone());
            }
        }
    }
    promoted
}

fn product(label: &str) -> Option<String> {
    let line = label.lines().next()?.trim();
    let name = [" - ", " — ", " · ", " (", ": "].into_iter().fold(line, |s, split| s.split_once(split).map_or(s, |(left, _)| left)).trim();
    (name.len() >= 2 && name.len() <= 80 && !name.contains(['\\', '/', ':'])).then(|| name.to_lowercase())
}

pub fn promoted_apps(st: &crate::state::State, names: &[String]) -> Vec<String> {
    let mut ids = Vec::new();
    // Only resolve exact, unambiguous product names against the local app
    // catalogue. In particular a network name is not a launch command.
    for name in names {
        // The tray tooltip can include “Desktop” even when AppsFolder and
        // the program's executable both use the shorter product name.
        let mut matches = st.apps.iter().filter(|app| {
            if app.id.is_empty() {
                return false;
            }
            let listed = app.name.to_lowercase();
            if listed == *name {
                return true;
            }
            if !app.target.to_ascii_lowercase().ends_with(".exe") {
                return false;
            }
            let exe = smooth_platform::util::file_stem(&app.target).to_lowercase();
            exe == *name || (exe == listed && name.strip_suffix(" desktop") == Some(listed.as_str()))
        });
        let Some(app) = matches.next() else { continue };
        if matches.any(|other| other.id != app.id) || ids.contains(&app.id) {
            continue;
        }
        ids.push(app.id.clone());
    }
    ids
}

pub fn settings(c: &mut Config) {
    restrict(c);
    // Migrate only the exact old preset. Keep user-selected widgets and pinned apps.
    if c.bar.order == [Island::Disk, Island::Memory, Island::Cpu, Island::Status, Island::Pill, Island::Apps] {
        c.bar.order = smooth_core::config::Bar::default().order;
        c.bar.floating_panels = true;
        c.bar.magnify = true;
    }
}

/// Reapply platform limits after edits without replacing the new layout.
pub fn restrict(c: &mut Config) {
    if crate::replacement::active() {
        c.bar.edge = smooth_core::config::Edge::Bottom;
    }
    c.general.replace_taskbar = false;
    c.general.win_key = false;
    c.general.alt_tab = false;
    c.general.media_keys = false;
    c.general.clips_key = false;
    c.general.updates = false;
    c.general.welcomed = true;
    c.bar.reserve_space = false;

    c.bar.order.retain(|i| !matches!(*i, Island::Ai | Island::Tray | Island::ScreenTime));
    c.feeds.clipboard = false;
    c.home.stash = false;
    c.alerts.codes = false;
    c.alerts.shots = false;
    c.alerts.agents = Agents::Off;
    c.ai.t3 = false;
    c.ai.codex = false;
    c.search.files = false;
    c.search.recent = false;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overflow_clears_the_dock_and_respects_monitor_edges() {
        let bounds = RECT { left: 12, top: 12, right: 2548, bottom: 1588 };
        assert_eq!(placement(bounds, 2148, 1513, 120, 60), Some((2088, 1453)));
        assert_eq!(placement(bounds, 2547, 1513, 300, 120), Some((2248, 1393)));
        assert_eq!(placement(bounds, 0, 1513, 120, 60), Some((12, 1453)));
        assert_eq!(placement(bounds, 0, 1513, 0, 60), None);
    }
    #[test]
    fn hides_the_bar_only_after_the_overflow_closes() {
        let mut native = Overflow { explorer: 1, monitor: 9, bounds: RECT::default(), centre: 40, edge: 55, attempts: 24, foreground: 0, opened: false, button: 0 };
        assert!(native.holds(9));
        assert!(!native.holds(4));
        native.attempts = 0;
        native.opened = true;
        assert!(native.holds(9));
        native.opened = false;
        assert!(!native.holds(9));
    }

    const BUTTON: Button = Button { toolbar: 9, owner: 25, index: 2, label: 17, x: 8, y: 8 };

    #[test]
    fn tray_dispatch_retries_only_the_original_unanswered_click() {
        use Gesture::*;
        let same = Some(BUTTON);
        let moved = Some(Button { x: 30, ..BUTTON });
        let replaced = Some(Button { label: 22, ..BUTTON });
        // The two callbacks stand in for the observation after waiting
        // and the final check after the second MSAA lookup.
        for (request, retry, unchanged, second, fail, expected, success) in [
            (Left, false, false, same, None, &[Left][..], true), // already opened, menu or unknown owner
            (Left, true, true, same, None, &[Left, Double], true),
            (Left, true, false, same, None, &[Left], true),
            (Right, true, true, same, None, &[Right], true),
            (Left, true, true, moved, None, &[Left], true),
            (Left, true, true, replaced, None, &[Left], true),
            (Left, true, true, None, None, &[Left], true),
            (Left, true, true, same, Some(Left), &[Left], false),
            (Left, true, true, same, Some(Double), &[Left, Double], false),
            (Double, false, false, same, None, &[Left, Double], true),
            (Double, false, false, moved, None, &[Left], true),
            (Double, false, false, replaced, None, &[Left], true),
        ] {
            let mut locations = [same, second].into_iter();
            let mut sent = Vec::new();
            let ok = dispatch(
                request,
                || true,
                || locations.next().unwrap(),
                |b, event| {
                    assert_eq!(b, BUTTON);
                    sent.push(event);
                    if fail == Some(event) {
                        Delivery::Failed
                    } else if event == Left {
                        Delivery::First
                    } else {
                        Delivery::Complete
                    }
                },
                || {
                    assert_eq!(request, Left);
                    retry
                },
                || {
                    assert_eq!(request, Left);
                    unchanged
                },
            );
            assert_eq!(ok, success);
            assert_eq!(sent, expected);
        }
        assert!(!dispatch(Left, || true, || None, |_, _| unreachable!(), || unreachable!(), || unreachable!()));
    }

    fn action() -> TrayAction {
        TrayAction { gesture: Gesture::Left, sequence: 7, at: Instant::now(), foreground: (10, 11), before: Some((20, 22)) }
    }

    #[test]
    fn tray_focus_can_return_once_and_cancels_stale_work_during_either_lookup() {
        let mut a = action();
        assert!(a.current(7, (10, 11)));
        assert!(a.current(7, (20, 22)));
        assert!(!a.current(7, (10, 11)));
        assert!(!a.current(7, (20, 99)));
        assert!(!a.current(8, (20, 22)));
        assert!(!a.current(7, (0, 0)));
        for change in 1..=2 {
            let lookups = std::cell::Cell::new(0);
            let mut sent = Vec::new();
            let mut a = action();
            assert!(dispatch(
                Gesture::Left,
                || a.current(7, if lookups.get() == change { (30, 33) } else { (10, 11) }),
                || {
                    lookups.set(lookups.get() + 1);
                    Some(BUTTON)
                },
                |_, event| {
                    sent.push(event);
                    Delivery::First
                },
                || true,
                || true,
            ));
            assert_eq!(sent.len(), change - 1);
        }
    }

    #[test]
    fn second_physical_press_does_not_repeat_an_automatic_double() {
        let a = action();
        let interval = Duration::from_millis(500);
        let press = Press { sequence: 6, at: a.at, button: BUTTON, completed: false, foreground: (20, 22) };
        assert_eq!(press.next(&a, BUTTON, interval), Some(Gesture::Double));
        assert_eq!(Press { completed: true, ..press }.next(&a, BUTTON, interval), None);
        assert_eq!(Press { foreground: (99, 99), ..press }.next(&a, BUTTON, interval), None);
        assert_eq!(press.next(&a, Button { label: 27, ..BUTTON }, interval), Some(Gesture::Left));
        assert_eq!(press.next(&TrayAction { sequence: 8, ..a }, BUTTON, interval), Some(Gesture::Left));
        assert_eq!(press.next(&TrayAction { at: a.at + interval, ..a }, BUTTON, interval), Some(Gesture::Left));
    }

    #[test]
    fn pinned_shortcuts_must_resolve_to_one_installed_product() {
        use smooth_platform::apps::App;
        let look = smooth_platform::util::SystemLook::preview(true);
        let mut st = crate::state::State::new(Config::default(), look);
        st.apps.push(App { id: "local".into(), name: "Chat Desktop".into(), target: r"D:\Programs\Chat.exe".into(), ..Default::default() });
        let labels = ["Chat (2)", "Chat Desktop\nStatus", "chat", "chat exe", "Unknown", "D:\\Programs\\Chat.exe", "https://example.com"].into_iter().filter_map(product).collect::<Vec<_>>();
        assert_eq!(promoted_apps(&st, &labels), ["local"]);
        st.apps.push(App { id: "different".into(), name: "Chat".into(), ..Default::default() });
        assert!(promoted_apps(&st, &["chat".into()]).is_empty());
    }
    #[test]
    fn desktop_suffix_requires_an_exact_executable_and_a_unique_match() {
        use smooth_platform::apps::App;
        let look = smooth_platform::util::SystemLook::preview(true);
        let mut st = crate::state::State::new(Config::default(), look);
        st.apps.push(App { id: "local".into(), name: "Chat".into(), target: r"D:\Programs\Chat.exe".into(), ..Default::default() });
        let names = [product("Chat Desktop").unwrap()];
        assert_eq!(promoted_apps(&st, &names), ["local"]);
        st.apps[0].target = r"D:\Programs\Other.exe".into();
        assert!(promoted_apps(&st, &names).is_empty());
        st.apps[0].target = r"D:\Programs\Chat.exe".into();
        st.apps.push(App { id: "another".into(), name: "Chat Desktop".into(), ..Default::default() });
        assert!(promoted_apps(&st, &names).is_empty());
    }
    #[test]
    fn previous_profile_keeps_windows_shortcuts_and_enables_standalone_win() {
        let mut c = Config::default();
        c.general.win_key = false;
        settings(&mut c);
        assert!(c.general.smooth_start && !c.general.win_key);
        c.general.smooth_start = false;
        settings(&mut c);
        assert!(!c.general.smooth_start);
    }
    #[test]
    fn tray_labels_and_native_buttons_stay_distinct() {
        use smooth_platform::apps::App;
        let look = smooth_platform::util::SystemLook::preview(true);
        let mut st = crate::state::State::new(Config::default(), look);
        st.apps.push(App { id: "local".into(), name: "Chat".into(), target: r"D:\Programs\Chat.exe".into(), ..Default::default() });
        let make = |s: &str, i, primary| BackgroundIcon { key: icon_key(s, i, primary), name: s.into(), app: None };
        let mut icons = vec![make("Chat", 0, false), make("Chat", 0, true), make("Chat", 1, true), make("Unknown", 0, true)];
        st.promoted = resolve_icons(&st, &mut icons);
        st.background = icons;
        let keys: Vec<_> = st.tray_keys().collect();
        assert_eq!(keys.len(), 4);
        assert_eq!(keys[0], "local");
        assert_eq!(keys.iter().collect::<std::collections::HashSet<_>>().len(), 4);
        assert_eq!(st.status_tray(1706.0), ["local"]);
        assert!(bluetooth_icon("Устройства Bluetooth"));
        assert!(bluetooth_icon("Bluetooth Devices"));
        assert!(bluetooth_icon("Urządzenia Bluetooth"));
        assert!(!bluetooth_icon("MyBluetoothClient"));
        assert!(!bluetooth_icon("Audio - Bluetooth"));
        assert!(!bluetooth_icon("Bluetooth Audio Manager"));
    }
    #[test]
    fn migrate_only_the_previous_preset() {
        use Island::*;
        let mut c = Config::default();
        c.bar.order = vec![Disk, Memory, Cpu, Status, Pill, Apps];
        c.bar.pins = Some(vec!["keep".into()]);
        settings(&mut c);
        assert_eq!(c.bar.order, [Cpu, Pill, Apps, Status]);
        c.bar.order.push(Memory);
        settings(&mut c);
        assert!(c.bar.order.contains(&Memory));
        c.bar.order = vec![Disk, Memory, Cpu, Status, Pill, Apps];
        restrict(&mut c);
        assert_eq!(c.bar.order, [Disk, Memory, Cpu, Status, Pill, Apps]);
        assert_eq!(c.bar.pins.unwrap(), ["keep"]);
    }

    #[test]
    fn preview_cannot_take_over_or_replace_itself() {
        let mut c = Config::default();
        for _ in 0..2 {
            c.general.replace_taskbar = true;
            c.general.updates = true;
            c.feeds.clipboard = true;
            settings(&mut c);
            assert!(!c.general.replace_taskbar && !c.general.updates && !c.feeds.clipboard);
            assert!(!c.general.win_key && !c.general.alt_tab && !c.bar.reserve_space);
            assert!(!c.bar.order.contains(&Island::Ai));
            assert!(!c.home.stash);
            assert!(c.home.notifications);
            c.home.notifications = false;
            settings(&mut c);
            assert!(!c.home.notifications);
            c.home.notifications = true;
        }
    }
}
