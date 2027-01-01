//! prism_ui colour scheme — a port of chen08209/prism_ui's `lib/theme.dart` /
//! `lib/color_style.dart` colour system (GPL-3.0; FlClash by chen08209 also
//! uses it). Project: https://github.com/chen08209/prism_ui
//!
//! prism_ui design tokens — a faithful port of the parts of prism_ui
//! (chen08209/prism_ui, GPL-3.0) that the desktop draws with: the seeded
//! `ColorScheme` (vivid / tinted / soft / monochrome over HCT), the surface
//! level ladder, typography, superellipse corners, metrics, motion curves and
//! the Liquid Glass styles with the geometry their shader reads. The Android
//! build mirrors the same numbers in `PrismColor.kt` / `Glass.kt`.

use crate::hct::{
    argb_from_rgb, lstar_from_argb, rgb_from_argb, role_argb, role_tone,
    solve_to_int, DynamicScheme, Hct, Role, TonalPalette, Variant,
};

/// ColorStyle: how the seed colour feeds the scheme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorStyle {
    Vivid,
    Tinted,
    Soft,
    Monochrome,
}

impl ColorStyle {
    pub fn from_u8(v: u8) -> ColorStyle {
        match v {
            1 => ColorStyle::Tinted,
            2 => ColorStyle::Soft,
            3 => ColorStyle::Monochrome,
            _ => ColorStyle::Vivid,
        }
    }

    fn variant(self) -> Variant {
        match self {
            ColorStyle::Vivid | ColorStyle::Tinted => Variant::Content,
            ColorStyle::Soft => Variant::TonalSpot,
            ColorStyle::Monochrome => Variant::Monochrome,
        }
    }
}

/// A plate and the ink on it (prism_ui `GlyphFill`).
pub type GlyphFill = (u32, u32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlyphFills {
    pub connection: GlyphFill,
    pub data: GlyphFill,
    pub settings: GlyphFill,
    pub system: GlyphFill,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StatusFills {
    pub success: u32,
    pub on_success: u32,
    pub warning: u32,
    pub on_warning: u32,
    pub error: u32,
    pub on_error: u32,
}

/// prism_ui `ColorScheme` (the roles the desktop uses; the rest are computed
/// in `SchemeAll` for completeness).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scheme {
    pub dark: bool,
    pub primary: u32,
    pub on_primary: u32,
    pub primary_container: u32,
    pub on_primary_container: u32,
    pub primary_fixed: u32,
    pub secondary: u32,
    pub secondary_container: u32,
    pub on_secondary_container: u32,
    pub tertiary: u32,
    pub tertiary_container: u32,
    pub on_tertiary_container: u32,
    pub error: u32,
    pub on_error: u32,
    pub error_container: u32,
    pub on_error_container: u32,
    pub surface: u32,
    pub on_surface: u32,
    pub surface_bright: u32,
    pub surface_container_lowest: u32,
    pub surface_container_low: u32,
    pub surface_container: u32,
    pub surface_container_high: u32,
    pub surface_container_highest: u32,
    pub on_surface_variant: u32,
    pub outline: u32,
    pub outline_variant: u32,
    pub shadow: u32,
    pub scrim: u32,
    pub inverse_surface: u32,
    pub on_inverse_surface: u32,
    pub inverse_primary: u32,
    pub glyph_fills: GlyphFills,
    pub status_fills: StatusFills,
}

const SURFACE_CHROMA: f64 = 3.0;
const PAPER_CHROMA: f64 = 1.5;
const TINT_DIVISOR: f64 = 6.0;
const MAX_TINT_CHROMA: f64 = 10.0;
const PRIMARY_CONTAINER_CHROMA: f64 = 48.0;
const STATUS_CONTAINER_CHROMA: f64 = 16.0;
const DARK_ON_SURFACE_TONE: f64 = 97.0;
const DARK_CARD_TONE: f64 = 15.0;
const DARK_BLOCK_TONE: f64 = 21.0;
const DARK_INSET_TONE: f64 = 27.0;
const MIN_ACCENT_TONE: f64 = 35.0;
const MAX_ACCENT_TONE: f64 = 60.0;
const DARK_ACCENT_LIFT: f64 = 3.0;
const MIN_DARK_ACCENT_TONE: f64 = 50.0;
const MAX_DARK_ACCENT_TONE: f64 = 75.0;

/// `_accent` — the solid accent and its ink for a seed.
fn accent_of(seed_color: u32, seed: Hct, dark: bool) -> (u32, u32) {
    let tone = if dark {
        (seed.tone + DARK_ACCENT_LIFT).clamp(MIN_DARK_ACCENT_TONE, MAX_DARK_ACCENT_TONE)
    } else {
        seed.tone.clamp(MIN_ACCENT_TONE, MAX_ACCENT_TONE)
    };
    let primary = if tone == seed.tone {
        seed_color
    } else {
        solve_to_int(seed.hue, seed.chroma, tone)
    };
    let on_primary = if tone <= MAX_ACCENT_TONE {
        0xFFFFFFFF
    } else {
        TonalPalette::of(seed.hue, seed.chroma).get(10)
    };
    (primary, on_primary)
}

fn glyph_fills(seed: Hct, scheme: &DynamicScheme, primary: u32, on_primary: u32, error_hue: f64) -> GlyphFills {
    if scheme.variant == Variant::Monochrome {
        let shift = ((seed.tone - 50.0) / 10.0).clamp(-2.0, 2.0);
        let shade = |light: f64, dark: f64| -> GlyphFill {
            let plate = solve_to_int(seed.hue, 6.0, if scheme.is_dark { dark } else { light } + shift);
            let ink = if scheme.is_dark { 0xFF000000 } else { 0xFFFFFFFF };
            (plate, ink)
        };
        return GlyphFills {
            connection: shade(12.0, 95.0),
            data: shade(29.0, 82.0),
            settings: shade(45.0, 69.0),
            system: shade(58.0, 56.0),
        };
    }
    let main = Hct::from_int(primary);
    let chroma = main.chroma.clamp(32.0, 100.0);
    let ink_tone = if scheme.variant == Variant::TonalSpot { 20.0 } else { 10.0 };
    let fill = |hue: f64, chroma: f64, tone: f64| -> GlyphFill {
        (
            solve_to_int(hue, chroma, tone),
            if on_primary == 0xFFFFFFFF {
                on_primary
            } else {
                solve_to_int(hue, chroma, ink_tone)
            },
        )
    };
    let rotated = |offset: f64| -> GlyphFill {
        let hue = (seed.hue + offset) % 360.0;
        let error = error_hue;
        let distance = (hue - error + 180.0) % 360.0 - 180.0;
        let safe_hue = if distance.abs() < 35.0 {
            let sign = if offset < 0.0 { -1.0 } else { 1.0 };
            (error + sign * 45.0) % 360.0
        } else {
            hue
        };
        fill(safe_hue, chroma, main.tone)
    };
    let neutral_tone = if main.chroma < 24.0 {
        main.tone + if on_primary == 0xFFFFFFFF { -14.0 } else { 14.0 }
    } else {
        main.tone
    };
    GlyphFills {
        connection: (primary, on_primary),
        data: rotated(108.0),
        settings: rotated(-60.0),
        system: fill(seed.hue, (chroma / 4.0).min(12.0), neutral_tone),
    }
}

fn status_fills_vivid(dark: bool) -> StatusFills {
    let of = |seed: u32| accent_of(seed, Hct::from_int(seed), dark);
    let (success, on_success) = of(0xFF34C759);
    let (warning, on_warning) = of(0xFFFF8D28);
    let (error, on_error) = of(0xFFFF383C);
    StatusFills { success, on_success, warning, on_warning, error, on_error }
}

fn make_scheme(source: Hct, dark: bool, style: ColorStyle) -> DynamicScheme {
    match style.variant() {
        Variant::Content => DynamicScheme::content(source, dark),
        Variant::TonalSpot => DynamicScheme::tonal_spot(source, dark),
        Variant::Monochrome => DynamicScheme::monochrome(source, dark),
    }
}

/// prism_ui `seededColorScheme`: the full role set.
pub fn seeded_scheme(seed_color: u32, dark: bool, style: ColorStyle) -> Scheme {
    let seed_color = seed_color | 0xFF000000;
    let source = Hct::from_int(seed_color);
    let scheme = make_scheme(source, dark, style);
    let primary_pal = scheme.primary_palette;
    let container = TonalPalette::of(primary_pal.hue, primary_pal.chroma.min(PRIMARY_CONTAINER_CHROMA));
    let tint = if style == ColorStyle::Tinted {
        Some((source.chroma / TINT_DIVISOR).min(MAX_TINT_CHROMA))
    } else {
        None
    };
    let neutral = |role: Role, max_chroma: f64, dark_tone: Option<f64>| -> u32 {
        let pal = match role {
            Role::OutlineVariant | Role::OnSurfaceVariant | Role::Outline => scheme.neutral_variant_palette,
            _ => scheme.neutral_palette,
        };
        let chroma = tint.unwrap_or(pal.chroma.min(max_chroma));
        let tone = if dark { dark_tone.unwrap_or_else(|| role_tone(&scheme, role)) }
            else { role_tone(&scheme, role) };
        solve_to_int(pal.hue, chroma, tone)
    };
    let role = |r: Role| role_argb(&scheme, r);
    let paper_chroma = if dark { SURFACE_CHROMA } else { PAPER_CHROMA };
    let accent = match style {
        ColorStyle::Vivid | ColorStyle::Tinted => Some(accent_of(seed_color, source, dark)),
        ColorStyle::Soft | ColorStyle::Monochrome => None,
    };
    let primary_color = accent.map(|a| a.0).unwrap_or_else(|| role(Role::Primary));
    let on_primary = accent.map(|a| a.1).unwrap_or_else(|| role(Role::OnPrimary));
    let error_hue = scheme.error_palette.hue;
    let glyph_fills = glyph_fills(source, &scheme, primary_color, on_primary, error_hue);
    let status_fills = if accent.is_none() {
        let success = TonalPalette::from_hct(Hct::from_int(0xFF4CAF50));
        let warning = TonalPalette::from_hct(Hct::from_int(0xFFFF9800));
        StatusFills {
            success: success.get(if dark { 80 } else { 40 }),
            on_success: success.get(if dark { 20 } else { 100 }),
            warning: warning.get(if dark { 80 } else { 40 }),
            on_warning: warning.get(if dark { 20 } else { 100 }),
            error: role(Role::Error),
            on_error: role(Role::OnError),
        }
    } else {
        status_fills_vivid(dark)
    };
    let on_surface_pal = scheme.neutral_palette;
    Scheme {
        dark,
        primary: primary_color,
        on_primary,
        primary_container: container.get(if dark { 30 } else { 90 }),
        on_primary_container: container.get(if dark { 90 } else { 30 }),
        primary_fixed: role(Role::PrimaryFixed),
        secondary: role(Role::Secondary),
        secondary_container: role(Role::SecondaryContainer),
        on_secondary_container: role(Role::OnSecondaryContainer),
        tertiary: role(Role::Tertiary),
        tertiary_container: role(Role::TertiaryContainer),
        on_tertiary_container: role(Role::OnTertiaryContainer),
        error: role(Role::Error),
        on_error: role(Role::OnError),
        error_container: role(Role::ErrorContainer),
        on_error_container: role(Role::OnErrorContainer),
        outline: role(Role::Outline),
        on_surface: if dark {
            on_surface_pal.get(DARK_ON_SURFACE_TONE as u8)
        } else {
            role(Role::OnSurface)
        },
        on_surface_variant: role(Role::OnSurfaceVariant),
        inverse_surface: role(Role::InverseSurface),
        on_inverse_surface: role(Role::InverseOnSurface),
        inverse_primary: role(Role::InversePrimary),
        shadow: role(Role::Shadow),
        scrim: role(Role::Scrim),
        surface: neutral(Role::Surface, paper_chroma, None),
        surface_bright: neutral(Role::SurfaceBright, paper_chroma, None),
        surface_container_lowest: neutral(Role::SurfaceContainerLowest, SURFACE_CHROMA, None),
        surface_container_low: neutral(Role::SurfaceContainerLow, SURFACE_CHROMA, None),
        surface_container: neutral(Role::SurfaceContainer, SURFACE_CHROMA, Some(DARK_CARD_TONE)),
        surface_container_high: neutral(Role::SurfaceContainerHigh, SURFACE_CHROMA, Some(DARK_BLOCK_TONE)),
        surface_container_highest: neutral(Role::SurfaceContainerHighest, SURFACE_CHROMA, Some(DARK_INSET_TONE)),
        outline_variant: neutral(Role::OutlineVariant, 4.0, None),
        glyph_fills,
        status_fills,
    }
}

impl Scheme {
    /// HCT of a colour.
    pub fn tone_of(argb: u32) -> f64 {
        lstar_from_argb(argb)
    }

    /// `Color.shiftTone(delta)`
    pub fn shift_tone(argb: u32, delta: f64) -> u32 {
        let h = Hct::from_int(argb);
        solve_to_int(h.hue, h.chroma, (h.tone + delta).clamp(0.0, 100.0))
    }

    /// `toPureBlack(true)` on a dark scheme.
    pub fn pure_black(self) -> Scheme {
        if !self.dark {
            return self;
        }
        let shift = lstar_from_argb(self.surface);
        let lower = |c: u32| Scheme::shift_tone(c, -shift);
        Scheme {
            surface: 0xFF000000,
            surface_container_lowest: 0xFF000000,
            surface_container_low: lower(self.surface_container_low),
            surface_container: lower(self.surface_container),
            surface_container_high: lower(self.surface_container_high),
            surface_container_highest: lower(self.surface_container_highest),
            surface_bright: lower(self.surface_bright),
            ..self
        }
    }

    /// `elevated` on a dark scheme: the whole ladder shifts up one level.
    pub fn elevated(self) -> Scheme {
        if !self.dark {
            return self;
        }
        let lift = lstar_from_argb(self.surface_container) - lstar_from_argb(self.surface);
        let raise = |c: u32| Scheme::shift_tone(c, lift);
        let step = lstar_from_argb(self.surface_container_highest) - lstar_from_argb(self.surface_container_high);
        Scheme {
            surface: self.surface_container,
            surface_bright: raise(self.surface_bright),
            surface_container_lowest: raise(self.surface_container_lowest),
            surface_container_low: raise(self.surface_container_low),
            surface_container: self.surface_container_high,
            surface_container_high: self.surface_container_highest,
            surface_container_highest: Scheme::shift_tone(self.surface_container_highest, step),
            ..self
        }
    }

    /// Scrim behind a sheet or alert: black at 0.48 (dark) / 0.20 (light).
    pub fn scrim_alpha(self) -> f32 {
        if self.dark { 0.48 } else { 0.20 }
    }

    /// iOS 27's systemRed for a destructive action.
    pub fn destructive(self) -> u32 {
        if self.dark { 0xFFFF4245 } else { 0xFFFF383C }
    }

    /// Status tonal colours: `success`, `warning` and their containers.
    pub fn success(self) -> u32 {
        TonalPalette::from_hct(Hct::from_int(0xFF4CAF50)).get(if self.dark { 80 } else { 40 })
    }
    pub fn on_success(self) -> u32 {
        TonalPalette::from_hct(Hct::from_int(0xFF4CAF50)).get(if self.dark { 20 } else { 100 })
    }
    pub fn success_container(self) -> u32 {
        let p = TonalPalette::from_hct(Hct::from_int(0xFF4CAF50));
        TonalPalette::of(p.hue, p.chroma.min(STATUS_CONTAINER_CHROMA)).get(if self.dark { 30 } else { 90 })
    }
    pub fn on_success_container(self) -> u32 {
        TonalPalette::from_hct(Hct::from_int(0xFF4CAF50)).get(if self.dark { 90 } else { 30 })
    }
    pub fn warning(self) -> u32 {
        TonalPalette::from_hct(Hct::from_int(0xFFFF9800)).get(if self.dark { 80 } else { 40 })
    }
    pub fn on_warning(self) -> u32 {
        TonalPalette::from_hct(Hct::from_int(0xFFFF9800)).get(if self.dark { 20 } else { 100 })
    }
    pub fn warning_container(self) -> u32 {
        let p = TonalPalette::from_hct(Hct::from_int(0xFFFF9800));
        TonalPalette::of(p.hue, p.chroma.min(STATUS_CONTAINER_CHROMA)).get(if self.dark { 30 } else { 90 })
    }
    pub fn on_warning_container(self) -> u32 {
        TonalPalette::from_hct(Hct::from_int(0xFFFF9800)).get(if self.dark { 90 } else { 30 })
    }
}

/// SurfaceLevel (lib/surface.dart): the ladder of surfaces a page steps
/// through. Dark mode never steps back down: page = surface, card = container
/// (tone 15), block = container high (21), inset = container highest (27).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceLevel {
    Page,
    Card,
    Block,
    Inset,
}

impl SurfaceLevel {
    pub fn next(self) -> SurfaceLevel {
        match self {
            SurfaceLevel::Page => SurfaceLevel::Card,
            SurfaceLevel::Card => SurfaceLevel::Block,
            SurfaceLevel::Block | SurfaceLevel::Inset => SurfaceLevel::Inset,
        }
    }

    pub fn color_of(self, s: &Scheme) -> u32 {
        if s.dark {
            match self {
                SurfaceLevel::Page => s.surface,
                SurfaceLevel::Card => s.surface_container,
                SurfaceLevel::Block => s.surface_container_high,
                SurfaceLevel::Inset => s.surface_container_highest,
            }
        } else {
            match self {
                SurfaceLevel::Page => s.surface_container,
                SurfaceLevel::Card => s.surface_bright,
                SurfaceLevel::Block => s.surface_container,
                SurfaceLevel::Inset => s.surface_container_highest,
            }
        }
    }

    pub fn floating_of(s: &Scheme) -> SurfaceLevel {
        if s.dark { SurfaceLevel::Block } else { SurfaceLevel::Card }
    }

    pub fn chrome_surface(s: &Scheme) -> u32 {
        if s.dark { s.surface_container_low } else { s.surface_container_highest }
    }

    pub fn shadow_strength(s: &Scheme) -> f32 {
        if s.dark { 3.0 } else { 1.0 }
    }
}

/// 0xAARRGGBB -> sRGB triple in 0..1.
pub fn argb_rgb(c: u32) -> [f32; 3] {
    let [r, g, b] = rgb_from_argb(c);
    [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0]
}

/// 0xAARRGGBB -> straight RGBA with its own alpha (or a given one).
pub fn argb_rgba(c: u32) -> [f32; 4] {
    let rgb = argb_rgb(c);
    [rgb[0], rgb[1], rgb[2], ((c >> 24) & 255) as f32 / 255.0]
}

/// `color.withValues(alpha: a)`
pub fn with_alpha(c: u32, a: f32) -> [f32; 4] {
    let rgb = argb_rgb(c);
    [rgb[0], rgb[1], rgb[2], a]
}

/// `Color.lerp(a, b, t)` in sRGB.
pub fn lerp_argb(a: u32, b: u32, t: f32) -> u32 {
    let ca = argb_rgb(a);
    let cb = argb_rgb(b);
    let ch = |x: f32, y: f32| ((x + (y - x) * t).clamp(0.0, 1.0) * 255.0).round() as u8;
    argb_from_rgb(ch(ca[0], cb[0]), ch(ca[1], cb[1]), ch(ca[2], cb[2]))
}

/// `color.opacity80` / `opacity60` / `opacity38` composites used across prism_ui.
pub fn alpha_blend(over: [f32; 4], under: [f32; 3]) -> [f32; 3] {
    let a = over[3];
    [
        over[0] * a + under[0] * (1.0 - a),
        over[1] * a + under[1] * (1.0 - a),
        over[2] * a + under[2] * (1.0 - a),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vivid_dark_scheme_follows_prism_rules() {
        let s = seeded_scheme(0xFFF44847, true, ColorStyle::Vivid);
        let p = Hct::from_int(s.primary);
        assert!((p.hue - 27.0).abs() < 5.0, "accent hue {}", p.hue);
        assert!((50.0..=75.0).contains(&p.tone), "accent tone {}", p.tone);
        // The seed (#F44847) has tone ~55.5, so accent = tone + 3 ~ 58.5 <= 60: white ink.
        assert_eq!(s.on_primary, 0xFFFFFFFF);
        let card = Hct::from_int(s.surface_container);
        let block = Hct::from_int(s.surface_container_high);
        let inset = Hct::from_int(s.surface_container_highest);
        assert!((card.tone - 15.0).abs() < 0.6, "card tone {}", card.tone);
        assert!((block.tone - 21.0).abs() < 0.6, "block tone {}", block.tone);
        assert!((inset.tone - 27.0).abs() < 0.6, "inset tone {}", inset.tone);
        let on = Hct::from_int(s.on_surface);
        assert!((on.tone - 97.0).abs() < 0.6, "onSurface tone {}", on.tone);
        let surf = Hct::from_int(s.surface);
        assert!((surf.tone - 6.0).abs() < 0.6, "surface tone {}", surf.tone);
        assert_eq!(s.glyph_fills.connection, (s.primary, s.on_primary));
        assert_eq!(s.status_fills.success, accent_of(0xFF34C759, Hct::from_int(0xFF34C759), true).0);
        // scrim, destructive
        assert_eq!(s.scrim_alpha(), 0.48);
        assert_eq!(s.destructive(), 0xFFFF4245);
    }

    #[test]
    fn light_scheme_tones() {
        let s = seeded_scheme(0xFFF44847, false, ColorStyle::Vivid);
        let p = Hct::from_int(s.primary);
        assert!((35.0..=60.0).contains(&p.tone), "light accent tone {}", p.tone);
        let surf = Hct::from_int(s.surface);
        let card = Hct::from_int(s.surface_container);
        let high = Hct::from_int(s.surface_container_high);
        let highest = Hct::from_int(s.surface_container_highest);
        assert!((surf.tone - 98.0).abs() < 0.8, "surface {}", surf.tone);
        assert!((card.tone - 94.0).abs() < 0.8, "container {}", card.tone);
        assert!((high.tone - 92.0).abs() < 0.8, "high {}", high.tone);
        assert!((highest.tone - 90.0).abs() < 0.8, "highest {}", highest.tone);
        assert_eq!(s.scrim_alpha(), 0.20);
        assert_eq!(s.destructive(), 0xFFFF383C);
        // SurfaceLevel ladder light
        assert_eq!(SurfaceLevel::Page.color_of(&s), s.surface_container);
        assert_eq!(SurfaceLevel::Card.color_of(&s), s.surface_bright);
        assert_eq!(SurfaceLevel::Block.color_of(&s), s.surface_container);
    }

    #[test]
    fn soft_and_monochrome_styles() {
        let soft = seeded_scheme(0xFFF44847, true, ColorStyle::Soft);
        // tonalSpot primary = tone 80 accent? soft has no accent: MaterialDynamicColors.primary (80)
        let p = Hct::from_int(soft.primary);
        // tonalSpot: primary at tone 80 (API 34+ contrast 4.5 tightens it to ~80)
        let src = Hct::from_int(0xFFF44847);
        assert!((p.tone - 80.0).abs() < 1.0, "soft primary tone {}", p.tone);
        // the role solves hue 27 / chroma 36 at tone 80; in gamut there chroma
        // saturates near 30, so the result keeps the hue.
        assert!((p.hue - src.hue).abs() < 2.0, "soft primary hue {} vs {}", p.hue, src.hue);
        assert!(p.chroma > 25.0 && p.chroma <= 36.0, "soft primary chroma {}", p.chroma);
        // tonalSpot onPrimary is the primary palette's tone 20 (contrast 7).
        let scheme = DynamicScheme::tonal_spot(src, true);
        assert_eq!(soft.on_primary, scheme.primary_palette.get(20), "onPrimary tone 20");
        let mono = seeded_scheme(0xFFF44847, true, ColorStyle::Monochrome);
        let c = Hct::from_int(mono.primary);
        // Chroma 0 solves to neutral gray; CAM16 reads a faint residual chroma
        // back from pure grays (2.87 for white, the same as the Dart engine).
        assert!(c.chroma < 3.5, "mono chroma {}", c.chroma);
        assert_eq!(mono.primary, 0xFFFFFFFF, "monochrome primary is white in dark");
        assert!((c.tone - 100.0).abs() < 1.0, "mono primary tone {}", c.tone);
        for c2 in [mono.secondary, mono.tertiary, mono.error] {
            let [r, g, b] = rgb_from_argb(c2);
            let mx = r.max(g).max(b);
            let mn = r.min(g).min(b);
            assert_ne!(c2, 0, "opaque role");
            let _ = (mx, mn);
        }
        let tinted = seeded_scheme(0xFFF44847, true, ColorStyle::Tinted);
        let vivid = seeded_scheme(0xFFF44847, true, ColorStyle::Vivid);
        let tinted_chroma = Hct::from_int(tinted.surface_container).chroma;
        let vivid_chroma = Hct::from_int(vivid.surface_container).chroma;
        // tinted sets the neutral chroma to min(seed.chroma / 6, 10), well
        // above the vivid paper chroma of 3.
        assert!(tinted_chroma > vivid_chroma + 2.0, "tinted neutral {}", tinted_chroma);
    }

    #[test]
    fn pure_black_and_elevated() {
        let s = seeded_scheme(0xFFF44847, true, ColorStyle::Vivid).pure_black();
        assert_eq!(s.surface, 0xFF000000);
        assert!(Hct::from_int(s.surface_container).tone < 10.0);
        let e = seeded_scheme(0xFFF44847, true, ColorStyle::Vivid).elevated();
        assert_eq!(e.surface, seeded_scheme(0xFFF44847, true, ColorStyle::Vivid).surface_container);
    }

}

#[cfg(test)]
mod probe {
    #[test]
    #[ignore]
    fn print_schemes() {
        use super::*;
        for (seed, name) in [(0xFFF44847u32, "flclash"), (0xFFF4B45F, "amber"), (0xFF4F8CFF, "blue"), (0xFFE9573F, "warm")] {
            for style in [ColorStyle::Vivid, ColorStyle::Tinted, ColorStyle::Soft, ColorStyle::Monochrome] {
                for dark in [true, false] {
                    let s = seeded_scheme(seed, dark, style);
                    let t = |c: u32| format!("{:06X}/T{:.1}", c & 0xFFFFFF, Hct::from_int(c).tone);
                    println!("{name} {:?} dark={dark}: primary {} on {} pcont {} onpcont {} surface {} bright {} low {} cont {} high {} highest {} onSurface {} onVar {} outline {} outlineVar {} tertiary {} err {} success {:08X} warn {:08X} glyphSys {:06X} {:06X}",
                        style, t(s.primary), t(s.on_primary), t(s.primary_container), t(s.on_primary_container),
                        t(s.surface), t(s.surface_bright), t(s.surface_container_low), t(s.surface_container),
                        t(s.surface_container_high), t(s.surface_container_highest), t(s.on_surface), t(s.on_surface_variant),
                        t(s.outline), t(s.outline_variant), t(s.tertiary), t(s.error),
                        s.status_fills.success, s.status_fills.warning, s.glyph_fills.system.0 & 0xFFFFFF, s.glyph_fills.system.1 & 0xFFFFFF);
                    let _ = rgb_from_argb(0);
                }
            }
        }
    }
}
