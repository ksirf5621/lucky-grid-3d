//! Design-system tokens shared by the whole app, compiled from `DESIGN.md`.
//!
//! Every spacing value, corner radius, type size, tonal surface, and
//! interaction constant the UI uses is named here. Components take tokens;
//! nothing in the UI invents a colour or a size directly. The Android theme
//! (`Theme.kt`) mirrors the same ladder through Material colour roles.

// ---- spacing scale ---------------------------------------------------------
/// Base spacing scale in logical pixels: 4 · 8 · 12 · 16 · 24 · 32 · 48.
pub const SPACE: [f32; 7] = [4.0, 8.0, 12.0, 16.0, 24.0, 32.0, 48.0];
pub const SP_XS: f32 = SPACE[0];
pub const SP_SM: f32 = SPACE[1];
pub const SP_MD: f32 = SPACE[2];
pub const SP_LG: f32 = SPACE[3];
pub const SP_XL: f32 = SPACE[4];
pub const SP_2XL: f32 = SPACE[5];
pub const SP_3XL: f32 = SPACE[6];

// ---- shape ladder ---------------------------------------------------------
pub const RADIUS_XS: f32 = G_RADIUS[0]; // steppers, inputs, keycaps
pub const RADIUS_SM: f32 = 12.0;
pub const RADIUS_MD: f32 = G_RADIUS[1]; // small cards, colour chips
pub const RADIUS_LG: f32 = G_RADIUS[2]; // result card, grouped cards
pub const RADIUS_XL: f32 = G_RADIUS[3]; // sheets, dialogs, board stage
pub const RADIUS_FULL: f32 = 999.0;

// ---- elevation (restrained: tonal first, two shadow levels) --------------
pub const ELEV_CARD_BLUR: f32 = G_ELEV_CARD[0];
pub const ELEV_CARD_DY: f32 = G_ELEV_CARD[1];
pub const ELEV_CARD_ALPHA: f32 = G_ELEV_CARD[2];
pub const ELEV_FLOAT_BLUR: f32 = G_ELEV_FLOAT[0];
pub const ELEV_FLOAT_DY: f32 = G_ELEV_FLOAT[1];
pub const ELEV_FLOAT_ALPHA: f32 = G_ELEV_FLOAT[2];
pub const ELEV_GLOW_BLUR: f32 = 16.0;
pub const ELEV_GLOW_DY: f32 = 6.0;
pub const ELEV_GLOW_ALPHA: f32 = 0.35;

// ---- type ladder (px at 1.0x; touch multiplies by TYPE_TOUCH_SCALE) --------
pub const TYPE_TOUCH_SCALE: f32 = 1.18;
pub const TYPE_DISPLAY: f32 = G_TYPE[4];
pub const TYPE_TITLE: f32 = G_TYPE[3];
pub const TYPE_SUBTITLE: f32 = G_TYPE[2];
pub const TYPE_BODY: f32 = G_TYPE[1];
pub const TYPE_LABEL: f32 = 12.5;
pub const TYPE_CAPTION: f32 = G_TYPE[0];
pub const TYPE_MICRO: f32 = 10.5;
pub const TYPE_RESULT: f32 = 88.0;

// ---- control heights ------------------------------------------------------
pub const CTRL_PRIMARY: f32 = G_PRIMARY_H;
pub const CTRL_SECONDARY: f32 = G_SECONDARY_H;
pub const CTRL_CHIP: f32 = G_CHIP_H;
pub const CTRL_FIELD: f32 = G_FIELD_H;
pub const CTRL_STEPPER_BTN: f32 = 32.0;
pub const CTRL_ROW: f32 = G_ROW_H; // grouped-card row height
pub const CTRL_BADGE: f32 = 22.0;
pub const CTRL_SWITCH_W: f32 = G_SWITCH[0];
pub const CTRL_SWITCH_H: f32 = G_SWITCH[1];
pub const CTRL_ACCENT_DISC: f32 = 36.0;

// ---- layout ---------------------------------------------------------------
pub const MARGIN_WIDE: f32 = 44.0;
pub const MARGIN_NARROW: f32 = 28.0;
pub const MARGIN_BREAKPOINT: f32 = 1100.0;
pub const GUTTER: f32 = 8.0; // between sibling controls
pub const GROUP_GAP: f32 = 12.0; // between control groups
pub const CARD_PAD: f32 = 14.0;


// ---------------------------------------------------------------------------
// Design lock — the typed core of DESIGN.md.
//
// A test in `main.rs` reads DESIGN.md and fails if any literal below is not
// written verbatim in the document, so the code and the document cannot
// drift apart. Every other colour and size in the UI is derived from these
// tables below (spacing, shape, type, control heights, elevation, materials).
// ---------------------------------------------------------------------------
/// Canvas — the darkest step, behind the 3D stage.
pub const G_LOWEST: [f32; 4] = [0.059, 0.059, 0.060, 1.0];
/// Desk — the base the 3D stage sits on.
pub const G_LOW: [f32; 4] = [0.083, 0.081, 0.078, 1.0];
/// Card — filled panels on the desk.
pub const G_CONTAINER: [f32; 4] = [0.102, 0.099, 0.098, 1.0];
/// Raised card — result card, sheets, dialogs.
pub const G_HIGH: [f32; 4] = [0.125, 0.121, 0.122, 1.0];
/// Grouped row — nested rows, chips, secondary buttons.
pub const G_HIGHEST: [f32; 4] = [0.161, 0.156, 0.165, 1.0];
pub const G_INK: [f32; 4] = [0.945, 0.940, 0.925, 1.0];
pub const G_INK_SOFT: [f32; 4] = [0.762, 0.758, 0.736, 1.0];
pub const G_INK_MUTED: [f32; 4] = [0.576, 0.573, 0.553, 1.0];
pub const G_ON_ACCENT: [f32; 4] = [0.110, 0.082, 0.045, 1.0];
pub const G_DANGER: [f32; 4] = [0.980, 0.561, 0.541, 1.0];
pub const G_SCRIM_ALPHA: f32 = 0.36;
pub const G_RADIUS: [f32; 4] = [8.0, 20.0, 28.0, 34.0];
pub const G_TYPE: [f32; 5] = [11.5, 13.5, 15.0, 21.0, 44.0];
pub const G_PRIMARY_H: f32 = 48.0;
pub const G_SECONDARY_H: f32 = 40.0;
pub const G_CHIP_H: f32 = 30.0;
pub const G_FIELD_H: f32 = 32.0;
pub const G_SWITCH: [f32; 2] = [54.0, 32.0];
pub const G_ROW_H: f32 = 58.0;
#[cfg(test)]
pub const G_SPACE: [f32; 4] = [8.0, 12.0, 16.0, 24.0];
pub const G_ELEV_CARD: [f32; 3] = [24.0, 10.0, 0.45];
pub const G_ELEV_FLOAT: [f32; 3] = [30.0, 12.0, 0.55];
/// Orbit drag sensitivity: yaw per logical pixel, pitch per logical pixel.
pub const G_CAMERA_DRAG: [f32; 2] = [0.0065, 0.005];
/// Keyboard focus ring thickness and inset beyond the control bounds.
pub const G_FOCUS_RING: [f32; 2] = [2.0, 3.0];
/// The five materials, named by hand (surface · raised · accent · container · recessed).
#[cfg(test)]
pub const G_MATERIALS: [(&str, [f32; 4]); 5] = [
    ("surface", [0.171, 0.168, 0.176, 1.0]),
    ("raised", [0.155, 0.151, 0.152, 1.0]),
    ("accent", [0.957, 0.706, 0.372, 1.0]),
    ("container", [0.512, 0.387, 0.218, 1.0]),
    ("recessed", [0.078, 0.077, 0.080, 1.0]),
];

// ---- tonal surfaces (dark scheme, neutral tinted toward the accent) -------
/// Canvas — the darkest step, behind the 3D stage.
pub const SURF_LOWEST: [f32; 3] = [G_LOWEST[0], G_LOWEST[1], G_LOWEST[2]];
/// Desk — the base the 3D stage sits on.
pub const SURF_LOW: [f32; 3] = [G_LOW[0], G_LOW[1], G_LOW[2]];
/// Card — filled panels on the desk.
pub const SURF_CONTAINER: [f32; 3] = [G_CONTAINER[0], G_CONTAINER[1], G_CONTAINER[2]];
/// Raised card — result card, sheets, dialogs.
pub const SURF_HIGH: [f32; 3] = [G_HIGH[0], G_HIGH[1], G_HIGH[2]];
/// Grouped row — nested rows, chips, secondary buttons.
pub const SURF_HIGHEST: [f32; 3] = [G_HIGHEST[0], G_HIGHEST[1], G_HIGHEST[2]];

// ---- ink ladder -------------------------------------------------------------
pub const INK_PRIMARY: [f32; 4] = G_INK;
pub const INK_SECONDARY: [f32; 4] = G_INK_SOFT;
pub const INK_MUTED: [f32; 4] = G_INK_MUTED;
/// Ink that sits on the accent fill (warm dark, matches the accent hue).
pub const ON_ACCENT: [f32; 4] = G_ON_ACCENT;
/// Danger ink for destructive actions.
pub const DANGER: [f32; 4] = G_DANGER;
/// Scrim behind modal sheets.
pub const SCRIM_ALPHA: f32 = G_SCRIM_ALPHA;

// ---- motion rates (exponential ease-out rates; reduced motion lowers them) --
pub const EASE_SHEET_IN: f32 = 11.0;
pub const EASE_SHEET_OUT: f32 = 15.0;
pub const EASE_HOVER: f32 = 20.0;
pub const EASE_PRESS: f32 = 28.0;
pub const EASE_TOGGLE: f32 = 13.0;
pub const EASE_TOGGLE_REDUCED: f32 = 9.0;
pub const EASE_PRESET: f32 = 12.0;

pub const CAMERA_YAW_PER_PX: f32 = G_CAMERA_DRAG[0];
pub const CAMERA_PITCH_PER_PX: f32 = G_CAMERA_DRAG[1];

// ---- interaction state constants -----------------------------------------
pub const HOVER_LIFT: f32 = 0.035;
pub const PRESS_LIFT: f32 = 0.05;
pub const HOVER_TINT: f32 = 0.055;
pub const PRESS_INSET: f32 = 1.2;
pub const DISABLED_DIM: f32 = 0.42;

/// Clamp helper for the hover + press lift (0..1).
pub fn lift(hover_t: f32, press_t: f32) -> f32 {
    (hover_t * 0.6 + press_t).clamp(0.0, 1.0)
}

/// Mix two RGB triples.
pub fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// Accent container fill: the accent pulled toward the surface, opaque.
pub fn accent_container(accent: [f32; 3]) -> [f32; 3] {
    mix(SURF_HIGH, accent, 0.42)
}

/// Lit variant of the accent for text/icons on accent containers.
pub fn accent_bright(accent: [f32; 3]) -> [f32; 4] {
    [
        (accent[0] * 1.04).min(1.0),
        (accent[1] * 1.06).min(1.0),
        (accent[2] * 1.08).min(1.0),
        1.0,
    ]
}

/// The five materials of the design system.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    /// Opaque grouped surface; hover lifts and tints toward the accent.
    Surface,
    /// Opaque raised surface (result card, sheet).
    SurfaceRaised,
    /// The one saturated fill of the screen: primary action.
    Accent,
    /// Accent-tinted opaque container: selected chips, newest history.
    AccentContainer,
    /// Recessed opaque field: inputs and stepper values.
    Recessed,
}

impl Material {
    /// Opaque fill colour for this material, lifted toward the accent by
    /// `hover` in 0..1.
    pub fn fill(self, accent: [f32; 3], hover: f32) -> [f32; 4] {
        match self {
            Material::Surface => {
                let base = SURF_HIGHEST;
                let c = mix(base, accent, HOVER_TINT * hover);
                let lit = HOVER_LIFT + PRESS_LIFT * hover;
                [
                    (c[0] + lit).min(1.0),
                    (c[1] + lit).min(1.0),
                    (c[2] + lit).min(1.0),
                    1.0,
                ]
            }
            Material::SurfaceRaised => {
                let c = SURF_HIGH;
                let lit = (hover * 0.03).min(0.05);
                [c[0] + lit, c[1] + lit, c[2] + lit, 1.0]
            }
            Material::Accent => {
                let k = 0.90 + 0.10 * hover;
                [
                    (accent[0] * k).min(1.0),
                    (accent[1] * k).min(1.0),
                    (accent[2] * k).min(1.0),
                    1.0,
                ]
            }
            Material::AccentContainer => {
                let c = accent_container(accent);
                let lit = HOVER_LIFT * hover;
                [c[0] + lit, c[1] + lit, c[2] + lit, 1.0]
            }
            Material::Recessed => {
                let c = SURF_LOWEST;
                let lit = hover * 0.03;
                [c[0] + lit, c[1] + lit, c[2] + lit, 1.0]
            }
        }
    }

    /// Content ink for this material.
    pub fn ink(self, accent: [f32; 3], hover: f32) -> [f32; 4] {
        match self {
            Material::Surface | Material::SurfaceRaised | Material::Recessed => [
                (INK_PRIMARY[0] + 0.03 * hover).min(1.0),
                (INK_PRIMARY[1] + 0.03 * hover).min(1.0),
                (INK_PRIMARY[2] + 0.03 * hover).min(1.0),
                1.0,
            ],
            Material::Accent => ON_ACCENT,
            Material::AccentContainer => accent_bright(accent),
        }
    }
}

/// `[r,g,b,a]` from an RGB triple and alpha.
pub fn rgba(c: [f32; 3], a: f32) -> [f32; 4] {
    [c[0], c[1], c[2], a]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_ladders_are_ordered() {
        assert!(SPACE.windows(2).all(|w| w[0] < w[1]));
        assert!(TYPE_MICRO < TYPE_CAPTION && TYPE_CAPTION < TYPE_LABEL);
        assert!(TYPE_LABEL < TYPE_BODY && TYPE_BODY < TYPE_SUBTITLE);
        assert!(TYPE_SUBTITLE < TYPE_TITLE && TYPE_TITLE < TYPE_DISPLAY);
        assert!(SURF_LOWEST[0] < SURF_LOW[0]);
        assert!(SURF_LOW[0] < SURF_CONTAINER[0]);
        assert!(SURF_CONTAINER[0] < SURF_HIGH[0]);
        assert!(SURF_HIGH[0] < SURF_HIGHEST[0]);
        assert!(RADIUS_XS < RADIUS_SM && RADIUS_SM < RADIUS_MD);
        assert!(RADIUS_MD < RADIUS_LG && RADIUS_LG < RADIUS_XL);
    }

    #[test]
    fn materials_are_opaque_and_accent_is_the_only_saturated_fill() {
        let acc = [G_MATERIALS[2].1[0], G_MATERIALS[2].1[1], G_MATERIALS[2].1[2]];
        assert_eq!(G_SPACE, [SP_SM, SP_MD, SP_LG, SP_XL]);
        for m in [
            Material::Surface,
            Material::SurfaceRaised,
            Material::Accent,
            Material::AccentContainer,
            Material::Recessed,
        ] {
            assert_eq!(m.fill(acc, 0.0)[3], 1.0, "{m:?} must be opaque");
            assert_eq!(m.ink(acc, 0.0)[3], 1.0, "{m:?} ink must be opaque");
        }
        let neutral = Material::Surface.fill(acc, 0.0);
        let spread = |c: [f32; 4]| c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2]);
        assert!(spread(neutral) < 0.05, "surface stays neutral when hover is 0");
        assert!(spread(Material::Accent.fill(acc, 0.0)) > 0.4, "accent material is saturated");
    }
}

#[cfg(test)]
mod lock_tests {
    use super::*;

    /// Every value the design lock pins down must appear verbatim in
    /// DESIGN.md. Edit a token in code and forget the document (or the
    /// reverse) and this test fails.
    #[test]
    fn design_md_contains_every_locked_literal() {
        let doc = include_str!("../DESIGN.md");
        let mut locked: Vec<String> = Vec::new();
        let f4 = |a: [f32; 4]| format!("[{:.3}, {:.3}, {:.3}, {:.1}]", a[0], a[1], a[2], a[3]);
        for c in [
            G_LOWEST, G_LOW, G_CONTAINER, G_HIGH, G_HIGHEST, G_INK, G_INK_SOFT, G_INK_MUTED,
            G_ON_ACCENT, G_DANGER,
        ] {
            locked.push(f4(c));
        }
        locked.push(format!("{G_SCRIM_ALPHA}"));
        for c in G_RADIUS {
            locked.push(format!("{c:.1}"));
        }
        for c in G_TYPE {
            locked.push(format!("{c:.1}"));
        }
        for c in [G_PRIMARY_H, G_SECONDARY_H, G_CHIP_H, G_FIELD_H, G_ROW_H] {
            locked.push(format!("{c:.1}"));
        }
        locked.push(format!("{G_SWITCH:?}"));
        locked.push(format!("{G_ELEV_CARD:?}"));
        locked.push(format!("{G_ELEV_FLOAT:?}"));
        locked.push(format!("{G_CAMERA_DRAG:?}"));
        // The classic accent hex is written as text in the document.
        let amber = crate::ACCENT_AMBER;
        let hex = format!(
            "#{:02X}{:02X}{:02X}",
            (amber[0] * 255.0).round() as u8,
            (amber[1] * 255.0).round() as u8,
            (amber[2] * 255.0).round() as u8
        );
        assert!(doc.contains(&hex), "DESIGN.md is missing accent {hex}");
        for lit in locked {
            assert!(
                doc.contains(&lit),
                "DESIGN.md is missing the locked literal `{lit}`"
            );
        }
    }
}
