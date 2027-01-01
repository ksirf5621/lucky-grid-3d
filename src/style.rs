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
