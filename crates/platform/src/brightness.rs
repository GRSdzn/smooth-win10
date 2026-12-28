//! Brightness belongs to the open control and the exact display that exposed it.
//! Read and write on the worker, coalescing a drag into one pending command.
use crate::{util, Post};
use std::sync::mpsc::{sync_channel, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, Weak};
use windows::core::*;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Power::*;
use windows::Win32::System::IO::DeviceIoControl;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub monitor: isize,
    pub level: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Driver {
    Panel(u8),
    External,
}

#[derive(Clone, Debug)]
pub struct Reading {
    ticket: Weak<()>,
    result: Option<(Screen, Driver)>,
    pub write: bool,
}

#[derive(Clone)]
struct Target {
    monitor: isize,
    key: Arc<str>,
    allow_external: bool,
}

struct Job {
    target: Target,
    ticket: Weak<()>,
    change: Option<(Driver, f32)>,
}
impl Job {
    fn active(&self) -> bool {
        self.ticket.strong_count() != 0
    }

    fn perform(&self) -> Option<(Screen, Driver)> {
        if !self.active() {
            return None;
        }
        let monitor = self.target.monitor;
        let display = util::monitors().into_iter().find(|m| m.id == monitor)?;
        let paths = active_paths()?;
        let output = classify(&paths, &display.name)?;
        if util::monitor_key(&display.name).as_deref() != Some(self.target.key.as_ref()) {
            return None;
        }
        let driver = match output {
            Output::Panel => Driver::Panel(source()?),
            Output::External if self.target.allow_external => Driver::External,
            _ => return None,
        };
        if !self.active() || self.change.is_some_and(|(before, _)| before != driver) {
            return None;
        }
        let level = match driver {
            Driver::Panel(policy) => panel(self, policy),
            Driver::External => external(self),
        }?;
        Some((Screen { monitor, level }, driver))
    }
}

type Queue = Arc<Mutex<Option<Job>>>;

pub struct Brightness {
    post: Post<Reading>,
    worker: Option<SyncSender<()>>,
    next: Queue,
    selected: Option<Target>,
    current: Arc<()>,
    pub waiting: bool,
    confirmed: Option<(Screen, Driver)>,
}

impl Brightness {
    pub fn new(post: Post<Reading>) -> Self {
        Self { post, worker: None, next: Default::default(), selected: None, current: Arc::new(()), waiting: false, confirmed: None }
    }

    pub fn observe(&mut self, display: Option<(isize, &str, bool)>) -> bool {
        if self.selected.as_ref().map(|t| (t.monitor, t.key.as_ref(), t.allow_external)) == display {
            return false;
        }
        self.selected = display.map(|(monitor, key, allow_external)| Target { monitor, key: key.into(), allow_external });
        self.confirmed = None;
        self.current = Arc::new(());
        self.waiting = false;
        *self.next.lock().unwrap() = None;
        if self.selected.is_some() {
            self.send(None);
        }
        true
    }

    pub fn set(&mut self, monitor: isize, level: f32) -> bool {
        let Some((screen, driver)) = self.confirmed else { return false };
        if monitor != screen.monitor || !level.is_finite() {
            return false;
        }
        self.send(Some((driver, level.clamp(0., 1.))))
    }

    fn send(&mut self, change: Option<(Driver, f32)>) -> bool {
        let Some(target) = self.selected.clone() else { return false };
        let worker = self.worker.get_or_insert_with(|| {
            let (tx, rx) = sync_channel(1);
            let (queue, post) = (self.next.clone(), self.post.clone());
            util::thread("brightness", move || {
                while rx.recv().is_ok() {
                    let job = queue.lock().unwrap().take();
                    let Some(job) = job else { continue };
                    let result = job.perform();
                    if job.active() {
                        post(Reading { ticket: job.ticket, result, write: job.change.is_some() });
                    }
                }
            });
            tx
        });
        self.current = Arc::new(());
        *self.next.lock().unwrap() = Some(Job { target, ticket: Arc::downgrade(&self.current), change });
        self.waiting = match worker.try_send(()) {
            Ok(()) | Err(TrySendError::Full(())) => true,
            Err(TrySendError::Disconnected(())) => {
                self.worker = None;
                self.confirmed = None;
                false
            }
        };
        self.waiting
    }

    pub fn accept(&mut self, reply: Reading) -> bool {
        if !self.waiting || !reply.ticket.ptr_eq(&Arc::downgrade(&self.current)) {
            return false;
        }
        self.waiting = false;
        self.confirmed = reply.result;
        true
    }

    pub fn confirmed(&self) -> Option<Screen> {
        self.confirmed.map(|(screen, _)| screen)
    }
}

const SUPPORTED: u32 = 0x23_0494;
const QUERY: u32 = 0x23_0498;
const SET: u32 = 0x23_049C;

fn source() -> Option<u8> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s).ok()? };
    match s.ACLineStatus {
        1 => Some(1), // DISPLAYPOLICY_AC
        0 => Some(2), // DISPLAYPOLICY_DC
        _ => None,
    }
}

fn nearest(levels: &[u8], percent: u8) -> Option<u8> {
    levels.iter().copied().filter(|v| *v <= 100).min_by_key(|v| (v.abs_diff(percent), std::cmp::Reverse(*v)))
}

fn change_panel(mut values: [u8; 3], policy: u8, levels: &[u8], level: f32) -> Option<[u8; 3]> {
    if !matches!(policy, 1 | 2) || !level.is_finite() {
        return None;
    }
    let percent = (level.clamp(0., 1.) * 100.).round() as u8;
    values[0] = policy;
    values[policy as usize] = nearest(levels, percent)?;
    // The unused field must also be a supported level even though the
    // policy explicitly applies to just the active power source.
    let other = 3 - policy as usize;
    values[other] = nearest(levels, values[other])?;
    Some(values)
}

fn panel(job: &Job, policy: u8) -> Option<f32> {
    unsafe {
        let h = CreateFileW(w!(r"\\.\LCD"), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, Default::default(), None).ok()?;
        let read = || {
            let mut values = [0u8; 3];
            let mut n = 0;
            DeviceIoControl(h, QUERY, None, 0, Some(values.as_mut_ptr() as _), 3, Some(&mut n), None).ok()?;
            (n == 3 && values[policy as usize] <= 100).then_some(values)
        };
        let apply = || {
            let mut levels = [0u8; 256];
            let mut n = 0;
            DeviceIoControl(h, SUPPORTED, None, 0, Some(levels.as_mut_ptr() as _), levels.len() as u32, Some(&mut n), None).ok()?;
            let levels = levels.get(..n as usize)?;
            if nearest(levels, 0)? == nearest(levels, 100)? {
                return None;
            }
            let mut current = read()?;
            if let Some((_, level)) = job.change {
                let b = change_panel(current, policy, levels, level)?;
                if !job.active() || source()? != policy {
                    return None;
                }
                if b[policy as usize] != current[policy as usize] {
                    DeviceIoControl(h, SET, Some(b.as_ptr() as _), 3, None, 0, Some(&mut n), None).ok()?;
                    current = read()?;
                }
            }
            (source()? == policy).then_some(current[policy as usize] as f32 / 100.)
        };
        let result = apply();
        let _ = CloseHandle(h);
        result
    }
}

fn normalized(lo: u32, now: u32, hi: u32) -> Option<f32> {
    (hi > lo && (lo..=hi).contains(&now)).then(|| (now - lo) as f32 / (hi - lo) as f32)
}

fn external(job: &Job) -> Option<f32> {
    unsafe {
        let monitor = HMONITOR(job.target.monitor as _);
        let mut count = 0;
        GetNumberOfPhysicalMonitorsFromHMONITOR(monitor, &mut count).ok()?;
        if count != 1 || !job.active() {
            return None;
        }
        let mut screen = [PHYSICAL_MONITOR::default()];
        GetPhysicalMonitorsFromHMONITOR(monitor, &mut screen).ok()?;
        let h = screen[0].hPhysicalMonitor;
        let read = || {
            let (mut lo, mut now, mut hi) = (0, 0, 0);
            if GetMonitorBrightness(h, &mut lo, &mut now, &mut hi) == 0 {
                return None;
            }
            Some((lo, hi, normalized(lo, now, hi)?))
        };
        let apply = || {
            let (lo, hi, current) = read()?;
            if let Some((_, level)) = job.change {
                let raw = lo + ((hi - lo) as f64 * f64::from(level)).round() as u32;
                if !job.active() || SetMonitorBrightness(h, raw) == 0 {
                    return None;
                }
                return read().map(|(_, _, level)| level);
            }
            Some(current)
        };
        let result = apply();
        let _ = DestroyPhysicalMonitors(&screen);
        result
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Output {
    Panel,
    External,
}

fn built_in(t: DISPLAYCONFIG_VIDEO_OUTPUT_TECHNOLOGY) -> bool {
    [DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED].contains(&t)
}

fn active_paths() -> Option<Vec<DISPLAYCONFIG_PATH_INFO>> {
    unsafe {
        let (mut n, mut k) = (0, 0);
        GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut n, &mut k).ok().ok()?;
        if !(1..=256).contains(&n) || !(1..=1024).contains(&k) {
            return None;
        }
        let (mut paths, mut modes) = (vec![DISPLAYCONFIG_PATH_INFO::default(); n as usize], vec![DISPLAYCONFIG_MODE_INFO::default(); k as usize]);
        QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut n, paths.as_mut_ptr(), &mut k, modes.as_mut_ptr(), None).ok().ok()?;
        paths.truncate(n as usize);
        Some(paths)
    }
}

fn select(paths: &[(String, DISPLAYCONFIG_VIDEO_OUTPUT_TECHNOLOGY)], name: &str) -> Option<(usize, Output)> {
    let mut matched = paths.iter().enumerate().filter(|(_, (n, _))| n == name);
    let (index, (_, kind)) = matched.next()?;
    if matched.next().is_some() || name.is_empty() {
        return None;
    }
    if built_in(*kind) {
        // The LCD control is system-wide and cannot address two internal panels.
        return (paths.iter().filter(|(_, t)| built_in(*t)).count() == 1).then_some((index, Output::Panel));
    }
    let wired = [
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HD15,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DVI,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HDMI,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EXTERNAL,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EXTERNAL,
    ];
    wired.contains(kind).then_some((index, Output::External))
}

fn classify(paths: &[DISPLAYCONFIG_PATH_INFO], name: &str) -> Option<Output> {
    let mut sources = Vec::with_capacity(paths.len());
    for path in paths {
        let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
        source.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
        source.header.size = size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
        source.header.adapterId = path.sourceInfo.adapterId;
        source.header.id = path.sourceInfo.id;
        if unsafe { DisplayConfigGetDeviceInfo(&mut source.header) } != 0 {
            return None;
        }
        sources.push((util::text(&source.viewGdiDeviceName), path.targetInfo.outputTechnology));
    }
    let (index, output) = select(&sources, name)?;
    if output == Output::External {
        // Windows handles SDR white levels on an HDR output. Never send
        // private display configuration commands or fall back to another path.
        let target = &paths[index].targetInfo;
        let mut c = DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO::default();
        c.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_ADVANCED_COLOR_INFO;
        c.header.size = size_of::<DISPLAYCONFIG_GET_ADVANCED_COLOR_INFO>() as u32;
        c.header.adapterId = target.adapterId;
        c.header.id = target.id;
        if unsafe { DisplayConfigGetDeviceInfo(&mut c.header) != 0 || c.Anonymous.value & 2 != 0 } {
            return None;
        }
    }
    Some(output)
}

/// Read topology, never brightness. In particular, no DDC/CI probing until
/// the user enables it for the individual external display.
pub fn external_screens(monitors: &[util::Monitor]) -> Vec<isize> {
    let Some(paths) = active_paths() else { return vec![] };
    monitors.iter().filter(|m| classify(&paths, &m.name) == Some(Output::External)).map(|m| m.id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ambiguous_and_unknown_monitor_routes_do_not_fall_back_to_the_laptop() {
        let laptop = ("internal".into(), DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED);
        let cable = ("external".into(), DISPLAYCONFIG_OUTPUT_TECHNOLOGY_HDMI);
        let mut routes = vec![cable.clone(), laptop.clone()];
        assert_eq!(select(&routes, "external"), Some((0, Output::External)));
        assert_eq!(select(&routes, "internal"), Some((1, Output::Panel)));
        assert_eq!(select(&routes, "missing"), None);
        routes.push(("side".into(), DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS));
        assert_eq!(select(&routes, "internal"), None);
        routes.push(("external".into(), DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EXTERNAL));
        assert_eq!(select(&routes, "external"), None);
        assert!(select(&[("virtual".into(), DISPLAYCONFIG_OUTPUT_TECHNOLOGY_OTHER)], "virtual").is_none());
    }

    #[test]
    fn keep_the_inactive_level_and_use_only_steps_reported_by_the_panel() {
        let steps = [70, 10, 20, 50, 100, 255];
        assert_eq!(change_panel([1, 50, 20], 1, &steps, 0.33), Some([1, 20, 20]));
        assert_eq!(change_panel([2, 50, 20], 2, &steps, 0.60), Some([2, 50, 70]));
        assert_eq!(change_panel([2, 50, 20], 2, &steps, 0.), Some([2, 50, 10]));
        assert!(change_panel([1, 50, 20], 3, &steps, 1.).is_none());
        assert!(change_panel([1, 50, 20], 1, &[], 1.).is_none());
        assert!(change_panel([1, 50, 20], 1, &[101, 255], 1.).is_none());
        assert!(change_panel([1, 50, 20], 1, &steps, f32::NAN).is_none());
        assert_eq!(normalized(10, 55, 100), Some(0.5));
        assert_eq!(normalized(10, 0, 100), None);
        assert_eq!(normalized(10, 120, 100), None);
        assert_eq!(normalized(10, 10, 10), None);
    }

    #[test]
    fn a_drag_is_coalesced_and_old_readings_cannot_follow_a_reused_monitor() {
        // Replace the wake channel, so this test never contacts a display.
        let mut control = Brightness::new(Arc::new(|_| panic!("unexpected worker")));
        let (tx, rx) = sync_channel(1);
        control.worker = Some(tx);
        let job = |c: &Brightness| c.next.lock().unwrap().take().unwrap();
        let reply = |j: &Job| Reading { ticket: j.ticket.clone(), result: Some((Screen { monitor: j.target.monitor, level: 0.6 }, Driver::Panel(1))), write: j.change.is_some() };
        assert!(control.observe(Some((1, "first", false))));
        assert!(!control.set(1, 0.6));
        let initial = job(&control);
        assert!(control.accept(reply(&initial)));
        assert!(!control.set(2, 0.8));
        assert!(!control.set(1, f32::NAN));
        for n in 0..10000 {
            assert!(control.set(1, (n % 100) as f32 / 100.));
        }
        let latest = job(&control);
        assert_eq!(latest.change, Some((Driver::Panel(1), 0.99)));
        assert_eq!(rx.try_iter().count(), 1);
        assert!(!initial.active());
        assert!(!control.accept(reply(&initial)));
        assert!(control.observe(Some((1, "second", false))));
        assert!(!latest.active());
        assert!(!control.accept(reply(&latest)));
        assert!(control.confirmed().is_none());
        let next = job(&control);
        assert!(control.accept(reply(&next)));
        assert!(control.set(1, 0.25));
        let queued = job(&control);
        assert!(control.observe(None));
        assert!(!queued.active());
        assert!(!control.accept(reply(&queued)));
        assert!(!control.set(1, 0.9));
    }
}
