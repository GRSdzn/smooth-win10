//! Reversible per-session replacement of the primary bottom taskbar.
//! Explorer keeps its tray and auto-hide preferences. Optional extra space belongs to this session.
mod area;
use smooth_core::i18n::tr;
use smooth_platform::{taskbar, util};
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{self, Child, Command};
use std::time::{Duration, Instant};
use windows::core::{Error, Result};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

static ACTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn active() -> bool {
    ACTIVE.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn title() -> &'static str {
    if active() {
        tr("Restore Windows taskbar")
    } else {
        tr("Temporarily replace Windows taskbar")
    }
}

pub const SWAP: i32 = 0x531;
pub const EXIT: i32 = 0x532;

pub fn requested() -> bool {
    std::env::args_os().nth(1).is_some_and(|arg| arg == "--replace")
}

fn err(msg: &str) -> Error {
    Error::new(E_FAIL, msg)
}

fn marker(probe: bool) -> PathBuf {
    util::data_dir().join(if probe { "test/guard-test.txt" } else { "win10-session.txt" })
}

fn ready(pid: u32) -> PathBuf {
    util::data_dir().join(format!("guard-{pid}.ready"))
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Ticket {
    owner: u32,
    bar: isize,
    explorer: u32,
}

impl Ticket {
    fn identity(self) -> String {
        format!("{} {} {}", self.owner, self.bar, self.explorer)
    }

    fn record(self, probe: bool) -> Result<()> {
        let data = self.identity();
        smooth_core::store::write_atomic(&marker(probe), data.as_bytes()).map_err(|_| err(tr("Could not save taskbar recovery data.")))
    }

    fn parse(value: &str) -> Option<Self> {
        let mut it = value.split_whitespace();
        let t = Self { owner: it.next()?.parse().ok()?, bar: it.next()?.parse().ok()?, explorer: it.next()?.parse().ok()? };
        (it.next().is_none() && t.owner != 0 && t.bar != 0 && t.explorer != 0).then_some(t)
    }

    fn read(probe: bool) -> Option<Self> {
        Self::from_file(&marker(probe))
    }

    fn from_file(path: &Path) -> Option<Self> {
        let meta = fs::symlink_metadata(path).ok()?;
        if !meta.is_file() || meta.len() > 256 {
            return None;
        }
        Self::parse(&fs::read_to_string(path).ok()?)
    }

    // Called with evidence from the running session or a matching companion
    // file. Retire a torn record too, but never a different valid ticket.
    fn clear(self, path: &Path) -> bool {
        let Ok(meta) = fs::symlink_metadata(path) else { return matches!(path.try_exists(), Ok(false)) };
        if !meta.is_file() || meta.len() > 256 {
            return false;
        }
        let Ok(bytes) = fs::read(path) else { return false };
        let saved = std::str::from_utf8(&bytes).ok().and_then(Self::parse);
        saved.is_none_or(|t| t == self) && (fs::remove_file(path).is_ok() || matches!(path.try_exists(), Ok(false)))
    }

    fn matches(self) -> bool {
        unsafe {
            let hwnd = util::hwnd(self.bar);
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            pid == self.explorer && primary(hwnd)
        }
    }
}

fn primary(h: HWND) -> bool {
    unsafe {
        let mut class = [0u16; 64];
        let n = GetClassNameW(h, &mut class).max(0) as usize;
        class[..n].iter().copied().eq("Shell_TrayWnd".encode_utf16())
    }
}

// The watchdog outlives the parent. Neither a retained HWND nor a missing
// file tells it whether the session was paused or released the work area.
struct Flag(HANDLE);

impl Flag {
    fn acquire(name: &str, create: bool) -> Result<Self> {
        let name = windows::core::HSTRING::from(name);
        unsafe {
            if !create {
                return OpenEventW(SYNCHRONIZATION_SYNCHRONIZE | EVENT_MODIFY_STATE, false, &name).map(Self);
            }
            let flag = Self(CreateEventW(None, true, false, &name)?);
            if GetLastError() == ERROR_ALREADY_EXISTS {
                return Err(err(tr("Could not start the recovery process.")));
            }
            Ok(flag)
        }
    }

    fn arm(&self) -> bool {
        unsafe { SetEvent(self.0).is_ok() }
    }

    fn armed(&self) -> bool {
        unsafe { WaitForSingleObject(self.0, 0) == WAIT_OBJECT_0 }
    }

    fn clear(&self) {
        let _ = unsafe { ResetEvent(self.0) };
    }
}

impl Drop for Flag {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

struct Recovery {
    ticket: Ticket,
    hidden: Flag,
    expanded: Flag,
    ready: Flag,
    retired: Flag,
}

impl Recovery {
    fn acquire(ticket: Ticket, create: bool) -> Result<Self> {
        // Keep a successor from hiding this same Explorer window until the
        // retiring watchdog is done. Both flags must belong to this session.
        let key = format!(r"Local\SmoothWin10-Recovery-{}-{}", ticket.explorer, ticket.bar);
        let hidden = Flag::acquire(&key, create)?;
        let expanded = Flag::acquire(&format!("{key}-{}-area", ticket.owner), create)?;
        let ready = Flag::acquire(&format!("{key}-{}-ready", ticket.owner), create)?;
        let retired = Flag::acquire(&format!("{key}-{}-retired", ticket.owner), create)?;
        Ok(Self { ticket, hidden, expanded, ready, retired })
    }

    fn attach(owner: u32) -> Option<Self> {
        Self::acquire(primary_ticket(owner)?, false).ok()
    }
}

fn select_ticket(owner: Option<u32>, live: Option<Ticket>, session: Option<Ticket>, workspace: Option<Ticket>) -> Option<Ticket> {
    let t = live.or(session).or(workspace)?;
    (owner.is_none_or(|pid| pid == t.owner) && session.is_none_or(|s| s == t) && workspace.is_none_or(|s| s == t)).then_some(t)
}

fn owner_gone(pid: u32) -> bool {
    unsafe {
        let p = match OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            Ok(p) => p,
            Err(e) => return e.code() == ERROR_INVALID_PARAMETER.to_hresult(),
        };
        let gone = WaitForSingleObject(p, 0) == WAIT_OBJECT_0;
        let _ = CloseHandle(p);
        gone
    }
}

// Verify the actual Explorer window rather than trusting a handle from disk.
fn recover(owner: Option<u32>, probe: bool, memory: Option<&Recovery>) -> bool {
    let live = memory.filter(|r| r.hidden.armed() || r.expanded.armed());
    let session = Ticket::read(probe);
    let workspace = if probe { None } else { area::read() };
    let Some(t) = select_ticket(owner, live.map(|r| r.ticket), session, workspace) else {
        return live.is_none() && !marker(probe).exists() && (probe || !area::exists());
    };
    if owner.is_none() && t.owner != process::id() && !owner_gone(t.owner) {
        return false;
    }
    if !probe {
        let h = util::hwnd(t.bar);
        if t.matches() {
            if !taskbar::explorer_bars().contains(&h) {
                return false;
            }
            let restored = area::restore(t, live.map(|r| &r.expanded));
            if !show_again(h, || t.matches()) || !restored {
                return false;
            }
        } else if !area::forget(t) {
            // Explorer restarted. Its new window and work area are not ours.
            return false;
        }
    }
    if !t.clear(&marker(probe)) {
        return false;
    }
    if let Some(r) = live {
        r.hidden.clear();
        r.expanded.clear();
    }
    true
}

// A hide request may still be queued when the application exits.
fn show_again(h: HWND, still_ours: impl Fn() -> bool) -> bool {
    unsafe {
        if !still_ours() {
            return true;
        }
        if !ShowWindowAsync(h, SW_SHOWNA).as_bool() {
            return !still_ours();
        }
        for _ in 0..30 {
            std::thread::sleep(Duration::from_millis(20));
            if !still_ours() || IsWindowVisible(h).as_bool() {
                return true;
            }
        }
        false
    }
}

pub fn has_records() -> bool {
    marker(false).exists() || area::exists()
}

pub fn restore() -> bool {
    let live = if active() { Recovery::attach(process::id()) } else { None };
    recover(None, false, live.as_ref())
}

pub fn restore_owner(pid: u32) -> bool {
    recover(Some(pid), false, Recovery::attach(pid).as_ref())
}

// The watchdog only restores. A caller cannot instruct it to hide a window.
pub fn watch(pid: u32, host: isize, probe: bool) -> bool {
    if pid == 0 || pid == process::id() {
        return false;
    }
    // Resolve Explorer independently before acknowledging readiness. Never
    // accept a taskbar handle or workspace coordinates from a command line.
    let live = if probe {
        None
    } else {
        let Some(r) = Recovery::attach(pid) else { return false };
        Some(r)
    };
    let mut hung = false;
    unsafe {
        let Ok(parent) = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let same = util::process_path(pid).zip(util::process_path(process::id())).is_some_and(|(a, b)| a.eq_ignore_ascii_case(&b));
        let mut host_pid = 0;
        GetWindowThreadProcessId(util::hwnd(host), Some(&mut host_pid));
        let acknowledge = || match &live {
            Some(r) => host_pid == pid && !r.retired.armed() && r.ready.arm(),
            None => fs::write(ready(pid), process::id().to_string()).is_ok(),
        };
        if !same || !acknowledge() {
            let _ = CloseHandle(parent);
            return false;
        }
        let mut hangs = 0;
        loop {
            let status = match &live {
                Some(r) => WaitForMultipleObjects(&[parent, r.retired.0], false, 1500),
                None => WaitForSingleObject(parent, 1500),
            };
            if status != WAIT_TIMEOUT {
                break;
            }
            if !probe {
                hangs = if IsHungAppWindow(util::hwnd(host)).as_bool() { hangs + 1 } else { 0 };
                if hangs >= 3 {
                    hung = true;
                    break;
                }
            }
        }
        let _ = CloseHandle(parent);
    }
    if probe {
        let _ = fs::remove_file(ready(pid));
    }
    if !probe && !live.as_ref().is_some_and(|r| r.hidden.armed() || r.expanded.armed()) {
        return true;
    }
    // Only the independent watcher retries. Never stall the UI on a busy shell.
    let restored = retry_restore(|| recover(Some(pid), probe, live.as_ref()), std::thread::sleep);
    // ABM_REMOVE can wait on Explorer. Schedule the show request first.
    if hung && restored {
        let mut host_pid = 0;
        unsafe { GetWindowThreadProcessId(util::hwnd(host), Some(&mut host_pid)) };
        if host_pid == pid {
            crate::spacing::release(host);
        }
    }
    restored
}

fn retry_restore(mut attempt: impl FnMut() -> bool, mut wait: impl FnMut(Duration)) -> bool {
    for delay in [0, 100, 300, 900] {
        if delay != 0 {
            wait(Duration::from_millis(delay));
        }
        if attempt() {
            return true;
        }
    }
    false
}

fn launch_watch(host: isize, probe: bool) -> Result<Child> {
    let owner = process::id();
    fs::create_dir_all(util::data_dir()).map_err(|_| err(tr("Could not create the recovery folder.")))?;
    let path = ready(owner);
    if probe {
        let _ = fs::remove_file(&path);
    }
    let spawn = || -> std::io::Result<Child> {
        Command::new(std::env::current_exe()?)
            .arg(if probe { "--watch-test" } else { "--watch-win10" })
            .args([owner.to_string(), host.to_string()])
            .creation_flags(CREATE_NO_WINDOW.0 | CREATE_NEW_PROCESS_GROUP.0)
            .spawn()
    };
    let mut child = spawn().map_err(|_| err(tr("Could not start the recovery process.")))?;
    // Live sessions check the ready event after painting. Only the standalone
    // synthetic recovery test needs to block until it can exit.
    if !probe {
        return Ok(child);
    }
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until && matches!(child.try_wait(), Ok(None)) {
        if fs::read_to_string(&path).ok().and_then(|v| v.parse::<u32>().ok()) == Some(child.id()) {
            let _ = fs::remove_file(path);
            return Ok(child);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    // The session has no ticket yet. Do not accumulate idle watchers on a failed start.
    let _ = child.kill();
    let _ = child.wait();
    let _ = fs::remove_file(path);
    Err(err(tr("Recovery is not ready. The Windows taskbar is unchanged.")))
}

struct Hotkeys(isize);

impl Hotkeys {
    fn register(host: isize) -> Result<Self> {
        unsafe {
            let mods = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT;
            let target = Some(util::hwnd(host));
            RegisterHotKey(target, SWAP, mods, VK_F9.0.into()).map_err(|_| err(tr("Ctrl+Alt+F9 is in use. Replacement cancelled.")))?;
            if RegisterHotKey(target, EXIT, mods, VK_F10.0.into()).is_err() {
                let _ = UnregisterHotKey(target, SWAP);
                return Err(err(tr("Ctrl+Alt+F10 is in use. Replacement cancelled.")));
            }
        }
        Ok(Self(host))
    }
}

impl Drop for Hotkeys {
    fn drop(&mut self) {
        unsafe {
            let _ = UnregisterHotKey(Some(util::hwnd(self.0)), SWAP);
            let _ = UnregisterHotKey(Some(util::hwnd(self.0)), EXIT);
        }
    }
}

/// A successful ShowWindowAsync queues a request. Only an observed hidden
/// window authorizes shortcuts and workspace changes. Recovery stays armed
/// in both states, since a queued request may run after we decide to exit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Cover {
    #[default]
    Initial,
    Requested(Instant),
    Hidden,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Hide,
    Wait,
    Ready,
    Timeout,
}

impl Cover {
    const TIMEOUT: Duration = Duration::from_millis(1500);

    fn observe(&mut self, now: Instant, visible: bool) -> Step {
        if !visible {
            *self = Self::Hidden;
            return Step::Ready;
        }
        if let Self::Requested(since) = *self {
            if now.saturating_duration_since(since) >= Self::TIMEOUT {
                return Step::Timeout;
            }
            return Step::Wait;
        }
        *self = Self::Requested(now);
        Step::Hide
    }
}

#[test]
fn pending_hides_are_bounded_and_never_own_the_keyboard_or_workspace() {
    let start = Instant::now();
    for initial in [Cover::Initial, Cover::Hidden] {
        let mut state = initial;
        assert_eq!(state.observe(start, true), Step::Hide);
        for delay in [1, 50, 100, 650, 1499] {
            assert_eq!(state.observe(start + Duration::from_millis(delay), true), Step::Wait);
            assert_eq!(state, Cover::Requested(start));
        }
        let mut late = state;
        assert_eq!(late.observe(start + Cover::TIMEOUT, true), Step::Timeout);
        assert_ne!(late, Cover::Hidden);
        assert_eq!(state.observe(start + Duration::from_millis(120), false), Step::Ready);
        assert_eq!(state, Cover::Hidden);
        assert_eq!(state.observe(start + Cover::TIMEOUT, false), Step::Ready);
        assert_eq!(state.observe(start + Cover::TIMEOUT, true), Step::Hide);
    }
}

pub struct Session {
    cover: Cover,
    space: crate::spacing::Space,
    recovery: Recovery,
    _hotkeys: Hotkeys,
    watcher: Child,
    ready_by: Option<Instant>,
    area_failures: u8,
    pub paused: bool,
    active: bool,
}

impl Session {
    pub fn prepare(host: isize) -> Result<Self> {
        if !restore() {
            return Err(err(tr("Could not restore the previous session.")));
        }
        let ticket = candidate()?;
        let hotkeys = Hotkeys::register(host)?;
        let recovery = Recovery::acquire(ticket, true)?;
        let watcher = launch_watch(host, false)?;
        let ready_by = Some(Instant::now() + Duration::from_secs(5));
        let session = Self { cover: Cover::Initial, recovery, space: Default::default(), _hotkeys: hotkeys, watcher, ready_by, area_failures: 0, paused: false, active: false };
        ACTIVE.store(true, std::sync::atomic::Ordering::Relaxed);
        Ok(session)
    }
}

pub fn check() -> bool {
    candidate().is_ok()
}

fn primary_ticket(owner: u32) -> Option<Ticket> {
    let h = taskbar::explorer_bars().into_iter().find(|&h| primary(h))?;
    let mut explorer = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut explorer)) };
    (explorer != 0).then_some(Ticket { owner, bar: util::id(h), explorer })
}

fn candidate() -> Result<Ticket> {
    let ticket = primary_ticket(process::id()).ok_or_else(|| err(tr("Windows taskbar not found.")))?;
    let h = util::hwnd(ticket.bar);
    unsafe {
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let mut r = RECT::default();
        if !crate::win10::tray_owner(ticket.explorer)
            || !IsWindowVisible(h).as_bool()
            || GetWindowRect(h, &mut r).is_err()
            || !GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m).as_bool()
            || m.dwFlags & 1 == 0
            || !bottom_bar(m.rcMonitor, m.rcWork, r)
        {
            return Err(err(tr("The Windows taskbar must be visible at the bottom of the main display with auto-hide off.")));
        }
    }
    Ok(ticket)
}

impl Session {
    pub fn toggle(&mut self) -> bool {
        if self.active && !recover(Some(self.recovery.ticket.owner), false, Some(&self.recovery)) {
            return false;
        }
        self.space.clear();
        if self.paused && candidate().ok() != Some(self.recovery.ticket) {
            return false;
        }
        self.active = false;
        self.cover = Cover::Initial;
        self.area_failures = 0;
        self.paused = !self.paused;
        ACTIVE.store(!self.paused, std::sync::atomic::Ordering::Relaxed);
        true
    }

    pub fn reserve_gap(&mut self, host: isize, monitor: &util::Monitor, height: i32, floating: bool) {
        let t = self.recovery.ticket;
        if self.is_covering() && self.recovery.hidden.armed() && t.matches() {
            if floating {
                self.space.clear();
                area::expand(t, &self.recovery.expanded);
            } else if area::restore(t, Some(&self.recovery.expanded)) {
                self.space.update(host, t.bar, monitor, height);
            }
        } else {
            self.space.clear();
        }
    }

    pub fn check_pair(&self, windows: impl Iterator<Item = isize>) {
        let t = self.recovery.ticket;
        if self.is_covering() && self.recovery.hidden.armed() && self.recovery.expanded.armed() && t.matches() {
            area::check_pair(t, windows);
        }
    }

    pub fn is_covering(&self) -> bool {
        self.active && !self.paused && self.cover == Cover::Hidden
    }

    pub fn pending(&self) -> bool {
        self.ready_by.is_some() || matches!(self.cover, Cover::Requested(_))
    }

    pub fn explorer_changed(&self) -> bool {
        !self.recovery.ticket.matches()
    }

    pub fn retry_workspace(&self) -> bool {
        self.is_covering() && self.space.retry_due()
    }

    // Only called after a successful frame on the primary display.
    pub fn maintain(&mut self, floating: bool, moving: bool) -> bool {
        let ticket = self.recovery.ticket;
        if !matches!(self.watcher.try_wait(), Ok(None)) || !ticket.matches() {
            return false;
        }
        if let Some(deadline) = self.ready_by {
            if !self.recovery.ready.armed() {
                return Instant::now() < deadline;
            }
            self.ready_by = None;
        }
        if self.paused {
            return true;
        }
        let h = util::hwnd(ticket.bar);
        if !self.active {
            if candidate().ok() != Some(ticket) || marker(false).exists() || area::exists() || ticket.record(false).is_err() {
                return false;
            }
            self.active = true;
            if !self.recovery.hidden.arm() {
                return false;
            }
        }
        if !self.recovery.hidden.armed() {
            return false;
        }
        match self.cover.observe(Instant::now(), unsafe { IsWindowVisible(h).as_bool() }) {
            Step::Ready => {
                if !floating {
                    self.area_failures = 0;
                } else if !moving {
                    // One retry per maintenance tick, never on a motion frame.
                    self.area_failures = if area::expand(ticket, &self.recovery.expanded) { 0 } else { self.area_failures.saturating_add(1) };
                }
                self.area_failures < 3
            }
            Step::Wait => true,
            Step::Timeout => false,
            Step::Hide => {
                self.space.clear();
                Ticket::read(false) == Some(ticket)
                    && (candidate().ok() == Some(ticket) || floating && area::owns_edge(ticket))
                    && self.recovery.hidden.armed()
                    && ticket.matches()
                    && unsafe { ShowWindowAsync(h, SW_HIDE).as_bool() }
            }
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        ACTIVE.store(false, std::sync::atomic::Ordering::Relaxed);
        if self.active {
            recover(Some(self.recovery.ticket.owner), false, Some(&self.recovery));
        }
        self.space.clear();
        // Wake a retired watcher even when Smooth stays open in preview.
        self.recovery.retired.arm();
    }
}

fn bottom_bar(screen: RECT, work: RECT, r: RECT) -> bool {
    r.left <= screen.left + 2 && r.right >= screen.right - 2 && (screen.bottom - r.bottom).abs() <= 3 && r.top > screen.top && r.bottom - r.top >= 16 && (r.top - work.bottom).abs() <= 3
}

/// In preview the overlay ends at rcWork. Only the expanded primary monitor
/// extends below that edge. Do not count another monitor's taskbar as our space.
pub fn strip(m: &util::Monitor, scale: f32, fit: bool) -> Option<f32> {
    if !fit || !m.primary {
        return None;
    }
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    if !unsafe { GetMonitorInfoW(HMONITOR(m.id as _), &mut info) }.as_bool() {
        return None;
    }
    // A one- or two-pixel reveal edge is not a taskbar reservation.
    let px = m.y.checked_add(m.h)?.checked_sub(info.rcWork.bottom)?;
    if px < 16 || !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    Some(px as f32 / scale)
}

pub fn expand(m: &mut util::Monitor) {
    if !m.primary {
        return;
    }
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    if unsafe { GetMonitorInfoW(HMONITOR(m.id as _), &mut info) }.as_bool() {
        m.h = info.rcMonitor.bottom - m.y;
    }
}

// Deliberately leave only a synthetic ticket behind, with no calls to Explorer.
// The test supervisor checks that the independently running watcher clears it.
pub fn probe_owner() -> Result<()> {
    fs::create_dir_all(util::data_dir().join("test")).map_err(|_| err("Test directory unavailable"))?;
    let _watch = launch_watch(0, true)?;
    Ticket { owner: process::id(), bar: 1, explorer: 1 }.record(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_retries_are_bounded_and_stop_at_first_success() {
        for success in 1..=5 {
            let mut attempts = 0;
            let mut waits = vec![];
            let ok = retry_restore(
                || {
                    attempts += 1;
                    attempts == success
                },
                |delay| waits.push(delay.as_millis()),
            );
            assert_eq!(ok, success <= 4);
            assert_eq!(attempts, success.min(4));
            assert_eq!(waits, [100, 300, 900][..attempts - 1]);
        }
    }

    #[test]
    fn handshake_signals_are_shared_but_never_authorize_hiding() {
        let ticket = Ticket { owner: process::id(), explorer: process::id(), bar: -42 };
        let session = Recovery::acquire(ticket, true).unwrap();
        let watcher = Recovery::acquire(ticket, false).unwrap();
        assert!(!session.ready.armed() && !watcher.retired.armed());
        assert!(watcher.ready.arm() && session.ready.armed());
        assert!(!session.hidden.armed() && !watcher.expanded.armed());
        assert!(session.retired.arm() && watcher.retired.armed());
        assert!(Recovery::acquire(ticket, true).is_err());
        drop(session);
        drop(watcher);
        assert!(Recovery::acquire(ticket, true).is_ok());
    }

    #[test]
    fn show_after_async_hide_on_our_zero_size_window() {
        // Queue requests across threads as for Explorer. Only our private window is used.
        let (send, receive) = std::sync::mpsc::channel();
        let owner = std::thread::spawn(move || unsafe {
            let h = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, windows::core::w!("STATIC"), windows::core::w!(""), WS_POPUP, -32000, -32000, 0, 0, None, None, None, None).unwrap();
            let _ = ShowWindow(h, SW_SHOWNA);
            send.send(util::id(h)).unwrap();
            let start = Instant::now();
            let mut msg = MSG::default();
            while start.elapsed() < Duration::from_secs(5) {
                if PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_QUIT {
                        break;
                    }
                    DispatchMessageW(&msg);
                } else {
                    std::thread::sleep(Duration::from_millis(2));
                }
            }
            let _ = DestroyWindow(h);
        });
        let h = util::hwnd(receive.recv_timeout(Duration::from_secs(3)).unwrap());
        let target = Ticket { owner: process::id(), bar: util::id(h), explorer: process::id() };
        assert!(!target.matches(), "Non-Explorer window must be rejected");
        unsafe {
            assert!(IsWindowVisible(h).as_bool());
            assert!(ShowWindowAsync(h, SW_HIDE).as_bool());
            for _ in 0..100 {
                if !IsWindowVisible(h).as_bool() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(!IsWindowVisible(h).as_bool());
            assert!(show_again(h, || IsWindow(Some(h)).as_bool()));
            assert!(IsWindowVisible(h).as_bool());
            let _ = PostMessageW(Some(h), WM_QUIT, WPARAM(0), LPARAM(0));
        }
        owner.join().unwrap();
    }

    #[test]
    fn recovery_uses_live_ownership_even_when_files_are_gone() {
        let t = Ticket { owner: 23, bar: 111, explorer: 42 };
        let bad = Ticket::parse("23 111");
        assert_eq!(select_ticket(Some(23), Some(t), None, bad), Some(t));
        assert_eq!(select_ticket(Some(23), None, bad, Some(t)), Some(t));
        assert_eq!(select_ticket(None, None, Some(t), None), Some(t));
        assert_eq!(select_ticket(Some(23), None, bad, None), None);
    }

    #[test]
    fn never_recover_a_successor_or_cross_an_explorer_restart() {
        let t = Ticket { owner: 23, bar: 111, explorer: 42 };
        for other in [Ticket { owner: 24, ..t }, Ticket { bar: 222, ..t }, Ticket { explorer: 43, ..t }] {
            assert_eq!(select_ticket(Some(23), Some(t), Some(other), None), None);
            assert_eq!(select_ticket(Some(23), Some(t), Some(t), Some(other)), None);
            assert_eq!(select_ticket(None, None, Some(t), Some(other)), None);
        }
        assert_eq!(select_ticket(Some(24), None, Some(t), Some(t)), None);
    }

    #[test]
    fn ticket_requires_complete_window_identity() {
        assert_eq!(Ticket::parse("23 111 42").unwrap().explorer, 42);
        for bad in ["", "23 111", "0 111 42", "23 0 42", "23 111 0", "23 111 42 100"] {
            assert!(Ticket::parse(bad).is_none());
        }
    }
    #[test]
    fn reject_other_edges_and_auto_hide() {
        let screen = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let work = RECT { bottom: 1020, ..screen };
        let bar = RECT { top: 1020, ..screen };
        assert!(bottom_bar(screen, work, bar));
        assert!(!bottom_bar(screen, screen, bar));
        assert!(!bottom_bar(screen, work, RECT { top: 0, bottom: 60, ..bar }));
        assert!(!bottom_bar(screen, work, RECT { right: 60, ..screen }));
    }
}
