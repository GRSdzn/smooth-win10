//! Explicit, in-memory measurement of the UI process. Exactly two snapshots
//! per request, no thread, file, process enumeration or background sampling.
use std::time::{Duration, Instant};
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::Threading::*;

pub const SAMPLE: Duration = Duration::from_secs(15);

#[derive(Clone, Copy, Debug)]
pub struct Counters {
    pub private: usize,
    pub resident: usize,
    pub icons: usize,
    pub handles: u32,
    pub gdi: u32,
    pub user: u32,
}
#[derive(Clone, Copy)]
struct Snapshot {
    at: Instant,
    cpu: u64,
    logical: u32,
    counters: Counters,
}
impl Snapshot {
    fn take(icons: usize) -> Option<Self> {
        fn ticks(t: FILETIME) -> u64 {
            (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
        }
        let (mut created, mut exit, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        let mut handles = 0;
        let size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        let mut memory = PROCESS_MEMORY_COUNTERS_EX { cb: size, ..Default::default() };
        // The pseudo-handle is valid for this process and isn't owned.
        unsafe {
            let process = GetCurrentProcess();
            let at = Instant::now();
            GetProcessTimes(process, &mut created, &mut exit, &mut kernel, &mut user).ok()?;
            GetProcessHandleCount(process, &mut handles).ok()?;
            if !K32GetProcessMemoryInfo(process, (&mut memory as *mut PROCESS_MEMORY_COUNTERS_EX).cast(), size).as_bool() {
                return None;
            }
            Some(Self {
                at,
                cpu: ticks(kernel).checked_add(ticks(user))?,
                logical: GetActiveProcessorCount(ALL_PROCESSOR_GROUPS),
                counters: Counters {
                    private: memory.PrivateUsage,
                    resident: memory.WorkingSetSize,
                    icons,
                    handles,
                    gdi: GetGuiResources(process, GR_GDIOBJECTS),
                    user: GetGuiResources(process, GR_USEROBJECTS),
                },
            })
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Updates {
    pub count: u32,
    pub longest: Duration,
    pub slow: u32,
}
#[derive(Clone, Copy, Debug)]
pub struct Report {
    pub elapsed: Duration,
    pub cpu: f64,
    pub before: Counters,
    pub after: Counters,
    pub updates: Updates,
}
impl Report {
    fn between(first: Snapshot, last: Snapshot, updates: Updates) -> Option<Self> {
        let elapsed = last.at.checked_duration_since(first.at)?;
        if elapsed.is_zero() || first.logical == 0 || first.logical != last.logical {
            return None;
        }
        let seconds = (last.cpu.checked_sub(first.cpu)? as f64) / 10_000_000.;
        let cpu = 100. * seconds / (elapsed.as_secs_f64() * f64::from(last.logical));
        Some(Self { elapsed, cpu, before: first.counters, after: last.counters, updates })
    }

    pub fn preview() -> Self {
        Self {
            elapsed: SAMPLE,
            cpu: 0.21,
            before: Counters { private: 28_253_312, resident: 71_303_168, icons: 1_048_576, handles: 750, gdi: 23, user: 44 },
            after: Counters { private: 28_188_672, resident: 72_830_976, icons: 1_155_072, handles: 752, gdi: 23, user: 44 },
            updates: Updates { count: 81, slow: 0, longest: Duration::from_micros(2420) },
        }
    }
}

#[derive(Default)]
pub struct Probe {
    baseline: Option<Snapshot>,
    updates: Updates,
    pub last: Option<Report>,
    pub failed: bool,
}
impl Probe {
    pub fn active(&self) -> bool {
        self.baseline.is_some()
    }
    pub fn start(&mut self, icons: usize) -> bool {
        if self.active() {
            return false;
        }
        self.baseline = Snapshot::take(icons);
        self.failed = !self.active();
        self.updates = Updates::default();
        self.active()
    }
    pub fn cancel(&mut self) {
        self.baseline = None;
        self.failed = false;
    }
    pub fn update(&mut self, elapsed: Duration) {
        if self.active() {
            self.updates.count = self.updates.count.saturating_add(1);
            if elapsed > Duration::from_secs_f64(1.0 / 60.) {
                self.updates.slow = self.updates.slow.saturating_add(1);
            }
            self.updates.longest = self.updates.longest.max(elapsed);
        }
    }
    pub fn finish(&mut self, icons: usize) {
        let Some(first) = self.baseline.take() else {
            return;
        };
        let result = Snapshot::take(icons).and_then(|last| Report::between(first, last, self.updates));
        self.failed = result.is_none();
        if result.is_some() {
            self.last = result;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normalized_cpu_uses_actual_duration_and_all_processors() {
        let first = Snapshot { at: Instant::now(), cpu: 90_000_000, logical: 16, counters: Report::preview().before };
        let last = Snapshot { at: first.at + Duration::from_secs(20), cpu: 100_000_000, ..first };
        let result = Report::between(first, last, Updates::default()).unwrap();
        assert_eq!(result.cpu, 0.3125);
        assert!(Report::between(first, first, Updates::default()).is_none());
        assert!(Report::between(last, first, Updates::default()).is_none());
        assert!(Report::between(first, Snapshot { cpu: 0, ..last }, Updates::default()).is_none());
        assert!(Report::between(first, Snapshot { logical: 8, ..last }, Updates::default()).is_none());
    }
    #[test]
    fn the_local_snapshot_needs_no_privilege_or_files() {
        let mut probe = Probe::default();
        assert!(probe.start(1234));
        let snapshot = probe.baseline.unwrap();
        assert!(snapshot.logical > 0 && snapshot.counters.handles > 0 && snapshot.counters.private > 0);
        assert!(!probe.start(20));
        probe.update(Duration::from_millis(12));
        probe.update(Duration::from_millis(17));
        probe.finish(1270);
        let last = probe.last.unwrap();
        assert_eq!((last.before.icons, last.after.icons), (1234, 1270));
        assert_eq!((last.updates.count, last.updates.slow), (2, 1));
        assert_eq!(last.updates.longest, Duration::from_millis(17));
        assert!(probe.start(90));
        probe.cancel();
        probe.finish(456);
        assert!(!probe.active() && !probe.failed);
        assert_eq!(probe.last.unwrap().before.icons, 1234);
    }
}
