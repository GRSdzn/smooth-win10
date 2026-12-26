//! Windows 10 preview. Keep Explorer and the portable build independent.
use smooth_core::config::{Agents, Config, Island};

pub fn checking() -> bool {
    static CHECKING: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CHECKING.get_or_init(|| std::env::args_os().nth(1).is_some_and(|v| v == "--check-graphics" || v == "--smoke-test"))
}

/// Ask Explorer to open its own Windows 10 notification overflow. No tray
/// ownership, mouse synthesis or persistent shell preferences are involved.
pub fn open_tray() -> bool {
    use windows::core::w;
    use windows::Win32::Foundation::*;
    use windows::Win32::UI::WindowsAndMessaging::*;
    for h in smooth_platform::taskbar::explorer_bars() {
        unsafe {
            let Ok(area) = FindWindowExW(Some(h), None, w!("TrayNotifyWnd"), None) else { continue };
            let Ok(button) = FindWindowExW(Some(area), None, w!("Button"), None) else { continue };
            let mut explorer = 0;
            let mut owner = 0;
            GetWindowThreadProcessId(h, Some(&mut explorer));
            GetWindowThreadProcessId(button, Some(&mut owner));
            // Windows 10's hidden-icons button. Fail closed on other tray layouts.
            if explorer != 0 && explorer == owner && GetDlgCtrlID(button) == 1502 && IsWindowVisible(button).as_bool() {
                return PostMessageW(Some(button), BM_CLICK, WPARAM(0), LPARAM(0)).is_ok();
            }
        }
    }
    false
}

pub fn settings(c: &mut Config) {
    // Reapply after every UI edit as well as when loading an existing config.
    if crate::replacement::active() {
        c.bar.edge = smooth_core::config::Edge::Bottom;
        c.bar.hide = smooth_core::config::Hide::Never;
    }
    c.general.replace_taskbar = false;
    c.general.win_key = false;
    c.general.alt_tab = false;
    c.general.media_keys = false;
    c.general.clips_key = false;
    c.general.updates = false;
    c.general.welcomed = true;
    c.bar.reserve_space = false;
    if !smooth_platform::util::win11() && c.look.glass == smooth_core::config::Glass::Live {
        c.look.glass = smooth_core::config::Glass::Wallpaper;
    }
    c.bar.order.retain(|i| !matches!(*i, Island::Ai | Island::Tray | Island::ScreenTime));
    // Migrate only the exact old preset. Keep user-selected widgets and pinned apps.
    if c.bar.order == [Island::Disk, Island::Memory, Island::Cpu, Island::Status, Island::Pill, Island::Apps] {
        c.bar.order = smooth_core::config::Bar::default().order;
        c.bar.floating_panels = true;
        c.bar.magnify = false;
    }
    c.feeds.clipboard = false;
    c.home.notifications = false;
    c.home.stash = false;
    c.alerts.codes = false;
    c.alerts.shots = false;
    c.alerts.agents = Agents::Off;
    c.ai.t3 = false;
    c.ai.codex = false;
    c.search.files = false;
    c.search.recent = false;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migrate_only_the_previous_preset() {
        use Island::*;
        let mut c = Config::default();
        c.bar.order = vec![Disk, Memory, Cpu, Status, Pill, Apps];
        c.bar.pins = Some(vec!["keep".into()]);
        settings(&mut c);
        assert_eq!(c.bar.order, [Cpu, Pill, Apps, Status]);
        c.bar.order.push(Memory);
        settings(&mut c);
        assert!(c.bar.order.contains(&Memory));
        assert_eq!(c.bar.pins.unwrap(), ["keep"]);
    }

    #[test]
    fn preview_cannot_take_over_or_replace_itself() {
        let mut c = Config::default();
        for _ in 0..2 {
            c.general.replace_taskbar = true;
            c.general.updates = true;
            c.feeds.clipboard = true;
            settings(&mut c);
            assert!(!c.general.replace_taskbar && !c.general.updates && !c.feeds.clipboard);
            assert!(!c.general.win_key && !c.general.alt_tab && !c.bar.reserve_space);
            assert!(!c.bar.order.contains(&Island::Ai));
            assert!(!c.home.stash && !c.home.notifications);
        }
    }
}
