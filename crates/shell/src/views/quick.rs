//! Quick settings: what the status island grows into.
use super::bar::{battery_glyph, net_glyph, percent, volume_glyph};
use crate::state::*;
use crate::ui::*;
use smooth_core::i18n::tr;
use smooth_core::{rect, Rect};
use smooth_platform::net::{Device, Issue};
use smooth_platform::power::Mode;
use std::rc::Rc;

const W: f32 = 384.0;
const PAD: f32 = 16.0;
const TRAY_COLS: usize = 8;

fn tray(st: &State) -> Vec<usize> {
    st.tray.iter().enumerate().filter(|(_, i)| i.available()).map(|(i, _)| i).collect()
}

fn tray_label(st: &State, i: usize) -> String {
    let tip = &st.tray[i].tip;
    if tip.is_empty() {
        tr("App in the background").to_string()
    } else {
        tip.replace(['\r', '\n'], " ")
    }
}

pub(super) fn toggle_pin(key: String) -> Act {
    Act::Set(Rc::new(move |cfg| cfg.bar.toggle_tray_pin(&key)))
}

pub(super) fn tray_icon(ui: &mut Ui, i: usize, q: Rect) {
    let tip = tray_label(ui.st, i);
    let s = ui.spot(q, &tip, 11.0, Act::Tray(i));
    s.alt = Act::TrayMenu(i);
    s.tip = Some(tip);
    ui.picture(&IconRef::File(format!("tray:{i}")), q.center(16.0, 16.0));
}
const GRID_PAD: f32 = 8.0;
const TRAY_CELL: f32 = 40.;

fn tray_columns(width: f32) -> usize {
    ((width / TRAY_CELL).floor() as usize).max(1)
}

fn grid_keys(st: &State, width: f32) -> impl Iterator<Item = &str> {
    let shown = st.status_tray(width);
    st.tray_keys().filter(move |k| !shown.contains(k))
}

fn grid_size(st: &State, ctx: Ctx) -> (f32, f32) {
    let n = grid_keys(st, ctx.w).count();
    let cells = if n == 0 {
        180.
    } else {
        let rows = n.div_ceil(6);
        n.div_ceil(rows) as f32 * TRAY_CELL
    };
    let width = (cells + GRID_PAD * 2.).min((ctx.w - 16.).max(1.));
    let cols = tray_columns(width - GRID_PAD * 2.);
    let h = GRID_PAD * 2. + n.max(1).div_ceil(cols) as f32 * TRAY_CELL;
    (width, h.min(414.).min(crate::layout::panel_height(st, ctx)))
}

pub(super) fn background_icon(ui: &mut Ui, key: &str, r: Rect, on_bar: bool) {
    let st = ui.st;
    let info = st.background.iter().find(|e| e.layout_key() == key);
    let (label, app, act, alt) = if let Some(i) = info {
        (i.name.clone(), i.app.as_deref(), Act::Background(key.into()), Act::BackgroundMenu(key.into()))
    } else {
        (st.app_name(key), Some(key), Act::Promoted(key.into()), Act::Open(What::Menu(Menu::App(key.into()))))
    };
    let c = ui.c;
    let q = if on_bar { r } else { r.inset(3.0, 3.0) };
    let bluetooth = crate::win10::bluetooth_icon(&label) && app.is_none();
    let size = if on_bar { 18. } else { 21. };
    let picture = q.center(size, size);
    if bluetooth {
        ui.p.icon(g::BLUETOOTH, picture, picture.h * 0.9, c.text);
    } else if let Some(id) = app {
        ui.picture(&IconRef::App(id.into()), picture);
    } else {
        ui.p.fill(picture, 6.0, c.accent.alpha(0.18));
        ui.center(&label.chars().next().unwrap_or('?').to_uppercase().collect::<String>(), picture, 12.0, 600, c.text);
    }
    let active = st.tray_drag.as_ref().is_some_and(|(id, _)| id == key);
    if active {
        ui.p.stroke(q, 10.0, 1.5, c.accent);
    } else if on_bar && matches!(&st.tray_drag,Some((_,Some(TrayDrop::At(at)))) if at==key) {
        ui.p.fill(q, 9.0, c.accent.alpha(0.20));
        ui.p.stroke(q, 9.0, 1.0, c.accent.alpha(0.65));
    }
    let spot = ui.spot(q, &label, 10.0, act);
    spot.alt = alt;
    spot.tip = Some(if info.is_some() && !on_bar && !bluetooth {
        let detail = if info.is_some_and(|i| st.cfg.bar.tray_double.contains(&i.key)) { tr("Double-click enabled") } else { tr("Ctrl+click for a double-click") };
        format!("{label} · {detail}")
    } else {
        label.clone()
    });
    spot.drag = Some(key.to_owned());
}

fn overflow(ui: &mut Ui) {
    let list = ui.p.area().inset(GRID_PAD, GRID_PAD);
    let count = grid_keys(ui.st, ui.ctx.w).count();
    if matches!(&ui.st.tray_drag, Some((_, Some(TrayDrop::Hide)))) {
        let target = list.inset(-3., -3.);
        ui.p.fill(target, 10., ui.c.accent.alpha(0.10));
        ui.p.stroke(target, 10., 1., ui.c.accent.alpha(0.55));
    }
    if count == 0 {
        let message = if ui.st.tray_loading {
            tr("Loading tray icons…")
        } else if ui.st.tray_slow {
            tr("Tray is busy. Try Windows.")
        } else {
            tr("No tray icons")
        };
        ui.center(message, list, 13.0, 400, ui.c.dim);
        let label = tr("Windows tray");
        ui.spot(list, label, 9., Act::NativeTray).tip = Some(label.into());
    } else {
        ui.out.body = Some((list, count.div_ceil(tray_columns(list.w)) as f32 * TRAY_CELL));
    }
}

pub(super) fn brightness(st: &State, ctx: Ctx) -> Option<&smooth_platform::power::Screen> {
    st.screens.iter().find(|s| s.monitor == ctx.monitor)
}

pub(super) fn display_shortcut(ui: &mut Ui, r: Rect) {
    if ui.st.brightness_loading {
        ui.p.fill(r, 10., ui.c.card);
        ui.center(tr("Checking brightness…"), r, 12.5, 400, ui.c.dim);
    } else {
        let control = ui.button(r, Some(g::SUN), tr("Display settings"), Kind::Normal, Act::Url("ms-settings:display".into()));
        control.tip = Some(tr("Display settings").into());
    }
}

#[test]
fn brightness_never_controls_a_different_screen() {
    let look = smooth_platform::util::SystemLook::preview(true);
    let mut st = State::new(Default::default(), look);
    let ctx = Ctx { strip: None, apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
    let before = size(&st, ctx, Quick::Main);
    st.brightness_loading = true;
    assert_eq!(size(&st, ctx, Quick::Main), before);
    st.brightness_loading = false;
    st.screens.push(smooth_platform::power::Screen { monitor: 2, level: 0.5 });
    assert!(brightness(&st, ctx).is_none());
    st.screens.push(smooth_platform::power::Screen { monitor: 1, level: 0.3 });
    assert_eq!(brightness(&st, ctx).unwrap().level, 0.3);
    assert_eq!(size(&st, ctx, Quick::Main), before);
}

const VOLUME_WIDTH: f32 = 268.0;
const VOLUME_PAD: f32 = 10.0;
const VOLUME_HEADER: f32 = 30.0;
const VOLUME_CONTROL: f32 = 30.0;
const VOLUME_LEVEL: f32 = 42.0;
const VOLUME_GAP: f32 = 4.0;
const VOLUME_HEIGHT: f32 = 2.0 * VOLUME_PAD + VOLUME_HEADER + VOLUME_GAP + VOLUME_CONTROL;

/// A working endpoint can outlive its entry in a device list being refreshed.
fn output(sound: &smooth_platform::audio::Sound) -> (&str, char) {
    if sound.device.is_empty() {
        return (tr("No output"), g::MUTE);
    }
    let device = sound.devices.iter().find(|d| d.id == sound.device);
    let name = device.map(|d| d.name.trim()).filter(|name| !name.is_empty()).unwrap_or_else(|| tr("Sound"));
    let glyph = if device.is_some_and(|d| d.headphones) { g::HEADPHONES } else { g::SPEAKER };
    (name, glyph)
}

fn volume_row(mut r: Rect, trailing: f32) -> [Rect; 3] {
    let first = r.cut_left(VOLUME_CONTROL);
    let last = r.cut_right(trailing);
    r.cut_left(6.0);
    r.cut_right(6.0);
    [first, r, last]
}

fn volume_step(ui: &mut Ui, r: Rect, direction: i32) {
    let label = if direction < 0 { tr("Decrease volume") } else { tr("Increase volume") };
    ui.p.fill(rect(r.cx() - 6.0, r.cy() - 0.75, 12.0, 1.5), 0.75, ui.c.text);
    if direction > 0 {
        ui.p.fill(rect(r.cx() - 0.75, r.cy() - 6.0, 1.5, 12.0), 0.75, ui.c.text);
    }
    ui.spot(r, label, r.h / 2.0, Act::VolumeStep(direction)).tip = Some(label.into());
}

fn volume(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let sound = &st.sound;
    let (name, _) = output(sound);
    let more = Act::Open(What::Quick(Quick::Sound));
    // Keep an actionable fallback if a very small work area cannot fit the slider.
    if a.w < 144.0 || a.h < VOLUME_HEADER + VOLUME_CONTROL {
        ui.button(a, None, name, Kind::Normal, more);
        return;
    }
    let header = a.cut_top(VOLUME_HEADER);
    let row = a.cut_bottom(VOLUME_CONTROL);
    if sound.device.is_empty() {
        let mut title = header;
        ui.p.icon(g::MUTE, title.cut_left(38.0), 16.0, c.dim);
        ui.p.icon(g::RIGHT, title.cut_right(24.0), 11.0, c.dim);
        ui.text(name, title, 13.0, 600, c.text);
        let spot = ui.spot(header, tr("Sound"), 12.0, more);
        spot.detail = name.into();
        spot.tip = Some(spot.detail.clone());
        ui.button(row, Some(g::SETTINGS), tr("Settings"), Kind::Normal, Act::Url("ms-settings:sound".into()));
        return;
    }
    let [mute, output, level] = volume_row(header, VOLUME_LEVEL);
    let muted = sound.muted;
    let toggle = if muted { tr("Unmute") } else { tr("Mute") };
    let button = mute.center(VOLUME_CONTROL, VOLUME_CONTROL);
    ui.p.fill(button, button.h / 2.0, if muted { c.accent } else { c.track });
    ui.p.icon(volume_glyph(st), button, 14.0, if muted { c.on_accent } else { c.text });
    // A check box keeps its accessible name when the available action changes.
    let spot = ui.spot(button, tr("Mute"), button.h / 2.0, Act::Mute);
    spot.role = Role::Toggle(muted);
    spot.tip = Some(toggle.into());

    // This single button opens the device list and per-application mixer.
    let mut text = output.inset(2.0, 0.0);
    ui.p.icon(g::RIGHT, text.cut_right(13.0), 10.0, c.dim);
    let short = if ui.p.measure(name, 12.5, 600) > text.w { name.split_once(" (").map_or(name, |(label, _)| label).trim() } else { name };
    ui.text(if short.is_empty() { name } else { short }, text, 12.5, 600, c.text);
    let spot = ui.spot(output, tr("Sound"), 12.0, more);
    spot.detail = format!("{name} · {}", tr("Volume mixer"));
    spot.tip = Some(spot.detail.clone());
    ui.right(&percent(sound.volume), level.inset(1.0, 0.0), 13.5, 600, if muted { c.dim } else { c.text });

    let [minus, slider, plus] = volume_row(row, VOLUME_CONTROL);
    volume_step(ui, minus, -1);
    // The full row accepts clicks and drags. Match the pointer mapping in input::slide.
    let v = sound.volume.clamp(0.0, 1.0);
    let track = slider.center(slider.w - slider.h, 4.0);
    let x = track.x + track.w * v;
    ui.p.fill(track, 2.0, c.track);
    if x > track.x {
        ui.p.fill(rect(track.x, track.y, x - track.x, track.h), 2.0, c.accent);
    }
    ui.p.circle(x, track.cy(), 7.0, c.accent);
    ui.p.circle(x, track.cy(), 2.5, c.on_accent);
    let spot = ui.spot(slider, tr("Volume"), 10.0, Act::Slide(Slide::Volume));
    spot.role = Role::Slider;
    spot.glow = None;
    spot.value = v;
    volume_step(ui, plus, 1);
}

fn sound_height(st: &State) -> f32 {
    28.0 + st.sound.devices.len().max(1) as f32 * 44.0 + 44.0 + session_height(st)
}

pub fn size(st: &State, ctx: Ctx, q: Quick) -> (f32, f32) {
    let h = match q {
        Quick::Main => {
            // The display settings shortcut occupies the same slot while the
            // worker resolves the screen. The volume target never moves.
            let sliders = 2.;
            let n = tray(st).len().div_ceil(TRAY_COLS) as f32;
            PAD * 2.0 + 2.0 * 62.0 + 8.0 + 12.0 + sliders * 48.0 + 2.0 * 66.0 + 8.0 + 12.0 + if n > 0.0 { 28.0 + n * 42.0 + 8.0 } else { 0.0 } + 36.0
        }
        Quick::Wifi | Quick::Bluetooth => 440.0,
        Quick::Tray if st.tray.is_empty() => return grid_size(st, ctx),
        Quick::Tray => (PAD * 2.0 + 48.0 + tray(st).len().max(1) as f32 * 46.0).min(500.0),
        Quick::Volume => return (VOLUME_WIDTH.min((ctx.w - 2.0 * crate::layout::MARGIN).max(1.0)), VOLUME_HEIGHT.min(crate::layout::panel_height(st, ctx))),
        Quick::Sound => (PAD * 2.0 + 48.0 + sound_height(st)).min(620.0),
        Quick::Power => {
            PAD * 2.0
                + 48.0
                + if st.power_blocked { 28.0 } else { 0.0 }
                + if st.battery.is_some() { 120.0 } else { 0.0 }
                + if st.mode.is_some() { 28.0 + 40.0 + 12.0 } else { 0.0 }
                + 28.0
                + st.plans.len() as f32 * 42.0
                + 44.0
        }
    };
    (W, h.min(ctx.h - 24.0))
}

pub fn draw(ui: &mut Ui, q: Quick) {
    let pad = if q == Quick::Volume { VOLUME_PAD } else { PAD };
    let a = ui.p.area().inset(pad, pad);
    match q {
        Quick::Main => main(ui, a),
        Quick::Tray if ui.st.tray.is_empty() => overflow(ui),
        Quick::Tray => {
            let mut a = a;
            head(ui, &mut a, tr("Show on the bar"), None);
            let n = tray(ui.st).len();
            if n == 0 {
                ui.center(tr("No tray icons"), a, 13.0, 400, ui.c.dim);
            } else {
                ui.out.body = Some((a, n as f32 * 46.0));
            }
        }
        Quick::Wifi => wifi(ui, a),
        Quick::Bluetooth => bluetooth(ui, a),
        Quick::Volume => volume(ui, a),
        Quick::Sound => {
            let mut a = a;
            head(ui, &mut a, tr("Sound"), None);
            ui.out.body = Some((a, sound_height(ui.st)));
        }
        Quick::Power => power(ui, a),
    }
}

fn head(ui: &mut Ui, a: &mut Rect, title: &str, switch: Option<(bool, Act)>) {
    let mut h = a.cut_top(36.0);
    a.cut_top(12.0);
    let back = if ui.st.back_to_volume { Quick::Volume } else { Quick::Main };
    ui.icon_button(h.cut_left(34.0).center(32.0, 32.0), g::BACK, tr("Back"), Act::Open(What::Quick(back)));
    h.cut_left(8.0);
    if let Some((on, act)) = switch {
        ui.toggle(h.cut_right(46.0), 0.0, 12.0, on, title, act);
    }
    ui.text(title, h, 15.0, 600, ui.c.text);
}

/// A wide tile: the left part switches, the arrow leads further.
#[allow(clippy::too_many_arguments)]
fn wide(ui: &mut Ui, r: Rect, glyph: char, title: &str, sub: &str, on: bool, act: Act, more: Option<Act>) {
    let c = ui.c;
    ui.p.fill(r, 17.0, if on { c.accent.alpha(0.24) } else { c.card });
    let s = ui.spot(r, &format!("{title}: {sub}"), 17.0, act);
    if matches!(s.act, Act::Wifi(_) | Act::Bluetooth(_) | Act::Mute | Act::Saver(_)) {
        s.role = Role::Toggle(on);
    }
    if !sub.is_empty() {
        s.tip = Some(s.label.clone());
    }
    let mut a = r.inset(11.0, 0.0);
    let i = a.cut_left(36.0).center(36.0, 36.0);
    ui.p.circle(i.cx(), i.cy(), 18.0, if on { c.accent } else { c.track });
    ui.p.icon(glyph, i, 16.0, if on { c.on_accent } else { c.text });
    a.cut_left(10.0);
    if let Some(m) = more {
        let b = a.cut_right(22.0);
        ui.p.icon(g::RIGHT, b, 11.0, c.dim);
        ui.spot(rect(b.x - 6.0, r.y, r.right() - b.x + 6.0, r.h), &format!("{title}: {}", tr("more")), 17.0, m);
    }
    ui.text(title, rect(a.x, a.cy() - 18.0, a.w, 18.0), 13.0, 600, c.text);
    ui.text(sub, rect(a.x, a.cy() + 1.0, a.w, 16.0), 11.5, 400, c.dim);
}

pub(super) fn small<'u>(ui: &'u mut Ui, r: Rect, glyph: char, label: &str, on: Option<bool>, act: Act) -> &'u mut Spot {
    let c = ui.c;
    let lit = on == Some(true);
    ui.p.fill(r, 10.0, if lit { c.accent } else { c.card });
    ui.p.icon(glyph, rect(r.x, r.y + 9.0, r.w, 24.0), 17.0, if lit { c.on_accent } else { c.text });
    let ink = if lit { c.on_accent } else { c.dim };
    let width = r.w - 6.;
    let wrap = ui.p.measure(label, 10.8, 400) > width;
    if wrap {
        // Keep the first row of glyphs aligned. The list of apps owns the
        // caption cache, so a narrow toggle shouldn't evict its layouts.
        let style = smooth_compose::TextStyle { wrap: true, ..Ui::style(10.5, 400, ink, smooth_compose::Align::Center) };
        ui.p.text(label, rect(r.x + 3., r.bottom() - 31., width, 29.), style);
    } else {
        ui.center(label, rect(r.x + 3., r.bottom() - 25., width, 16.), 10.8, 400, ink);
    }
    let s = ui.spot(r, label, 10.0, act);
    if wrap {
        s.tip = Some(label.into());
    }
    if let Some(v) = on {
        s.role = Role::Toggle(v);
    }
    s
}

pub fn mode_name(m: Mode) -> &'static str {
    match m {
        Mode::Efficiency => tr("Efficiency"),
        Mode::Balanced => tr("Balanced"),
        Mode::Performance => tr("Performance"),
    }
}

/// A quick action is a toggle only while the system can actually honour it.
/// Keep the detailed power panel available on AC and on other Windows builds.
pub(super) fn saver_tile(st: &State) -> (&'static str, Option<bool>, Act) {
    if let Some(b) = st.battery.filter(|b| !b.plugged && !b.charging && smooth_platform::power::saver_available()) {
        if st.saver_request.is_none() {
            return (tr("Saver"), Some(b.saver), Act::Saver(!b.saver));
        }
        return (tr("Applying…"), None, Act::Open(What::Quick(Quick::Power)));
    }
    (tr("Power"), None, Act::Open(What::Quick(Quick::Power)))
}

fn radio_status(st: &State, device: Device) -> Option<&'static str> {
    if st.net.switching == Some(device) {
        Some(tr("Switching…"))
    } else if st.net.issue == Some(Issue::Radio(device)) {
        Some(tr("No change"))
    } else {
        None
    }
}

fn radio_title(st: &State, device: Device, name: &'static str) -> std::borrow::Cow<'static, str> {
    radio_status(st, device).map_or_else(|| name.into(), |status| format!("{name} · {status}").into())
}

fn main(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let n = &st.net;
    let row = a.cut_top(62.0).columns(2, 8.0);
    let name = if n.name.is_empty() { tr("Not connected") } else { &n.name };
    match n.wifi {
        Some(on) if n.wireless || n.name.is_empty() => wide(
            ui,
            row[0],
            if on { net_glyph(st) } else { g::WIFI[0] },
            "Wi-Fi",
            radio_status(st, Device::Wifi).unwrap_or(if on { name } else { tr("Off") }),
            on,
            Act::Wifi(!on),
            Some(Act::Open(What::Quick(Quick::Wifi))),
        ),
        _ => wide(ui, row[0], net_glyph(st), tr("Network"), name, n.online, Act::Open(What::Quick(Quick::Wifi)), None),
    }
    let bt = n.bluetooth.unwrap_or(false);
    let sub = match n.devices.iter().find(|d| d.connected) {
        _ if n.bluetooth.is_none() => tr("Not available"),
        _ if !bt => tr("Off"),
        Some(d) => &d.name,
        None => tr("On"),
    };
    let toggle = n.bluetooth.map_or_else(|| Act::Url("ms-settings:bluetooth".into()), |on| Act::Bluetooth(!on));
    wide(ui, row[1], g::BLUETOOTH, "Bluetooth", radio_status(st, Device::Bluetooth).unwrap_or(sub), bt, toggle, n.bluetooth.map(|_| Act::Open(What::Quick(Quick::Bluetooth))));
    a.cut_top(8.0);
    let row = a.cut_top(62.0).columns(2, 8.0);
    let (name, glyph) = output(&st.sound);
    let available = !st.sound.device.is_empty();
    wide(ui, row[0], glyph, tr("Sound"), name, !st.sound.muted && available, if available { Act::Mute } else { Act::Url("ms-settings:sound".into()) }, Some(Act::Open(What::Quick(Quick::Sound))));
    let plan = st.mode.map(mode_name).or(st.plans.iter().find(|p| p.active).map(|p| p.name.as_str())).unwrap_or("");
    let (label, enabled, action) = saver_tile(st);
    let status = match enabled {
        Some(true) => tr("On"),
        Some(false) => tr("Off"),
        None => plan,
    };
    wide(ui, row[1], if enabled.is_some() { g::LEAF } else { g::SPEED }, label, status, enabled == Some(true), action, Some(Act::Open(What::Quick(Quick::Power))));
    a.cut_top(12.0);
    let display = a.cut_top(38.);
    if let Some(s) = brightness(st, ui.ctx) {
        ui.slider(display, s.level, Some(g::SUN), tr("Brightness"), Slide::Brightness(s.monitor));
    } else {
        display_shortcut(ui, display);
    }
    a.cut_top(10.0);
    let mut volume = a.cut_top(38.0);
    let button = volume.cut_right(38.0);
    volume.cut_right(6.0);
    if available {
        ui.slider(volume, st.sound.volume, Some(volume_glyph(st)), tr("Volume"), Slide::Volume);
    } else {
        ui.button(volume, Some(g::SETTINGS), tr("No output"), Kind::Normal, Act::Url("ms-settings:sound".into()));
    }
    a.cut_top(10.0);

    let label = tr("Volume mixer");
    let toggle = ui.icon_button(button, if st.mixer { g::UP } else { g::DOWN }, label, Act::Mixer);
    toggle.role = Role::Toggle(st.mixer);
    toggle.tip = Some(label.into());

    // Use the tile area so the volume control and the tray stay under the pointer.
    let icons = tray(st);
    let reserved = 36.0 + if icons.is_empty() { 0.0 } else { 36.0 + icons.len().div_ceil(TRAY_COLS) as f32 * 42.0 };
    let mut tiles = a.cut_top((a.h - reserved).clamp(0.0, 152.0));
    if st.mixer {
        ui.text(label, tiles.cut_top(28.0).inset(4.0, 0.0), 12.5, 600, c.dim);
        tiles.cut_bottom(12.0);
        ui.out.body = Some((tiles, session_height(st)));
    } else if tiles.h < 140.0 {
        ui.out.body = Some((tiles, 140.0));
    } else {
        shortcuts(ui, tiles);
    }
    if !icons.is_empty() {
        let mut heading = a.cut_top(28.0).inset(4.0, 0.0);
        let label = tr("Pin icons");
        let width = ui.p.measure(label, 13.0, 600) + 40.0;
        ui.button(heading.cut_right(width), Some(g::PIN), label, Kind::Normal, Act::Open(What::Quick(Quick::Tray)));
        ui.text(tr("In the background"), heading, 12.5, 600, c.dim);
        for row in icons.chunks(TRAY_COLS) {
            for (i, r) in row.iter().zip(a.cut_top(42.0).columns(TRAY_COLS, 0.0)) {
                tray_icon(ui, *i, r.center(38.0, 38.0));
            }
        }
        a.cut_top(8.0);
    }
    let mut foot = a.cut_top(36.0);
    ui.icon_button(foot.cut_right(36.0), g::POWER, tr("Power"), Act::Open(What::Menu(Menu::Power)));
    ui.icon_button(foot.cut_right(36.0), g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::General)));
    ui.icon_button(foot.cut_right(36.0), g::LOCK, tr("Lock"), Act::Session(Session::Lock));
    ui.icon_button(foot.cut_right(36.), g::EDIT, tr("Edit quick actions"), Act::QuickEditor);
    if let Some(b) = &st.battery {
        ui.p.icon(battery_glyph(b), foot.cut_left(24.0), 18.0, c.text);
        foot.cut_left(6.0);
        let left = b.minutes.map(|m| format!(" · {}", smooth_core::date::span(m as i64 * 60))).unwrap_or_default();
        ui.text(&format!("{}%{left}", b.percent), foot, 12.5, 400, c.dim);
    } else if let Some(m) = st.in_use.microphone.first() {
        ui.p.icon(g::MIC, foot.cut_left(20.0), 14.0, c.warn);
        foot.cut_left(6.0);
        ui.text(&format!("{} {}", st.app_name(m), tr("is listening")), foot, 12.5, 400, c.dim);
    }
}

fn shortcuts(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let focus = st.timer.as_ref().is_some_and(|t| t.focus);
    let tiles: [(char, &str, Option<bool>, Act); 8] = [
        (g::BELL, tr("Notifications"), None, Act::Notifications),
        (g::FOCUS, tr("Focus"), Some(focus), if focus { Act::TimerStop } else { Act::Focus }),
        (g::BRUSH, if c.dark { tr("Dark") } else { tr("Light") }, Some(c.dark), {
            let dark = c.dark;
            Act::Set(Rc::new(move |c| c.look.theme = if dark { smooth_core::config::Theme::Light } else { smooth_core::config::Theme::Dark }))
        }),
        (g::PICTURE, tr("Screenshot"), None, Act::Url("ms-screenclip:".into())),
        (g::PICKER, tr("Colour picker"), None, Act::ColorPicker),
        (g::NIGHT, tr("Night light"), None, Act::Url("ms-settings:nightlight".into())),
        (g::CAST, tr("Cast"), None, Act::Projection(true)),
        (g::ACCESS, tr("Accessibility"), None, Act::Url("ms-settings:easeofaccess-display".into())),
    ];
    let mut it = tiles.into_iter();
    for _ in 0..2 {
        for r in a.cut_top(66.0).columns(4, 8.0) {
            if let Some((gl, l, on, act)) = it.next() {
                small(ui, r, gl, l, on, act);
            }
        }
        a.cut_top(8.0);
    }
}

const WIFI_FORM: f32 = 106.0;
const VPN_ROW: f32 = 56.;
const GROUP: f32 = 28.;

fn wifi_rows(st: &State) -> bool {
    st.net.wifi == Some(true) && !st.net.blocked && !st.net.networks.is_empty()
}

fn network_height(st: &State) -> f32 {
    let vpn = if st.vpn.items.is_empty() { 0. } else { GROUP + VPN_ROW * st.vpn.items.len() as f32 + 8. };
    let wifi = if wifi_rows(st) {
        let editing = st.wifi_ask.as_deref().is_some_and(|id| st.net.networks.iter().any(|w| w.ssid == id));
        st.net.networks.len() as f32 * 48. + if editing { WIFI_FORM } else { 0. }
    } else if st.net.blocked {
        144.
    } else {
        88.
    };
    vpn + GROUP + wifi + if st.vpn.incomplete { 40. } else { 0. }
}

fn wifi(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    let mut h = a.cut_top(36.);
    ui.icon_button(h.cut_left(32.), g::BACK, tr("Quick settings"), Act::Open(What::Quick(Quick::Main)));
    h.cut_left(8.);
    if let Some(on) = st.net.wifi {
        ui.toggle(h.cut_right(46.), 0., 10., on, "Wi-Fi", Act::Wifi(!on));
        let radio = radio_title(st, Device::Wifi, "Wi-Fi");
        let length = (ui.p.measure(&radio, 12., 500) + 12.).min(h.w * 0.56);
        ui.right(&radio, h.cut_right(length).inset(5., 0.), 12., 500, ui.c.dim);
    }
    ui.text(tr("Networks"), h, 15., 600, ui.c.text);
    a.cut_top(6.);
    let foot = a.cut_bottom(36.).columns(2, 8.);
    ui.button(foot[0], None, tr("Network settings"), Kind::Normal, Act::Url("ms-settings:network".into()));
    ui.button(foot[1], Some(g::SETTINGS), tr("VPN settings"), Kind::Normal, Act::Url("ms-settings:network-vpn".into()));
    a.cut_bottom(10.);
    ui.out.body = Some((a, network_height(st)));
}

fn group(ui: &mut Ui, a: &mut Rect, title: &str) {
    let area = a.cut_top(GROUP).inset(5., 0.);
    ui.text(title, area, 12., 600, ui.c.dim);
}

fn vpn_rows(ui: &mut Ui, a: &mut Rect) {
    use smooth_platform::vpn::Status;
    let (st, c) = (ui.st, ui.c);
    if !st.vpn.items.is_empty() {
        group(ui, a, "VPN");
        for entry in &st.vpn.items {
            let online = matches!(entry.status, Status::Online(_));
            let busy = st.vpn_pending == Some(entry.id);
            let error = st.vpn_error == Some(entry.id);
            let r = a.cut_top(VPN_ROW).inset(0., 2.);
            ui.p.fill(r, 10., if online { c.accent.alpha(0.10) } else { c.card });
            let mut line = r.inset(12., 0.);
            let icon = line.cut_left(24.);
            ui.p.icon(g::SHIELD, icon, 18., if online { c.good } else { c.text });
            line.cut_left(10.);
            let description = if busy || entry.status == Status::Changing {
                if online {
                    tr("Disconnecting…")
                } else {
                    tr("Connecting…")
                }
            } else if error {
                tr("Check VPN settings")
            } else if online {
                tr("Connected")
            } else if entry.status == Status::Unavailable {
                tr("Not available")
            } else {
                tr("Not connected")
            };
            let hint = if entry.shared { format!("{description} · {}", tr("All users")) } else { description.to_owned() };
            if matches!(entry.status, Status::Offline | Status::Online(_)) && st.vpn_pending.is_none() {
                let label = if online { tr("Disconnect") } else { tr("Connect") };
                let width = (ui.p.measure(label, 13., 600) + 24.).clamp(84., 136.);
                let area = line.cut_right(width).center(width, 32.);
                let b = ui.button(area, None, label, Kind::Normal, Act::Vpn(std::sync::Arc::new(entry.clone())));
                b.label = format!("{label} · {}", entry.name);
                b.detail = hint.clone();
                b.tip = Some(format!("{} · {hint}", b.label));
                line.cut_right(8.);
            }
            ui.text(&entry.name, rect(line.x, line.y + 6., line.w, 21.), 13., 600, c.text);
            ui.text(
                if entry.shared && ui.p.measure(&hint, 11.5, 400) > line.w { description } else { &hint },
                rect(line.x, line.y + 27., line.w, 17.),
                11.5,
                400,
                if error {
                    c.warn
                } else if online {
                    c.good
                } else {
                    c.dim
                },
            );
        }
        a.cut_top(8.);
    }
    if st.vpn.incomplete {
        let r = a.cut_top(40.).inset(0., 3.);
        ui.button(r, Some(g::SETTINGS), tr("Open VPN in Windows"), Kind::Quiet, Act::Url("ms-settings:network-vpn".into()));
    }
    group(ui, a, "Wi-Fi");
    if !wifi_rows(st) {
        if st.net.wifi != Some(true) {
            let label = if st.net.wifi.is_none() { tr("Not available") } else { tr("Wi-Fi is off") };
            ui.empty(a.cut_top(88.), g::WIFI[0], label, "");
        } else if st.net.blocked {
            ui.empty(a.cut_top(108.), g::PLACE, tr("Windows hides the network list"), tr("Allow location access for desktop apps"));
            ui.button(a.cut_top(36.).center(180., 32.), None, tr("Open settings"), Kind::Normal, Act::Url("ms-settings:privacy-location".into()));
        } else {
            ui.empty(a.cut_top(88.), g::WIFI[4], tr("Looking for networks…"), "");
        }
    }
}

fn bluetooth(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    let on = st.net.bluetooth.unwrap_or(false);
    head(ui, &mut a, &radio_title(st, Device::Bluetooth, "Bluetooth"), st.net.bluetooth.map(|on| (on, Act::Bluetooth(!on))));
    let foot = a.cut_bottom(36.0);
    ui.button(foot, Some(g::ADD), tr("Devices"), Kind::Normal, Act::Url("ms-settings:bluetooth".into()));
    a.cut_bottom(10.0);
    if !on {
        ui.empty(a, g::BLUETOOTH, tr("Bluetooth is off"), "");
    } else if st.net.devices.is_empty() {
        ui.empty(a, g::BLUETOOTH, tr("No paired devices"), "");
    } else {
        ui.out.body = Some((a, st.net.devices.len() as f32 * 48.0));
    }
}

fn power(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    head(ui, &mut a, tr("Power"), None);
    if let Some(b) = &st.battery {
        let mut r = a.cut_top(64.0);
        a.cut_top(8.0);
        ui.card(r);
        r = r.inset(16.0, 0.0);
        let ring = r.cut_left(44.0);
        let col = if !b.plugged && b.percent <= 10 {
            c.bad
        } else if b.saver || !b.plugged && b.percent <= 20 {
            c.warn
        } else {
            c.good
        };
        ui.p.ring(ring.cx(), ring.cy(), 18.0, 4.5, b.percent as f32 / 100.0, col, c.track);
        r.cut_left(12.0);
        ui.text(&format!("{}%", b.percent), rect(r.x, r.cy() - 21.0, r.w, 22.0), 17.0, 600, c.text);
        let sub = if b.charging {
            tr("Charging").to_string()
        } else if b.plugged {
            tr("Plugged in").to_string()
        } else {
            b.minutes.map_or(tr("On battery").to_string(), |m| format!("{} {}", smooth_core::date::span(m as i64 * 60), tr("left")))
        };
        ui.text(&sub, rect(r.x, r.cy() + 2.0, r.w, 18.0), 12.5, 400, c.dim);
        let mut row = a.cut_top(48.0);
        ui.p.fill(row, 10.0, c.card);
        row.cut_right(4.0);
        let gear = row.cut_right(36.0).center(36.0, 36.0);
        let settings = || Act::Url("ms-settings:batterysaver".into());
        ui.icon_button(gear, g::SETTINGS, tr("Battery settings"), settings()).tip = Some(tr("Battery settings").into());
        let mut text = row.inset(12.0, 0.0);
        ui.p.icon(g::LEAF, text.cut_left(18.0), 16.0, if b.saver { c.accent } else { c.dim });
        text.cut_left(10.0);
        let hint = if st.saver_request.is_some() {
            tr("Applying…")
        } else if b.plugged || b.charging {
            tr("On battery only")
        } else if !smooth_platform::power::saver_available() {
            if b.saver {
                tr("Battery Saver is on · Manage")
            } else {
                tr("Battery settings")
            }
        } else if b.saver {
            tr("Until plugged in")
        } else {
            tr("Off")
        };
        let title = tr("Battery Saver");
        if !b.plugged && !b.charging && smooth_platform::power::saver_available() {
            text.cut_right(48.0);
            if st.saver_request.is_none() {
                ui.toggle(row, 10.0, 10.0, b.saver, title, Act::Saver(!b.saver));
            }
        } else {
            ui.spot(row, &format!("{title} · {hint}"), 10.0, settings());
            ui.p.icon(g::RIGHT, text.cut_right(16.0), 11.0, c.dim);
        }
        ui.text(title, rect(text.x, text.cy() - 17.0, text.w, 18.0), 13.0, 600, c.text);
        ui.text(hint, rect(text.x, text.cy() + 1.0, text.w, 16.0), 11.5, 400, c.dim);
    }
    if st.power_blocked {
        ui.text(tr("Windows did not apply this setting"), a.cut_top(28.0).inset(4.0, 0.0), 12.0, 500, c.warn);
    }
    if let Some(m) = st.mode {
        ui.text(tr("Mode"), a.cut_top(28.0).inset(4.0, 0.0), 12.5, 600, c.dim);
        let saving = st.battery.is_some_and(|b| b.saver);
        let items: Vec<_> = [Mode::Efficiency, Mode::Balanced, Mode::Performance].into_iter().map(|x| (mode_name(x).to_string(), !saving && x == m, Act::Mode(x))).collect();
        ui.segments(a.cut_top(40.0), &items);
        a.cut_top(12.0);
    }
    ui.text(tr("Plan"), a.cut_top(28.0).inset(4.0, 0.0), 12.5, 600, c.dim);
    let footer = a.cut_bottom(36.0);
    a.cut_bottom(8.0);
    if !st.plans.is_empty() {
        ui.out.body = Some((a, st.plans.len() as f32 * 42.0));
    }
    ui.button(footer, None, tr("Power settings"), Kind::Normal, Act::Url("ms-settings:powersleep".into()));
}

fn choice(ui: &mut Ui, r: Rect, label: &str, on: bool, act: Act) {
    let c = ui.c;
    ui.p.fill(r, 12.0, if on { c.accent.alpha(0.22) } else { c.card });
    let mut a = r.inset(14.0, 0.0);
    if on {
        ui.p.icon(g::CHECK, a.cut_right(20.0), 13.0, c.accent);
    }
    ui.text(label, a, 13.0, if on { 600 } else { 400 }, c.text);
    ui.spot(r, label, 12.0, act).role = Role::Radio(on);
}

pub fn body(ui: &mut Ui, q: Quick) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    match q {
        Quick::Tray if st.tray.is_empty() => {
            let keys = grid_keys(st, ui.ctx.w).collect::<Vec<_>>();
            let cols = tray_columns(a.w);
            for row in keys.chunks(cols) {
                let area = a.cut_top(TRAY_CELL);
                let width = area.w * row.len() as f32 / cols as f32;
                for (key, r) in row.iter().zip(area.center(width, area.h).columns(row.len(), 0.)) {
                    background_icon(ui, key, r, false);
                }
            }
        }
        Quick::Tray => {
            for i in tray(st) {
                let r = a.cut_top(46.0).inset(0.0, 2.0);
                let key = st.tray[i].pin_key.clone();
                let label = tray_label(st, i);
                let on = st.cfg.bar.tray_pins.contains(&key);
                ui.p.fill(r, 13.0, c.card);
                ui.toggle(r, 12.0, 13.0, on, &label, toggle_pin(key));
                let mut row = r.inset(12.0, 0.0);
                ui.picture(&IconRef::File(format!("tray:{i}")), row.cut_left(22.0).center(16.0, 16.0));
                row.cut_left(10.0);
                row.cut_right(54.0);
                ui.text(&label, row, 13.0, 500, c.text);
            }
        }
        Quick::Wifi => {
            vpn_rows(ui, &mut a);
            if !wifi_rows(st) {
                return;
            }
            for w in &st.net.networks {
                let r = a.cut_top(48.0).inset(0.0, 2.0);
                let action = if w.connected {
                    Act::Disconnect(w.ssid.clone())
                } else if let Some(method) = w.join() {
                    Act::Connect(w.ssid.clone(), method)
                } else {
                    Act::Url("ms-settings:network-wifi".into())
                };
                ui.spot(r, &w.ssid, 12.0, action).role = Role::Radio(w.connected);
                let mut r = r.inset(12.0, 0.0);
                ui.p.icon(g::WIFI[(w.signal as usize / 25).clamp(1, 4)], r.cut_left(20.0), 16.0, if w.connected { c.accent } else { c.text });
                r.cut_left(12.0);
                if w.secure {
                    ui.p.icon(g::LOCK, r.cut_right(18.0), 11.0, c.faint);
                }
                if w.connected {
                    ui.text(&w.ssid, rect(r.x, r.y + 4.0, r.w, 20.0), 13.0, 600, c.text);
                    ui.text(tr("Connected"), rect(r.x, r.y + 22.0, r.w, 16.0), 11.5, 400, c.dim);
                } else if st.net.joining.as_deref() == Some(&w.ssid) || w.unsupported {
                    ui.text(&w.ssid, rect(r.x, r.y + 4.0, r.w, 20.0), 13.0, 400, c.text);
                    ui.text(if w.unsupported { tr("Open in Windows settings") } else { tr("Connecting…") }, rect(r.x, r.y + 22.0, r.w, 16.0), 11.5, 400, c.dim);
                } else if st.net.failed.as_deref() == Some(&w.ssid) {
                    ui.text(&w.ssid, rect(r.x, r.y + 4.0, r.w, 20.0), 13.0, 400, c.text);
                    ui.text(tr("Could not connect"), rect(r.x, r.y + 22.0, r.w, 16.0), 11.5, 400, c.warn);
                } else {
                    ui.text(&w.ssid, r, 13.0, 400, c.text);
                }
                if st.wifi_ask.as_deref() == Some(&w.ssid) {
                    ui.out.reveal_to = Some(rect(a.x, a.y, a.w, WIFI_FORM));
                    let value = st.draft(Field::WifiPassword);
                    let ready = smooth_platform::net::password_ok(value);
                    let mut f = a.cut_top(46.0).inset(0.0, 4.0);
                    let label = tr("Connect");
                    let width = (ui.p.measure(label, 13.0, 600) + 32.0).ceil().max(90.0);
                    let connect = f.cut_right(width);
                    if ready {
                        ui.button(connect, None, label, Kind::Primary, Act::Submit(Field::WifiPassword));
                    } else {
                        ui.p.fill(connect, 14.0, c.track);
                        ui.center(label, connect, 13.0, 600, c.faint);
                    }
                    f.cut_right(8.0);
                    let hint = tr("8–63 ASCII characters or 64 hex digits");
                    ui.field(f, Field::WifiPassword, tr("Password"), Some(g::KEY), 13.0);
                    if let Some(s) = ui.out.spots.last_mut() {
                        s.detail = hint.into();
                    }
                    ui.text(hint, a.cut_top(24.0).inset(8.0, 0.0), 11.5, 400, if value.is_empty() || ready { c.dim } else { c.warn });
                    let label = tr("Remember this network");
                    let toggle = a.cut_top(36.0);
                    ui.toggle(toggle, 8.0, 12.0, st.wifi_remember, label, Act::RememberWifi);
                    let mut title = toggle.inset(8.0, 0.0);
                    title.cut_right(52.0);
                    ui.text(label, title, 13.0, 400, c.text);
                }
            }
        }
        Quick::Bluetooth => {
            for d in &st.net.devices {
                let mut r = a.cut_top(48.0).inset(12.0, 2.0);
                ui.p.icon(g::BLUETOOTH, r.cut_left(20.0), 15.0, if d.connected { c.accent } else { c.dim });
                r.cut_left(12.0);
                if let Some(b) = d.battery {
                    ui.right(&format!("{b}%"), r.cut_right(44.0), 12.5, 600, c.dim);
                }
                ui.text(&d.name, rect(r.x, r.y + 4.0, r.w, 20.0), 13.0, 600, c.text);
                ui.text(if d.connected { tr("Connected") } else { tr("Paired") }, rect(r.x, r.y + 22.0, r.w, 16.0), 11.5, 400, c.dim);
            }
        }
        Quick::Volume => {}
        Quick::Sound => {
            ui.text(tr("Play through"), a.cut_top(28.0).inset(4.0, 0.0), 12.5, 600, c.dim);
            if st.sound.devices.is_empty() {
                let label = if st.sound.device.is_empty() { tr("No output") } else { tr("Settings") };
                ui.button(a.cut_top(44.0).inset(0.0, 2.0), Some(g::SETTINGS), label, Kind::Normal, Act::Url("ms-settings:sound".into()));
            }
            for d in &st.sound.devices {
                let r = a.cut_top(44.0).inset(0.0, 2.0);
                choice(ui, r, &d.name, d.id == st.sound.device, Act::Output(d.id.clone()));
            }
            a.cut_top(12.0);
            ui.text(tr("Apps"), a.cut_top(28.0).inset(4.0, 0.0), 12.5, 600, c.dim);
            a.cut_top(4.0);
            sessions(ui, a);
        }
        Quick::Main if st.mixer => sessions(ui, a),
        Quick::Main => shortcuts(ui, a),
        Quick::Power => {
            for p in &st.plans {
                let r = a.cut_top(42.0).inset(0.0, 2.0);
                choice(ui, r, &p.name, p.active, Act::Plan(p.id));
            }
        }
    }
}

fn session_height(st: &State) -> f32 {
    st.sound.sessions.len().max(1) as f32 * 56.0
}

fn sessions(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    if st.sound.sessions.is_empty() {
        ui.text(tr("Nothing is playing"), a.cut_top(40.0).inset(4.0, 0.0), 13.0, 400, c.faint);
    }
    for s in &st.sound.sessions {
        let mut r = a.cut_top(56.0).inset(4.0, 2.0);
        let name = if s.exe.is_empty() { tr("System sounds").to_string() } else { st.app_name(&s.exe) };
        let i = r.cut_left(32.0).center(30.0, 30.0);
        if s.exe.is_empty() {
            ui.p.icon(g::SPEAKER, i, 18.0, c.dim);
        } else {
            ui.picture(&IconRef::App(s.exe.clone()), i);
        }
        ui.spot(i, &format!("{} {name}", if s.muted { tr("Unmute") } else { tr("Mute") }), 9.0, Act::MuteApp(s.exe.clone(), !s.muted)).role = Role::Toggle(s.muted);
        r.cut_left(12.0);
        let mut top = r.cut_top(24.0);
        let level = percent(s.volume);
        let label = if s.muted { format!("{} · {level}", tr("Muted")) } else { level };
        let width = (ui.p.measure(&label, 11.5, 400) + 6.0).ceil().max(48.0);
        ui.right(&label, top.cut_right(width), 11.5, 400, c.dim);
        top.cut_right(6.0);
        ui.text(&name, top, 12.5, 600, c.text);
        let line = r.cut_top(18.0);
        // Muting silences playback without moving the slider to zero. The
        // full stored value must remain visible and accessible while muted.
        let v = s.volume.clamp(0.0, 1.0);
        let color = if s.muted { c.dim } else { c.accent };
        let b = rect(line.x, line.cy() - 3.0, line.w, 6.0);
        ui.p.fill(b, 3.0, c.track);
        ui.p.fill(rect(b.x, b.y, (b.w * v).max(6.0), 6.0), 3.0, color);
        ui.p.circle(b.x + 6.0 + (b.w - 12.0) * v, b.cy(), 7.0, color.mix(c.text, 0.35));
        let s = ui.spot(line, &name, 0.0, Act::Slide(Slide::App(s.exe.clone())));
        s.role = Role::Slider;
        s.glow = None;
        s.value = v;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_controls_fit_narrow_displays_and_leave_slider_travel() {
        let look = smooth_platform::util::SystemLook::preview(true);
        let st = State::new(Default::default(), look);
        for w in [208.0, 240.0, 320.0, 375.0, 480.0, 800.0, 1920.0] {
            let ctx = Ctx { strip: None, apps: 1, monitor: 1, w, h: 360.0 };
            let (width, height) = size(&st, ctx, Quick::Volume);
            assert!(width + 2.0 * crate::layout::MARGIN <= w);
            let mut a = rect(0.0, 0.0, width, height).inset(VOLUME_PAD, VOLUME_PAD);
            let top = volume_row(a.cut_top(VOLUME_HEADER), VOLUME_LEVEL);
            let bottom = volume_row(a.cut_bottom(VOLUME_CONTROL), VOLUME_CONTROL);
            assert!(a.h >= VOLUME_GAP);
            assert!(bottom[1].w > bottom[1].h);
            for row in [top, bottom] {
                assert!(row.iter().all(|r| r.x >= VOLUME_PAD && r.right() <= width - VOLUME_PAD && r.w > 0.0));
                assert!(row.windows(2).all(|p| p[0].right() < p[1].x));
            }
        }
    }

    #[test]
    fn output_uses_the_current_endpoint_even_during_a_device_refresh() {
        let mut sound = smooth_platform::audio::Sound::default();
        sound.devices.push(smooth_platform::audio::Device { id: "a".into(), name: "USB".into(), headphones: true });
        assert_eq!(output(&sound).1, g::MUTE);
        sound.device = "a".into();
        assert_eq!(output(&sound), ("USB", g::HEADPHONES));
        sound.devices.clear();
        assert_eq!(output(&sound).1, g::SPEAKER);
        assert!(!output(&sound).0.is_empty());
    }

    #[test]
    fn tray_matches_the_visible_icons_on_each_monitor() {
        let look = smooth_platform::util::SystemLook::preview(true);
        let mut st = State::new(Default::default(), look);
        st.promoted = ["a", "b", "c", "d", "e", "f"].map(str::to_owned).to_vec();
        st.cfg.bar.tray_pins = ["removed", "e", "e", "b"].map(str::to_owned).to_vec();
        st.cfg.bar.tray_hidden = vec!["a".into()];
        assert_eq!(st.status_tray(780.0), ["e"]);
        assert_eq!(st.status_tray(960.0), ["e", "b"]);
        assert_eq!(st.status_tray(1920.0), ["e", "b", "c", "d", "f"]);
        assert_eq!(grid_keys(&st, 1920.).collect::<Vec<_>>(), ["a"]);
        let ctx = Ctx { strip: None, apps: 1, monitor: 1, w: 1920., h: 1080. };
        assert_eq!(grid_size(&st, ctx), (56., 56.));
        assert_eq!(grid_size(&st, Ctx { w: 960., ..ctx }), (176., 56.));
        assert_eq!(grid_keys(&st, 960.).collect::<Vec<_>>(), ["a", "c", "d", "f"]);
        st.promoted.push("g".into());
        st.cfg.bar.tray_hidden.clone_from(&st.promoted);
        // Explicit pins still win if a profile also lists the icon as hidden.
        assert_eq!(grid_size(&st, ctx), (216., 56.));
        st.cfg.bar.tray_pins.clear();
        assert_eq!(grid_size(&st, ctx), (176., 96.));
        st.promoted.clear();
        assert_eq!(grid_size(&st, ctx), (196., 56.));
    }

    #[test]
    fn mixer_keeps_volume_and_tray_in_place() {
        let look = smooth_platform::util::SystemLook::preview(true);
        let mut st = State::new(Default::default(), look);
        let ctx = Ctx { strip: None, apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
        let closed = size(&st, ctx, Quick::Main);
        st.mixer = true;
        assert_eq!(size(&st, ctx, Quick::Main), closed);
        assert_eq!(session_height(&st), 56.0);
        st.sound.sessions = vec![smooth_platform::audio::Session { exe: String::new(), volume: 0.5, muted: false, playing: true }; 10];
        assert_eq!(size(&st, ctx, Quick::Main), closed);
        assert_eq!(session_height(&st), 560.0);
    }
}
