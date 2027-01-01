//! Colour and layout pure helpers shared by the board HUD and the wheel.

/// 0xRRGGBB → sRGB triple in 0..1.
pub fn rgb_hex3(hex: u32) -> [f32; 3] {
    [
        ((hex >> 16) & 0xff) as f32 / 255.0,
        ((hex >> 8) & 0xff) as f32 / 255.0,
        (hex & 0xff) as f32 / 255.0,
    ]
}

/// `#RRGGBB` → sRGB triple.
pub fn hex(s: &str) -> [f32; 3] {
    let t = s.trim_start_matches('#');
    let v = u32::from_str_radix(t, 16).unwrap_or(0);
    rgb_hex3(v)
}

pub fn rgb_hex(c: u32) -> [f32; 3] {
    rgb_hex3(c & 0x00ff_ffff)
}

/// Smoothstep on 0..1.
pub fn smooth01(x: f32) -> f32 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Stable pseudo random 0..1 from a float seed.
pub fn hash01(x: f32) -> f32 {
    let s = (x * 127.1 + 311.7).sin() * 43758.5453;
    s - s.floor()
}

/// Luminance (Rec. 601) of an sRGB colour.
#[allow(dead_code)]
pub fn luminance(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// The dark on-accent ink used on the wheel's sectors.
pub const SECTOR_INK: [f32; 3] = [0.110, 0.082, 0.045];

/// Ink for text printed on a coloured sector: the warm on-accent ink while it
/// keeps a readable contrast (>= 3:1) against the sector; the ink (or white)
/// is then blended toward whichever of white / near-black reads best but
/// always stays on the dark side so the label never turns into glare.
#[allow(dead_code)]
pub fn balance_ink(bg: [f32; 3]) -> [f32; 3] {
    let dark = SECTOR_INK;
    let light = [0.98, 0.97, 0.94];
    let cd = contrast(bg, dark);
    let cl = contrast(bg, light);
    if cd >= 3.2 {
        dark
    } else if cl >= 3.2 {
        // a light sector (e.g. the pale amber): a darker neutral ink reads
        [0.16, 0.14, 0.10]
    } else {
        // mid-tone sector: pick the stronger of the two
        if cd >= cl { dark } else { light }
    }
}

/// WCAG contrast ratio between two sRGB colours (1..21).
#[allow(dead_code)]
pub fn contrast(a: [f32; 3], b: [f32; 3]) -> f32 {
    fn lin(c: f32) -> f32 {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }
    let l = |c: [f32; 3]| 0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2]);
    let (la, lb) = (l(a), l(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_parsing_and_contrast() {
        assert_eq!(hex("#ff8000"), [1.0, 128.0 / 255.0, 0.0]);
        assert!((contrast([1.0, 1.0, 1.0], [0.0, 0.0, 0.0]) - 21.0).abs() < 0.01);
        assert!((contrast([0.5, 0.5, 0.5], [0.5, 0.5, 0.5]) - 1.0).abs() < 1e-4);
        assert!(smooth01(-1.0) == 0.0 && (smooth01(1.0) - 1.0).abs() < 1e-6);
    }
}

use crate::design::mix as d_mix;

/// FlClash-style dual theme support (方案 A). The full light-mode tonal
/// ladder lives here so the dark tokens in `design.rs` stay untouched (they
/// are design-locked to DESIGN.md). A theme is either dark or light; the
/// desktop starts dark and the light theme is opt-in via the prefs sheet or
/// `theme_mode = light`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    pub light: bool,
}

impl Theme {
    pub const DARK: Theme = Theme { light: false };
    pub const LIGHT: Theme = Theme { light: true };

    pub fn pick(self, dark: [f32; 4], light: [f32; 4]) -> [f32; 4] {
        if self.light { light } else { dark }
    }

    // ---- surfaces, from lowest (canvas) to highest (grouped rows) ----------
    /// Canvas behind the 3D stage: dark = lowest, light = the warm white base.
    #[allow(dead_code)]
    pub fn surface_lowest(self) -> [f32; 3] {
        self.pick(crate::design::SURF_LOWEST.to4(), Light::SURFACE_LOWEST.to4())[..3]
            .try_into()
            .unwrap()
    }
    #[allow(dead_code)]
    pub fn surface_low(self) -> [f32; 3] {
        self.pick(crate::design::SURF_LOW.to4(), Light::SURFACE_LOW.to4())[..3]
            .try_into()
            .unwrap()
    }
    pub fn surface_container(self) -> [f32; 3] {
        self.pick(crate::design::SURF_CONTAINER.to4(), Light::SURFACE_CONTAINER.to4())[..3]
            .try_into()
            .unwrap()
    }
    pub fn surface_high(self) -> [f32; 3] {
        self.pick(crate::design::SURF_HIGH.to4(), Light::SURFACE_HIGH.to4())[..3]
            .try_into()
            .unwrap()
    }
    pub fn surface_highest(self) -> [f32; 3] {
        self.pick(crate::design::SURF_HIGHEST.to4(), Light::SURFACE_HIGHEST.to4())[..3]
            .try_into()
            .unwrap()
    }

    // ---- ink ladder ---------------------------------------------------------
    pub fn ink_primary(self) -> [f32; 4] {
        self.pick(crate::design::INK_PRIMARY, Light::INK_PRIMARY)
    }
    pub fn ink_secondary(self) -> [f32; 4] {
        self.pick(crate::design::INK_SECONDARY, Light::INK_SECONDARY)
    }
    pub fn ink_muted(self) -> [f32; 4] {
        self.pick(crate::design::INK_MUTED, Light::INK_MUTED)
    }
    pub fn danger(self) -> [f32; 4] {
        self.pick(crate::design::DANGER, Light::DANGER)
    }
    pub fn on_accent(self) -> [f32; 4] {
        self.pick(crate::design::ON_ACCENT, Light::ON_ACCENT)
    }

    // ---- glass (translucent cards) ------------------------------------------
    /// Card fill: dark raised service at ~0.80 alpha, light white card at ~0.86.
    pub fn glass_card(self) -> [f32; 4] {
        if self.light {
            [0.984, 0.980, 0.969, 0.86]
        } else {
            let c = crate::design::SURF_HIGH;
            [c[0], c[1], c[2], 0.80]
        }
    }
    /// Raised chip / icon-container fill that floats above a glass card.
    pub fn glass_raised(self) -> [f32; 4] {
        if self.light {
            [0.957, 0.949, 0.937, 0.92]
        } else {
            let c = crate::design::SURF_HIGHEST;
            [c[0], c[1], c[2], 0.88]
        }
    }
    /// Sheet fill behind dialogs and bottom panels.
    pub fn glass_sheet(self) -> [f32; 4] {
        if self.light {
            [0.988, 0.984, 0.975, 0.95]
        } else {
            let c = crate::design::SURF_HIGH;
            [c[0], c[1], c[2], 0.92]
        }
    }
    /// 1 px hairline around a glass surface.
    pub fn glass_border(self) -> [f32; 4] {
        if self.light {
            [0.72, 0.71, 0.69, 0.5]
        } else {
            [1.0, 1.0, 1.0, 0.10]
        }
    }
    /// Grouped-list divider.
    pub fn divider(self) -> [f32; 4] {
        if self.light {
            [0.11, 0.10, 0.10, 0.10]
        } else {
            [1.0, 1.0, 1.0, 0.08]
        }
    }
    /// Segmented-control track fill.
    #[allow(dead_code)]
    pub fn segment_track(self) -> [f32; 4] {
        if self.light {
            [0.925, 0.91, 0.90, 1.0]
        } else {
            let c = crate::design::SURF_LOWEST;
            [c[0], c[1], c[2], 1.0]
        }
    }
    /// Accent container on either theme (light: pale tint of the accent).
    pub fn accent_container(self, accent: [f32; 3]) -> [f32; 3] {
        if self.light {
            d_mix(accent, [1.0, 0.99, 0.97], 0.82)
        } else {
            crate::design::accent_container(accent)
        }
    }
    /// Accent-bright ink on an accent container: darker in light mode.
    pub fn accent_bright(self, accent: [f32; 3]) -> [f32; 4] {
        if self.light {
            let d = d_mix(accent, [0.12, 0.10, 0.08], 0.55);
            [d[0], d[1], d[2], 1.0]
        } else {
            crate::design::accent_bright(accent)
        }
    }
    /// Theme mode (0 system / 1 dark / 2 light) -> resolved theme.
    pub fn from_mode(mode: u8, system_light: bool) -> Theme {
        match mode {
            1 => Theme::DARK,
            2 => Theme::LIGHT,
            _ => if system_light { Theme::LIGHT } else { Theme::DARK },
        }
    }
}

/// Light-theme tokens (warm white ladder; mirrors the Android LightSurface /
/// LightInk values in Theme.kt).
pub struct Light;
impl Light {
    #[allow(dead_code)]
    pub const SURFACE_LOWEST: [f32; 3] = [0.992, 0.973, 0.965];
    #[allow(dead_code)]
    pub const SURFACE_LOW: [f32; 3] = [0.973, 0.953, 0.945];
    pub const SURFACE_CONTAINER: [f32; 3] = [0.949, 0.929, 0.918];
    pub const SURFACE_HIGH: [f32; 3] = [0.925, 0.906, 0.894];
    pub const SURFACE_HIGHEST: [f32; 3] = [0.902, 0.882, 0.871];
    pub const INK_PRIMARY: [f32; 4] = [0.110, 0.106, 0.102, 1.0];
    pub const INK_SECONDARY: [f32; 4] = [0.290, 0.278, 0.267, 1.0];
    pub const INK_MUTED: [f32; 4] = [0.467, 0.451, 0.435, 1.0];
    pub const DANGER: [f32; 4] = [0.702, 0.149, 0.118, 1.0];
    /// Ink on the saturated accent capsule (amber / blue / etc. at light tone).
    pub const ON_ACCENT: [f32; 4] = [0.086, 0.055, 0.016, 1.0];
}

trait To4 {
    fn to4(self) -> [f32; 4];
}
impl To4 for [f32; 3] {
    fn to4(self) -> [f32; 4] {
        [self[0], self[1], self[2], 1.0]
    }
}
