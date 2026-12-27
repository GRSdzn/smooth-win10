//! Volume, outputs, per-app volume, and the live levels behind the music animation.
#![allow(non_snake_case)] // for `IPolicyConfig`, whose names are not ours
use crate::util::{process_path, take};
use crate::Post;
use std::sync::atomic::{
    AtomicBool, AtomicU32,
    Ordering::{AcqRel, Relaxed},
};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Devices::Properties::DEVPKEY_Device_FriendlyName;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub headphones: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    /// Program path, or empty for system sounds.
    pub exe: String,
    pub volume: f32,
    pub muted: bool,
    pub playing: bool,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Sound {
    pub volume: f32,
    pub muted: bool,
    /// Id of the output in use; empty when there is none.
    pub device: String,
    pub devices: Vec<Device>,
    pub sessions: Vec<Session>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    Refresh,
    /// Reconcile the slider after release, even when the last write was
    /// rejected and the actual value has not changed since the previous post.
    Confirm,
    /// The first argument of each volume or mute command identifies the output
    /// shown when the gesture started. A queued command must never follow a switch.
    Volume(String, f32),
    /// Change by hundredths.
    Step(String, i32),
    Mute(String, bool),
    Device(String),
    Session(String, String, f32),
    SessionMute(String, String, bool),
    /// Keep the per-app list fresh only while someone is looking at it.
    Watch(bool),
}

impl Cmd {
    fn targets(&self, current: &str) -> bool {
        match self {
            Self::Volume(id, _) | Self::Step(id, _) | Self::Mute(id, _) | Self::Session(id, ..) | Self::SessionMute(id, ..) => !id.is_empty() && id == current,
            _ => false,
        }
    }

    /// Keep device switches and changes of direction ordered. Opposite steps
    /// cannot cancel in the queue, for example 99% + 5% - 5% ends at 95%.
    fn merge(&mut self, newer: Cmd) -> Option<Cmd> {
        match (&mut *self, &newer) {
            (_, Self::Refresh) => {}
            (Self::Refresh, _) => *self = newer,
            (Self::Volume(a, _), Self::Volume(b, _)) | (Self::Mute(a, _), Self::Mute(b, _)) if a == b => *self = newer,
            (Self::Session(a, x, _), Self::Session(b, y, _)) | (Self::SessionMute(a, x, _), Self::SessionMute(b, y, _)) if a == b && x == y => *self = newer,
            (Self::Step(a, n), Self::Step(b, m)) if a == b && n.signum() == m.signum() => *n = n.saturating_add(*m),
            _ => return Some(newer),
        }
        None
    }
}

fn stepped(current: f32, delta: i32) -> Option<f32> {
    if !(0.0..=1.0).contains(&current) || delta == 0 {
        return None;
    }
    Some(((current * 100.0).round() + delta as f32).clamp(0.0, 100.0) / 100.0)
}

#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    fn a(&self) -> HRESULT;
    fn b(&self) -> HRESULT;
    fn c(&self) -> HRESULT;
    fn d(&self) -> HRESULT;
    fn e(&self) -> HRESULT;
    fn f(&self) -> HRESULT;
    fn g(&self) -> HRESULT;
    fn h(&self) -> HRESULT;
    fn i(&self) -> HRESULT;
    fn j(&self) -> HRESULT;
    fn SetDefaultEndpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
}
const POLICY: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

const FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY { fmtid: DEVPKEY_Device_FriendlyName.fmtid, pid: DEVPKEY_Device_FriendlyName.pid };

#[implement(IAudioEndpointVolumeCallback, IMMNotificationClient)]
struct Listener(Sender<Cmd>, Arc<AtomicBool>);
impl Listener {
    fn invalidate_devices(&self) {
        // Refresh messages may merge with slider events. Keep the invalidation
        // separate so a pending volume command can never consume it.
        if !self.1.swap(true, AcqRel) {
            let _ = self.0.send(Cmd::Refresh);
        }
    }
}
impl IAudioEndpointVolumeCallback_Impl for Listener_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        let _ = self.0.send(Cmd::Refresh);
        Ok(())
    }
}
impl IMMNotificationClient_Impl for Listener_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        self.invalidate_devices();
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        self.invalidate_devices();
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        self.invalidate_devices();
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender && role == eMultimedia {
            let _ = self.0.send(Cmd::Refresh);
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, key: &PROPERTYKEY) -> Result<()> {
        if *key == FRIENDLY_NAME || *key == PKEY_AudioEndpoint_FormFactor {
            self.invalidate_devices();
        }
        Ok(())
    }
}

fn enumerator() -> Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}
fn devices(e: &IMMDeviceEnumerator) -> Result<Vec<Device>> {
    unsafe {
        let c = e.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let mut out = vec![];
        for i in 0..c.GetCount()? {
            let Ok(d) = c.Item(i) else { continue };
            let (Ok(id), Ok(p)) = (d.GetId().map(take), d.OpenPropertyStore(STGM_READ)) else { continue };
            let Ok(name) = p.GetValue(&FRIENDLY_NAME) else { continue };
            if !id.is_empty() {
                let form = p.GetValue(&PKEY_AudioEndpoint_FormFactor).ok().and_then(|v| u32::try_from(&v).ok());
                out.push(Device { id, name: name.to_string(), headphones: matches!(form, Some(3 | 5)) });
            }
        }
        Ok(out)
    }
}

fn switch(e: &IMMDeviceEnumerator, outputs: &[Device], target: &str) -> Result<()> {
    if target.is_empty() || target.contains('\0') || !outputs.iter().any(|d| d.id == target) {
        return Ok(());
    }
    unsafe {
        let wide = HSTRING::from(target);
        let id = PCWSTR(wide.as_ptr());
        // The output may have disappeared between drawing the list and the click.
        if e.GetDevice(id)?.GetState()? == DEVICE_STATE_ACTIVE {
            let policy: IPolicyConfig = CoCreateInstance(&POLICY, None, CLSCTX_ALL)?;
            for role in [eMultimedia, eConsole] {
                policy.SetDefaultEndpoint(id, role).ok()?;
            }
        }
        Ok(())
    }
}

type Control = (ISimpleAudioVolume, String);

/// The first valid session supplies the displayed level, and the same set of
/// live controls is used for group writes until the next mixer refresh.
fn mixer(d: &IMMDevice) -> Result<(Vec<Control>, Vec<Session>)> {
    unsafe {
        let m: IAudioSessionManager2 = d.Activate(CLSCTX_ALL, None)?;
        let l = m.GetSessionEnumerator()?;
        let mut controls = vec![];
        let mut sessions: Vec<Session> = vec![];
        for i in 0..l.GetCount()? {
            // An application can exit during enumeration. Keep its neighbours.
            let Ok(c) = l.GetSession(i).and_then(|c| c.cast::<IAudioSessionControl2>()) else { continue };
            let Ok(state) = c.GetState() else { continue };
            if state == AudioSessionStateExpired {
                continue;
            }
            let exe = match c.IsSystemSoundsSession().0 {
                0 => String::new(),
                1 => {
                    let Some(path) = c.GetProcessId().ok().and_then(process_path).filter(|p| !p.is_empty()) else { continue };
                    path
                }
                _ => continue,
            };
            let Ok(v) = c.cast::<ISimpleAudioVolume>() else { continue };
            if let Some(other) = sessions.iter_mut().find(|o| o.exe == exe) {
                other.playing |= state == AudioSessionStateActive;
            } else {
                let (Ok(volume), Ok(muted)) = (v.GetMasterVolume(), v.GetMute()) else { continue };
                if !(0.0..=1.0).contains(&volume) {
                    continue;
                }
                sessions.push(Session { exe: exe.clone(), volume, muted: muted.as_bool(), playing: state == AudioSessionStateActive });
            }
            controls.push((v, exe));
        }
        sessions.sort_by_cached_key(|s| (s.exe.is_empty(), !s.playing, s.exe.to_lowercase()));
        Ok((controls, sessions))
    }
}

struct Endpoint {
    id: String,
    device: IMMDevice,
    volume: IAudioEndpointVolume,
    callback: IAudioEndpointVolumeCallback,
    controls: Option<Vec<Control>>,
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        unsafe {
            let _ = self.volume.UnregisterControlChangeNotify(&self.callback);
        }
    }
}

impl Endpoint {
    /// Resolve the multimedia default before each queued operation. Writes use
    /// that exact COM object, even if Windows switches again during the call.
    fn current<'a>(e: &IMMDeviceEnumerator, callback: &IAudioEndpointVolumeCallback, open: &'a mut Option<Self>) -> Option<&'a mut Self> {
        unsafe {
            let device = e.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?;
            let id = take(device.GetId().ok()?);
            if id.is_empty() {
                return None;
            }
            if open.as_ref().is_none_or(|o| o.id != id) {
                let volume = device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None).ok()?;
                let _ = volume.RegisterControlChangeNotify(callback);
                *open = Some(Self { id, device, volume, callback: callback.clone(), controls: None });
            }
            open.as_mut()
        }
    }

    fn levels(&self) -> Option<(f32, bool)> {
        unsafe {
            let volume = self.volume.GetMasterVolumeLevelScalar().ok()?;
            let muted = self.volume.GetMute().ok()?.as_bool();
            (0.0..=1.0).contains(&volume).then_some((volume, muted))
        }
    }

    fn apply(&mut self, cmd: &Cmd, sessions: &mut [Session]) -> Result<()> {
        if !cmd.targets(&self.id) {
            return Ok(());
        }
        let context = std::ptr::null();
        unsafe {
            match cmd {
                Cmd::Volume(_, value) if (0.0..=1.0).contains(value) => self.volume.SetMasterVolumeLevelScalar(*value, context)?,
                Cmd::Step(_, delta) => {
                    if let Some(value) = stepped(self.volume.GetMasterVolumeLevelScalar()?, *delta) {
                        self.volume.SetMasterVolumeLevelScalar(value, context)?;
                    }
                }
                Cmd::Mute(_, muted) => self.volume.SetMute(*muted, context)?,
                Cmd::Session(_, exe, _) | Cmd::SessionMute(_, exe, _) => {
                    // Controls belong to this endpoint and are retained only while
                    // the mixer is visible. A drag needs no new process enumeration.
                    let Some(controls) = &self.controls else { return Ok(()) };
                    let mut first = None;
                    for (v, _) in controls.iter().filter(|c| &c.1 == exe) {
                        match cmd {
                            Cmd::Session(_, _, value) if (0.0..=1.0).contains(value) => v.SetMasterVolume(*value, context)?,
                            Cmd::SessionMute(_, _, muted) => v.SetMute(*muted, context)?,
                            _ => return Ok(()),
                        }
                        first.get_or_insert(v);
                    }
                    if let (Some(v), Some(session)) = (first, sessions.iter_mut().find(|s| &s.exe == exe)) {
                        let volume = v.GetMasterVolume()?;
                        if !(0.0..=1.0).contains(&volume) {
                            self.controls = None;
                            return Ok(());
                        }
                        session.volume = volume;
                        session.muted = v.GetMute()?.as_bool();
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}

const MIXER_INTERVAL: Duration = Duration::from_millis(900);

/// Keep one worker per shell. With the mixer closed, it sleeps until the
/// next user gesture or Core Audio notification.
pub fn start(post: Post<Sound>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    let own = tx.clone();
    crate::util::thread("sound", move || unsafe {
        let Ok(e) = enumerator() else { return };
        let dirty = Arc::new(AtomicBool::new(true));
        let on_volume: IAudioEndpointVolumeCallback = Listener(own.clone(), dirty.clone()).into();
        let on_device: IMMNotificationClient = Listener(own, dirty.clone()).into();
        let _ = e.RegisterEndpointNotificationCallback(&on_device);
        let mut open = None;
        let mut sound = Sound::default();
        let mut due: Option<Instant> = None;
        let mut retry_devices = false;
        let mut next = Cmd::Refresh;
        let mut kept = None;
        loop {
            // Always acknowledge a user operation, including rejected stale
            // gestures and failed writes, to correct an optimistic slider.
            let mut publish = !matches!(next, Cmd::Refresh);
            if dirty.swap(false, AcqRel) || retry_devices {
                match devices(&e) {
                    Ok(list) => {
                        publish |= sound.devices != list;
                        sound.devices = list;
                        retry_devices = false;
                    }
                    Err(_) => retry_devices = true,
                }
            }
            match &next {
                Cmd::Device(id) => {
                    let _ = switch(&e, &sound.devices, id);
                }
                Cmd::Watch(watch) => due = watch.then(Instant::now),
                Cmd::Confirm if due.is_some() => due = Some(Instant::now()),
                _ => {}
            }
            // Read after switching, including when a policy call failed. Never
            // predict a device, volume or mute flag from the requested value.
            let mut levels = None;
            if let Some(endpoint) = Endpoint::current(&e, &on_volume, &mut open) {
                if endpoint.apply(&next, &mut sound.sessions).is_err() {
                    endpoint.controls = None;
                }
                levels = endpoint.levels();
                if levels.is_none() {
                    // A device can be reconnected with the same ID but a stale
                    // interface. Reopen for readback only, never replay a write.
                    open = None;
                    levels = Endpoint::current(&e, &on_volume, &mut open).and_then(|o| o.levels());
                }
            }
            if let (Some((volume, muted)), Some(endpoint)) = (levels, &mut open) {
                publish |= sound.device != endpoint.id || sound.volume != volume || sound.muted != muted;
                sound.device.clone_from(&endpoint.id);
                sound.volume = volume;
                sound.muted = muted;
                if let Some(deadline) = due {
                    if endpoint.controls.is_none() || Instant::now() >= deadline {
                        let (controls, updated) = mixer(&endpoint.device).unwrap_or_default();
                        publish |= sound.sessions != updated;
                        sound.sessions = updated;
                        endpoint.controls = Some(controls);
                        due = Some(Instant::now() + MIXER_INTERVAL);
                    }
                } else {
                    endpoint.controls = None;
                    sound.sessions.clear();
                }
            } else {
                publish |= !sound.device.is_empty();
                open = None;
                sound.device.clear();
                sound.sessions.clear();
                // No valid output. The empty ID disables all writes.
                sound.volume = 0.0;
                sound.muted = false;
                due = due.map(|_| Instant::now() + MIXER_INTERVAL);
            }
            if publish {
                post(sound.clone());
            }
            next = match kept.take() {
                Some(c) => c,
                None => match if let Some(at) = due { rx.recv_timeout(at.saturating_duration_since(Instant::now())) } else { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) } {
                    Ok(c) => c,
                    Err(RecvTimeoutError::Timeout) => Cmd::Refresh,
                    Err(_) => break,
                },
            };
            // Bound queue draining so a sustained burst cannot starve the mixer.
            for c in rx.try_iter().take(128) {
                kept = next.merge(c);
                if kept.is_some() {
                    break;
                }
            }
        }
        let _ = e.UnregisterEndpointNotificationCallback(&on_device);
    });
    tx
}
pub const BANDS: usize = 5;
static LISTENING: AtomicU32 = AtomicU32::new(0);

/// Listen to what is being played and report how loud each band is, about 30 times a second.
/// Only the loudness leaves this function; the sound itself is thrown away.
pub fn listen(post: Post<[f32; BANDS]>) {
    let me = LISTENING.fetch_add(1, Relaxed) + 1;
    crate::util::thread("levels", move || {
        while LISTENING.load(Relaxed) == me {
            // The output may change or vanish; start over with whatever is there.
            let _ = capture(me, &post);
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}
pub fn stop_listening() {
    LISTENING.fetch_add(1, Relaxed);
}

const N: usize = 1024;
fn capture(me: u32, post: &Post<[f32; BANDS]>) -> Result<()> {
    unsafe {
        let d = enumerator()?.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
        let c: IAudioClient = d.Activate(CLSCTX_ALL, None)?;
        let f = c.GetMixFormat()?;
        let (channels, rate, bits) = ((*f).nChannels as usize, (*f).nSamplesPerSec as f32, (*f).wBitsPerSample);
        let r = c.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 2_000_000, 0, f, None);
        CoTaskMemFree(Some(f as _));
        r?;
        // The shared mix is always 32-bit float.
        if bits != 32 || channels == 0 {
            return Ok(());
        }
        let cap: IAudioCaptureClient = c.GetService()?;
        c.Start()?;
        let mut ring = vec![0f32; N];
        let mut at = 0;
        let mut out = [0f32; BANDS];
        let mut quiet = 0;
        while LISTENING.load(Relaxed) == me {
            std::thread::sleep(Duration::from_millis(33));
            let mut any = false;
            while cap.GetNextPacketSize()? > 0 {
                let (mut p, mut n, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
                cap.GetBuffer(&mut p, &mut n, &mut flags, None, None)?;
                let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || p.is_null();
                for i in 0..n as usize {
                    let s = if silent { 0.0 } else { (0..channels).map(|k| *(p as *const f32).add(i * channels + k)).sum::<f32>() / channels as f32 };
                    ring[at] = s;
                    at = (at + 1) % N;
                }
                any |= n > 0 && !silent;
                cap.ReleaseBuffer(n)?;
            }
            let now = if any { bands(&ring, at, rate) } else { [0.0; BANDS] };
            for (o, n) in out.iter_mut().zip(now) {
                // Up at once, down gently.
                *o = if n > *o { *o + (n - *o) * 0.65 } else { *o * 0.80 + n * 0.20 };
            }
            quiet = if out.iter().all(|v| *v < 0.01) { quiet + 1 } else { 0 };
            if quiet < 4 {
                post(out);
            }
        }
        c.Stop()
    }
}

/// Loudness of five bands, 0–1, from the last `N` samples.
fn bands(ring: &[f32], at: usize, rate: f32) -> [f32; BANDS] {
    let mut re: Vec<f32> = (0..N).map(|i| ring[(at + i) % N] * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / N as f32).cos())).collect();
    let mut im = vec![0f32; N];
    fft(&mut re, &mut im);
    const EDGES: [f32; BANDS + 1] = [50.0, 160.0, 400.0, 1000.0, 3000.0, 10000.0];
    std::array::from_fn(|b| {
        let i = |hz: f32| ((hz * N as f32 / rate) as usize).clamp(1, N / 2 - 1);
        let (lo, hi) = (i(EDGES[b]), i(EDGES[b + 1]).max(i(EDGES[b]) + 1));
        let peak = (lo..hi).map(|k| re[k].hypot(im[k])).fold(0.0, f32::max) / (N as f32 / 4.0);
        // Music gets quieter towards the treble; lift it so that all bars dance.
        let db = 20.0 * (peak * (1.0 + b as f32 * 0.9)).max(1e-6).log10();
        ((db + 52.0) / 46.0).clamp(0.0, 1.0)
    })
}
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let (ws, wc) = (-std::f32::consts::TAU / len as f32).sin_cos();
        for s in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in s..s + len / 2 {
                let m = k + len / 2;
                let (tr, ti) = (re[m] * cr - im[m] * ci, re[m] * ci + im[m] * cr);
                (re[m], im[m]) = (re[k] - tr, im[k] - ti);
                re[k] += tr;
                im[k] += ti;
                (cr, ci) = (cr * wc - ci * ws, cr * ws + ci * wc);
            }
        }
        len <<= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn writes_stay_on_the_output_that_received_the_gesture() {
        for id in ["headset", ""] {
            for cmd in
                [Cmd::Volume(id.into(), 0.3), Cmd::Step(id.into(), 2), Cmd::Mute(id.into(), false), Cmd::Session(id.into(), "player".into(), 0.5), Cmd::SessionMute(id.into(), String::new(), true)]
            {
                assert!(!cmd.targets("speakers"));
                assert!(!cmd.targets(""));
                assert_eq!(cmd.targets("headset"), id == "headset");
            }
        }
        assert!(!Cmd::Device("headset".into()).targets("headset"));
    }

    #[test]
    fn release_readback_is_never_discarded_by_callback_coalescing() {
        let mut drag = Cmd::Volume("headphones".into(), 0.63);
        assert_eq!(drag.merge(Cmd::Confirm), Some(Cmd::Confirm));
        let mut confirm = Cmd::Confirm;
        assert_eq!(confirm.merge(Cmd::Refresh), None);
        assert_eq!(confirm, Cmd::Confirm);
        let mut callback = Cmd::Refresh;
        assert_eq!(callback.merge(Cmd::Confirm), None);
        assert_eq!(callback, Cmd::Confirm);
    }

    #[test]
    fn wheel_uses_real_levels_and_stops_at_both_ends() {
        assert_eq!(stepped(0.497, 2), Some(0.52));
        assert_eq!(stepped(0.01, -2), Some(0.0));
        assert_eq!(stepped(0.99, 2), Some(1.0));
        assert_eq!(stepped(0.51, 0), None);
        for invalid in [f32::NAN, f32::INFINITY, -0.1, 1.1] {
            assert_eq!(stepped(invalid, 2), None);
        }
    }

    #[test]
    fn adjacent_writes_merge_without_reordering_switches_mutes_or_apps() {
        let mut next = Cmd::Refresh;
        let drag = |id: &str, value| Cmd::Volume(id.into(), value);
        assert_eq!(next.merge(drag("a", 0.1)), None);
        assert_eq!(next.merge(Cmd::Refresh), None);
        assert_eq!(next.merge(drag("a", 0.3)), None);
        for barrier in [Cmd::Device("b".into()), drag("b", 0.4), Cmd::Mute("a".into(), true), Cmd::Watch(false)] {
            assert_eq!(next.merge(barrier.clone()), Some(barrier));
        }
        assert_eq!(next, drag("a", 0.3));
        let app = |id: &str, name: &str, value| Cmd::Session(id.into(), name.into(), value);
        let mut next = app("a", "music", 0.0);
        assert_eq!(next.merge(app("a", "music", 0.6)), None);
        assert!(next.merge(app("a", "chat", 0.2)).is_some());
        assert!(next.merge(app("b", "music", 0.2)).is_some());
        assert_eq!(next, app("a", "music", 0.6));
    }

    #[test]
    fn wheel_bursts_preserve_changes_of_direction_and_do_not_overflow() {
        let step = |n| Cmd::Step("a".into(), n);
        let mut next = step(2);
        assert_eq!(next.merge(step(2)), None);
        assert_eq!(next, step(4));
        assert_eq!(next.merge(step(-2)), Some(step(-2)));
        assert!(next.merge(Cmd::Step("b".into(), 2)).is_some());
        assert_eq!(next.merge(step(i32::MAX)), None);
        assert_eq!(next, step(i32::MAX));
    }

    #[test]
    fn topology_changes_survive_a_merged_refresh() {
        let (tx, rx) = channel();
        let dirty = Arc::new(AtomicBool::new(false));
        let listener = Listener(tx, dirty.clone());
        listener.invalidate_devices();
        listener.invalidate_devices();
        let mut next = Cmd::Step("a".into(), 2);
        assert_eq!(next.merge(rx.try_recv().unwrap()), None);
        assert!(rx.try_recv().is_err());
        assert!(dirty.swap(false, AcqRel));
        listener.invalidate_devices();
        assert_eq!(rx.try_recv().unwrap(), Cmd::Refresh);
    }

    #[test]
    fn a_tone_lights_up_its_band() {
        for (hz, band) in [(90.0, 0), (250.0, 1), (700.0, 2), (2000.0, 3), (6000.0, 4)] {
            let ring: Vec<f32> = (0..N).map(|i| (std::f32::consts::TAU * hz * i as f32 / 48000.0).sin() * 0.5).collect();
            let b = bands(&ring, 0, 48000.0);
            let top = (0..BANDS).max_by(|x, y| b[*x].total_cmp(&b[*y])).unwrap();
            assert_eq!(top, band, "{hz} Hz: {b:?}");
        }
        assert_eq!(bands(&vec![0.0; N], 0, 48000.0), [0.0; BANDS]);
    }
}
