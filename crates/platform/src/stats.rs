//! Processor, memory, disks, network traffic. Read only while something shows them.
use std::collections::HashMap;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::NetworkManagement::IpHelper::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Ioctl::*;
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::SystemInformation::*;
use windows::Win32::System::Threading::*;
use windows::Win32::System::IO::DeviceIoControl;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Disk {
    pub letter: char,
    pub label: String,
    pub free: u64,
    pub total: u64,
    /// How much of the time the drive it is on was at work, 0–1.
    pub busy: f32,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Stats {
    /// 0–1.
    pub cpu: f32,
    pub mem_used: u64,
    pub mem_total: u64,
    pub disks: Vec<Disk>,
    /// Bytes per second.
    pub down: f64,
    pub up: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Process {
    pub exe: String,
    pub cpu: f32,
    pub memory: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DriveScope {
    /// None selects the first readable fixed drive.
    Bar(Option<char>),
    Overview,
}

/// Expensive counters follow actual visible modules, including compact mode.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Counters {
    pub cpu: bool,
    pub memory: bool,
    pub disk: Option<DriveScope>,
    pub disk_activity: bool,
    pub network: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RankBy {
    Processor,
    Memory,
}

#[derive(Debug, Default)]
pub struct Reading {
    pub stats: Stats,
    pub cpu_ready: bool,
    pub traffic_ready: bool,
    /// A valid first sample needs a second reading to compute a rate.
    pub warming: bool,
}

// Five seconds is the longest configured sampling interval. A missed
// interval (hidden panel, lock or sleep) starts a new measurement.
const MAX_GAP: Duration = Duration::from_secs(8);

#[derive(Default)]
pub struct Sampler {
    last: Option<Instant>,
    cpu: Option<(u64, u64)>,
    net: Option<Traffic>,
    /// Idle time and clock of each drive, by its number.
    drives: HashMap<u32, (i64, i64)>,
    per_process: HashMap<u32, Usage>,
    process_total: Option<(u64, Instant)>,
}

fn ft(t: FILETIME) -> u64 {
    (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
}
fn cpu_times() -> Option<(u64, u64)> {
    let (mut i, mut k, mut u) = Default::default();
    unsafe {
        GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u)).ok()?;
    }
    // Kernel time includes idle time.
    Some((ft(i), ft(k) + ft(u)))
}

/// A missing sample or a counter reset must not turn into 100% CPU.
fn load_between((idle0, total0): (u64, u64), (idle, total): (u64, u64)) -> Option<f32> {
    let di = idle.checked_sub(idle0)?;
    let dt = total.checked_sub(total0)?;
    (dt > 0).then(|| 1.0 - di.min(dt) as f32 / dt as f32)
}

impl Sampler {
    pub fn sample(&mut self, want: Counters) -> Reading {
        let now = Instant::now();
        if self.last.replace(now).is_some_and(|at| now.saturating_duration_since(at) > MAX_GAP) {
            self.cpu = None;
            self.drives.clear();
            self.net = None;
        }
        let mut r = Reading::default();
        let s = &mut r.stats;
        let next = want.cpu.then(cpu_times).flatten();
        if let Some((before, after)) = self.cpu.zip(next) {
            if let Some(load) = load_between(before, after) {
                s.cpu = load;
                r.cpu_ready = true;
            }
        }
        self.cpu = next;
        r.warming = next.is_some() && !r.cpu_ready;
        if want.memory {
            let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
            if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() {
                s.mem_used = m.ullTotalPhys.saturating_sub(m.ullAvailPhys);
                s.mem_total = m.ullTotalPhys;
            }
        }
        let next = want.network.then(traffic).flatten();
        if let Some((down, up)) = next.and_then(|t| t.rate(self.net?)) {
            s.down = down;
            s.up = up;
            r.traffic_ready = true;
        }
        self.net = next;
        r.warming |= next.is_some() && !r.traffic_ready;
        if let Some(selection) = want.disk {
            s.disks = disks(selection);
        }
        if want.disk.is_some() && want.disk_activity {
            let cold = self.drives.is_empty();
            self.activity(&mut s.disks);
            r.warming |= cold && !self.drives.is_empty();
        } else {
            self.drives.clear();
        }
        r
    }

    /// Partitions of one drive share its activity, as in Task Manager.
    fn activity(&mut self, disks: &mut [Disk]) {
        let mut seen = HashMap::new();
        for d in disks {
            let Some(n) = drive(d.letter) else { continue };
            let Some(now) = seen.get(&n).copied().or_else(|| drive_times(n)) else { continue };
            seen.insert(n, now);
            d.busy = self.drives.get(&n).map_or(0.0, |was| busy(*was, now));
        }
        self.drives = seen;
    }

    /// Processes sharing an executable form one row. Sample just the open widget.
    /// None means the CPU counters still need a second reading.
    pub fn top(&mut self, n: usize, by: RankBy) -> Option<Vec<Process>> {
        let mut totals: HashMap<String, u64> = HashMap::new();
        let mut seen = if by == RankBy::Processor { HashMap::with_capacity(self.per_process.len()) } else { HashMap::new() };
        let next = (by == RankBy::Processor).then(cpu_times).flatten().map(|(_, total)| (total, Instant::now()));
        let span = next.zip(self.process_total).and_then(|((now, at), (prev, last))| tick_span(now, prev, at.saturating_duration_since(last)));
        let Some(ids) = process_ids() else {
            self.process_total = None;
            self.per_process.clear();
            return Some(Vec::new());
        };
        for pid in ids.into_iter().filter(|id| *id > 4) {
            let Ok(p) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else { continue };
            let value = match by {
                RankBy::Memory => private_bytes(p),
                RankBy::Processor => usage(p).and_then(|v| {
                    seen.insert(pid, v);
                    let delta = v.delta(*self.per_process.get(&pid)?)?;
                    // Once the list is full a zero cannot raise any row.
                    span.filter(|_| delta != 0 || totals.len() < n).map(|_| delta)
                }),
            };
            let item = value.and_then(|v| image_path(p).map(|path| (path, v)));
            unsafe {
                let _ = CloseHandle(p);
            }
            if let Some((path, value)) = item {
                let group = totals.entry(path).or_default();
                *group = group.saturating_add(value);
            }
        }
        self.per_process = seen;
        self.process_total = next;
        if next.is_some() && span.is_none() && !self.per_process.is_empty() {
            None
        } else {
            Some(rank(totals, n, span))
        }
    }
}

#[derive(Clone, Copy)]
struct Usage {
    created: u64,
    consumed: u64,
}
impl Usage {
    fn delta(self, previous: Self) -> Option<u64> {
        (self.created == previous.created).then(|| self.consumed.checked_sub(previous.consumed)).flatten()
    }
}

fn tick_span(now: u64, previous: u64, gap: Duration) -> Option<u64> {
    (gap <= Duration::from_secs(3) && now > previous).then(|| now - previous)
}

fn process_ids() -> Option<Vec<u32>> {
    let mut ids = vec![0u32; 512];
    loop {
        let bytes = std::mem::size_of_val(&ids[..]) as u32;
        let mut written = 0;
        unsafe { EnumProcesses(ids.as_mut_ptr(), bytes, &mut written).ok()? };
        if written < bytes {
            ids.truncate(written as usize / size_of::<u32>());
            return Some(ids);
        }
        // A full buffer can mean truncation. Limit allocation even on a busy machine.
        if ids.len() >= 65536 {
            return None;
        }
        ids.resize(ids.len() * 2, 0);
    }
}

fn usage(handle: HANDLE) -> Option<Usage> {
    let (mut created, mut exit, mut kernel, mut user) = Default::default();
    unsafe { GetProcessTimes(handle, &mut created, &mut exit, &mut kernel, &mut user).ok()? };
    Some(Usage { created: ft(created), consumed: ft(kernel) + ft(user) })
}

fn private_bytes(handle: HANDLE) -> Option<u64> {
    let mut c = PROCESS_MEMORY_COUNTERS_EX::default();
    unsafe { GetProcessMemoryInfo(handle, &mut c as *mut _ as _, size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32).ok()? };
    Some(c.PrivateUsage as u64)
}

fn image_path(handle: HANDLE) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    unsafe { QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).ok()? };
    (len > 0).then(|| String::from_utf16_lossy(&buf[..len as usize]))
}

fn rank(totals: HashMap<String, u64>, n: usize, span: Option<u64>) -> Vec<Process> {
    let mut rows: Vec<_> = totals.into_iter().collect();
    rows.sort_unstable_by(|(a, x), (b, y)| y.cmp(x).then_with(|| a.cmp(b)));
    rows.into_iter()
        .take(n)
        .map(|(exe, value)| match span {
            Some(dt) => Process { exe, cpu: value.min(dt) as f32 / dt as f32, memory: 0 },
            None => Process { exe, cpu: 0.0, memory: value },
        })
        .collect()
}

#[derive(Clone, Copy)]
struct Traffic {
    interface: u64,
    rx: u64,
    tx: u64,
    at: Instant,
}
impl Traffic {
    fn rate(self, old: Self) -> Option<(f64, f64)> {
        let elapsed = self.at.checked_duration_since(old.at)?;
        if self.interface != old.interface || !(Duration::from_millis(1)..=MAX_GAP).contains(&elapsed) {
            return None;
        }
        let seconds = elapsed.as_secs_f64();
        Some((self.rx.checked_sub(old.rx)? as f64 / seconds, self.tx.checked_sub(old.tx)? as f64 / seconds))
    }
}
fn traffic() -> Option<Traffic> {
    unsafe {
        // Route lookup only. Do not send traffic or sum the physical and VPN links.
        let mut i = 0u32;
        if GetBestInterface(u32::from_le_bytes([1, 1, 1, 1]), &mut i) != 0 {
            return None;
        }
        let mut row = MIB_IF_ROW2 { InterfaceIndex: i, ..Default::default() };
        if GetIfEntry2(&mut row).is_err() {
            return None;
        }
        Some(Traffic { interface: row.InterfaceLuid.Value, rx: row.InOctets, tx: row.OutOctets, at: Instant::now() })
    }
}

/// The part of the time between two readings of (idle time, clock) that was not idle.
fn busy(was: (i64, i64), now: (i64, i64)) -> f32 {
    let (Some(idle), Some(time)) = (now.0.checked_sub(was.0), now.1.checked_sub(was.1)) else { return 0.0 };
    if time <= 0 || idle < 0 {
        return 0.0;
    }
    (1.0 - idle as f64 / time as f64).clamp(0.0, 1.0) as f32
}
/// Ask a drive something that needs no rights and does not wake it up.
fn ask<T: Default>(path: &str, code: u32) -> Option<T> {
    unsafe {
        let h = CreateFileW(&HSTRING::from(path), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, Default::default(), None).ok()?;
        let (mut out, mut n) = (T::default(), 0u32);
        let done = DeviceIoControl(h, code, None, 0, Some(&mut out as *mut T as _), size_of::<T>() as u32, Some(&mut n), None);
        let _ = CloseHandle(h);
        done.ok().map(|_| out)
    }
}
/// The number of the drive a letter is on. A volume over several drives has none.
fn drive(letter: char) -> Option<u32> {
    ask::<STORAGE_DEVICE_NUMBER>(&format!(r"\\.\{letter}:"), IOCTL_STORAGE_GET_DEVICE_NUMBER).map(|d| d.DeviceNumber)
}
fn drive_times(n: u32) -> Option<(i64, i64)> {
    ask::<DISK_PERFORMANCE>(&format!(r"\\.\PhysicalDrive{n}"), IOCTL_DISK_PERFORMANCE).map(|p| (p.IdleTime, p.QueryTime))
}

/// Enumerate lazily. An explicitly pinned letter should not query another
/// volume if it disappears or if the application runs in compact mode.
fn letters(selected: Option<char>) -> impl Iterator<Item = char> {
    const FIXED: u32 = 3;
    let mask = unsafe { GetLogicalDrives() };
    (0..26u32)
        .filter(move |i| mask & (1 << i) != 0)
        .map(|i| (b'A' + i as u8) as char)
        .filter(move |&letter| selected.is_none_or(|pin| pin == letter))
        .filter(|letter| unsafe { GetDriveTypeW(&HSTRING::from(format!("{letter}:\\"))) == FIXED })
}
pub(crate) fn fixed() -> Vec<char> {
    letters(None).collect()
}

fn scan_disks(scope: DriveScope, drives: impl Iterator<Item = char>, mut read: impl FnMut(char, bool) -> Option<Disk>) -> Vec<Disk> {
    let details = scope == DriveScope::Overview;
    let mut list = Vec::new();
    for letter in drives {
        if matches!(scope, DriveScope::Bar(Some(pin)) if letter != pin) {
            continue;
        }
        if let Some(d) = read(letter, details) {
            list.push(d);
            if !details {
                break;
            }
        }
    }
    list
}

fn disks(scope: DriveScope) -> Vec<Disk> {
    let selected = match scope {
        DriveScope::Overview => None,
        DriveScope::Bar(letter) => letter,
    };
    scan_disks(scope, letters(selected), |letter, details| unsafe {
        let root = HSTRING::from(format!("{letter}:\\"));
        let (mut free, mut total) = (0u64, 0u64);
        GetDiskFreeSpaceExW(&root, Some(&mut free), Some(&mut total), None).ok()?;
        let label = if details {
            let mut b = [0u16; 64];
            let _ = GetVolumeInformationW(&root, Some(&mut b), None, None, None, None);
            crate::util::text(&b)
        } else {
            String::new()
        };
        (total > 0).then_some(Disk { letter, label, free, total, busy: 0. })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_disk_popup_reads_labels_and_all_volumes() {
        let scan = |scope| {
            let mut reads = vec![];
            let volumes = scan_disks(scope, ['A', 'C', 'D', 'E'].into_iter(), |letter, label| {
                reads.push((letter, label));
                (letter != 'A').then_some(Disk { letter, ..Disk::default() })
            });
            (reads, volumes.iter().map(|d| d.letter).collect::<Vec<_>>())
        };
        assert_eq!(scan(DriveScope::Bar(None)), (vec![('A', false), ('C', false)], vec!['C']));
        assert_eq!(scan(DriveScope::Bar(Some('D'))), (vec![('D', false)], vec!['D']));
        assert_eq!(scan(DriveScope::Bar(Some('B'))), (vec![], vec![]));
        assert_eq!(scan(DriveScope::Bar(Some('A'))), (vec![('A', false)], vec![]));
        let (reads, volumes) = scan(DriveScope::Overview);
        assert!(reads.iter().all(|(_, label)| *label));
        assert_eq!(volumes, ['C', 'D', 'E']);
    }

    #[test]
    fn interface_switch_and_sleep_do_not_create_bandwidth_spikes() {
        let start = Traffic { interface: 3, at: Instant::now(), rx: 100, tx: 200 };
        let next = Traffic { at: start.at + Duration::from_secs(2), rx: 220, tx: 260, ..start };
        assert_eq!(next.rate(start), Some((60., 30.)));
        assert_eq!(Traffic { interface: 4, rx: u64::MAX, ..next }.rate(start), None);
        assert_eq!(Traffic { tx: 10, ..next }.rate(start), None);
        assert_eq!(Traffic { at: start.at + MAX_GAP + Duration::from_secs(1), ..next }.rate(start), None);
        assert_eq!(start.rate(start), None);
        assert_eq!(start.rate(next), None);
    }

    #[test]
    fn reset_counters_and_reused_pids_have_no_load() {
        let old = Usage { created: 5, consumed: 100 };
        assert_eq!(Usage { created: 5, consumed: 114 }.delta(old), Some(14));
        assert_eq!(Usage { created: 6, consumed: 114 }.delta(old), None);
        assert_eq!(Usage { created: 5, consumed: 9 }.delta(old), None);
        assert_eq!(tick_span(51, 50, Duration::from_secs(5)), None);
        assert_eq!(tick_span(50, 50, Duration::from_secs(1)), None);
        assert_eq!(load_between((75, 120), (85, 140)), Some(0.5));
        assert_eq!(load_between((75, 120), (60, 140)), None);
        assert_eq!(load_between((75, 120), (75, 120)), None);
        assert_eq!(load_between((75, 120), (85, 90)), None);
        assert_eq!(busy((20, 10), (10, 20)), 0.);
        assert_eq!(busy((i64::MIN, 0), (i64::MAX, 10)), 0.);
    }

    #[test]
    fn rank_is_bounded_stable_and_uses_only_the_requested_measurement() {
        let totals = || HashMap::from([("c".into(), 1), ("b".into(), 20), ("a".into(), 20), ("d".into(), 120)]);
        let cpu = rank(totals(), 2, Some(100));
        assert_eq!(cpu.len(), 2);
        assert_eq!((cpu[0].exe.as_str(), cpu[0].cpu, cpu[0].memory), ("d", 1., 0));
        assert_eq!((cpu[1].exe.as_str(), cpu[1].cpu), ("a", 0.2));
        let mem = rank(totals(), 3, None);
        assert_eq!((mem[2].exe.as_str(), mem[2].cpu, mem[2].memory), ("b", 0., 20));
    }

    #[test]
    fn no_counters_leaves_no_io_baseline() {
        let mut sampler = Sampler { cpu: Some((20, 100)), drives: HashMap::from([(1, (1000, 1000))]), net: Some(Traffic { at: Instant::now(), rx: 1, tx: 2, interface: 3 }), ..Default::default() };
        let r = sampler.sample(Counters::default());
        assert!(!r.warming && !r.cpu_ready && !r.traffic_ready);
        assert!(sampler.cpu.is_none() && sampler.drives.is_empty() && sampler.net.is_none());
    }

    #[test]
    fn activity_is_the_time_not_idle() {
        assert_eq!(busy((0, 0), (75, 100)), 0.25);
        assert_eq!(busy((50, 100), (50, 200)), 1.0);
        // The two clocks are not read at the very same moment.
        assert_eq!(busy((0, 0), (101, 100)), 0.0);
        assert_eq!(busy((10, 100), (10, 100)), 0.0);
        // After a drive was taken out and another has its number.
        assert_eq!(busy((500, 900), (1, 2)), 0.0);
    }
}
