//! Connection, Wi-Fi networks, Bluetooth.
use crate::Post;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Devices::Bluetooth::*;
use windows::Devices::Enumeration::*;
use windows::Devices::Radios::*;
use windows::Networking::Connectivity::*;
use windows::Win32::Foundation::*;
use windows::Win32::NetworkManagement::WiFi::*;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Wifi {
    pub ssid: String,
    /// 0–100.
    pub signal: u32,
    pub secure: bool,
    pub known: bool,
    /// Use the Windows dialog for ambiguous or non-personal networks.
    pub unsupported: bool,
    pub connected: bool,
    /// What Windows calls it; not always the name of the network.
    pub profile: String,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Bluetooth {
    pub name: String,
    pub connected: bool,
    pub battery: Option<u8>,
}
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Net {
    pub online: bool,
    /// Name of the connection; the network's name on Wi-Fi.
    pub name: String,
    pub wireless: bool,
    /// 0–4.
    pub bars: u8,
    /// `None`: this computer has no such radio.
    pub wifi: Option<bool>,
    pub bluetooth: Option<bool>,
    pub networks: Vec<Wifi>,
    /// Windows wants the location permission before it lists networks.
    pub blocked: bool,
    /// The network that could not be joined last time.
    pub failed: Option<String>,
    pub devices: Vec<Bluetooth>,
    pub issue: Option<Issue>,
    pub switching: Option<Device>,
    pub joining: Option<String>,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Device {
    Wifi,
    Bluetooth,
}

impl Device {
    fn kind(self) -> RadioKind {
        match self {
            Self::Wifi => RadioKind::WiFi,
            Self::Bluetooth => RadioKind::Bluetooth,
        }
    }
}

/// A saved profile and a new connection must never be substituted for
/// each other if the scan changes while a menu is open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Join {
    Saved { profile: String, secure: bool },
    Open,
    Protected,
}

impl Wifi {
    pub fn join(&self) -> Option<Join> {
        if self.unsupported || self.ssid.is_empty() || self.ssid.contains(char::is_control) {
            return None;
        }
        if self.known {
            return (!self.profile.is_empty()).then(|| Join::Saved { profile: self.profile.clone(), secure: self.secure });
        }
        Some(if self.secure { Join::Protected } else { Join::Open })
    }

    fn merge(&mut self, other: Wifi) {
        self.signal = self.signal.max(other.signal);
        self.unsupported |= other.unsupported || self.secure != other.secure || (self.known && other.known && self.profile != other.profile);
        self.secure |= other.secure;
        if !self.known && other.known {
            self.profile = other.profile;
        }
        self.known |= other.known;
        self.connected |= other.connected;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Issue {
    Radio(Device),
    CannotSave,
    Disconnect,
}

// Neither Clone nor Debug: a connection request may hold a passphrase.
pub enum Cmd {
    Refresh,
    Scan(Device),
    ReadWifi,
    ReadVpn(Box<dyn FnOnce(crate::vpn::List) + Send>),
    Power(Device, bool, Box<dyn FnOnce() -> bool + Send>),
    Connect { ssid: String, method: Join, password: Option<String>, remember: bool },
    Disconnect(String),
}

pub type Mail = Arc<Sender<Cmd>>;

/// Request permission in the context of the explicit click. The worker
/// waits for the result, so the shell keeps processing input.
pub fn request(tx: &Mail, device: Device, on: bool) -> bool {
    let access = Radio::RequestAccessAsync();
    tx.send(Cmd::Power(device, on, Box::new(move || access.and_then(|a| a.join()).is_ok_and(|s| s == RadioAccessStatus::Allowed)))).is_ok()
}

fn radios() -> Vec<Radio> {
    Radio::GetRadiosAsync().and_then(|op| op.join()).map(|r| r.into_iter().collect()).unwrap_or_default()
}

fn find_radio(list: &[Radio], device: Device) -> Option<&Radio> {
    list.iter().find(|r| r.Kind().is_ok_and(|kind| kind == device.kind()))
}

fn power(device: Device, on: bool) -> bool {
    find_radio(&radios(), device).is_some_and(|r| {
        let wanted = if on { RadioState::On } else { RadioState::Off };
        r.State().ok() == Some(wanted) || r.SetStateAsync(wanted).and_then(|a| a.join()).is_ok_and(|s| s == RadioAccessStatus::Allowed)
    })
}

fn status(n: &mut Net) {
    (n.online, n.name, n.wireless, n.bars) = (false, String::new(), false, 0);
    let Ok(p) = NetworkInformation::GetInternetConnectionProfile() else { return };
    n.online = p.GetNetworkConnectivityLevel().is_ok_and(|l| l == NetworkConnectivityLevel::InternetAccess);
    n.wireless = p.IsWlanConnectionProfile().unwrap_or(false);
    n.name = p.ProfileName().map(|s| s.to_string()).unwrap_or_default();
    n.bars = p.GetSignalBars().and_then(|b| b.Value()).unwrap_or(4).min(4);
}

struct Wlan {
    handle: HANDLE,
    interface: GUID,
}
impl Wlan {
    fn open() -> Option<Wlan> {
        unsafe {
            let (mut v, mut h) = (0, HANDLE::default());
            if WlanOpenHandle(2, None, &mut v, &mut h) != 0 {
                return None;
            }
            let mut l = std::ptr::null_mut();
            let mut w = Wlan { handle: h, interface: GUID::zeroed() };
            if WlanEnumInterfaces(h, None, &mut l) != 0 || l.is_null() {
                return None;
            }
            let found = (*l).dwNumberOfItems > 0;
            if found {
                w.interface = (*l).InterfaceInfo[0].InterfaceGuid;
            }
            WlanFreeMemory(l as _);
            found.then_some(w)
        }
    }
    fn list(&self) -> std::result::Result<Vec<Wifi>, u32> {
        unsafe {
            let mut l = std::ptr::null_mut();
            let r = WlanGetAvailableNetworkList(self.handle, &self.interface, 0, None, &mut l);
            if r != 0 || l.is_null() {
                return Err(r);
            }
            let mut out: Vec<Wifi> = vec![];
            for n in std::slice::from_raw_parts((*l).Network.as_ptr(), (*l).dwNumberOfItems as usize) {
                let s = &n.dot11Ssid;
                let ssid = String::from_utf8_lossy(&s.ucSSID[..(s.uSSIDLength as usize).min(32)]).into_owned();
                if ssid.is_empty() {
                    continue;
                }
                let w = Wifi {
                    ssid,
                    signal: n.wlanSignalQuality,
                    secure: n.bSecurityEnabled.as_bool(),
                    known: n.dwFlags & 2 != 0,
                    unsupported: std::str::from_utf8(&s.ucSSID[..(s.uSSIDLength as usize).min(32)]).is_err()
                        || (n.dwFlags & 2 == 0
                            && if n.bSecurityEnabled.as_bool() {
                                n.dot11DefaultAuthAlgorithm != DOT11_AUTH_ALGO_RSNA_PSK || n.dot11DefaultCipherAlgorithm != DOT11_CIPHER_ALGO_CCMP
                            } else {
                                n.dot11DefaultAuthAlgorithm != DOT11_AUTH_ALGO_80211_OPEN
                            }),
                    connected: n.dwFlags & 1 != 0,
                    profile: crate::util::text(&n.strProfileName),
                };
                match out.iter_mut().find(|o| o.ssid == w.ssid) {
                    Some(o) => o.merge(w),
                    None => out.push(w),
                }
            }
            WlanFreeMemory(l as _);
            out.sort_by_key(|w| (!w.connected, !w.known, std::cmp::Reverse(w.signal)));
            Ok(out)
        }
    }
    fn connect(&self, ssid: &str, method: &Join, password: Option<&str>, remember: bool) -> bool {
        let Ok(networks) = self.list() else {
            return false;
        };
        let Some(row) = networks.iter().find(|row| row.ssid == ssid) else {
            return false;
        };
        if row.connected || !valid_join(row, method, password) {
            return false;
        }
        let (mode, data) = match method {
            Join::Saved { profile, .. } => (wlan_connection_mode_profile, HSTRING::from(profile.as_str())),
            Join::Open | Join::Protected => (wlan_connection_mode_temporary_profile, HSTRING::from(profile(ssid, password.unwrap_or_default(), remember))),
        };
        let c = WLAN_CONNECTION_PARAMETERS { wlanConnectionMode: mode, strProfile: PCWSTR(data.as_ptr()), dot11BssType: dot11_BSS_type_infrastructure, ..Default::default() };
        unsafe { WlanConnect(self.handle, &self.interface, &c, None) == 0 }
    }

    fn current(&self) -> Option<WLAN_CONNECTION_ATTRIBUTES> {
        unsafe {
            let (mut size, mut ptr) = (0, std::ptr::null_mut());
            if WlanQueryInterface(self.handle, &self.interface, wlan_intf_opcode_current_connection, None, &mut size, &mut ptr, None) != 0 || ptr.is_null() {
                return None;
            }
            let attrs = (size as usize >= std::mem::size_of::<WLAN_CONNECTION_ATTRIBUTES>()).then(|| ptr.cast::<WLAN_CONNECTION_ATTRIBUTES>().read_unaligned());
            WlanFreeMemory(ptr);
            attrs.filter(|a| a.isState == wlan_interface_state_connected)
        }
    }

    fn disconnect(&self, ssid: &str) -> bool {
        self.current().is_some_and(|a| same_network(&a, ssid)) && unsafe { WlanDisconnect(self.handle, &self.interface, None) == 0 }
    }

    fn remember(&self, attempt: &Attempt) -> bool {
        // Only a verified temporary connection on this same adapter. If a
        // profile appeared meanwhile Windows must keep that profile intact.
        self.current().is_some_and(|a| attempt.can_save(self.interface, &a))
            && unsafe { WlanSaveTemporaryProfile(self.handle, &self.interface, &HSTRING::from(attempt.ssid.as_str()), None, WLAN_PROFILE_USER, false, None) == 0 }
    }
}

// The WLAN profile schema distinguishes passphrases from raw network keys.
// Validate the exact input both before dispatch and on the worker.
pub fn password_ok(value: &str) -> bool {
    match value.len() {
        8..=63 => value.bytes().all(|b| (32..=126).contains(&b)),
        64 => value.bytes().all(|b| b.is_ascii_hexdigit()),
        _ => false,
    }
}

fn valid_join(row: &Wifi, method: &Join, password: Option<&str>) -> bool {
    row.join().as_ref() == Some(method)
        && match method {
            Join::Protected => password.is_some_and(password_ok),
            _ => password.is_none(),
        }
}

fn same_network(a: &WLAN_CONNECTION_ATTRIBUTES, ssid: &str) -> bool {
    let n = &a.wlanAssociationAttributes.dot11Ssid;
    !ssid.is_empty() && n.ucSSID.get(..n.uSSIDLength as usize) == Some(ssid.as_bytes())
}

struct Attempt {
    ssid: String,
    method: Join,
    interface: GUID,
    remember: bool,
    next: Instant,
    end: Instant,
}

impl Attempt {
    fn connected(&self, interface: GUID, a: &WLAN_CONNECTION_ATTRIBUTES) -> bool {
        if self.interface != interface || a.isState != wlan_interface_state_connected || !same_network(a, &self.ssid) {
            return false;
        }
        let secured = a.wlanSecurityAttributes.bSecurityEnabled.as_bool();
        match &self.method {
            Join::Saved { profile, secure } => a.wlanConnectionMode == wlan_connection_mode_profile && secured == *secure && crate::util::text(&a.strProfileName) == *profile,
            Join::Open => !secured && a.wlanConnectionMode == wlan_connection_mode_temporary_profile,
            Join::Protected => secured && a.wlanConnectionMode == wlan_connection_mode_temporary_profile && a.wlanSecurityAttributes.dot11AuthAlgorithm == DOT11_AUTH_ALGO_RSNA_PSK,
        }
    }

    fn can_save(&self, interface: GUID, a: &WLAN_CONNECTION_ATTRIBUTES) -> bool {
        self.remember && self.method == Join::Protected && self.connected(interface, a)
    }
}

impl Drop for Wlan {
    fn drop(&mut self) {
        unsafe {
            WlanCloseHandle(self.handle, None);
        }
    }
}
fn profile(ssid: &str, password: &str, remember: bool) -> String {
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
    let security = if password.is_empty() {
        "<authEncryption><authentication>open</authentication><encryption>none</encryption><useOneX>false</useOneX></authEncryption>".to_string()
    } else {
        let key_type = if password.len() == 64 { "networkKey" } else { "passPhrase" };
        format!("<authEncryption><authentication>WPA2PSK</authentication><encryption>AES</encryption><useOneX>false</useOneX></authEncryption><sharedKey><keyType>{key_type}</keyType><protected>false</protected><keyMaterial>{}</keyMaterial></sharedKey>", esc(password))
    };
    // Anybody can put up an open network with the same name, so those are never joined unasked.
    let mode = if password.is_empty() || !remember { "manual" } else { "auto" };
    let s = esc(ssid);
    format!("<?xml version=\"1.0\"?><WLANProfile xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v1\"><name>{s}</name><SSIDConfig><SSID><name>{s}</name></SSID></SSIDConfig><connectionType>ESS</connectionType><connectionMode>{mode}</connectionMode><MSM><security>{security}</security></MSM></WLANProfile>")
}

fn paired() -> Vec<Bluetooth> {
    const CONNECTED: &HSTRING = h!("System.Devices.Aep.IsConnected");
    const BATTERY: &HSTRING = h!("{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2");
    let ask = |selector: Result<HSTRING>| -> Result<Vec<Bluetooth>> {
        let props: windows_collections::IIterable<HSTRING> = vec![CONNECTED.clone()].into();
        let all = DeviceInformation::FindAllAsyncAqsFilterAndAdditionalProperties(&selector?, &props)?.join()?;
        Ok(all
            .into_iter()
            .filter_map(|d| {
                let on = d.Properties().ok()?.Lookup(CONNECTED).ok().and_then(|v| v.cast::<windows::Foundation::IReference<bool>>().ok()?.Value().ok()).unwrap_or(false);
                Some(Bluetooth { name: d.Name().ok()?.to_string(), connected: on, battery: None })
            })
            .collect())
    };
    let mut out = ask(BluetoothDevice::GetDeviceSelectorFromPairingState(true)).unwrap_or_default();
    for d in ask(BluetoothLEDevice::GetDeviceSelectorFromPairingState(true)).unwrap_or_default() {
        match out.iter_mut().find(|o| o.name == d.name) {
            Some(o) => o.connected |= d.connected,
            None => out.push(d),
        }
    }
    // Battery levels hang on a driver-level device with a similar name.
    if out.iter().any(|d| d.connected) {
        let levels = || -> Result<Vec<(String, u8)>> {
            let props: windows_collections::IIterable<HSTRING> = vec![BATTERY.clone()].into();
            let all = DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(h!("System.Devices.DeviceInstanceId:~<\"BTH\""), &props, DeviceInformationKind::Device)?.join()?;
            Ok(all
                .into_iter()
                .filter_map(|d| {
                    let v = d.Properties().ok()?.Lookup(BATTERY).ok()?.cast::<windows::Foundation::IReference<u8>>().ok()?.Value().ok()?;
                    Some((d.Name().ok()?.to_string(), v))
                })
                .collect())
        };
        for (name, v) in levels().unwrap_or_default() {
            if let Some(d) = out.iter_mut().find(|d| d.connected && name.starts_with(&d.name)) {
                d.battery = Some(v.min(100));
            }
        }
    }
    out.retain(|d| !d.name.is_empty());
    out.sort_by_key(|d| (!d.connected, d.name.to_lowercase()));
    out
}

#[derive(Default)]
struct Worker {
    net: Net,
    joining: Option<Attempt>,
    switching: Option<(Device, bool, Instant)>,
}

impl Worker {
    fn next(&self) -> Option<Instant> {
        self.joining.as_ref().map(|j| j.next).into_iter().chain(self.switching.map(|x| x.2)).min()
    }

    fn set_join(&mut self, next: Option<Attempt>) {
        self.net.joining = next.as_ref().map(|j| j.ssid.clone());
        self.joining = next;
    }

    fn read_wifi(&mut self, scan: bool) {
        if self.net.wifi == Some(false) {
            return;
        }
        let Some(w) = Wlan::open() else {
            self.net.networks.clear();
            return;
        };
        if scan {
            unsafe { WlanScan(w.handle, &w.interface, None, None, None) };
        }
        match w.list() {
            Ok(l) => (self.net.networks, self.net.blocked) = (l, false),
            Err(e) => {
                self.net.networks.clear();
                self.net.blocked = e == ERROR_ACCESS_DENIED.0;
            }
        }
    }

    fn refresh(&mut self, now: Instant) {
        status(&mut self.net);
        let list = radios();
        let on = |device| find_radio(&list, device)?.State().ok().map(|s| s == RadioState::On);
        let old = (self.net.wifi, self.net.bluetooth);
        (self.net.wifi, self.net.bluetooth) = (on(Device::Wifi), on(Device::Bluetooth));
        if self.net.wifi == Some(false) {
            self.net.networks.clear();
            self.net.blocked = false;
            self.net.failed = None;
            self.set_join(None);
        }
        if self.net.bluetooth != Some(true) {
            self.net.devices.clear();
        }
        if matches!(self.net.issue, Some(Issue::Radio(Device::Wifi))) && old.0 != self.net.wifi || matches!(self.net.issue, Some(Issue::Radio(Device::Bluetooth))) && old.1 != self.net.bluetooth {
            self.net.issue = None;
        }
        self.observe_power(now);
    }

    fn observe_power(&mut self, now: Instant) {
        if let Some((device, target, deadline)) = self.switching {
            let state = match device {
                Device::Wifi => self.net.wifi,
                Device::Bluetooth => self.net.bluetooth,
            };
            if state == Some(target) || now >= deadline {
                self.switching = None;
                self.net.switching = None;
                self.net.issue = (state != Some(target)).then_some(Issue::Radio(device));
            }
        }
    }

    fn check(&mut self, now: Instant) {
        let Some(join) = self.joining.as_mut() else {
            return;
        };
        if join.next > now {
            return;
        }
        let wlan = Wlan::open();
        let connected = wlan.as_ref().is_some_and(|w| w.current().is_some_and(|a| join.connected(w.interface, &a)));
        if !connected && now < join.end {
            join.next = (now + Duration::from_secs(1)).min(join.end);
            return;
        }
        if connected {
            if join.remember && !wlan.is_some_and(|w| w.remember(join)) {
                self.net.issue = Some(Issue::CannotSave);
            }
        } else {
            // A timeout says nothing about credentials. Never remove a profile.
            self.net.failed = Some(join.ssid.clone());
        }
        self.set_join(None);
        self.read_wifi(false);
        status(&mut self.net);
    }

    fn connect(&mut self, ssid: String, method: Join, password: Option<String>, remember: bool) {
        if self.joining.is_some() {
            return;
        }
        self.net.failed = None;
        self.net.issue = None;
        let remember = remember && method == Join::Protected;
        if let Some(w) = Wlan::open().filter(|w| w.connect(&ssid, &method, password.as_deref(), remember)) {
            let now = Instant::now();
            self.set_join(Some(Attempt { ssid, method, interface: w.interface, remember, next: now + Duration::from_millis(700), end: now + Duration::from_secs(16) }));
        } else {
            self.net.failed = Some(ssid);
            self.read_wifi(false);
        }
    }

    fn scan(&mut self, device: Device) {
        match device {
            Device::Wifi => self.read_wifi(true),
            Device::Bluetooth => self.net.devices = if self.net.bluetooth == Some(true) { paired() } else { vec![] },
        }
    }
}

pub fn start(post: Post<Net>) -> Mail {
    let (tx, rx) = channel();
    let tx = Arc::new(tx);
    let send = Arc::downgrade(&tx);
    crate::util::thread("network", move || {
        // Listeners hold weak senders, so the worker and the registrations
        // live exactly as long as the panel. Coalesce bursts from one switch.
        let queued = Arc::new(AtomicBool::new(false));
        let refresh = {
            let queued = queued.clone();
            move || {
                if let Some(sender) = send.upgrade() {
                    if !queued.swap(true, Ordering::Relaxed) {
                        let _ = sender.send(Cmd::Refresh);
                    }
                }
            }
        };
        let request = refresh.clone();
        let token = NetworkInformation::NetworkStatusChanged(&NetworkStatusChangedEventHandler::new(move |_| {
            request();
            Ok(())
        }))
        .ok();
        let mut listeners = vec![];
        for r in radios() {
            if !matches!(r.Kind(), Ok(RadioKind::WiFi | RadioKind::Bluetooth)) {
                continue;
            }
            let request = refresh.clone();
            if let Ok(key) = r.StateChanged(&windows::Foundation::TypedEventHandler::new(move |_, _| {
                request();
                Ok(())
            })) {
                listeners.push((r, key));
            }
        }
        let mut worker = Worker::default();
        let mut last = None;
        let mut command = Some(Cmd::Refresh);
        loop {
            let mut force = false;
            match command {
                Some(Cmd::Refresh) => {
                    queued.store(false, Ordering::Relaxed);
                    worker.refresh(Instant::now());
                }
                Some(Cmd::Scan(device)) => worker.scan(device),
                Some(Cmd::ReadWifi) => worker.read_wifi(false),
                Some(Cmd::ReadVpn(reply)) => reply(crate::vpn::read()),
                Some(Cmd::Power(device, on, allowed)) => {
                    if worker.switching.is_none() {
                        worker.net.issue = None;
                        worker.net.switching = Some(device);
                        post(worker.net.clone());
                        if allowed() && power(device, on) {
                            worker.switching = Some((device, on, Instant::now() + Duration::from_secs(4)));
                            worker.refresh(Instant::now());
                        } else {
                            worker.net.switching = None;
                            worker.net.issue = Some(Issue::Radio(device));
                        }
                        force = true;
                    }
                }
                Some(Cmd::Connect { ssid, method, password, remember }) => worker.connect(ssid, method, password, remember),
                Some(Cmd::Disconnect(ssid)) => {
                    if worker.net.joining.as_ref() == Some(&ssid) {
                        worker.set_join(None);
                    }
                    let ok = Wlan::open().is_some_and(|w| w.disconnect(&ssid));
                    worker.net.issue = (!ok).then_some(Issue::Disconnect);
                    worker.read_wifi(false);
                }
                None => {}
            }
            let now = Instant::now();
            if worker.switching.is_some_and(|x| now >= x.2) {
                worker.refresh(now);
            }
            worker.check(now);
            if force || last.as_ref() != Some(&worker.net) {
                last = Some(worker.net.clone());
                post(worker.net.clone());
            }
            command = if let Some(at) = worker.next() {
                match rx.recv_timeout(at.saturating_duration_since(Instant::now())) {
                    Ok(c) => Some(c),
                    Err(RecvTimeoutError::Disconnected) => break,
                    Err(RecvTimeoutError::Timeout) => None,
                }
            } else {
                let Ok(c) = rx.recv() else {
                    break;
                };
                Some(c)
            };
        }
        if let Some(key) = token {
            let _ = NetworkInformation::RemoveNetworkStatusChanged(key);
        }
        for (r, key) in listeners {
            let _ = r.RemoveStateChanged(key);
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    #[test]
    fn temporary_profile_respects_the_windows_key_type_and_preserves_spaces() {
        for s in ["", "1234567", "1234567\t", "abcdeюёf", &"G".repeat(64), &"1".repeat(65)] {
            assert!(!super::password_ok(s));
        }
        for s in [" ascii! ", "a&b <c> ", &"~".repeat(63), &"A1f0".repeat(16)] {
            assert!(super::password_ok(s));
        }
        let phrase = super::profile("network", "a&b <c> ", false);
        assert!(phrase.contains("<keyType>passPhrase</keyType>"));
        assert!(phrase.contains("<keyMaterial>a&amp;b &lt;c&gt; </keyMaterial>"));
        assert!(super::profile("network", &"A1f0".repeat(16), false).contains("<keyType>networkKey</keyType>"));
    }

    #[test]
    fn stale_selections_never_switch_between_open_saved_and_protected_networks() {
        use super::*;
        let open = Wifi { ssid: "test".into(), ..Default::default() };
        let secured = Wifi { secure: true, ..open.clone() };
        let saved = Wifi { known: true, profile: "different name".into(), ..secured.clone() };
        let methods = [open.join().unwrap(), secured.join().unwrap(), saved.join().unwrap()];
        for (i, w) in [&open, &secured, &saved].into_iter().enumerate() {
            for (j, m) in methods.iter().enumerate() {
                assert_eq!(valid_join(w, m, (j == 1).then_some("sample input")), i == j);
            }
        }
        assert!(!valid_join(&secured, &Join::Protected, Some("")));
        assert!(!valid_join(&secured, &Join::Protected, None));
        let mut mixed = open;
        mixed.merge(secured);
        assert!(mixed.join().is_none());
    }

    #[test]
    fn only_a_confirmed_temporary_connection_on_the_right_adapter_can_be_saved() {
        use super::*;
        let now = Instant::now();
        let interface = GUID::from_u128(42);
        let mut attempt = Attempt { ssid: "TEST".into(), interface, method: Join::Protected, remember: false, next: now, end: now };
        let mut current = WLAN_CONNECTION_ATTRIBUTES { isState: wlan_interface_state_connected, wlanConnectionMode: wlan_connection_mode_temporary_profile, ..Default::default() };
        current.wlanAssociationAttributes.dot11Ssid.uSSIDLength = 4;
        current.wlanAssociationAttributes.dot11Ssid.ucSSID[..4].copy_from_slice(b"TEST");
        current.wlanSecurityAttributes.bSecurityEnabled = true.into();
        current.wlanSecurityAttributes.dot11AuthAlgorithm = DOT11_AUTH_ALGO_RSNA_PSK;
        assert!(!attempt.can_save(interface, &current));
        attempt.remember = true;
        assert!(attempt.can_save(interface, &current));
        assert!(!attempt.can_save(GUID::zeroed(), &current));
        current.wlanConnectionMode = wlan_connection_mode_profile;
        assert!(!attempt.can_save(interface, &current));
        current.wlanConnectionMode = wlan_connection_mode_temporary_profile;
        current.wlanAssociationAttributes.dot11Ssid.ucSSID[0] = b'Z';
        assert!(!attempt.can_save(interface, &current));
        current.wlanAssociationAttributes.dot11Ssid.uSSIDLength = u32::MAX;
        assert!(!attempt.can_save(interface, &current));
    }

    #[test]
    fn a_power_request_is_not_a_state_change() {
        use super::*;
        let now = Instant::now();
        for device in [Device::Wifi, Device::Bluetooth] {
            let mut worker = Worker::default();
            worker.net.wifi = Some(false);
            worker.net.bluetooth = Some(false);
            worker.net.switching = Some(device);
            let end = now + Duration::from_secs(4);
            worker.switching = Some((device, true, end));
            worker.observe_power(now);
            assert_eq!(worker.next(), Some(end));
            assert_eq!(worker.net.switching, Some(device));
            worker.observe_power(end);
            assert_eq!(worker.net.issue, Some(Issue::Radio(device)));
            assert_eq!(worker.next(), None);
            assert_eq!(worker.net.wifi, Some(false));
            assert_eq!(worker.net.bluetooth, Some(false));
            worker.switching = Some((device, false, end));
            worker.observe_power(now);
            assert_eq!(worker.net.issue, None);
            assert_eq!(worker.next(), None);
        }
    }

    #[test]
    fn names_cannot_break_the_profile() {
        let p = super::profile("a<b>&\"c", "p&<w", true);
        assert!(p.contains("<name>a&lt;b&gt;&amp;&quot;c</name>") && p.contains("<keyMaterial>p&amp;&lt;w</keyMaterial>"));
        let open = super::profile("open", "", false);
        assert!(!open.contains("sharedKey") && open.contains(">manual<") && p.contains(">auto<"));
    }
}
