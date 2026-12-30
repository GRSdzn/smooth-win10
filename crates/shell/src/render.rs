//! Draws any view into a file, without touching the screen: `smooth --render home out.png`.
//! Used to look at the interface while working on it, and for the pictures in the docs.
use crate::state::*;
use crate::ui::*;
use crate::{layout, views};
use smooth_compose::{gfx::Raster, Bitmap, Painter};
use smooth_core::agents::{Agent, Phase};
use smooth_core::color::{rgb, Color, Palette};
use smooth_core::config::{Agents, Config, Island};
use smooth_core::date::Date;
use smooth_core::edit::TextBox;
use smooth_core::feeds::{Sky, Town, Weather};
use smooth_core::i18n::tr;
use smooth_core::ics::Event;
use smooth_core::release::{Note, Release, Version};
use smooth_core::removal::{Entry, Remove};
use smooth_core::stash::{Picture, Sort, StashKind};
use smooth_core::store::{OwnEvent, Todo};
use smooth_core::tasks::Task;
use smooth_core::usage::{Plan, Window};
use smooth_core::{rect, Rect};
use smooth_platform as os;
use smooth_platform::image::Pixels;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::Win32::System::WinRT::*;

/// Feed this opt-in check the current user's Get-StartApps IDs, one per line.
/// Never write the catalogue or open any of its entries.
#[test]
#[ignore = "Needs the current user's Start menu and Get-StartApps IDs on stdin"]
fn start_catalogue() -> Result<()> {
    use std::collections::HashSet;
    let expected: HashSet<_> = std::io::stdin().lines().map_while(|r| r.ok()).map(|s| s.trim().trim_start_matches('\u{feff}').to_lowercase()).filter(|s| !s.is_empty()).collect();
    assert!(!expected.is_empty());
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
    }
    let gfx = Raster::software()?;
    let ctx = Ctx { strip: None, apps: 0, monitor: 1, w: 1706.0, h: 1066.0 };
    let mut st = demo(true, None, None);
    st.cfg.bar.start_pins = Some(Vec::new());
    st.cfg.search.all_apps = true;
    st.cfg.search.recent = false;
    st.apps = os::apps::installed();
    let (w, h) = views::start::size(&st, ctx);
    let mut body = None;
    gfx.offscreen(w.ceil() as u32, h.ceil() as u32, 1.0, |p| {
        let mut ui = Ui::new(p, &st, ctx);
        views::start::draw(&mut ui);
        body = ui.out.body;
    })?;
    let (r, height) = body.expect("Start grid");
    let mut targets = HashSet::new();
    let mut images = HashSet::new();
    let tile = crate::surface::START_TILE;
    let strips = (height / tile).ceil() as usize;
    let before = Instant::now();
    for i in 0..strips {
        gfx.offscreen((r.w * 1.5).ceil() as u32, (tile * 1.5).ceil() as u32, 1.5, |p| {
            p.inner(rect(0.0, -(i as f32) * tile, r.w, height), |p| {
                let mut ui = Ui::new(p, &st, ctx);
                views::start::grid(&mut ui, i != 0);
                for spot in &ui.out.spots {
                    if let Act::Launch(id) = &spot.act {
                        assert!(spot.r.y >= 0.0 && spot.r.bottom() <= height);
                        targets.insert(id.to_lowercase());
                    }
                }
                images.extend(ui.out.start_icons.into_iter().map(|tile| tile.id.to_lowercase()));
            });
        })?;
    }
    let missing = expected.difference(&targets).count();
    eprintln!("Windows={} targets={} drawn={} missing={} strips={} elapsed={:?}", expected.len(), targets.len(), images.len(), missing, strips, before.elapsed());
    assert_eq!(missing, 0);
    assert_eq!(targets.symmetric_difference(&images).count(), 0);
    Ok(())
}
/// An ordinary shortcut with no jump list must keep the same bounds
/// and hit targets while the asynchronous shell query completes.
#[test]
#[ignore = "Software-only Start and bar context menus; process-wide language"]
fn empty_jump_menu() -> Result<()> {
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
    }
    let gfx = Raster::software()?;
    let mut cases = 0;
    for lang in [smooth_core::config::Lang::Ru, smooth_core::config::Lang::En, smooth_core::config::Lang::Pl] {
        crate::app::select_language(lang, false);
        let mut st = demo(true, None, None);
        for menu in [Menu::StartApp("Notes".into()), Menu::App("Notes".into())] {
            let what = What::Menu(menu);
            for (w, h, scale) in [(320., 440., 1.), (768., 512., 1.25), (1706., 1066., 1.5), (1920., 1080., 2.)] {
                let mut ctx = Ctx { strip: None, apps: 0, monitor: 1, w, h };
                layout::islands(&st, &gfx.shared, &mut ctx, None);
                let frame = |st: &State| -> Result<_> {
                    let r = layout::at(st, ctx, w - 20., h - 20., views::size(st, &gfx.shared, ctx, &what));
                    let mut out = Out::default();
                    gfx.offscreen((r.w * scale).ceil() as u32, (r.h * scale).ceil() as u32, scale, |p| {
                        let mut ui = Ui::new(p, st, ctx);
                        views::draw(&mut ui, &what);
                        out = ui.out;
                    })?;
                    Ok((r, out.spots.into_iter().map(|spot| (spot.label, spot.r)).collect::<Vec<_>>(), out.body))
                };
                st.jumps = None;
                let standard = frame(&st)?;
                let request = Arc::new(os::jump::Request::new("Notes", "", r"D:\Example\Notes.exe").unwrap());
                st.jumps = Some(JumpList { id: "Notes".into(), request: request.clone(), rows: vec![], loading: true });
                assert_eq!(frame(&st)?, standard);
                assert!(st.jumps.as_mut().unwrap().accept(&Arc::downgrade(&request), vec![]));
                assert_eq!(frame(&st)?, standard);
                cases += 1;
            }
        }
    }
    eprintln!("Stable shortcut menus: {cases}");
    Ok(())
}

/// No shell activation or desktop capture. Check the clickable areas after
/// the same shrinking and positioning rules used in the live popover.
#[test]
#[ignore = "Software-only popover and menu matrix; process-wide language"]
fn popover_matrix() -> Result<()> {
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
    }
    let gfx = Raster::software()?;
    let mut count = 0;
    let mut targets = 0;
    let mut failures = std::collections::BTreeMap::<String, String>::new();
    for lang in [smooth_core::config::Lang::Ru, smooth_core::config::Lang::En, smooth_core::config::Lang::Pl] {
        crate::app::select_language(lang, false);
        for name in [
            "start",
            "start-group",
            "start-drag",
            "start-reorder",
            "start-group-edit",
            "start-group-duplicate",
            "menu-groups",
            "menu-assign",
            "menu-group-remove",
            "search",
            "search-list",
            "quick",
            "volume",
            "volume-muted",
            "volume-long",
            "volume-off",
            "mixer",
            "mixer-empty",
            "sound",
            "overflow",
            "overflow-drag",
            "menu-tray-icon",
            "menu-tray-bluetooth",
            "power",
            "power-ac",
            "saver",
            "wifi",
            "wifi-vpn",
            "wifi-vpn-off",
            "wifi-vpn-busy",
            "wifi-vpn-many",
            "wifi-valid",
            "wifi-short",
            "wifi-joining",
            "wifi-denied",
            "bluetooth-pending",
            "bluetooth",
            "notes",
            "notes-denied",
            "notes-unavailable",
            "notes-swipe",
            "hub-list",
            "hub-many",
            "hub-clearing",
            "hub-custom",
            "hub-full",
            "hub-system",
            "hub-empty-actions",
            "menu-action",
            "menu-add-action",
            "menu-more-actions",
            "overview",
            "overview-timer",
            "player",
            "windows",
            "windows-icons",
            "windows-list",
            "switcher",
            "switcher-many",
            "switcher-filter",
            "switcher-icons",
            "switcher-list",
            "media-preview",
            "menu",
            "menu-start",
            "menu-index",
            "menu-note",
            "menu-widget",
            "menu-status",
            "menu-blocks",
            "menu-replace",
            "menu-options",
            "menu-no-status",
            "menu-no-apps",
            "menu-projects",
            "menu-sites",
            "menu-uninstall",
            "confirm-session",
            "confirm-end",
            "tip-long",
            "widget-memory",
            "widget-disk",
            "drives-many",
            "drives-missing",
            "widget-cpu",
            "widget-network",
            "widget-wallpaper",
            "widget-github",
            "widget-apps",
            "weather",
        ] {
            let mut st = demo(lang != smooth_core::config::Lang::Pl, None, None);
            let Some(items) = pick(&mut st, name) else { panic!("missing {name}") };
            if name == "menu-widget" {
                for i in smooth_core::config::Bar::WIDGETS {
                    st.cfg.bar.show_module(i, true);
                }
            }
            for w in items {
                for (width, height, scale) in [(320., 440., 1.), (480., 600., 1.25), (570., 640., 1.5), (768., 512., 1.75), (1706., 1066., 2.), (640., 440., 2.5), (720., 1024., 3.)] {
                    let mut ctx = Ctx { strip: None, apps: 0, monitor: 1, w: width, h: height };
                    layout::islands(&st, &gfx.shared, &mut ctx, None);
                    let size = views::size(&st, &gfx.shared, ctx, &w);
                    let r = if matches!(w, What::Menu(_)) { layout::at(&st, ctx, ctx.w - 20., ctx.h - 20., size) } else { layout::popover(&st, ctx, None, size) };
                    count += 1;
                    if r.x < 0. || r.y < 0. || r.right() > ctx.w + 0.5 || r.bottom() > ctx.h + 0.5 || r.w <= 0. || r.h <= 0. {
                        failures.entry(format!("{name}/bounds")).or_insert_with(|| format!("{lang:?} {width} {r:?}"));
                        continue;
                    }
                    let mut out = Out::default();
                    gfx.offscreen((r.w * scale).ceil() as u32, (r.h * scale).ceil() as u32, scale, |p| {
                        let mut ui = Ui::new(p, &st, ctx);
                        views::draw(&mut ui, &w);
                        out = ui.out;
                    })?;
                    let mut inspect = |out: &Out, ww: f32, hh: f32, section: &str| {
                        let rows = crate::surface::Rows::for_spots(&out.spots);
                        for (n, item) in out.spots.iter().enumerate() {
                            let q = item.r;
                            targets += 1;
                            for (x, y) in [(q.x, q.y), (q.cx(), q.cy()), (q.right(), q.cy()), (q.cx(), q.bottom())] {
                                let expected = out.spots.iter().rposition(|s| s.r.contains(x, y));
                                assert_eq!(rows.hit(&out.spots, x, y), expected, "{name} {section} #{n}");
                            }
                            if q.w <= 0. || q.h <= 0. || !q.x.is_finite() || !q.y.is_finite() || q.x < -0.5 || q.y < -0.5 || q.right() > ww + 0.5 || q.bottom() > hh + 0.5 {
                                failures.entry(format!("{name}/{section}")).or_insert_with(|| format!("{lang:?} {width} #{n} {q:?} outside {ww}x{hh}"));
                            }
                            if let Some(other) = out.spots.iter().skip(n + 1).find(|b| b.r.contains(q.cx(), q.cy())) {
                                failures.entry(format!("{name}/{section} centered")).or_insert_with(|| format!("{lang:?} {width} #{n} {q:?} covered by {:?}", other.r));
                            }
                        }
                    };
                    inspect(&out, r.w, r.h, "head");
                    if width > 1000. && name.starts_with("menu-no-") {
                        assert_eq!(out.spots.iter().any(|s| matches!(s.act, Act::Open(What::Start))), name == "menu-no-apps");
                        assert_eq!(out.spots.iter().any(|s| matches!(s.act, Act::Win10Tray)), name == "menu-no-status");
                        assert_eq!(out.spots.iter().any(|s| matches!(s.act, Act::Open(What::Quick(Quick::Volume)))), name == "menu-no-status");
                        assert_eq!(out.spots.iter().any(|s| matches!(s.act, Act::Open(What::Home))), name == "menu-no-status");
                    }
                    if st.cfg.bar.window_preview != smooth_core::config::WindowPreview::Live {
                        assert!(out.thumbs.is_empty(), "{name}");
                    }
                    if matches!(w, What::Switcher) {
                        let entries: Vec<_> = out.spots.iter().filter_map(|s| if let Act::Window(t) = s.act { Some(t) } else { None }).collect();
                        assert!(entries.len() <= 12 && entries.contains(&st.switch[st.switch_index]), "{name} {width}");
                        assert!(out.thumbs.len() <= entries.len());
                    }
                    if name.starts_with("hub-") {
                        assert_eq!(out.spots.iter().any(|s| matches!(s.act, Act::ClearNotifications)), name != "hub-clearing");
                        assert!(out.spots.iter().any(|s| matches!(s.act, Act::QuickEditor)));
                        let placed = out
                            .spots
                            .iter()
                            .filter_map(|s| match s.alt {
                                Act::Open(What::Menu(Menu::EditQuick(Some(tile)))) => Some(tile),
                                _ => None,
                            })
                            .collect::<Vec<_>>();
                        let all = st.cfg.home.quick_actions.items();
                        assert!(all.starts_with(&placed));
                        let overflow = out.spots.iter().find_map(|s| match s.act {
                            Act::Open(What::Menu(Menu::MoreQuick(n))) => Some(n),
                            _ => None,
                        });
                        assert_eq!(overflow, (placed.len() < all.len()).then_some(placed.len()));
                        if name == "hub-many" {
                            let clear = out.spots.iter().find(|s| matches!(s.act, Act::ClearNotifications)).unwrap();
                            assert!(clear.label.contains("175"));
                        }
                    }
                    if matches!(name, "menu-action" | "menu-add-action") {
                        assert!(out.spots.iter().all(|s| matches!(s.act, Act::EditQuick(_) | Act::Open(What::Menu(Menu::ReplaceQuick(_))) | Act::QuickEditor)));
                    }
                    if name.starts_with("start-group-") {
                        assert!(out.body.is_none());
                        assert_eq!(out.spots.iter().any(|s| matches!(s.act, Act::Group(crate::start_groups::Action::Save))), name == "start-group-edit");
                        assert!(out.spots.iter().all(|s| matches!(s.act, Act::Group(_) | Act::Field(Field::GroupName))));
                    }
                    if let Some((a, total)) = out.body {
                        if a.w <= 0. || a.h <= 0. || a.x < -0.5 || a.y < -0.5 || a.bottom() > r.h + 0.5 || a.right() > r.w + 0.5 {
                            failures.entry(format!("{name}/body")).or_insert_with(|| format!("{lang:?} {width} bad viewport {a:?} in {r:?}"));
                            continue;
                        }
                        let mut content = Out::default();
                        gfx.offscreen((a.w * scale).ceil() as u32, (a.h * scale).ceil() as u32, scale, |p| {
                            p.inner(rect(0., 0., a.w, total), |p| {
                                let mut ui = Ui::new(p, &st, ctx);
                                views::body(&mut ui, &w);
                                preview_start_drop(&mut ui);
                                content = ui.out;
                            });
                        })?;
                        inspect(&content, a.w, total, "list");
                        if matches!(name, "menu-action" | "menu-add-action") {
                            assert!(content.spots.iter().all(|s| matches!(s.act, Act::EditQuick(_) | Act::Open(What::Menu(Menu::ReplaceQuick(_))) | Act::QuickEditor)));
                        }
                        if name.starts_with("wifi-vpn") {
                            let count = content.spots.iter().filter(|s| matches!(s.act, Act::Vpn(_))).count();
                            assert_eq!(count, if name == "wifi-vpn-busy" { 0 } else { st.vpn.items.len() });
                            assert!(out.spots.iter().any(|s| matches!(&s.act,Act::Url(url) if url=="ms-settings:network-vpn")));
                            if name == "wifi-vpn-off" {
                                assert!(!content.spots.iter().any(|s| matches!(s.act, Act::Connect(..) | Act::Disconnect(_))));
                            }
                            if name == "wifi-vpn-many" {
                                assert!(total > a.h * 2.);
                            }
                        }
                        if matches!(name, "overflow" | "overflow-drag") {
                            assert!(content.spots.iter().any(|s| matches!(s.act, Act::Background(_))));
                            assert!(content.spots.iter().all(|s| s.drag.is_some() && !matches!(s.act, Act::Promoted(_) | Act::PinBackground(_))));
                            assert!((r.h - a.h - 16.).abs() < 1.);
                        }
                        if matches!(name, "wifi" | "wifi-valid" | "wifi-short") {
                            let form = content.reveal_to.expect("password form");
                            assert!(form.bottom() <= total && form.h <= a.h);
                            assert_eq!(content.spots.iter().any(|s| matches!(s.act, Act::Submit(Field::WifiPassword))), name == "wifi-valid");
                            assert!(content.spots.iter().any(|s| matches!(s.act, Act::RememberWifi) && !s.label.is_empty()));
                            for spot in &content.spots {
                                assert!(!spot.label.contains("example data") && !spot.detail.contains("example data"));
                            }
                        }
                        if matches!(name, "start-drag" | "start-reorder") {
                            let shown = views::start::visible_pins(&st);
                            assert_eq!(shown.len(), 4);
                            assert_eq!(content.spots.iter().filter_map(|s| s.drag.as_ref()).collect::<Vec<_>>(), shown.iter().collect::<Vec<_>>());
                            let cols = views::start::columns(&st, a.w);
                            assert_eq!(views::start::pin_rows(&st, cols), usize::div_ceil(if name == "start-drag" { 5 } else { 4 }, cols));
                        }
                        if name == "start-group" {
                            let shown = views::start::visible_pins(&st);
                            assert_eq!(shown.len(), 3);
                            assert_eq!(content.spots.iter().filter_map(|s| s.drag.as_ref()).collect::<Vec<_>>(), shown.iter().collect::<Vec<_>>());
                            assert!(content.spots.first().is_some_and(|s| s.r.y == 3.0));
                        }
                    }
                }
            }
        }
    }
    eprintln!("popover matrix frames={count} targets={targets} issues={}", failures.len());
    for (name, reason) in &failures {
        eprintln!("{name} {reason}");
    }
    assert!(failures.is_empty());
    Ok(())
}

/// Whole-window checks use CPU bitmaps only. They are opt-in since the i18n
/// selection is process-wide. Run in a separate test process.
#[test]
#[ignore = "Software settings layout and search, isolated language selection"]
fn settings_matrix() -> Result<()> {
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
    }
    let gfx = Raster::software()?;
    let mut failures = Vec::new();
    let mut screens = 0;
    let mut targets = 0;
    for lang in [smooth_core::config::Lang::Ru, smooth_core::config::Lang::Pl, smooth_core::config::Lang::En] {
        crate::app::select_language(lang, false);
        let mut st = demo(true, None, None);
        st.code = None;
        st.cfg.feeds.calendars = vec!["https://private-test.invalid/secret.ics".into()];
        st.cfg.general.name = "private-test".into();
        st.cfg.look.personal = Some(st.cfg.look.skin());
        for slot in smooth_core::style::Slot::ALL {
            st.cfg.profiles.insert(slot, smooth_core::style::Style::capture(&st.cfg));
        }
        st.profile_prompt = Some((smooth_core::style::Slot::A, false));
        st.cfg.bar.hidden_apps = vec!["private-test".into()];
        st.cfg.bar.show_module(Island::Disk, true);
        st.cfg.bar.order.swap(0, 1);
        for (width, height, scale) in [(320.0, 440.0, 1.0), (480.0, 600.0, 1.25), (570.0, 640.0, 1.5), (768.0, 512.0, 1.75), (1280.0, 720.0, 2.0), (640.0, 440.0, 2.5), (720.0, 1024.0, 3.0)] {
            let ctx = Ctx { strip: None, apps: 0, monitor: 1, w: width, h: height };
            let mut preview = false;
            let mut quick_preview = false;
            st.probe.last = Some(crate::diagnostics::Report::preview());
            use crate::login::Status;
            st.login = match width as u32 {
                320 => Status::Disabled,
                480 => Status::Other,
                570 => Status::Unavailable,
                768 => Status::On,
                _ => Status::Off,
            };
            st.cfg.bar.edge = smooth_core::config::Edge::Bottom;
            st.cfg.bar.menu_glass.mode = if width >= 480. { smooth_core::config::MenuMode::Custom } else { smooth_core::config::MenuMode::Follow };
            for page in views::settings::pages().chain([Page::Find, Page::Profiles, Page::Home]) {
                if page == Page::Home {
                    use smooth_core::quick_actions::{Edit, Tile};
                    st.cfg.home.quick_actions = Default::default();
                    st.quick_drag = None;
                    if quick_preview {
                        st.cfg.home.quick_actions.apply(Edit::Remove(Tile::Wifi));
                        st.quick_drag = Some((Tile::Windows, 1));
                    }
                    quick_preview = true;
                }
                if page == Page::Profiles {
                    if preview {
                        let mut incoming = smooth_core::style::Style::capture(&st.cfg);
                        incoming.blur = 17;
                        incoming.edge_depth = 8;
                        incoming.labels = !incoming.labels;
                        incoming.show_date = !incoming.show_date;
                        incoming.animations = !incoming.animations;
                        st.transfer.status = crate::preferences::FileStatus::Preview(Box::new(incoming));
                        st.profile_prompt = None;
                    } else {
                        st.transfer.status = crate::preferences::FileStatus::Idle;
                        st.profile_prompt = Some((smooth_core::style::Slot::A, false));
                    }
                    preview = true;
                }
                screens += 1;
                let what = What::Settings(page);
                let (w, h) = views::size(&st, &gfx.shared, ctx, &what);
                let mut out = Out::default();
                gfx.offscreen((w * scale).ceil() as u32, (h * scale).ceil() as u32, scale, |p| {
                    let mut ui = Ui::new(p, &st, ctx);
                    views::settings::draw(&mut ui, page);
                    out = ui.out;
                })?;
                let mut check = |out: &Out, w: f32, h: f32| {
                    for (n, item) in out.spots.iter().enumerate() {
                        targets += 1;
                        let q = item.r;
                        if q.w <= 0.0 || q.h <= 0.0 || !q.x.is_finite() || !q.y.is_finite() || q.x < -0.5 || q.y < -0.5 || q.right() > w + 0.5 || q.bottom() > h + 0.5 {
                            failures.push(format!("{lang:?} {width} {page:?} {} {:?} outside {w}x{h}", item.label, q));
                        } else if let Some(other) = out.spots[..n].iter().find(|other| other.r.contains(q.cx(), q.cy()) || q.contains(other.r.cx(), other.r.cy())) {
                            // A remove button deliberately sits inside its own tile. Both
                            // centres must reach the right action in the actual hit test.
                            if let (Act::EditQuick(smooth_core::quick_actions::Edit::Remove(tile)), Act::Open(What::Menu(Menu::EditQuick(Some(owner))))) = (&item.act, &other.act) {
                                assert_eq!(tile, owner);
                                let rows = crate::surface::Rows::for_spots(&out.spots);
                                assert_eq!(rows.hit(&out.spots, q.cx(), q.cy()), Some(n));
                                assert!(rows.hit(&out.spots, other.r.cx(), other.r.cy()).is_some_and(|i| std::ptr::eq(&out.spots[i], other)));
                            } else {
                                failures.push(format!("{lang:?} {width} {page:?} {} overlaps {}", item.label, other.label));
                            }
                        }
                    }
                };
                check(&out, w, h);
                if let Some((r, total)) = out.body {
                    assert!(r.h > 0.0 && r.w > 0.0);
                    let mut content = Out::default();
                    gfx.offscreen((r.w * scale).ceil() as u32, (r.h * scale).ceil() as u32, scale, |p| {
                        p.inner(rect(0.0, 0.0, r.w, total), |p| {
                            let mut ui = Ui::new(p, &st, ctx);
                            views::settings::body(&mut ui, page);
                            content = ui.out;
                        });
                    })?;
                    check(&content, r.w, total);
                    if page == Page::General {
                        let switches: Vec<_> = content.spots.iter().filter_map(|s| if let Act::Autostart(on) = s.act { Some(on) } else { None }).collect();
                        match st.login {
                            Status::Other | Status::Unavailable => assert!(switches.is_empty()),
                            _ => assert_eq!(switches, [!st.login.registered()]),
                        }
                        let mut sample = st.cfg.clone();
                        for spot in &content.spots {
                            if let Act::Set(f) = &spot.act {
                                if spot.label == tr("Replace the taskbar on launch") {
                                    f(&mut sample);
                                }
                            }
                        }
                        assert_ne!(sample.general.replace_on_launch, st.cfg.general.replace_on_launch);
                        assert_eq!(sample.general.replace_taskbar, st.cfg.general.replace_taskbar);
                    }
                    if page == Page::Home {
                        use smooth_core::quick_actions::{Edit, Tile};
                        let mut expected = st.cfg.home.quick_actions.clone();
                        if let Some((tile, to)) = st.quick_drag {
                            expected.apply(Edit::Move(tile, to));
                        }
                        let mut ordered = vec![];
                        let mut removals = vec![];
                        let mut additions = vec![];
                        let mut plus = false;
                        for spot in &content.spots {
                            match spot.act {
                                Act::Open(What::Menu(Menu::EditQuick(item))) => {
                                    assert!(matches!(spot.alt, Act::Open(What::Menu(Menu::EditQuick(x))) if x==item));
                                    if let Some(tile) = item {
                                        ordered.push(tile);
                                    } else {
                                        plus = true;
                                    }
                                }
                                Act::EditQuick(Edit::Remove(t)) => removals.push(t),
                                Act::EditQuick(Edit::Place(None, t)) => additions.push(t),
                                Act::Wifi(_) | Act::Mute | Act::Bluetooth(_) | Act::Saver(_) | Act::Url(_) | Act::Projection(_) | Act::OpenActionCentre => {
                                    panic!("a live action was exposed in the editor")
                                }
                                _ => {}
                            }
                        }
                        assert_eq!(ordered, expected.items());
                        assert_eq!(removals, ordered);
                        if ordered.len() < smooth_core::quick_actions::MAX {
                            assert_eq!(additions, Tile::ALL.into_iter().filter(|t| !ordered.contains(t)).collect::<Vec<_>>());
                        }
                        assert_eq!(plus, expected.items().len() < smooth_core::quick_actions::MAX);
                        if st.quick_drag.is_some() {
                            assert_eq!(ordered[1], Tile::Windows);
                        }
                    }
                }
                if page == Page::Find {
                    assert_eq!(st.settings.count("private-test"), 0);
                    for (q, target) in [
                        ("тачпад", Page::General),
                        ("touchpad", Page::General),
                        ("заряд", Page::Bar),
                        ("ЗАРЯД ", Page::Bar),
                        ("battery", Page::Bar),
                        ("bateria", Page::Bar),
                        ("dzwiek", Page::Keys),
                        ("autohide", Page::Bar),
                        ("автоскрытие", Page::Bar),
                        ("скрытые значки", Page::Bar),
                        ("player", Page::Bar),
                        ("громкость", Page::Keys),
                        ("прозрачность меню", Page::Look),
                        ("menu blur", Page::Look),
                        ("gładzik", Page::General),
                        ("скролл", Page::General),
                        ("автозагрузка", Page::General),
                        ("автозапуск", Page::General),
                        ("startup", Page::General),
                        ("logowanie", Page::General),
                        ("замена панели", Page::General),
                        ("air focus", Page::Motion),
                        ("размытие", Page::Look),
                        ("rozmycie", Page::Look),
                        ("blur", Page::Look),
                        ("раскладка", Page::Search),
                        ("keyboard", Page::Search),
                        ("ctrl+shift+g", Page::Keys),
                        ("ctrl shift g", Page::Keys),
                        ("цифры", Page::Keys),
                        ("middle click", Page::Keys),
                        ("плитки", Page::Home),
                        ("quick action", Page::Home),
                        ("kafelki", Page::Home),
                        ("контрастность", Page::General),
                        ("high contrast", Page::General),
                        ("производительность", Page::About),
                        ("diagnostics", Page::About),
                        ("pomiar", Page::About),
                        ("telegram", Page::Alerts),
                        ("баннеры", Page::Alerts),
                        ("импорт", Page::Profiles),
                        ("eksport", Page::Profiles),
                    ] {
                        assert!(matches!(st.settings.action(q),Some(Act::SettingAt(p,y)) if p==target && y>=0.0), "{lang:?} {q}");
                    }
                }
            }
        }
    }
    eprintln!("settings matrix pages={screens} targets={targets} invalid={}", failures.len());
    failures.dedup();
    assert!(failures.is_empty(), "{}", failures.iter().take(24).cloned().collect::<Vec<_>>().join("\n"));
    Ok(())
}

/// Both paths must agree at the first and last pixel of a composition
/// strip. Compare the raw BGRA directly; never store the samples on disk.
#[test]
#[ignore = "Synthetic strips with the software rasterizer"]
fn strip_parity() -> Result<()> {
    use smooth_core::config::Lang;
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
    }
    let gfx = Raster::software()?;
    let mut count = 0;
    let mut all = Duration::ZERO;
    let mut fast = Duration::ZERO;
    let mut targets = 0;
    let mut avoided = 0;
    for lang in [Lang::Ru, Lang::Pl, Lang::En] {
        crate::app::select_language(lang, false);
        let mut st = demo(true, None, None);
        pick(&mut st, "hub-many").unwrap();
        st.code = None;
        st.home_overview = false;
        for n in &mut st.notes {
            n.title = "Тест · すべての通知".repeat(12);
            n.body = "Test\ntest ".repeat(128);
        }
        // Width and DPI affect both wrapping and where strips cross a row.
        for (width, scale) in [(360., 1.0), (742., 1.5), (1200., 1.25)] {
            let ctx = Ctx { strip: None, apps: 0, monitor: 1, w: width, h: 650. };
            for what in views::settings::pages().chain([Page::Find]).map(What::Settings).chain([What::Home]) {
                let (w, h) = views::size(&st, &gfx.shared, ctx, &what);
                let mut body = None;
                gfx.offscreen(w.ceil() as u32, h.ceil() as u32, 1., |p| {
                    let mut ui = Ui::new(p, &st, ctx);
                    views::draw(&mut ui, &what);
                    body = ui.out.body;
                })?;
                let Some((r, total)) = body else { continue };
                for i in 0..(total / 480.).ceil() as usize {
                    let y = i as f32 * 480.;
                    let h = (total - y).clamp(1., 480.);
                    let draw = |pixels| -> Result<_> {
                        let mut controls = 0;
                        let mut elapsed = Duration::ZERO;
                        let bitmap = gfx.offscreen((r.w * scale).ceil() as u32, (h * scale).ceil() as u32, scale, |p| {
                            p.inner(rect(0., -y, r.w, total), |p| {
                                let start = Instant::now();
                                let mut ui = Ui::new(p, &st, ctx);
                                if pixels {
                                    assert!(views::body_pixels(&mut ui, &what));
                                } else {
                                    views::body(&mut ui, &what);
                                }
                                controls = ui.out.spots.len();
                                drop(ui);
                                elapsed = start.elapsed();
                            });
                        })?;
                        Ok((bitmap, elapsed, controls))
                    };
                    let at = count % 2 != 0;
                    let a = draw(at)?;
                    let b = draw(!at)?;
                    let (full, strip) = if at { (b, a) } else { (a, b) };
                    assert!(full.0 == strip.0, "{lang:?}, {width}, {what:?}, strip {i}, first unequal channel {:?}", full.0.iter().zip(&strip.0).position(|(a, b)| a != b));
                    assert!(full.2 >= strip.2);
                    all += full.1;
                    fast += strip.1;
                    targets += full.2;
                    avoided += full.2 - strip.2;
                    count += 1;
                }
            }
        }
    }
    eprintln!("Identical BGRA strips={count}, targets={targets} skipped={avoided}, UI recording {all:?} / {fast:?}");
    assert!(count >= 200 && avoided > targets / 4);
    Ok(())
}

/// Repeatable input-side measurements. No user paths, real HWNDs, audio or
/// GPU. The pixel sample includes WARP and bitmap readback, not presentation.
#[test]
#[ignore = "Aggregate diagnostics, isolated software rasterizer"]
fn start_workload() -> Result<()> {
    use std::hint::black_box;
    fn report(name: &str, mut timings: Vec<Duration>) {
        assert!(!timings.is_empty());
        timings.sort_unstable();
        let pct = |n: usize| timings[(timings.len() * n).div_ceil(100) - 1].as_secs_f64() * 1000.0;
        eprintln!("{name} n={} ms median={:.3} p95={:.3} p99={:.3} max={:.3} >16ms={}", timings.len(), pct(50), pct(95), pct(99), pct(100), timings.iter().filter(|d| d.as_millis() >= 16).count());
    }
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
    }
    let gfx = Raster::software()?;
    crate::app::select_language(smooth_core::config::Lang::Ru, false);
    let ctx = Ctx { strip: None, apps: 0, monitor: 1, w: 1706.0, h: 1066.0 };
    let mut st = demo(true, None, None);
    st.cfg.bar.start_pins = Some(vec![]);
    st.cfg.search.all_apps = true;
    st.cfg.search.recent = false;
    st.cfg.search.web = false;
    st.apps =
        (0..600).map(|id| os::apps::App { id: format!("test-{id:04}"), name: format!("Studio Toolbox {id:04}"), target: format!(r"D:\Fixture\toolbox-{id:04}.exe"), ..Default::default() }).collect();
    let mut results = vec![];
    let mut misses = vec![];
    for _ in 0..50 {
        for q in ["s", "stu", "studio", "toolbox", "ыегвшщ", "12-xyz", "not-installed"] {
            let now = Instant::now();
            let hits = crate::search::results(&st, black_box(q));
            let elapsed = now.elapsed();
            if q == "studio" {
                assert_eq!(hits.len(), 600);
            }
            if hits.len() >= 600 {
                results.push(elapsed);
            } else {
                misses.push(elapsed);
            }
            black_box(hits);
        }
    }
    report("Start query many matches", results);
    report("Start query sparse", misses);
    let (w, h) = views::start::size(&st, ctx);
    let mut body = None;
    gfx.offscreen(w.ceil() as u32, h.ceil() as u32, 1.0, |p| {
        let mut ui = Ui::new(p, &st, ctx);
        views::start::draw(&mut ui);
        body = ui.out.body;
    })?;
    let (area, total) = body.unwrap();
    let tile = crate::surface::START_TILE;
    let strips = (total / tile).ceil() as usize;
    let mut first = vec![];
    let mut pixels = vec![];
    for pass in 0..3 {
        for j in 0..strips {
            let i = if pass % 2 == 0 { j } else { strips - 1 - j };
            let now = Instant::now();
            let mut ids = 0;
            gfx.offscreen((area.w * 1.5).ceil() as u32, (tile * 1.5).ceil() as u32, 1.5, |p| {
                p.inner(rect(0.0, -(i as f32) * tile, area.w, total), |p| {
                    let mut ui = Ui::new(p, &st, ctx);
                    views::start::grid(&mut ui, j > 0);
                    ids = ui.out.spots.len();
                });
            })?;
            let elapsed = now.elapsed();
            if j == 0 {
                assert_eq!(ids, 600);
                first.push(elapsed);
            } else {
                assert_eq!(ids, 0);
                pixels.push(elapsed);
            }
        }
    }
    report("Grid initial strip plus 600 targets", first);
    report("Grid strip pixels only", pixels);
    let mut spots = vec![];
    gfx.offscreen(area.w.ceil() as u32, tile.ceil() as u32, 1., |p| {
        p.inner(rect(0., 0., area.w, total), |p| {
            let mut ui = Ui::new(p, &st, ctx);
            views::start::grid(&mut ui, false);
            spots = ui.out.spots;
        });
    })?;
    let rows = crate::surface::Rows::for_spots(&spots);
    let baseline = crate::surface::Rows::default();
    let points: Vec<_> = spots
        .iter()
        .flat_map(|spot| {
            let q = spot.r;
            [(q.cx(), q.cy()), (q.x, q.y), (q.right(), q.y), (q.cx(), q.bottom())]
        })
        .collect();
    for &(x, y) in &points {
        assert_eq!(baseline.hit(&spots, x, y), rows.hit(&spots, x, y));
    }
    for (label, lookup) in [("Linear lookup x 2400", baseline), ("Row lookup x 2400", rows)] {
        let mut samples = vec![];
        for _ in 0..50 {
            let start = Instant::now();
            for &(x, y) in &points {
                black_box(lookup.hit(&spots, x, y));
            }
            samples.push(start.elapsed());
        }
        report(label, samples);
    }
    let mut settings = vec![];
    let mut filter = vec![];
    for _ in 0..12 {
        st.settings.reset();
        let now = Instant::now();
        gfx.offscreen(880, 646, 1.0, |p| {
            let mut ui = Ui::new(p, &st, ctx);
            views::settings::draw(&mut ui, Page::Find);
        })?;
        settings.push(now.elapsed());
        for q in ["а", "аним", "звук", "батар", "время", "ввод", "профил", "тема", "авто"] {
            let now = Instant::now();
            black_box(st.settings.count(q));
            filter.push(now.elapsed());
        }
    }
    report("Settings index plus header", settings);
    report("Settings filter", filter);
    Ok(())
}

#[test]
#[ignore = "Software-only release graphics checks in an isolated language context"]
fn raster_controls() -> Result<()> {
    unsafe { RoInitialize(RO_INIT_SINGLETHREADED)? };
    check_raster(&Raster::software()?)
}

fn check_label_centres(gfx: &Raster) -> Result<()> {
    // Exercise the real DirectWrite rasterizer, including the space inside
    // the battery outline. Ignore the thin outline and translucent charge.
    let st = demo(true, None, None);
    let ctx = Ctx { strip: None, apps: 0, monitor: 1, w: 1280.0, h: 720.0 };
    for scale in [1.0_f32, 1.25, 1.5, 1.75, 2.0] {
        for (label, height) in [
            ("0%", 32.),
            ("7%", 32.),
            ("18%", 32.),
            ("96%", 32.),
            ("100%", 32.),
            ("Проводник", 32.),
            ("Volume", 32.),
            ("Wi-Fi", 32.),
            ("Volume", 30.),
            ("Głośność", 36.),
            ("Проводник", 40.),
            ("Volume\n75%", 54.),
            ("Громкость\nДинамики", 56.),
            ("Screen brightness", 60.),
        ] {
            let percent = label.trim_end_matches('%').parse::<u8>().ok();
            let w = (if percent.is_some() { 44.0 } else { 124.0 } * scale).round() as u32;
            let h = (height * scale).round() as u32;
            let area = rect(0.0, 0.0, w as f32 / scale, h as f32 / scale);
            let bounds = if percent.is_some() { views::bar::battery_body(area) } else { area };
            let px = gfx.offscreen(w, h, scale, |p| {
                let mut ui = Ui::new(p, &st, ctx);
                if let Some(level) = percent {
                    views::bar::numbered_battery(&mut ui, area, level, false);
                } else {
                    views::draw(&mut ui, &What::Tip(label.into()));
                }
            })?;
            // Stay clear of antialiased corners of the outline at 100% DPI.
            let inner = bounds.inset(2.5, 2.5);
            let mut ink = (w, h, 0u32, 0u32);
            for (i, pixel) in px.as_chunks::<4>().0.iter().enumerate() {
                let (x, y) = (i as u32 % w, i as u32 / w);
                if pixel[3] > 100 && inner.contains((x as f32 + 0.5) / scale, (y as f32 + 0.5) / scale) {
                    ink = (ink.0.min(x), ink.1.min(y), ink.2.max(x + 1), ink.3.max(y + 1));
                }
            }
            let dx = ((ink.0 + ink.2) as f32 * 0.5 - bounds.cx() * scale).abs();
            let dy = ((ink.1 + ink.3) as f32 * 0.5 - bounds.cy() * scale).abs();
            if ink.0 >= ink.2 || ink.1 >= ink.3 || dx > 1.0 || dy > 1.0 {
                return Err(windows::core::Error::new(windows::Win32::Foundation::E_FAIL, format!("Label {label} at {scale}x: ink {ink:?}, error {dx} x {dy} px")));
            }
        }
    }
    Ok(())
}

/// `what out.png [light] [pl] [scale=1.5] [wall=picture.jpg] [accent=#rrggbb]`; with an accent the
/// picture is used as it is, so that several views can be put back into one scene.
pub fn run(args: &[String]) -> Result<()> {
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        let has = |f: &str| args.iter().any(|a| a == f);
        let val = |f: &str| args.iter().find_map(|a| a.strip_prefix(f)?.strip_prefix('='));
        if has("ru") {
            smooth_core::i18n::set_russian();
        } else {
            smooth_core::i18n::set_polish(has("pl"));
        }
        let gfx = Raster::software()?;
        if crate::win10::checking() {
            return check_raster(&gfx);
        }
        let scale: f32 = val("scale").and_then(|s| s.parse().ok()).unwrap_or(1.0);
        let mut st = demo(!has("light"), val("wall"), val("accent").and_then(Color::parse));
        st.cfg.search.columns = val("columns").and_then(|v| v.parse().ok()).unwrap_or(st.cfg.search.columns);
        st.cfg.search.rows = val("rows").and_then(|v| v.parse().ok()).unwrap_or(st.cfg.search.rows);
        if has("local-only") {
            st.cfg.search.web = false;
        }
        if has("hide-name") {
            st.cfg.search.show_name = false;
        }
        st.cfg.repair();
        let name = args.first().map_or("bar", |s| s.as_str());
        if name == "layers" {
            let dir = std::path::PathBuf::from(args.get(1).map_or(".", |s| s.as_str()));
            let names: Vec<_> = args[2.min(args.len())..].iter().filter(|a| *a != "light" && *a != "pl" && *a != "ru" && !a.contains('=')).collect();
            // Sharp enough to be seen from up close.
            crate::icons::SIZE.store(256, std::sync::atomic::Ordering::Relaxed);
            let picture = |f: &str| val(f).and_then(|p| os::image::load(p, 512).ok()).map(|p| Bitmap::new(p.w, p.h, p.bgra));
            let mut icons = std::collections::HashMap::from([("Notes".to_string(), picture("icon"))]);
            icons.insert(format!("{}{}", crate::icons::FACE, val("face").unwrap_or("")), picture("face"));
            let staged = || {
                let mut st = demo(!has("light"), None, val("accent").and_then(Color::parse));
                if let Some(note) = st.notes.first_mut() {
                    note.face = val("face").map(|f| smooth_core::toast::Face { path: f.into(), round: true });
                }
                if let Some(p) = val("cover").and_then(|p| os::image::load(p, 640).ok()) {
                    let tint = smooth_core::color::accent(&p.rgba());
                    st.cover = Some((Arc::new(p.clone()), Bitmap::new(p.w, p.h, p.bgra), tint));
                }
                st
            };
            return layers(&gfx, staged, icons, &dir, &names, scale);
        }
        let media = if has("music") { st.track.take() } else { None };
        let Some(list) = pick(&mut st, name) else {
            eprintln!("unknown view: {name}");
            std::process::exit(2);
        };
        if name == "settings-bar" {
            st.cfg.bar = Default::default();
            crate::win10::restrict(&mut st.cfg);
            st.tasks.retain(|t| t.id != "Notes" && t.id != "MSEdge");
            st.track = None;
            st.code = None;
            st.events.clear();
            st.weather = None;
        }
        if let Some(song) = media {
            st.track = Some(song);
        }
        if let Some(c) = val("accent").and_then(Color::parse) {
            st.pal = Palette::new(st.pal.dark, c, st.cfg.look.tint);
            st.cfg.look.accent = val("accent").unwrap_or_default().into();
        }
        if let Some(index) = val("skin").and_then(|n| n.parse::<usize>().ok()) {
            if let Some((_, skin)) = crate::material::presets().get(index) {
                st.cfg.look.apply_skin(skin);
                let dark = match skin.theme {
                    smooth_core::config::Theme::Light => false,
                    smooth_core::config::Theme::Dark => true,
                    _ => st.pal.dark,
                };
                st.pal = Palette::new(dark, Color::parse(&skin.accent).unwrap_or(st.accent), skin.tint);
            }
        }
        if has("resources") {
            st.probe.last = Some(crate::diagnostics::Report::preview());
        }
        if has("strong-contrast") || has("contrast-theme") {
            if has("contrast-theme") {
                st.look.contrast = Some(os::util::ContrastTheme { background: 0x000000, text: 0xffff00, highlight: 0x65ffff, selected_text: 0x000000 });
            } else {
                st.cfg.general.strong_contrast = true;
            }
            st.pal = crate::material::content(&st, st.pal);
        }
        if let Some(value) = val("battery").and_then(|n| n.parse::<u8>().ok()) {
            if let Some(b) = st.battery.as_mut() {
                b.percent = value.min(100);
                b.plugged = has("charging");
                b.charging = b.plugged && value < 100;
            }
        }
        st.cfg.bar.battery_text = match val("percent") {
            Some("hidden") => smooth_core::config::BatteryText::Hidden,
            Some("beside") => smooth_core::config::BatteryText::Beside,
            _ => smooth_core::config::BatteryText::Inside,
        };
        st.save_failed = has("save-failed");
        if has("pause-on-saver") {
            st.cfg.general.pause_on_saver = true;
            st.battery = Some(os::power::Battery { plugged: false, charging: false, saver: true, minutes: None, percent: 16 });
        }
        st.cfg.alerts.hide_banner_text = has("private-banner");
        if has("ddc") {
            st.display_keys.insert(1, "1234567890abcdef".to_owned());
            st.external_screens.push(1);
        }
        if has("loading-display") || has("no-display") {
            st.screens.clear();
            st.brightness_loading = has("loading-display");
        }
        if has("reader-unavailable") {
            st.note_status = NoteStatus::Unavailable;
            st.notes.clear();
        }
        if has("reader-denied") {
            st.note_status = NoteStatus::Denied;
            st.notes.clear();
        }
        if has("reader-checking") {
            st.note_status = NoteStatus::Checking;
            st.notes.clear();
        }
        if let Some(v) = val("corners").and_then(|n| n.parse::<u8>().ok()) {
            st.cfg.bar.corner_radius = v.min(smooth_core::config::Bar::MAX_RADIUS);
        }
        if let Some(v) = val("zoom").and_then(|n| n.parse::<u8>().ok()) {
            st.cfg.bar.hover_zoom = v.clamp(1, smooth_core::config::Bar::MAX_ZOOM);
        }
        if has("clear") {
            st.cfg.look.glass = smooth_core::config::Glass::Clear;
        }
        if has("solid") {
            st.cfg.look.glass = smooth_core::config::Glass::Solid;
        }
        if has("wallpaper") {
            st.cfg.look.glass = smooth_core::config::Glass::Wallpaper;
        }
        if has("floating") {
            st.cfg.bar.floating();
        }
        if has("widgets") || has("all-widgets") {
            for i in smooth_core::config::Bar::WIDGETS.into_iter().take(if has("widgets") { 3 } else { 6 }) {
                st.cfg.bar.widget(i, true);
            }
        }
        if name == "settings-home" && has("drag-action") {
            use smooth_core::quick_actions::{Edit, Tile};
            st.cfg.home.quick_actions.apply(Edit::Remove(Tile::Night));
            st.quick_drag = Some((Tile::Windows, 1));
        }
        if name == "settings-bar" && has("drag-widget") {
            st.widget_drag = Some((Island::Disk, 0));
        }
        if has("narrow-widgets") {
            st.cfg.bar.compact_widgets = true;
        }
        if has("compact") {
            st.cfg.bar.fitted(false);
        }
        if has("adaptive") {
            st.cfg.bar.fitted(true);
        }
        if name == "replacement" || has("docked") || has("match-window") {
            st.cfg.bar.hide = smooth_core::config::Hide::Never;
        }
        st.cfg.bar.adaptive_background = has("match-window");
        if let Some(value) = val("window-gap").and_then(|v| v.parse().ok()) {
            st.cfg.bar.window_gap = value;
            st.cfg.repair();
        }
        if has("disk") {
            st.cfg.bar.order = vec![Island::Pill, Island::Cpu, Island::Disk, Island::Apps, Island::Status];
        }
        if has("lift") {
            st.cfg.bar.hover_lift = 4;
        }
        if let Some(gap) = val("gap").and_then(|v| v.parse::<u8>().ok()) {
            st.cfg.bar.edge_gap = gap;
            st.cfg.repair();
        }
        if name == "settings-profiles" && has("slots") {
            use smooth_core::style::{Slot as Profile, Style};
            crate::win10::restrict(&mut st.cfg);
            st.cfg.profiles.insert(Profile::A, Style::capture(&st.cfg));
            let mut other = st.cfg.clone();
            other.look.apply_skin(&crate::material::presets()[3].1);
            other.bar.motion.show.effect = smooth_core::config::Entrance::Dock;
            other.bar.order = vec![Island::Cpu, Island::Status, Island::Pill, Island::Apps];
            other.bar.icon_size = 22.0;
            st.style_history.record(&other, &st.cfg);
            st.cfg.profiles.insert(Profile::B, Style::capture(&other));
            if has("style-import") {
                other.bar.blur = 82;
                other.bar.edge_depth = 6;
                st.transfer.status = crate::preferences::FileStatus::Preview(Box::new(Style::capture(&other)));
            }
            if has("confirm") {
                st.profile_prompt = Some((Profile::B, false));
            }
        }
        if name == "settings-motion" && has("mixed-motion") {
            use smooth_core::config::Entrance;
            st.cfg.bar.motion.hide.effect = Entrance::Wave;
            st.cfg.bar.edit_motion(Some(Island::Apps), |m| {
                m.show.duration_ms = 245;
                m.show.curve = smooth_core::config::MotionCurve::EaseOut;
                m.hide.curve = smooth_core::config::MotionCurve::EaseIn;
                m.hide.effect = Entrance::Dock;
            });
            st.cfg.bar.edit_motion(Some(Island::Status), |m| m.show.delay_ms = 75);
            st.motion_module = Some(Island::Apps);
        }
        if name == "settings-look" && has("glass-module") {
            st.glass_module = Some(Island::Apps);
            st.cfg.bar.module_glass.insert(Island::Apps, smooth_core::config::ModuleGlass { density: Some(52), blur: Some(28) });
        }
        let out = args.get(1).cloned().unwrap_or("out.png".into());
        // The first pass finds out which pictures are needed.
        let height = val("height").and_then(|s| s.parse::<f32>().ok()).filter(|h| (440.0..=4320.0).contains(h)).unwrap_or(1080.0);
        let width = val("width").and_then(|s| s.parse::<f32>().ok()).filter(|w| (320.0..=5120.0).contains(w)).unwrap_or(1920.0);
        // A demo with the real primary monitor's geometry, never its contents.
        let (scale, width, strip) = if name == "replacement" {
            let mut monitor = os::util::monitors().into_iter().find(|m| m.primary).ok_or_else(windows::core::Error::from_thread)?;
            crate::replacement::expand(&mut monitor);
            let strip = crate::replacement::strip(&monitor, monitor.scale, true);
            (monitor.scale, monitor.w as f32 / monitor.scale, strip)
        } else {
            (scale, width, has("docked").then_some(40.0))
        };
        let strip = strip.map(|base| base.max(layout::requested_height(&st.cfg.bar, scale) as f32 / scale));
        for pass in 0..3 {
            let preview = Preview { hint: has("hint"), hover: has("hover-last"), scroll: val("scroll").and_then(|v| v.parse().ok()).unwrap_or(if name == "search-list" { u16::MAX } else { 0 }) };
            let (w, h, px) = paint(&gfx, &st, &list, scale, (width, height), strip, preview)?;
            let wanted: Vec<String> = st.wanted.borrow_mut().drain().collect();
            if wanted.is_empty() || pass == 2 {
                os::image::save_png(std::path::Path::new(&out), &Pixels { w, h, bgra: px })?;
                break;
            }
            for k in wanted {
                let i = crate::icons::load(&k).map(|p| Bitmap::new(p.w, p.h, p.bgra));
                st.icons.borrow_mut().insert(k, i);
            }
        }
        Ok(())
    }
}

/// Release diagnostics use only CPU bitmaps. Creating a desktop target for
/// hundreds of rapid layout changes can disrupt unrelated desktop windows,
/// even if the HWND itself is hidden.
fn check_raster(gfx: &Raster) -> Result<()> {
    check_label_centres(gfx)?;
    let fail = |detail: &str| windows::core::Error::new(windows::Win32::Foundation::E_FAIL, detail);
    let preview = Preview { hint: false, hover: false, scroll: 0 };
    for language in [smooth_core::config::Lang::Ru, smooth_core::config::Lang::En, smooth_core::config::Lang::Pl] {
        crate::app::select_language(language, false);
        let mut st = demo(true, None, None);
        for (width, height, scale) in [(1280.0, 720.0, 1.0), (1706.0, 1066.0, 1.5)] {
            let mut ctx = Ctx { strip: None, apps: 0, monitor: 1, w: width, h: height };
            let blocks = layout::islands(&st, &gfx.shared, &mut ctx, None);
            if blocks.is_empty()
                || blocks.iter().any(|(_, r)| !r.x.is_finite() || !r.y.is_finite() || r.x < -0.5 || r.y < -0.5 || r.right() > width + 0.5 || r.bottom() > height + 0.5 || r.w <= 0.0 || r.h <= 0.0)
            {
                return Err(fail("Incorrect bar bounds"));
            }
            if let Some((_, r)) = blocks.iter().find(|(i, _)| *i == Island::Status) {
                let mut out = Out::default();
                gfx.offscreen((r.w * scale).ceil() as u32, (r.h * scale).ceil() as u32, scale, |p| {
                    let mut ui = Ui::new(p, &st, ctx);
                    views::bar::draw(&mut ui, Island::Status);
                    out = ui.out;
                })?;
                let rows = crate::surface::Rows::for_spots(&out.spots);
                for (i, s) in out.spots.iter().enumerate() {
                    let a = s.r;
                    if a.w < 24. || a.right() > r.w + 0.5 || rows.hit(&out.spots, a.cx(), a.cy()) != Some(i) {
                        return Err(fail("Incorrect compact status button"));
                    }
                }
            }
            paint(gfx, &st, &[], scale, (width, height), None, preview)?;
        }
        check_controls(gfx, &mut st, preview)?;
        check_result_list(gfx)?;
        for page in views::settings::pages() {
            paint(gfx, &st, &[What::Settings(page)], 1.0, (1280.0, 720.0), None, preview)?;
        }
        for name in
            ["player", "menu-player", "start", "notes", "notes-swipe", "overflow", "overflow-drag", "menu-widget", "find-sections", "find", "confirm-session", "confirm-end", "saver", "power-ac"]
        {
            let list = pick(&mut st, name).ok_or_else(|| fail("Missing test view"))?;
            let (w, h, pixels) = paint(gfx, &st, &list, 1.0, (1280.0, 720.0), None, preview)?;
            if w < 1 || h < 1 || pixels.len() != w as usize * h as usize * 4 || pixels.as_chunks::<4>().0.iter().all(|p| p == &pixels[..4]) {
                return Err(fail(name));
            }
        }
    }
    Ok(())
}

// Paint the first and last viewport and check the complete keyboard/UIA order.
// This also catches accidental truncation to the first seven hits.
fn check_result_list(gfx: &Raster) -> Result<()> {
    let fail = |detail: &str| windows::core::Error::new(windows::Win32::Foundation::E_FAIL, detail);
    let mut st = demo(true, None, None);
    pick(&mut st, "search-list").ok_or_else(|| fail("Missing search view"))?;
    if st.results.len() != 128 {
        return Err(fail("Incorrect search count"));
    }
    for (width, height, scale) in [(320.0, 440.0, 1.0), (768.0, 480.0, 1.25), (1280.0, 720.0, 1.5), (1920.0, 1080.0, 2.0)] {
        let ctx = Ctx { strip: None, apps: 0, monitor: 1, w: width, h: height };
        let (w, h) = views::start::size(&st, ctx);
        if w > width || h > height {
            return Err(fail("Search out of bounds"));
        }
        let mut chrome = Out::default();
        gfx.offscreen((w * scale).ceil() as u32, (h * scale).ceil() as u32, scale, |p| {
            let mut ui = Ui::new(p, &st, ctx);
            views::start::draw(&mut ui);
            chrome = ui.out;
        })?;
        let (area, total) = chrome.body.ok_or_else(|| fail("Missing result body"))?;
        if area.h <= 0.0 || area.w <= 0.0 || area.bottom() > h || area.right() > w || total < area.h || !chrome.spots.iter().any(|s| matches!(s.act, Act::ClearSearch)) {
            return Err(fail("Invalid search viewport"));
        }
        let mut body = Out::default();
        for offset in [0.0, total - area.h] {
            gfx.offscreen((area.w * scale).ceil() as u32, (area.h * scale).ceil() as u32, scale, |p| {
                p.inner(rect(0.0, -offset, area.w, total), |p| {
                    let mut ui = Ui::new(p, &st, ctx);
                    views::start::grid(&mut ui, offset > 0.0);
                    if offset == 0.0 {
                        body = ui.out;
                    }
                })
            })?;
        }
        if body.spots.len() != st.results.len()
            || body.spots.iter().enumerate().any(|(i, s)| {
                !matches!(s.act,Act::Result(index) if index==i) || s.r.x < 0.0 || s.r.y < 0.0 || s.r.right() > area.w || s.r.bottom() > total || (i > 0 && body.spots[i - 1].r.bottom() > s.r.y)
            })
            || !body.ring.is_some_and(|(r, _)| r.cy() > total - area.h && r.bottom() <= total)
        {
            return Err(fail("Search navigation or selection"));
        }
    }
    Ok(())
}

/// Compare the real rendered icon and hit area, without opening a folder or
/// issuing a media command in the user's session.
fn check_controls(gfx: &Raster, st: &mut State, preview: Preview) -> Result<()> {
    use os::media::{Button, Cmd};
    let fail = |detail: &str| windows::core::Error::new(windows::Win32::Foundation::E_FAIL, detail);
    let mut ctx = Ctx { strip: None, apps: 0, monitor: 1, w: 1706.0, h: 1066.0 };
    for width in [320.0, 1706.0] {
        let c = Ctx { w: width, ..ctx };
        let (w, h) = views::size(st, &gfx.shared, c, &What::Player);
        let mut out = Out::default();
        gfx.offscreen(w as u32, h as u32, 1.0, |p| out = view(p, st, c, &What::Player, rect(0.0, 0.0, w, h), preview))?;
        let mut controls = [false; 6];
        for (i, s) in out.spots.iter().enumerate() {
            if s.r.x < 0.0 || s.r.y < 0.0 || s.r.right() > w || s.r.bottom() > h || out.spots[..i].iter().any(|other| other.r.contains(s.r.cx(), s.r.cy())) {
                return Err(fail("Player hit area"));
            }
            let key = match s.act {
                Act::Media(Cmd::Control(_, Button::Previous)) => 0,
                Act::Media(Cmd::Control(_, Button::Pause | Button::Play)) => 1,
                Act::Media(Cmd::Control(_, Button::Next)) => 2,
                Act::Media(Cmd::Other(_)) => 3,
                Act::Slide(Slide::Seek) => 4,
                Act::HidePlayer => 5,
                _ => return Err(fail("Unexpected player control")),
            };
            controls[key] = true;
        }
        if controls.contains(&false) {
            return Err(fail("Missing player control"));
        }
    }
    let id = smooth_core::tasks::EXPLORER;
    let idx = st.tasks.iter().position(|t| t.id == id).ok_or_else(|| fail("Missing Explorer pin"))?;
    let old = st.active;
    let windows = std::mem::take(&mut st.tasks[idx].windows);
    let mut idle = None;
    for open in [false, true] {
        if open {
            st.tasks[idx].windows.clone_from(&windows);
            st.active = 1;
        }
        let (_, r) = layout::islands(st, &gfx.shared, &mut ctx, None).into_iter().find(|(i, _)| *i == Island::Apps).ok_or_else(|| fail("Missing dock"))?;
        let mut out = Out::default();
        gfx.offscreen((r.w * 1.5).ceil() as u32, (r.h * 1.5).ceil() as u32, 1.5, |p| {
            out = view(p, st, ctx, &What::Island(Island::Apps), rect(0.0, 0.0, r.w, r.h), preview);
        })?;
        let icon = out.sprites.iter().find(|s| s.key == id).ok_or_else(|| fail("Missing dock icon"))?;
        let hit = out.spots.iter().find(|s| matches!(&s.act,Act::App(a) if a==id)).ok_or_else(|| fail("Missing dock target"))?;
        let position = (r.x + icon.r.cx(), r.y + icon.r.cy(), icon.r.w, icon.r.h, hit.r.cx(), hit.r.cy());
        if idle.is_some_and(|p| p != position) {
            return Err(fail("Explorer moved on activation"));
        }
        idle = Some(position);
    }
    st.active = old;
    Ok(())
}

/// Exercise animation, hit-testing and clipping on detached test visuals.
/// The shipping executable never executes this stress test.
#[cfg(test)]
pub(crate) fn verify_overlay(gfx: &Rc<smooth_compose::Gfx>, monitor: &os::util::Monitor) -> Result<()> {
    use crate::overlay::{Overlay, Panel, Shown, Slot};
    use crate::surface::Poke;
    use smooth_motion::{Motion, Speed, Style};
    let fail = |message: &str| windows::core::Error::new(windows::Win32::Foundation::E_FAIL, message);
    let mut st = demo(true, None, None);
    st.cfg.bar = Default::default();
    st.cfg.bar.fitted(true);
    st.cfg.bar.hide = smooth_core::config::Hide::Never;
    crate::win10::restrict(&mut st.cfg);
    st.code = None;
    let song = st.track.take();
    st.events.clear();
    st.weather = None;
    st.main = monitor.id;
    st.monitor = monitor.id;
    let mut o = Overlay::new(gfx, &st, monitor)?;
    let plain = Shown::default();
    let reduced = Motion { reduced: true, ..Default::default() };
    for mode in [smooth_core::config::Glass::Clear, smooth_core::config::Glass::Solid, smooth_core::config::Glass::Wallpaper, smooth_core::config::Glass::Live] {
        st.cfg.look.glass = mode;
        o.restyle(&st, reduced, mode == smooth_core::config::Glass::Solid, None)?;
        o.refresh(&st, reduced, &plain, views::topic::ALL)?;
        let regions = o.blur_regions();
        let active = mode == smooth_core::config::Glass::Live && !smooth_platform::util::win11();
        if active == regions.is_empty() {
            return Err(fail("Incorrect desktop blur mode"));
        }
        if let Some(strip) = o.ctx.strip {
            let top = monitor.h - (strip * o.scale).round() as i32;
            if !o.colour_target(12).is_some_and(|t| t.edge == monitor.y + top && t.width == monitor.w) {
                return Err(fail("Incorrect edge for the window colour"));
            }
            if regions.iter().any(|&(x, y, r, b, _)| y < top || b > monitor.h || x < 0 || r > monitor.w || r - x == monitor.w) {
                return Err(fail("Blur outside the taskbar groups"));
            }
            for tone in [Some(0x2e2e33), Some(0x2e2e33), Some(0xf4f5f7), None] {
                o.strip_colour(&st, tone)?;
                if o.blur_regions().is_empty() == active {
                    return Err(fail("A module tint altered independent blur regions"));
                }
            }
        }
    }
    for motion in [Motion::default(), Motion { style: Style::Calm, speed: Speed::Snappy, reduced: false }, Motion { reduced: true, ..Default::default() }] {
        o.refresh(&st, motion, &plain, views::topic::ALL)?;
        let slot = Slot::Bar(Island::Apps);
        let apps = o.island(Island::Apps).ok_or_else(|| fail("Missing app dock"))?;
        let status = o.island(Island::Status).ok_or_else(|| fail("Missing status area"))?;
        if o.ctx.w >= 900.0 && (apps.cx() - o.ctx.w / 2.0).abs() > 0.6 || (status.right() + layout::side_gap(&st, o.ctx) - o.ctx.w).abs() > 0.1 || (status.cy() - apps.cy()).abs() > 0.1 {
            return Err(fail("Incorrect dock position"));
        }
        if let Some(strip) = o.ctx.strip {
            if apps.y < o.ctx.h - strip - 0.1 || status.bottom() > o.ctx.h + 0.1 {
                return Err(fail("Dock covers a maximised window"));
            }
            if o.hit(&st, apps.cx(), o.ctx.h - strip - 1.0).is_some() {
                return Err(fail("A maximised window lost its bottom edge"));
            }
        }
        // Check the whole row without invoking Explorer, launching apps or changing settings.
        let mut language = false;
        let mut actions = [false; 4];
        let mut app_buttons = 0;
        for section in [slot, Slot::Bar(Island::Status)] {
            let surface = o.surface(section).ok_or_else(|| fail("Missing bar section"))?;
            for place in surface.page.order() {
                let (spot, r) = o.spot(section, place).ok_or_else(|| fail("Missing button"))?;
                if spot.label.trim().is_empty() || (r.cy() - apps.cy()).abs() > 0.1 || o.hit(&st, r.cx(), r.cy()) != Some((section, Some(place))) {
                    return Err(fail(&format!("Bad label or hit region: {} {r:?}", spot.label)));
                }
                if section == slot && spot.glow.is_some() {
                    return Err(fail("Dock buttons must not draw a hover tile"));
                }
                if o.hit(&st, r.cx(), apps.bottom() - 0.5) != Some((section, Some(place))) {
                    return Err(fail("Unresponsive lower edge of a bar button"));
                }
                let edge = o.hit(&st, r.cx(), o.ctx.h - 0.5);
                if edge != o.ctx.strip.map(|_| (section, Some(place))) {
                    return Err(fail("Incorrect edge input for the selected bar style"));
                }
                match &spot.act {
                    Act::NextInputLanguage => language = true,
                    Act::Win10Tray => actions[0] = true,
                    Act::Toggle(What::Quick(Quick::Wifi)) => actions[1] = matches!(spot.alt, Act::Open(What::Menu(Menu::Status(StatusPart::Network)))),
                    Act::Toggle(What::Home) => actions[2] = true,
                    Act::Toggle(What::Quick(Quick::Volume)) => actions[3] = matches!(spot.alt, Act::Open(What::Menu(Menu::Status(StatusPart::Volume)))),
                    Act::App(id) => {
                        let expected = apps.x + views::bar::dock_span(apps.h, &st.cfg.bar) / 2.0 + (app_buttons as f32 + 1.0) * st.cfg.bar.slot_width();
                        if (r.cx() - expected).abs() > 0.1 || spot.pic.as_ref() != Some(id) {
                            return Err(fail("App and icon do not match"));
                        }
                        app_buttons += 1;
                    }
                    _ => {}
                }
            }
        }
        if language != (o.ctx.w >= 870.0 && st.cfg.bar.show_language) {
            return Err(fail("Incorrect input language button visibility"));
        }
        if !actions.iter().all(|v| *v) || app_buttons != o.ctx.apps.min(st.tasks_on(o.ctx.monitor).len()) {
            return Err(fail("Missing app, tray, quick settings, clock or volume button"));
        }
        let x = apps.x + views::bar::dock_span(apps.h, &st.cfg.bar) / 2.0;
        let (hit, Some(place)) = o.hit(&st, x, apps.cy()).ok_or_else(|| fail("Start is outside hit region"))? else { return Err(fail("Start has no click action")) };
        if hit != slot || !o.spot(hit, place).is_some_and(|(s, _)| matches!(s.act, Act::Toggle(What::Start))) {
            return Err(fail("Start is not under its icon"));
        }
        let start = o.spot(hit, place).unwrap().1;
        let spots = &o.surface(slot).unwrap().page.out.spots;
        for (i, pair) in spots.windows(2).enumerate() {
            let mid = apps.x + (pair[0].r.cx() + pair[1].r.cx()) * 0.5;
            for (dx, which) in [(-0.25, i), (0.25, i + 1)] {
                let button = (slot, Some(crate::surface::Place::Chrome(which)));
                for y in [apps.cy(), apps.bottom() - 0.5] {
                    if o.hit(&st, mid + dx, y) != Some(button) {
                        return Err(fail("Incorrect hit between dock buttons"));
                    }
                }
                if o.hit(&st, mid + dx, o.ctx.h - 0.5) != o.ctx.strip.map(|_| button) {
                    return Err(fail("Incorrect hit below adjacent dock buttons"));
                }
            }
        }
        for effect in smooth_core::config::IconEffect::ALL {
            st.cfg.bar.icon_effect = *effect;
            o.with(&st, motion, slot, |cx, surface| -> Result<()> {
                for place in surface.page.order() {
                    if let Some(id) = surface.page.spot(place).and_then(|s| s.pic.clone()) {
                        surface.page.hover(cx, &surface.what, Some(place))?;
                        surface.page.poke(cx, &id, Poke::Down)?;
                        surface.page.poke(cx, &id, Poke::Up)?;
                        surface.page.poke(cx, &id, Poke::Select)?;
                    }
                }
                surface.page.hover(cx, &surface.what, None)?;
                Ok(())
            })
            .ok_or_else(|| fail("Missing app buttons"))??;
        }
        st.cfg.bar.icon_effect = Default::default();
        o.with(&st, motion, slot, |cx, surface| -> Result<()> {
            let page = &mut surface.page;
            page.hover(cx, &surface.what, Some(place))?;
            page.press(cx, place, Some((x - apps.x, apps.h / 2.0)))?;
            page.poke(cx, "start:", Poke::Down)?;
            page.poke(cx, "start:", Poke::Up)?;
            page.press(cx, place, None)?;
            page.hover(cx, &surface.what, None)?;
            Ok(())
        })
        .ok_or_else(|| fail("App surface disappeared"))??;
        let mut pages = vec![What::Start, What::Home];
        pages.extend([Quick::Main, Quick::Wifi, Quick::Volume, Quick::Sound, Quick::Bluetooth, Quick::Power].map(What::Quick));
        pages.extend([Island::Cpu, Island::Memory, Island::Disk, Island::Network, Island::Apps, Island::Wallpaper, Island::Github].map(What::Widget));
        pages.extend(views::settings::pages().map(What::Settings));
        for what in pages {
            let from = if what == What::Start { start } else { status };
            let panel = Panel { what: what.clone(), from, monitor: monitor.id };
            let shown = Shown { panel: Some(panel), ..Default::default() };
            o.refresh(&st, motion, &shown, views::topic::VIEW)?;
            if o.blur_regions().iter().any(|&(x, y, r, b, _)| {
                !Island::ALL.iter().any(|&i| {
                    o.island(i).is_some_and(|island| {
                        let p = crate::surface::px(island, o.scale);
                        (x, y, r, b) == (p.x as i32, p.y as i32, p.right() as i32, p.bottom() as i32)
                    })
                })
            }) {
                return Err(fail("Glass extended to a menu or a gap"));
            }
            let target = if crate::overlay::in_the_middle(&what) { Slot::Sheet } else { Slot::Pop };
            let r = o.surface(target).ok_or_else(|| fail("Missing panel surface"))?.rect;
            if what == What::Start && (r.cx() - o.ctx.w / 2.0).abs() > 0.1 {
                return Err(fail("Start menu is off centre"));
            }
            if ![r.x, r.y, r.w, r.h].iter().all(|v| v.is_finite()) || r.x < 0.0 || r.y < 0.0 || r.right() > o.ctx.w + 0.1 || r.bottom() > o.ctx.h + 0.1 {
                return Err(fail(&format!("Panel outside display: {what:?} {r:?}")));
            }
            if what == What::Quick(Quick::Sound) {
                let page = &o.surface(target).ok_or_else(|| fail("Missing mixer"))?.page;
                let saved = st.sound.sessions.iter().find(|s| s.muted).ok_or_else(|| fail("Missing muted fixture"))?;
                if !page.order().iter().filter_map(|place| page.spot(*place)).any(|spot| matches!(&spot.act, Act::Slide(Slide::App(exe)) if *exe == saved.exe) && spot.value == saved.volume) {
                    return Err(fail("Muted application lost its stored level"));
                }
            }
            if what == What::Quick(Quick::Volume) {
                let mut controls = [false; 5];
                for place in o.surface(target).unwrap().page.order() {
                    let (spot, b) = o.spot(target, place).ok_or_else(|| fail("Missing volume control"))?;
                    if spot.label.is_empty() || !r.contains(b.cx(), b.cy()) || o.hit(&st, b.cx(), b.cy()) != Some((target, Some(place))) {
                        return Err(fail(&format!("Bad volume target {} {b:?}", spot.label)));
                    }
                    match spot.act {
                        Act::Mute => controls[0] = true,
                        Act::VolumeStep(-1) => controls[1] = true,
                        Act::VolumeStep(1) => controls[2] = true,
                        Act::Slide(Slide::Volume) => controls[3] = b.w > 64.0,
                        Act::Open(What::Quick(Quick::Sound)) => controls[4] = true,
                        _ => {}
                    }
                }
                if !controls.into_iter().all(|v| v) {
                    return Err(fail("Missing quick volume controls"));
                }
            }
            o.with(&st, motion, target, |cx, surface| -> Result<()> {
                if matches!(what, What::Settings(Page::Motion | Page::Dock | Page::Search | Page::Bar | Page::General)) {
                    let mut sample = st.cfg.clone();
                    let mut tried = false;
                    for p in surface.page.order() {
                        let spot = surface.page.spot(p).ok_or_else(|| fail("Invalid settings item"))?;
                        if spot.label.trim().is_empty() {
                            return Err(fail("Unnamed setting"));
                        }
                        match &spot.act {
                            Act::PreviewIcon => tried = true,
                            Act::Set(f) if what == What::Settings(Page::Search) && ["4", "2", tr("Web results"), tr("Show account name")].contains(&spot.label.as_str()) => {
                                // Only the first "4" refers to columns. The final row choice is checked separately.
                                if spot.label != "4" || sample.search.columns != 4 {
                                    f(&mut sample);
                                }
                            }
                            Act::Set(f) if [tr("Input language"), tr("Audio visualizer"), tr("Now playing on the bar"), tr("Floating"), tr("Compact widgets"), "24"].contains(&spot.label.as_str()) => {
                                f(&mut sample)
                            }
                            Act::Set(f) if spot.label == tr("Pulse") || spot.label == tr("Roomy") => f(&mut sample),
                            _ => {}
                        }
                    }
                    if what == What::Settings(Page::Search) && (sample.search.columns != 4 || sample.search.rows != 2 || sample.search.web || sample.search.show_name) {
                        return Err(fail("Incorrect Start preferences"));
                    }
                    if what == What::Settings(Page::Bar) && (!sample.bar.compact_widgets || sample.bar.edge_gap != 24 || sample.bar.fit_taskbar) {
                        return Err(fail("Floating controls are not wired up"));
                    }
                    if what == What::Settings(Page::Bar) && (sample.bar.show_language || sample.bar.show_media) {
                        return Err(fail("Incorrect status or media setting"));
                    }
                    if what == What::Settings(Page::Motion) && (!tried || sample.bar.icon_effect != smooth_core::config::IconEffect::Pulse)
                        || what == What::Settings(Page::Dock) && sample.bar.slot != 48
                    {
                        return Err(fail("Dock settings are not wired up"));
                    }
                }
                surface.page.scroll(cx, &what, 2000.0)?;
                surface.page.scroll(cx, &what, -2000.0)?;
                Ok(())
            })
            .ok_or_else(|| fail("Panel lost while scrolling"))??;
            o.tick(Instant::now() + Duration::from_secs(2), &st.cfg.bar);
            // This diagnostic opens hundreds of panels without the app loop.
            // Drain the dispatcher so Composition can release retired surfaces.
            unsafe {
                use windows::Win32::UI::WindowsAndMessaging::*;
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = DispatchMessageW(&m);
                }
            }
        }
        o.refresh(&st, motion, &plain, views::topic::VIEW)?;
        o.tick(Instant::now() + Duration::from_secs(2), &st.cfg.bar);
    }
    // Desktop mode never changes the area used for the next window check.
    if let Some(area) = o.floating_area(&st) {
        let fitted = o.ctx.strip;
        for occupied in [false, true, false, true] {
            if !o.fit_to_windows(occupied) || o.fit_to_windows(occupied) || o.floating_area(&st) != Some(area) {
                return Err(fail("Unstable floating bar"));
            }
            o.refresh(&st, Motion { reduced: true, ..Default::default() }, &plain, views::topic::ALL)?;
            let r = o.island(Island::Apps).ok_or_else(|| fail("Missing app dock on desktop"))?;
            let (h, gap) = layout::bar_metrics(&st, o.ctx);
            if o.ctx.strip != if occupied { fitted } else { None }
                || (r.h - h).abs() > 0.1
                || (o.ctx.h - r.bottom() - gap).abs() > 0.1
                || !occupied && (r.h != views::bar::H || gap != f32::from(st.cfg.bar.edge_gap))
            {
                return Err(fail("Bad floating offset"));
            }
        }
    }
    // Auto-hide must leave the edge to other apps, including during a quick reversal.
    for hide in [smooth_core::config::Hide::Always, smooth_core::config::Hide::Covered] {
        let saved = st.cfg.bar.hide;
        st.cfg.bar.hide = hide;
        st.cfg.bar.floating();
        let mut floating = Overlay::new(gfx, &st, monitor)?;
        let motion = Motion::default();
        floating.refresh(&st, motion, &plain, views::topic::ALL)?;
        let apps = floating.island(Island::Apps).ok_or_else(|| fail("Missing floating dock"))?;
        let dock = floating.surface(Slot::Bar(Island::Apps)).ok_or_else(|| fail("Missing dock carrier"))?;
        dock.glass.defocus(4.0, true, Duration::from_millis(140), Duration::ZERO)?;
        dock.glass.defocus(0.0, false, Duration::ZERO, Duration::ZERO)?;
        for &effect in smooth_core::config::Entrance::ALL {
            st.cfg.bar.motion.show.effect = effect;
            st.cfg.bar.motion.hide.effect = effect;
            floating.step_aside(&st, motion, crate::overlay::Side::Gone);
            floating.handle(&st, motion, true);
            floating.tick(Instant::now() + Duration::from_secs(2), &st.cfg.bar);
            if !floating.handle_visible() {
                return Err(fail("Missing hidden bar indicator"));
            }
            floating.step_aside(&st, motion, crate::overlay::Side::Here);
            floating.handle(&st, motion, true);
            if floating.handle_visible() || floating.island(Island::Apps) != Some(apps) {
                return Err(fail("Indicator or position changed on reveal"));
            }
        }
        st.cfg.bar.motion = Default::default();
        for side in [crate::overlay::Side::Gone, crate::overlay::Side::Here, crate::overlay::Side::Gone] {
            floating.step_aside(&st, motion, side);
            if floating.ctx.strip.is_some() || floating.hit(&st, apps.cx(), floating.ctx.h - 0.5).is_some() || floating.hit(&st, apps.cx(), apps.cy()).is_some() != (side == crate::overlay::Side::Here)
            {
                return Err(fail("Hidden dock intercepted a click or failed to reveal"));
            }
        }
        floating.tick(Instant::now() + Duration::from_secs(2), &st.cfg.bar);
        st.cfg.bar.hide = saved;
    }
    // Drive the real media surface using the demo track. Never capture audio in this check.
    st.track = song;
    for (visible, spectrum, effects) in [(true, false, true), (true, true, true), (false, true, true), (true, true, false), (true, false, true)] {
        st.cfg.bar.show_media = visible;
        st.cfg.bar.visualizer = spectrum;
        st.look.animations = effects;
        o.refresh(&st, Motion::default(), &plain, views::topic::ALL)?;
        o.tick(Instant::now() + Duration::from_secs(2), &st.cfg.bar);
        if (st.pill(st.main) == crate::state::Pill::Media) != visible {
            return Err(fail("Incorrect media visibility"));
        }
        let present = o.island(Island::Pill).is_some();
        if o.has_wave() != (visible && spectrum && effects && present) {
            return Err(fail("Audio visualizer appeared or disappeared unexpectedly"));
        }
    }
    Ok(())
}

fn pick(st: &mut State, name: &str) -> Option<Vec<What>> {
    let page = |s: &str| views::settings::pages().find(|p| format!("{p:?}").to_lowercase() == s);
    let island = |s: &str| Island::ALL.iter().copied().find(|i| format!("{i:?}").to_lowercase() == s);
    Some(vec![match name {
        "bar" | "bar-tight" | "bar-banner" | "replacement" => {
            st.cfg.bar = Default::default();
            st.code = None;
            st.track = None;
            st.events.clear();
            st.weather = None;
            if name == "bar-banner" {
                st.toast = st.banner_sample();
            }
            if name == "bar-tight" {
                st.cfg.general.clock = smooth_core::config::Clock::H12;
                st.now = st.today().at(11 * 60 + 59);
                st.cfg.bar.side_gap = 32;
                st.cfg.bar.slot = 48;
                st.cfg.bar.icon_size = 32.;
                st.cfg.bar.hover_zoom = 20;
                st.cfg.bar.show_volume = true;
                st.input_language.1 = "ENG".into();
                st.promoted = vec!["Notes".into()];
            }
            st.tasks.retain(|t| t.id != "Notes" && t.id != "MSEdge");
            return Some(vec![]);
        }
        "home" => What::Home,
        "player" => What::Player,
        "menu-action" => What::Menu(Menu::EditQuick(Some(smooth_core::quick_actions::Tile::Bluetooth))),
        "menu-add-action" => {
            use smooth_core::quick_actions::{Edit, Tile};
            for tile in Tile::ALL {
                st.cfg.home.quick_actions.apply(Edit::Remove(tile));
            }
            What::Menu(Menu::EditQuick(None))
        }
        "menu-more-actions" => What::Menu(Menu::MoreQuick(4)),
        "hub-list" | "hub-many" | "hub-clearing" | "hub-custom" | "hub-empty-actions" | "hub-full" | "hub-system" => {
            if matches!(name, "hub-custom" | "hub-empty-actions" | "hub-full" | "hub-system") {
                use smooth_core::quick_actions::{Edit, Tile};
                let actions = &mut st.cfg.home.quick_actions;
                for tile in Tile::ALL {
                    actions.apply(Edit::Remove(tile));
                }
                if matches!(name, "hub-full" | "hub-system") {
                    let start = if name == "hub-system" { Tile::ALL.len() - smooth_core::quick_actions::MAX } else { 0 };
                    for &tile in Tile::ALL[start..].iter().take(smooth_core::quick_actions::MAX) {
                        actions.apply(Edit::Place(None, tile));
                    }
                } else if name == "hub-custom" {
                    for tile in [Tile::Power, Tile::Quiet, Tile::Mute, Tile::Display, Tile::Calendar, Tile::Networks, Tile::Sound] {
                        actions.apply(Edit::Place(None, tile));
                    }
                }
            }
            st.cfg.home.notifications = true;
            st.note_total = if name == "hub-list" { 7 } else { 175 };
            st.clearing_notes = name == "hub-clearing";
            st.notes = (1..=st.note_total.min(48))
                .map(|id| os::notify::Note {
                    revision: 0,
                    id,
                    app: "Mail".into(),
                    title: format!("Message {id}"),
                    body: "Example".into(),
                    at: views::bar::utc(st) - 60 * id as i64,
                    aumid: String::new(),
                    link: None,
                    face: None,
                })
                .collect();
            What::Home
        }
        "overview" | "overview-timer" => {
            st.home_overview = true;
            if name == "overview-timer" {
                st.timer = Some(Timer { total: 1500, ends: Instant::now() + Duration::from_secs(880), paused: None, focus: true });
            }
            What::Home
        }
        "overflow" | "overflow-drag" | "menu-tray-icon" | "menu-tray-bluetooth" => {
            if name == "overflow-drag" {
                st.tray_drag = Some(("example-2".into(), Some(TrayDrop::Pin)));
            }
            st.promoted = vec!["Notes".into()];
            st.background = vec![
                crate::win10::BackgroundIcon { key: "example-1".into(), name: "Bluetooth".into(), app: None },
                crate::win10::BackgroundIcon { key: "example-2".into(), name: "Edge".into(), app: Some("MSEdge".into()) },
            ];
            if name.starts_with("menu-tray") {
                st.cfg.bar.tray_pins = vec!["example-1".into(), "example-2".into()];
                st.cfg.bar.tray_double.push("example-2".into());
                What::Menu(Menu::TrayIcon(if name == "menu-tray-icon" { "example-2".into() } else { "example-1".into() }))
            } else {
                What::Quick(Quick::Tray)
            }
        }
        "confirm-session" => What::Menu(Menu::ConfirmSession(Session::ShutDown)),
        "confirm-end" => What::Menu(Menu::ConfirmEnd(std::sync::Arc::new(EndRequest { name: "Studio".into(), targets: vec![] }))),
        "menu-widget" => What::Menu(Menu::Block(Island::Cpu)),
        "menu-replace" => What::Menu(Menu::ReplaceQuick(smooth_core::quick_actions::Tile::Wifi)),
        "menu-options" => What::Menu(Menu::AppOptions("demo-1".into())),
        "menu-volume" => What::Menu(Menu::Status(StatusPart::Volume)),
        "menu-network" => What::Menu(Menu::Status(StatusPart::Network)),
        "menu-clock" => What::Menu(Menu::Status(StatusPart::Clock)),
        "menu-overflow" => What::Menu(Menu::Status(StatusPart::Tray)),
        "menu-status" => {
            return Some(
                [StatusPart::Start, StatusPart::Network, StatusPart::Power, StatusPart::Clock, StatusPart::Language, StatusPart::Volume, StatusPart::Weather, StatusPart::Tray]
                    .map(|p| What::Menu(Menu::Status(p)))
                    .to_vec(),
            )
        }
        "menu-blocks" => return Some(smooth_core::config::Bar::WIDGETS.into_iter().map(|b| What::Menu(Menu::Block(b))).collect()),
        "menu-note" => {
            pick(st, "notes")?;
            let n = st.notes.first_mut()?;
            n.aumid = "demo.calendar".into();
            What::Menu(Menu::Notification(n.id, n.revision))
        }
        "menu-index" => {
            st.cfg.search.all_apps = true;
            st.apps = "#ABCDEFGHIJKLMNOPQRSTUVWXYZАБВГДЕЁЖЗИЙКЛМНОПРСТУФХЦЧШЩЪЫЬЭЮЯ".chars().map(|key| os::apps::App { id: key.to_string(), name: key.to_string(), ..Default::default() }).collect();
            What::Menu(Menu::AppIndex)
        }
        "menu-panel" => What::Menu(Menu::Bar),
        "menu-no-apps" | "menu-no-status" => {
            st.cfg.bar.show_module(if name == "menu-no-apps" { Island::Apps } else { Island::Status }, false);
            What::Menu(Menu::Bar)
        }
        "menu-player" => {
            st.code = None;
            st.timer = None;
            st.events.clear();
            st.cfg.bar.show_media = true;
            What::Menu(Menu::Block(Island::Pill))
        }
        "power-ac" => {
            st.battery = Some(os::power::Battery { percent: 73, charging: true, plugged: true, saver: false, minutes: None });
            What::Quick(Quick::Power)
        }
        "saver" => {
            st.battery = Some(os::power::Battery { percent: 17, charging: false, plugged: false, saver: true, minutes: Some(46) });
            st.mode = Some(os::power::Mode::Efficiency);
            What::Quick(Quick::Power)
        }
        "month" => {
            st.month = true;
            st.tab = Tab::Todo;
            What::Home
        }
        "notes" | "notes-denied" | "notes-unavailable" | "notes-swipe" => {
            st.cfg.home.notifications = true;
            st.tab = Tab::Notes;
            st.note_status = match name {
                "notes-denied" => NoteStatus::Denied,
                "notes-unavailable" => NoteStatus::Unavailable,
                _ => NoteStatus::Ready,
            };
            if st.note_status != NoteStatus::Ready {
                st.notes.clear();
            } else if st.notes.is_empty() {
                st.notes = [("Календарь", "Встреча в 17:00", "Через 30 минут"), ("Загрузки", "Загрузка завершена", "Документ сохранён в папке загрузок")]
                    .into_iter()
                    .enumerate()
                    .map(|(i, (app, title, body))| os::notify::Note {
                        revision: 0,
                        id: i as u32 + 1,
                        app: app.into(),
                        title: title.into(),
                        body: body.into(),
                        aumid: String::new(),
                        face: None,
                        link: None,
                        at: os::util::now() - 60 * (i as i64 + 1),
                    })
                    .collect();
            }
            if name == "notes-swipe" {
                st.note_swipe = st.notes.first().map(|n| NoteSwipe { key: (n.id, n.revision), dx: 108.0, pad: false });
            }
            What::Home
        }
        "start-group" | "start-group-edit" | "start-group-duplicate" | "menu-groups" | "menu-assign" | "menu-group-remove" => {
            if !smooth_core::i18n::russian() {
                demo_shortcuts(st);
            }
            st.recent.clear();
            let project = tr("Projects");
            let reading = tr("Reading");
            let ids = st.pins().to_vec();
            st.cfg.bar.start_pins = Some(ids.clone());
            st.cfg.bar.name_group(None, project).ok()?;
            st.cfg.bar.name_group(None, reading).ok()?;
            for id in ids.iter().take(3).rev() {
                st.cfg.bar.assign_group(id, Some(project));
            }
            st.start_group = Some(project.into());
            st.cfg.search.numbered_pins = true;
            match name {
                "menu-groups" => What::Menu(Menu::Groups(None)),
                "menu-assign" => What::Menu(Menu::Groups(ids.first().cloned())),
                "menu-group-remove" => What::Menu(Menu::RemoveGroup(project.into())),
                "start-group" => What::Start,
                _ => {
                    // A suspended search must not present any live results in the editor.
                    st.drafts.insert(Field::Search, TextBox::new("Atlas"));
                    st.group_editor = Some(crate::start_groups::Editor { original: Some(project.into()), app: None });
                    st.field = Some(Field::GroupName);
                    st.drafts.insert(Field::GroupName, TextBox::new(if name == "start-group-duplicate" { reading } else { project }));
                    What::Start
                }
            }
        }
        "start-drag" | "start-reorder" => {
            st.recent.clear();
            st.cfg.search.all_apps = true;
            st.cfg.bar.start_pins = Some(st.apps.iter().take(4).map(|app| app.id.clone()).collect());
            let i = if name == "start-drag" { 5 } else { 3 };
            st.start_drag = Some((st.apps[i].id.clone(), Some(1)));
            What::Start
        }
        "start" => {
            if !smooth_core::i18n::russian() {
                demo_shortcuts(st);
            }
            st.recent.clear();
            What::Start
        }
        "search-list" => {
            // Fixed data keeps the diagnostic independent of the installed catalogue.
            let query = "Atlas";
            st.cfg.search.web = false;
            st.wins.clear();
            st.apps = (1..=128).map(|id| os::apps::App { id: format!("atlas-{id:03}"), name: format!("Atlas Studio {id:03}"), ..Default::default() }).collect();
            st.drafts.insert(Field::Search, TextBox::new(query));
            st.field = Some(Field::Search);
            st.results = crate::search::results(st, query);
            for (i, h) in st.results.iter_mut().enumerate() {
                h.icon = IconRef::Glyph([g::APPS, g::CALC, g::SETTINGS, g::PICTURE][i % 4]);
            }
            st.selected = st.results.len().saturating_sub(1);
            What::Start
        }
        "search" => {
            let query = if smooth_core::i18n::russian() { "бло" } else { "no" };
            st.drafts.insert(Field::Search, TextBox::new(query));
            st.field = Some(Field::Search);
            st.results = crate::search::results(st, query);
            st.selected = 0;
            What::Start
        }
        "code" => What::Code,
        "update" | "updating" | "updated" | "stuck" => {
            st.update = new_version(name != "updated");
            match name {
                "updating" => st.update.stage = Stage::Fetching(0.46),
                "stuck" => st.update.stage = Stage::Failed(tr("What arrived is not what was published").into()),
                _ => {}
            }
            What::Update
        }
        "clips" | "clips-pictures" | "clips-search" | "clips-empty" | "shot" | "pill-shot" => {
            copy(st);
            if name.ends_with("pictures") {
                st.sort = Sort::Pictures;
            }
            if name.ends_with("search") {
                st.drafts.insert(Field::Clips, TextBox::new("the"));
            }
            if name.ends_with("empty") {
                st.stash = Default::default();
            }
            st.field = Some(Field::Clips);
            st.clips = st.stash.find(st.draft(Field::Clips), st.sort);
            st.selected = st.newest();
            match name {
                "shot" => What::Shot,
                "pill-shot" => {
                    (st.track, st.code) = (None, None);
                    What::Island(Island::Pill)
                }
                _ => What::Clips,
            }
        }
        "find" | "find-sections" => {
            let query = if name == "find" { tr("Bar") } else { "" };
            st.drafts.insert(Field::Find, TextBox::new(query));
            st.field = Some(Field::Find);
            What::Settings(Page::Find)
        }
        "about" => {
            st.update = new_version(true);
            What::Settings(Page::About)
        }
        "newer" => {
            st.update = new_version(true);
            What::Home
        }
        "screen-widgets" => {
            let key = "1234567890abcdef";
            st.cfg.bar.own_layout(key, true);
            st.cfg.bar.show_on(Some(key), Island::Network, true);
            st.cfg.bar.show_on(Some(key), Island::Disk, true);
            st.cfg.bar.show_on(Some(key), Island::Wallpaper, false);
            st.cfg.bar.move_on(Some(key), Island::Disk, 0);
            st.cfg.bar.compact_on_set(Some(key), true);
            What::Settings(Page::Bar)
        }
        "drives-many" | "drives-missing" => {
            if name == "drives-many" {
                const GB: u64 = 1 << 30;
                st.stats.disks = ('A'..='Z').map(|letter| os::stats::Disk { letter, label: format!("Long volume name — {letter}"), total: 1024 * GB, free: 245 * GB, busy: 0.99 }).collect();
                st.cfg.bar.disk_letter = Some('D');
            } else {
                st.cfg.bar.disk_letter = Some('E');
                st.stats.disks.clear();
            }
            What::Widget(Island::Disk)
        }
        "switcher" => {
            st.local_switcher = true;
            st.field = Some(Field::Filter);
            What::Switcher
        }
        "switcher-many" | "switcher-filter" | "switcher-icons" | "switcher-list" => {
            st.local_switcher = true;
            st.field = Some(Field::Filter);
            if name == "switcher-filter" {
                st.drafts.insert(Field::Filter, TextBox::new("Notes"));
            }
            if name == "switcher-icons" {
                st.cfg.bar.window_preview = smooth_core::config::WindowPreview::Icons;
            }
            if name == "switcher-list" {
                st.cfg.bar.window_preview = smooth_core::config::WindowPreview::List;
            }
            st.switch.clear();
            for hwnd in 1001..=1041 {
                st.owner.insert(hwnd, "Notes".to_owned());
                let w = os::wins::Win { hwnd, title: format!("Notes · {:02}", hwnd - 1000), aumid: "Notes".into(), exe: String::new(), pid: 1, minimized: false, monitor: 1 };
                st.switch.push((&w).into());
                st.wins.push(w);
            }
            st.switch_index = if name == "switcher-icons" { 40 } else { 14 };
            What::Switcher
        }
        "windows" => What::Windows("Notes".into()),
        "windows-icons" | "windows-list" => {
            st.cfg.bar.window_preview = if name == "windows-icons" { smooth_core::config::WindowPreview::Icons } else { smooth_core::config::WindowPreview::List };
            What::Windows("Notes".into())
        }
        "media-preview" | "media-paused" => {
            let id = "MSEdge";
            st.players.push(os::media::Player { key: 1, app: id.into(), playing: name == "media-preview", can_play_pause: true, can_prev: true, can_next: true });
            st.owner.insert(401, id.into());
            st.wins.push(os::wins::Win { hwnd: 401, title: "Northern Lights – The Quiet Hours".into(), aumid: id.into(), exe: String::new(), pid: 1, minimized: true, monitor: 1 });
            What::Windows(id.into())
        }
        "carried" => What::Carried(61),
        "quick" => What::Quick(Quick::Main),
        "tray-quick" | "tray-pins" | "tray-bar" => {
            for (id, label) in [
                ("Microsoft.Windows.Explorer", "Explorer"),
                (r"C:\Windows\System32\notepad.exe", "Notepad"),
                (r"C:\Windows\System32\Taskmgr.exe", "Task Manager"),
                ("MSEdge", "Microsoft Edge"),
                (r"C:\Windows\System32\SnippingTool.exe", "Snipping Tool"),
                (r"C:\Windows\System32\mstsc.exe", "Remote Desktop"),
            ] {
                let Some(p) = crate::icons::load(id) else { continue };
                let i = st.tray.len();
                st.icons.borrow_mut().insert(format!("tray:{i}"), Some(Bitmap::new(p.w, p.h, p.bgra.clone())));
                let mut icon = os::tray::Icon::default();
                icon.tip = label.into();
                icon.pin_key = id.into();
                icon.image = Some(Arc::new(p));
                st.tray.push(icon);
                if matches!(i, 0 | 2 | 3) {
                    st.cfg.bar.toggle_tray_pin(id);
                }
            }
            match name {
                "tray-bar" => {
                    st.cfg.bar.order.retain(|i| !matches!(i, Island::Wallpaper | Island::Github | Island::Ai));
                    st.tasks.retain(|t| matches!(t.id.as_str(), "Microsoft.Windows.Explorer" | "MSEdge" | "Notes"));
                    st.code = None;
                    return Some(vec![]);
                }
                "tray-quick" => What::Quick(Quick::Main),
                _ => What::Quick(Quick::Tray),
            }
        }
        "wifi-vpn" | "wifi-vpn-off" | "wifi-vpn-busy" | "wifi-vpn-many" => {
            use os::vpn::{Profile, Status};
            st.wifi_ask = None;
            st.net.wifi = Some(name != "wifi-vpn-off");
            st.vpn.items = vec![Profile { name: "Office".into(), id: 1, shared: false, status: Status::Offline }, Profile { name: "Studio".into(), id: 2, shared: false, status: Status::Online(3) }];
            if name == "wifi-vpn-busy" {
                st.vpn_pending = Some(1);
            }
            if name == "wifi-vpn-many" {
                for id in 3..23 {
                    st.vpn.items.push(Profile { name: format!("Office {id} · Network services"), id, shared: true, status: Status::Offline });
                }
            }
            What::Quick(Quick::Wifi)
        }
        "wifi" => What::Quick(Quick::Wifi),
        "wifi-valid" | "wifi-short" => {
            st.field = Some(Field::WifiPassword);
            st.wifi_remember = name == "wifi-valid";
            st.drafts.insert(Field::WifiPassword, smooth_core::edit::TextBox::new(if st.wifi_remember { "example data" } else { "short" }));
            What::Quick(Quick::Wifi)
        }
        "wifi-joining" => {
            st.wifi_ask = None;
            st.net.joining = Some("Library".into());
            st.net.networks[1].unsupported = true;
            What::Quick(Quick::Wifi)
        }
        "wifi-denied" => {
            st.net.issue = Some(os::net::Issue::Radio(os::net::Device::Wifi));
            What::Quick(Quick::Wifi)
        }
        "bluetooth-pending" => {
            st.net.switching = Some(os::net::Device::Bluetooth);
            What::Quick(Quick::Bluetooth)
        }
        "bluetooth" => What::Quick(Quick::Bluetooth),
        "mixer" | "mixer-empty" => {
            st.mixer = true;
            if name == "mixer-empty" {
                st.sound.sessions.clear();
            }
            What::Quick(Quick::Main)
        }
        "volume" | "volume-muted" | "volume-off" | "volume-long" => {
            st.sound.muted = name == "volume-muted";
            if name == "volume-off" {
                st.sound = Default::default();
            } else if name == "volume-long" {
                st.sound.devices[0].name = "Наушники (Realtek High Definition Audio USB Audio Device)".into();
                st.sound.volume = 1.0;
            }
            What::Quick(Quick::Volume)
        }
        "sound" => What::Quick(Quick::Sound),
        "power" => What::Quick(Quick::Power),
        "weather" => What::Weather,
        "menu-projects" | "menu-sites" => {
            use os::jump::{Entry as Jump, Kind as Action, Request, Section};
            let browser = name == "menu-sites";
            let group = if browser { tr("Frequent") } else { tr("Recent projects") };
            let examples = if browser {
                [("Rust", "rust-lang.org"), ("Visual Studio Code", "code.visualstudio.com"), ("Vivaldi Community", "vivaldi.net"), ("GitHub", "github.com"), ("MDN Web Docs", "developer.mozilla.org")]
            } else {
                [("smooth-win10", ""), ("velox-terminal", ""), ("atlas", ""), ("desktop-widgets", ""), ("ui-kit", "")]
            };
            let mut rows: Vec<_> =
                examples.into_iter().map(|(name, detail)| Arc::new(Jump::preview(Section::Named(group.into()), if browser { Action::Page } else { Action::Folder }, name, detail))).collect();
            if !browser {
                rows.push(Arc::new(Jump::preview(Section::Recent, Action::Document, "Cargo.toml", "")));
            }
            rows.push(Arc::new(Jump::preview(Section::Tasks, Action::NewWindow, tr("New window"), "")));
            st.jumps = Some(JumpList { id: "Notes".into(), request: Arc::new(Request::new("Notes", "", r"D:\Example\Notes.exe")?), rows, loading: false });
            What::Menu(Menu::App("Notes".into()))
        }
        "menu" => What::Menu(Menu::App("Notes".into())),
        "menu-start" => What::Menu(Menu::StartApp("Notes".into())),
        "menu-uninstall" => What::Menu(Menu::Uninstall("Notes".into())),
        "tip" => What::Tip("Visual Studio Code".into()),
        "tip-long" => What::Tip("Notes · 27 — Projects / December / Windows — Planned improvements for this workspace".into()),
        "welcome0" => What::Welcome(0),
        "welcome1" => What::Welcome(1),
        "welcome2" => What::Welcome(2),
        _ => match name.split_once('-') {
            Some(("settings", p)) => {
                st.code = None;
                What::Settings(page(p)?)
            }
            Some(("widget", i)) => What::Widget(island(i)?),
            Some(("pill", mode)) => {
                if mode != "music" {
                    st.track = None;
                }
                let soon = Instant::now() + Duration::from_secs(60);
                match mode {
                    "attention" => {
                        st.cfg.alerts.window_attention = true;
                        st.cfg.home.notifications = true;
                        st.cfg.alerts.in_pill = true;
                        st.cfg.bar.show_module(Island::Pill, true);
                        st.notes.clear();
                        st.toast = st.attention_hint(*st.attention.get(&61)?, os::util::now());
                    }
                    "toast" => {
                        let note = os::notify::Note {
                            id: 304,
                            revision: 1,
                            app: smooth_core::i18n::tr("Calendar").into(),
                            aumid: String::new(),
                            title: smooth_core::i18n::tr("Team meeting").into(),
                            body: smooth_core::i18n::tr("Starts in 15 minutes").into(),
                            at: os::util::now(),
                            face: None,
                            link: None,
                        };
                        st.toast = Some(Toast { note, until: soon, to: To::Sender });
                    }
                    "agent" => st.agents = Some(vec![agent("Dark theme for the settings", Phase::Question)]),
                    "agents" => st.agents = Some(vec![agent("Dark theme for the settings", Phase::Working), agent("Release notes", Phase::Working)]),
                    "code" => {}
                    "volume" => st.volume_until = Some(soon),
                    "timer" => st.timer = Some(Timer { total: 1500, ends: Instant::now() + Duration::from_secs(1112), paused: None, focus: true }),
                    _ => {}
                }
                st.cfg.alerts.agents = Agents::All;
                if mode != "code" {
                    st.code = None;
                }
                if mode == "next" {
                    st.events[0].start = st.now + 720;
                }
                What::Island(Island::Pill)
            }
            _ => return None,
        },
    }])
}

/// Somebody has been copying for a while; the pictures are the ones Windows comes with.
fn copy(st: &mut State) {
    let utc = os::util::now();
    let mut put = |k, ago, p| {
        st.stash.push(k, utc - ago, p);
    };
    let mut at = 86400 * 3;
    for (i, name) in [
        "Screen\\img105",
        "Wallpaper\\ThemeB\\img25",
        "Wallpaper\\ThemeC\\img30",
        "Screen\\img104",
        "Wallpaper\\ThemeD\\img33",
        "Wallpaper\\ThemeA\\img21",
        "Wallpaper\\Windows\\img19",
        "Screen\\img101",
    ]
    .into_iter()
    .enumerate()
    {
        let path = format!("C:\\Windows\\Web\\{name}.jpg");
        if let Ok(Pixels { w, h, .. }) = os::image::load(&path, 4096) {
            let bytes = std::fs::metadata(&path).map_or(0, |m| m.len());
            put(StashKind::Image(path), at, Some(Picture { w, h, bytes, shot: i % 2 == 1 }));
            at /= 3;
        }
    }
    put(StashKind::Text("#2f7cf6".into()), 400, None);
    put(
        StashKind::Text("The harbour office opens at eight. Bring the blue folder and both sets of keys, and ask for the tide table at the desk.\n\nThe boat leaves from the second pier.".into()),
        200,
        None,
    );
    put(StashKind::Files(vec![r"C:\Windows\notepad.exe".into(), r"C:\Windows\win.ini".into()]), 120, None);
    put(StashKind::Text("https://www.rust-lang.org/learn".into()), 50, None);
    if let Some(i) = st.stash.items.iter().find(|i| i.shot()) {
        st.shot = Some(Shot { id: i.id, until: Instant::now() + Duration::from_secs(60), away: false });
    }
}

/// The parts of views, each in a file of its own and without the glass, for putting them together elsewhere.
/// `layers.json` says where everything goes. A view can have a value: `pill-volume:0.4`, `search:timer 10`.
fn layers(gfx: &Raster, demo: impl Fn() -> State, mut icons: std::collections::HashMap<String, Option<Rc<Bitmap>>>, dir: &std::path::Path, names: &[&String], scale: f32) -> Result<()> {
    let _ = std::fs::create_dir_all(dir);
    let sh = &gfx.shared;
    let four = |r: Rect| serde_json::json!([r.x, r.y, r.w, r.h]);
    let hex = |c: Color| serde_json::json!([c.r, c.g, c.b, c.a]);
    let mut all = serde_json::Map::new();
    for (n, full) in names.iter().enumerate() {
        let (name, value) = full.split_once(':').unwrap_or((full, ""));
        let mut st = demo();
        let Some(list) = pick(&mut st, name) else {
            eprintln!("unknown view: {name}");
            continue;
        };
        let number = value.parse::<f32>().ok();
        match (name, number) {
            ("pill-volume", Some(v)) => st.sound.volume = v,
            ("pill-timer", Some(v)) => st.timer = Some(Timer { total: 600, ends: Instant::now(), paused: None, focus: false }).map(|t| Timer { ends: t.ends + Duration::from_secs_f32(v), ..t }),
            ("switcher", Some(v)) => {
                st.switch.truncate(6);
                st.switch_index = (v as usize).min(st.switch.len().saturating_sub(1));
            }
            ("search", _) if !value.is_empty() => {
                st.drafts.insert(Field::Search, TextBox::new(value));
                st.results = crate::search::results(&st, value);
                st.selected = 0;
            }
            _ => {}
        }
        let mut ctx = Ctx { strip: None, apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
        let whole = list.is_empty();
        let parts: Vec<(What, Rect)> = if whole {
            layout::islands(&st, sh, &mut ctx, None).into_iter().map(|(i, r)| (What::Island(i), r)).collect()
        } else {
            let s = views::size(&st, sh, ctx, &list[0]);
            vec![(list[0].clone(), rect(0.0, 0.0, s.0, s.1))]
        };
        for (what, r) in parts {
            let key = match &what {
                What::Island(i) if whole => format!("{full}/{}", format!("{i:?}").to_lowercase()),
                _ => full.to_string(),
            };
            let file = |k: &str| format!("{n}{}{k}.png", if whole { key.rsplit('/').next().unwrap_or("") } else { "" });
            let mut out = Out::default();
            // Twice: the first time finds out which pictures are needed.
            for _ in 0..2 {
                for (id, icon) in &icons {
                    st.icons.borrow_mut().insert(id.clone(), icon.clone());
                }
                let (w, h) = ((r.w * scale).ceil() as u32, (r.h * scale).ceil() as u32);
                let bgra = gfx.offscreen(w, h, scale, |p| {
                    p.inner(rect(0.0, 0.0, r.w, r.h), |p| {
                        let mut ui = Ui::new(p, &st, ctx);
                        views::draw(&mut ui, &what);
                        out = ui.out;
                    });
                    if let Some((a, h)) = out.body {
                        p.clip(a);
                        p.inner(rect(a.x, a.y, a.w, h), |p| {
                            let mut ui = Ui::new(p, &st, ctx);
                            views::body(&mut ui, &what);
                            st.wanted.borrow_mut().extend(ui.out.start_icons.into_iter().flat_map(|tile| tile.pending));
                        });
                        p.unclip();
                    }
                })?;
                os::image::save_png(&dir.join(file("")), &Pixels { w, h, bgra })?;
                for k in st.wanted.borrow_mut().drain() {
                    icons.entry(k.clone()).or_insert_with(|| crate::icons::load(&k).map(|p| Bitmap::new(p.w, p.h, p.bgra)));
                }
            }
            let mut sprites = vec![];
            for (i, s) in out.sprites.iter().enumerate() {
                let (w, h) = ((s.r.w * scale * 1.5).ceil() as u32, (s.r.h * scale * 1.5).ceil() as u32);
                let bgra = gfx.offscreen(w, h, scale * 1.5, |p| draw_sprite(p, &st.pal, &s.draw, p.area()))?;
                let name = file(&format!("-{i}"));
                os::image::save_png(&dir.join(&name), &Pixels { w, h, bgra })?;
                sprites.push(serde_json::json!({ "key": s.key, "at": four(s.r), "file": name }));
            }
            let view = serde_json::json!({
                "file": file(""), "at": four(r), "radius": views::radius(&what, r.h, &st.cfg.bar), "sprites": sprites,
                "ring": out.ring.map(|(r, q)| serde_json::json!([r.x, r.y, r.w, r.h, q])),
                "wave": out.wave.map(|(r, c)| serde_json::json!({ "at": four(r), "colour": hex(c) })),
                "caret": out.caret.map(four),
                "windows": out.thumbs.iter().map(|(h, r)| serde_json::json!({ "id": h, "at": four(*r) })).collect::<Vec<_>>(),
                "spots": out.spots.iter().map(|s| serde_json::json!({ "name": s.label, "at": four(s.r) })).collect::<Vec<_>>(),
            });
            all.insert(key, view);
        }
        let p = &st.pal;
        all.insert("palette".into(), serde_json::json!({ "accent": hex(p.accent), "text": hex(p.text), "dim": hex(p.dim), "rim": hex(p.rim), "top": hex(p.tint.0), "bottom": hex(p.tint.1) }));
    }
    let _ = std::fs::write(dir.join("layers.json"), serde_json::Value::Object(all).to_string());
    Ok(())
}

fn new_version(newer: bool) -> Update {
    let own = Version::own();
    let item = |t: &str| Note::Item(t.into());
    let notes = vec![
        Note::Head("New".into()),
        item("Smooth updates itself: the pill tells when there is a new version, one click brings it."),
        item("Windows can be moved to another screen by dragging their preview."),
        Note::Head("Better".into()),
        item("Alt+Tab lays windows out wider than tall."),
        item("Notifications show the picture of whoever wrote."),
    ];
    let version = if newer { Version(own.0, own.1 + 1, 0) } else { own };
    let release = Release { version, notes, url: String::new(), api: String::new(), size: 1, sum: String::new(), page: String::new() };
    Update { release: Some(release), stage: Stage::Rest, looked: Some(Date::new(2026, 5, 14).at(16 * 60)) }
}

fn agent(title: &str, phase: Phase) -> Agent {
    Agent { id: title.into(), title: title.into(), project: "Notes".into(), run: String::new(), phase }
}

fn glass(p: &mut Painter, st: &State, r: Rect, radius: f32, bar: bool) {
    let matched = st.cfg.bar.adaptive_background.then_some(if st.pal.dark { 0x2e2e33 } else { 0xf4f5f7 });
    let finish = crate::material::finish(st, bar.then_some(Island::Apps));
    let c = crate::material::surface(st, finish, matched);
    if finish.glass == smooth_core::config::Glass::Solid {
        p.fill(r, radius, c.solid);
    }
    p.fill(r, radius, c.tint.0);
    p.stroke(r, radius, 1.0, c.rim);
}

/// One view the way the compositor would show it.
#[derive(Clone, Copy)]
struct Preview {
    hint: bool,
    hover: bool,
    scroll: u16,
}

// Flatten the temporary composition layers for software previews and
// layout checks, without needing a live Start window or capturing input.
fn preview_start_drop(ui: &mut Ui) {
    use views::start::{columns, pin_face, projected, visible_pins, TILE};
    let st = ui.st;
    let Some((id, Some(to))) = &st.start_drag else {
        return;
    };
    let pins = visible_pins(st);
    let from = pins.iter().position(|k| k == id);
    let width = ui.p.area().w;
    let cols = columns(st, width);
    let cell = width / cols as f32;
    let at = |i: usize| rect((i % cols) as f32 * cell, (i / cols) as f32 * TILE, cell, TILE);
    ui.p.fill(at(*to).inset(5., 4.), 10., st.pal.accent.alpha(0.18));
    let ctx = ui.ctx;
    for (i, key) in pins.iter().enumerate() {
        if let Some(slot) = projected(i, from, Some(*to)) {
            ui.p.inner(at(slot), |p| pin_face(&mut Ui::new(p, st, ctx), key));
        }
    }
    let tile = crate::ui::TileIcon::new(st, id, at(*to).center(44., 44.).offset(0., -5.));
    if let Some(b) = &tile.image {
        ui.p.image_fit(b, tile.frame, 0.94);
    } else {
        draw_sprite(ui.p, &st.pal, &crate::ui::Drawn::Window, tile.frame);
    }
    st.wanted.borrow_mut().extend(tile.pending);
}

fn view(p: &mut Painter, st: &State, ctx: Ctx, w: &What, r: Rect, preview: Preview) -> Out {
    let mut out = Out::default();
    p.inner(r, |p| {
        let mut ui = Ui::new(p, st, ctx);
        views::draw(&mut ui, w);
        out = ui.out;
        if let Some((r, q)) = out.ring {
            p.stroke(r, q, 2.0, st.pal.accent);
        }
        let lens = if preview.hover && *w == What::Island(Island::Apps) && st.cfg.bar.magnify { out.sprites.iter().rfind(|s| s.magnify).map(|s| s.r.cx()) } else { None };
        for s in &out.sprites {
            let r = if let Some(x) = lens.filter(|_| s.magnify) {
                let t = (1.0 - (s.r.cx() - x).abs() / (st.cfg.bar.slot_width() * 1.45)).max(0.0);
                let scale = 1.0 + (st.cfg.bar.growth() - 1.0) * t * t * (3.0 - 2.0 * t);
                let lift = if (s.r.cx() - x).abs() < 0.01 { views::bar::lift(r.h, &st.cfg.bar) } else { 0.0 };
                s.r.center(s.r.w * scale, s.r.h * scale).offset(0.0, -lift)
            } else {
                s.r
            };
            draw_sprite(p, &st.pal, &s.draw, r);
        }
        if let Some((r, c)) = out.wave {
            for i in 0..5 {
                let h = r.h * [0.45, 0.8, 1.0, 0.6, 0.3][i];
                p.fill(rect(r.x + i as f32 * 5.6, r.cy() - h / 2.0, 3.4, h), 1.7, c);
            }
        }
        if let Some((r, t, s)) = &out.marquee {
            p.text(t, *r, *s);
        }
        if let Some(r) = out.caret {
            p.fill(r, 0.8, st.pal.accent);
        }
        for (_, r) in &out.thumbs {
            p.fill_gradient(*r, 9.0, &[(0.0, rgb(0x2b3350)), (1.0, rgb(0x10131f))], false);
        }
        if let Some((r, h)) = out.body {
            let offset = f32::from(preview.scroll).min((h - r.h).max(0.0));
            p.clip(r);
            p.inner(rect(r.x, r.y - offset, r.w, h), |p| {
                let mut ui = Ui::new(p, st, ctx);
                views::body(&mut ui, w);
                preview_start_drop(&mut ui);
                let o = ui.out;
                st.wanted.borrow_mut().extend(o.start_icons.into_iter().flat_map(|tile| tile.pending));
                if let Some((r, q)) = o.ring {
                    p.stroke(r, q, 2.0, st.pal.accent);
                }
                if let Some(c) = o.caret {
                    p.fill(c, 0.8, st.pal.accent);
                }
            });
            p.unclip();
            if matches!(w, What::Settings(_)) && h > r.h {
                p.fill(rect(r.right() - 5.0, r.y + offset * r.h / h, 3.0, (r.h * r.h / h).max(24.0).min(r.h)), 1.5, st.pal.faint.alpha(st.pal.faint.a * 0.72));
            }
        }
    });
    out
}
fn paint(gfx: &Raster, st: &State, list: &[What], scale: f32, (width, height): (f32, f32), strip: Option<f32>, preview: Preview) -> Result<(u32, u32, Vec<u8>)> {
    let sh = &gfx.shared;
    let mut ctx = Ctx { strip: strip.filter(|_| st.cfg.bar.fit_taskbar), apps: if list.first() == Some(&What::Widget(Island::Apps)) { 2 } else { 10 }, monitor: 1, w: width, h: height };
    let (w, h) = match list.first() {
        None => {
            let base = strip.map_or(62.0 + f32::from(st.cfg.bar.edge_gap), |h| h + 40.0);
            let extra = if st.notice(ctx.monitor).is_some() {
                60.
            } else if preview.hint {
                20.
            } else {
                0.
            };
            (width, base + extra)
        }
        Some(x) => {
            let s = views::size(st, sh, ctx, x);
            (s.0 + 80.0, s.1 + 80.0)
        }
    };
    let (pw, ph) = ((w * scale).round() as u32, (h * scale).round() as u32);
    let px = gfx.offscreen(pw, ph, scale, |p| {
        match &st.wallpaper {
            Some(b) => p.image(b, p.area(), 0.0, 1.0),
            None if strip.is_some() && list.is_empty() => p.fill(p.area(), 0.0, Color::BLACK),
            None => p.fill(p.area(), 0.0, if st.pal.dark { rgb(0x101010) } else { rgb(0xbcbcbc) }),
        }
        match list.first() {
            None => {
                if let Some(strip) = strip {
                    // Show exactly where a maximised window ends.

                    let above = rect(0.0, 0.0, w, h - strip);
                    let edge = if st.pal.dark { rgb(0x2e2e33) } else { rgb(0xf4f5f7) };
                    p.fill(above, 0.0, edge);
                    let label = if smooth_core::i18n::russian() { "Развёрнутое окно" } else { "Maximised window" };
                    Ui::new(p, st, ctx).text(label, above.inset(14.0, 0.0), 12.0, 400, st.pal.dim);
                }
                let all = layout::islands(st, sh, &mut ctx, None);
                for (i, r) in all {
                    let r = r.offset(0.0, h - ctx.h);
                    let what = What::Island(i);
                    glass(p, st, r, views::radius(&what, r.h, &st.cfg.bar), true);
                    let out = view(p, st, ctx, &what, r, preview);
                    if preview.hint {
                        let spot = out.spots.iter().rev().find(|s| if preview.hover { matches!(s.act, Act::App(_)) } else { matches!(s.act, Act::Toggle(What::Quick(Quick::Power))) });
                        if let Some(s) = spot {
                            let what = What::Tip(s.tip.clone().unwrap_or_else(|| s.label.clone()));
                            let anchor = s.r.offset(r.x + s.tip_dx, r.y + ctx.h - h);
                            let tip = layout::tooltip(st, ctx, anchor, views::size(st, sh, ctx, &what)).offset(0.0, h - ctx.h);
                            glass(p, st, tip, views::radius(&what, tip.h, &st.cfg.bar), false);
                            view(p, st, ctx, &what, tip, preview);
                        }
                    }
                }
            }
            Some(x) => {
                let r = rect(40.0, 40.0, w - 80.0, h - 80.0);
                glass(p, st, r, views::radius(x, r.h, &st.cfg.bar), false);
                view(p, st, ctx, x, r, preview);
            }
        }
    })?;
    Ok((pw, ph, px))
}

/// A made-up day, so that every view has something to show.
/// Use the same Windows 10 utilities in all Start previews.
fn demo_shortcuts(st: &mut State) {
    let windows = std::env::var("SystemRoot").unwrap_or_default();
    // The title, application identity and icon must refer to the same utility.
    st.apps[5].target = format!(r"{windows}\System32\charmap.exe");
    st.apps[5].id = st.apps[5].target.clone();
    st.apps[6].target = format!(r"{windows}\System32\SnippingTool.exe");
    st.apps[6].id = st.apps[6].target.clone();
    let labels = if smooth_core::i18n::polish() {
        ["Eksplorator plików", "Notatnik", "Kalkulator", "Paint", "Wiersz polecenia", "Tablica znaków", "Narzędzie Wycinanie", "Ustawienia"]
    } else if smooth_core::i18n::russian() {
        ["Проводник", "Блокнот", "Калькулятор", "Paint", "Командная строка", "Таблица символов", "Ножницы", "Параметры"]
    } else {
        ["File Explorer", "Notepad", "Calculator", "Paint", "Command Prompt", "Character Map", "Snipping Tool", "Settings"]
    };
    for (app, label) in st.apps.iter_mut().zip(labels) {
        app.name = label.into();
    }
}

fn demo(dark: bool, wall: Option<&str>, accent: Option<Color>) -> State {
    let mut cfg = Config::default();
    cfg.general.name = "Ada".into();
    use smooth_core::config::Lang;
    cfg.general.language = if smooth_core::i18n::russian() {
        Lang::Ru
    } else if smooth_core::i18n::polish() {
        Lang::Pl
    } else {
        Lang::En
    };
    cfg.bar.order = vec![Island::Wallpaper, Island::Github, Island::Cpu, Island::Memory, Island::Status, Island::Pill, Island::Apps, Island::Ai, Island::Disk];
    cfg.weather.town = Some(Town { name: "Kraków".into(), region: "Małopolskie, Polska".into(), lat: 50.0, lon: 20.0 });
    cfg.feeds.github = "ada".into();
    cfg.bar.hidden_apps = vec!["Hidden".into()];
    let mut st = State::new(cfg, os::util::SystemLook::preview(dark));
    st.display_keys.insert(1, "1234567890abcdef".to_string());
    st.monitor = 1;
    st.main = 1;
    st.note_status = NoteStatus::Ready;
    let day = Date::new(2026, 5, 14);
    (st.now, st.day) = (day.at(16 * 60 + 29), day);
    st.user = "Ada Nowak".into();
    let picture = match wall {
        Some(f) => os::image::load(f, if accent.is_some() { 4096 } else { 480 }).ok(),
        None => None,
    };
    if let (None, Some(a)) = (&picture, accent) {
        st.accent = a;
        st.cfg.bar.order.retain(|i| *i != Island::Wallpaper);
    }
    if let Some(mut p) = picture {
        match accent {
            Some(a) => {
                st.accent = a;
                st.cfg.bar.order.retain(|i| *i != Island::Wallpaper);
            }
            None => {
                st.accent = smooth_core::color::accent(&p.rgba()).unwrap_or(st.accent);
                p.blur(9);
            }
        }
        st.wallpaper = Some(Bitmap::new(p.w, p.h, p.bgra));
    }
    st.pal = Palette::new(dark, Color::parse(&st.cfg.look.accent).unwrap_or(st.accent), st.cfg.look.tint);
    let app = |id: &str, name: &str, t: &str| os::apps::App { id: id.into(), name: name.into(), target: t.into(), ..Default::default() };
    st.apps = vec![
        app("Microsoft.Windows.Explorer", "Explorer", ""),
        app("Microsoft.WindowsNotepad_8wekyb3d8bbwe!App", "Notepad", ""),
        app("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", "Calculator", ""),
        app("Microsoft.Paint_8wekyb3d8bbwe!App", "Paint", ""),
        app("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App", "Terminal", ""),
        app("MSEdge", "Microsoft Edge", ""),
        app("Notes", "Notes", ""),
        app("windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel", "Settings", ""),
    ];
    let notes = &mut st.apps[6];
    (notes.target, notes.remove) = (r"C:\Program Files\Notes\notes.exe".into(), Remove::Entry(Entry { name: "Notes".into(), ..Default::default() }));
    let ids: Vec<String> = st.apps.iter().map(|a| a.id.clone()).collect();
    // The sample app IDs cover both Windows 10 desktop and modern packaged apps.
    let windows = std::env::var("SystemRoot").unwrap_or_default();
    for (app, target) in st.apps.iter_mut().zip(["explorer.exe", "System32\\notepad.exe", "System32\\calc.exe", "System32\\mspaint.exe", "System32\\cmd.exe"]) {
        app.target = format!(r"{windows}\{target}");
    }
    st.taskbar_pins = ids[..5].to_vec();
    st.tasks = ids
        .iter()
        .enumerate()
        .map(|(i, id)| Task { id: id.clone(), windows: if i % 2 == 0 { (0..1 + i as isize / 3).map(|k| (i * 10) as isize + k + 1).collect() } else { vec![] }, pinned: i < 5 })
        .collect();
    for t in &st.tasks {
        for w in &t.windows {
            st.owner.insert(*w, t.id.clone());
            let title = match w {
                1 => "Pictures",
                21 => "Calculator",
                41 => "cargo build",
                42 => "~/projects",
                61 => "Packing list",
                62 => "Recipes",
                _ => "Ideas for the garden",
            };
            st.wins.push(os::wins::Win { hwnd: *w, title: title.into(), aumid: t.id.clone(), exe: String::new(), pid: 1, minimized: w % 4 == 3, monitor: 1 });
        }
    }
    st.active = 21;
    st.mark_attention(61);
    st.switch = st.wins.iter().map(Into::into).collect();
    st.switch_index = 1;
    st.selected = 1;
    let mut cover = vec![];
    for y in 0..96u32 {
        for x in 0..96u32 {
            let d = ((x as f32 - 60.0).hypot(y as f32 - 38.0) / 26.0).min(1.0);
            cover.extend_from_slice(&[(150.0 - 70.0 * d) as u8, (120.0 + 60.0 * (1.0 - d)) as u8, (240.0 - 60.0 * d - y as f32 * 0.6) as u8, 255]);
        }
    }
    let cover = Arc::new(Pixels { w: 96, h: 96, bgra: cover });
    let tint = smooth_core::color::accent(&cover.rgba());
    st.cover = Some((cover.clone(), Bitmap::new(96, 96, cover.bgra.clone()), tint));
    st.track = Some(os::media::Track {
        generation: 1,
        app: "MSEdge".into(),
        title: "Northern Lights".into(),
        artist: "The Quiet Hours".into(),
        cover: Some(cover),
        playing: true,
        position: 83.0,
        duration: 214.0,
        at: Instant::now(),
        can_next: true,
        can_prev: true,
        can_seek: true,
        can_play_pause: true,
        sources: 2,
    });
    let dev = |id: &str, name: &str, h| os::audio::Device { id: id.into(), name: name.into(), headphones: h };
    let ses = |exe: &str, volume, muted| os::audio::Session { exe: exe.into(), volume, muted, playing: true };
    st.sound = os::audio::Sound {
        volume: 0.62,
        muted: false,
        device: "a".into(),
        devices: vec![dev("a", tr("Headphones"), true), dev("b", tr("Desk speakers"), false)],
        sessions: vec![ses(r"C:\Windows\explorer.exe", 0.8, false), ses(r"C:\Windows\notepad.exe", 0.4, true), ses("", 0.5, false)],
    };
    let wifi =
        |s: &str, signal, secure, known, connected| os::net::Wifi { ssid: s.into(), signal, secure, known, connected, unsupported: false, profile: if known { s.into() } else { String::new() } };
    let bt = |n: &str, connected, battery| os::net::Bluetooth { name: n.into(), connected, battery };
    st.input_language = if smooth_core::i18n::russian() {
        (0x419, "RU".into())
    } else if smooth_core::i18n::polish() {
        (0x415, "PL".into())
    } else {
        (0x409, "EN".into())
    };
    st.net = os::net::Net {
        online: true,
        name: "Lighthouse".into(),
        wireless: true,
        bars: 3,
        wifi: Some(true),
        bluetooth: Some(true),
        networks: vec![wifi("Lighthouse", 90, true, true, true), wifi("Harbour Guest", 70, false, false, false), wifi("Library", 40, true, false, false)],
        blocked: false,
        failed: Some("Harbour Guest".into()),
        devices: vec![bt("Headphones", true, Some(80)), bt("Keyboard", false, None)],
        ..Default::default()
    };
    st.wifi_ask = Some("Library".into());
    st.battery = Some(os::power::Battery { percent: 78, charging: false, plugged: false, saver: false, minutes: Some(312) });
    st.screens = vec![os::power::Screen { monitor: 1, level: 0.7 }];
    st.mode = Some(os::power::Mode::Balanced);
    st.plans = vec![os::power::Plan { id: 1, name: "Balanced".into(), active: true }, os::power::Plan { id: 2, name: "High performance".into(), active: false }];
    const GB: u64 = 1 << 30;
    let disk = |letter, label: &str, free, total, busy| os::stats::Disk { letter, label: label.into(), free: free * GB, total: total * GB, busy };
    st.stats = os::stats::Stats { cpu: 0.41, mem_used: 27 * GB, mem_total: 32 * GB, disks: vec![disk('C', "", 296, 953, 0.23), disk('D', "Games", 120, 1862, 0.04)], down: 1.4e6, up: 9.2e4 };
    st.cpu = (0..60).map(|i| 0.25 + 0.2 * (i as f32 * 0.35).sin().abs() + if i % 13 == 0 { 0.25 } else { 0.0 }).collect();
    st.traffic = (0..60).map(|i| (6e5 + 5e5 * (i as f32 * 0.3).sin(), 1e5 + 8e4 * (i as f32 * 0.5).cos())).collect();
    st.top = [("explorer", 0.12, 900), ("notepad", 0.06, 420), ("regedit", 0.02, 300), ("write", 0.01, 210), ("hh", 0.01, 120), ("splwow64", 0.0, 80)]
        .iter()
        .map(|p| os::stats::Process { exe: format!(r"C:\Windows\{}.exe", p.0), cpu: p.1, memory: p.2 << 20 })
        .collect();
    let utc = os::util::now();
    let note = |id, app: &str, aumid: &str, title: &str, body: &str, ago| os::notify::Note {
        revision: 0,
        id,
        app: app.into(),
        aumid: aumid.into(),
        title: title.into(),
        body: body.into(),
        at: utc - ago,
        face: None,
        link: None,
    };
    st.notes = vec![
        note(1, "Mail", "MSEdge", "Olek Kowal", "Are we still on for tomorrow? I can bring the prints.", 240),
        note(2, "Calendar", "Microsoft.WindowsNotepad_8wekyb3d8bbwe!App", "Design review", "Starts in 15 minutes in the small room", 3000),
    ];
    st.code = Some(Code { digits: "482913".into(), from: "Messages".into(), copied: false, until: Instant::now() + Duration::from_secs(60) });
    for (t, k) in [
        (500, StashKind::Text("https://www.rust-lang.org/learn".into())),
        (90, StashKind::Files(vec![r"C:\Windows\notepad.exe".into(), "b".into()])),
        (40, StashKind::Text("Meet at the north entrance, 13:00".into())),
        (5, StashKind::Code { code: "482913".into(), from: "Messages".into() }),
    ] {
        st.stash.push(k, utc - t, None);
    }
    st.stash.items[1].pinned = true;
    st.todos = [("Send the invoice", false), ("Water the plants", false), ("Book train tickets", true)].iter().map(|t| Todo { text: t.0.into(), done: t.1, day }).collect();
    let ev = |t: &str, place: &str, d: i64, m: i64, len: i64| Event { title: t.into(), place: place.into(), start: day.add(d).at(m), end: day.add(d).at(m + len), all_day: false };
    st.events = vec![
        ev(if smooth_core::i18n::russian() { "Обсуждение макета" } else { "Design review" }, if smooth_core::i18n::russian() { "Переговорная" } else { "Small room" }, 0, 990, 45),
        ev(if smooth_core::i18n::russian() { "Ужин с друзьями" } else { "Dinner with Ola" }, "", 0, 1140, 90),
        ev("Dentist", "", 2, 600, 30),
        ev("Release day", "", 4, 540, 60),
    ];
    st.own = vec![OwnEvent { title: (if smooth_core::i18n::russian() { "Позвонить в банк" } else { "Call the bank" }).into(), start: day.at(17 * 60 + 30) }];
    st.weather = Some(Weather {
        temp: 17.0,
        feels: 15.4,
        wind: 14.0,
        humidity: 62.0,
        sky: Sky::Partly,
        day: true,
        hours: (0..24).map(|i| (((16 + i) % 24) as u8, 17.0 - i as f32 * 0.4, if i % 5 == 3 { Sky::Rain } else { Sky::Partly }, i as f32 * 7.0 % 60.0)).collect(),
        days: (0..7).map(|i| (day.add(i), 6.0 + i as f32, 15.0 + (i % 3) as f32 * 2.0, [Sky::Partly, Sky::Rain, Sky::Clear][i as usize % 3])).collect(),
    });
    let win = |label: &str, used, left, length| Window { label: label.into(), used, resets_at: utc + left, length };
    let plan = |id: &str, name: &str, maker: &str, windows, ago| Plan { id: id.into(), name: name.into(), maker: maker.into(), windows, seen: utc - ago, spare: 0 };
    st.accounts = vec![
        plan("claude", "Claude", "Claude", vec![win("", 58.0, 7200, 18000), win("", 34.0, 4 * 86400, 7 * 86400)], 0),
        plan("codex", "Codex", "Codex", vec![win("", 81.0, 9000, 18000), win("", 61.0, 2 * 86400, 7 * 86400)], 4000),
    ];
    st.found = crate::jobs::Found { t3: Some(2), own: vec![] };
    st.github = (0..200).map(|i| (day.add(i - 199), [0, 2, 1, 3, 4, 0, 1][(i * i) as usize % 7], (i * i) as u32 % 7 * 2)).map(|(d, l, n)| (d, l, if l == 0 { 0 } else { n.max(1) })).collect();
    for d in 0..7 {
        for (i, a) in ids.iter().enumerate().take(5) {
            st.screen.add(day.add(-d), a, 900 * (5 - i as i64) + d * 700);
        }
    }
    st.recent = vec![("notepad.exe".into(), r"C:\Windows\notepad.exe".into()), ("win.ini".into(), r"C:\Windows\win.ini".into())];
    st.wallpapers = os::wallpaper::choices(12);
    st.towns = vec![];
    if smooth_core::i18n::russian() {
        crate::win10::restrict(&mut st.cfg);
        st.cfg.general.name.clear();
        demo_shortcuts(&mut st);
        st.cfg.bar = Default::default();
        st.user = "Анна".into();
        st.code = None;
        st.notes.clear();
        st.recent.clear();
        st.stash = Default::default();
        st.tab = Tab::Todo;
        for (todo, title) in st.todos.iter_mut().zip(["Отправить счёт", "Полить цветы", "Купить билеты на поезд"]) {
            todo.text = title.into();
        }
    }
    st
}

#[cfg(test)]
#[path = "view_load.rs"]
mod view_load;
