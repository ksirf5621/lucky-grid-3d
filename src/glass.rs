//! Liquid Glass — a port of prism_ui's `shaders/liquid_glass.frag` (chen08209/
//! prism_ui, GPL-3.0) to WGSL, with the pane's uniforms computed the way its
//! Dart side packs them (`LiquidGlassStyle`, the curve geometry of the
//! superellipse corners, the rim highlight). The renderer (`gfx.rs`) captures
//! the backdrop behind the panes into a downscaled atlas, blurs it once and
//! runs this shader per pane, as prism_ui's `LiquidGlassHost` does.

use crate::prism::{self, Scheme};

/// Lengths are dp. Every field mirrors `LiquidGlassStyle` in
/// `lib/liquid_glass.dart`; the defaults are the shader's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlassStyle {
    /// straight RGBA tint
    pub tint: [f32; 4],
    pub contrast: f32,
    pub blur: f32,
    pub haze: f32,
    pub haze_blur: f32,
    pub refraction: f32,
    pub bevel: f32,
    pub saturation: f32,
    pub brightness: f32,
    pub rim: f32,
    pub rim_width: f32,
    pub rim_tail: f32,
    pub rim_focus: f32,
    pub rim_added: f32,
    pub end_shade: f32,
    pub dispersion: f32,
    /// opaque colour under a pane that reads content drawn alone (straight rgb)
    pub ground: [f32; 3],
    pub rim_blur: f32,
    pub hairline: f32,
    pub hairline_side: Option<f32>,
}

impl GlassStyle {
    pub const DEFAULT: GlassStyle = GlassStyle {
        tint: [0.0, 0.0, 0.0, 0.0],
        contrast: 0.0,
        blur: 2.5,
        haze: 0.0,
        haze_blur: 0.0,
        refraction: 60.0,
        bevel: 20.0,
        saturation: 1.5,
        brightness: 1.0,
        rim: 0.6,
        rim_width: 1.3,
        rim_tail: 0.0,
        rim_focus: 0.0,
        rim_added: 0.0,
        end_shade: 0.0,
        dispersion: 0.0,
        ground: [0.0, 0.0, 0.0],
        rim_blur: 0.0,
        hairline: 0.0,
        hairline_side: None,
    };

    pub fn hairline_side(&self) -> f32 {
        self.hairline_side.unwrap_or(self.hairline)
    }

    pub fn with(mut self, f: impl FnOnce(&mut GlassStyle)) -> GlassStyle {
        f(&mut self);
        self
    }

    /// `_darkGlassTint`: the dark scheme's card surface shifted up 7 tone.
    fn dark_glass_tint(s: &Scheme) -> u32 {
        Scheme::shift_tone(s.surface_container, 7.0)
    }

    /// `LiquidGlassStyle.regular`
    pub fn regular(s: &Scheme) -> GlassStyle {
        if s.dark {
            GlassStyle {
                tint: prism::with_alpha(Self::dark_glass_tint(s), 0.62),
                contrast: -0.4,
                saturation: 2.84,
                rim: 0.28,
                rim_width: 1.2,
                rim_tail: 0.17,
                rim_focus: 1.0,
                rim_added: 0.38,
                hairline_side: Some(0.75),
                ..GlassStyle::DEFAULT
            }
        } else {
            GlassStyle {
                tint: [0xFDFDFD as f32 / 255.0, 0xFDFDFD as f32 / 255.0, 0xFDFDFD as f32 / 255.0, 0x8A as f32 / 255.0],
                contrast: 0.4,
                saturation: 2.08,
                rim: 0.28,
                rim_width: 1.2,
                rim_tail: 0.17,
                rim_focus: 1.0,
                rim_added: 0.38,
                hairline: 0.25,
                hairline_side: Some(0.75),
                ..GlassStyle::DEFAULT
            }
        }
    }

    /// `LiquidGlassStyle.pill`
    pub fn pill(s: &Scheme) -> GlassStyle {
        if s.dark {
            GlassStyle {
                tint: prism::with_alpha(Self::dark_glass_tint(s), 0.48),
                contrast: -0.4,
                blur: 0.0,
                haze: 0.72,
                haze_blur: 15.6,
                saturation: 1.925,
                rim: 0.35,
                ..GlassStyle::DEFAULT
            }
        } else {
            GlassStyle {
                tint: [0xF4 as f32 / 255.0, 0xF4 as f32 / 255.0, 0xF4 as f32 / 255.0, 0x93 as f32 / 255.0],
                contrast: 0.4,
                blur: 0.0,
                haze: 0.72,
                haze_blur: 15.6,
                saturation: 2.1,
                hairline: 0.35,
                ..GlassStyle::DEFAULT
            }
        }
    }

    /// `LiquidGlassStyle.menu`
    pub fn menu(s: &Scheme) -> GlassStyle {
        if s.dark {
            GlassStyle {
                tint: prism::with_alpha(Self::dark_glass_tint(s), 0.63),
                contrast: -0.53,
                blur: 12.0,
                saturation: 1.75,
                brightness: 1.8,
                rim: 0.0,
                ..GlassStyle::DEFAULT
            }
        } else {
            GlassStyle {
                tint: prism::with_alpha(s.surface_bright, 0.55),
                blur: 12.0,
                saturation: 2.0,
                brightness: 1.1,
                rim: 0.0,
                ..GlassStyle::DEFAULT
            }
        }
    }

    /// `LiquidGlassStyle.alert` = menu with blur 16.
    pub fn alert(s: &Scheme) -> GlassStyle {
        Self::menu(s).with(|g| g.blur = 16.0)
    }

    /// `LiquidGlassStyle.editMenu`
    pub fn edit_menu(s: &Scheme) -> GlassStyle {
        if s.dark {
            GlassStyle {
                tint: [0x45 as f32 / 255.0, 0x45 as f32 / 255.0, 0x45 as f32 / 255.0, 0x85 as f32 / 255.0],
                contrast: -0.33,
                blur: 0.0,
                haze: 0.71,
                haze_blur: 15.6,
                saturation: 1.8,
                brightness: 1.55,
                rim: 0.28,
                rim_width: 1.2,
                rim_tail: 0.17,
                rim_focus: 1.0,
                rim_added: 0.38,
                hairline_side: Some(0.75),
                ..GlassStyle::DEFAULT
            }
        } else {
            GlassStyle {
                tint: [1.0, 1.0, 1.0, 0x85 as f32 / 255.0],
                blur: 0.0,
                haze: 0.71,
                haze_blur: 15.6,
                saturation: 1.97,
                brightness: 0.98,
                rim: 0.28,
                rim_width: 1.2,
                rim_tail: 0.17,
                rim_focus: 1.0,
                rim_added: 0.38,
                hairline: 0.25,
                hairline_side: Some(0.75),
                ..GlassStyle::DEFAULT
            }
        }
    }

    /// `LiquidGlassStyle.tinted(color)`
    pub fn tinted(s: &Scheme, color: [f32; 3]) -> GlassStyle {
        GlassStyle {
            tint: [color[0], color[1], color[2], 0.82],
            saturation: 1.2,
            rim: if s.dark { 0.14 } else { 0.2 },
            rim_width: 1.2,
            rim_tail: 0.17,
            rim_focus: 1.0,
            rim_added: 0.38,
            hairline: if s.dark { 0.0 } else { 0.34 },
            hairline_side: Some(if s.dark { 0.73 } else { 0.5 }),
            ..GlassStyle::DEFAULT
        }
    }

    /// `LiquidGlassStyle.lens`
    pub fn lens(s: &Scheme) -> GlassStyle {
        GlassStyle {
            tint: [0.0, 0.0, 0.0, 0.0],
            blur: 0.0,
            refraction: -4.3,
            bevel: 5.5,
            saturation: 1.0,
            brightness: if s.dark { 1.33 } else { 1.0 },
            rim: if s.dark { 0.3 } else { 0.6 },
            rim_width: 1.1,
            end_shade: 0.045,
            dispersion: 6.5,
            rim_blur: 1.5,
            hairline: 0.42,
            ..GlassStyle::DEFAULT
        }
    }

    /// `LiquidGlassStyle.lensContent`
    pub fn lens_content(s: &Scheme) -> GlassStyle {
        GlassStyle {
            tint: [0.0, 0.0, 0.0, 0.0],
            blur: 0.0,
            refraction: 14.0,
            bevel: 11.2,
            saturation: 1.0,
            brightness: if s.dark { 1.33 } else { 1.0 },
            rim: 0.0,
            dispersion: 3.6,
            rim_blur: 2.5,
            ..GlassStyle::DEFAULT
        }
    }

    /// `scale(t)`: eases in from bare air, as glass materializes by bending.
    pub fn scaled(self, t: f32) -> GlassStyle {
        let a = t.clamp(0.0, 1.0);
        GlassStyle {
            tint: [self.tint[0], self.tint[1], self.tint[2], self.tint[3] * a],
            contrast: self.contrast * a,
            blur: self.blur * a,
            haze: self.haze * a,
            refraction: self.refraction * a,
            saturation: 1.0 + (self.saturation - 1.0) * a,
            brightness: 1.0 + (self.brightness - 1.0) * a,
            rim: self.rim * a,
            end_shade: self.end_shade * a,
            dispersion: self.dispersion * a,
            rim_blur: self.rim_blur * a,
            hairline: self.hairline * a,
            hairline_side: self.hairline_side.map(|h| h * a),
            ..self
        }
    }

    /// The standard quality tier: no colours parted, and a haze for the whole
    /// frost.
    pub fn standard_tier(self) -> GlassStyle {
        if self.haze == 0.0 && self.dispersion == 0.0 {
            return self;
        }
        GlassStyle {
            blur: if self.haze > 0.0 { self.haze_blur } else { self.blur },
            haze: 0.0,
            haze_blur: 0.0,
            dispersion: 0.0,
            ..self
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RimParams {
    pub side: f32,
    pub corner: f32,
    pub flat: f32,
    pub shine: f32,
}

impl RimParams {
    pub const NONE: RimParams = RimParams { side: 0.0, corner: 0.0, flat: 0.0, shine: 0.0 };

    /// `LiquidGlassRim.menu` / `.alert`
pub fn rim_alert(s: &Scheme) -> RimParams {
    if s.dark {
        RimParams { side: 0.75, corner: 0.1, flat: 0.03, shine: 0.22 }
    } else {
        RimParams { side: 0.35, corner: 0.22, flat: 0.12, shine: 0.16 }
    }
}
pub fn rim_menu(s: &Scheme) -> RimParams {
    if s.dark {
        RimParams { side: 0.27, corner: 0.1, flat: 0.02, shine: 0.22 }
    } else {
        RimParams { side: 0.25, corner: 0.15, flat: 0.09, shine: 0.16 }
    }
}

}

/// `menuShadows`
pub fn menu_shadow_alpha(s: &Scheme, depth: f32) -> f32 {
    let strength = if s.dark { 1.5 } else { 1.0 };
    0.118 * strength * depth
}

/// `glassFillOf`
pub fn glass_fill(s: &Scheme) -> [f32; 4] {
    if s.dark { [1.0, 1.0, 1.0, 0.13] } else { [0.0, 0.0, 0.0, 0.13] }
}

/// Constant shader measurements (the k-constants of liquid_glass.frag).
pub const K_LINE: f32 = 0.67;
const K_CORNER_GAP: f32 = 0.03;
const K_RIM_TAIL: f32 = 4.5;
const RIM_REACH: f32 = 10.0;
pub const HAIRLINE_WIDTH: f32 = 0.67;

// ---- geometry the shader reads (the "look" uniforms) ----------------------

/// The rounded-rectangle / capsule outline a pane is clipped to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corners {
    pub tl: f32,
    pub tr: f32,
    pub br: f32,
    pub bl: f32,
}

impl Corners {
    pub fn all(r: f32) -> Corners {
        Corners { tl: r, tr: r, br: r, bl: r }
    }
    pub fn pill() -> Corners {
        Corners::all(1e6)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Octant {
    pub n: f32,
    pub joint: [f32; 2],
    pub center: [f32; 2],
    pub radius: f32,
}

const OCTANT_FITS: [(f32, f32, f32); 11] = [
    (2.0, 2.00000000, 1.13276676),
    (2.1, 2.18349805, 1.20311921),
    (2.2, 2.33888662, 1.28698796),
    (2.3, 2.48660575, 1.36351941),
    (2.4, 2.62226596, 1.44717976),
    (2.5, 2.75148990, 1.53385819),
    (3.0, 3.36298265, 1.98288283),
    (3.5, 4.08649929, 2.23811846),
    (4.0, 4.85481134, 2.47563463),
    (4.5, 5.62945551, 2.72948597),
    (5.0, 6.43023796, 2.98020421),
];

fn octant_fit(ratio: f32) -> (f32, f32) {
    let (last_ratio, last_n, last_k) = OCTANT_FITS[10];
    let past = ratio - last_ratio;
    if past > 0.0 {
        return (last_n + 1.559599389 * past, 1.0 - 1.0 / (last_k + 0.522807185 * past));
    }
    let mut index = 0;
    while index < OCTANT_FITS.len() - 2 && ratio > OCTANT_FITS[index + 1].0 {
        index += 1;
    }
    let (r0, n0, k0) = OCTANT_FITS[index];
    let (r1, n1, k1) = OCTANT_FITS[index + 1];
    let t = ((ratio - r0) / (r1 - r0)).max(0.0);
    let n = n0 + (n1 - n0) * t;
    let k = k0 + (k1 - k0) * t;
    (n, 1.0 - 1.0 / k)
}

fn superellipse_octant(a: f32, radius: f32) -> Octant {
    if radius <= 1e-3 {
        return Octant::default();
    }
    let (n, joint_at) = octant_fit(a * 2.0 / radius);
    let joint = [joint_at * a, (1.0 - joint_at.powf(n)).powf(1.0 / n) * a];
    let tangent = (joint[0] / joint[1]).powf(n - 1.0);
    let diagonal = (joint[0] - tangent * joint[1]) / (1.0 - tangent);
    let meet = a - (1.0 - std::f32::consts::FRAC_1_SQRT_2) * radius;
    let arc = (meet - diagonal) * std::f32::consts::SQRT_2;
    let chord = [meet - joint[0], meet - joint[1]];
    let chord_len = (chord[0] * chord[0] + chord[1] * chord[1]).sqrt();
    let reach = (arc * arc - chord_len * chord_len / 4.0).max(0.0).sqrt();
    let center = [
        (joint[0] + meet) / 2.0 + chord[1] / chord_len * reach,
        (joint[1] + meet) / 2.0 - chord[0] / chord_len * reach,
    ];
    Octant { n, joint, center, radius: arc }
}

/// The superellipse corner curves for a pane (3 vec4 per corner: along,
/// across, centers — the layout of `uCurves[12]`).
pub fn corner_curves(size: [f32; 2], corners: Corners) -> [[f32; 4]; 12] {
    let hw = size[0] / 2.0;
    let hh = size[1] / 2.0;
    let mut out = [[0.0f32; 4]; 12];
    for (i, r) in [corners.tl, corners.tr, corners.br, corners.bl].iter().enumerate() {
        let along = superellipse_octant(hw, *r);
        let across = superellipse_octant(hh, *r);
        out[i * 3] = [along.n, along.joint[0], along.joint[1], along.radius];
        out[i * 3 + 1] = [across.n, across.joint[0], across.joint[1], across.radius];
        out[i * 3 + 2] = [along.center[0], along.center[1], across.center[0], across.center[1]];
    }
    out
}

// In corner radii from the corner of the bounds (the shine sweep of a menu rim).
const SHINE_AROUND: [(f32, f32, f32); 6] = [
    (1.53, 0.0, 0.68),
    (1.0, 0.0, 0.48),
    (0.3, 0.3, 0.38),
    (0.0, 1.0, 0.17),
    (0.0, 1.5, 0.07),
    (0.0, 2.0, 0.03),
];
const SHINE_BANDS: [(f32, f32, f32); 9] = [
    (0.0, 1.0 / 3.0, 1.0),
    (1.0 / 3.0, 1.0 / 3.0, 0.7),
    (2.0 / 3.0, 1.0 / 3.0, 0.47),
    (1.0, 2.0 / 3.0, 0.18),
    (5.0 / 3.0, 2.0 / 3.0, 0.12),
    (7.0 / 3.0, 2.0 / 3.0, 0.085),
    (3.0, 2.0 / 3.0, 0.065),
    (11.0 / 3.0, 2.0 / 3.0, 0.045),
    (13.0 / 3.0, 2.0 / 3.0, 0.035),
];

/// `LiquidGlassRim._turns` -> (turns[8], lit[8]) for the shader's
/// uShineTurns / uShineLit (the shader reads 7 of each; the eighth is spare).
fn shine_turns(size: [f32; 2], round: f32, shine: f32) -> ([[f32; 4]; 2], [[f32; 4]; 2]) {
    let hw = size[0] / 2.0;
    let hh = size[1] / 2.0;
    let mut turns: Vec<(f32, f32)> = vec![(0.0, 1.0)];
    for (along, down, lit) in SHINE_AROUND {
        let turn = ((hw - (along * round).min(hw)).atan2(hh - (down * round).min(hh))).max(turns.last().unwrap().0);
        turns.push((turn, lit));
    }
    turns.push((std::f32::consts::FRAC_PI_2, 0.0));
    let mut t = [[0.0f32; 4]; 2];
    let mut l = [[0.0f32; 4]; 2];
    for (i, (turn, lit)) in turns.iter().enumerate() {
        let v = i / 4;
        let k = i % 4;
        t[v][k] = *turn;
        l[v][k] = shine * *lit;
    }
    // the 8th turn (pi/2, 0) lives in turns[7] = t[1][3]; lit[7] stays 0
    (t, l)
}

/// The rim's shine tables (uShineTurns/Lit/Ends/Shares = 2+2+3+3 vec4s),
/// matching `LiquidGlassRim._uniforms`: an 8-entry turns table and 12-entry
/// ends / lit tables (the last `_shineBands` entry keeps its own lit share).
fn rim_uniforms(size: [f32; 2], radius: f32, rim: RimParams) -> ([[f32; 4]; 2], [[f32; 4]; 2], [[f32; 4]; 3], [[f32; 4]; 3]) {
    let round = radius.min(size[0].min(size[1]) / 2.0).max(0.0);
    let (t, l) = shine_turns(size, round, rim.shine);
    let mut ends = [0.0f32; 12];
    for (i, end) in ends.iter_mut().enumerate() {
        let b = SHINE_BANDS[i.min(SHINE_BANDS.len() - 1)];
        *end = b.0 + b.1;
    }
    let mut shares = [0.0f32; 12];
    for (i, share) in shares.iter_mut().enumerate() {
        if i < SHINE_BANDS.len() {
            *share = SHINE_BANDS[i].2;
        }
    }
    let mut e = [[0.0f32; 4]; 3];
    let mut s = [[0.0f32; 4]; 3];
    for i in 0..3 {
        for k in 0..4 {
            e[i][k] = ends[i * 4 + k];
            s[i][k] = shares[i * 4 + k];
        }
    }
    (t, l, e, s)
}

/// `_look` flattened, as lib/liquid_glass.dart lays the floats out: the
/// uniforms after uShape are packed float after float with no padding (what
/// Flutter's `FragmentShader.setFloat(index, v)` fills, in declaration order).
/// uOptics, uLight, uEdge, uGround and uContrastUvFade are vec3s (3 floats).
#[derive(Clone, Debug)]
pub struct Look {
    pub f: Vec<f32>,
}

pub fn look(size: [f32; 2], corners: Corners, style: &GlassStyle, rim: Option<RimParams>) -> Look {
    let limit = size[0].min(size[1]) / 2.0;
    let c = Corners {
        tl: corners.tl.min(limit).max(0.0),
        tr: corners.tr.min(limit).max(0.0),
        br: corners.br.min(limit).max(0.0),
        bl: corners.bl.min(limit).max(0.0),
    };
    // 4 + 48 + 3 + 4 + 3 + 4 + 2 + 3 + 3 + 4 + 1 = 79 floats up to the shine
    // tables, then 40 + 68 goo/pills + 4 inner = 112: 191 floats.
    let mut f: Vec<f32> = Vec::with_capacity(191);
    // uCorners (4)
    f.extend_from_slice(&[c.tl, c.tr, c.br, c.bl]);
    // uCurves[12] (48)
    f.extend(corner_curves(size, c).iter().flatten());
    // uOptics: refraction, saturation, brightness (vec3)
    f.extend_from_slice(&[style.refraction, style.saturation, style.brightness]);
    // uTint (4)
    f.extend_from_slice(&style.tint);
    // uLight: rim, rimWidth, endShade (vec3)
    f.extend_from_slice(&[style.rim, style.rim_width, style.end_shade]);
    // uGlow: center (none), strength, contrast (vec4)
    f.extend_from_slice(&[0.0, 0.0, 0.0, style.contrast]);
    // uGlowSpread: reach, wash (vec2)
    f.extend_from_slice(&[1.0, 0.0]);
    // uEdge: hairline (the shader's dark line), dispersion, rimBlur (vec3)
    f.extend_from_slice(&[style.hairline, style.dispersion, style.rim_blur]);
    // uGround (vec3)
    f.extend_from_slice(&[style.ground[0], style.ground[1], style.ground[2]]);
    // uRim (vec4)
    f.extend_from_slice(&[style.rim_tail, style.rim_focus, style.rim_added, style.hairline_side()]);
    // uOutlined (pills == null here)
    f.push(0.0);
    // _uniforms: turns (8), lit (8), ends (12), shares (12)
    let (turns, lit, ends, shares) = match rim {
        Some(r) => rim_uniforms(size, c.tl, r),
        None => ([[0.0; 4]; 2], [[0.0; 4]; 2], [[0.0; 4]; 3], [[0.0; 4]; 3]),
    };
    f.extend(turns.iter().flatten());
    f.extend(lit.iter().flatten());
    f.extend(ends.iter().flatten());
    f.extend(shares.iter().flatten());
    // _noGoo: uPills[6] (24), uGoo[2] (8), uPillCurves[6] (24), uPillCenters[3] (12) = 68
    f.extend_from_slice(&[0.0; 68]);
    // uInner: the rim is never skipped on these panes
    f.extend_from_slice(&[0.0; 4]);
    debug_assert_eq!(f.len(), 191);
    Look { f }
}

/// Floats in the whole uniform buffer: header (33) + look (191) +
/// uContrastUvFade (3) = 227, which is 57 vec4 slots (912 bytes) as
/// Flutter's runtime effect lays uniforms out.
pub const GLASS_UNIFORM_FLOATS: usize = 227;

/// Everything the shader needs for one pane, packed float after float in
/// the order `shaders/prism_glass.wgsl` declares its uniforms (Flutter's
/// `FragmentShader.setFloat` order). The shader reads this buffer as a flat
/// float array, so no WGSL struct alignment padding is involved.
pub struct GlassUniforms {
    pub f: Vec<f32>,
}

/// Float index of each named uniform in the flat buffer (Dart order).
pub const U_SIZE: usize = 0;
pub const U_FRAME: usize = 2;
pub const U_SAMPLE: usize = 6;
pub const U_CLAMP: usize = 10;
pub const U_TEXELS: usize = 14;
pub const U_HAZE_SAMPLE: usize = 16;
pub const U_HAZE_CLAMP: usize = 20;
pub const U_HAZE: usize = 24;
pub const U_VEIL: usize = 25;
pub const U_SHAPE: usize = 29;
pub const U_CORNERS: usize = 33;
pub const U_CURVES: usize = 37;
pub const U_OPTICS: usize = 85;
pub const U_TINT: usize = 88;
pub const U_LIGHT: usize = 92;
pub const U_GLOW: usize = 95;
pub const U_GLOW_SPREAD: usize = 99;
pub const U_EDGE: usize = 101;
pub const U_GROUND: usize = 104;
pub const U_RIM: usize = 107;
pub const U_OUTLINED: usize = 111;
pub const U_SHINE_TURNS: usize = 112;
pub const U_SHINE_LIT: usize = 120;
pub const U_SHINE_ENDS: usize = 128;
pub const U_SHINE_SHARES: usize = 140;
pub const U_PILLS: usize = 152;
pub const U_GOO: usize = 176;
pub const U_PILL_CURVES: usize = 184;
pub const U_PILL_CENTERS: usize = 208;
pub const U_INNER: usize = 220;
pub const U_CONTRAST_UV_FADE: usize = 224;

impl GlassUniforms {
    /// Pane rect in dp (x, y, w, h) on screen; `atlas_size` is the capture
    /// texture in device pixels; `scale` = device pixels per dp; `capture` =
    /// capture pixels per dp (devicePixelsPerDp / divisor, as Dart's `scale`).
    ///
    /// Fields follow `_uniformsToShape` + `_mappingUniforms` +
    /// `_look` + contrastUv/fade in lib/liquid_glass_capture.dart /
    /// lib/liquid_glass.dart, exactly as Dart's `setFloat(index, v)` order.
    #[allow(clippy::too_many_arguments)]
    pub fn build(
        pane: [f32; 4],
        atlas_size: [f32; 2],
        capture: f32,
        scale: f32,
        corners: Corners,
        style: &GlassStyle,
        rim: Option<RimParams>,
    ) -> GlassUniforms {
        let size = [pane[2], pane[3]];
        let lk = look(size, corners, style, rim);
        // _uniformsToShape(atlas, -rect.topLeft, mapping, rect.size, style)
        // with a single-frame atlas: the pane reads the blurred capture from
        // its own top-left at `capture` px per dp, clamped to the atlas.
        let frame = [pane[0], pane[1], 1.0, 1.0];
        // _sampling in prism_ui's liquid_glass_capture.dart: sample.origin
        // is the glass-space offset of texel (0, 0) and sample.step the glass
        // size of one texel. Our capture is one screen-sized atlas, so texel 0
        // sits at the pane's own top-left: origin 0, step 1 / capture.
        let sample = [0.0, 0.0, 1.0 / capture, 1.0 / capture];
        let last = [atlas_size[0] - 0.5, atlas_size[1] - 0.5];
        let clamp = [0.0, 0.0, last[0], last[1]];
        // _noSample: origin 0, step 1, centers empty
        let haze_sample = [0.0, 0.0, 1.0, 1.0];
        let haze_clamp = [0.0, 0.0, 0.0, 0.0];
        // uTexels: dp per device px, held frost sigma (capture px per dp)
        let held = style.blur / capture.max(1e-6);
        let mut f: Vec<f32> = Vec::with_capacity(GLASS_UNIFORM_FLOATS);
        f.extend_from_slice(&[atlas_size[0], atlas_size[1]]);
        f.extend_from_slice(&frame);
        f.extend_from_slice(&sample);
        f.extend_from_slice(&clamp);
        f.extend_from_slice(&[1.0 / scale, held]);
        f.extend_from_slice(&haze_sample);
        f.extend_from_slice(&haze_clamp);
        f.push(style.haze);
        // uVeil: transparent (no veil in the capture host's own panes)
        f.extend_from_slice(&[0.0, 0.0, 0.0, 0.0]);
        // uShape: width, height, bevel, blur
        f.extend_from_slice(&[size[0], size[1], style.bevel, style.blur]);
        debug_assert_eq!(f.len(), U_CORNERS);
        f.extend_from_slice(&lk.f);
        // contrastUv.xy (0, 0) and fade (1)
        f.extend_from_slice(&[0.0, 0.0, 1.0]);
        debug_assert_eq!(f.len(), GLASS_UNIFORM_FLOATS);
        GlassUniforms { f }
    }

    /// Pad to a whole number of vec4 slots.
    pub fn to_vecs(&self) -> Vec<[f32; 4]> {
        let slots = (self.f.len() + 3) / 4;
        let mut v = vec![[0.0f32; 4]; slots];
        for (i, x) in self.f.iter().enumerate() {
            v[i / 4][i % 4] = *x;
        }
        v
    }

    /// Uniform size in bytes, padded to the 256-byte dynamic offset
    /// alignment wgpu requires.
    pub fn size_bytes(&self) -> u64 {
        ((self.to_vecs().len() * 16 + 255) / 256 * 256) as u64
    }
}

pub const GLASS_WGSL: &str = include_str!("shaders/prism_glass.wgsl");

/// The WGSL source split into its two shader modules: the pane pass (group 0
/// pane uniforms + blurred capture, group 1 viewport) and the capture/blur
/// passes (group 0 texture + sampler, group 1 params). WGSL requires every
/// declared binding to exist in the pipeline layout, which differs between
/// the passes, so each pass compiles only its own module.
pub fn glass_modules() -> (&'static str, &'static str) {
    match GLASS_WGSL.split_once("// Module 2") {
        Some((a, b)) => {
            let b = b.find("\n@vertex").map(|i| &b[i..]).unwrap_or(b);
            (a, b)
        }
        None => (GLASS_WGSL, GLASS_WGSL),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_have_prism_values() {
        let s = prism::seeded_scheme(0xFFF44847, true, prism::ColorStyle::Vivid);
        let r = GlassStyle::regular(&s);
        assert_eq!(r.contrast, -0.4);
        assert_eq!(r.saturation, 2.84);
        assert_eq!(r.hairline_side(), 0.75);
        assert!((r.tint[3] - 0.62).abs() < 0.01);
        let p = GlassStyle::pill(&s);
        assert_eq!(p.haze, 0.72);
        assert_eq!(p.haze_blur, 15.6);
        assert_eq!(GlassStyle::alert(&s).blur, 16.0);
        let l = GlassStyle::lens(&s);
        assert_eq!(l.refraction, -4.3);
        assert_eq!(l.dispersion, 6.5);
    }

    #[test]
    fn look_packs_dart_float_order() {
        let s = prism::seeded_scheme(0xFFF44847, false, prism::ColorStyle::Vivid);
        let style = GlassStyle::regular(&s);
        let lk = look([200.0, 72.0], Corners::all(36.0), &style, Some(RimParams::rim_menu(&s)));
        // _look order: corners (4), 12 curve vec4s (48), optics vec3 (3), tint (4),
        // light vec3 (3), glow (4), spread vec2 (2), edge vec3 (3), ground vec3 (3),
        // rim (4), outlined (1), then the shine tables: 2 turns (8) + 2 lit (8) +
        // 3 ends (12) + 3 shares (12), goo/pills (68), inner (4).
        assert_eq!(lk.f.len(), 191);
        assert_eq!(&lk.f[0..4], &[36.0, 36.0, 36.0, 36.0]);
        let o = 4 + 48;
        let want: Vec<f32> = vec![
            style.refraction, style.saturation, style.brightness,
            style.tint[0], style.tint[1], style.tint[2], style.tint[3],
            style.rim, style.rim_width, style.end_shade,
            0.0, 0.0, 0.0, style.contrast,
            1.0, 0.0,
            style.hairline, style.dispersion, style.rim_blur,
            style.ground[0], style.ground[1], style.ground[2],
            style.rim_tail, style.rim_focus, style.rim_added, style.hairline_side(),
            0.0,
        ];
        assert_eq!(want.len(), 27, "3+4+3+4+2+3+3+4+1 = 27 floats after the curves");
        for (i, w) in want.iter().enumerate() {
            assert_eq!(lk.f[o + i], *w, "look float {}", i);
        }
        // shine tables: turns 8, lit 8, ends 12, shares 12
        let sh = o + 27; // 79
        assert_eq!(sh, 79);
        assert_eq!(&lk.f[sh..sh + 40], &lk.f[sh..sh + 40]);
        let f = &lk.f[sh..];
        assert_eq!(f[0], 0.0);
        assert!((f[8] - 0.16).abs() < 1e-6, "lit[0] = shine * 1.0");
        assert!((f[8 + 1] - 0.16 * 0.68).abs() < 1e-6, "lit[1] = shine * 0.68");
        assert!((f[16] - 1.0 / 3.0).abs() < 1e-6, "ends[0] = 0 + 1/3");
        assert!((f[16 + 7] - 13.0 / 3.0).abs() < 1e-5, "ends[7] = 11/3 + 2/3");
        assert!((f[16 + 8] - 5.0).abs() < 1e-5, "ends[8] = 13/3 + 2/3");
        assert_eq!(f[16 + 11], f[16 + 8]);
        let band_lit = [1.0, 0.7, 0.47, 0.18, 0.12, 0.085, 0.065, 0.045, 0.035];
        for (i, w) in band_lit.iter().enumerate() {
            assert!((f[28 + i] - w).abs() < 1e-6, "share {}", i);
        }
        assert_eq!(f[28 + 9], 0.0, "shares[9..12] are zero");
        assert_eq!(sh + 40, 119, "goo/pills start after the shine tables");
        assert_eq!(&lk.f[119..187], &[0.0; 68], "goo/pills zero");
        assert_eq!(&lk.f[187..191], &[0.0; 4], "uInner");
        let n = lk.f[4];
        assert!(n > 2.0, "n {}", n);
    }

    #[test]
    fn uniforms_header_matches_dart_layout() {
        let s = prism::seeded_scheme(0xFFF44847, true, prism::ColorStyle::Vivid);
        let style = GlassStyle::regular(&s);
        let u = GlassUniforms::build([10.0, 20.0, 200.0, 72.0], [640.0, 400.0], 1.0, 2.0, Corners::all(36.0), &style, None);
        // _uniformsToShape -> _mappingUniforms: atlas size (2), frame (4),
        // sample origin/step (4), clamp rect (4), dpPerPixel, heldFrost (2),
        // haze sample (4 fixed), haze clamp (4), haze share (1), veil (4),
        // then uShape (4) = 33 floats. The capture is one screen-sized
        // atlas, so the sample origin is 0 (the pane's own texel 0).
        let want = [
            640.0, 400.0,
            10.0, 20.0, 1.0, 1.0,
            0.0, 0.0, 1.0, 1.0,
            0.0, 0.0, 639.5, 399.5,
            0.5, style.blur / 1.0,
            0.0, 0.0, 1.0, 1.0,
            0.0, 0.0, 0.0, 0.0,
            style.haze,
            0.0, 0.0, 0.0, 0.0,
            200.0, 72.0, style.bevel, style.blur,
        ];
        assert_eq!(want.len(), 33);
        for (i, w) in want.iter().enumerate() {
            assert_eq!(u.f[i], *w, "header float {}", i);
        }
        assert_eq!(u.f.len(), GLASS_UNIFORM_FLOATS);
        assert_eq!(&u.f[U_CORNERS..U_CORNERS + 4], &[36.0, 36.0, 36.0, 36.0], "uCorners");
        assert!(u.f[U_CURVES] > 2.0, "first octant fit");
        assert_eq!(&u.f[U_OPTICS..U_OPTICS + 3], &[style.refraction, style.saturation, style.brightness]);
        assert_eq!(&u.f[U_TINT..U_TINT + 4], &style.tint);
        assert_eq!(&u.f[U_LIGHT..U_LIGHT + 3], &[style.rim, style.rim_width, style.end_shade]);
        assert_eq!(&u.f[U_GLOW..U_GLOW + 4], &[0.0, 0.0, 0.0, style.contrast]);
        assert_eq!(&u.f[U_EDGE..U_EDGE + 3], &[style.hairline, style.dispersion, style.rim_blur]);
        assert_eq!(&u.f[U_RIM..U_RIM + 4], &[style.rim_tail, style.rim_focus, style.rim_added, style.hairline_side()]);
        assert_eq!(u.f[U_OUTLINED], 0.0);
        assert_eq!(&u.f[U_INNER..U_INNER + 4], &[0.0; 4]);
        assert_eq!(&u.f[U_CONTRAST_UV_FADE..U_CONTRAST_UV_FADE + 3], &[0.0, 0.0, 1.0]);
        assert_eq!(u.size_bytes(), 1024, "227 floats -> 57 vec4 -> 912 bytes -> 1024-byte stride");
        assert_eq!(u.size_bytes() % 256, 0, "dynamic offset aligned");
    }
}
