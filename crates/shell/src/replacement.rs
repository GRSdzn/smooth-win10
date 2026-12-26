//! Optional, session-only replacement of the primary bottom taskbar.
//! Never change Explorer's auto-hide preference, register an appbar, or replace its tray host.
use smooth_core::i18n::tr;
use smooth_platform::{taskbar, util};
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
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
    fn record(self, probe: bool) -> Result<()> {
        let data = format!("{} {} {}", self.owner, self.bar, self.explorer);
        smooth_core::store::write_atomic(&marker(probe), data.as_bytes()).map_err(|_| err(tr("Could not save taskbar recovery data.")))
    }

    fn parse(value: &str) -> Option<Self> {
        let mut it = value.split_whitespace();
        let t = Self { owner: it.next()?.parse().ok()?, bar: it.next()?.parse().ok()?, explorer: it.next()?.parse().ok()? };
        (it.next().is_none() && t.owner != 0 && t.bar != 0 && t.explorer != 0).then_some(t)
    }

    fn read(probe: bool) -> Option<Self> {
        Self::parse(&fs::read_to_string(marker(probe)).ok()?)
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

// Verify the actual Explorer window rather than trusting a handle from disk.
fn recover(owner: Option<u32>, probe: bool) -> bool {
    let Some(t) = Ticket::read(probe) else { return !marker(probe).exists() };
    if owner.is_some_and(|pid| pid != t.owner) {
        return false;
    }
    if !probe && t.matches() {
        let h = util::hwnd(t.bar);
        if !taskbar::explorer_bars().contains(&h) {
            return false;
        }
        if !show_again(h, || t.matches()) {
            return false;
        }
    }
    if Ticket::read(probe) == Some(t) {
        let _ = fs::remove_file(marker(probe));
    }
    !marker(probe).exists()
}

// A hide request may still be queued when the application exits.
fn show_again(h: HWND, still_ours: impl Fn() -> bool) -> bool {
    unsafe {
        let _ = ShowWindowAsync(h, SW_SHOWNA);
        for _ in 0..30 {
            std::thread::sleep(Duration::from_millis(20));
            if !still_ours() || IsWindowVisible(h).as_bool() {
                return true;
            }
        }
        false
    }
}

pub fn restore() -> bool {
    recover(None, false)
}

pub fn restore_owner(pid: u32) -> bool {
    recover(Some(pid), false)
}

// The watchdog only restores. A caller cannot instruct it to hide a window.
pub fn watch(pid: u32, host: isize, probe: bool) -> bool {
    if pid == 0 || pid == process::id() {
        return false;
    }
    unsafe {
        let Ok(parent) = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let same = util::process_path(pid).zip(util::process_path(process::id())).is_some_and(|(a, b)| a.eq_ignore_ascii_case(&b));
        let mut host_pid = 0;
        GetWindowThreadProcessId(util::hwnd(host), Some(&mut host_pid));
        if !same || (!probe && host_pid != pid) || fs::write(ready(pid), process::id().to_string()).is_err() {
            let _ = CloseHandle(parent);
            return false;
        }
        let mut hangs = 0;
        loop {
            let status = WaitForSingleObject(parent, 1500);
            if status != WAIT_TIMEOUT {
                break;
            }
            if !probe {
                hangs = if IsHungAppWindow(util::hwnd(host)).as_bool() { hangs + 1 } else { 0 };
                if hangs >= 3 {
                    break;
                }
            }
        }
        let _ = CloseHandle(parent);
    }
    let _ = fs::remove_file(ready(pid));
    if Ticket::read(probe).is_some_and(|t| t.owner == pid) {
        recover(Some(pid), probe)
    } else {
        true
    }
}

fn launch_watch(host: isize, probe: bool) -> Result<Child> {
    let owner = process::id();
    fs::create_dir_all(util::data_dir()).map_err(|_| err(tr("Could not create the recovery folder.")))?;
    let path = ready(owner);
    let _ = fs::remove_file(&path);
    let spawn = || -> std::io::Result<Child> {
        Command::new(std::env::current_exe()?)
            .arg(if probe { "--watch-test" } else { "--watch-win10" })
            .args([owner.to_string(), host.to_string()])
            .creation_flags(CREATE_NO_WINDOW.0 | CREATE_NEW_PROCESS_GROUP.0)
            .spawn()
    };
    let mut child = spawn().map_err(|_| err(tr("Could not start the recovery process.")))?;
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

/// Resume only after seeing the validated Explorer popup open and then close.
/// Never infer closure from a missing class or a failed attempt to open it.
#[derive(Default)]
struct TrayWait {
    polls: u8,
    seen: bool,
    closed: u8,
}

impl TrayWait {
    fn poll(&mut self, visible: bool) -> Option<bool> {
        if visible {
            self.seen = true;
            self.closed = 0;
        } else if self.seen {
            self.closed += 1;
            if self.closed >= 3 {
                return Some(true);
            }
        } else {
            self.polls += 1;
            if self.polls >= 20 {
                return Some(false);
            }
        }
        None
    }
}

pub struct Session {
    ticket: Ticket,
    tray: Option<TrayWait>,
    _hotkeys: Hotkeys,
    watcher: Child,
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
        let watcher = launch_watch(host, false)?;
        let session = Self { ticket, tray: None, _hotkeys: hotkeys, watcher, paused: false, active: false };
        ACTIVE.store(true, std::sync::atomic::Ordering::Relaxed);
        Ok(session)
    }
}

pub fn check() -> bool {
    candidate().is_ok()
}

fn candidate() -> Result<Ticket> {
    let h = taskbar::explorer_bars().into_iter().find(|&h| primary(h)).ok_or_else(|| err(tr("Windows taskbar not found.")))?;
    let mut explorer = 0;
    unsafe {
        GetWindowThreadProcessId(h, Some(&mut explorer));
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let mut r = RECT::default();
        if !IsWindowVisible(h).as_bool()
            || GetWindowRect(h, &mut r).is_err()
            || !GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m).as_bool()
            || m.dwFlags & 1 == 0
            || !bottom_bar(m.rcMonitor, m.rcWork, r)
        {
            return Err(err(tr("The Windows taskbar must be visible at the bottom of the main display with auto-hide off.")));
        }
    }
    Ok(Ticket { owner: process::id(), bar: util::id(h), explorer })
}

impl Session {
    pub fn follow_tray(&mut self) {
        if self.paused {
            self.tray = Some(TrayWait::default());
        }
    }

    /// A short, faster polling interval is used only while waiting for the popup.
    pub fn tray_status(&mut self, enabled: bool) -> (bool, u64) {
        if !enabled || !self.paused {
            self.tray = None;
        }
        let Some(wait) = &mut self.tray else { return (false, 1000) };
        let open = unsafe {
            FindWindowW(windows::core::w!("NotifyIconOverflowWindow"), None).is_ok_and(|h| {
                let mut pid = 0;
                GetWindowThreadProcessId(h, Some(&mut pid));
                pid == self.ticket.explorer && IsWindowVisible(h).as_bool()
            })
        };
        match wait.poll(open) {
            None => (false, if open { 300 } else { 120 }),
            Some(resume) => {
                self.tray = None;
                (resume && candidate().ok() == Some(self.ticket), 1000)
            }
        }
    }

    pub fn toggle(&mut self) -> bool {
        self.tray = None;
        if self.active && !recover(Some(self.ticket.owner), false) {
            return false;
        }
        if self.paused && candidate().ok() != Some(self.ticket) {
            return false;
        }
        self.active = false;
        self.paused = !self.paused;
        ACTIVE.store(!self.paused, std::sync::atomic::Ordering::Relaxed);
        true
    }

    pub fn is_covering(&self) -> bool {
        self.active && !self.paused
    }

    // Only called after a successful frame on the primary display.
    pub fn maintain(&mut self) -> bool {
        if !matches!(self.watcher.try_wait(), Ok(None)) || !self.ticket.matches() {
            return false;
        }
        if self.paused {
            return true;
        }
        let h = util::hwnd(self.ticket.bar);
        if !self.active {
            if candidate().ok() != Some(self.ticket) || self.ticket.record(false).is_err() {
                return false;
            }
            self.active = true;
        }
        unsafe {
            if !IsWindowVisible(h).as_bool() {
                return true;
            }
            Ticket::read(false) == Some(self.ticket) && candidate().ok() == Some(self.ticket) && ShowWindowAsync(h, SW_HIDE).as_bool()
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        ACTIVE.store(false, std::sync::atomic::Ordering::Relaxed);
        if self.active {
            recover(Some(self.ticket.owner), false);
        }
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
    let available = (m.y + m.h - info.rcWork.bottom) as f32 / scale;
    (available > 0.0).then_some(available)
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
    fn resume_requires_a_visible_tray_and_a_confirmed_close() {
        let mut wait = TrayWait::default();
        for _ in 0..19 {
            assert_eq!(wait.poll(false), None);
        }
        assert_eq!(wait.poll(false), Some(false));
        let mut wait = TrayWait::default();
        for v in [false, true, false, false, true, false, false] {
            assert_eq!(wait.poll(v), None);
        }
        assert_eq!(wait.poll(false), Some(true));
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
