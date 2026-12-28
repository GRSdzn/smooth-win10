//! What each piece of glass shows. Views only read the state; clicking returns an `Act`.
pub mod bar;
pub mod clips;
pub mod home;
pub mod menu;
pub mod quick;
mod quick_actions;
pub mod settings;
pub mod start;
pub mod switcher;
pub mod update;
pub mod welcome;
pub mod widgets;

use crate::state::*;
use crate::ui::{Ctx, Ui};
use smooth_compose::painter::Shared;

/// Most recent readings, right aligned, without moving or allocating samples.
fn chart_tail<const N: usize>(values: impl DoubleEndedIterator<Item = f32>) -> [f32; N] {
    let mut out = [0.; N];
    for (point, v) in out.iter_mut().rev().zip(values.rev()) {
        *point = v;
    }
    out
}

/// Parts of the state. A view is painted again only when one of its parts changed.
pub mod topic {
    pub const CLOCK: u32 = 1;
    pub const MEDIA: u32 = 1 << 1;
    pub const SOUND: u32 = 1 << 2;
    pub const NET: u32 = 1 << 3;
    pub const POWER: u32 = 1 << 4;
    pub const STATS: u32 = 1 << 5;
    pub const APPS: u32 = 1 << 6;
    pub const ICONS: u32 = 1 << 7;
    pub const NOTES: u32 = 1 << 8;
    pub const TRAY: u32 = 1 << 9;
    pub const WEATHER: u32 = 1 << 10;
    pub const AGENDA: u32 = 1 << 11;
    pub const LISTS: u32 = 1 << 12;
    pub const TIMER: u32 = 1 << 13;
    pub const SEARCH: u32 = 1 << 14;
    pub const LIMITS: u32 = 1 << 15;
    pub const GITHUB: u32 = 1 << 16;
    pub const SCREEN: u32 = 1 << 17;
    pub const WALL: u32 = 1 << 18;
    pub const EDIT: u32 = 1 << 19;
    pub const PRIVACY: u32 = 1 << 20;
    pub const PILL: u32 = 1 << 21;
    pub const VIEW: u32 = 1 << 22;
    pub const UPDATE: u32 = 1 << 23;
    pub const PLAYERS: u32 = 1 << 24;
    pub const LANGUAGE: u32 = 1 << 25;
    pub const POSITION: u32 = 1 << 26;
    pub const ALL: u32 = u32::MAX;
}

/// What a surface is called, for those who cannot see it.
pub fn title(st: &State, w: &What) -> String {
    use smooth_core::i18n::tr;
    match w {
        What::Player => tr("Media player").into(),
        What::Home => tr("Home").into(),
        What::Start => tr("Start").into(),
        What::Code => tr("Login code").into(),
        What::Clips => tr("Clipboard").into(),
        What::Shot => tr("Screenshot").into(),
        What::Update => tr("New version").into(),
        What::Quick(Quick::Tray) => tr("In the background").into(),
        What::Quick(Quick::Volume) => tr("Volume").into(),
        What::Quick(Quick::Sound) => tr("Sound").into(),
        What::Quick(_) => tr("Quick settings").into(),
        What::Weather => tr("Weather").into(),
        What::Windows(id) => st.app_name(id),
        What::Carried(w) => st.wins.iter().find(|x| x.hwnd == *w).map_or(String::new(), |x| x.title.clone()),
        What::Settings(_) => tr("Settings").into(),
        What::Welcome(_) => smooth_core::APP.into(),
        What::Switcher => tr("Switch windows").into(),
        What::Menu(Menu::Uninstall(id)) => menu::question(st, id),
        What::Menu(Menu::AppIndex) => tr("Jump to a letter").into(),
        What::Menu(Menu::Groups(_)) => tr("Pinned groups").into(),
        What::Menu(Menu::EditQuick(_) | Menu::MoreQuick(_)) => tr("Quick actions").into(),
        What::Menu(Menu::RemoveGroup(_)) => tr("Delete group").into(),
        What::Menu(_) => tr("Menu").into(),
        What::Tip(t) => t.clone(),
        What::Island(i) | What::Widget(i) => settings::island_name(*i).into(),
    }
}

pub fn topics(w: &What) -> u32 {
    use smooth_core::config::Island as I;
    use topic::*;
    match w {
        What::Island(I::Pill) => PILL | MEDIA | TIMER | NOTES | ICONS | AGENDA | CLOCK | SOUND | LISTS,
        What::Island(I::Status) => LANGUAGE | CLOCK | NET | SOUND | POWER | WEATHER | PRIVACY | TRAY | ICONS,
        What::Island(I::Tray) => TRAY | ICONS,
        What::Island(I::Apps) | What::Widget(I::Apps) => APPS | ICONS,
        What::Island(I::Memory | I::Cpu | I::Disk | I::Network) => STATS,
        What::Widget(I::Memory | I::Cpu | I::Disk | I::Network) => STATS | ICONS,
        What::Island(I::Ai) | What::Widget(I::Ai) => LIMITS | CLOCK,
        What::Island(I::Github) | What::Widget(I::Github) => GITHUB,
        What::Island(I::ScreenTime) | What::Widget(I::ScreenTime) => SCREEN | ICONS | VIEW,
        What::Island(I::Wallpaper) | What::Widget(I::Wallpaper) => WALL | ICONS,
        What::Widget(_) => VIEW,
        What::Player => MEDIA | POSITION | ICONS | VIEW,
        What::Home => SOUND | POWER | NET | MEDIA | POSITION | TIMER | NOTES | ICONS | AGENDA | CLOCK | LISTS | EDIT | VIEW | UPDATE,
        What::Start => SEARCH | ICONS | APPS | EDIT | VIEW,
        What::Code => PILL | VIEW,
        What::Clips => LISTS | ICONS | EDIT | VIEW | CLOCK,
        What::Shot => PILL | LISTS | ICONS | VIEW,
        What::Update => UPDATE | VIEW,
        What::Switcher => VIEW | ICONS | EDIT | APPS,
        What::Quick(Quick::Volume) => SOUND | VIEW,
        What::Quick(Quick::Sound) => SOUND | ICONS | VIEW,
        What::Quick(_) => SOUND | NET | POWER | TRAY | ICONS | VIEW | EDIT | TIMER,
        What::Weather => WEATHER,
        What::Windows(_) => APPS | ICONS | PLAYERS | MEDIA,
        What::Carried(_) => APPS | ICONS,
        What::Menu(Menu::AppIndex | Menu::App(_) | Menu::StartApp(_)) => VIEW | APPS,
        What::Menu(Menu::Notification(..)) => VIEW | NOTES,
        What::Menu(Menu::TrayIcon(_)) => VIEW | TRAY,
        What::Menu(Menu::MoreQuick(_)) => VIEW | SOUND | NET | POWER,
        What::Menu(_) => VIEW,
        What::Tip(_) => 0,
        What::Settings(Page::Alerts) => VIEW | EDIT | ICONS | UPDATE | NOTES | PILL | TIMER,
        What::Settings(Page::Search) => VIEW | EDIT | ICONS | UPDATE | APPS | LISTS,
        What::Settings(Page::Bar) => VIEW | EDIT | ICONS | UPDATE | APPS | STATS | CLOCK | NET | POWER | SOUND | MEDIA | PILL | WEATHER | GITHUB,
        What::Settings(_) | What::Welcome(_) => VIEW | EDIT | ICONS | UPDATE,
    }
}

/// What a surface is, in two parts: the panel around the list, and the list in it. The month
/// in Home is in neither: opening it only makes the panel taller, painted in place.
pub struct Key {
    shell: String,
    content: String,
}

/// How much of a surface a change replaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// The same list: paint in place.
    InPlace,
    /// The same panel, another list in it: the chrome stays, only the list cross-fades.
    Content,
    /// Another panel: the whole page cross-fades.
    Page,
}

pub fn change(old: &Key, new: &Key) -> Change {
    if old.shell != new.shell {
        Change::Page
    } else if old.content != new.content {
        Change::Content
    } else {
        Change::InPlace
    }
}

pub fn key(st: &State, monitor: isize, w: &What) -> Key {
    use smooth_core::config::Island as I;
    let (shell, content) = match w {
        What::Island(I::Pill) => (
            match st.pill(monitor) {
                Pill::Media => format!("m{}", st.track.as_ref().map_or("", |t| t.title.as_str())),
                Pill::Shot => format!("s{}", st.shot.map_or(0, |s| s.id)),
                Pill::Toast => st.toast.as_ref().map_or(String::new(), |t| format!("t{}:{}", t.note.id, t.note.revision)),
                p => format!("{p:?}"),
            },
            String::new(),
        ),
        What::Island(i) => (format!("{i:?}"), String::new()),
        What::Home => (format!("home{}", st.home_overview), format!("{:?}", st.tab)),
        What::Clips => ("clips".into(), format!("{:?}", st.sort)),
        // The grid and the search list have different scroll origins.
        What::Start if st.group_editor.is_some() => ("group-editor".into(), String::new()),
        What::Start => (format!("start{}", !start::searching(st)), st.cfg.bar.start_groups.iter().position(|g| st.start_group.as_ref() == Some(&g.name)).map_or_else(String::new, |i| i.to_string())),
        What::Update => (format!("update{:?}", std::mem::discriminant(&st.update.stage)), String::new()),
        What::Settings(p) => ("settings".into(), format!("{p:?}")),
        w => (format!("{w:?}"), String::new()),
    };
    Key { shell, content }
}

/// Size in units of the interface, before scaling.
pub fn size(st: &State, sh: &Shared, ctx: Ctx, w: &What) -> (f32, f32) {
    match w {
        What::Island(i) => bar::size(st, sh, ctx, *i),
        What::Player => (360.0_f32.min((ctx.w - 24.0).max(1.0)), 156.0),
        What::Home => home::size(st, ctx),
        What::Start => start::size(st, ctx),
        What::Code => bar::CODE_SIZE,
        What::Clips => clips::size(ctx),
        What::Shot => clips::shot_size(st),
        What::Update => update::size(st, sh, ctx),
        What::Switcher => switcher::size(st, ctx),
        What::Quick(q) => quick::size(st, ctx, *q),
        What::Widget(_) | What::Weather | What::Windows(_) => widgets::size(st, ctx, w),
        What::Carried(_) => widgets::PREVIEW,
        What::Menu(m) => menu::size(st, sh, ctx, m),
        What::Tip(t) => {
            let frame = 22. + if swatch(t).is_some() { 22. } else { 0. };
            let limit = (ctx.w - crate::layout::MARGIN * 2. - frame).clamp(1., 420.);
            let natural = sh.measure(t, 12.5, 400, None).0.ceil();
            let width = natural.min(limit);
            let height = if natural > limit || t.contains(['\n', '\r']) { (sh.measure(t, 12.5, 400, Some(width.max(1.))).1.ceil() + 14.).clamp(30., 88.) } else { 30. };
            (width + frame, height)
        }
        What::Settings(_) => (settings::W.min(ctx.w - 24.0), settings::H.min(ctx.h - 90.0)),
        What::Welcome(_) => welcome::SIZE,
    }
}

/// Whether one simply takes the place of the other, as colours under a moving pointer do.
pub fn flows(a: &What, b: &What) -> bool {
    matches!((a, b), (What::Tip(a), What::Tip(b)) if swatch(a).is_some() && swatch(b).is_some())
}
/// A tip that names a colour shows it too.
fn swatch(t: &str) -> Option<smooth_core::color::Color> {
    t.starts_with('#').then(|| smooth_core::color::Color::parse(t)).flatten()
}

/// Corner radius of the glass.
pub fn radius(w: &What, h: f32, bar: &smooth_core::config::Bar) -> f32 {
    match w {
        What::Island(_) => bar.radius(h),
        What::Menu(_) => 18.0,
        What::Carried(_) | What::Windows(_) => 16.0,
        What::Tip(_) => 10.0,
        What::Quick(Quick::Volume) => 18.0,
        What::Quick(Quick::Tray) | What::Home | What::Player => 16.0,
        What::Widget(_) | What::Weather => 20.0,
        _ => 28.0,
    }
}

pub fn draw(ui: &mut Ui, w: &What) {
    match w {
        What::Island(i) => bar::draw(ui, *i),
        What::Player => home::player(ui),
        What::Home => home::draw(ui),
        What::Start => start::draw(ui),
        What::Code => bar::code(ui),
        What::Clips => clips::draw(ui),
        What::Shot => clips::shot(ui),
        What::Update => update::draw(ui),
        What::Switcher => switcher::draw(ui),
        What::Quick(q) => quick::draw(ui, *q),
        What::Widget(_) | What::Weather | What::Windows(_) | What::Carried(_) => widgets::draw(ui, w),
        What::Menu(m) => menu::draw(ui, m),
        What::Tip(t) => {
            let mut a = ui.p.area().inset(10.0, 0.0);
            if let Some(c) = swatch(t) {
                ui.p.fill(a.cut_left(16.0).center(16.0, 16.0), 5.0, c);
                a.cut_left(6.0);
            }
            // A taller slot alone does not turn a single line into a paragraph.
            if t.contains(['\n', '\r']) || ui.p.measure(t, 12.5, 400) > a.w {
                ui.p.centered_lines(t, a.inset(0., 6.), 12.5, 400, ui.c.text);
            } else {
                ui.p.centered_label(t, a, 12.5, 400, ui.c.text);
            }
        }
        What::Settings(p) => settings::draw(ui, *p),
        What::Welcome(n) => welcome::draw(ui, *n),
    }
}

/// Adjacent strips share their geometry with the first strip. Keep all
/// controls in reading order, including those outside the visible viewport.
pub(crate) fn body_pixels(ui: &mut Ui, w: &What) -> bool {
    match w {
        What::Start => start::grid(ui, true),
        What::Settings(p) => settings::strip(ui, *p, true),
        What::Home if !ui.st.home_overview => home::messages(ui, true),
        What::Windows(id) => widgets::window_rows(ui, id, true),
        What::Widget(smooth_core::config::Island::Apps) => widgets::app_rows(ui, true),
        _ => return false,
    }
    true
}

/// The scrolled part, if `draw` declared one. The area is as wide as the window onto it.
pub fn body(ui: &mut Ui, w: &What) {
    match w {
        What::Home => home::body(ui),
        What::Menu(m) => menu::body(ui, m),
        What::Start => start::body(ui),
        What::Clips => clips::body(ui),
        What::Quick(q) => quick::body(ui, *q),
        What::Settings(p) => settings::body(ui, *p),
        What::Update => update::body(ui),
        What::Widget(_) | What::Weather | What::Windows(_) => widgets::body(ui, w),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn charts_pad_the_left_edge_and_keep_the_latest_samples() {
        assert_eq!(chart_tail::<3>(std::iter::empty()), [0., 0., 0.]);
        assert_eq!(chart_tail::<3>([1., 2.].into_iter()), [0., 1., 2.]);
        assert_eq!(chart_tail::<2>([1., 2., 3., 4.].into_iter()), [3., 4.]);
    }

    #[test]
    fn only_the_list_changes_under_the_same_chrome() {
        let look = smooth_platform::util::SystemLook::preview(true);
        let mut st = State::new(Default::default(), look);
        let home = key(&st, st.main, &What::Home);
        st.tab = Tab::Todo;
        let todo = key(&st, st.main, &What::Home);
        assert_eq!(change(&home, &todo), Change::Content);
        st.month = true;
        assert_eq!(change(&todo, &key(&st, st.main, &What::Home)), Change::InPlace);
        assert_eq!(change(&key(&st, st.main, &What::Settings(Page::General)), &key(&st, st.main, &What::Settings(Page::Look))), Change::Content);
        let clips = key(&st, st.main, &What::Clips);
        st.sort = smooth_core::stash::Sort::Pictures;
        assert_eq!(change(&clips, &key(&st, st.main, &What::Clips)), Change::Content);
        assert_eq!(change(&key(&st, st.main, &What::Quick(Quick::Main)), &key(&st, st.main, &What::Quick(Quick::Wifi))), Change::Page);
        assert_eq!(change(&key(&st, st.main, &What::Welcome(0)), &key(&st, st.main, &What::Welcome(1))), Change::Page);
        assert_eq!(change(&home, &key(&st, st.main, &What::Settings(Page::General))), Change::Page);
    }
}
