//! Deadline wake-up for active native masks and thumbnails only.
use std::time::Instant;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE, LPARAM, WPARAM};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_NULL};
/// A one-shot wake for the active portion of a transition. No global
/// timer resolution changes, extra renderer thread, or loop at rest.
struct Wake {
    timer: HANDLE,
    wait: PTP_WAIT,
    armed: Option<Instant>,
}

// The callback only knows a thread number, never a pointer into App.
unsafe extern "system" fn wake(_: PTP_CALLBACK_INSTANCE, context: *mut std::ffi::c_void, _: PTP_WAIT, _: u32) {
    let _ = unsafe { PostThreadMessageW(context as usize as u32, WM_NULL, WPARAM(0), LPARAM(0)) };
}

impl Wake {
    fn new() -> Option<Self> {
        unsafe {
            let rights = (TIMER_MODIFY_STATE | SYNCHRONIZATION_SYNCHRONIZE).0;
            let timer = CreateWaitableTimerExW(None, PCWSTR::null(), CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, rights).ok()?;
            let context = GetCurrentThreadId() as usize as *mut std::ffi::c_void;
            match CreateThreadpoolWait(Some(wake), Some(context), None) {
                Ok(wait) => Some(Self { timer, wait, armed: None }),
                Err(_) => {
                    let _ = CloseHandle(timer);
                    None
                }
            }
        }
    }
    fn arm(&mut self, deadline: Instant, now: Instant) -> bool {
        if self.armed == Some(deadline) && now < deadline {
            return true;
        }
        let ticks = deadline.saturating_duration_since(now).as_nanos().div_ceil(100).clamp(1, i64::MAX as u128) as i64;
        unsafe {
            if self.armed.take().is_some() {
                SetThreadpoolWait(self.wait, None, None);
            }
            if SetWaitableTimer(self.timer, &-ticks, 0, None, None, false).is_err() {
                return false;
            }
            SetThreadpoolWait(self.wait, Some(self.timer), None);
        }
        self.armed = Some(deadline);
        true
    }
    fn cancel(&mut self) {
        if self.armed.take().is_some() {
            unsafe {
                SetThreadpoolWait(self.wait, None, None);
                let _ = CancelWaitableTimer(self.timer);
            }
        }
    }
}
impl Drop for Wake {
    fn drop(&mut self) {
        self.cancel();
        unsafe {
            WaitForThreadpoolWaitCallbacks(self.wait, true);
            CloseThreadpoolWait(self.wait);
            let _ = CloseHandle(self.timer);
        }
    }
}

/// Construct lazily on the UI thread after its message queue exists. A
/// system without a suitable timer continues through the normal WM_TIMER.
#[derive(Default)]
pub(super) struct FrameWake {
    wake: Option<Wake>,
    unavailable: bool,
}
impl FrameWake {
    pub fn schedule(&mut self, frame: Option<Instant>, now: Instant) -> bool {
        let Some(deadline) = frame.filter(|d| *d > now) else {
            if let Some(w) = &mut self.wake {
                w.cancel();
            }
            return false;
        };
        if self.unavailable {
            return false;
        }
        if self.wake.is_none() {
            self.wake = Wake::new();
        }
        if self.wake.as_mut().is_some_and(|w| w.arm(deadline, now)) {
            return true;
        }
        self.wake = None;
        self.unavailable = true;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn idle_or_unavailable_never_arms_a_timer() {
        let mut frame = FrameWake::default();
        let now = Instant::now();
        for when in [None, Some(now), now.checked_sub(Duration::from_secs(1))] {
            assert!(!frame.schedule(when, now));
            assert!(frame.wake.is_none());
        }
        frame.unavailable = true;
        assert!(!frame.schedule(Some(now + Duration::from_millis(8)), now));
        assert!(frame.wake.is_none());
    }
    /// Run on a fresh test thread, with no UI, hooks or system changes.
    #[test]
    #[ignore = "Diagnose one-shot wake latency on this host"]
    fn frame_deadlines() {
        use windows::Win32::UI::WindowsAndMessaging::*;
        let mut clock = FrameWake::default();
        unsafe {
            let mut msg = MSG::default();
            let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
            for ms in [15u32, 8, 6] {
                for precise in [false, true] {
                    let mut times = vec![];
                    for _ in 0..50 {
                        let now = Instant::now();
                        let deadline = now + Duration::from_millis(u64::from(ms));
                        if precise {
                            assert!(clock.schedule(Some(deadline), now));
                            assert!(clock.schedule(Some(deadline), now));
                        }
                        let id = SetTimer(None, 0, if precise { 100 } else { ms + 1 }, None);
                        assert_ne!(id, 0);
                        loop {
                            assert!(GetMessageW(&mut msg, None, 0, 0).0 > 0);
                            if (msg.message == WM_TIMER && msg.wParam.0 == id) || (precise && msg.message == WM_NULL) {
                                break;
                            }
                        }
                        let elapsed = now.elapsed().as_micros();
                        times.push(elapsed);
                        let _ = KillTimer(None, id);
                        assert!(!clock.schedule(None, Instant::now()));
                    }
                    times.sort_unstable();
                    eprintln!("frame high_resolution={precise} target={ms}ms n=50 median={}us p95={}us max={}us", times[24], times[47], times[49]);
                }
            }
        }
    }
}
