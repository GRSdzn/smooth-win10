//! Battery, power modes and plans.
pub use crate::brightness::{Brightness, Reading, Screen};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Power::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
    pub plugged: bool,
    pub saver: bool,
    pub minutes: Option<u32>,
}
pub fn battery() -> Option<Battery> {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s).ok()? };
    // 128: no battery; 255: unknown.
    (s.BatteryFlag & 128 == 0 && s.BatteryFlag != 255 && s.BatteryLifePercent <= 100).then_some(Battery {
        percent: s.BatteryLifePercent,
        charging: s.BatteryFlag & 8 != 0,
        plugged: s.ACLineStatus == 1,
        saver: s.SystemStatusFlag == 1,
        minutes: (s.BatteryLifeTime != u32::MAX).then_some(s.BatteryLifeTime / 60),
    })
}

// The Windows 10 shell issues a temporary Battery Saver override. It never
// requires changing the charge threshold or switching the user's power plan.
// The publisher is undocumented. Limit it to the matching Windows 10 desktop ABI,
// and treat a successful post only as a request, never as a state change.
type PublishSaver = unsafe extern "system" fn(u64, *const GUID, *const u32, u32, *const core::ffi::c_void) -> i32;

fn saver_supported(major: u32, minor: u32, build: u32, product: u8) -> bool {
    cfg!(target_arch = "x86_64") && major == 10 && minor == 0 && (19041..=19045).contains(&build) && product == 1
}

fn saver_publisher() -> Option<PublishSaver> {
    use windows::Win32::System::SystemInformation::OSVERSIONINFOEXW;
    static PUBLISH: std::sync::OnceLock<Option<PublishSaver>> = std::sync::OnceLock::new();
    *PUBLISH.get_or_init(|| unsafe {
        // ntdll is loaded for the lifetime of every Windows process.
        let module = GetModuleHandleW(w!("ntdll.dll")).ok()?;
        let version: unsafe extern "system" fn(*mut OSVERSIONINFOEXW) -> i32 = std::mem::transmute(GetProcAddress(module, s!("RtlGetVersion"))?);
        let mut info = OSVERSIONINFOEXW { dwOSVersionInfoSize: size_of::<OSVERSIONINFOEXW>() as u32, ..Default::default() };
        if version(&mut info) != 0 || !saver_supported(info.dwMajorVersion, info.dwMinorVersion, info.dwBuildNumber, info.wProductType) {
            return None;
        }
        let publish: PublishSaver = std::mem::transmute(GetProcAddress(module, s!("RtlPublishWnfStateData"))?);
        Some(publish)
    })
}

pub fn saver_available() -> bool {
    saver_publisher().is_some()
}

fn saver_state(s: &SYSTEM_POWER_STATUS) -> Option<bool> {
    // Refuse unknown sources and transient AC/DC or battery changes.
    if s.ACLineStatus != 0 || s.BatteryFlag & (128 | 8) != 0 || s.BatteryLifePercent > 100 || s.SystemStatusFlag > 1 {
        return None;
    }
    Some(s.SystemStatusFlag == 1)
}

pub fn dc_saver_state() -> Option<bool> {
    let mut status = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut status).ok()? };
    saver_state(&status)
}

pub fn request_saver(on: bool) -> bool {
    const WNF_PO_ENERGY_SAVER_OVERRIDE: u64 = 0x41c6_013d_a3bc_3075;
    let Some(publish) = saver_publisher() else { return false };
    let Some(active) = dc_saver_state() else { return false };
    if active == on {
        return true;
    }
    let request: u32 = if on { 1 } else { 2 };
    let result = unsafe { publish(WNF_PO_ENERGY_SAVER_OVERRIDE, std::ptr::null(), &request, size_of::<u32>() as u32, std::ptr::null()) };
    result == 0
}

#[test]
fn saver_override_requires_an_explicit_dc_source_on_windows_10() {
    assert_eq!(saver_supported(10, 0, 19044, 1), cfg!(target_arch = "x86_64"));
    for (build, product) in [(18363, 1), (19044, 3), (22000, 1), (26100, 1)] {
        assert!(!saver_supported(10, 0, build, product));
    }
    let mut status = SYSTEM_POWER_STATUS { BatteryLifePercent: 17, ..Default::default() };
    assert_eq!(saver_state(&status), Some(false));
    status.SystemStatusFlag = 1;
    assert_eq!(saver_state(&status), Some(true));
    for (ac, flags, percent) in [(1, 0, 17), (255, 0, 17), (0, 8, 17), (0, 128, 17), (0, 255, 17), (0, 0, 255)] {
        let sample = SYSTEM_POWER_STATUS { ACLineStatus: ac, BatteryFlag: flags, BatteryLifePercent: percent, ..Default::default() };
        assert_eq!(saver_state(&sample), None);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Efficiency,
    Balanced,
    Performance,
}
const EFFICIENCY: GUID = GUID::from_u128(0x961cc777_2547_4f9d_8174_7d86181b8a7a);
const BETTER: GUID = GUID::from_u128(0x3af9b8d9_7c97_431d_ad78_34a8bfea439f);
const BEST: GUID = GUID::from_u128(0xded574b5_45a0_4f42_8737_46345c09c238);

fn powrprof(name: PCSTR) -> Option<unsafe extern "system" fn() -> isize> {
    static DLL: std::sync::OnceLock<Option<usize>> = std::sync::OnceLock::new();
    unsafe {
        // Keep one module reference for the process, including repeated battery events.
        let module = (*DLL.get_or_init(|| LoadLibraryExW(w!("powrprof.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok().map(|h| h.0 as usize)))?;
        GetProcAddress(HMODULE(module as _), name)
    }
}

fn overlay(name: PCSTR) -> Option<GUID> {
    unsafe {
        let f: unsafe extern "system" fn(*mut GUID) -> u32 = std::mem::transmute(powrprof(name)?);
        let mut g = GUID::zeroed();
        (f(&mut g) == 0).then_some(g)
    }
}

fn selection(g: GUID) -> Option<Mode> {
    match g {
        EFFICIENCY => Some(Mode::Efficiency),
        BEST => Some(Mode::Performance),
        x if x == GUID::zeroed() || x == BETTER => Some(Mode::Balanced),
        _ => None,
    }
}

/// Battery Saver is independent of the selected overlay. Windows can temporarily
/// report an effective overlay of zero while the user's selection is different.
pub fn mode() -> Option<Mode> {
    overlay(s!("PowerGetActualOverlayScheme")).or_else(|| overlay(s!("PowerGetEffectiveOverlayScheme"))).and_then(selection)
}
pub fn set_mode(m: Mode) -> bool {
    unsafe {
        let Some(f) = powrprof(s!("PowerSetActiveOverlayScheme")) else { return false };
        let f: unsafe extern "system" fn(GUID) -> u32 = std::mem::transmute(f);
        let scheme = match m {
            Mode::Efficiency => EFFICIENCY,
            Mode::Balanced => GUID::zeroed(),
            Mode::Performance => BEST,
        };
        f(scheme) == 0 || m == Mode::Balanced && f(BETTER) == 0
    }
}

#[test]
fn overlay_selection_distinguishes_saver_from_a_selected_power_mode() {
    assert_eq!(selection(EFFICIENCY), Some(Mode::Efficiency));
    assert_eq!(selection(GUID::zeroed()), Some(Mode::Balanced));
    assert_eq!(selection(BETTER), Some(Mode::Balanced));
    assert_eq!(selection(BEST), Some(Mode::Performance));
    assert_eq!(selection(GUID::from_u128(17)), None);
}

#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub id: u128,
    pub name: String,
    pub active: bool,
}
pub fn plans() -> Vec<Plan> {
    unsafe {
        let mut p = std::ptr::null_mut();
        let active = if PowerGetActiveScheme(None, &mut p).is_ok() && !p.is_null() {
            let g = *p;
            let _ = LocalFree(Some(HLOCAL(p as _)));
            g
        } else {
            GUID::zeroed()
        };
        let mut out = vec![];
        for i in 0.. {
            let (mut g, mut n) = (GUID::zeroed(), 16u32);
            if PowerEnumerate(None, None, None, ACCESS_SCHEME, i, Some(&mut g as *mut _ as _), &mut n).is_err() {
                break;
            }
            let (mut b, mut n) = ([0u16; 256], 512u32);
            if PowerReadFriendlyName(None, Some(&g), None, None, Some(b.as_mut_ptr() as _), &mut n).is_ok() {
                out.push(Plan { id: g.to_u128(), name: crate::util::text(&b), active: g == active });
            }
        }
        out
    }
}
pub fn set_plan(id: u128) -> bool {
    unsafe { PowerSetActiveScheme(None, Some(&GUID::from_u128(id))).is_ok() }
}
