//! The bar: the islands and the pill at rest.
use crate::state::*;
use crate::ui::*;
use smooth_compose::painter::Shared;
use smooth_compose::Align;
use smooth_core::agents::Phase;
use smooth_core::color::{Color, Palette};
use smooth_core::config::{Ai, BatteryText, Count, Detail, DiskShows, Island};
use smooth_core::date::{countdown, minutes, span, Date};
use smooth_core::feeds::Sky;
use smooth_core::i18n::{plural, tr, weekday_short};
use smooth_core::{rect, Rect};

pub const H: f32 = 42.0;
const SYMBOL: f32 = 16.0;
// Keep pinned icons, the tray arrow, Wi-Fi and the speaker on one pitch.
const STATUS_CELL: f32 = 26.;
pub const PILL_H: f32 = H;
/// Two insets, sender, dismiss button and at least 64 px for the caption.
pub const MIN_BANNER: f32 = 152.0;
/// The sprite of the mark, among those of the apps.
const START: &str = "start:";
/// The picture of a screenshot in the pill.
const SHOT_H: f32 = 34.0;
const SHOT_GAP: f32 = 6.0;
pub const SHOT_ROUND: f32 = 10.0;
pub const CODE_SIZE: (f32, f32) = (400.0, 196.0);

/// Shared spacing for each capsule. On the regular row the artwork, gauges
/// and application icons are 26 DIPs tall with 8 DIPs of clear space.
const SPACE: f32 = 8.0;
fn inset(height: f32) -> f32 {
    (height * SPACE / H).round().clamp(5.0, SPACE)
}

fn artwork(height: f32) -> f32 {
    (height - 2.0 * inset(height)).min(26.0)
}

/// Lays things out from left to right. Without a painter it only measures.
struct Flow<'u, 'a, 'p> {
    ui: Option<&'u mut Ui<'a, 'p>>,
    sh: &'u Shared,
    c: Palette,
    x: f32,
    h: f32,
}
impl<'a, 'p> Flow<'_, 'a, 'p> {
    fn add(&mut self, w: f32, f: impl FnOnce(&mut Ui<'a, 'p>, Rect)) {
        let r = rect(self.x, 0.0, w, self.h);
        if let Some(ui) = &mut self.ui {
            f(ui, r);
        }
        self.x += w;
    }
    fn gap(&mut self, w: f32) {
        self.x += w;
    }
    fn text(&mut self, s: &str, size: f32, weight: u16, col: Color) {
        self.sized(s, s, size, weight, col);
    }
    /// Text in the space `like` would take, so that the island does not twitch with every digit.
    fn sized(&mut self, s: &str, like: &str, size: f32, weight: u16, col: Color) {
        let w = self.sh.measure(s, size, weight, None).0.max(self.sh.measure(like, size, weight, None).0).ceil() + 1.0;
        self.add(w, |ui, r| ui.p.centered_label(s, r, size, weight, col));
    }
    fn icon(&mut self, glyph: char, size: f32, col: Color) {
        self.add(size + 2.0, |ui, r| ui.p.icon(glyph, r, size, col));
    }
    /// Measure and draw the same cell. Adjacent buttons share the space between their icons.
    fn status_button(&mut self, pad: f32, label: &str, act: Act, draw: impl FnOnce(&mut Self)) -> Option<&mut Spot> {
        let start = self.x;
        self.gap(pad);
        draw(self);
        self.gap(pad);
        let inset = ((self.h - 30.0) / 2.0).max(3.0);
        let r = rect(start, inset, self.x - start, self.h - 2.0 * inset);
        let ui = self.ui.as_deref_mut()?;
        let spot = ui.spot(r, label, rounded(ui, r), act);
        spot.alt = Act::Open(What::Menu(Menu::Bar));
        Some(spot)
    }
}

pub fn size(st: &State, sh: &Shared, ctx: Ctx, i: Island) -> (f32, f32) {
    let h = crate::layout::bar_metrics(st, ctx).0;
    let mut f = Flow { ui: None, sh, c: st.pal, x: 0.0, h };
    island(&mut f, st, ctx, i);
    (f.x.ceil(), h)
}
/// All hover and focus shapes follow the rounded end of their own box.
fn rounded(ui: &Ui, r: Rect) -> f32 {
    ui.st.cfg.bar.radius(r.w.min(r.h))
}
pub fn draw(ui: &mut Ui, i: Island) {
    let (st, ctx, c, h) = (ui.st, ui.ctx, ui.c, ui.p.area().h);
    let sh = ui.p.shared();
    if let Some(whole) = whole(st, ctx.monitor, i) {
        let a = ui.p.area();
        let s = ui.spot(a, &whole.0, rounded(ui, a), whole.1);
        if matches!(s.act, Act::Toggle(What::Quick(Quick::Volume))) {
            speaker(s, &st.sound, &percent(st.sound.volume));
        } else {
            s.alt = Act::Open(What::Menu(if smooth_core::config::Bar::WIDGETS.contains(&i) || i == Island::Pill { Menu::Block(i) } else { Menu::Bar }));
            s.detail = detail(st, i);
            s.take = st.shot.map(|s| s.id).filter(|_| i == Island::Pill && st.pill(ctx.monitor) == Pill::Shot);
            // Without words on it, it says them when pointed at.
            s.tip = (i == Island::Disk || i == Island::Ai && st.cfg.ai.detail == Detail::Rings).then(|| s.detail.clone());
        }
    }
    island(&mut Flow { ui: Some(ui), sh, c, x: 0.0, h }, st, ctx, i);
}

fn shown_drive(st: &State) -> Option<&smooth_platform::stats::Disk> {
    let selected = st.cfg.bar.disk_letter;
    st.stats.disks.iter().find(|d| selected.is_none_or(|pin| pin == d.letter))
}

fn drive_reading(f: &mut Flow, st: &State, compact: bool) {
    let c = f.c;
    let disk = shown_drive(st);
    let mode = st.cfg.bar.disk;
    let size = if compact { 12.5 } else { 13. };
    if compact {
        f.icon(g::DISK, SYMBOL, c.dim);
    } else {
        let v = disk.map_or(0., |d| match mode {
            DiskShows::Free => (1. - d.free as f32 / d.total.max(1) as f32).clamp(0., 1.),
            DiskShows::Activity => d.busy,
        });
        gauge(f, v, g::DISK);
    }
    f.gap(if compact { 5. } else { SPACE });
    if let Some(letter) = st.cfg.bar.disk_letter {
        f.text(&format!("{letter}:"), 12., 500, c.dim);
        f.gap(4.);
    }
    match (mode, disk) {
        (DiskShows::Free, Some(d)) => {
            f.text(&bytes(d.free), size, 600, c.text);
            if !compact {
                f.gap(5.);
                f.text(tr("free"), 12.5, 400, c.dim);
            }
        }
        (DiskShows::Activity, Some(d)) => f.sized(&percent(d.busy), "100%", size, 600, c.text),
        (_, None) => f.sized("—", "100%", size, 600, c.dim),
    }
}

/// What an island says, in words.
fn detail(st: &State, i: Island) -> String {
    let s = &st.stats;
    match i {
        Island::Memory if s.mem_total > 0 => format!("{}, {}", percent(s.mem_used as f32 / s.mem_total as f32), bytes(s.mem_used)),
        Island::Cpu => percent(s.cpu),
        Island::Disk => shown_drive(st).map_or_else(
            || tr("Drive unavailable").into(),
            |d| match st.cfg.bar.disk {
                DiskShows::Free => format!("{}: {} {}", d.letter, bytes(d.free), tr("free")),
                DiskShows::Activity => format!("{}: {} {}", d.letter, percent(d.busy), tr("active")),
            },
        ),
        Island::Network => format!("{} {}, {} {}", tr("Download"), speed(s.down), tr("Upload"), speed(s.up)),
        Island::Ai => {
            let all: Vec<_> = on_bar(st).map(|(p, w)| format!("{} {}", p.name, percent(st.cfg.ai.shown(w.used / 100.0)))).collect();
            let what = if st.cfg.ai.count == Count::Left && !all.is_empty() { format!("{} ", tr("Left:")) } else { String::new() };
            what + &all.join(", ")
        }
        Island::ScreenTime => span(st.screen.total(Date::of(st.now))),
        _ => String::new(),
    }
}

/// Islands that are one big button: what they are called and what they open.
fn whole(st: &State, monitor: isize, i: Island) -> Option<(String, Act)> {
    let w = |s: &'static str| Some((tr(s).to_string(), Act::Toggle(What::Widget(i))));
    match i {
        Island::Pill => Some(match st.pill(monitor) {
            Pill::Toast => {
                let t = st.toast.as_ref()?;
                (
                    if matches!(t.to, To::Attention(_)) {
                        format!("{} · {}", t.note.app, tr("Window requests attention"))
                    } else if t.external() && st.cfg.alerts.hide_banner_text {
                        format!("{} · {}", t.note.app, tr("New notification"))
                    } else {
                        format!("{}: {}. {}", t.note.app, t.note.title, t.note.body)
                    },
                    match &t.to {
                        To::Sender | To::Attention(_) => Act::NoteOpen(t.note.id, t.note.revision),
                        To::Thread(id) => Act::Agent(id.clone()),
                        To::Update => Act::Open(What::Update),
                    },
                )
            }
            Pill::Agents => match st.busy_agents()[..] {
                [a] => (format!("{}: {}", a.title, doing(a.phase)), Act::Agent(a.id.clone())),
                _ => ("T3 Code".into(), st.t3().map_or(Act::Toggle(What::Home), |a| Act::App(a.id.clone()))),
            },
            Pill::Volume => (tr("Volume").into(), Act::Toggle(What::Quick(Quick::Volume))),
            Pill::Shot => (tr("Screenshot").into(), Act::Open(What::Shot)),
            Pill::Code => (format!("{}: {}", tr("Copy"), st.code.as_ref()?.digits), Act::CopyCode),
            Pill::Media => (st.track.as_ref().map(|t| if t.artist.is_empty() { t.title.clone() } else { format!("{} – {}", t.title, t.artist) })?, Act::Toggle(What::Player)),
            _ => (tr("Home").to_string(), Act::Toggle(What::Home)),
        }),
        Island::Memory => w("Memory"),
        Island::Cpu => w("Processor"),
        Island::Disk => w("Disks"),
        Island::Network => w("Network"),
        Island::Ai => w("AI limits"),
        Island::Github => w("GitHub"),
        Island::ScreenTime => w("Screen time"),
        Island::Wallpaper => w("Wallpaper"),
        Island::Status | Island::Apps | Island::Tray => None,
    }
}

/// The AI accounts on the bar, each with the limit that stands for it.
fn on_bar(st: &State) -> impl Iterator<Item = (&smooth_core::usage::Plan, smooth_core::usage::Window)> {
    let seats = smooth_core::usage::seats(&st.cfg.ai, &st.accounts);
    st.accounts.iter().zip(seats).filter(|x| x.1 == smooth_core::config::Seat::Bar).filter_map(|(p, _)| Some((p, p.main(st.cfg.ai.number, utc(st))?)))
}

pub fn percent(v: f32) -> String {
    format!("{}%", (v.clamp(0.0, 1.0) * 100.0).round() as u32)
}
pub fn load_color(c: &Palette, v: f32) -> Color {
    if v > 0.92 {
        c.bad
    } else if v > 0.8 {
        c.warn
    } else {
        c.accent
    }
}
/// The empty part next to it. That is all there is to see of a limit with nothing left, so it has to say so.
pub fn load_track(c: &Palette, v: f32) -> Color {
    if v > 0.8 {
        load_color(c, v).alpha(0.3)
    } else {
        c.track
    }
}
/// How far a limit is used, in words.
pub fn limit(ai: &Ai, used: f32) -> String {
    let p = percent(ai.shown(used / 100.0));
    match ai.count {
        Count::Left => tr("{} left").replace("{}", &p),
        Count::Used => p,
    }
}
pub fn speed(v: f64) -> String {
    format!("{}/{}", bytes(v as u64), if smooth_core::i18n::russian() { "с" } else { "s" })
}

fn gauge(f: &mut Flow, v: f32, glyph: char) {
    let c = f.c;
    f.add(artwork(f.h), |ui, r| {
        ui.p.ring(r.cx(), r.cy(), r.w / 2.0 - 1.25, 2.4, v, load_color(&c, v), c.track);
        ui.p.icon(glyph, r, 10.0, c.dim);
    });
}

pub fn sky_glyph(s: Sky, day: bool) -> &'static str {
    match s {
        Sky::Clear if day => "☀️",
        Sky::Clear => "🌙",
        Sky::Partly if day => "⛅",
        Sky::Partly | Sky::Cloudy => "☁️",
        Sky::Fog => "🌫️",
        Sky::Rain => "🌧️",
        Sky::Snow => "🌨️",
        Sky::Storm => "⛈️",
    }
}
pub fn degrees(st: &State, t: f32) -> String {
    let t = if st.cfg.weather.units == smooth_core::config::Units::Fahrenheit { t * 1.8 + 32.0 } else { t };
    format!("{}°", t.round() as i32)
}
pub fn net_glyph(st: &State) -> char {
    let n = &st.net;
    if n.name.is_empty() {
        g::OFFLINE
    } else if n.wireless {
        g::WIFI[n.bars.min(4) as usize]
    } else {
        g::ETHERNET
    }
}
fn volume_detail(sound: &smooth_platform::audio::Sound, level: &str) -> String {
    if sound.device.is_empty() {
        tr("No output").into()
    } else if sound.muted {
        format!("{} · {level}", tr("Muted"))
    } else {
        level.into()
    }
}

fn speaker(spot: &mut Spot, sound: &smooth_platform::audio::Sound, level: &str) {
    spot.alt = Act::Open(What::Menu(Menu::Status(StatusPart::Volume)));
    spot.detail = volume_detail(sound, level);
    spot.tip = Some(format!("{} · {}", spot.label, spot.detail));
}

pub fn volume_glyph(st: &State) -> char {
    let s = &st.sound;
    match (s.volume * 100.0).round() as u32 {
        _ if s.muted || s.device.is_empty() => g::MUTE,
        0 => g::VOLUME[0],
        1..=33 => g::VOLUME[1],
        34..=66 => g::VOLUME[2],
        _ => g::VOLUME[3],
    }
}
pub fn battery_glyph(b: &smooth_platform::power::Battery) -> char {
    let i = (b.percent as usize + 5) / 10;
    if b.plugged {
        g::CHARGING[i.min(10)]
    } else {
        g::BATTERY[i.min(10)]
    }
}

pub(crate) fn battery_body(cell: Rect) -> Rect {
    // At right the contact extends 3.5 DIPs past the outline.
    cell.center(36.0, 18.0).offset(-1.75, 0.0)
}

/// Fixed width for 0–100%. The fill is a second cue, never behind low-contrast text.
pub(crate) fn numbered_battery(ui: &mut Ui, r: Rect, percent: u8, plugged: bool) {
    let c = ui.c;
    let percent = percent.min(100);
    let ink = if plugged {
        c.good
    } else if percent <= 15 {
        c.bad
    } else {
        c.text
    };
    let body = battery_body(r);
    ui.p.stroke(body, 4.5, 1.15, ink.alpha(0.82));
    ui.p.fill(rect(body.right() + 1.65, body.cy() - 3.0, 1.9, 6.0), 0.95, ink.alpha(0.86));
    let mut fill = body.inset(1.7, 1.7);
    fill.w *= f32::from(percent) / 100.0;
    if fill.w >= 0.6 {
        ui.p.fill(fill, 3.0_f32.min(fill.w * 0.5), ink.alpha(if plugged || percent <= 15 { 0.29 } else { 0.13 }));
    }
    let label = format!("{percent}%");
    let size = (11.5 * 30.0 / ui.p.measure("100%", 11.5, 600).max(1.0)).min(11.5);
    ui.p.centered_label(&label, body, size, 600, c.text);
}

fn pinned_tray(st: &State) -> impl Iterator<Item = usize> + '_ {
    st.cfg.bar.tray_pins.iter().filter_map(|key| st.tray.iter().position(|t| t.available() && t.pin_key == *key))
}

fn tray(f: &mut Flow, st: &State, ctx: Ctx) {
    let pins: Vec<_> = pinned_tray(st).collect();
    if pins.is_empty() {
        return;
    }
    let slots = ((ctx.w * 0.18 / 32.0) as usize).max(2);
    let visible = if pins.len() > slots { slots - 1 } else { pins.len() };
    let pad = ((f.h - 32.0) * 0.5).max(0.0);
    f.gap(pad);
    for &i in &pins[..visible] {
        f.add(32.0, |ui, r| super::quick::tray_icon(ui, i, r.center(32.0, 32.0)));
    }
    if visible < pins.len() {
        f.add(36.0, |ui, r| {
            let q = r.center(36.0, 32.0);
            ui.center(&format!("+{}", pins.len() - visible), q, 12.0, 600, ui.c.dim);
            ui.spot(q, tr("In the background"), rounded(ui, q), Act::Open(What::Quick(Quick::Main)));
        });
    }
    f.gap(pad);
}

fn island(f: &mut Flow, st: &State, ctx: Ctx, i: Island) {
    let c = f.c;
    let day = Date::of(st.now);
    match i {
        Island::Pill => return pill(f, st, st.pill(ctx.monitor)),
        Island::Apps => return apps(f, st, ctx),
        Island::Tray => return tray(f, st, ctx),
        Island::Status => {
            // Reserve Start and the app overflow even before the first
            // window opens. Measuring with the same insets as the painter
            // keeps the clock and its hit target inside the glass.
            let budget =
                ctx.w - 2.0 * crate::layout::side_gap(st, ctx) - if st.cfg.bar.module_enabled(Island::Apps) { dock_span(f.h, &st.cfg.bar) + st.cfg.bar.slot_width() + crate::layout::GAP } else { 0.0 };
            let tight = budget < 222.0;
            let pad = ((f.h - STATUS_CELL) * 0.5).max(0.0).min(if tight { 4.0 } else { 6.0 });
            f.gap(pad);
            // Give neighbouring buttons equal gutters on both sides of their symbols.
            let (outer, inner) = if tight { (3.0, 3.0) } else { (5.0, (STATUS_CELL - SYMBOL - 2.) / 2.) };
            let narrow = ctx.w < 870.0;
            let tiny = ctx.w < 600.0;
            if let Some(w) = st.weather.as_ref().filter(|_| !narrow) {
                let temp = degrees(st, w.temp);
                if let Some(s) = f.status_button(outer, tr("Weather"), Act::Toggle(What::Weather), |f| {
                    f.text(sky_glyph(w.sky, w.day), 14.0, 400, c.text);
                    f.gap(5.0);
                    f.text(&temp, 13.0, 600, c.text);
                }) {
                    s.alt = Act::Open(What::Menu(Menu::Status(StatusPart::Weather)));
                    s.detail = temp;
                }
            }
            for key in st.status_tray(ctx.w) {
                f.add(STATUS_CELL, |ui, r| super::quick::background_icon(ui, key, r.center(STATUS_CELL, (r.h - 6.0).min(30.0)), true));
            }
            f.add(STATUS_CELL, |ui, r| {
                let label = if st.cfg.bar.custom_tray { tr("Hidden icons") } else { tr("Windows tray") };
                if let Some((_, target)) = &st.tray_drag {
                    ui.p.fill(r.center(26.0, 26.0), 9.0, c.accent.alpha(if target.is_some() { 0.26 } else { 0.10 }));
                }
                ui.p.icon(g::UP, r, SYMBOL, c.text);
                let button = r.center(STATUS_CELL, (r.h - 6.0).min(30.0));
                let spot = ui.spot(button, label, rounded(ui, button), Act::Win10Tray);
                spot.tip = Some(label.into());
                spot.alt = Act::Open(What::Menu(Menu::Status(StatusPart::Tray)));
            });
            if let Some(s) = f.status_button(inner, tr("Wi-Fi and VPN"), Act::Toggle(What::Quick(Quick::Wifi)), |f| {
                if !tiny && !st.in_use.microphone.is_empty() {
                    f.icon(g::MIC, SYMBOL, c.warn);
                    f.gap(7.0);
                }
                if !tiny && !st.in_use.camera.is_empty() {
                    f.icon(g::CAMERA, SYMBOL, c.good);
                    f.gap(7.0);
                }
                // The Windows 10 Wi-Fi glyphs occupy one lower corner of the font box.
                // Keep the entire indicator centred, even at a weak signal level.
                if st.net.wireless && !st.net.name.is_empty() {
                    f.add(18.0, |ui, r| {
                        let ink = if st.net.online { c.text } else { c.dim };
                        let (x, y) = (r.cx(), r.cy() + 4.5);
                        ui.p.circle(x, y, 1.35, ink);
                        for level in 1..=3 {
                            let col = if st.net.bars > level { ink } else { c.faint };
                            ui.p.arc(x, y, 1.0 + 3.2 * level as f32, 1.45, -0.126, 0.126, col);
                        }
                    });
                } else {
                    f.icon(net_glyph(st), SYMBOL, if st.net.online { c.text } else { c.dim });
                }
            }) {
                s.alt = Act::Open(What::Menu(Menu::Status(StatusPart::Network)));
                s.detail = if st.net.name.is_empty() { tr("Not connected").into() } else { st.net.name.clone() };
                s.tip = Some(format!("{} · {}", s.label, s.detail));
            }
            let battery = st.battery.as_ref().filter(|_| !tiny);
            let level = if st.sound.device.is_empty() { "—".into() } else { percent(st.sound.volume) };
            let speaker_x = f.x + inner + 9.0;
            if let Some(s) = f.status_button(inner, tr("Volume"), Act::Toggle(What::Quick(Quick::Volume)), |f| {
                f.icon(volume_glyph(st), SYMBOL, if st.sound.muted || st.sound.device.is_empty() { c.dim } else { c.text });
                if !narrow && st.cfg.bar.show_volume {
                    f.gap(4.0);
                    f.sized(&level, "100%", 12.5, 400, c.dim);
                }
            }) {
                s.tip_dx = speaker_x - s.r.cx();
                speaker(s, &st.sound, &level);
            }
            if let Some(b) = battery {
                let battery_x = f.x + inner;
                if let Some(s) = f.status_button(inner, tr("Power"), Act::Toggle(What::Quick(Quick::Power)), |f| {
                    if st.cfg.bar.battery_text == BatteryText::Inside {
                        if b.plugged {
                            f.icon(g::BOLT, 11.0, c.good);
                        }
                        f.add(40.0, |ui, r| numbered_battery(ui, r, b.percent, b.plugged));
                    } else if b.plugged {
                        f.icon(battery_glyph(b), 20.0, c.text);
                    } else {
                        f.add(21.0, |ui, r| {
                            let ink = if b.percent <= 15 { c.bad } else { c.text };
                            let body = r.center(17.5, 10.0).offset(-1.25, 0.0);
                            ui.p.stroke(body, 2.5, 1.15, ink);
                            ui.p.fill(rect(body.right() + 1.0, r.cy() - 2.0, 1.5, 4.0), 0.75, ink);
                            let mut charge = body.inset(2.2, 2.2);
                            charge.w *= b.percent.min(100) as f32 / 100.0;
                            if charge.w > 0.0 {
                                ui.p.fill(charge, 0.8, ink);
                            }
                        });
                    }
                    if !narrow && st.cfg.bar.battery_text == BatteryText::Beside {
                        f.gap(4.0);
                        f.sized(&format!("{}%", b.percent), "100%", 12.5, 400, c.dim);
                    }
                }) {
                    s.alt = Act::Open(What::Menu(Menu::Status(StatusPart::Power)));
                    // Exclude the terminal, charging bolt and optional text.
                    let centre = if st.cfg.bar.battery_text == BatteryText::Inside {
                        battery_body(rect(0.0, 0.0, 40.0, 20.0)).cx() + if b.plugged { 13.0 } else { 0.0 }
                    } else if b.plugged {
                        11.0
                    } else {
                        9.25
                    };
                    s.tip_dx = battery_x + centre - s.r.cx();
                    s.detail = format!("{}%", b.percent);
                    s.tip = Some(format!("{} · {}", s.label, s.detail));
                }
            }
            if st.cfg.bar.show_language && !narrow && !st.input_language.1.is_empty() {
                f.add(30.0, |ui, r| {
                    let name = &st.input_language.1;
                    ui.p.centered_label(name, r, 12.0, 600, c.text);
                    let area = r.center(r.w, (r.h - 6.0).min(30.0));
                    let spot = ui.spot(area, &format!("{} · {name}", tr("Input language")), rounded(ui, area), Act::NextInputLanguage);
                    spot.alt = Act::Open(What::Menu(Menu::Status(StatusPart::Language)));
                    spot.tip = Some(tr("Next input language · Win+Space").into());
                });
            }
            if !tight {
                f.add(8.0, |ui, r| ui.p.fill(r.center(1.0, 16.0), 0.5, c.line));
            }
            let clock = st.clock(minutes(st.now));
            let reference = st.clock(12 * 60);
            let stacked = tight && budget - f.x - pad - outer * 2.0 < f.sh.measure(&reference, 13.5, 600, None).0.ceil() + 2.0;
            if let Some(s) = f.status_button(outer, tr("Home"), Act::Toggle(What::Home), |f| {
                if !narrow && st.cfg.bar.show_date {
                    f.text(&format!("{} {}", weekday_short(day.weekday()), day.d), 13.0, 400, c.dim);
                    f.gap(6.0);
                }
                if stacked {
                    f.add(36.0, |ui, r| {
                        if let Some((time, suffix)) = clock.split_once(' ') {
                            let mut rows = r.center(36., 25.);
                            ui.p.centered_label(time, rows.cut_top(14.0), 12., 600, c.text);
                            ui.p.centered_label(suffix, rows, 10., 500, c.dim);
                        } else {
                            ui.p.centered_label(&clock, r, 12., 600, c.text);
                        }
                    });
                } else {
                    f.sized(&clock, &reference, 13.5, 600, c.text);
                }
            }) {
                s.alt = Act::Open(What::Menu(Menu::Status(StatusPart::Clock)));
                s.detail = smooth_core::i18n::long_date(day) + ", " + &clock;
                if stacked {
                    s.tip = Some(s.detail.clone());
                }
            }
            f.gap(pad);
            return;
        }
        _ => {}
    }
    if st.cfg.bar.compact_on(st.layout_key(ctx.monitor)) && smooth_core::config::Bar::WIDGETS.contains(&i) {
        compact(f, st, i);
        return;
    }
    let pad = inset(f.h);
    f.gap(pad);
    match i {
        Island::Memory => {
            let s = &st.stats;
            let v = if s.mem_total > 0 { s.mem_used as f32 / s.mem_total as f32 } else { 0.0 };
            // The MDL2 version supplied with Windows 10 lacks the RAM glyph.
            f.add(artwork(f.h), |ui, r| {
                ui.p.ring(r.cx(), r.cy(), r.w / 2.0 - 1.25, 2.4, v, load_color(&c, v), c.track);
                let module = r.center(12.0, 6.5);
                ui.p.stroke(module, 1.1, 1.1, c.dim);
                for dx in [-3.0, 0.0, 3.0] {
                    ui.p.fill(rect(r.cx() + dx - 0.65, r.cy() - 1.2, 1.3, 2.4), 0.3, c.dim);
                    ui.p.fill(rect(r.cx() + dx - 0.65, module.bottom(), 1.3, 1.5), 0.3, c.dim);
                }
            });
            f.gap(8.0);
            f.sized(&percent(v), "88%", 13.0, 600, c.text);
            f.gap(6.0);
            f.sized(&bytes(s.mem_used), &bytes(s.mem_total), 12.5, 400, c.dim);
        }
        Island::Cpu => {
            let v = st.stats.cpu;
            f.icon(g::CPU, SYMBOL, c.dim);
            f.gap(SPACE);
            f.sized(&percent(v), "100%", 13.0, 600, c.text);
            f.gap(SPACE);
            f.add(48.0, |ui, r| {
                let h = super::chart_tail::<30>(st.cpu.iter().copied());
                ui.p.chart(r.center(r.w, 16.0_f32.min(r.h - 12.0)), &h, 1.6, load_color(&c, v), true);
            });
        }
        Island::Disk => drive_reading(f, st, false),
        Island::Network => {
            for (glyph, v) in [('↓', st.stats.down), ('↑', st.stats.up)] {
                f.text(&glyph.to_string(), 13.0, 600, c.accent);
                f.gap(4.0);
                f.sized(&speed(v), "88.8 MB/s", 12.5, 400, c.text);
                f.gap(if glyph == '↓' { 8.0 } else { 0.0 });
            }
        }
        Island::Ai => {
            let mut any = false;
            let cfg = &st.cfg.ai;
            if cfg.detail == Detail::Rings && on_bar(st).next().is_some() {
                // One small thing, quiet until a limit is nearly used up. The rest is a click away.
                f.x = (f.h - 24.0) / 2.0;
                f.add(24.0, |ui, r| {
                    for (i, (_, w)) in on_bar(st).take(3).enumerate() {
                        let v = w.used / 100.0;
                        ui.p.ring(r.cx(), r.cy(), 10.6 - 3.7 * i as f32, 2.3, cfg.shown(v), if v > 0.8 { load_color(&c, v) } else { c.dim }, load_track(&c, v));
                    }
                });
                f.x += (f.h - 24.0) / 2.0;
                return;
            }
            for (p, w) in on_bar(st) {
                let v = w.used / 100.0;
                let shown = cfg.shown(v);
                f.gap(if any { 12.0 } else { 0.0 });
                any = true;
                f.add(20.0, |ui, r| ui.p.ring(r.cx(), r.cy(), 8.5, 3.0, shown, load_color(&c, v), load_track(&c, v)));
                f.gap(7.0);
                if cfg.detail == Detail::Names {
                    f.text(&p.name, 12.5, 400, c.dim);
                    f.gap(5.0);
                }
                f.sized(&percent(shown), "88%", 13.0, 600, c.text);
            }
            if !any {
                f.icon(g::BOLT, 14.0, c.dim);
                f.gap(7.0);
                f.text(tr("AI limits"), 12.5, 400, c.dim);
            }
        }
        Island::Github => {
            let today = st.github.iter().find(|d| d.0 == day).map_or(0, |d| d.2);
            f.icon(g::CODE, SYMBOL, c.dim);
            f.gap(8.0);
            f.text(&today.to_string(), 13.0, 600, c.text);
            f.gap(5.0);
            f.text(tr("today"), 12.5, 400, c.dim);
            f.gap(9.0);
            for i in (0..7).rev() {
                let level = st.github.iter().find(|d| d.0 == day.add(-i)).map_or(0, |d| d.1);
                f.add(10.0, |ui, r| ui.p.fill(r.center(10.0, 10.0), 3.0, level_color(&c, level)));
                f.gap(if i > 0 { 3.0 } else { 0.0 });
            }
        }
        Island::ScreenTime => {
            for (id, _) in st.screen.top(day, 3) {
                f.add(20.0, |ui, r| ui.picture(&IconRef::App(id), r.center(20.0, 20.0)));
                f.gap(3.0);
            }
            f.gap(5.0);
            f.text(&span(st.screen.total(day)), 13.0, 600, c.text);
        }
        Island::Wallpaper => {
            f.add(74.0, |ui, r| {
                let r = r.inset(0.0, pad);
                match &st.wallpaper {
                    Some(b) => ui.p.image(b, r, r.h / 2.0, 1.0),
                    None => ui.p.icon(g::PICTURE, r, 16.0, c.dim),
                }
            });
            f.gap(pad);
            return;
        }
        _ => {}
    }
    f.gap(pad);
}

/// Seconds since 1970 in UTC; the state keeps local time.
pub fn utc(_: &State) -> i64 {
    smooth_platform::util::now()
}
pub fn level_color(c: &Palette, level: u8) -> Color {
    match level {
        0 => c.track,
        n => c.accent.alpha([0.35, 0.55, 0.78, 1.0][(n as usize - 1).min(3)]),
    }
}

pub fn narrow_width(st: &State, sh: &Shared, ctx: Ctx, i: Island) -> f32 {
    let mut f = Flow { ui: None, sh, c: st.pal, x: 0.0, h: crate::layout::bar_metrics(st, ctx).0 };
    compact(&mut f, st, i);
    f.x.ceil()
}

/// Keep a useful reading on the narrow row. Full details remain in the
/// widget's popup and its accessible description.
fn compact(f: &mut Flow, st: &State, i: Island) {
    let c = f.c;
    let stats = &st.stats;
    let pad = inset(f.h);
    f.gap(pad);
    match i {
        Island::Cpu => {
            f.icon(g::CPU, SYMBOL, c.dim);
            f.gap(5.0);
            f.sized(&percent(stats.cpu), "100%", 12.5, 600, c.text);
        }
        Island::Memory => {
            let v = stats.mem_used as f32 / stats.mem_total.max(1) as f32;
            f.add(18.0, |ui, r| ui.p.ring(r.cx(), r.cy(), 7.5, 2.2, v, load_color(&c, v), c.track));
            f.gap(5.0);
            f.sized(&percent(v), "100%", 12.5, 600, c.text);
        }
        Island::Disk => drive_reading(f, st, true),
        Island::Network => {
            f.text("↓", 13.0, 600, c.accent);
            f.gap(4.0);
            f.sized(&speed(stats.down), "88.8 MB/s", 12.5, 400, c.text);
        }
        Island::Github => {
            let today = st.github.iter().find(|d| d.0 == Date::of(st.now)).map_or(0, |d| d.2);
            f.icon(g::CODE, SYMBOL, c.dim);
            f.gap(5.0);
            f.text(&today.to_string(), 12.5, 600, c.text);
        }
        Island::Wallpaper => {
            f.add(26.0, |ui, r| {
                let box_ = r.center(26.0, (r.h - 10.0).min(20.0));
                if let Some(b) = &st.wallpaper {
                    ui.p.image(b, box_, 6.0, 1.0);
                } else {
                    ui.p.icon(g::PICTURE, box_, 16.0, c.dim);
                }
            });
        }
        _ => unreachable!(),
    }
    f.gap(pad);
}

/// Width of a dock with just Start. Allow a square icon to grow in
/// either rounded end without clipping its corners or moving its neighbour.
pub fn dock_span(height: f32, bar: &smooth_core::config::Bar) -> f32 {
    let radius = height * 0.5;
    let half = dock_icon(height, bar) * 0.5 * bar.growth();
    let high = half + lift(height, bar);
    // Minimum centre-to-end distance that keeps the top corner clear of
    // the curved border while zooming. Keep both caps identical.
    let reach = ((radius - 0.75).powi(2) - high.powi(2)).max(0.0).sqrt();
    2.0 * (radius + (half - reach).max(1.0) + 3.0).ceil()
}

fn dock_icon(height: f32, bar: &smooth_core::config::Bar) -> f32 {
    bar.icon_size.min(height - 10.0)
}

pub fn lift(height: f32, bar: &smooth_core::config::Bar) -> f32 {
    let room = (height - dock_icon(height, bar) * bar.growth()) * 0.5;
    f32::from(bar.hover_lift).min((room - 4.0).max(0.0))
}

fn apps(f: &mut Flow, st: &State, ctx: Ctx) {
    let c = f.c;
    let bar = &st.cfg.bar;
    let icon = dock_icon(f.h, bar);
    let slot = bar.slot_width();
    // Centre the outer icons in the rounded ends. Slot width controls
    // distance between centres only, even in a short Windows taskbar.
    let end = (dock_span(f.h, bar) - slot) * 0.5;
    let button = |r: Rect| {
        let d = (slot - 3.0).min(r.h - 6.0).min(36.0);
        r.center(d, d)
    };
    f.gap(end);
    f.add(slot, |ui, r| {
        let a = button(r);
        ui.out.sprites.push(Sprite { key: START.into(), r: a.center(icon, icon), draw: Drawn::Mark, magnify: true });
        let s = ui.spot(a, tr("Start"), rounded(ui, a), Act::Toggle(What::Start));
        s.alt = Act::Open(What::Menu(Menu::Status(StatusPart::Start)));
        // A dock icon moves independently of its hit area. Keep the keyboard
        // focus outline, but don't leave a stationary hover tile behind it.
        s.glow = None;
        s.pic = Some(START.into());
    });
    let tasks = st.tasks_on(ctx.monitor);
    let n = tasks.len().min(ctx.apps);
    for t in &tasks[..n] {
        f.add(slot, |ui, r| {
            let name = st.app_name(&t.id);
            let on = t.windows.contains(&st.active);
            let alert = st.alert(t);
            let open = if t.windows.is_empty() { String::new() } else { format!(", {}", plural(t.windows.len() as u64, "window", "windows", ["okno", "okna", "okien"])) };
            if on && bar.highlight_active {
                let tile = button(r);
                let tint = c.accent.alpha(if c.dark { 0.19 } else { 0.15 });
                ui.out.sprites.push(Sprite { key: format!("tile:{}", t.id), r: tile, draw: Drawn::Plate(tint, rounded(ui, tile)), magnify: false });
            }
            let s = ui.spot(button(r), &format!("{name}{open}"), rounded(ui, button(r)), Act::App(t.id.clone()));
            s.alt = Act::Open(What::Menu(Menu::App(t.id.clone())));
            s.tip = bar.labels.then_some(name);
            s.drag = Some(t.id.clone());
            s.glow = None;
            s.pic = s.drag.clone();
            let icon = r.center(icon, icon);
            let draw = match st.app_icon(&t.id) {
                Some(b) => Drawn::Icon(b, 1.0),
                None if t.id.eq_ignore_ascii_case(smooth_platform::apps::LEGACY_EDGE) => Drawn::Browser,
                None => Drawn::Window,
            };
            ui.out.sprites.push(Sprite { key: t.id.clone(), r: icon, draw, magnify: true });
            use smooth_core::config::AppIndicator;
            if !t.windows.is_empty() && (bar.indicator != AppIndicator::Off || alert) {
                let w = if bar.indicator == AppIndicator::Dot {
                    if on {
                        6.0
                    } else {
                        3.5
                    }
                } else if on {
                    16.0
                } else if t.windows.len() > 1 {
                    9.0
                } else {
                    4.0
                };
                let col = if alert {
                    c.warn
                } else if on {
                    c.accent
                } else {
                    c.faint
                };
                // An indicator belongs to its app, including while that app fades out.
                let key = format!("dot:{}", t.id);
                let h = if bar.indicator == AppIndicator::Dot { 2.75 } else { 2.0 };
                let pad = (((r.h - icon.h) * 0.5 - h) * 0.5).clamp(1.5, 3.0);
                let y = if bar.edge == smooth_core::config::Edge::Top { r.y + pad } else { r.bottom() - pad - h };
                ui.out.sprites.push(Sprite { key, r: rect(r.cx() - w / 2.0, y, w, h), draw: Drawn::Plate(col, h * 0.5), magnify: false });
            }
        });
    }
    if n < tasks.len() {
        f.add(slot, |ui, r| {
            let alert = tasks[n..].iter().any(|t| st.alert(t));
            ui.p.icon(g::MORE, r, 16.0, if alert { c.warn } else { c.dim });
            ui.spot(button(r), tr("More apps"), rounded(ui, button(r)), Act::Toggle(What::Widget(Island::Apps))).glow = None;
        });
    }
    f.gap(end);
}

/// What an agent is up to.
pub fn doing(p: Phase) -> &'static str {
    match p {
        Phase::Question => tr("Waiting for your answer"),
        Phase::Approval => tr("Waiting for your permission"),
        Phase::Failed => tr("Stopped by an error"),
        Phase::Done => tr("Finished"),
        Phase::Working | Phase::Idle => tr("At work"),
    }
}
pub fn greeting(st: &State) -> String {
    let hello = match minutes(st.now) / 60 {
        5..=11 => tr("Good morning"),
        12..=17 => tr("Good afternoon"),
        18..=22 => tr("Good evening"),
        _ => tr("Good night"),
    };
    let name = if st.cfg.general.name.is_empty() { st.user.split(' ').next().unwrap_or("") } else { &st.cfg.general.name };
    if name.is_empty() {
        hello.into()
    } else {
        format!("{hello}, {name}")
    }
}
/// The colour of the album cover, if that is wanted and there is one.
pub fn music_color(st: &State) -> Color {
    st.cover.as_ref().and_then(|c| c.2).filter(|_| st.cfg.look.album_colour && !st.strong_contrast()).unwrap_or(st.pal.accent)
}

/// Where the picture of a screenshot sits in the pill.
pub fn shot_place(st: &State) -> Option<Rect> {
    let p = st.stash.get(st.shot?.id)?.picture?;
    let w = (SHOT_H * p.w as f32 / p.h.max(1) as f32).clamp(SHOT_H, 64.0).round();
    Some(rect(SHOT_GAP, (PILL_H - SHOT_H) / 2.0, w, SHOT_H))
}

/// Keep title and subtitle centred as a pair even in the short Windows strip.
fn caption_rows(r: Rect) -> (Rect, Rect) {
    let h = (r.h - 2.0).min(30.0);
    let first = h * 0.52;
    let y = r.cy() - h * 0.5;
    (rect(r.x, y, r.w, first), rect(r.x, y + first, r.w, h - first))
}

fn banner_lines<'a>(privacy: bool, app: &'a str, title: &'a str, body: &'a str) -> (&'a str, std::borrow::Cow<'a, str>) {
    let name = if app.is_empty() { tr("Notifications") } else { app };
    if privacy {
        return (name, tr("New notification").into());
    }
    let body = if body.is_empty() {
        name.into()
    } else if body.contains('\n') {
        body.replace('\n', " · ").into()
    } else {
        body.into()
    };
    (if title.is_empty() { name } else { title }, body)
}

fn draw_banner_lines(ui: &Ui, r: Rect, title: &str, body: &str) {
    if r.h < 31.0 {
        ui.text(title, r, 13.0, 600, ui.c.text);
        return;
    }
    let (top, sub) = caption_rows(r);
    ui.text(title, top, 13.0, 600, ui.c.text);
    ui.text(body, sub, 11.5, 400, ui.c.dim);
}

/// A local sample uses the same text and layout as a real banner. No reader,
/// system notification or change to the live queue is involved.
pub(super) fn banner_sample(ui: &mut Ui, mut r: Rect) {
    let (title, body) = banner_lines(ui.st.cfg.alerts.hide_banner_text, tr("Calendar"), tr("Team meeting"), tr("Starts in 15 minutes"));
    ui.p.fill(r, 10., ui.c.card);
    r = r.inset(12., 0.);
    let label = tr("Test banner");
    let hint = tr("Local preview. This adds nothing to Windows notifications.");
    let disabled = ui.st.preview_blocked();
    let w = (ui.p.measure(label, 13., 600) + 48.).max(disabled.map_or(0., |s| ui.p.measure(s, 12., 400) + 8.));
    if r.w >= w + 205. {
        let control = r.cut_right(w).center(w, 32.);
        if let Some(reason) = disabled {
            ui.center(reason, control, 12., 400, ui.c.dim);
        } else {
            ui.button(control, Some(g::PLAY), label, Kind::Normal, Act::TestBanner).tip = Some(hint.into());
        }
    } else {
        let control = r.cut_right(32.).center(32., 32.);
        if disabled.is_some() {
            ui.p.icon(g::PAUSE, control, 15., ui.c.dim);
        } else {
            ui.icon_button(control, g::PLAY, label, Act::TestBanner).tip = Some(label.into());
        }
    }
    r.cut_right(8.);
    ui.p.icon(g::BELL, r.cut_left(24.), 18., ui.c.dim);
    r.cut_left(10.);
    draw_banner_lines(ui, r, title, &body);
}

pub fn resting_width(st: &State, sh: &Shared, ctx: Ctx) -> f32 {
    let kind = st.resting_pill();
    if kind == Pill::Idle {
        return 0.;
    }
    let mut f = Flow { ui: None, sh, c: st.pal, x: 0.0, h: crate::layout::bar_metrics(st, ctx).0 };
    pill(&mut f, st, kind);
    f.x.ceil()
}

fn pill(f: &mut Flow, st: &State, kind: Pill) {
    let c = f.c;
    match kind {
        Pill::Idle => f.add(H, |ui, r| ui.p.icon(g::HOME, r, 16.0, c.text)),
        Pill::Agents => {
            let list = st.busy_agents();
            let Some(a) = list.first() else { return };
            let waits = a.phase.waits();
            f.gap(inset(f.h));
            f.add(26.0, |ui, r| match st.t3() {
                Some(a) => ui.picture(&IconRef::App(a.id.clone()), r.center(26.0, 26.0)),
                None => ui.p.icon(g::CODE, r, 16.0, c.dim),
            });
            f.gap(10.0);
            let n = list.len() as u64;
            let title = match n {
                1 => a.title.clone(),
                _ if waits => plural(n, "agent waits for you", "agents wait for you", ["agent czeka na Ciebie", "agenci czekają na Ciebie", "agentów czeka na Ciebie"]),
                _ => plural(n, "agent at work", "agents at work", ["agent pracuje", "agenci pracują", "agentów pracuje"]),
            };
            let w = f.sh.measure(&title, 13.0, 600, None).0.ceil() + 2.0;
            f.add(w.clamp(60.0, 230.0), |ui, r| {
                if n > 1 {
                    return ui.text(&title, r, 13.0, 600, if waits { c.warn } else { c.text });
                }
                let (top, sub) = caption_rows(r);
                ui.text(&title, top, 13.0, 600, c.text);
                ui.text(doing(a.phase), sub, 11.5, 400, if waits { c.warn } else { c.dim });
            });
            f.gap(inset(f.h));
        }
        Pill::Media => {
            let Some(t) = &st.track else { return };
            let cover = artwork(f.h);
            f.gap(inset(f.h));
            f.add(cover, |ui, r| {
                let r = r.center(cover, cover);
                match &st.cover {
                    Some(k) => ui.p.image(&k.1, r, rounded(ui, r), 1.0),
                    None => ui.picture(&IconRef::App(t.app.clone()), r),
                }
            });
            f.gap(SPACE);
            let w = f.sh.measure(&t.title, 13.0, 600, None).0.max(f.sh.measure(&t.artist, 11.5, 400, None).0).ceil() + 2.0;
            let shown = w.clamp(60.0, 210.0);
            f.add(shown, |ui, r| {
                let full = ui.p.measure(&t.title, 13.0, 600);
                let (top, sub) = caption_rows(r);
                let (title, artist) = if t.artist.is_empty() || r.h < 31.0 { (r, None) } else { (top, Some(sub)) };
                let style = Ui::style(13.0, 600, c.text, Align::Left);
                if full > r.w && st.cfg.look.marquee && st.animates() {
                    ui.out.marquee = Some((title, t.title.clone(), style));
                } else {
                    ui.p.text(&t.title, title, style);
                }
                if let Some(a) = artist {
                    ui.text(&t.artist, a, 11.5, 400, c.dim);
                }
            });
            if st.cfg.bar.visualizer && st.animates() {
                f.gap(SPACE);
                f.add(26.0, |ui, r| ui.out.wave = Some((r.center(26.0, 20.0), music_color(st))));
            }
            f.gap(inset(f.h));
        }
        Pill::Timer => {
            let Some(t) = &st.timer else { return };
            let left = t.left().as_secs_f32();
            f.gap(inset(f.h));
            f.add(28.0, |ui, r| {
                ui.p.ring(r.cx(), r.cy(), 12.0, 3.0, left / t.total.max(1) as f32, c.accent, c.track);
                ui.p.icon(if t.focus { g::FOCUS } else { g::TIMER }, r, 11.0, c.dim);
            });
            f.gap(10.0);
            f.sized(&countdown(left.ceil() as i64), &countdown(t.total), 15.0, 600, c.text);
            f.gap(8.0);
            f.text(
                if t.paused.is_some() {
                    tr("Paused")
                } else if t.focus {
                    tr("Focus")
                } else {
                    tr("Timer")
                },
                12.5,
                400,
                c.dim,
            );
            f.gap(10.0);
            f.add(30.0, |ui, r| {
                let r = r.center(30.0, 30.0);
                let (gl, l) = if t.paused.is_some() { (g::PLAY, tr("Resume")) } else { (g::PAUSE, tr("Pause")) };
                ui.icon_button(r, gl, l, Act::TimerPause);
            });
            f.gap(inset(f.h));
        }
        Pill::Toast => {
            let Some(t) = &st.toast else {
                return;
            };
            let n = &t.note;
            let privacy = t.external() && st.cfg.alerts.hide_banner_text;
            let (title, body) =
                if matches!(t.to, To::Attention(_)) { (n.app.as_str(), std::borrow::Cow::Borrowed(tr("Window requests attention"))) } else { banner_lines(privacy, &n.app, &n.title, &n.body) };
            f.gap(inset(f.h));
            let d = artwork(f.h);
            f.add(d, |ui, r| match smooth_core::color::Color::parse(&body) {
                _ if privacy => ui.p.icon(g::BELL, r, 19., c.dim),
                _ if !n.aumid.is_empty() || n.face.is_some() => ui.sender(n, r.center(d, d)),
                Some(picked) => ui.p.fill(r.center(d, d), d / 2.0, picked),
                None if n.app == smooth_core::APP => super::welcome::mark(ui, r.center(d, d)),
                None => ui.p.icon(g::BELL, r, 20.0, c.dim),
            });
            f.gap(SPACE);
            let w = f.sh.measure(title, 13.5, 600, None).0.max(f.sh.measure(&body, 12.5, 400, None).0).clamp(150.0, 330.0).ceil() + 2.0;
            let trailing = 8.0 + 30.0 + inset(f.h);
            let w = f.ui.as_ref().map_or(w, |ui| w.min((ui.p.area().w - f.x - trailing).max(0.0)));
            f.add(w, |ui, r| {
                draw_banner_lines(ui, r, title, &body);
            });
            f.gap(8.0);
            f.add(30.0, |ui, r| {
                ui.icon_button(r.center(28.0, 28.0), g::CLOSE, tr("Dismiss"), Act::NoteDismiss(n.id, n.revision));
            });
            f.gap(inset(f.h));
        }
        Pill::Shot => {
            let Some((shot, item, place)) = st.shot.and_then(|s| Some((s, st.stash.get(s.id)?, shot_place(st)?))) else { return };
            f.gap(SHOT_GAP);
            f.add(place.w, |ui, r| {
                let r = r.center(place.w, place.h);
                match item.face().and_then(|p| st.icon(&format!("{}{p}", crate::icons::BIG))) {
                    Some(b) if !shot.away => {
                        ui.p.image(&b, r, SHOT_ROUND, 1.0);
                        ui.p.stroke(r, SHOT_ROUND, 1.0, c.line);
                    }
                    // Its place, until it is there.
                    _ => ui.p.fill(r, SHOT_ROUND, c.track),
                }
            });
            f.gap(11.0);
            let (title, sub) = (tr("Screenshot"), tr("Drag it anywhere"));
            let w = f.sh.measure(title, 13.0, 600, None).0.max(f.sh.measure(sub, 11.5, 400, None).0).ceil() + 2.0;
            f.add(w, |ui, r| {
                let (top, lower) = caption_rows(r);
                ui.text(title, top, 13.0, 600, c.text);
                ui.text(sub, lower, 11.5, 400, c.dim);
            });
            f.gap(SHOT_GAP);
        }
        Pill::Code => {
            let Some(k) = &st.code else { return };
            f.gap(inset(f.h));
            f.icon(g::KEY, 14.0, c.dim);
            f.gap(9.0);
            f.text(&spaced(&k.digits), 16.0, 600, c.text);
            f.gap(10.0);
            f.icon(if k.copied { g::CHECK } else { g::COPY }, 14.0, if k.copied { c.good } else { c.dim });
            f.gap(inset(f.h));
        }
        Pill::Volume => {
            let v = st.sound.volume;
            f.gap(inset(f.h));
            f.icon(volume_glyph(st), SYMBOL, c.text);
            f.gap(12.0);
            if st.sound.device.is_empty() {
                f.text(tr("No output"), 13.0, 600, c.dim);
                f.gap(inset(f.h));
                return;
            }
            f.add(130.0, |ui, r| {
                let b = rect(r.x, r.cy() - 3.0, r.w, 6.0);
                ui.p.fill(b, 3.0, c.track);
                ui.p.fill(rect(b.x, b.y, (b.w * v).max(if v > 0.0 { 6.0 } else { 0.0 }), b.h), 3.0, if st.sound.muted { c.dim } else { c.accent });
            });
            f.gap(12.0);
            f.sized(&percent(v), "100%", 13.0, 600, c.text);
            f.gap(inset(f.h));
        }
        Pill::Next(i) => {
            let e = &st.events[i];
            let min = (e.start - st.now + 59) / 60;
            f.gap(inset(f.h));
            f.icon(g::CALENDAR, 15.0, c.accent);
            f.gap(10.0);
            let w = f.sh.measure(&e.title, 13.0, 600, None).0.min(210.0).ceil() + 1.0;
            f.add(w, |ui, r| ui.text(&e.title, r, 13.0, 600, c.text));
            f.gap(8.0);
            f.text(&if min > 0 { format!("{} {min} {}", tr("in"), if smooth_core::i18n::russian() { "мин" } else { "min" }) } else { tr("now").to_string() }, 12.5, 400, c.dim);
            f.gap(inset(f.h));
        }
    }
}

/// `482913` → `482 913`.
pub fn spaced(d: &str) -> String {
    let n = d.chars().count();
    if n < 5 || d.contains(['-', ' ']) {
        return d.into();
    }
    d.chars().take(n / 2).chain([' ']).chain(d.chars().skip(n / 2)).collect()
}

/// A one-time code from a notification.
pub fn code(ui: &mut Ui) {
    let Some(k) = &ui.st.code else { return };
    let c = ui.c;
    let mut a = ui.p.area().inset(22.0, 20.0);
    let mut head = a.cut_top(22.0);
    ui.icon_button(head.cut_right(24.0), g::CLOSE, tr("Close"), Act::Close);
    ui.p.icon(g::KEY, head.cut_left(18.0), 14.0, c.dim);
    head.cut_left(8.0);
    ui.text(&format!("{} {}", tr("Code from"), k.from), head, 13.0, 400, c.dim);
    a.cut_top(16.0);
    let row = a.cut_top(60.0);
    let n = k.digits.chars().count();
    let half = if n >= 5 { n / 2 } else { n };
    let (w, gap, mid) = (((row.w - 16.0) / n as f32 - 6.0).min(48.0), 6.0, 14.0);
    let total = n as f32 * w + (n as f32 - 1.0) * gap + if half < n { mid - gap } else { 0.0 };
    let mut x = row.cx() - total / 2.0;
    for (i, ch) in k.digits.chars().enumerate() {
        let r = rect(x, row.y, w, row.h);
        ui.p.fill(r, 13.0, if k.copied { c.good.alpha(0.22) } else { c.card });
        ui.center(&ch.to_string(), r, 28.0, 600, if k.copied { c.good } else { c.text });
        x += w + if i + 1 == half { mid } else { gap };
    }
    let b = a.cut_bottom(38.0);
    let (gl, l) = if k.copied { (g::CHECK, tr("Copied")) } else { (g::COPY, tr("Copy")) };
    ui.button(b, Some(gl), l, if k.copied { Kind::Normal } else { Kind::Primary }, Act::CopyCode);
}

#[cfg(test)]
mod tests {
    #[test]
    fn unavailable_selected_drive_does_not_fall_back_to_another_volume() {
        use super::{detail, shown_drive, tr, Island, State};
        let mut st = State::new(Default::default(), smooth_platform::util::SystemLook::preview(true));
        st.stats.disks = ['C', 'D'].map(|letter| smooth_platform::stats::Disk { letter, ..Default::default() }).to_vec();
        assert_eq!(shown_drive(&st).unwrap().letter, 'C');
        st.cfg.bar.disk_letter = Some('D');
        assert_eq!(shown_drive(&st).unwrap().letter, 'D');
        st.stats.disks.pop();
        assert!(shown_drive(&st).is_none());
        assert_eq!(detail(&st, Island::Disk), tr("Drive unavailable"));
    }

    #[test]
    fn speaker_distinguishes_mute_from_zero_and_no_output() {
        let mut sound = smooth_platform::audio::Sound { device: "a".into(), volume: 0.67, muted: true, ..Default::default() };
        let level = super::percent(sound.volume);
        let detail = super::volume_detail(&sound, &level);
        assert!(detail.contains("67%"));
        assert_ne!(detail, level);
        sound.muted = false;
        assert_eq!(super::volume_detail(&sound, &level), "67%");
        sound.volume = 0.0;
        assert_eq!(super::volume_detail(&sound, &super::percent(sound.volume)), "0%");
        sound.device.clear();
        assert!(!super::volume_detail(&sound, &level).contains('%'));
    }

    #[test]
    fn playing_and_paused_tracks_open_their_own_panel() {
        use super::*;
        let look = smooth_platform::util::SystemLook::preview(true);
        let mut st = State::new(Default::default(), look);
        st.cfg.home.media = false;
        for playing in [true, false] {
            st.track = Some(smooth_platform::media::Track {
                generation: 1,
                app: "Video".into(),
                title: "Test".into(),
                artist: String::new(),
                cover: None,
                playing,
                position: 0.0,
                duration: 10.0,
                at: std::time::Instant::now(),
                can_next: false,
                can_prev: false,
                can_play_pause: true,
                can_seek: true,
                sources: 1,
            });
            assert!(matches!(whole(&st, st.main, Island::Pill), Some((label, Act::Toggle(What::Player))) if label == "Test"));
        }
        st.cfg.bar.show_media = false;
        assert!(st.pill(st.main) != Pill::Media);
        assert!(st.track.is_some());
        assert_eq!(crate::overlay::panel_owner(&What::Player), Some(Island::Pill));
        assert_eq!(crate::overlay::panel_owner(&What::Home), Some(Island::Status));
        for w in [What::Island(Island::Apps), What::Island(Island::Pill), What::Windows("Video".into())] {
            assert_eq!(crate::views::topics(&w) & crate::views::topic::POSITION, 0);
        }
    }

    #[test]
    fn private_banners_have_no_message_in_accessible_text_or_pixels() {
        use super::*;
        let look = smooth_platform::util::SystemLook::preview(true);
        let mut st = State::new(Default::default(), look);
        let mut note = smooth_platform::notify::Note {
            id: 42,
            app: "Chat".into(),
            aumid: "chat.id".into(),
            title: "private title".into(),
            body: "private body".into(),
            at: 1,
            revision: 8,
            face: None,
            link: None,
        };
        let active = || std::time::Duration::from_secs(30);
        st.toast = Some(Toast::banner(note.clone(), active()));
        st.cfg.alerts.hide_banner_text = true;
        let (label, action) = whole(&st, st.main, Island::Pill).unwrap();
        assert!(label.contains("Chat") && !label.contains("private"));
        assert!(matches!(action, Act::NoteOpen(42, 8)));
        st.cfg.alerts.banners_on_main = true;
        let (other, act) = whole(&st, st.main + 1, Island::Pill).unwrap();
        assert!(!other.contains("Chat") && !other.contains("private") && !matches!(act, Act::NoteOpen(..)));
        let (title, body) = banner_lines(true, &note.app, &note.title, &note.body);
        assert!(title == "Chat" && !body.contains("private"));
        st.notes.push(note.clone());
        assert!(st.sender_for_mute(42, 8).is_some());
        assert!(st.sender_for_mute(42, 9).is_none());
        st.notes[0].aumid.clear();
        assert!(st.sender_for_mute(42, 8).is_none());
        note.id = 0;
        let old = Toast::banner(note.clone(), active());
        let next = Toast::banner(note, active());
        assert!(!next.matches(0, old.note.revision));
    }

    #[test]
    fn temporary_volume_indicator_opens_the_volume_panel() {
        use super::*;
        let look = smooth_platform::util::SystemLook::preview(true);
        let mut st = State::new(Default::default(), look);
        st.volume_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(30));
        let (label, action) = whole(&st, st.main, Island::Pill).unwrap();
        assert!(!label.is_empty());
        assert!(matches!(action, Act::Toggle(What::Quick(Quick::Volume))));
    }

    #[test]
    fn enlarged_end_icons_stay_inside_the_round_ends() {
        for h in [28.0_f32, 32.0, 36.0, 42.0] {
            for icon_size in [18.0, 26.0, 32.0] {
                for hover_lift in [0, 2, 4, 6] {
                    for hover_zoom in 1..=smooth_core::config::Bar::MAX_ZOOM {
                        let bar = smooth_core::config::Bar { icon_size, hover_lift, hover_zoom, ..Default::default() };
                        let outer = super::dock_span(h, &bar) * 0.5;
                        let radius = h * 0.5;
                        let half = super::dock_icon(h, &bar) * bar.growth() * 0.5;
                        let dx = (radius - outer + half).max(0.0);
                        assert!(dx.hypot(half + super::lift(h, &bar)) < radius);
                    }
                }
            }
        }
    }

    #[test]
    fn two_line_captions_keep_both_outer_margins() {
        for h in [28.0, 32.0, 36.0, 42.0] {
            let r = super::rect(8.0, 3.0, 122.0, h);
            let (top, sub) = super::caption_rows(r);
            assert!(top.y > r.y && sub.bottom() < r.bottom());
            assert!((top.bottom() - sub.y).abs() < 0.01);
            assert!(((top.y - r.y) - (r.bottom() - sub.bottom())).abs() < 0.01);
        }
    }

    #[test]
    fn codes_are_split_in_half() {
        assert_eq!(super::spaced("482913"), "482 913");
        assert_eq!(super::spaced("1234"), "1234");
        assert_eq!(super::spaced("AB-12-CD"), "AB-12-CD");
    }
}
