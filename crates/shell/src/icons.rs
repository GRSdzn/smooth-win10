//! Where pictures come from. A key is an app id, a path, or one of these prefixes.
use smooth_platform::image::Pixels;
use smooth_platform::{apps, image};
use std::sync::atomic::{AtomicI32, Ordering::Relaxed};

/// Pixels of an app icon; depends on how fine the screens are.
pub static SIZE: AtomicI32 = AtomicI32::new(64);

/// Pictures that came with notifications.
pub const FACE: &str = "face:";

/// Pictures to look at closely: only a few of them are kept.
pub const BIG: &str = "big:";

fn visible(icon: &Pixels) -> bool {
    icon.bgra.as_chunks::<4>().0.iter().any(|p| p[3] > 12)
}

/// Slow; runs on a worker thread.
pub fn load(key: &str) -> Option<Pixels> {
    if let Some(p) = key.strip_prefix("preview:") {
        return apps::preview(p, 256);
    }
    if let Some(p) = key.strip_prefix(BIG) {
        return image::load(p, crate::jobs::BIG).ok().or_else(|| apps::preview(p, 256));
    }
    if let Some(p) = key.strip_prefix("wall:") {
        return image::load(p, 280).ok();
    }
    if let Some(p) = key.strip_prefix(FACE) {
        return image::load(p, 128).ok();
    }
    if key.starts_with("tray:") || key.is_empty() {
        return None;
    }
    let ext = std::path::Path::new(key).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    // An icon chosen by the user.
    if key.contains(":\\") && ["png", "jpg", "jpeg", "ico", "webp", "bmp"].contains(&ext.as_str()) {
        return image::load(key, 96).ok();
    }
    let icon = apps::icon(key, SIZE.load(Relaxed)).filter(visible).or_else(|| apps::sender_icon(key).filter(visible));
    icon.filter(|p| !key.eq_ignore_ascii_case(apps::LEGACY_EDGE) || p.bgra.as_chunks::<4>().0.iter().any(|b| b[3] > 50 && b[0].abs_diff(b[2]) > 25))
}

#[test]
fn pin_label_beats_helper_executable_name() {
    let mut st = crate::state::State::new(Default::default(), smooth_platform::util::system_look());
    let id = r"D:\Example\helper.exe";
    st.shortcuts.push(smooth_core::tasks::Shortcut { file: r"D:\Pins\Video Call.lnk".into(), program: id.into(), ..Default::default() });
    assert_eq!(st.app_name(id), "Video Call");
    assert_eq!(st.app_name(r"D:\Example\other.exe"), "other");
}

#[test]
fn invisible_pixels_are_not_an_icon() {
    let mut pixels = Pixels { w: 1, h: 1, bgra: vec![180, 90, 30, 0] };
    assert!(!visible(&pixels));
    pixels.bgra[3] = 255;
    assert!(visible(&pixels));
}

#[test]
fn a_shortcut_can_supply_an_unresolved_app_icon() {
    let mut st = crate::state::State::new(Default::default(), smooth_platform::util::system_look());
    let path = r"D:\Example\pin.lnk";
    st.shortcuts.push(smooth_core::tasks::Shortcut { id: "app".into(), file: path.into(), ..Default::default() });
    assert!(st.app_icon("app").is_none());
    assert_eq!(st.wanted.borrow().len(), 1);
    st.wanted.borrow_mut().clear();
    st.icons.borrow_mut().insert("app".into(), None);
    assert!(st.app_icon("app").is_none());
    assert!(st.wanted.borrow().contains(path));
    st.wanted.borrow_mut().clear();
    st.icons.borrow_mut().insert(path.into(), Some(smooth_compose::Bitmap::new(1, 1, vec![255; 4])));
    assert!(st.app_icon("app").is_some());
    assert!(st.wanted.borrow().is_empty());
}

#[test]
#[ignore = "read-only check of the local desktop"]
fn desktop_sources() {
    use smooth_core::tasks;
    use smooth_platform as os;
    use windows::core::w;
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        for h in os::taskbar::explorer_bars() {
            if let Ok(area) = FindWindowExW(Some(h), None, w!("TrayNotifyWnd"), None) {
                if let Ok(button) = FindWindowExW(Some(area), None, w!("Button"), None) {
                    eprintln!("Windows tray arrow id={} visible={}", GetDlgCtrlID(button), IsWindowVisible(button).as_bool());
                }
            }
        }
    }
    let links = os::apps::taskbar_pins();
    let installed = os::apps::installed();
    let list: Vec<_> = installed.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
    let ids = tasks::mend(&links.iter().map(|s| s.id.clone()).collect::<Vec<_>>(), &links, &list);
    if links.iter().any(|s| s.id.eq_ignore_ascii_case(tasks::EXPLORER)) {
        assert!(ids.iter().any(|s| s == tasks::EXPLORER));
        assert!(installed.iter().any(|a| a.id == tasks::EXPLORER && !a.name.is_empty()));
    }
    let wins = os::wins::Lister::default().list();
    let mapped: Vec<_> = wins
        .iter()
        .map(|w| {
            let id = tasks::own_shortcut(&w.aumid, &links, &list).map(str::to_string).or_else(|| tasks::match_app(&w.aumid, &w.exe, &list).map(|i| installed[i].id.clone())).unwrap_or_else(|| {
                if w.exe.is_empty() {
                    w.aumid.clone()
                } else {
                    w.exe.clone()
                }
            });
            (w.hwnd, id)
        })
        .collect();
    let mut st = crate::state::State::new(Default::default(), os::util::system_look());
    st.apps = installed;
    st.shortcuts = links;
    st.owner = mapped.iter().cloned().collect();
    st.wins = wins;
    st.tasks = tasks::arrange(&mut vec![], &ids, &mapped, &[]);
    for m in os::util::monitors() {
        eprintln!("width {} scale {}", m.w, m.scale);
    }
    let mut missing = 0;
    for _ in 0..3 {
        missing = st.tasks.iter().filter(|t| st.app_icon(&t.id).is_none()).count();
        let wanted = st.wanted.borrow_mut().drain().collect::<Vec<_>>();
        eprintln!("{} buttons, {} pending, {} missing", st.tasks.len(), wanted.len(), missing);
        for id in wanted {
            let b = load(&id).map(|p| smooth_compose::Bitmap::new(p.w, p.h, p.bgra));
            st.icons.borrow_mut().insert(id, b);
        }
    }
    assert_eq!(missing, 0);
}
