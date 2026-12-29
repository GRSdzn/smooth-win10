//! Settings. One TOML file; anything missing or wrong falls back to its default.
use crate::color::Color;
use crate::feeds::Town;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

macro_rules! choice {
    ($(#[$m:meta])* $n:ident { $($v:ident),+ }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum $n { #[default] $($v),+ }
        impl $n { pub const ALL: &'static [$n] = &[$($n::$v),+]; }
    };
}

choice!(Edge { Bottom, Top });
choice!(Entrance { AirFocus, Glide, Glass, Wave, Dock, Off });
choice!(MotionCurve { Smooth, EaseOut, EaseIn, Linear });

impl MotionCurve {
    /// Control heights with a linear time axis (x = 1/3 and 2/3).
    /// The compositor and the hit/blur/diagram samplers use the same curve.
    pub fn controls(self) -> (f32, f32) {
        match self {
            Self::Smooth => (0.0, 1.0),
            Self::EaseOut => (2.0 / 3.0, 1.0),
            Self::EaseIn => (0.0, 1.0 / 3.0),
            Self::Linear => (1.0 / 3.0, 2.0 / 3.0),
        }
    }

    pub fn sample(self, time: f32) -> f32 {
        let t = time.clamp(0.0, 1.0);
        match self {
            Self::Smooth => t * t * (3.0 - 2.0 * t),
            Self::EaseOut => t * (2.0 - t),
            Self::EaseIn => t * t,
            Self::Linear => t,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Transition {
    pub effect: Entrance,
    pub curve: MotionCurve,
    pub duration_ms: u16,
    pub delay_ms: u16,
}

impl Transition {
    pub const MIN_DURATION: u16 = 80;
    pub const MAX_DURATION: u16 = 650;
    pub const MAX_DELAY: u16 = 500;

    /// (Start, end) in ms for one uninterrupted bar transition. Both the
    /// settings diagram and compositor use the same positions and staggers.
    pub fn interval(self, rank: usize, follow_centre: bool) -> (u16, u16) {
        if self.effect == Entrance::Off {
            return (0, 0);
        }
        let extra = match self.effect {
            Entrance::AirFocus if follow_centre => 70,
            Entrance::Wave => rank.min(7) as u16 * 35,
            _ => 0,
        };
        let start = self.delay_ms.min(Self::MAX_DELAY) + extra;
        (start, start + self.duration_ms.clamp(Self::MIN_DURATION, Self::MAX_DURATION))
    }
}
#[cfg(test)]
mod timing_tests {
    use super::*;
    #[test]
    fn compositor_and_software_use_the_same_monotone_curve() {
        for &curve in MotionCurve::ALL {
            let (y1, y2) = curve.controls();
            let mut last = 0.0;
            assert_eq!(curve.sample(-1.), 0.);
            for i in 0..=1024 {
                let t = i as f32 / 1024.;
                let u = 1. - t;
                let v = curve.sample(t);
                let direct = 3. * u * u * t * y1 + 3. * u * t * t * y2 + t * t * t;
                assert!((direct - v).abs() <= 0.000001);
                assert!(last <= v && v <= 1.);
                last = v;
            }
            assert_eq!(curve.sample(2.), 1.);
        }
    }

    #[test]
    fn independent_curves_roundtrip_while_legacy_timing_defaults_to_smooth() {
        let mut c = Config::parse("[bar.motion.show]\nduration_ms = 250");
        assert_eq!(c.bar.motion.show.curve, MotionCurve::Smooth);
        c.bar.edit_motion(Some(Island::Apps), |m| m.show.curve = MotionCurve::EaseOut);
        c.bar.edit_motion(None, |m| m.hide.curve = MotionCurve::EaseIn);
        let b = Config::parse(&toml::to_string_pretty(&c).unwrap()).bar;
        assert_eq!(b.motion.show.curve, MotionCurve::Smooth);
        assert_eq!(b.movement(Island::Apps).show.curve, MotionCurve::EaseOut);
        assert_eq!(b.movement(Island::Apps).hide.curve, MotionCurve::EaseIn);
        assert_eq!(b.movement(Island::Apps).show.duration_ms, 250);
        assert_eq!(b.movement(Island::Status).hide.curve, MotionCurve::EaseIn);
    }

    #[test]
    fn interval_covers_delay_stagger_and_finish_in_the_same_units() {
        let mut t = Transition::default();
        assert_eq!(t.interval(1, false), (0, 320));
        assert_eq!(t.interval(0, true), (70, 390));
        t.effect = Entrance::Wave;
        t.delay_ms = 100;
        assert_eq!(t.interval(3, true), (205, 525));
        assert_eq!(t.interval(usize::MAX, true), (345, 665));
        t.effect = Entrance::Off;
        assert_eq!(t.interval(3, true), (0, 0));
    }
}

impl Default for Transition {
    fn default() -> Self {
        Self { effect: Entrance::AirFocus, curve: MotionCurve::Smooth, duration_ms: 320, delay_ms: 0 }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModuleMotion {
    pub show: Transition,
    pub hide: Transition,
}

impl ModuleMotion {
    fn repair(&mut self) {
        for t in [&mut self.show, &mut self.hide] {
            t.duration_ms = t.duration_ms.clamp(Transition::MIN_DURATION, Transition::MAX_DURATION);
            t.delay_ms = t.delay_ms.min(Transition::MAX_DELAY);
        }
    }
}
choice!(
    /// Which open apps the bar of a screen shows, when there is one on every screen. `MainAndOwn`: all of them on the
    /// main one, elsewhere those with a window there. `Own`: on each those with a window there; pins stay on the main one.
    AppsOn { Everywhere, MainAndOwn, Own }
);
choice!(
    /// When the bar leaves by itself.
    Hide { Always, Covered, Never }
);
choice!(
    /// Which limit of an account stands for all of them.
    Number { Fullest, Session, Week }
);
choice!(
    /// What the numbers and rings of the AI limits stand for.
    Count { Left, Used }
);
choice!(
    /// How much of the AI limits the bar shows: only rings, one inside the other, or also words.
    Detail { Rings, Numbers, Names }
);
choice!(
    /// Which news of the agents in T3 Code the pill tells: none, only when one cannot go on alone, or also when one is done.
    Agents { Off, Needed, All }
);
choice!(
    /// Where an AI account is shown.
    Seat { Bar, Panel, Hidden }
);
choice!(
    /// What the disk island tells: the space that is left, or how busy the drive is.
    DiskShows { Free, Activity }
);
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Glass {
    #[default]
    #[serde(alias = "aurora")]
    Live,
    Wallpaper,
    Solid,
    Clear,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MenuMode {
    #[default]
    Follow,
    Custom,
    Solid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MenuGlass {
    pub mode: MenuMode,
    pub density: u8,
    pub blur: u8,
}

#[test]
fn menus_follow_old_profiles_and_keep_separate_sliders_across_modes() {
    let old = Config::parse("[bar]\nblur = 91");
    assert_eq!(old.bar.menu_glass.mode, MenuMode::Follow);
    let mut c = Config::parse("[bar]\nblur = 91\n[bar.menu_glass]\nmode='custom'\ndensity=130\nblur=0");
    assert_eq!(c.bar.menu_glass, MenuGlass { mode: MenuMode::Custom, density: 100, blur: 0 });
    assert_eq!(c.bar.blur, 91);
    c.bar.menu_glass.mode = MenuMode::Solid;
    assert_eq!(Config::parse(&toml::to_string(&c).unwrap()).bar.menu_glass, c.bar.menu_glass);
}

impl Default for MenuGlass {
    fn default() -> Self {
        Self { mode: MenuMode::Follow, density: 60, blur: 75 }
    }
}

choice!(BatteryText { Inside, Beside, Hidden });
choice!(Theme { Dark, Light, Auto });
choice!(MotionStyle { Calm, Springy });
choice!(MotionSpeed { Normal, Relaxed, Snappy });
choice!(IconEffect { Pulse, Lift, Jump, Off });
choice!(AppIndicator { Line, Dot, Off });
choice!(WindowPreview { Live, Icons, List });
choice!(MiddleAction { NewWindow, Windows, Close, Off });
choice!(Clock { Auto, H24, H12 });
choice!(Units { Celsius, Fahrenheit });
choice!(Lang { Auto, En, Pl, Ru });
choice!(Size { Normal, Small, Large, Larger });
choice!(Engine { Google, DuckDuckGo, Bing, Brave });

impl Size {
    pub fn factor(self) -> f32 {
        match self {
            Size::Small => 0.88,
            Size::Normal => 1.0,
            Size::Large => 1.14,
            Size::Larger => 1.3,
        }
    }
}

impl Engine {
    pub fn url(self, q: &str) -> String {
        let base = match self {
            Engine::Google => "https://www.google.com/search?q=",
            Engine::DuckDuckGo => "https://duckduckgo.com/?q=",
            Engine::Bing => "https://www.bing.com/search?q=",
            Engine::Brave => "https://search.brave.com/search?q=",
        };
        format!("{base}{}", crate::search::encode(q))
    }
    pub fn name(self) -> &'static str {
        match self {
            Engine::Google => "Google",
            Engine::DuckDuckGo => "DuckDuckGo",
            Engine::Bing => "Bing",
            Engine::Brave => "Brave",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Island {
    Status,
    Pill,
    Apps,
    Memory,
    Cpu,
    Disk,
    Network,
    Ai,
    Github,
    ScreenTime,
    Wallpaper,
    Tray,
}

impl Island {
    pub const ALL: &'static [Island] =
        &[Island::Status, Island::Pill, Island::Apps, Island::Memory, Island::Cpu, Island::Disk, Island::Network, Island::Ai, Island::Github, Island::ScreenTime, Island::Wallpaper, Island::Tray];
    /// The pill and the apps are the bar itself; the rest can be switched off.
    pub fn fixed(self) -> bool {
        matches!(self, Island::Pill | Island::Apps | Island::Status)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub profiles: BTreeMap<crate::style::Slot, crate::style::Style>,
    pub general: General,
    pub look: Look,
    pub bar: Bar,
    pub home: Home,
    pub weather: WeatherCfg,
    pub search: SearchCfg,
    pub alerts: Alerts,
    pub games: Games,
    pub feeds: Feeds,
    pub ai: Ai,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    pub language: Lang,
    pub name: String,
    pub size: Size,
    pub replace_taskbar: bool,
    /// Portable Windows 10 opt-in, independent from the upstream installer.
    pub replace_on_launch: bool,
    pub win_key: bool,
    /// Bind just the Windows key while the Windows 10 replacement is active.
    pub smooth_start: bool,
    /// Host preference, independent of style slots and Windows power settings.
    pub pause_on_saver: bool,
    /// Host preference for live masks and thumbnails, not a style property.
    pub high_refresh_motion: bool,
    /// Improve legibility without changing the saved theme or imported profiles.
    pub strong_contrast: bool,
    /// Explicit local consent for DDC/CI on individual external monitors.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub external_brightness: Vec<String>,
    /// Per-user preference for wheel and touchpad scrolling, independent of style.
    pub scroll_percent: u8,
    pub alt_tab: bool,
    pub media_keys: bool,
    /// Win+V opens our list of copied things.
    pub clips_key: bool,
    pub clock: Clock,
    pub week_starts_monday: bool,
    pub welcomed: bool,
    /// Ask GitHub for new versions.
    pub updates: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Look {
    pub theme: Theme,
    pub glass: Glass,
    /// 0.3 (clear) – 0.95 (nearly solid).
    pub tint: f32,
    pub tone: u8,
    pub outline: bool,
    pub personal: Option<Skin>,
    /// `#rrggbb`; empty follows the wallpaper.
    pub accent: String,
    pub font: String,
    pub animations: bool,
    pub style: MotionStyle,
    pub speed: MotionSpeed,
    pub marquee: bool,
    pub album_colour: bool,
}

/// Optional monitor-local placement of the six left widgets. The three
/// fixed modules share their visibility and behaviour across every display.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WidgetLayout {
    pub order: Vec<Island>,
    pub compact: bool,
}

impl WidgetLayout {
    fn repair(&mut self) {
        let mut seen = [false; Island::ALL.len()];
        self.order.retain(|i| (i.fixed() || Bar::WIDGETS.contains(i)) && !std::mem::replace(&mut seen[*i as usize], true));
        for i in [Island::Apps, Island::Status, Island::Pill] {
            if !self.order.contains(&i) {
                self.order.push(i);
            }
        }
    }
}

fn display_key_valid(key: &str) -> bool {
    key.len() == 16 && key.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bar {
    pub edge: Edge,
    pub order: Vec<Island>,
    pub all_screens: bool,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub display_layouts: BTreeMap<String, WidgetLayout>,
    /// Only with a bar on every screen.
    pub apps_on: AppsOn,
    /// Open panels beside the bar without moving its islands.
    pub floating_panels: bool,
    pub hide: Hide,
    pub edge_indicator: bool,
    /// None selects Air Focus instant contact and a short dwell in adjacent pixels.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub edge_dwell_ms: Option<u16>,
    pub leave_delay_ms: u16,
    /// Trigger depth in logical pixels; never reserves desktop space.
    pub edge_depth: u8,
    pub blur: u8,
    /// Logical pixels at 100% scaling. Limited by each module's height.
    pub corner_radius: u8,
    /// Enlargement in percentage points on top of the icon's base size.
    pub hover_zoom: u8,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub module_glass: BTreeMap<Island, ModuleGlass>,
    pub menu_glass: MenuGlass,
    pub motion: ModuleMotion,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub module_motion: BTreeMap<Island, ModuleMotion>,
    /// Optional widgets still use order, so the layout editor has one source of truth.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hidden_modules: Vec<Island>,
    /// Only while the bar never hides.
    pub reserve_space: bool,
    /// App icon size in device-independent pixels.
    pub icon_size: f32,
    /// Distance from a floating row to the outside of its monitor, in DIPs.
    pub edge_gap: u8,
    pub side_gap: u8,
    /// Symmetric gap under a maximised window. Zero keeps Explorer's exact reservation.
    pub window_gap: u8,
    pub compact_widgets: bool,
    pub fit_taskbar: bool,
    /// Extend the active window into Explorer's reserved strip. Off by default.
    pub adaptive_background: bool,
    pub float_on_desktop: bool,

    pub slot: u8,
    pub hover_lift: u8,
    pub icon_effect: IconEffect,
    pub animate_launch: bool,
    pub window_flight: bool,
    pub indicator: AppIndicator,
    pub highlight_active: bool,
    pub minimize: bool,
    pub previews: bool,
    pub window_preview: WindowPreview,
    pub jump_lists: bool,
    pub custom_tray: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tray_hidden: Vec<String>,
    pub preview_ms: u64,
    pub show_date: bool,
    pub show_volume: bool,
    pub volume_step: u8,
    pub show_language: bool,
    pub battery_text: BatteryText,
    pub show_media: bool,
    /// Allow local audio level analysis when the media widget is visible.
    pub visualizer: bool,
    pub stats_seconds: u64,
    pub magnify: bool,
    pub middle_click_closes: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub app_middle: Option<MiddleAction>,
    pub wheel_volume: bool,
    pub labels: bool,
    pub disk: DiskShows,
    /// A machine-local preference, deliberately kept out of theme files.
    pub disk_letter: Option<char>,
    /// App ids. `None` until the first change: then the taskbar's own pins are used.
    pub pins: Option<Vec<String>>,
    pub hidden_apps: Vec<String>,
    pub icons: BTreeMap<String, String>,
    pub start_pins: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub start_groups: Vec<crate::groups::StartGroup>,
    /// Persistent notification icon identities, in the order they were pinned.
    pub tray_pins: Vec<String>,
    /// Native icon identities only. Tooltips and app captions stay in memory.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tray_double: Vec<String>,
}

fn valid_tray_key(key: &str) -> bool {
    let Some((area, rest)) = key.split_once(':') else {
        return false;
    };
    let Some((label, n)) = rest.split_once(':') else {
        return false;
    };
    matches!(area, "overflow" | "primary") && label.len() == 16 && label.bytes().all(|b| b.is_ascii_hexdigit()) && n.len() <= 2 && n.parse::<u8>().is_ok_and(|i| i < 64)
}

impl Bar {
    pub const WIDGETS: [Island; 6] = [Island::Cpu, Island::Memory, Island::Disk, Island::Network, Island::Github, Island::Wallpaper];

    pub fn middle_action(&self) -> MiddleAction {
        self.app_middle.unwrap_or(if self.middle_click_closes { MiddleAction::Close } else { MiddleAction::NewWindow })
    }

    pub fn choose_middle(&mut self, action: MiddleAction) {
        self.middle_click_closes = action == MiddleAction::Close;
        self.app_middle = match action {
            MiddleAction::Off | MiddleAction::Windows => Some(action),
            _ => None,
        };
    }

    pub fn blur_for(&self, module: Island) -> u8 {
        self.module_glass.get(&module).and_then(|v| v.blur).unwrap_or(self.blur).min(100)
    }

    pub fn tint_for(&self, module: Island, base: f32) -> f32 {
        self.module_glass.get(&module).and_then(|v| v.density).map_or(base, |v| 0.3 + 0.0065 * f32::from(v.min(100)))
    }

    pub fn movement(&self, module: Island) -> ModuleMotion {
        self.module_motion.get(&module).copied().unwrap_or(self.motion)
    }

    pub fn edit_motion(&mut self, module: Option<Island>, edit: impl Fn(&mut ModuleMotion)) {
        if let Some(i) = module {
            edit(self.module_motion.entry(i).or_insert(self.motion));
        } else {
            edit(&mut self.motion);
            self.module_motion.values_mut().for_each(edit);
        }
        self.module_motion.retain(|_, v| *v != self.motion);
    }

    pub const MAX_LAYOUTS: usize = 32;

    pub fn own_layout(&mut self, display: &str, enabled: bool) {
        if enabled {
            if self.display_layouts.len() < Self::MAX_LAYOUTS && display_key_valid(display) {
                self.display_layouts.entry(display.into()).or_insert_with(|| {
                    let mut layout = WidgetLayout { order: self.order.clone(), compact: self.compact_widgets };
                    layout.repair();
                    layout
                });
            }
        } else {
            self.display_layouts.remove(display);
        }
    }
    pub fn order_on(&self, key: Option<&str>) -> &[Island] {
        key.and_then(|k| self.display_layouts.get(k)).map_or(&self.order, |l| &l.order)
    }
    pub fn compact_on(&self, key: Option<&str>) -> bool {
        key.and_then(|k| self.display_layouts.get(k)).map_or(self.compact_widgets, |l| l.compact)
    }
    pub fn enabled_on(&self, key: Option<&str>, i: Island) -> bool {
        self.order_on(key).contains(&i) && !self.hidden_modules.contains(&i)
    }
    // A gesture begun on a disconnected display must not edit the shared layout.
    pub fn order_mut(&mut self, key: Option<&str>) -> Option<&mut Vec<Island>> {
        match key {
            Some(k) => self.display_layouts.get_mut(k).map(|layout| &mut layout.order),
            None => Some(&mut self.order),
        }
    }
    pub fn compact_on_set(&mut self, key: Option<&str>, compact: bool) {
        if let Some(k) = key {
            if let Some(layout) = self.display_layouts.get_mut(k) {
                layout.compact = compact;
            }
        } else {
            self.compact_widgets = compact;
        }
    }
    pub fn show_on(&mut self, key: Option<&str>, item: Island, visible: bool) {
        if item.fixed() {
            return self.show_module(item, visible);
        }
        let Some(order) = self.order_mut(key) else { return };
        if !Self::WIDGETS.contains(&item) || order.contains(&item) == visible {
            return;
        }
        if visible {
            order.push(item);
        } else {
            order.retain(|i| *i != item);
        }
    }
    pub fn move_on(&mut self, key: Option<&str>, item: Island, position: usize) {
        if let Some(order) = self.order_mut(key) {
            Self::move_widget_in(order, item, position);
        }
    }

    pub fn module_enabled(&self, item: Island) -> bool {
        self.order.contains(&item) && !self.hidden_modules.contains(&item)
    }

    pub fn show_module(&mut self, item: Island, visible: bool) {
        if !item.fixed() {
            return self.widget(item, visible);
        }
        self.hidden_modules.retain(|i| *i != item);
        if !visible {
            if item != Island::Pill {
                // Leave a way back to Settings via Start or the clock.
                self.hidden_modules.retain(|i| *i == Island::Pill);
            }
            self.hidden_modules.push(item);
        }
    }

    pub fn compact(&self) -> bool {
        self.fit_taskbar && !self.float_on_desktop
    }

    /// The last two controls retain the original profile format.
    pub fn floating(&mut self) {
        self.fit_taskbar = false;
    }

    pub fn fitted(&mut self, adaptive: bool) {
        self.fit_taskbar = true;
        self.float_on_desktop = adaptive;
    }

    pub fn widget(&mut self, item: Island, enabled: bool) {
        self.show_on(None, item, enabled);
    }

    /// Move only editable widgets, leaving special slots (media, Start and status) intact.
    pub fn move_widget(&mut self, item: Island, position: usize) {
        Self::move_widget_in(&mut self.order, item, position);
    }

    pub fn move_widget_in(order: &mut [Island], item: Island, position: usize) {
        let mut widgets: Vec<_> = order.iter().copied().filter(|i| Self::WIDGETS.contains(i)).collect();
        let Some(from) = widgets.iter().position(|i| *i == item) else { return };
        widgets.remove(from);
        widgets.insert(position.min(widgets.len()), item);
        for (slot, kind) in order.iter_mut().filter(|i| Self::WIDGETS.contains(i)).zip(widgets) {
            *slot = kind;
        }
    }

    /// Allow enough room for adjacent magnified icons, including the widest artwork.
    pub fn slot_width(&self) -> f32 {
        (self.slot as f32).max(if self.magnify { (self.icon_size * 1.2 + 2.0).ceil() } else { 0.0 })
    }

    /// Order over the current monitor's visible icons. Inactive and displaced
    /// pins keep their relative order for when they fit again.
    pub fn place_tray(&mut self, visible: &[String], key: &str, at: &str) -> bool {
        let Some(index) = visible.iter().position(|k| k == at) else {
            return false;
        };
        if key.is_empty() || key == at {
            return false;
        }
        let mut order = visible.to_vec();
        order.retain(|k| k != key);
        order.insert(index.min(order.len()), key.to_owned());
        self.tray_hidden.retain(|k| k != key);
        self.tray_pins.retain(|k| !order.contains(k));
        order.append(&mut self.tray_pins);
        self.tray_pins = order;
        true
    }

    pub fn set_double_click(&mut self, key: &str, double: bool) {
        self.tray_double.retain(|k| k != key);
        if double && valid_tray_key(key) {
            if self.tray_double.len() >= 128 {
                self.tray_double.remove(0);
            }
            self.tray_double.push(key.to_owned());
        }
    }

    pub fn toggle_tray_pin(&mut self, key: &str) {
        if self.tray_pins.iter().any(|k| k == key) {
            self.tray_pins.retain(|k| k != key);
        } else {
            self.tray_pins.push(key.to_owned());
            if !self.order.contains(&Island::Tray) {
                let at = self.order.iter().position(|i| *i == Island::Status).unwrap_or(0);
                self.order.insert(at, Island::Tray);
            }
        }
    }
}

impl Bar {
    pub const MAX_RADIUS: u8 = 21;
    pub const MAX_ZOOM: u8 = 20;
    pub(crate) const fn default_radius() -> u8 {
        10
    }
    pub(crate) const fn default_window_flight() -> bool {
        true
    }
    pub(crate) const fn default_zoom() -> u8 {
        16
    }

    pub fn radius(&self, height: f32) -> f32 {
        f32::from(self.corner_radius).min(0.5 * height.max(0.0))
    }
    pub fn growth(&self) -> f32 {
        if self.magnify {
            1.0 + f32::from(self.hover_zoom.min(Self::MAX_ZOOM)) / 100.0
        } else {
            1.0
        }
    }

    pub const ICON_SIZE_MIN: f32 = 16.0;
    pub const ICON_SIZE_MAX: f32 = 32.0;
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Home {
    pub quick_actions: crate::quick_actions::QuickActions,
    pub media: bool,
    /// Unspecified profiles used to share this switch with the calendar.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview_media: Option<bool>,
    pub timer: bool,
    pub stash: bool,
    pub todo: bool,
    pub notifications: bool,
    pub calendar: bool,
    pub focus_minutes: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherCfg {
    pub town: Option<Town>,
    pub units: Units,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SearchCfg {
    pub engine: Engine,
    pub layout_lookup: bool,
    pub numbered_pins: bool,
    pub web: bool,
    pub show_name: bool,
    pub columns: u8,
    pub rows: u8,
    pub files: bool,
    pub recent: bool,
    /// Every app below the pins in Start; without it the search still finds them.
    pub all_apps: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Alerts {
    pub do_not_disturb: bool,
    pub in_pill: bool,
    pub hide_banner_text: bool,
    pub banners_on_main: bool,
    pub window_attention: bool,
    pub codes: bool,
    pub seconds: u32,
    pub agents: Agents,
    /// Screenshots wait in the pill for a moment, to be dragged somewhere.
    pub shots: bool,
    pub muted: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Games {
    pub step_aside: bool,
    pub exes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feeds {
    pub github: String,
    pub calendars: Vec<String>,
    pub clipboard: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ai {
    /// Read what T3 Code knows.
    pub t3: bool,
    pub codex: bool,
    /// Files and https addresses with numbers of one's own.
    pub sources: Vec<String>,
    pub number: Number,
    pub count: Count,
    pub detail: Detail,
    pub warn: bool,
    /// By account. For the others see `usage::seats`.
    pub accounts: BTreeMap<String, Seat>,
}

impl Default for General {
    fn default() -> Self {
        Self {
            language: Lang::Auto,
            name: String::new(),
            size: Size::Normal,
            replace_taskbar: true,
            replace_on_launch: false,
            win_key: true,
            smooth_start: true,
            pause_on_saver: false,
            high_refresh_motion: true,
            strong_contrast: false,
            external_brightness: Vec::new(),
            scroll_percent: 100,
            alt_tab: true,
            media_keys: true,
            clips_key: true,
            clock: Clock::Auto,
            week_starts_monday: true,
            welcomed: false,
            updates: true,
        }
    }
}
/// Per-module percentages. Missing values follow the global sliders.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ModuleGlass {
    pub density: Option<u8>,
    pub blur: Option<u8>,
}

/// A saved theme changes colours and materials only. Motion, fonts and the dock layout
/// stay independent of the selected preset.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Skin {
    pub theme: Theme,
    pub glass: Glass,
    pub tint: f32,
    pub tone: u8,
    pub outline: bool,
    pub accent: String,
}

impl Skin {
    pub fn valid(&self) -> bool {
        (0.3..=0.95).contains(&self.tint) && self.tone <= 100 && (matches!(self.accent.as_str(), "" | "windows") || Color::parse(&self.accent).is_some())
    }
}

impl Look {
    pub fn skin(&self) -> Skin {
        Skin { theme: self.theme, glass: self.glass, tint: self.tint, tone: self.tone, outline: self.outline, accent: self.accent.clone() }
    }

    pub fn apply_skin(&mut self, skin: &Skin) {
        if skin.valid() {
            self.theme = skin.theme;
            self.glass = skin.glass;
            self.tint = skin.tint;
            self.tone = skin.tone;
            self.outline = skin.outline;
            self.accent.clone_from(&skin.accent);
        }
    }
}

impl Default for Look {
    fn default() -> Self {
        Self {
            theme: Theme::Auto,
            glass: Glass::Live,
            tint: 0.62,
            tone: 0,
            outline: true,
            personal: None,
            accent: "#ededed".into(),
            font: String::new(),
            animations: true,
            style: MotionStyle::Calm,
            speed: MotionSpeed::Normal,
            marquee: true,
            album_colour: true,
        }
    }
}
impl Default for Bar {
    fn default() -> Self {
        use Island::*;
        Self {
            edge: Edge::Bottom,
            order: vec![Cpu, Pill, Apps, Status],
            all_screens: true,
            display_layouts: BTreeMap::new(),
            apps_on: AppsOn::Everywhere,
            floating_panels: true,
            hide: Hide::Always,
            edge_indicator: true,
            edge_dwell_ms: None,
            leave_delay_ms: 450,
            edge_depth: 2,
            blur: 57,
            corner_radius: Self::default_radius(),
            hover_zoom: Self::default_zoom(),
            module_glass: BTreeMap::new(),
            menu_glass: MenuGlass::default(),
            motion: ModuleMotion::default(),
            module_motion: BTreeMap::new(),
            hidden_modules: vec![],
            reserve_space: true,
            icon_size: 26.0,
            edge_gap: 12,
            side_gap: 16,
            window_gap: 8,
            compact_widgets: false,
            fit_taskbar: true,
            adaptive_background: false,
            float_on_desktop: true,

            slot: 42,
            hover_lift: 0,
            icon_effect: IconEffect::Pulse,
            animate_launch: true,
            window_flight: Self::default_window_flight(),
            indicator: AppIndicator::Line,
            highlight_active: false,
            minimize: true,
            previews: true,
            window_preview: WindowPreview::Live,
            jump_lists: true,
            custom_tray: true,
            tray_hidden: vec![],
            preview_ms: 450,
            show_date: true,
            show_volume: false,
            volume_step: 2,
            show_language: true,
            battery_text: BatteryText::Inside,
            show_media: true,
            visualizer: false,
            stats_seconds: 2,
            magnify: true,
            middle_click_closes: false,
            app_middle: None,
            wheel_volume: true,
            labels: true,
            disk: DiskShows::Free,
            disk_letter: None,
            pins: None,
            hidden_apps: vec![],
            icons: BTreeMap::new(),
            start_pins: None,
            start_groups: Vec::new(),
            tray_pins: vec![],
            tray_double: Vec::new(),
        }
    }
}
impl Default for Home {
    fn default() -> Self {
        Self { quick_actions: Default::default(), media: true, preview_media: None, timer: true, stash: true, todo: true, notifications: true, calendar: true, focus_minutes: 25 }
    }
}
impl Home {
    pub fn preview_controls(&self) -> bool {
        self.preview_media.unwrap_or(self.media)
    }
    pub fn toggle_calendar_media(&mut self) {
        self.preview_media.get_or_insert(self.media);
        self.media ^= true;
    }
}
#[test]
fn old_media_switch_migrates_without_changing_other_surfaces() {
    for old in [false, true] {
        let mut c = Config::parse(&format!("[home]\nmedia = {old}"));
        assert_eq!(c.home.preview_controls(), old);
        c.home.toggle_calendar_media();
        assert_eq!(c.home.media, !old);
        assert_eq!(c.home.preview_controls(), old);
        c.home.preview_media = Some(!old);
        c.home.toggle_calendar_media();
        assert_eq!(c.home.media, old);
        assert_eq!(c.home.preview_controls(), !old);
    }
}
impl Default for WeatherCfg {
    fn default() -> Self {
        Self { town: None, units: Units::Celsius }
    }
}
impl Default for SearchCfg {
    fn default() -> Self {
        Self { engine: Engine::Google, layout_lookup: true, numbered_pins: false, web: true, show_name: true, columns: 6, rows: 3, files: true, recent: true, all_apps: true }
    }
}
impl Default for Alerts {
    fn default() -> Self {
        Self {
            do_not_disturb: false,
            in_pill: true,
            hide_banner_text: false,
            banners_on_main: false,
            window_attention: false,
            codes: true,
            seconds: 6,
            agents: Agents::Off,
            shots: true,
            muted: vec![],
        }
    }
}
impl Default for Games {
    fn default() -> Self {
        Self { step_aside: true, exes: vec![] }
    }
}
impl Default for Feeds {
    fn default() -> Self {
        Self { github: String::new(), calendars: vec![], clipboard: true }
    }
}

impl Default for Ai {
    fn default() -> Self {
        Self { t3: true, codex: true, sources: vec![], number: Number::Fullest, count: Count::Left, detail: Detail::Rings, warn: true, accounts: BTreeMap::new() }
    }
}
impl Ai {
    /// What to show for a limit of which this share, 0–1, is used.
    pub fn shown(&self, used: f32) -> f32 {
        match self.count {
            Count::Left => 1.0 - used,
            Count::Used => used,
        }
    }
}
impl Config {
    /// One bad value must not throw away the whole file, so each section is read on its own.
    pub fn parse(text: &str) -> Config {
        text.parse::<toml::Table>().map(Self::from_table).unwrap_or_default()
    }

    fn from_table(t: toml::Table) -> Config {
        fn section<T: for<'a> Deserialize<'a> + Default + Serialize>(t: &toml::Table, k: &str) -> T {
            let Some(v) = t.get(k) else { return T::default() };
            if let Ok(x) = v.clone().try_into() {
                return x;
            }
            // Drop the keys that do not parse, keep the rest.
            let mut good = toml::Table::new();
            for (key, val) in v.as_table().into_iter().flatten() {
                let mut one = toml::Table::new();
                one.insert(key.clone(), val.clone());
                if toml::Value::Table(one).try_into::<T>().is_ok() {
                    good.insert(key.clone(), val.clone());
                }
            }
            toml::Value::Table(good).try_into().unwrap_or_default()
        }
        let mut c = Config {
            profiles: section(&t, "profiles"),
            general: section(&t, "general"),
            look: section(&t, "look"),
            bar: section(&t, "bar"),
            home: section(&t, "home"),
            weather: section(&t, "weather"),
            search: section(&t, "search"),
            alerts: section(&t, "alerts"),
            games: section(&t, "games"),
            feeds: section(&t, "feeds"),
            ai: section(&t, "ai"),
        };
        // Only migrate files from before floating panels and magnification.
        // A modern profile may deliberately reproduce the original order.
        if t.get("bar").and_then(toml::Value::as_table).is_some_and(|bar| !bar.contains_key("floating_panels") && !bar.contains_key("magnify"))
            && c.bar.order == [Island::Disk, Island::Memory, Island::Cpu, Island::Status, Island::Pill, Island::Apps]
        {
            c.bar.order = Bar::default().order;
        }
        c.profiles.retain(|_, style| style.normalize());
        c.repair();
        c
    }
    pub fn repair(&mut self) {
        self.bar.repair_groups();
        if !self.bar.tray_double.is_empty() {
            let mut seen = std::collections::HashSet::new();
            self.bar.tray_double.retain(|k| seen.len() < 128 && valid_tray_key(k) && seen.insert(k.clone()));
        }
        if !self.general.external_brightness.is_empty() {
            let mut seen = std::collections::HashSet::new();
            self.general.external_brightness.retain(|k| seen.len() < Bar::MAX_LAYOUTS && display_key_valid(k) && seen.insert(k.clone()));
        }
        if !matches!(self.general.scroll_percent, 50 | 75 | 100 | 125 | 150 | 200) {
            self.general.scroll_percent = 100;
        }
        let mut seen = std::collections::HashSet::new();
        let mut count = 0;
        self.bar.display_layouts.retain(|key, layout| {
            if !display_key_valid(key) || count >= Bar::MAX_LAYOUTS {
                return false;
            }
            count += 1;
            layout.repair();
            true
        });
        self.bar.order.retain(|i| seen.insert(*i));
        for (must, at) in [(Island::Pill, self.bar.order.len() / 2), (Island::Status, 0), (Island::Apps, usize::MAX)] {
            if !self.bar.order.contains(&must) {
                self.bar.order.insert(at.min(self.bar.order.len()), must);
            }
        }
        self.bar.edge_dwell_ms = self.bar.edge_dwell_ms.map(|v| v.min(350));
        self.bar.leave_delay_ms = self.bar.leave_delay_ms.min(1200);
        self.bar.edge_depth = self.bar.edge_depth.clamp(1, 8);
        self.bar.blur = self.bar.blur.min(100);
        self.bar.menu_glass.blur = self.bar.menu_glass.blur.min(100);
        self.bar.menu_glass.density = self.bar.menu_glass.density.min(100);
        self.bar.corner_radius = self.bar.corner_radius.min(Bar::MAX_RADIUS);
        self.bar.hover_zoom = self.bar.hover_zoom.clamp(1, Bar::MAX_ZOOM);
        self.bar.module_glass.retain(|_, v| {
            v.density = v.density.map(|p| p.min(100));
            v.blur = v.blur.map(|p| p.min(100));
            v.density.is_some() || v.blur.is_some()
        });
        self.bar.motion.repair();
        for m in self.bar.module_motion.values_mut() {
            m.repair();
        }
        seen.clear();
        self.bar.hidden_modules.retain(|i| i.fixed() && seen.insert(*i));
        if !self.bar.module_enabled(Island::Apps) && !self.bar.module_enabled(Island::Status) {
            self.bar.show_module(Island::Apps, true);
        }
        self.look.tint = if self.look.tint.is_finite() { self.look.tint.clamp(0.3, 0.95) } else { 0.62 };
        self.look.tone = self.look.tone.min(100);
        self.look.personal = self.look.personal.take().filter(Skin::valid);
        self.bar.icon_size = if self.bar.icon_size.is_finite() { self.bar.icon_size.clamp(Bar::ICON_SIZE_MIN, Bar::ICON_SIZE_MAX).round() } else { 26.0 };
        if !matches!(self.look.accent.as_str(), "" | "windows") && Color::parse(&self.look.accent).is_none() {
            self.look.accent.clear();
        }
        if !matches!(self.bar.window_gap, 0 | 4 | 6 | 8 | 12) {
            self.bar.window_gap = Bar::default().window_gap;
        }
        if !matches!(self.bar.side_gap, 8 | 12 | 16 | 24 | 32) {
            self.bar.side_gap = Bar::default().side_gap;
        }
        if !matches!(self.bar.edge_gap, 8 | 12 | 16 | 24 | 32) {
            self.bar.edge_gap = Bar::default().edge_gap;
        }
        self.bar.disk_letter = self.bar.disk_letter.filter(char::is_ascii_alphabetic).map(|c| c.to_ascii_uppercase());
        if !matches!(self.bar.volume_step, 1 | 2 | 5) {
            self.bar.volume_step = 2;
        }
        if !matches!(self.bar.slot, 38 | 42 | 48) {
            self.bar.slot = 42;
        }
        if !matches!(self.bar.hover_lift, 0 | 2 | 4 | 6) {
            self.bar.hover_lift = Bar::default().hover_lift;
        }
        if !matches!(self.bar.preview_ms, 200 | 450 | 800) {
            self.bar.preview_ms = 450;
        }
        if !matches!(self.bar.stats_seconds, 1 | 2 | 5) {
            self.bar.stats_seconds = 2;
        }
        self.search.columns = self.search.columns.clamp(4, 6);
        self.search.rows = self.search.rows.clamp(2, 4);
        self.alerts.seconds = self.alerts.seconds.clamp(2, 60);
        self.home.focus_minutes = self.home.focus_minutes.clamp(1, 240);
    }
    const MAX_CONFIG: u64 = 4 * 1024 * 1024;

    pub fn load(path: &Path) -> Config {
        Self::try_load(path).unwrap_or_default()
    }

    pub fn try_load(path: &Path) -> std::io::Result<Config> {
        let Some(text) = crate::store::read_limited(path, Self::MAX_CONFIG)? else { return Ok(Self::default()) };
        match text.parse::<toml::Table>() {
            Ok(table) => Ok(Self::from_table(table)),
            Err(_) => {
                // Keep one recoverable copy of a hand-edited profile. If we
                // cannot keep it, do not start a session that could replace it.
                crate::store::keep_backup(&path.with_extension("broken.toml"), text.as_bytes())?;
                Ok(Self::default())
            }
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string_pretty(self).map_err(std::io::Error::other)?;
        if text.len() as u64 > Self::MAX_CONFIG {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidData, "Configuration too large"));
        }
        crate::store::write_atomic(path, text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn separate_displays_are_isolated_and_the_shared_layout_is_reversible() {
        let (a, b) = ("1234567890abcdef", "0000000000000002");
        let mut c = Config::default();
        c.bar.widget(Island::Cpu, true);
        c.bar.widget(Island::Memory, false);
        c.bar.own_layout(a, true);
        c.bar.own_layout(b, true);
        c.bar.show_on(Some(a), Island::Memory, true);
        c.bar.move_on(Some(a), Island::Memory, 0);
        c.bar.compact_on_set(Some(a), true);
        c.bar.show_on(Some(b), Island::Cpu, false);
        assert!(c.bar.enabled_on(None, Island::Cpu));
        assert!(!c.bar.enabled_on(Some(b), Island::Cpu));
        assert!(c.bar.enabled_on(Some(a), Island::Memory));
        assert!(!c.bar.enabled_on(Some(b), Island::Memory));
        assert!(c.bar.compact_on(Some(a)));
        assert_eq!(c.bar.order_on(Some(a)).iter().find(|i| Bar::WIDGETS.contains(i)), Some(&Island::Memory));
        let data = toml::to_string(&c).unwrap();
        let mut next = Config::parse(&data);
        assert_eq!(next.bar.display_layouts, c.bar.display_layouts);
        next.bar.own_layout(a, false);
        next.bar.show_on(Some(a), Island::Cpu, false);
        assert_eq!(next.bar.order_on(Some(a)), &c.bar.order);
        assert!(next.bar.enabled_on(Some(a), Island::Cpu));
        assert_eq!(next.bar.order_on(Some(b)), c.bar.order_on(Some(b)));
    }

    #[test]
    fn external_display_controls_are_opt_in_and_limited_to_local_display_keys() {
        let mut cfg = Config::parse("[general]\nstrong_contrast=true");
        assert!(cfg.general.external_brightness.is_empty());
        cfg.general.external_brightness = vec!["D:\\screen".into(), "0123456789abcdef".into(), "0123456789abcdef".into()];
        cfg.repair();
        assert_eq!(cfg.general.external_brightness, ["0123456789abcdef"]);
        for n in 0..100 {
            cfg.general.external_brightness.push(format!("{n:016x}"));
        }
        cfg.repair();
        assert_eq!(cfg.general.external_brightness.len(), Bar::MAX_LAYOUTS);
    }

    #[test]
    fn display_layouts_do_not_accept_paths_or_unsupported_modules() {
        let mut cfg = Config::default();
        for n in 0..Bar::MAX_LAYOUTS + 2 {
            let layout = WidgetLayout { order: vec![Island::Tray, Island::Cpu, Island::Ai, Island::Cpu], compact: true };
            cfg.bar.display_layouts.insert(format!("{n:016x}"), layout);
        }
        cfg.bar.display_layouts.insert("not a key".into(), WidgetLayout::default());
        cfg.repair();
        assert_eq!(cfg.bar.display_layouts.len(), Bar::MAX_LAYOUTS);
        assert!(cfg.bar.display_layouts.values().all(|v| v.order == [Island::Cpu, Island::Apps, Island::Status, Island::Pill]));
    }

    #[test]
    fn scroll_speed_is_a_local_preference() {
        for n in [0, 1, 50, 75, 100, 125, 150, 200, 250] {
            let c = Config::parse(&format!("[general]\nscroll_percent = {n}"));
            let expected = if matches!(n, 50 | 75 | 100 | 125 | 150 | 200) { n } else { 100 };
            assert_eq!(c.general.scroll_percent, expected);
            let mut other = Config::default();
            crate::style::Style::capture(&c).apply(&mut other);
            assert_eq!(other.general.scroll_percent, 100);
        }
    }

    #[test]
    fn independent_glass_inherits_only_unset_controls() {
        let mut c = Config::parse("[bar]\nblur = 33\n[bar.module_glass.apps]\nblur = 0\n[bar.module_glass.cpu]\ndensity = 255\n[bar.module_glass.status]");
        assert_eq!(c.bar.module_glass.len(), 2);
        assert_eq!(c.bar.blur_for(Island::Apps), 0);
        assert_eq!(c.bar.blur_for(Island::Cpu), 33);
        assert_eq!(c.bar.tint_for(Island::Apps, 0.52), 0.52);
        assert!((c.bar.tint_for(Island::Cpu, 0.52) - 0.95).abs() < 0.001);
        c.bar.blur = 86;
        let saved = Config::parse(&toml::to_string(&c).unwrap()).bar;
        assert_eq!(saved.blur_for(Island::Apps), 0);
        assert_eq!(saved.blur_for(Island::Cpu), 86);
        assert_eq!(saved.module_glass, c.bar.module_glass);
        assert_eq!(Config::default().bar.blur_for(Island::Apps), 57);
    }

    #[test]
    fn edge_intent_is_backwards_compatible_and_bounded() {
        let b = Config::parse("[bar]\nedge_indicator=false").bar;
        assert_eq!((b.edge_dwell_ms, b.leave_delay_ms, b.edge_depth), (None, 450, 2));
        let b = Config::parse("[bar]\nedge_dwell_ms=9999\nleave_delay_ms=9999\nedge_depth=0").bar;
        assert_eq!((b.edge_dwell_ms, b.leave_delay_ms, b.edge_depth), (Some(350), 1200, 1));
        let b = Config::parse("[bar]\nedge_dwell_ms=0\nleave_delay_ms=0\nedge_depth=55").bar;
        assert_eq!((b.edge_dwell_ms, b.leave_delay_ms, b.edge_depth), (Some(0), 0, 8));
    }

    #[test]
    fn separate_directions_and_visibility_survive_profile_reload() {
        use super::*;
        let mut c = Config::parse("[bar]\nshow_date = false");
        let b = &mut c.bar;
        assert!(b.edge_indicator && !b.show_date);
        b.edit_motion(Some(Island::Apps), |m| {
            m.show.effect = Entrance::Glass;
            m.hide.delay_ms = 80;
            m.hide.effect = Entrance::Off;
        });
        b.edit_motion(None, |m| m.show.duration_ms = 440);
        b.show_module(Island::Status, false);
        b.show_module(Island::Cpu, false);
        let cfg = Config::parse(&toml::to_string(&c).unwrap());
        assert_eq!(cfg.bar, c.bar);
        let mut b = cfg.bar;
        assert_eq!(b.movement(Island::Apps).show.effect, Entrance::Glass);
        assert_eq!(b.movement(Island::Status).show.effect, Entrance::AirFocus);
        assert_eq!(b.movement(Island::Apps).show.duration_ms, 440);
        assert!(!b.module_enabled(Island::Cpu) && !b.module_enabled(Island::Status));
        b.show_module(Island::Apps, false);
        assert!(b.module_enabled(Island::Status) && !b.module_enabled(Island::Apps));
        let b = Config::parse("[bar.motion.hide]\ndelay_ms=2000\nduration_ms=0").bar;
        assert_eq!((b.motion.hide.delay_ms, b.motion.hide.duration_ms), (500, 80));
    }
    use super::*;

    #[test]
    fn material_and_battery_upgrade_without_changing_user_preferences() {
        let c = Config::parse("[look]\nglass='aurora'\ntone=172\n[bar]\nmagnify=false\nbattery_text='beside'");
        assert_eq!((c.look.glass, c.look.tone, c.bar.battery_text), (Glass::Live, 100, BatteryText::Beside));
        assert!(!c.bar.magnify);
        let mut d = Config::default();
        assert!(d.bar.magnify && d.bar.hover_lift == 0 && d.bar.battery_text == BatteryText::Inside);
        d.look.personal = Some(d.look.skin());
        d.look.outline = false;
        d.look.animations = false;
        let mut saved = Config::parse(&toml::to_string(&d).unwrap());
        assert_eq!(saved, d);
        saved.look.apply_skin(&saved.look.personal.clone().unwrap());
        assert!(saved.look.outline && !saved.look.animations);
        let mut malformed = saved.look.skin();
        malformed.tint = f32::NAN;
        d.look.personal = Some(malformed);
        d.repair();
        assert!(d.look.personal.is_none());
        for text in BatteryText::ALL {
            d.bar.battery_text = *text;
            assert_eq!(Config::parse(&toml::to_string(&d).unwrap()).bar.battery_text, *text);
        }
    }

    #[test]
    fn dock_uses_the_active_line_unless_the_background_is_requested() {
        let c = Config::parse("[bar]\nlabels = true");
        assert!(!c.bar.highlight_active);
        assert_eq!(c.bar.indicator, AppIndicator::Line);
        assert!(Config::parse("[bar]\nhighlight_active = true").bar.highlight_active);
    }

    #[test]
    fn new_profiles_hide_at_the_edge_and_keep_explicit_preferences() {
        assert_eq!(Config::default().bar.hide, Hide::Always);
        assert!(Bar::default().edge_indicator);
        assert_eq!(Config::parse("[bar]\nshow_language = false").bar.hide, Hide::Always);
        for (setting, wanted) in [("never", Hide::Never), ("covered", Hide::Covered), ("always", Hide::Always)] {
            let config = Config::parse(&format!("[bar]\nhide = '{setting}'"));
            assert_eq!(config.bar.hide, wanted);
            assert_eq!(Config::parse(&toml::to_string(&config).unwrap()).bar.hide, wanted);
        }
    }

    #[test]
    fn audio_analysis_is_opt_in_for_new_and_existing_profiles() {
        for c in [Config::default(), Config::parse("[bar]\nshow_language = false")] {
            assert!(c.bar.show_media && !c.bar.visualizer);
        }
        let c = Config::parse("[bar]\nshow_media = false\nvisualizer = true");
        assert!(!c.bar.show_media && c.bar.visualizer);
        assert_eq!(Config::parse(&toml::to_string(&c).unwrap()), c);
    }

    #[test]
    fn start_grid_recovers_invalid_sizes_and_reads_old_profiles() {
        let c = Config::parse("[search]\nall_apps = false");
        assert!(!c.search.all_apps && c.search.web && c.search.show_name);
        assert_eq!((c.search.columns, c.search.rows), (6, 3));
        let c = Config::parse("[search]\ncolumns = 0\nrows = 200\nweb = false\nshow_name = false");
        assert!(!c.search.web && !c.search.show_name);
        assert_eq!((c.search.columns, c.search.rows), (4, 4));
        assert_eq!(Config::parse(&toml::to_string(&c).unwrap()), c);
    }

    #[test]
    fn volume_step_survives_old_configs_and_rejects_unsafe_values() {
        assert_eq!(Config::parse("[bar]").bar.volume_step, 2);
        assert_eq!(Config::parse("[bar]\ndisk_letter = 'd'").bar.disk_letter, Some('D'));
        assert_eq!(Config::parse("[bar]\ndisk_letter = '/'").bar.disk_letter, None);
        assert_eq!(Config::parse("[bar]\ndisk_letter = 'Я'").bar.disk_letter, None);
        for (input, expected) in [(0, 2), (1, 1), (2, 2), (3, 2), (5, 5), (99, 2)] {
            let config = Config::parse(&format!("[bar]\nvolume_step = {input}"));
            assert_eq!(config.bar.volume_step, expected);
            assert_eq!(Config::parse(&toml::to_string(&config).unwrap()), config);
        }
    }

    #[test]
    fn adaptive_default_preserves_explicit_legacy_placement() {
        let b = Config::parse("[bar]\nedge_gap=255").bar;
        assert_eq!(b.edge_gap, 12);
        assert!(b.fit_taskbar && b.float_on_desktop);
        assert!(!b.adaptive_background);
        assert_eq!(b.window_gap, 8);
        for gap in [0, 4, 6, 8, 12, 255] {
            let config = Config::parse(&format!("[bar]\nwindow_gap={gap}"));
            assert_eq!(config.bar.window_gap, if gap == 255 { 8 } else { gap });
        }
        let adaptive = Config::parse("[bar]\nadaptive_background=true");
        assert!(adaptive.bar.adaptive_background);
        assert_eq!(Config::parse(&toml::to_string(&adaptive).unwrap()), adaptive);
        let explicit = Config::parse("[bar]\nfit_taskbar=false\nedge_gap=16\n[look]\nglass='wallpaper'");
        assert!(!explicit.bar.fit_taskbar && explicit.bar.edge_gap == 16);
        assert_eq!(explicit.look.glass, Glass::Wallpaper);
        assert_eq!(Config::default().look.glass, Glass::Live);
        let mut old = Config::parse("[bar]\nfit_taskbar=true\nfloat_on_desktop=false").bar;
        assert!(old.compact());
        old.floating();
        assert!(!old.compact());
        old.fitted(true);
        assert!(old.fit_taskbar && old.float_on_desktop);
        for gap in [8, 12, 16, 24, 32] {
            assert_eq!(Config::parse(&format!("[bar]\nedge_gap={gap}")).bar.edge_gap, gap);
        }
    }

    #[test]
    fn block_order_is_stable_across_hidden_items_and_fixed_slots() {
        use Island::*;
        let mut b = Bar::default();
        for kind in [Memory, Disk, Disk, Network] {
            b.widget(kind, true);
        }
        b.move_widget(Network, 0);
        assert_eq!(b.order, [Network, Pill, Apps, Status, Cpu, Memory, Disk]);
        b.widget(Status, false);
        b.widget(Memory, false);
        b.move_widget(Network, usize::MAX);
        assert_eq!(b.order, [Cpu, Pill, Apps, Status, Disk, Network]);
    }

    #[test]
    fn corners_and_hover_scale_are_bounded_and_do_not_shift_neighbours() {
        let c = Config::parse("[bar]\ncorner_radius=255\nhover_zoom=240");
        let mut b = c.bar;
        assert_eq!((b.corner_radius, b.hover_zoom), (21, 20));
        assert_eq!(b.radius(30.0), 15.0);
        assert_eq!(b.growth(), 1.2);
        let width = b.slot_width();
        b.hover_zoom = 1;
        assert_eq!(b.slot_width(), width);
        b.magnify = false;
        assert_eq!(b.growth(), 1.0);
    }
    #[test]
    fn win10_dock_keeps_old_settings_and_bounds_new_ones() {
        let c = Config::parse("[bar]\nlabels = false\nlift_panels = true\nicon_size = 30.0\npreview_ms = 0\nslot = 1\nstats_seconds = 0\nhover_lift = 200");
        assert!(!c.bar.labels && c.look.animations && c.bar.fit_taskbar && c.bar.float_on_desktop);
        assert_eq!((c.bar.preview_ms, c.bar.slot, c.bar.hover_lift, c.bar.stats_seconds), (450, 42, 0, 2));
        let c = Config::parse("[bar]\nicon_effect = 'pulse'\nslot = 38\nicon_size = 32.0\nmagnify = true\nindicator = 'dot'\npreviews = false\n[look]\nanimations = false");
        assert_eq!(c.bar.icon_effect, IconEffect::Pulse);
        assert_eq!(c.bar.indicator, AppIndicator::Dot);
        assert_eq!(c.bar.window_preview, WindowPreview::Live);
        for mode in WindowPreview::ALL {
            let mut cfg = Config::default();
            cfg.bar.window_preview = *mode;
            let stored = toml::to_string(&cfg).unwrap();
            assert_eq!(Config::parse(&stored).bar.window_preview, *mode);
        }
        assert!(!c.look.animations && !c.bar.previews && c.bar.slot_width() >= 40.0);
        assert_eq!(Config::parse(&toml::to_string(&c).unwrap()), c);
    }
    #[test]
    fn middle_click_keeps_the_old_default_and_remembers_the_choice() {
        let mut c = Config::parse("[bar]\nmagnify = false");
        assert!(c.bar.jump_lists);
        c.bar.jump_lists = false;
        assert!(!c.bar.middle_click_closes);
        c.bar.middle_click_closes = true;
        let saved = Config::parse(&toml::to_string_pretty(&c).unwrap());
        assert!(saved.bar.middle_click_closes);
        assert_eq!(saved.bar.middle_action(), MiddleAction::Close);
        assert!(saved.bar.wheel_volume && !saved.search.numbered_pins);
        c.bar.wheel_volume = false;
        c.search.numbered_pins = true;
        for &action in MiddleAction::ALL {
            c.bar.choose_middle(action);
            let restored = Config::parse(&toml::to_string_pretty(&c).unwrap());
            assert_eq!(restored.bar.middle_action(), action);
            assert_eq!(restored.bar.middle_click_closes, action == MiddleAction::Close);
            assert!(restored.search.numbered_pins && !restored.bar.wheel_volume);
        }
        assert!(!saved.bar.jump_lists);
        assert!(!saved.bar.magnify);
    }

    #[test]
    fn round_trip() {
        let mut c = Config::default();
        c.bar.icons.insert("app".into(), "C:\\x.png".into());
        c.weather.town = Some(Town { name: "Łódź".into(), region: "PL".into(), lat: 51.7, lon: 19.4 });
        c.bar.pins = Some(vec!["a".into()]);
        assert!(Config::parse("[bar]\nall_screens = false").bar.floating_panels);
        c.bar.floating_panels = true;
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
    }

    #[test]
    fn moving_tray_pins_preserves_hidden_and_offline_priorities() {
        let mut b = Bar::default();
        b.tray_pins.extend(["offline", "a", "b", "extra"].map(str::to_owned));
        b.tray_hidden.extend(["new", "secret"].map(str::to_owned));
        let shown = ["a", "b", "c"].map(str::to_owned);
        assert!(b.place_tray(&shown, "a", "c"));
        assert_eq!(b.tray_pins, ["b", "c", "a", "offline", "extra"]);
        assert!(b.place_tray(&["b", "c", "a"].map(str::to_owned), "new", "c"));
        assert_eq!(b.tray_pins, ["b", "new", "c", "a", "offline", "extra"]);
        assert_eq!(b.tray_hidden, ["secret"]);
        let previous = b.clone();
        assert!(!b.place_tray(&shown, "a", "gone"));
        assert!(!b.place_tray(&shown, "a", "a"));
        assert_eq!(b, previous);
    }

    #[test]
    fn double_click_preferences_accept_only_native_identifiers() {
        let mut cfg = Config::default();
        let k = "overflow:0123456789abcdef:4";
        for bad in ["status text", "primary:0123456789abcdef:64", "overflow:1234:2", "app:0123456789abcdef:4"] {
            cfg.bar.set_double_click(bad, true);
        }
        assert!(cfg.bar.tray_double.is_empty());
        cfg.bar.set_double_click(k, true);
        cfg.bar.tray_double.push(k.into());
        cfg.bar.tray_double.push("invalid".into());
        let mut saved = Config::parse(&toml::to_string(&cfg).unwrap());
        assert_eq!(saved.bar.tray_double, [k]);
        saved.bar.set_double_click(k, false);
        assert!(saved.bar.tray_double.is_empty());
    }
    #[test]
    fn tray_pins_keep_their_order_and_their_place_on_the_bar() {
        let mut c = Config::parse("[bar]\norder = [\"status\", \"pill\", \"apps\"]");
        assert!(c.bar.tray_pins.is_empty() && !c.bar.order.contains(&Island::Tray));
        c.bar.toggle_tray_pin("app:chat:1");
        c.bar.toggle_tray_pin("guid:2222");
        assert_eq!(c.bar.tray_pins, ["app:chat:1", "guid:2222"]);
        assert!(c.bar.order.windows(2).any(|pair| pair == [Island::Tray, Island::Status]));
        assert_eq!(Config::parse(&toml::to_string_pretty(&c).unwrap()), c);
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.tray_pins, ["guid:2222"]);
        c.bar.order.rotate_left(1);
        c.bar.toggle_tray_pin("guid:2222");
        c.bar.toggle_tray_pin("app:chat:1");
        assert_eq!(c.bar.order.last(), Some(&Island::Tray));
        assert_eq!(c.bar.order.iter().filter(|i| **i == Island::Tray).count(), 1);
    }
    #[test]
    fn one_bad_value_costs_one_value() {
        let c = Config::parse("[look]\ntint = \"lots\"\nglass = \"solid\"\n[general]\nname = \"Ola\"\nsize = \"gigantic\"\n[bar]\norder = [\"cpu\", \"cpu\"]\n");
        assert_eq!((c.look.glass, c.look.tint, c.general.name.as_str(), c.general.size), (Glass::Solid, 0.62, "Ola", Size::Normal));
        for must in [Island::Pill, Island::Apps, Island::Status] {
            assert_eq!(c.bar.order.iter().filter(|i| **i == must).count(), 1);
        }
        assert_eq!(Config::parse("not toml ["), Config::default());
    }
    #[test]
    fn limits_count_down_unless_told_otherwise() {
        let ai = |s: &str| Config::parse(s).ai;
        assert_eq!((ai("").shown(0.25), ai("[ai]\ncount = \"used\"\n").shown(0.25)), (0.75, 0.25));
    }
    #[test]
    fn a_broken_file_is_kept() {
        let p = std::env::temp_dir().join(format!("smooth-{}.toml", std::process::id()));
        std::fs::write(&p, "[look\ntint = 0.5").unwrap();
        assert_eq!(Config::load(&p), Config::default());
        let copy = p.with_extension("broken.toml");
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "[look\ntint = 0.5");
        assert_eq!(Config::try_load(&p).unwrap(), Config::default());
        std::fs::write(&p, "[general").unwrap();
        assert_eq!(Config::try_load(&p).unwrap_err().kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "[general");
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), "[look\ntint = 0.5");
        let _ = (std::fs::remove_file(p), std::fs::remove_file(copy));
    }
    #[test]
    fn only_migrate_a_legacy_layout_without_explicit_preferences() {
        use Island::*;
        let mut cfg = Config::default();
        cfg.bar.order = vec![Disk, Memory, Cpu, Status, Pill, Apps];
        cfg.bar.pins = Some(vec!["keep".into()]);
        cfg.bar.floating_panels = false;
        cfg.bar.magnify = false;
        let saved = Config::parse(&toml::to_string(&cfg).unwrap());
        assert_eq!(saved.bar.order, cfg.bar.order);
        assert!(!saved.bar.magnify && !saved.bar.floating_panels);
        let mut table = toml::Table::try_from(&cfg).unwrap();
        let bar = table.get_mut("bar").unwrap().as_table_mut().unwrap();
        bar.remove("magnify");
        bar.remove("floating_panels");
        let legacy = Config::from_table(table.clone());
        assert_eq!(legacy.bar.order, Bar::default().order);
        assert_eq!(legacy.bar.pins, cfg.bar.pins);
        for key in ["magnify", "floating_panels"] {
            let mut custom = table.clone();
            custom.get_mut("bar").unwrap().as_table_mut().unwrap().insert(key.into(), false.into());
            assert_eq!(Config::from_table(custom).bar.order, cfg.bar.order);
        }
    }
    #[test]
    fn new_profiles_follow_windows_and_saved_languages_are_preserved() {
        assert_eq!(Config::default().general.language, Lang::Auto);
        for language in [Lang::Ru, Lang::En, Lang::Pl, Lang::Auto] {
            let mut cfg = Config::default();
            cfg.general.language = language;
            assert_eq!(Config::parse(&toml::to_string(&cfg).unwrap()).general.language, language);
        }
    }
    #[test]
    fn an_unreadable_profile_is_not_a_factory_reset() {
        let dir = std::env::temp_dir().join(format!("smooth-config-guard-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let p = dir.join("config.toml");
        assert_eq!(Config::try_load(&p).unwrap(), Config::default());
        let f = std::fs::File::create_new(&p).unwrap();
        f.set_len(Config::MAX_CONFIG + 1).unwrap();
        drop(f);
        assert!(Config::try_load(&p).is_err());
        assert_eq!(std::fs::metadata(&p).unwrap().len(), Config::MAX_CONFIG + 1);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_file(p).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn values_are_clamped() {
        let c = Config::parse("[look]\ntint = 9.0\naccent = \"red\"\n[alerts]\nseconds = 0\n");
        assert_eq!((c.look.tint, c.look.accent.as_str(), c.alerts.seconds), (0.95, "", 2));
        assert_eq!(Config::parse("[look]\naccent = \"windows\"\n").look.accent, "windows");
    }
}
