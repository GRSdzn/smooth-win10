//! Windows 10 preview. Keep Explorer and the portable build independent.
use smooth_core::config::{Agents, Config, Island};

pub fn checking() -> bool {
    static CHECKING: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    cfg!(test) || *CHECKING.get_or_init(|| std::env::args_os().nth(1).is_some_and(|v| v == "--check-graphics" || v == "--smoke-test"))
}

use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;

#[path = "tray_popup.rs"]
mod tray_popup;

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

/// Explorer marks children of the collapsed flyout as invisible *and*
/// offscreen. A disabled placeholder or a hidden primary copy is different.
fn offered(primary: bool, state: u32) -> bool {
    const DISABLED: u32 = 1;
    const HIDDEN: u32 = 0x8000;
    const OUT: u32 = 0x10000;
    let visibility = state & (HIDDEN | OUT);
    state & DISABLED == 0 && (visibility == 0 || !primary && visibility == (HIDDEN | OUT))
}

fn unavailable(a: &windows::Win32::UI::Accessibility::IAccessible, child: &windows::Win32::System::Variant::VARIANT, primary: bool) -> bool {
    unsafe { a.get_accState(child) }.ok().and_then(|state| u32::try_from(&state).ok()).is_none_or(|s| !offered(primary, s))
}

/// Classify the complete Explorer status, before reducing it to a name.
/// Never reject a program just because its name contains "WiFi" or "Audio".
fn system_status(primary: bool, text: &str) -> bool {
    if !primary {
        return false;
    }
    let clean = text.trim().to_lowercase().replace(['\u{a0}', '\u{202f}'], " ");
    let mut lines = clean.lines().map(str::trim).filter(|l| !l.is_empty());
    let first = lines.next().unwrap_or_default();
    let access = |line: &str| {
        matches!(
            line,
            "доступ к интернету"
                | "без доступа к интернету"
                | "нет доступа к интернету"
                | "без доступа к сети"
                | "локальная сеть"
                | "internet access"
                | "no internet access"
                | "no network access"
                | "internet"
                | "no internet"
                | "dostęp do internetu"
                | "brak dostępu do internetu"
                | "brak dostępu do sieci"
        )
    };
    if access(first) || lines.any(access) {
        return true;
    }
    if matches!(
        first,
        "wi-fi"
            | "wifi"
            | "ethernet"
            | "сеть"
            | "network"
            | "sieć"
            | "режим в самолете"
            | "режим в самолёте"
            | "airplane mode"
            | "tryb samolotowy"
            | "not connected - connections are available"
            | "not connected - no connections are available"
            | "не подключено: есть доступные подключения"
            | "не подключено: нет доступных подключений"
            | "не подключено - есть доступные подключения"
            | "не подключено - нет доступных подключений"
            | "no audio output device is installed."
            | "выходное аудиоустройство не установлено."
            | "звук отключен"
            | "speakers"
            | "динамики"
            | "głośniki"
    ) {
        return true;
    }
    if let Some((device, level)) = first.rsplit_once(':') {
        let volume = level.trim().strip_suffix('%').and_then(|s| s.trim().parse::<u8>().ok()).is_some_and(|x| x <= 100)
            || matches!(level.trim(), "muted" | "звук отключен" | "звук отключён" | "отключено" | "выкл." | "wyciszone");
        if volume
            && (["динамики", "наушники", "головн", "гарнитура", "цифровое аудио", "громкоговорители", "speakers", "headset", "headphones", "digital audio", "głośniki", "słuchawki"]
                .iter()
                .any(|prefix| device.starts_with(prefix))
                || device.contains(" audio")
                || device.contains("hdmi"))
        {
            return true;
        }
    }
    let time_or_percent = first.starts_with(|c: char| c.is_ascii_digit()) || first.contains('%');
    matches!(first, "полностью заряжена" | "батарея полностью заряжена" | "полностью заряжено" | "fully charged" | "w pełni naładowana" | "батарея отсутствует" | "no battery is detected")
        || time_or_percent
            && [
                "заряд",
                "остал",
                "до полной",
                "аккумулятор",
                "батаре",
                "питание от сети",
                "подключен",
                "подключён",
                "remaining",
                "until full",
                "plugged in",
                "battery",
                "charging",
                "fully charged",
                "pozosta",
                "ładowan",
                "zasilani",
                "baterii",
                "naładowan",
            ]
            .iter()
            .any(|word| first.contains(word))
}

#[test]
fn status_and_collapsed_tray_buttons_are_distinct() {
    assert!(!offered(false, 0x8001));
    assert!(offered(false, 0x18000));
    assert!(!offered(true, 0x18000));
    assert!(!offered(true, 0x8000));
    assert!(offered(true, 0));
    for label in [
        "2 ч. 35 мин. до полной зарядки",
        "Осталось 2 ч. (40%)",
        "Динамики: 49%",
        "Guest\nДоступ к Интернету\n\nWi-Fi\nДоступ к Интернету",
        "Headphones (USB): 45%",
        "Home\r\nInternet access",
        "Słuchawki: 35%",
        "42% remaining",
        "Guest\nBrak dostępu do Internetu",
        "WiFi",
    ] {
        assert!(system_status(true, label), "{label}");
        assert!(!system_status(false, label));
    }
    for name in ["Happ", "Bluetooth Devices", "WiFi Manager", "Proton VPN", "Network Monitor", "GPU: 40%", "Audio Editor", "Chat (5)", "Battery Buddy", "Drive Sync: 100%"] {
        assert!(!system_status(true, name), "{name}");
    }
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

impl Gesture {
    // A hidden Explorer toolbar never got the physical cursor move over
    // this item. Establish its hot button before asking for the menu.
    // Explorer dispatches the application's own versioned notification.
    // The global mouse position, focus and app-specific commands stay native.
    fn messages(self) -> &'static [(u32, usize)] {
        match self {
            Self::Left => &[(WM_LBUTTONDOWN, 1), (WM_LBUTTONUP, 0)],
            Self::Double => &[(WM_LBUTTONDBLCLK, 1), (WM_LBUTTONUP, 0)],
            Self::Right => &[(WM_MOUSEMOVE, 0), (WM_RBUTTONDOWN, 2), (WM_RBUTTONUP, 0)],
        }
    }

    fn send(self, mut post: impl FnMut(u32, usize) -> bool) -> bool {
        self.messages().iter().all(|&(message, keys)| post(message, keys))
    }
}

#[test]
fn native_shortcut_menu_primes_the_exact_item_and_never_activates_it() {
    let mut trace = Vec::new();
    assert!(Gesture::Right.send(|msg, flags| {
        trace.push((msg, flags));
        true
    }));
    assert_eq!(trace, [(WM_MOUSEMOVE, 0), (WM_RBUTTONDOWN, 2), (WM_RBUTTONUP, 0)]);
    for fail_at in 0..trace.len() {
        let mut sent = vec![];
        assert!(!Gesture::Right.send(|m, f| {
            sent.push((m, f));
            sent.len() != fail_at + 1
        }));
        assert_eq!(sent, trace[..=fail_at]);
    }
    assert_eq!(Gesture::Left.messages(), [(WM_LBUTTONDOWN, 1), (WM_LBUTTONUP, 0)]);
    assert_eq!(Gesture::Double.messages(), [(WM_LBUTTONDBLCLK, 1), (WM_LBUTTONUP, 0)]);
}

impl Button {
    // At sign-in the hidden Explorer toolbar can be 0×0 until the first
    // native open. Never synthesize a click outside an empty client area.
    fn collapsed_default(self, permit: &TrayPermit, h: HWND) -> bool {
        use windows::core::Interface;
        use windows::Win32::System::Variant::VARIANT;
        use windows::Win32::UI::Accessibility::{AccessibleObjectFromWindow, IAccessible};
        if tray_toolbar(false) != Some((h, self.owner)) || self.index < 1 {
            return false;
        }
        unsafe {
            let mut raw = std::ptr::null_mut();
            if AccessibleObjectFromWindow(h, OBJID_CLIENT.0 as u32, &IAccessible::IID, &mut raw).is_err() || raw.is_null() {
                return false;
            }
            let a = IAccessible::from_raw(raw);
            let child = VARIANT::from(self.index);
            let (mut x, mut y, mut w, mut height) = (0, 0, 0, 0);
            if unavailable(&a, &child, false)
                || a.accLocation(&mut x, &mut y, &mut w, &mut height, &child).is_err()
                || w <= 0
                || height <= 0
                || x.saturating_add(w / 2) != self.x
                || y.saturating_add(height / 2) != self.y
                || !a.get_accName(&child).is_ok_and(|s| label_hash(&s.to_string()) == self.label)
                || !permit.active()
                || !belongs(h, self.owner)
            {
                return false;
            }
            let _ = AllowSetForegroundWindow(self.owner);
            a.accDoDefaultAction(&child).is_ok()
        }
    }

    // The accessible rectangle is in physical screen pixels. Check the
    // conversion even when the Explorer toolbar itself is hidden.
    fn client_point(self, h: HWND) -> Option<(i32, i32, RECT)> {
        use windows::Win32::Foundation::POINT;
        use windows::Win32::Graphics::Gdi::ScreenToClient;
        let mut p = POINT { x: self.x, y: self.y };
        let mut client = RECT::default();
        unsafe {
            if !ScreenToClient(h, &mut p).as_bool() || GetClientRect(h, &mut client).is_err() || !(0..=32767).contains(&p.x) || !(0..=32767).contains(&p.y) {
                return None;
            }
        }
        Some((p.x, p.y, client))
    }

    fn send(self, permit: &TrayPermit, gesture: Gesture) -> bool {
        let h = HWND(self.toolbar as _);
        unsafe {
            if !permit.active() || checking() || !tray_owner(self.owner) || !belongs(h, self.owner) || GetDlgCtrlID(h) != 1504 {
                return false;
            }
            let Some((x, y, client)) = self.client_point(h) else { return false };
            if x >= client.right || y >= client.bottom {
                return client.right == 0 && client.bottom == 0 && gesture == Gesture::Left && self.collapsed_default(permit, h);
            }
            let point = LPARAM((x | (y << 16)) as isize);
            if !permit.active() {
                return false;
            }
            let _ = AllowSetForegroundWindow(self.owner);
            gesture.send(|message, flags| PostMessageW(Some(h), message, WPARAM(flags), point).is_ok())
        }
    }
}

fn counter_base(name: &str) -> &str {
    // Drop a final unread count only. Status words, account names and
    // digits in a product name must still distinguish different buttons.
    if let Some((base, count)) = name.strip_suffix(')').and_then(|s| s.rsplit_once(" (")) {
        if !base.is_empty() && !count.is_empty() && count.bytes().all(|c| c.is_ascii_digit()) {
            return base;
        }
    }
    name
}

fn unique_button<'a>(icons: &'a [BackgroundIcon], wanted: &BackgroundIcon) -> Option<&'a BackgroundIcon> {
    let group = wanted.key.rsplit_once(':')?.0;
    let mut same = icons.iter().filter(|i| i.key.rsplit_once(':').is_some_and(|(key, _)| key == group));
    let found = same.next()?;
    (same.next().is_none() && found.key == wanted.key && counter_base(&found.name) == counter_base(&wanted.name)).then_some(found)
}

fn exact_button(permit: &TrayPermit, wanted: &BackgroundIcon) -> Option<Button> {
    let mut button = None;
    let confirmed = enumerate_buttons(permit, wanted.primary(), |b, icon| {
        if icon.key != wanted.key || icon.name != wanted.name {
            return false;
        }
        button = Some(b);
        true
    });
    confirmed.then_some(button).flatten()
}

fn locate(permit: &TrayPermit, wanted: &BackgroundIcon, unique: bool) -> Option<Button> {
    if let Some(button) = exact_button(permit, wanted) {
        return Some(button);
    }
    if !permit.active() {
        return None;
    }
    // A counter can change between the last tray refresh and mouse-up.
    // Retry lookup, never delivery. Require a unique match in BOTH snapshots
    // and revalidate the fresh caption, bounds and owner before posting.
    if !unique {
        return exact_button(permit, wanted);
    }
    let mut icons = Vec::new();
    enumerate_buttons(permit, wanted.primary(), |_, icon| {
        icons.push(icon);
        false
    });
    exact_button(permit, unique_button(&icons, wanted)?)
}

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

static TRAY_SEQUENCE: AtomicUsize = AtomicUsize::new(0);
const TRAY_ACTION_LIMIT: Duration = Duration::from_secs(1);

#[test]
fn third_party_menus_hold_the_bar_below_them_only_during_handoff() {
    let mut clicks = TrayClicks::default();
    assert!(!clicks.opening_menu());
    clicks.menu_requested = Some(Instant::now());
    assert!(clicks.opening_menu());
    clicks.menu_requested = Some(Instant::now() - TRAY_ACTION_LIMIT);
    assert!(!clicks.opening_menu());
    assert!(clicks.menu_requested.is_none());
}

type Focus = (isize, u32);
fn focus(window: isize) -> Focus {
    (window, smooth_platform::wins::pid(HWND(window as _)))
}

struct TrayRequest {
    action: TrayAction,
    permit: TrayPermit,
    icon: BackgroundIcon,
    exe: Option<String>,
}

// Repeated presses can arrive before Explorer has resolved the first
// button. Keep at most one waiting request and one in progress.
#[derive(Default)]
pub struct TrayClicks {
    pending: std::sync::Arc<std::sync::Mutex<Option<TrayRequest>>>,
    wake: Option<std::sync::mpsc::SyncSender<()>>,
    previous: Option<(TrayAction, (u64, u64))>,
    menu_requested: Option<Instant>,
}

impl TrayClicks {
    pub fn capture(&mut self, right: bool, double: bool, before: isize, icon: &BackgroundIcon) -> TrayAction {
        let mut action = TrayAction::capture(right, double, before);
        self.menu_requested = right.then_some(action.at);
        action.paired = self.pair(action, icon, smooth_platform::tray::double_click_time());
        action
    }

    // Explorer and third-party popups may activate different windows.
    // Do not immediately raise our topmost bar over the resulting menu.
    // Check on activation only, without scheduling a timer or watching apps.
    pub fn opening_menu(&mut self) -> bool {
        if self.menu_requested.is_some_and(|at| at.elapsed() < TRAY_ACTION_LIMIT) {
            return true;
        }
        self.menu_requested = None;
        false
    }

    fn pair(&mut self, action: TrayAction, icon: &BackgroundIcon, interval: Duration) -> bool {
        let previous = self.previous.take();
        if action.gesture != Gesture::Left {
            return false;
        }
        let identity = (label_hash(&icon.key), label_hash(&icon.name));
        let paired = previous.is_some_and(|(first, key)| {
            key == identity
                && first.sequence.wrapping_add(1) == action.sequence
                && first.before.unwrap_or(first.foreground) == action.before.unwrap_or(action.foreground)
                && action.at.saturating_duration_since(first.at) < interval
        });
        if !paired {
            self.previous = Some((action, identity));
        }
        paired
    }

    pub fn submit(&mut self, link: &crate::jobs::Link, action: TrayAction, permit: TrayPermit, icon: BackgroundIcon, exe: Option<String>) {
        use std::sync::mpsc::{sync_channel, TrySendError};
        if self.wake.is_none() {
            let (tx, rx) = sync_channel(1);
            let pending = self.pending.clone();
            let link = link.clone();
            smooth_platform::util::thread("tray action", move || {
                let mut last = None;
                while rx.recv().is_ok() {
                    let request = pending.lock().unwrap_or_else(|e| e.into_inner()).take();
                    let Some(TrayRequest { action, permit, icon, exe }) = request else { continue };
                    if !action.invoke(&permit, &icon, exe.as_deref(), &mut last) {
                        link.send(crate::jobs::Msg::TrayUnavailable(permit, action));
                    }
                }
            });
            self.wake = Some(tx);
        }
        let mut slot = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        *slot = Some(TrayRequest { action, permit, icon, exe });
        // A full wake channel already covers the latest contents of the slot.
        if let Some(Err(TrySendError::Disconnected(()))) = self.wake.as_ref().map(|w| w.try_send(())) {
            self.wake = None;
            if let Some(request) = slot.take() {
                link.send(crate::jobs::Msg::TrayUnavailable(request.permit, request.action));
            }
        }
    }

    pub fn cancel(&mut self) {
        self.menu_requested = None;
        self.previous = None;
        self.pending.lock().unwrap_or_else(|e| e.into_inner()).take();
        TRAY_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    }
}

#[derive(Clone, Copy)]
pub struct TrayAction {
    anchor: Option<tray_popup::Anchor>,
    unique: bool,
    paired: bool,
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
        Self { gesture, sequence, at: Instant::now(), foreground, before, paired: false, anchor: None, unique: false }
    }

    pub fn source(&mut self, screen: Option<&crate::overlay::Overlay>, at: crate::acts::At, icon: &BackgroundIcon, icons: &[BackgroundIcon]) {
        self.unique = unique_button(icons, icon).is_some();
        if self.gesture == Gesture::Right {
            self.anchor = screen.map(|s| tray_popup::Anchor::from_icon(s, at, icon.layout_key()));
        }
    }

    pub fn relevant(mut self) -> bool {
        self.at.elapsed() < TRAY_ACTION_LIMIT && self.current(TRAY_SEQUENCE.load(Ordering::Relaxed), focus(smooth_platform::wins::foreground()))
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

    fn post(self, permit: &TrayPermit, button: Button, gesture: Gesture, last: &mut Option<Press>) -> Delivery {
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
    fn invoke(self, permit: &TrayPermit, wanted: &BackgroundIcon, exe: Option<&str>, last: &mut Option<Press>) -> bool {
        use smooth_platform::wins;
        if checking() {
            return true;
        }
        let mut action = self;
        let mut current = || permit.active() && action.at.elapsed() < TRAY_ACTION_LIMIT && action.current(TRAY_SEQUENCE.load(Ordering::Relaxed), focus(wins::foreground()));
        if !current() {
            return true;
        }
        let active = self.before.unwrap_or(self.foreground).1;
        let observe = || exe.and_then(|path| wins::tray_window(path, active));
        // If the first press made it to Explorer, Press::next completes it
        // once. Otherwise dispatch recreates both halves of the gesture.
        let gesture = if self.paired { Gesture::Double } else { self.gesture };
        let window = if gesture == Gesture::Left { observe() } else { None };
        dispatch(
            gesture,
            current,
            || locate(permit, wanted, self.unique),
            |b, g| {
                let popup = self.anchor.and_then(|anchor| anchor.prepare(exe, &wanted.name));
                let delivered = self.post(permit, b, g, last);
                if matches!(delivered, Delivery::Complete) {
                    if let Some(popup) = popup {
                        popup.position(b, || permit.active() && self.sequence == TRAY_SEQUENCE.load(Ordering::Relaxed));
                    }
                }
                delivered
            },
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
fn visit_background(permit: &TrayPermit, primary: bool, visit: impl FnMut(Button, BackgroundIcon) -> bool) -> bool {
    !checking() && enumerate_buttons(permit, primary, visit)
}

fn enumerate_buttons(permit: &TrayPermit, primary: bool, mut visit: impl FnMut(Button, BackgroundIcon) -> bool) -> bool {
    use windows::core::Interface;
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::UI::Accessibility::{AccessibleObjectFromWindow, IAccessible};
    if !permit.active() {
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
            if unavailable(&a, &child, primary) {
                continue;
            }
            let (mut x, mut y, mut w, mut h) = (0, 0, 0, 0);
            if a.accLocation(&mut x, &mut y, &mut w, &mut h, &child).is_err() || w <= 0 || h <= 0 {
                continue;
            }
            let Ok(label) = a.get_accName(&child) else { continue };
            let text = label.to_string();
            if system_status(primary, &text) {
                continue;
            }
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
                return !unavailable(&a, &child, primary) && a.accLocation(&mut x, &mut y, &mut w, &mut h, &child).is_ok() && (x, y, w, h) == bounds && a.get_accName(&child).is_ok_and(|s| s == label);
            }
        }
    }
    false
}

#[test]
#[ignore = "reads the current Explorer toolbars without invoking any action"]
fn native_background_inventory() {
    unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) }.ok().unwrap();
    use windows::Win32::UI::HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
    let previous = unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let session = TraySession::default();
    let permit = session.permit();
    for primary in [false, true] {
        let mut inventory = Vec::new();
        let mut keys = std::collections::HashSet::new();
        let mut radios = 0;
        enumerate_buttons(&permit, primary, |b, i| {
            assert!(b.index > 0 && b.owner != 0);
            inventory.push(i.clone());
            assert!(keys.insert(i.key));
            radios += usize::from(bluetooth_icon(&i.name));
            false
        });
        let mut ready = 0;
        for i in &inventory {
            let b = locate(&permit, i, unique_button(&inventory, i).is_some()).expect("resolve the current Explorer item");
            let (x, y, c) = b.client_point(HWND(b.toolbar as _)).expect("MSAA to client coordinates");
            if x < c.right && y < c.bottom {
                ready += 1;
            } else {
                assert!(!primary && c.right == 0 && c.bottom == 0);
            }
        }
        eprintln!("Windows tray primary={primary} retained={} bluetooth={radios} verified={ready}", keys.len());
    }
    unsafe {
        SetThreadDpiAwarenessContext(previous);
        windows::Win32::System::Com::CoUninitialize()
    };
}

pub fn resolve_icons(st: &crate::state::State, icons: &mut [BackgroundIcon]) -> Vec<String> {
    let mut promoted = Vec::new();
    if icons.is_empty() {
        return promoted;
    }
    // Only keep names actually present on the two toolbars. Normalize
    // Unicode once per app, regardless of the number of tray buttons.
    let mut names: Vec<_> = icons.iter().map(|icon| product(&icon.name).map(|name| Product { name, owner: None, ambiguous: false })).collect();
    for app in st.apps.iter().filter(|a| !a.id.is_empty()) {
        let listed = fold_product(&app.name);
        let target = std::path::Path::new(&app.target);
        let exe = if target.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("exe")) { target.file_stem().and_then(|stem| stem.to_str()).map(fold_product) } else { None };
        for wanted in names.iter_mut().flatten() {
            wanted.consider(&app.id, &listed, exe.as_deref());
        }
    }
    for (icon, label) in icons.iter_mut().zip(names) {
        icon.app = None;
        let Some(Product { name, owner, ambiguous }) = label else { continue };
        if !ambiguous {
            icon.app = owner.map(str::to_owned);
        }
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

struct Product<'a> {
    name: String,
    owner: Option<&'a str>,
    ambiguous: bool,
}

fn fold_product(s: &str) -> std::borrow::Cow<'_, str> {
    if s.is_ascii() {
        std::borrow::Cow::Borrowed(s)
    } else {
        std::borrow::Cow::Owned(s.to_lowercase())
    }
}

impl<'a> Product<'a> {
    fn consider(&mut self, id: &'a str, listed: &str, exe: Option<&str>) {
        if self.ambiguous {
            return;
        }
        let name = self.name.as_str();
        let same = listed.eq_ignore_ascii_case(name)
            || exe.is_some_and(|e| e.eq_ignore_ascii_case(name) || name.strip_suffix(" desktop").is_some_and(|n| e.eq_ignore_ascii_case(n) && listed.eq_ignore_ascii_case(n)));
        if same {
            self.ambiguous = self.owner.is_some_and(|owner| owner != id);
            self.owner = Some(id);
        }
    }
}

pub fn same_buttons(current: &[BackgroundIcon], incoming: &[BackgroundIcon]) -> bool {
    current.len() == incoming.len() && current.iter().zip(incoming).all(|(a, b)| a.key == b.key && a.name == b.name)
}

#[cfg(test)]
fn promoted_apps(st: &crate::state::State, names: &[String]) -> Vec<String> {
    let mut icons = names.iter().enumerate().map(|(i, name)| BackgroundIcon { key: icon_key(name, i, true), name: name.clone(), app: None }).collect::<Vec<_>>();
    resolve_icons(st, &mut icons)
}

#[test]
fn refresh_ignores_only_inferred_app_ids() {
    let a = BackgroundIcon { key: "one".into(), name: "Chat".into(), app: Some("local".into()) };
    let b = BackgroundIcon { key: "two".into(), name: "Chat".into(), app: None };
    let current = [a.clone(), b.clone()];
    let mut incoming = [BackgroundIcon { app: None, ..a }, b];
    assert!(same_buttons(&current, &incoming));
    assert!(!same_buttons(&current, &incoming[..1]));
    incoming.swap(0, 1);
    assert!(!same_buttons(&current, &incoming));
    incoming.swap(0, 1);
    incoming[0].name.push_str(" (2)");
    assert!(!same_buttons(&current, &incoming));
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

    #[test]
    fn fast_presses_pair_before_explorer_answers_but_never_cross_icons_or_focus() {
        let mut clicks = TrayClicks::default();
        let icon = BackgroundIcon { key: "a".into(), name: "Chat".into(), app: None };
        let interval = Duration::from_millis(500);
        let first = action();
        let second = TrayAction { sequence: 8, at: first.at + Duration::from_millis(25), ..first };
        for (next, key, name, pair) in [
            (second, "a", "Chat", true),
            (TrayAction { before: None, foreground: (20, 22), ..second }, "a", "Chat", true),
            (second, "b", "Chat", false),
            (second, "a", "Chat (2)", false),
            (TrayAction { sequence: 9, ..second }, "a", "Chat", false),
            (TrayAction { gesture: Gesture::Right, ..second }, "a", "Chat", false),
            (TrayAction { before: None, ..second }, "a", "Chat", false),
            (TrayAction { at: first.at + interval, ..second }, "a", "Chat", false),
        ] {
            clicks.previous = None;
            assert!(!clicks.pair(first, &icon, interval));
            assert_eq!(clicks.pair(next, &BackgroundIcon { key: key.into(), name: name.into(), app: None }, interval), pair);
        }
    }

    #[test]
    fn a_busy_tray_worker_only_keeps_the_latest_click() {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let (link, _) = crate::jobs::Link::new(0);
        let session = TraySession::default();
        let mut clicks = TrayClicks { wake: Some(tx), ..Default::default() };
        for sequence in 0..50 {
            clicks.submit(&link, TrayAction { sequence, ..action() }, session.permit(), BackgroundIcon::default(), None);
        }
        assert_eq!(rx.try_iter().count(), 1);
        assert_eq!(clicks.pending.lock().unwrap().as_ref().unwrap().action.sequence, 49);
    }

    fn action() -> TrayAction {
        TrayAction { anchor: None, unique: false, paired: false, gesture: Gesture::Left, sequence: 7, at: Instant::now(), foreground: (10, 11), before: Some((20, 22)) }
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
    fn localized_tray_names_track_changes_to_the_catalogue() {
        use smooth_platform::apps::App;
        let mut st = crate::state::State::new(Config::default(), smooth_platform::util::SystemLook::preview(true));
        let app = |id: &str| App { id: id.into(), name: "ЗАМЕТКИ".into(), target: r"D:\Programs\Заметки.EXE".into(), ..Default::default() };
        st.apps.extend([app("app"), app("app"), app("")]);
        let mut icons = [BackgroundIcon { key: icon_key("заметки", 0, true), name: "Заметки Desktop — 2".into(), app: None }];
        assert_eq!(resolve_icons(&st, &mut icons), ["app"]);
        st.apps.push(app("other"));
        assert!(resolve_icons(&st, &mut icons).is_empty());
        assert_eq!(icons[0].app, None);
        st.apps.pop();
        assert_eq!(resolve_icons(&st, &mut icons), ["app"]);
        icons[0].name = r"D:\Private".into();
        assert!(resolve_icons(&st, &mut icons).is_empty());
        assert_eq!(icons[0].app, None);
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
    fn a_changed_unread_count_needs_one_matching_physical_icon() {
        let make = |name: &str, n, primary| BackgroundIcon { key: icon_key("Chat Desktop", n, primary), name: name.into(), app: None };
        let wanted = make("Chat Desktop (47)", 0, true);
        for fresh in ["Chat Desktop (48)", "Chat Desktop"] {
            assert!(unique_button(&[make(fresh, 0, true)], &wanted).is_some());
        }
        for different in ["Chat Desktop (work)", "Chat Desktop (47a)", "Chat 2", "Chat Desktop ()", "Chat Desktop (47) (1)"] {
            assert!(unique_button(&[make(different, 0, true)], &wanted).is_none());
        }
        assert!(unique_button(&[make("Chat Desktop", 0, false)], &wanted).is_none());
        assert!(unique_button(&[wanted.clone(), make("Chat Desktop (work)", 1, true)], &wanted).is_none());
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
