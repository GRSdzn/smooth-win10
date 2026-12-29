//! The notification centre and its editor share captions and geometry.
//! Only the live surface and its compact overflow resolve Windows actions.
use crate::state::*;
use crate::ui::*;
use smooth_core::i18n::tr;
use smooth_core::quick_actions::Tile;
use smooth_core::{rect, Rect};
use std::rc::Rc;

pub(super) fn label(tile: Tile) -> (char, &'static str) {
    match tile {
        Tile::Wifi => (g::WIFI[4], "Wi-Fi"),
        Tile::Bluetooth => (g::BLUETOOTH, "Bluetooth"),
        Tile::Saver => (g::LEAF, tr("Saver")),
        Tile::Controls => (g::MIXER, tr("Quick settings")),
        Tile::Night => (g::NIGHT, tr("Night light")),
        Tile::Screenshot => (g::PICTURE, tr("Screenshot")),
        Tile::Cast => (g::CAST, tr("Cast")),
        Tile::Windows => (g::WINDOW, tr("Windows settings")),
        Tile::Quiet => (g::MOON, tr("Mute Smooth")),
        Tile::Sound => (g::HEADPHONES, tr("Sound")),
        Tile::Power => (g::BATTERY[7], tr("Power")),
        Tile::Networks => (g::GLOBE, tr("Networks")),
        Tile::Calendar => (g::CALENDAR, tr("Calendar")),
        Tile::Mute => (g::MUTE, tr("Mute")),
        Tile::Display => (g::SCREEN, tr("Display")),
        Tile::Vpn => (g::SHIELD, "VPN"),
        Tile::Airplane => ('\u{E709}', tr("Airplane mode")),
        Tile::Hotspot => ('\u{E88A}', tr("Mobile hotspot")),
        Tile::Nearby => (g::LINK, tr("Nearby sharing")),
        Tile::Location => (g::PLACE, tr("Location")),
        Tile::FocusAssist => (g::FOCUS, tr("Focus assist")),
        Tile::Tablet => ('\u{E70A}', tr("Tablet mode")),
        Tile::Project => (g::SCREEN, tr("Project")),
        Tile::Accessibility => (g::ACCESS, tr("Accessibility")),
        Tile::Manager => (g::SPEED, tr("Task Manager")),
        Tile::ActionCentre => (g::BELL, tr("Windows Action Center")),
    }
}

pub(super) fn live(st: &State, tile: Tile) -> (char, &'static str, Option<bool>, Act) {
    let (mut icon, mut name) = label(tile);
    let mut on = None;
    let open = |page| Act::Open(What::Quick(page));
    let settings = |url: &str| Act::Url(url.into());
    let action = match tile {
        Tile::Wifi => {
            icon = super::bar::net_glyph(st);
            on = st.net.wifi;
            if on.is_none() {
                name = tr("Network");
            }
            on.map_or_else(|| settings("ms-settings:network"), |active| Act::Wifi(!active))
        }
        Tile::Bluetooth => {
            on = st.net.bluetooth;
            on.map_or_else(|| settings("ms-settings:bluetooth"), |active| Act::Bluetooth(!active))
        }
        Tile::Saver => {
            let (caption, enabled, action) = super::quick::saver_tile(st);
            if enabled.is_some() || st.saver_request.is_some() || !st.cfg.home.quick_actions.items().contains(&Tile::Power) {
                name = caption;
            }
            on = enabled;
            action
        }
        Tile::Controls => open(Quick::Main),
        Tile::Night => settings("ms-settings:nightlight"),
        Tile::Screenshot => settings("ms-screenclip:"),
        Tile::Cast => Act::Projection(true),
        Tile::Windows => settings("ms-settings:"),
        Tile::Quiet => {
            on = Some(st.cfg.alerts.do_not_disturb);
            Act::Set(Rc::new(|c| c.alerts.do_not_disturb ^= true))
        }
        Tile::Sound => open(Quick::Sound),
        Tile::Power => open(Quick::Power),
        Tile::Networks => open(Quick::Wifi),
        Tile::Calendar => Act::HomeOverview,
        Tile::Mute if st.sound.device.is_empty() => {
            name = tr("No output");
            settings("ms-settings:sound")
        }
        Tile::Mute => {
            on = Some(st.sound.muted);
            if st.sound.muted {
                name = tr("Unmute");
                icon = g::VOLUME[3];
            }
            Act::Mute
        }
        Tile::Display => settings("ms-settings:display"),
        Tile::Vpn => settings("ms-settings:network-vpn"),
        Tile::Airplane => settings("ms-settings:network-airplanemode"),
        Tile::Hotspot => settings("ms-settings:network-mobilehotspot"),
        Tile::Nearby => settings("ms-settings:crossdevice"),
        Tile::Location => settings("ms-settings:privacy-location"),
        Tile::FocusAssist => settings("ms-settings:quiethours"),
        Tile::Tablet => settings("ms-settings:tabletmode"),
        Tile::Project => Act::Projection(false),
        Tile::Accessibility => settings("ms-settings:easeofaccess-display"),
        Tile::Manager => settings("taskmgr.exe"),
        Tile::ActionCentre => Act::OpenActionCentre,
    };
    (icon, name, on, action)
}

pub(super) fn columns(width: f32) -> usize {
    if width >= 328. {
        4
    } else if width >= 248. {
        3
    } else {
        2
    }
}
pub(super) const ROW: f32 = 70.0;
fn rows(st: &State, limit: f32, cols: usize) -> usize {
    let room = if limit >= 660. {
        4
    } else if limit >= 575. {
        3
    } else if limit >= 490. {
        2
    } else if limit >= 380. {
        1
    } else {
        0
    };
    st.cfg.home.quick_actions.items().len().div_ceil(cols).min(room)
}

pub(super) fn height(st: &State, limit: f32, width: f32) -> f32 {
    146. + ROW * rows(st, limit, columns(width)) as f32
}

pub(super) fn draw(ui: &mut Ui, area: &mut Rect, limit: f32) -> Option<usize> {
    let st = ui.st;
    let items = st.cfg.home.quick_actions.items();
    let cols = columns(area.w);
    let shown = rows(st, limit, cols) * cols;
    for row in items.chunks(cols).take(shown / cols) {
        for (&tile, r) in row.iter().zip(area.cut_top(62.).columns(cols, 8.)) {
            let (glyph, name, on, act) = live(st, tile);
            let link = matches!(&act, Act::Url(url) if url.starts_with("ms-settings:"));
            let caption = if tile == Tile::ActionCentre { tr("Action Center") } else { name };
            let spot = super::quick::small(ui, r, glyph, caption, on, act);
            spot.alt = Act::Open(What::Menu(Menu::EditQuick(Some(tile))));
            if tile == Tile::ActionCentre {
                spot.tip = Some(format!("{name} · Win+A"));
                spot.detail = name.into();
            } else if tile == Tile::Quiet {
                spot.tip = Some(tr("Silence banners in Smooth").into());
                spot.detail = tr("Silence banners in Smooth").into();
            } else if link {
                spot.tip = Some(format!("{} · {}", name, tr("Windows settings")));
                spot.detail = tr("Windows settings").into();
                ui.p.icon(g::SETTINGS, rect(r.right() - 20., r.y + 4., 16., 16.), 10., ui.c.dim);
            }
        }
        area.cut_top(8.);
    }
    (shown < items.len()).then_some(shown)
}
