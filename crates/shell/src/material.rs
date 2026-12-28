//! A uniform tint for each surface. The desktop between surfaces remains untouched.
use smooth_core::color::{rgb, Color, Palette};
use smooth_core::config::{Glass, Look, Skin, Theme};

/// No wallpaper tint until the user asks for colour.
pub const MONO: &str = "#ededed";

pub fn presets() -> [(&'static str, Skin); 6] {
    let base = Look::default().skin();
    let make = |theme, accent: &str, tint, tone| Skin { theme, accent: accent.into(), tint, tone, ..base.clone() };
    [
        ("System", base.clone()),
        ("Air Focus", make(Theme::Dark, MONO, 0.53, 0)),
        ("Graphite", make(Theme::Dark, MONO, 0.79, 0)),
        ("Pearl", make(Theme::Light, MONO, 0.70, 0)),
        ("Midnight", make(Theme::Dark, "#a78bfa", 0.66, 64)),
        ("Sage", make(Theme::Light, "#2dd4bf", 0.64, 56)),
    ]
}

/// Colour matching can only tint a module. It cannot paint the gaps.
pub fn tint(mut p: Palette, rgb_value: Option<u32>) -> Palette {
    if let Some(value) = rgb_value {
        let c = p.tint.0.mix(rgb(value), 0.18).alpha(p.tint.0.a);
        p.tint = (c, c);
    }
    p
}

pub fn glass(p: Palette, look: &Look, bar: bool) -> Palette {
    with_density(p, look, bar, look.tint)
}

pub fn with_density(mut p: Palette, look: &Look, bar: bool, density: f32) -> Palette {
    let tone = f32::from(look.tone.min(100)) / 100.0;
    let base = if p.dark && bar && look.glass == Glass::Live {
        rgb(0x363636)
    } else if p.dark {
        rgb(0x242424)
    } else {
        rgb(0xf6f6f6)
    };
    let tint = base.mix(p.accent, tone * if p.dark { 0.20 } else { 0.26 });
    let opacity = if !bar || look.glass == Glass::Solid {
        1.0
    } else if look.glass == Glass::Live {
        if p.dark {
            0.53 + 0.18 * density
        } else {
            0.62 + 0.20 * density
        }
    } else {
        // Preserve the figure/ground contrast over bright documents.
        if p.dark {
            0.47 + 0.51 * density
        } else {
            0.55 + 0.44 * density
        }
    };
    p.solid = tint;
    p.tint = (tint.alpha(opacity), tint.alpha(opacity));
    p.rim = if !look.outline {
        Color::WHITE.alpha(0.0)
    } else if p.dark {
        Color::WHITE.alpha(0.22)
    } else {
        Color::BLACK.alpha(0.19)
    };
    p
}

/// Choose readable foreground colours once per change of theme. Preserve
/// the user's Windows colour pairs when they already have enough contrast.
fn foreground(ink: Color, background: Color, minimum: f32) -> Color {
    if ink.contrast(background) >= minimum {
        return ink;
    }
    let endpoint = if Color::WHITE.contrast(background) > Color::BLACK.contrast(background) { Color::WHITE } else { Color::BLACK };
    for k in 1..=16 {
        let c = ink.mix(endpoint, k as f32 / 16.);
        if c.contrast(background) >= minimum {
            return c;
        }
    }
    endpoint
}

fn strong(mut p: Palette, system: Option<smooth_platform::util::ContrastTheme>) -> Palette {
    let (paper, ink, highlight, selected) = if let Some(s) = system {
        (rgb(s.background), rgb(s.text), rgb(s.highlight), rgb(s.selected_text))
    } else if p.dark {
        (rgb(0x121212), Color::WHITE, p.accent, p.on_accent)
    } else {
        (Color::WHITE, rgb(0x101010), p.accent, p.on_accent)
    };
    let text = foreground(ink, paper, 7.);
    let accent = foreground(highlight, paper, 4.5);
    p.dark = paper.luminance() < text.luminance();
    p.solid = paper;
    p.tint = (paper, paper);
    p.rim = text;
    p.text = text;
    p.dim = text;
    p.faint = text;
    p.accent = accent;
    p.on_accent = foreground(selected, accent, 4.5);
    p.card = paper.mix(text, 0.09);
    p.track = paper.mix(text, 0.25);
    p.well = paper.mix(text, 0.10);
    p.raised = paper.mix(text, 0.20);
    p.glow = text.alpha(0.13);
    p.line = text.alpha(0.5);
    p.good = foreground(p.good, paper, 5.);
    p.warn = foreground(p.warn, paper, 5.);
    p.bad = foreground(p.bad, paper, 5.);
    p
}

pub fn content(st: &crate::state::State, normal: Palette) -> Palette {
    if st.strong_contrast() {
        strong(normal, st.look.contrast)
    } else {
        normal
    }
}

/// All carriers share the same opaque ink/paper pair under high contrast.
/// Setting tint to the same value also rules out blending a stale adaptive colour.
pub fn surface(st: &crate::state::State, bar: bool, density: f32, matched: Option<u32>) -> Palette {
    if st.strong_contrast() {
        st.pal
    } else {
        tint(with_density(st.pal, &st.cfg.look, bar, density), matched)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn contrast_uses_paired_system_colours_and_replaces_invisible_ink() {
        use smooth_platform::util::ContrastTheme;
        for (background, text, highlight, selected_text) in
            [(0x000000, 0xffff00, 0x65ffff, 0x000000), (0xffffff, 0x000000, 0x280077, 0xffffff), (0x181818, 0x181818, 0x181818, 0x181818), (0xeeeeee, 0xeeeeee, 0xeeeeee, 0xeeeeee)]
        {
            let palette = strong(Palette::new(true, Color::WHITE, 0.5), Some(ContrastTheme { background, text, highlight, selected_text }));
            let paper = rgb(background);
            assert_eq!(palette.solid, paper);
            assert_eq!(palette.tint, (paper, paper));
            assert!(palette.text.contrast(paper) >= 7.);
            assert!(palette.accent.contrast(paper) >= 4.5);
            assert!(palette.on_accent.contrast(palette.accent) >= 4.5);
            if text != background {
                assert_eq!(palette.text, rgb(text));
                assert_eq!(palette.accent, rgb(highlight));
                assert_eq!(palette.on_accent, rgb(selected_text));
            }
        }
    }

    #[test]
    fn contrast_does_not_change_the_saved_appearance_or_sample_other_windows() {
        use crate::state::State;
        use smooth_core::config::Config;
        for dark in [false, true] {
            for (_, skin) in presets() {
                let mut cfg = Config::default();
                cfg.look.apply_skin(&skin);
                let mut st = State::new(cfg.clone(), smooth_platform::util::SystemLook::preview(dark));
                let base = Palette::new(dark, Color::parse(&skin.accent).unwrap(), skin.tint);
                assert_eq!(content(&st, base), base);
                st.cfg.general.strong_contrast = true;
                st.pal = content(&st, base);
                for ink in [st.pal.text, st.pal.dim, st.pal.faint] {
                    for paper in [st.pal.solid, st.pal.card, st.pal.well, st.pal.track, st.pal.raised] {
                        assert!(ink.contrast(paper) >= 4.5);
                    }
                }
                assert!(st.pal.accent.contrast(st.pal.on_accent) >= 4.5);
                assert_eq!(surface(&st, true, 0., Some(0xff00ff)), surface(&st, false, 1., None));
                st.cfg.general.strong_contrast = false;
                assert_eq!(st.cfg, cfg);
                assert_eq!(content(&st, base), base);
            }
        }
    }
    #[test]
    fn neutral_default_and_flat_surfaces() {
        for dark in [true, false] {
            for (_, skin) in presets() {
                let mut look = Look::default();
                look.apply_skin(&skin);
                let p = Palette::new(dark, Color::parse(&look.accent).unwrap(), look.tint);
                let b = glass(p, &look, true);
                assert_eq!(b.tint.0, b.tint.1);
                assert_eq!(glass(p, &look, false).tint.0.a, 1.0);
                assert!(b.tint.0.a < 1.0 && b.tint.0.a <= glass(p, &look, false).tint.0.a);
                if look.tone == 0 {
                    assert_eq!(b.solid.r, b.solid.g);
                    assert_eq!(b.solid.g, b.solid.b);
                }
                look.outline = false;
                assert_eq!(glass(p, &look, true).rim.a, 0.0);
            }
        }
    }
}
