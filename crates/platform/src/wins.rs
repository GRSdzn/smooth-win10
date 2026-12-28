//! Open windows: which there are, whose they are, and what can be done with them.
use crate::util::{file_stem, hwnd, id, process_path, reg_keys, reg_text, text};
use crate::Post;
use smooth_core::layout::land;
use smooth_core::{rect, Rect};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::EnhancedStorage::*;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Shell::PropertiesSystem::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Win {
    pub hwnd: isize,
    pub title: String,
    /// The app's own id if it has one.
    pub aumid: String,
    pub exe: String,
    pub pid: u32,
    pub minimized: bool,
    pub monitor: isize,
}

#[derive(Clone)]
struct Owner {
    aumid: String,
    exe: String,
    pid: u32,
}

/// Remembers who owns which window, so listing them is cheap.
#[derive(Default)]
pub struct Lister {
    owners: RefCell<HashMap<isize, Owner>>,
}

fn class(h: HWND) -> String {
    let mut b = [0u16; 128];
    let n = unsafe { GetClassNameW(h, &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}
fn cloaked(h: HWND) -> bool {
    let mut v = 0u32;
    unsafe {
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut v as *mut _ as _, 4);
    }
    v != 0
}
pub fn title(h: isize) -> String {
    let mut b = [0u16; 512];
    let n = unsafe { GetWindowTextW(hwnd(h), &mut b) };
    String::from_utf16_lossy(&b[..n.max(0) as usize])
}

/// A transparent window that lets clicks through.
fn click_through(ex: WINDOW_EX_STYLE) -> bool {
    ex.contains(WS_EX_TRANSPARENT | WS_EX_LAYERED)
}
/// Overlays that never take focus or clicks do not count as full-screen apps.
fn overlay_style(ex: WINDOW_EX_STYLE) -> bool {
    click_through(ex) || ex.contains(WS_EX_NOACTIVATE)
}

/// Would the taskbar show it?
fn task_pid(h: HWND) -> Option<u32> {
    unsafe {
        if !IsWindowVisible(h).as_bool() {
            return None;
        }
        let ex = WINDOW_EX_STYLE(GetWindowLongW(h, GWL_EXSTYLE) as u32);
        if click_through(ex) {
            return None;
        }
        let forced = ex.contains(WS_EX_APPWINDOW);
        if !forced && (ex.contains(WS_EX_TOOLWINDOW) || ex.contains(WS_EX_NOACTIVATE) || GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid())) {
            return None;
        }
        // Apps may ask the taskbar to leave a window out.
        if !GetPropW(h, w!("ITaskList_Deleted")).is_invalid() || cloaked(h) {
            return None;
        }
        let class = class(h);
        if matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
            return None;
        }
        let owner = owner_pid(h, &class);
        (owner != 0).then_some(owner)
    }
}

fn window_aumid(h: HWND) -> Option<String> {
    unsafe {
        let s: IPropertyStore = SHGetPropertyStoreForWindow(h).ok()?;
        let v = s.GetValue(&PKEY_AppUserModel_ID).ok()?;
        let t = v.to_string();
        (!t.is_empty()).then_some(t)
    }
}
fn process_aumid(pid: u32) -> Option<String> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut b, mut n) = ([0u16; 256], 256u32);
        let r = GetApplicationUserModelId(p, &mut n, Some(PWSTR(b.as_mut_ptr())));
        let _ = CloseHandle(p);
        r.is_ok().then(|| text(&b))
    }
}
// A Store app can replace the content of a frame without replacing the frame.
fn owner_pid(h: HWND, class: &str) -> u32 {
    if class == "ApplicationFrameWindow" {
        if let Ok(child) = unsafe { FindWindowExW(Some(h), None, w!("Windows.UI.Core.CoreWindow"), None) } {
            return pid(child);
        }
    }
    pid(h)
}

fn owner_of(h: HWND, pid: u32) -> Owner {
    Owner { aumid: window_aumid(h).or_else(|| process_aumid(pid)).unwrap_or_default(), exe: process_path(pid).unwrap_or_default(), pid }
}

/// Only the window identity and z-order affect grouping. Captions, screens and
/// minimisation still update the previews, but do not require a catalogue search.
pub fn same_owners(previous: &[Win], next: &[Win]) -> bool {
    previous.len() == next.len() && previous.iter().zip(next).all(|(a, b)| a.hwnd == b.hwnd && a.pid == b.pid && a.aumid == b.aumid && a.exe == b.exe)
}

impl Lister {
    pub fn invalidate(&self, h: isize) {
        self.owners.borrow_mut().remove(&h);
    }

    /// Front to back.
    pub fn list(&self) -> Vec<Win> {
        unsafe extern "system" fn add(h: HWND, l: LPARAM) -> BOOL {
            unsafe { (*(l.0 as *mut Vec<HWND>)).push(h) };
            true.into()
        }
        let mut all: Vec<HWND> = Vec::with_capacity(256);
        unsafe {
            let _ = EnumWindows(Some(add), LPARAM(&mut all as *mut _ as isize));
        }
        let out: Vec<Win> = all
            .into_iter()
            .filter_map(|h| {
                let owner = task_pid(h)?;
                let t = title(id(h));
                if t.is_empty() {
                    return None;
                }
                // Property-store calls may dispatch messages. Do not retain a
                // RefCell borrow while talking to the Shell.
                let known = self.owners.borrow().get(&id(h)).filter(|o| o.pid == owner).cloned();
                let o = known.unwrap_or_else(|| {
                    let fresh = owner_of(h, owner);
                    self.owners.borrow_mut().insert(id(h), fresh.clone());
                    fresh
                });
                let monitor = unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST).0 as isize };
                Some(Win { hwnd: id(h), title: t, aumid: o.aumid, exe: o.exe, pid: o.pid, minimized: unsafe { IsIconic(h).as_bool() }, monitor })
            })
            .collect();
        let live: std::collections::HashSet<isize> = out.iter().map(|w| w.hwnd).collect();
        self.owners.borrow_mut().retain(|h, _| live.contains(h));
        out
    }
}

/// A tray click may reveal, restore or hide the main window. We only
/// observe it. All clicks, including the second, go through Explorer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrayWindow {
    window: isize,
    owner: u32,
    visible: bool,
    minimized: bool,
}
impl TrayWindow {
    fn snapshot(h: HWND) -> Self {
        unsafe { Self { window: id(h), owner: pid(h), visible: IsWindowVisible(h).as_bool(), minimized: IsIconic(h).as_bool() } }
    }

    pub fn unchanged(self) -> bool {
        let w = hwnd(self.window);
        unsafe {
            let popup = GetLastActivePopup(w);
            Self::snapshot(w) == self && (popup == w || !IsWindowVisible(popup).as_bool())
        }
    }
}

fn tray_main_window(class: &str, minimized: bool, size: RECT) -> bool {
    // Qt can have several top-level notification receivers per client.
    !class.ends_with("TrayIconMessageWindowClass") && (minimized || (size.right.saturating_sub(size.left) >= 100 && size.bottom.saturating_sub(size.top) >= 72))
}

fn unique_tray_window(mut matches: impl Iterator<Item = TrayWindow>, active: u32, other_visible: &[u32]) -> Option<TrayWindow> {
    let found = matches.next()?;
    (found.owner != active && !other_visible.contains(&found.owner) && matches.next().is_none()).then_some(found)
}

pub fn tray_window(exe: &str, active: u32) -> Option<TrayWindow> {
    if exe.get(1..3) != Some(":\\") || !exe.to_ascii_lowercase().ends_with(".exe") {
        return None;
    }
    #[derive(Default)]
    struct Scan {
        candidates: Vec<TrayWindow>,
        other_visible: Vec<u32>,
    }
    unsafe extern "system" fn collect(h: HWND, l: LPARAM) -> BOOL {
        unsafe {
            let scan = &mut *(l.0 as *mut Scan);
            let style = WINDOW_EX_STYLE(GetWindowLongW(h, GWL_EXSTYLE) as u32);
            if click_through(style) || pid(h) == std::process::id() {
                return true.into();
            }
            if !style.contains(WS_EX_TOOLWINDOW) && !style.contains(WS_EX_NOACTIVATE) && !GetWindow(h, GW_OWNER).is_ok_and(|parent| !parent.is_invalid()) && GetWindowTextLengthW(h) > 0 {
                let mut r = RECT::default();
                if GetWindowRect(h, &mut r).is_ok() && tray_main_window(&class(h), IsIconic(h).as_bool(), r) {
                    scan.candidates.push(TrayWindow::snapshot(h));
                    return true.into();
                }
            }
            if IsWindowVisible(h).as_bool() {
                scan.other_visible.push(pid(h));
            }
        }
        true.into()
    }
    let mut scan = Scan::default();
    unsafe { EnumWindows(Some(collect), LPARAM(&mut scan as *mut _ as isize)) }.ok()?;
    let mut paths = HashMap::new();
    let matches = scan.candidates.into_iter().filter(|w| w.owner != 0 && *paths.entry(w.owner).or_insert_with(|| process_path(w.owner).is_some_and(|path| path.eq_ignore_ascii_case(exe))));
    unique_tray_window(matches, active, &scan.other_visible).filter(|w| w.unchanged())
}

fn search_host(root: &str, path: &str) -> bool {
    !root.is_empty()
        && [r"Microsoft.Windows.Search_cw5n1h2txyewy\SearchApp.exe", r"Microsoft.Windows.Cortana_cw5n1h2txyewy\SearchUI.exe"]
            .iter()
            .any(|name| path.eq_ignore_ascii_case(&format!(r"{root}\SystemApps\{name}")))
}

/// Check the system app's full image path. Other UWP apps have the same class.
pub fn windows_search(h: isize) -> bool {
    use windows::Win32::System::SystemInformation::GetWindowsDirectoryW;
    if h == 0 || class(hwnd(h)) != "Windows.UI.Core.CoreWindow" {
        return false;
    }
    let mut buffer = [0; 260];
    let length = unsafe { GetWindowsDirectoryW(Some(&mut buffer)) } as usize;
    length > 0 && length < buffer.len() && process_path(pid(hwnd(h))).is_some_and(|path| search_host(&String::from_utf16_lossy(&buffer[..length]), &path))
}

pub fn foreground() -> isize {
    unsafe { id(GetForegroundWindow()) }
}
/// The window itself, or the main one if it is a dialog of it.
pub fn root_owner(h: isize) -> isize {
    unsafe { id(GetAncestor(hwnd(h), GA_ROOTOWNER)) }
}
pub fn pid(h: HWND) -> u32 {
    let mut p = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut p)) };
    p
}
pub fn exists(h: isize) -> bool {
    unsafe { IsWindow(Some(hwnd(h))).as_bool() }
}
pub fn activate(h: isize) {
    unsafe {
        let w = hwnd(h);
        // Windows refuses this for programs that run as administrator, but lets us switch to them,
        // which brings them back as well.
        if IsIconic(w).as_bool() && !ShowWindowAsync(w, SW_RESTORE).as_bool() {
            crate::util::earn_foreground();
            SwitchToThisWindow(w, true);
        }
    }
    front(h);
}
/// Give it the keyboard, whatever state it is in.
pub fn front(h: isize) {
    crate::util::earn_foreground();
    unsafe {
        // Bring its open dialog, if there is one.
        let _ = SetForegroundWindow(GetLastActivePopup(hwnd(h)));
    }
}

/// Best effort after an explicit launch. Keep Windows' foreground rules
/// intact for asynchronous shell events. Only explicit clicks use activate().
pub fn request_foreground(h: isize) -> bool {
    unsafe {
        let w = hwnd(h);
        if IsIconic(w).as_bool() && !ShowWindowAsync(w, SW_RESTORE).as_bool() {
            return false;
        }
        SetForegroundWindow(GetLastActivePopup(w)).as_bool()
    }
}

/// Where a window ends up when it is dropped somewhere.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Landing {
    pub monitor: isize,
    /// What will be seen of it, on the desktop.
    pub seen: Rect,
    /// Its real place, which includes the invisible edges that are there to be grabbed.
    place: Rect,
    maximized: bool,
}
fn from(r: RECT) -> Rect {
    rect(r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32)
}
/// Where window `h` goes when it is dropped at that point of the desktop. A maximised one stays
/// maximised and a full-screen one full-screen, so on the screen they are on they go nowhere.
/// Others keep their size.
pub fn landing(h: isize, x: i32, y: i32) -> Option<Landing> {
    unsafe {
        let w = hwnd(h);
        let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
        GetWindowPlacement(w, &mut p).ok()?;
        let info = |m: HMONITOR| {
            let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            GetMonitorInfoW(m, &mut i).as_bool().then_some(i)
        };
        let dpi = |m: HMONITOR| {
            let (mut x, mut y) = (96, 96);
            let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            x as f32
        };
        let (was, to) = (MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST));
        let (old, new) = (info(was)?, info(to)?);
        let hidden = IsIconic(w).as_bool();
        let maximized = IsZoomed(w).as_bool() || hidden && p.flags.contains(WPF_RESTORETOMAXIMIZED);
        if maximized && !hidden && was == to {
            return None;
        }
        let mut place = from(p.rcNormalPosition);
        let mut edges = [0.0; 4];
        if !hidden && !maximized {
            let mut r = RECT::default();
            GetWindowRect(w, &mut r).ok()?;
            place = from(r);
            if r == old.rcMonitor {
                let all = from(new.rcMonitor);
                return (was != to).then_some(Landing { monitor: id_of(to), seen: all, place: all, maximized });
            }
            let mut q = RECT::default();
            if DwmGetWindowAttribute(w, DWMWA_EXTENDED_FRAME_BOUNDS, &mut q as *mut _ as _, size_of::<RECT>() as u32).is_ok() {
                edges = [q.left - r.left, q.top - r.top, r.right - q.right, r.bottom - q.bottom].map(|e| e.max(0) as f32);
            }
        }
        let k = dpi(to) / dpi(was);
        let [l, t, r, b] = edges;
        let seen = land(((place.w - l - r) * k, (place.h - t - b) * k), (x as f32, y as f32), from(new.rcWork));
        let place = rect(seen.x - l * k, seen.y - t * k, seen.w + (l + r) * k, seen.h + (t + b) * k);
        Some(Landing { monitor: id_of(to), seen: if maximized { from(new.rcWork) } else { seen }, place, maximized })
    }
}
/// Move it there. `false` when Windows does not allow it, because the program
/// runs as administrator. A program that hangs moves when it is back.
pub fn move_to(h: isize, l: &Landing) -> bool {
    unsafe {
        let (w, r) = (hwnd(h), l.place);
        if IsIconic(w).as_bool() || IsZoomed(w).as_bool() {
            let p = WINDOWPLACEMENT {
                length: size_of::<WINDOWPLACEMENT>() as u32,
                flags: WPF_ASYNCWINDOWPLACEMENT,
                showCmd: SW_SHOWNOACTIVATE.0 as u32,
                rcNormalPosition: RECT { left: r.x as i32, top: r.y as i32, right: r.right() as i32, bottom: r.bottom() as i32 },
                ..Default::default()
            };
            if SetWindowPlacement(w, &p).is_err() {
                return false;
            }
        }
        // On a screen with another scale it changes its size by itself, so it is told twice.
        for _ in 0..2 {
            if SetWindowPos(w, None, r.x as i32, r.y as i32, r.w as i32, r.h as i32, SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS).is_err() {
                return false;
            }
        }
        if l.maximized {
            let _ = ShowWindowAsync(w, SW_MAXIMIZE);
        }
        true
    }
}
fn id_of(m: HMONITOR) -> isize {
    m.0 as isize
}
pub fn minimize(h: isize) {
    unsafe {
        // A program that runs as administrator does not take this from us, but it does take the command of its own menu.
        if !ShowWindowAsync(hwnd(h), SW_MINIMIZE).as_bool() {
            let _ = PostMessageW(Some(hwnd(h)), WM_SYSCOMMAND, WPARAM(SC_MINIMIZE as usize), LPARAM(0));
        }
    }
}
pub fn close(h: isize) {
    unsafe {
        let _ = PostMessageW(Some(hwnd(h)), WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0));
    }
}
pub fn hung(h: isize) -> bool {
    unsafe { IsHungAppWindow(hwnd(h)).as_bool() }
}
/// The process that draws the desktop.
pub fn is_shell(pid: u32) -> bool {
    let mut p = 0;
    unsafe { GetWindowThreadProcessId(GetShellWindow(), Some(&mut p)) };
    pid == 0 || pid == p
}
pub fn same_window(w: &Win) -> bool {
    let h = hwnd(w.hwnd);
    w.pid != 0 && owner_pid(h, &class(h)) == w.pid
}

/// An end-task confirmation only applies to the window and process that were
/// present when the question was opened. A numeric PID alone is not sufficient.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TaskIdentity {
    window: isize,
    pid: u32,
    started: u64,
    image: String,
}

fn protected_image(path: &str) -> bool {
    let name = path.rsplit('\\').next().unwrap_or_default();
    name.is_empty()
        || ["explorer.exe", "ApplicationFrameHost.exe", "ShellExperienceHost.exe", "StartMenuExperienceHost.exe", "dwm.exe", "audiodg.exe", "sihost.exe", "svchost.exe"]
            .iter()
            .any(|system| name.eq_ignore_ascii_case(system))
}

impl TaskIdentity {
    fn read(p: HANDLE, window: isize, pid: u32) -> Option<Self> {
        if pid == std::process::id() || is_shell(pid) || window == 0 || owner_pid(hwnd(window), &class(hwnd(window))) != pid {
            return None;
        }
        let mut critical = BOOL::default();
        let [mut start, mut end, mut kernel, mut user] = [FILETIME::default(); 4];
        unsafe {
            IsProcessCritical(p, &mut critical).ok()?;
            GetProcessTimes(p, &mut start, &mut end, &mut kernel, &mut user).ok()?;
        }
        if critical.as_bool() {
            return None;
        }
        let started = u64::from(start.dwHighDateTime) << 32 | u64::from(start.dwLowDateTime);
        let image = crate::util::image_path(p)?;
        (started != 0 && !protected_image(&image)).then_some(Self { window, pid, started, image })
    }

    pub fn snapshot(window: isize, pid: u32) -> Option<Self> {
        let p = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
        let target = Self::read(p, window, pid);
        unsafe {
            let _ = CloseHandle(p);
        }
        target
    }

    pub fn image(&self) -> &str {
        &self.image
    }

    pub fn end_confirmed(&self) -> bool {
        unsafe {
            // Validate on the very handle used for the operation, and fail closed.
            let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE, false, self.pid) else { return false };
            let ok = Self::read(p, self.window, self.pid).as_ref() == Some(self) && TerminateProcess(p, 1).is_ok();
            let _ = CloseHandle(p);
            ok
        }
    }
}
pub fn elevated(pid: u32) -> bool {
    use windows::Win32::Security::*;
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return true };
        let mut t = HANDLE::default();
        let mut e = TOKEN_ELEVATION::default();
        let mut n = 0;
        let ok = OpenProcessToken(p, TOKEN_QUERY, &mut t).is_ok() && GetTokenInformation(t, TokenElevation, Some(&mut e as *mut _ as _), size_of::<TOKEN_ELEVATION>() as u32, &mut n).is_ok();
        let _ = CloseHandle(t);
        let _ = CloseHandle(p);
        !ok || e.TokenIsElevated != 0
    }
}

fn is_fullscreen_window(class: &str, style: WINDOW_STYLE, zoomed: bool, r: RECT, q: RECT) -> bool {
    if matches!(class, "Progman" | "WorkerW" | "Shell_TrayWnd" | "XamlExplorerHostIslandWindow" | "IslandWindow" | "Windows.UI.Core.CoreWindow" | "ForegroundStaging" | "MultitaskingViewFrame") {
        return false;
    }
    // Programs that draw their own title bar clear `WS_CAPTION`, or resize to `rcWork` without
    // `WS_MAXIMIZE`, and while the taskbar is hidden `rcWork` is the whole screen.
    // Being maximised alone says nothing: a browser that was maximised still is while it plays a video in full
    // screen, but it has taken its frame off.
    let resizable = style.contains(WS_THICKFRAME);
    let maximised = zoomed || style.contains(WS_MAXIMIZE);
    if maximised && (resizable || style.contains(WS_CAPTION)) || resizable && !style.contains(WS_POPUP) {
        return false;
    }
    r.left <= q.left && r.top <= q.top && r.right >= q.right && r.bottom >= q.bottom
}

/// The monitor a window covers completely, taskbar area included.
pub fn fullscreen(h: isize) -> Option<isize> {
    unsafe {
        let w = hwnd(h);
        if h == 0 || !IsWindowVisible(w).as_bool() || cloaked(w) {
            return None;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(w, Some(&mut pid));
        if pid == GetCurrentProcessId() {
            return None;
        }
        let ex = WINDOW_EX_STYLE(GetWindowLongW(w, GWL_EXSTYLE) as u32);
        if overlay_style(ex) {
            return None;
        }
        let mut r = RECT::default();
        GetWindowRect(w, &mut r).ok()?;
        let m = MonitorFromWindow(w, MONITOR_DEFAULTTONULL);
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(m, &mut i).as_bool() {
            return None;
        }
        let style = WINDOW_STYLE(GetWindowLongW(w, GWL_STYLE) as u32);
        is_fullscreen_window(&class(w), style, IsZoomed(w).as_bool(), r, i.rcMonitor).then_some(m.0 as isize)
    }
}
/// Does what is visible of a window reach into this part of a monitor (`left, top, right, bottom`)?
pub fn reaches(h: isize, monitor: isize, (l, t, r, b): (i32, i32, i32, i32)) -> bool {
    unsafe {
        let w = hwnd(h);
        // A maximised window hangs a little over the edges, into the next monitor.
        if IsZoomed(w).as_bool() && MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST).0 as isize != monitor {
            return false;
        }
        let mut q = RECT::default();
        // Without the invisible edges that are there to be grabbed.
        if DwmGetWindowAttribute(w, DWMWA_EXTENDED_FRAME_BOUNDS, &mut q as *mut _ as _, size_of::<RECT>() as u32).is_err() && GetWindowRect(w, &mut q).is_err() {
            return false;
        }
        q.left < r && q.right > l && q.top < b && q.bottom > t
    }
}
/// Windows itself says a full-screen game is running.
pub fn game_running() -> bool {
    unsafe { SHQueryUserNotificationState().is_ok_and(|s| s == QUNS_RUNNING_D3D_FULL_SCREEN) }
}
/// Windows keeps a list of the games it has seen, for its Game Bar and Game Mode. It knows those that come from no shop
/// and those that fill the screen with an ordinary window. `exe` is a full path in small letters.
pub fn listed_game(exe: &str) -> bool {
    const LIST: &str = r"System\GameConfigStore\Children";
    /// A game started for the first time may join the list a moment later, so a no is asked about again.
    const AGAIN: Duration = Duration::from_secs(5);
    thread_local!(static LAST: RefCell<(String, bool, Option<Instant>)> = const { RefCell::new((String::new(), false, None)) });
    if exe.is_empty() {
        return false;
    }
    LAST.with_borrow_mut(|last| {
        if last.0 != exe || !last.1 && last.2.is_none_or(|t| t.elapsed() > AGAIN) {
            let yes = reg_keys(HKEY_CURRENT_USER, LIST).iter().any(|k| reg_text(HKEY_CURRENT_USER, &format!("{LIST}\\{k}"), "MatchedExeFullPath").is_some_and(|p| p.to_lowercase() == exe));
            *last = (exe.into(), yes, Some(Instant::now()));
        }
        last.1
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    /// Something appeared, disappeared, moved between desktops, was dropped somewhere or minimised.
    List,
    /// Another process took the foreground.
    Foreground,
    /// The window in front moved or changed size; only with `FOLLOW`.
    Moved,
    /// A Windows shell surface appeared. This is only a refresh hint.
    ShellSurface,
    /// A taskbar window of Explorer was shown.
    Taskbar,
}

/// Report `Change::Moved` as well.
pub static FOLLOW: AtomicBool = AtomicBool::new(false);
/// While a window is dragged it moves with every step of the mouse; this often is enough.
const MOVES: Duration = Duration::from_millis(50);

thread_local! {
    static POST: RefCell<Option<Post<Change>>> = const { RefCell::new(None) };
    static FOLLOWED: Cell<Option<HWINEVENTHOOK>> = const { Cell::new(None) };
    static MOVED: Cell<Option<Instant>> = const { Cell::new(None) };
    static SHOWN: Cell<Option<Instant>> = const { Cell::new(None) };
    static SHELL_SURFACE: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// Portable Windows 10 builds can read the inbox while WinRT refuses
/// NotificationChanged. Reuse an existing event, without window text or a new hook.
fn shell_surface(h: HWND) -> bool {
    let now = Instant::now();
    if SHELL_SURFACE.get().is_some_and(|t| now.saturating_duration_since(t) < Duration::from_millis(180)) || class(h) != "Windows.UI.Core.CoreWindow" {
        return false;
    }
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(h, Some(&mut pid));
    }
    if pid == 0 || !process_path(pid).is_some_and(|path| is_shell_surface(&path)) {
        return false;
    }
    SHELL_SURFACE.set(Some(now));
    true
}

fn is_shell_surface(path: &str) -> bool {
    path.rsplit_once('\\').is_some_and(|(_, name)| name.eq_ignore_ascii_case("ShellExperienceHost.exe"))
}
#[test]
fn shell_hint_matches_only_the_windows_executable_name() {
    assert!(is_shell_surface(r"C:\Windows\SystemApps\shell\ShellExperienceHost.EXE"));
    assert!(!is_shell_surface(r"D:\Apps\MyShellExperienceHost.exe"));
    assert!(!is_shell_surface(r"D:\Apps\ShellExperienceHost.exe\anything.exe"));
}

/// Watch for what the shell hook does not report. Runs on its own thread; costs nothing while nothing happens.
pub fn watch(post: Post<Change>) {
    unsafe extern "system" fn hook(_: HWINEVENTHOOK, ev: u32, h: HWND, obj: i32, child: i32, _: u32, _: u32) {
        if obj != OBJID_WINDOW.0 || child != 0 || h.is_invalid() {
            return;
        }
        let what = match ev {
            EVENT_SYSTEM_FOREGROUND => {
                follow(h);
                Change::Foreground
            }
            // It may be on another screen now, which changes the list.
            EVENT_SYSTEM_MOVESIZEEND => Change::List,
            EVENT_OBJECT_LOCATIONCHANGE => {
                let now = Instant::now();
                if unsafe { GetAncestor(h, GA_ROOT) } != h || MOVED.get().is_some_and(|t| now - t < MOVES) {
                    return;
                }
                MOVED.set(Some(now));
                Change::Moved
            }
            EVENT_OBJECT_UNCLOAKED if shell_surface(h) => Change::ShellSurface,
            EVENT_OBJECT_SHOW => {
                if !matches!(class(h).as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
                    return;
                }
                // Explorer may show it as often as we hide it. Whoever hears of it looks again a little later.
                let now = Instant::now();
                if SHOWN.get().is_some_and(|t| now - t < MOVES) {
                    return;
                }
                SHOWN.set(Some(now));
                Change::Taskbar
            }
            _ => Change::List,
        };
        POST.with_borrow(|p| {
            if let Some(p) = p {
                p(what)
            }
        });
    }
    /// Places are reported for everything that moves, the pointer included, so listen to one thread only.
    fn follow(h: HWND) {
        unsafe {
            if let Some(old) = FOLLOWED.take() {
                let _ = UnhookWinEvent(old);
            }
            if FOLLOW.load(Relaxed) {
                let thread = GetWindowThreadProcessId(h, None);
                if thread != 0 {
                    let e = EVENT_OBJECT_LOCATIONCHANGE;
                    FOLLOWED.set(Some(SetWinEventHook(e, e, None, Some(hook), 0, thread, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS)));
                }
            }
        }
    }
    crate::util::thread("windows", move || unsafe {
        POST.set(Some(post));
        for (a, b) in [
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND),
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW),
        ] {
            SetWinEventHook(a, b, None, Some(hook), 0, 0, WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS);
        }
        follow(GetForegroundWindow());
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
    });
}

// VerQueryValueW returns an address within this block. Only index the
// original allocation, and reject odd offsets and out-of-range lengths.
fn version_words(block: &[u16], address: usize, words: usize) -> Option<&[u16]> {
    let offset = address.checked_sub(block.as_ptr() as usize)?;
    if offset & 1 != 0 {
        return None;
    }
    block.get(offset / 2..)?.get(..words)
}

/// A readable name for a program without one: its file description, else the file name.
pub fn describe(exe: &str) -> String {
    use windows::Win32::Storage::FileSystem::*;
    let read = || unsafe {
        let p = HSTRING::from(exe);
        let n = GetFileVersionInfoSizeW(&p, None);
        if !(1..=1024 * 1024).contains(&n) {
            return None;
        }
        let mut b = vec![0u16; (n as usize).div_ceil(2)];
        GetFileVersionInfoW(&p, None, n, b.as_mut_ptr() as _).ok()?;
        let (mut q, mut len) = (std::ptr::null_mut(), 0u32);
        if !VerQueryValueW(b.as_ptr() as _, w!(r"\VarFileInfo\Translation"), &mut q, &mut len).as_bool() || len < 4 {
            return None;
        }
        // Translation length is in bytes, FileDescription length is in UTF-16 code units.
        let t = version_words(&b, q as usize, 2)?;
        let key = HSTRING::from(format!(r"\StringFileInfo\{:04x}{:04x}\FileDescription", t[0], t[1]));
        if !VerQueryValueW(b.as_ptr() as _, &key, &mut q, &mut len).as_bool() || !(2..=257).contains(&len) {
            return None;
        }
        let s = text(version_words(&b, q as usize, len as usize)?);
        (!s.trim().is_empty() && !s.chars().any(char::is_control)).then(|| s.trim().to_string())
    };
    read().unwrap_or_else(|| file_stem(exe))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_strings_stay_in_the_queried_block() {
        let block = [9u16, 11, 12, 0];
        let base = block.as_ptr() as usize;
        assert_eq!(version_words(&block, base + 2, 3), Some(&block[1..]));
        for (addr, len) in [(0, 3), (base - 1, 1), (base + 1, 1), (base + 2, 4), (base + 8, 1), (base, usize::MAX), (usize::MAX, 1)] {
            assert!(version_words(&block, addr, len).is_none());
        }
    }

    #[test]
    fn confirmations_do_not_follow_reused_pids_or_protected_processes() {
        let original = TaskIdentity { window: 12, pid: 35, started: 66, image: r"D:\App\Editor.exe".into() };
        assert_ne!(original, TaskIdentity { started: 67, ..original.clone() });
        assert_ne!(original, TaskIdentity { window: 99, ..original.clone() });
        assert_ne!(original, TaskIdentity { image: "Browser.exe".into(), ..original.clone() });
        for image in ["", r"D:\Windows\Explorer.EXE", "DWM.EXE", "audiodg.exe", "ApplicationFrameHost.exe", "SVCHOST.exe"] {
            assert!(protected_image(image));
        }
        assert!(!protected_image(original.image()));
    }
    #[test]
    fn grouping_tracks_identity_and_order_even_when_handles_are_reused() {
        let w = Win { hwnd: 2, pid: 3, exe: "app.exe".into(), aumid: "profile".into(), title: "tab".into(), monitor: 1, minimized: false };
        let other = Win { hwnd: 4, ..w.clone() };
        let original = [w.clone(), other.clone()];
        let change = |a| same_owners(&original, &[a, other.clone()]);
        assert!(change(Win { title: "page".into(), monitor: 2, minimized: true, ..w.clone() }));
        assert!(!change(Win { pid: 5, ..w.clone() }));
        assert!(!change(Win { aumid: "profile2".into(), ..w.clone() }));
        assert!(!change(Win { exe: "other.exe".into(), ..w.clone() }));
        assert!(!same_owners(&original, &[other, w]));
        assert!(!same_owners(&original, &original[..1]));
    }
    #[test]
    fn a_program_windows_never_saw_as_a_game_is_not_listed() {
        assert!(!listed_game(""));
        assert!(!listed_game(r"c:\windows\explorer.exe"));
    }
    #[test]
    #[ignore = "needs a computer that has played something"]
    fn games_windows_has_seen_are_listed() {
        let list = r"System\GameConfigStore\Children";
        let all: Vec<_> = reg_keys(HKEY_CURRENT_USER, list).iter().filter_map(|k| reg_text(HKEY_CURRENT_USER, &format!("{list}\\{k}"), "MatchedExeFullPath")).collect();
        assert!(!all.is_empty());
        for p in all {
            assert!(listed_game(&p.to_lowercase()), "{p}");
        }
    }
    #[test]
    fn borderless_maximised_windows_are_not_full_screen() {
        let screen = RECT { left: 0, top: 0, right: 2560, bottom: 1600 };
        let over = RECT { left: -7, top: -7, right: 2567, bottom: 1607 };
        assert!(is_fullscreen_window("Chrome_WidgetWin_1", WS_POPUP, false, screen, screen));
        assert!(is_fullscreen_window("UnityWndClass", WINDOW_STYLE(0), false, screen, screen));
        assert!(is_fullscreen_window("Chrome_WidgetWin_1", WS_MAXIMIZE | WS_SYSMENU, true, screen, screen), "a video in a browser that was maximised");
        assert!(!is_fullscreen_window("Chrome_WidgetWin_1", WS_CAPTION | WS_THICKFRAME | WS_MAXIMIZE, true, over, screen));
        assert!(!is_fullscreen_window("Chrome_WidgetWin_1", WS_POPUP | WS_THICKFRAME | WS_MAXIMIZE, true, screen, screen));
        assert!(!is_fullscreen_window("Chrome_WidgetWin_1", WS_THICKFRAME, false, screen, screen));
        assert!(!is_fullscreen_window("IslandWindow", WS_POPUP, false, screen, screen));
        assert!(!is_fullscreen_window("Windows.UI.Core.CoreWindow", WS_POPUP, false, screen, screen));
    }
    #[test]
    fn tray_retry_requires_one_inactive_main_window_and_no_menu() {
        let normal = RECT { right: 600, bottom: 400, ..Default::default() };
        assert!(!tray_main_window("TrayIconMessageWindowClass", false, normal));
        assert!(!tray_main_window("Qt6TrayIconMessageWindowClass", true, normal));
        assert!(!tray_main_window("Helper", false, RECT::default()));
        assert!(tray_main_window("Main", true, RECT::default()));
        assert!(tray_main_window("Main", false, normal));
        let hidden = TrayWindow { window: 10, owner: 42, visible: false, minimized: false };
        let shown = TrayWindow { visible: true, ..hidden };
        let minimized = TrayWindow { minimized: true, ..shown };
        assert_ne!(hidden, shown);
        assert_ne!(shown, minimized);
        for w in [hidden, shown, minimized] {
            assert_eq!(unique_tray_window([w].into_iter(), 7, &[9]), Some(w));
            assert_eq!(unique_tray_window([w].into_iter(), 42, &[]), None);
            assert_eq!(unique_tray_window([w].into_iter(), 7, &[42]), None);
            assert_eq!(unique_tray_window([w, TrayWindow { window: 11, ..w }].into_iter(), 7, &[]), None);
        }
        assert_eq!(unique_tray_window(std::iter::empty(), 7, &[]), None);
    }

    #[test]
    fn search_must_be_the_system_host() {
        let root = r"D:\Windows";
        let search = r"D:\WINDOWS\SystemApps\Microsoft.Windows.Search_cw5n1h2txyewy\SearchApp.exe";
        assert!(search_host(root, search));
        assert!(search_host(root, r"D:\Windows\SystemApps\Microsoft.Windows.Cortana_cw5n1h2txyewy\SearchUI.exe"));
        assert!(!search_host(r"D:\other", search));
        assert!(!search_host(root, r"D:\Windows\SearchApp.exe"));
        assert!(!search_host(root, &format!("{search}.exe")));
    }

    #[test]
    fn click_through_and_overlay_styles() {
        assert!(click_through(WS_EX_TRANSPARENT | WS_EX_LAYERED));
        assert!(click_through(WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOPMOST));
        assert!(!click_through(WS_EX_TRANSPARENT));
        assert!(!click_through(WS_EX_LAYERED));
        assert!(!click_through(WINDOW_EX_STYLE(0)));
        assert!(overlay_style(WS_EX_TRANSPARENT | WS_EX_LAYERED));
        assert!(overlay_style(WS_EX_NOACTIVATE));
        assert!(!overlay_style(WS_EX_TOOLWINDOW));
        assert!(!overlay_style(WS_EX_TOPMOST));
    }
}
