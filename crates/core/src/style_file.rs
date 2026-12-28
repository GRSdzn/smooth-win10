//! Explicit transfer of visual settings. A file can only be read from,
//! or created in, the portable data directory. No paths inside the data.
use crate::style::Style;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{self, Write};
use std::path::Path;

pub const NAME: &str = "SmoothStyle.json";
// v2 adds a curve to each transition. A v1 transition implies Smooth.
const VERSION: u32 = 2;
const LIMIT: u64 = 32 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    Missing,
    Exists,
    UnknownVersion,
    Invalid,
    Unavailable,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    smooth_style: u32,
    style: Style,
}

// Config parsing tolerates older keys. Externally supplied styles have
// a narrower contract, down to each individual module and transition.
fn known_fields(raw: &Value, known: &Value) -> bool {
    match (raw, known) {
        (Value::Object(a), Value::Object(b)) => a.iter().all(|(k, v)| b.get(k).is_some_and(|field| known_fields(v, field))),
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(v, field)| known_fields(v, field)),
        (Value::Object(_) | Value::Array(_), _) => false,
        _ => true,
    }
}

fn validated(style: Style) -> Result<Style, Problem> {
    let mut canonical = style.clone();
    if !canonical.normalize()
        || style != canonical
        || style.skin.accent.len() > 12
        || style.order.iter().any(|m| matches!(m, crate::config::Island::Ai | crate::config::Island::Tray | crate::config::Island::ScreenTime))
    {
        return Err(Problem::Invalid);
    }
    Ok(style)
}

fn decode(text: &str) -> Result<Style, Problem> {
    if text.len() as u64 > LIMIT {
        return Err(Problem::Invalid);
    }
    let raw: Value = serde_json::from_str(text).map_err(|_| Problem::Invalid)?;
    match raw.get("smooth_style").and_then(Value::as_u64) {
        None => return Err(Problem::Invalid),
        Some(n) if !(1..=u64::from(VERSION)).contains(&n) => return Err(Problem::UnknownVersion),
        _ => {}
    }
    let file: Document = serde_json::from_str(text).map_err(|_| Problem::Invalid)?;
    if !known_fields(&raw, &serde_json::to_value(&file).map_err(|_| Problem::Invalid)?) {
        return Err(Problem::Invalid);
    }
    validated(file.style)
}

fn check_dir(dir: &Path) -> Result<(), Problem> {
    let info = std::fs::symlink_metadata(dir).map_err(|_| Problem::Unavailable)?;
    #[cfg(windows)]
    let link = std::os::windows::fs::MetadataExt::file_attributes(&info) & 0x400 != 0;
    #[cfg(not(windows))]
    let link = info.is_symlink();
    if !info.is_dir() || link {
        return Err(Problem::Unavailable);
    }
    Ok(())
}

pub fn read(dir: &Path) -> Result<Style, Problem> {
    check_dir(dir)?;
    let raw = crate::store::read_limited(&dir.join(NAME), LIMIT).map_err(|e| if e.kind() == io::ErrorKind::InvalidData { Problem::Invalid } else { Problem::Unavailable })?.ok_or(Problem::Missing)?;
    decode(&raw)
}

pub fn create(dir: &Path, style: Style) -> Result<(), Problem> {
    let document = Document { smooth_style: VERSION, style: validated(style)? };
    let bytes = serde_json::to_vec_pretty(&document).map_err(|_| Problem::Invalid)?;
    if bytes.len() as u64 > LIMIT {
        return Err(Problem::Invalid);
    }
    std::fs::create_dir_all(dir).map_err(|_| Problem::Unavailable)?;
    check_dir(dir)?;
    let path = dir.join(NAME);
    let mut file = std::fs::File::create_new(&path).map_err(|e| if e.kind() == io::ErrorKind::AlreadyExists { Problem::Exists } else { Problem::Unavailable })?;
    if file.write_all(&bytes).and_then(|_| file.sync_all()).is_err() {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err(Problem::Unavailable);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Config, Island, ModuleGlass};
    fn sample() -> Style {
        let mut c = Config::default();
        c.bar.pins = Some(vec!["private-test".into()]);
        c.bar.blur = 41;
        c.bar.module_glass.insert(Island::Apps, ModuleGlass { density: Some(50), blur: Some(42) });
        c.bar.edit_motion(Some(Island::Apps), |m| {
            m.show.duration_ms = 390;
            m.hide.curve = crate::config::MotionCurve::EaseIn;
        });
        Style::capture(&c)
    }
    #[test]
    fn examples_import_and_restore_without_touching_the_users_preferences() {
        use crate::config::{Entrance, Glass};
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("styles");
        for (dir, effect, glass) in [("air-focus", Entrance::AirFocus, Glass::Live), ("pearl-dock", Entrance::Dock, Glass::Live), ("graphite", Entrance::Off, Glass::Solid)] {
            let style = read(&root.join(dir)).unwrap();
            let mut cfg = Config::default();
            cfg.bar.pins = Some(vec!["keep".into()]);
            cfg.bar.start_pins = Some(vec!["start".into()]);
            cfg.bar.tray_pins = vec!["tray".into()];
            cfg.home.notifications = false;
            cfg.general.smooth_start = false;
            let original = Style::capture(&cfg);
            style.apply(&mut cfg);
            assert!(style.matches(&cfg));
            assert_eq!(cfg.bar.motion.show.effect, effect);
            assert_eq!(cfg.bar.motion.hide.effect, effect);
            assert_eq!(cfg.look.glass, glass);
            assert_eq!(cfg.look.animations, effect != Entrance::Off);
            assert!(cfg.bar.module_enabled(Island::Pill));
            assert!(cfg.bar.module_enabled(Island::Status));
            assert!(cfg.bar.module_enabled(Island::Apps));
            assert!(!cfg.bar.show_media);
            assert!(!cfg.home.notifications && !cfg.general.smooth_start);
            assert_eq!(cfg.bar.pins.as_ref().unwrap(), &["keep"]);
            assert_eq!(cfg.bar.start_pins.as_ref().unwrap(), &["start"]);
            assert_eq!(cfg.bar.tray_pins, ["tray"]);
            original.apply(&mut cfg);
            assert!(original.matches(&cfg));
        }
    }

    #[test]
    fn new_file_roundtrip_has_no_personal_keys_and_never_overwrites() {
        let dir = std::env::temp_dir().join(format!("smooth-style-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        assert_eq!(read(&dir), Err(Problem::Missing));
        let current = sample();
        create(&dir, current.clone()).unwrap();
        assert_eq!(create(&dir, Style::capture(&Config::default())), Err(Problem::Exists));
        assert_eq!(read(&dir), Ok(current));
        let path = dir.join(NAME);
        let text = std::fs::read_to_string(&path).unwrap();
        for token in ["private-test", "pins", "general", "alerts", "keyboard", "paths", "history", "profiles"] {
            assert!(!text.contains(token), "{token}");
        }
        let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        file.set_len(LIMIT + 1).unwrap();
        drop(file);
        assert_eq!(read(&dir), Err(Problem::Invalid));
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn refuses_unsupported_editions_and_nested_or_out_of_range_fields() {
        let orig = serde_json::to_value(Document { smooth_style: VERSION, style: sample() }).unwrap();
        assert!(decode(&orig.to_string()).is_ok());
        let mut future = orig.clone();
        future["smooth_style"] = (VERSION + 1).into();
        assert_eq!(decode(&future.to_string()), Err(Problem::UnknownVersion));
        let mut top = orig.clone();
        top["style"]["apps"] = true.into();
        let mut child = orig.clone();
        child["style"]["motion"]["show"]["extra"] = 0.into();
        let mut range = orig.clone();
        range["style"]["blur"] = 137.into();
        let mut bad = orig.clone();
        bad["style"]["skin"]["accent"] = "private-test".into();
        for invalid in [top, child, range, bad] {
            assert_eq!(decode(&invalid.to_string()), Err(Problem::Invalid));
        }
        assert_eq!(decode("{"), Err(Problem::Invalid));
    }
}
