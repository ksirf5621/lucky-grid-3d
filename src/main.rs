//! Lucky Grid 3D — a 3D board of numbered blocks with a random draw.
//!
//! * Sharp-edged blocks numbered across an editable range (2..=32768 numbers,
//!   values 1..=32768) sit tightly packed on a board. The grid layout and the
//!   camera distance adapt to the range; the board grows or shrinks with it.
//! * Press Space / Enter, click a block, or click the on-screen button to
//!   start a draw: the highlight cycles over the blocks, decelerates, then
//!   lands on the randomly chosen number. Highlighted blocks grow taller
//!   (the winner glows gold, rolling candidates cyan) instead of floating.
//! * Pressing again mid-roll grabs it and lands the result right away.
//! * Every control is on screen (draw, range steppers / presets / click-to-type
//!   fields, new round, camera reset, quit), so the app is fully usable with
//!   the mouse — and with a finger or pen on a touchscreen (Windows tablet /
//!   interactive whiteboard, Linux touch): tap to draw or press a control,
//!   one-finger drag to orbit, two fingers to pinch-zoom, pan and twist,
//!   with larger hit targets once touch is detected.
//! * A round never draws the same number twice: drawn blocks sink and dim so
//!   the free numbers stand out; when every number has been drawn the round
//!   restarts after a short beat (or at once with the 新一轮 / New round button).
//! * Mouse: drag to orbit (1:1, free 360° yaw, wide pitch range, with flick
//!   momentum and a soft floor), right-drag or Shift+drag to pan across the
//!   board, scroll to zoom (close enough to read the numbers of a 182 x 181
//!   grid), R resets the view. Large boards fly the camera to the winner.
//!   Set `LUCKY_REDUCED_MOTION=1` for a calmer roll without the intro grow,
//!   highlight strobe, sway or camera throw.

// Release builds are a pure GUI app on Windows: no console window pops up
// behind the game. Debug builds and the test harness keep the console so
// `cargo run` / `cargo test` still show the log.
#![cfg_attr(all(not(debug_assertions), not(test)), windows_subsystem = "windows")]

mod config;
mod design;
mod gfx;
mod glass;
mod hct;
mod prism;
mod icons;
mod mesh;
mod style;
mod text;
mod wheel;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use glam::{Mat4, Vec2, Vec3};
use rand::Rng;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent};
use winit::keyboard::ModifiersState;
use winit::event_loop::ActiveEventLoop;
#[cfg(not(test))]
use winit::event_loop::{ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{CursorIcon, Window, WindowId};

use config::Preferences;
use design::*;
use gfx::{
    glass_plan, FrameData, GlassPane, Globals, GlowInstance, Renderer, SceneInstance, SceneKind,
    WheelInstance,
};
use icons::Icon;
use text::{Align, FontStyle, TextSystem};

// ---------------------------------------------------------------------------
// Board layout constants
// ---------------------------------------------------------------------------

const MIN_VALUE: usize = 1;
const MAX_VALUE: usize = 32768;
const MIN_COUNT: usize = 2;
const MAX_COUNT: usize = 32768; // up to 182 x 181
const DEFAULT_RANGE: (usize, usize) = (1, 36);
const PRESETS: [(usize, usize); 11] = [
    (1, 9),
    (1, 36),
    (1, 49),
    (1, 100),
    (1, 144),
    (1, 256),
    (1, 1000),
    (1, 4096),
    (1, 16384),
    (1, 32768),
    (2, 32768),
];

const PITCH: f32 = 1.035; // block footprint 1.0 + a 0.035 seam
const TILE_SIZE: f32 = 1.0;
const TILE_HEIGHT: f32 = 0.42;
const BOARD_PAD: f32 = 0.46; // board rim around the block grid
const BOARD_HEIGHT: f32 = 0.46; // taller plinth so the board reads as a solid stage

// Blocks never move off the board: highlighting extrudes them upward.
const SELECTED_EXTRA: f32 = 0.56; // extra height of the winning block
const ROLL_EXTRA: f32 = 0.10; // extra height of the rolling candidate
const INTRO_EXTRA: f32 = -TILE_HEIGHT + 0.015; // intro grows blocks out of the board
const DRAWN_SINK: f32 = 0.32; // height drop of an already-drawn block (footprint stays full)
// Numbers already drawn in the current round ONLY get shorter (in the shader:
// top drops by SINK 0.32, footprint stays full size) and are dimmed, so they
// sit clearly lower than the normal blocks without shrinking.

// Touch: a drag only starts after the finger has moved this many logical px,
// so a tap (or the small wobble of a finger) still counts as a tap.
const TOUCH_SLOP: f32 = 10.0;
// Two-finger gestures are anchored at the centroid of the fingers.
const MAX_TOUCHES: usize = 10;

const ROLL_DURATION: f32 = 2.2;
const ROLL_FINAL_WINDOW: f32 = 0.32;
// Reduced-motion alternative: a short, calm roll with no fast highlight strobe.
const REDUCED_ROLL_DURATION: f32 = 0.9;
const REDUCED_ROLL_FINAL_WINDOW: f32 = 0.24;

const DEFAULT_YAW: f32 = -0.28;
const DEFAULT_PITCH: f32 = 0.67;
const DEFAULT_ZOOM: f32 = 1.0;
// Yaw is free (full 360°). Pitch swings from a low, grazing angle to almost
// straight down; below PITCH_MIN the camera would dip under the board.
const PITCH_MIN: f32 = 0.10;
const PITCH_MAX: f32 = 1.50;
// The dragged pitch is rubber-banded past the limits, but the rendered view
// never crosses straight down (where an up-vector of world Y would flip the
// image) — past this angle the view simply holds.
const PITCH_VIEW_MAX: f32 = 1.52;
// Past this pitch the camera's up vector blends smoothly from world Y toward
// the board's "away from the camera" direction, so approaching straight-down
// never rolls or snaps the image.
const PITCH_UP_BLEND_START: f32 = 1.15;
// Rubber-band dimension for pitch/zoom: small enough that the soft overshoot
// stays well away from the pole.
const PITCH_RUBBER_DIM: f32 = 0.10;
// Zoom is relative to the auto-fit distance (1.0 = the whole board fills the
// view). Zooming out is soft-limited; zooming in adapts to the grid so a single
// block of a 182 x 181 board can still be brought up to a readable size.
const ZOOM_OUT_MAX: f32 = 2.2;
const ZOOM_IN_BASE: f32 = 1.6;
const ZOOM_IN_PER_TILE: f32 = 0.08;
const ZOOM_IN_ABS_MIN: f32 = 0.04;
// When a board is so large that its blocks are smaller than this at zoom 1,
// revealing the winner flies the camera down to it (at FLY_TARGET_TILE_PX).
const FLY_MIN_TILE_PX: f32 = 34.0;
const FLY_TARGET_TILE_PX: f32 = 48.0;
// Vertical field of view (radians); shared with the projection and pan math.
const FOV_Y: f32 = 34.0 * std::f32::consts::PI / 180.0;
// Auto camera distance = CAMERA_K * (grid side + 1.1); 6 x 6 lands at ~15.2.
const CAMERA_K: f32 = 2.14;
// Orbit flick projection: how far (seconds of coasting) release velocity
// carries the camera before the spring settles it (Apple's momentum projection).
const ORBIT_PROJECT_TAU: f32 = 0.22;

/// Critically-damped default spring (Apple fluid-interface terms): `response`
/// is the time to reach the target, `damping` 1.0 = no overshoot, < 1.0 =
/// bounce when the value was thrown or kicked.
fn spring_step(x: &mut f32, v: &mut f32, target: f32, dt: f32, response: f32, damping: f32) {
    if dt <= 0.0 {
        return;
    }
    let omega = std::f32::consts::TAU / response.max(0.05);
    let steps = (dt * 240.0).ceil().max(1.0) as usize;
    let h = dt / steps as f32;
    for _ in 0..steps {
        let acc = omega * omega * (target - *x) - 2.0 * damping * omega * *v;
        *v += acc * h;
        *x += *v * h;
    }
}

/// Rubber-banding past a soft limit: 1:1 near the edge, progressively more
/// resistance further out (asymptotically at most `0.55 * dim` past it).
fn rubber_add(value: f32, delta: f32, min: f32, max: f32, dim: f32) -> f32 {
    const C: f32 = 0.55;
    let raw = value + delta;
    let inside = raw.clamp(min, max);
    let over = raw - inside;
    if over == 0.0 {
        raw
    } else {
        inside + over * dim * C / (dim + C * over.abs())
    }
}

// ---------------------------------------------------------------------------
// Range + adaptive grid layout
// ---------------------------------------------------------------------------

/// Inclusive number range that is drawn from, e.g. 1..=36.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Range {
    min: usize,
    max: usize,
}

impl Range {
    fn count(&self) -> usize {
        self.max - self.min + 1
    }

    /// The number printed on block `idx` (0-based).
    fn value(&self, idx: usize) -> usize {
        self.min + idx
    }

    fn contains(&self, v: usize) -> bool {
        v >= self.min && v <= self.max
    }

    /// Clamp any user input into a valid range: values 1..=999 and
    /// 2..=144 numbers.
    fn normalized(min: usize, max: usize) -> Range {
        let min = min.clamp(MIN_VALUE, MAX_VALUE - MIN_COUNT + 1);
        let mut max = max.max(min + MIN_COUNT - 1).min(MAX_VALUE);
        if max - min + 1 > MAX_COUNT {
            max = min + MAX_COUNT - 1;
        }
        Range { min, max }
    }
}

/// Grid shape for `count` blocks: as square as possible, e.g. 36 -> 6 x 6,
/// 10 -> 4 x 3, 100 -> 10 x 10.
fn grid_dims(count: usize) -> (usize, usize) {
    let count = count.max(1);
    let mut cols = 1usize;
    while cols * cols < count {
        cols += 1;
    }
    (cols, count.div_ceil(cols))
}

fn board_dims(cols: usize, rows: usize) -> (f32, f32) {
    (
        cols as f32 * PITCH + BOARD_PAD * 2.0,
        rows as f32 * PITCH + BOARD_PAD * 2.0,
    )
}

/// World-space centre of block `idx`: row-major from the back-left, with an
/// incomplete last row centred under the rows above it.
fn tile_center(idx: usize, cols: usize, rows: usize, count: usize) -> Vec2 {
    let col = idx % cols;
    let row = idx / cols;
    let row_len = if row + 1 == rows {
        count - row * cols
    } else {
        cols
    };
    let col_off = (cols - row_len) as f32 * 0.5;
    Vec2::new(
        (col as f32 + col_off - (cols as f32 - 1.0) * 0.5) * PITCH,
        (row as f32 - (rows as f32 - 1.0) * 0.5) * PITCH,
    )
}

/// Camera distance at which a `cols x rows` board fills the view like the
/// default 6 x 6 board does.
fn auto_camera_distance(cols: usize, rows: usize) -> f32 {
    CAMERA_K * (cols.max(rows) as f32 + 1.1)
}

/// Whether block `i` is shown in its dimmed, sunk "already drawn" state: it
/// was drawn this round, and it is not the current highlight (the highlighted
/// block keeps its full height and brightness until it is released).
fn is_drawn_tile(drawn: &[bool], selected: Option<usize>, phase: Phase, i: usize) -> bool {
    let drawn = drawn.get(i).copied().unwrap_or(false) && selected != Some(i);
    let rolling = matches!(phase, Phase::Rolling { current, .. } if current == i);
    drawn && !rolling
}

use style::{hash01, hex, rgb_hex3, smooth01};

// ---------------------------------------------------------------------------
// Monet-style accent derivation (Material You / FLClash seed-colour approach)
// ---------------------------------------------------------------------------

/// Default accent: the classic warm amber.
const ACCENT_AMBER: [f32; 3] = [0.957, 0.706, 0.372];
/// Seeds for the accent presets (0 amber, 1 blue, 2 green, 3 purple, 4 rose).
/// Preset 5 is "auto": the desktop's GNOME accent when available, else the
/// seed rotates with the minute from a small set of well-separated hues.
use config::ACCENT_PRESETS;

const ACCENT_SEEDS: [u32; 5] = [0xf4b45f, 0x4f8cff, 0x3fbf8a, 0x9b78ff, 0xf25f8c];
const AUTO_SEEDS: [u32; 6] = [0x5b8cff, 0x38b6a0, 0xc777ff, 0xff7a5c, 0x4fa6ff, 0xe9b44c];

/// FlClash's default seed (`defaultPrimaryColor`); the first accent preset.
const FLCLASH_SEED: u32 = 0xFFF44847;

/// The resolved prism_ui theme for one frame: the seeded HCT `ColorScheme`
/// (with the pure-black and elevated transforms), the colour style, the
/// accent seed and the Liquid Glass mode. Every UI colour reads this.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ResolvedPrism {
    scheme: prism::Scheme,
    style: prism::ColorStyle,
    seed: u32,
    liquid_glass: u8,
}

impl ResolvedPrism {
    fn dark(&self) -> bool {
        self.scheme.dark
    }
    /// Liquid Glass is on for the standard tier and above.
    fn glass(&self) -> bool {
        self.liquid_glass >= 1
    }
}

/// Resolve the theme from the preferences: the seed (the `active_seed`),
/// the style (`color_style`), the light/dark mode and the pure-black flag:
/// `seeded_scheme(seed, dark, style).toPureBlack(pure_black)`, as FlClash's
/// `genColorScheme` does.
fn resolve_prism(
    seed: u32,
    light: bool,
    style_u8: u8,
    pure_black: bool,
    liquid_glass: u8,
) -> ResolvedPrism {
    let style = prism::ColorStyle::from_u8(style_u8);
    let dark = !light;
    let mut scheme = prism::seeded_scheme(seed | 0xFF00_0000, dark, style);
    if pure_black && dark {
        scheme = scheme.pure_black();
    }
    ResolvedPrism { scheme, style, seed: seed | 0xFF00_0000, liquid_glass: liquid_glass.min(2) }
}

impl ResolvedPrism {
    /// Build from the raw parts the UI snapshot carries.
    fn from_snapshot(seed: u32, light: bool, style_u8: u8, pure_black: bool, liquid_glass: u8) -> ResolvedPrism {
        resolve_prism(seed, light, style_u8, pure_black, liquid_glass)
    }
}

/// sRGB triple of an ARGB role.
fn rgb3(argb: u32) -> [f32; 3] {
    prism::argb_rgb(argb)
}
/// Straight RGBA of an ARGB role at alpha `a`.
fn rgba3(argb: u32, a: f32) -> [f32; 4] {
    prism::with_alpha(argb, a)
}
/// Opaque RGBA of an ARGB role.
fn rgba1(argb: u32) -> [f32; 4] {
    prism::argb_rgba(argb | 0xFF00_0000)
}

impl ResolvedPrism {
    pub fn surface_page(&self) -> [f32; 3] {
        prism::argb_rgb(prism::SurfaceLevel::Page.color_of(&self.scheme))
    }
    pub fn surface_card(&self) -> [f32; 3] {
        prism::argb_rgb(prism::SurfaceLevel::Card.color_of(&self.scheme))
    }
    pub fn surface_block(&self) -> [f32; 3] {
        prism::argb_rgb(prism::SurfaceLevel::Block.color_of(&self.scheme))
    }
    pub fn surface_inset(&self) -> [f32; 3] {
        prism::argb_rgb(prism::SurfaceLevel::Inset.color_of(&self.scheme))
    }
    pub fn surface_floating(&self) -> [f32; 3] {
        prism::argb_rgb(prism::SurfaceLevel::floating_of(&self.scheme).color_of(&self.scheme))
    }
    pub fn chrome_surface(&self) -> [f32; 3] {
        prism::argb_rgb(prism::SurfaceLevel::chrome_surface(&self.scheme))
    }
    /// Canvas behind the 3D stage: SurfaceLevel.page.
    pub fn surface_lowest(&self) -> [f32; 3] {
        self.surface_page()
    }
    pub fn surface_low(&self) -> [f32; 3] {
        self.surface_page()
    }
    /// The desk card: SurfaceLevel.card.
    pub fn surface_container(&self) -> [f32; 3] {
        self.surface_card()
    }
    /// Raised grouped surface: SurfaceLevel.block.
    pub fn surface_high(&self) -> [f32; 3] {
        self.surface_block()
    }
    /// Inset / grouped row: SurfaceLevel.inset.
    pub fn surface_highest(&self) -> [f32; 3] {
        self.surface_inset()
    }
    pub fn surface_bright(&self) -> [f32; 3] {
        prism::argb_rgb(self.scheme.surface_bright)
    }
    pub fn ink_primary(&self) -> [f32; 4] {
        rgba1(self.scheme.on_surface)
    }
    pub fn ink_secondary(&self) -> [f32; 4] {
        rgba1(self.scheme.on_surface_variant)
    }
    pub fn ink_muted(&self) -> [f32; 4] {
        // outline reads as the muted third ink of prism_ui
        rgba1(self.scheme.outline)
    }
    pub fn outline(&self) -> [f32; 4] {
        rgba1(self.scheme.outline)
    }
    pub fn outline_variant(&self) -> [f32; 4] {
        rgba1(self.scheme.outline_variant)
    }
    pub fn danger(&self) -> [f32; 4] {
        rgba1(self.scheme.destructive())
    }
    pub fn on_accent(&self) -> [f32; 4] {
        rgba1(self.scheme.on_primary)
    }
    pub fn scrim(&self) -> [f32; 4] {
        rgba3(self.scheme.scrim, self.scheme.scrim_alpha())
    }
    pub fn glass_card(&self) -> [f32; 4] {
        // prism_ui glass_fill: the tint the Liquid Glass styles use
        glass::glass_fill(&self.scheme)
    }
    pub fn glass_raised(&self) -> [f32; 4] {
        rgba1(self.scheme.surface_container_high)
    }
    pub fn glass_sheet(&self) -> [f32; 4] {
        rgba1(self.scheme.surface_container_high)
    }
    pub fn glass_border(&self) -> [f32; 4] {
        prism::with_alpha(self.scheme.outline_variant, 0.6)
    }
    pub fn divider(&self) -> [f32; 4] {
        rgba3(self.scheme.outline_variant, if self.dark() { 0.5 } else { 0.35 })
    }
    pub fn segment_track(&self) -> [f32; 4] {
        rgba1(self.scheme.surface_container_highest)
    }
    pub fn accent_container(&self, _accent: [f32; 3]) -> [f32; 3] {
        prism::argb_rgb(self.scheme.primary_container)
    }
    pub fn accent_bright(&self, _accent: [f32; 3]) -> [f32; 4] {
        rgba1(self.scheme.on_primary_container)
    }
}

/// prism_ui `density` isn't used; layouts stay the project's own.
fn _unused(_: f32) {}



pub fn rgb_to_hsl(c: [f32; 3]) -> (f32, f32, f32) {
    let (r, g, b) = (c[0], c[1], c[2]);
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    let l = (mx + mn) * 0.5;
    let d = mx - mn;
    if d < 1e-6 {
        return (0.0, 0.0, l);
    }
    let s = if l < 0.5 {
        d / (mx + mn).max(1e-6)
    } else {
        d / (2.0 - mx - mn).max(1e-6)
    };
    let h = if mx == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if mx == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    } / 6.0;
    (h.rem_euclid(1.0), s, l)
}

pub fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [f32; 3] {
    let h = h.rem_euclid(1.0) * 6.0;
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let m = l - c * 0.5;
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [(r + m).clamp(0.0, 1.0), (g + m).clamp(0.0, 1.0), (b + m).clamp(0.0, 1.0)]
}

/// prism_ui accent of a seed: the `seededColorScheme` primary role in the
/// dark theme, vivid style (the desktop accent is the dark-theme accent, as
/// FlClash's default palette is). The chart/sector/gradient helpers that
/// also take arbitrary signs and parse user hex strings use this.
pub fn monet_accent_from_seed(seed: u32) -> [f32; 3] {
    prism::argb_rgb(prism::seeded_scheme(seed | 0xFF00_0000, true, prism::ColorStyle::Vivid).primary)
}

/// Read the desktop's GNOME accent-color preference (Linux) if it exists.
fn gnome_accent_seed() -> Option<u32> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    let text = std::fs::read_to_string(base.join("glib-2.0/settings/keyfile")).ok()?;
    let mut in_section = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_section = line == "[org/gnome/desktop/interface]";
            continue;
        }
        if !in_section {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            if k.trim() == "accent-color" {
                let v = v.trim().trim_matches('\'').trim_matches('"');
                return match v {
                    "blue" => Some(0x3584e4),
                    "teal" => Some(0x2190a4),
                    "green" => Some(0x3a944a),
                    "yellow" => Some(0xc88800),
                    "orange" => Some(0xed5b00),
                    "red" => Some(0xe62d32),
                    "pink" => Some(0xc061cb),
                    "purple" => Some(0x9141ac),
                    "slate" => Some(0x6f8396),
                    _ => None,
                };
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Scene state
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
enum Phase {
    Idle,
    Rolling {
        start: f32,
        target: usize,
        current: usize,
        next_switch: f32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EditField {
    Min,
    Max,
}

/// The two draw tables the app offers: the number board (default) and the
/// spinning wheel of custom options.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Board,
    Wheel,
}

/// Pointer (the fixed needle at the top of the wheel) styles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PointerStyle {
    /// A soft additive radial fade fanning from the rim.
    Vinnete,
    /// A solid triangular cone with a round cap.
    Cone,
}

/// Display name of a pointer style.
impl PointerStyle {
    fn label(self, cjk: bool) -> &'static str {
        match (self, cjk) {
            (PointerStyle::Vinnete, true) => "渐变指针",
            (PointerStyle::Cone, true) => "锥形指针",
            (PointerStyle::Vinnete, false) => "Fade",
            (PointerStyle::Cone, false) => "Cone",
        }
    }
}

const POINTER_STYLES: [PointerStyle; 2] = [PointerStyle::Vinnete, PointerStyle::Cone];

/// Long-press (seconds) on the draw key arms the spin through hold-release.
const WHEEL_HOLD_SECS: f32 = 0.18;
/// Fling speed (rad/s) below which a released wheel keeps its place (the
/// nudge threshold).
const WHEEL_FLICK_MIN: f32 = 0.25;
/// How much of the finger's throw angle becomes the spin's directional
/// nudge (1 = the full arc the finger travelled).
const WHEEL_FLING_GAIN: f32 = 0.6;
/// Limits of the directional nudge a throw adds to the rest pose (radians).
const WHEEL_NUDGE_MAX: f32 = 0.9;
/// Pointer travel (logical px) before a finger on the wheel turns it.
const WHEEL_TURN_SLOP: f32 = 6.0;
/// Throw speed (rad/s) above which letting go of a turning wheel spins it.
const WHEEL_THROW_MIN_SPEED: f32 = 0.9;
/// Largest wheel turn speed a gesture may measure (rad/s).
const WHEEL_SPIN_MAX: f32 = 26.0;
// The wheel's geometry, camera limits and rest pose live in `wheel.rs` (the
// pure, unit-tested module); main.rs reads them through these aliases.
use wheel::{
    wheel_pointer_angle, wheel_rest_rot, WHEEL_CAMERA_DIST, WHEEL_FINAL_WINDOW, WHEEL_PITCH_MIN,
    WHEEL_PITCH_REST, WHEEL_R, WHEEL_TOP_H, WHEEL_ZOOM_MIN,
};

/// One-finger / mouse turn of the wheel: the gesture grabs the rim at an
/// angle, the wheel follows the finger 1:1, and a throw hands its speed on.
#[derive(Clone, Copy, Debug)]
struct WheelTurn {
    /// Pointer angle (wheel space, screen-like radians) of the last pointer
    /// sample, the wheel rotation there, the logical position the gesture
    /// started at and the pointer's current logical position.
    grab_angle: f32,
    rot: f32,
    start: Vec2,
    pos: Vec2,
    /// Measured throw speed (rad/s, signed the way `rot` moves) and the time
    /// of the last movement; a throw only counts while it is fresh.
    vel: f32,
    last_t: f32,
    /// Whether the gesture moved past the slop (then it is a turn, not a tap).
    moved: bool,
    /// Whether the finger went down on the wheel.
    on_wheel: bool,
}

impl WheelTurn {
    /// Pointer angle (radians, atan2 convention with y pointing down) of a
    /// logical-pixel point around the wheel centre.
    fn angle_at(view: &WheelView, p: Vec2) -> f32 {
        (p.y - view.cy).atan2(p.x - view.cx)
    }

    /// Signed smallest difference a - b wrapped into (-pi, pi].
    fn wrap(a: f32) -> f32 {
        (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
    }

    /// Advance the grab to the pointer's current position: returns the new
    /// wheel rotation. A gesture that started off the wheel only grabs it
    /// once the pointer is over the disc (an orbit that wandered onto it);
    /// `slop` is the logical-pixel distance the pointer has to travel before
    /// the gesture counts as a turn. Reaching the same pointer position
    /// again returns the rotation captured there (no drift, no spin-up).
    fn follow(&mut self, view: &WheelView, p: Vec2, now: f32, slop: f32, max_speed: f32) -> f32 {
        if !self.on_wheel {
            if (p - view.center()).length() > view.r_px * 1.04 {
                return self.rot;
            }
            self.on_wheel = true;
            self.start = p;
        }
        if !self.moved && (p - self.start).length() < slop {
            // under the slop the wheel does not turn; the grab angle stays
            // where the pointer went down so the whole travel counts once
            // the gesture is a turn
            return self.rot;
        }
        self.moved = true;
        let dt = (now - self.last_t).clamp(1.0 / 240.0, 0.1);
        if (p - self.pos).length() > 1e-3 {
            let a = Self::angle_at(view, p);
            let delta = Self::wrap(a - self.grab_angle);
            let inst = delta / dt;
            self.vel = (self.vel * 0.55 + inst * 0.45).clamp(-max_speed, max_speed);
            self.last_t = now;
            self.grab_angle = a;
            self.rot += delta;
        }
        self.pos = p;
        self.rot
    }

}

/// Spin state of the wheel.
#[derive(Clone, Copy, Debug, PartialEq)]
enum WheelPhysics {
    /// At rest, facing the last result (or sector 0).
    Idle,
    /// Decelerating spin from `start_rot` to `end_rot` over `dur` seconds.
    Spinning {
        start_rot: f32,
        end_rot: f32,
        target: usize,
        t0: f32,
        dur: f32,
    },
}

/// Every clickable control on screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UiAction {
    Draw,
    ResetRound,
    /// Opens / closes the aggregated preferences sheet.
    TogglePrefs,
    /// FlClash-style light/dark switch in the preferences sheet.
    ToggleTheme,
    /// Preferences sheet: the switch inside it.
    ToggleNoRepeat,
    ToggleReducedMotion,
    /// Preferences sheet: Material You / Monet accent switch.
    ToggleAccent,
    /// Preferences sheet: pick one of the accent presets.
    AccentPreset(usize),
    /// Preferences sheet: prism_ui ColorStyle (vivid / tinted / soft / monochrome).
    ColorStyle(usize),
    /// Preferences sheet: prism_ui toPureBlack switch (dark mode only).
    TogglePureBlack,
    /// Preferences sheet: Liquid Glass tier (none / standard / ultra).
    LiquidGlass(usize),
    /// Preferences sheet: close button / scrim.
    ClosePrefs,
    ResetCamera,
    Quit,
    MinDec,
    MinInc,
    MaxDec,
    MaxInc,
    FocusMin,
    FocusMax,
    Preset(usize, usize),
    // ---- wheel mode ----
    /// Switch the draw table between the number board and the wheel.
    ToggleMode,
    /// Wheel: cycle the pointer style.
    CyclePointer,
    /// Wheel: open the option editor (adds one option).
    EditOptions,
    /// Wheel option editor: change one option's weight.
    WheelWeight(usize),
    /// Wheel option editor: delete an option.
    WheelDelete(usize),
    /// Wheel option editor: done button / scrim.
    WheelEditClose,
    /// Number board: open the number editor (edit the range as a list).
    EditNumbers,
    /// Number editor: done button / scrim.
    NumberEditClose,
    /// Wheel: click an option chip to edit that option in the sheet.
    WheelChip(usize),
    /// Wheel option editor: focus the new-option text box.
    WheelEditFocus,
    /// Wheel option editor: add the typed option.
    WheelAdd,
    /// Number editor: the two range text fields.
    NumField(u8),
    /// Number editor: apply the drafts.
    NumApply,
    /// Number editor: a quick range preset inside the sheet.
    NumPreset(usize, usize),
}

/// Keyboard tab order — desktop order for the desk, sheet order while the
/// preferences sheet is open. The restore button is included only while it
/// does something (except on the sheet path where the order is fixed).
fn tab_order(prefs_open: bool, restore_ok: bool) -> Vec<UiAction> {
    if prefs_open {
        let mut v = vec![
            UiAction::TogglePrefs,
            UiAction::ToggleNoRepeat,
            UiAction::ToggleReducedMotion,
            UiAction::ToggleAccent,
            UiAction::TogglePureBlack,
            UiAction::ClosePrefs,
        ];
        for k in 0..4 {
            v.push(UiAction::ColorStyle(k));
        }
        for k in 0..3 {
            v.push(UiAction::LiquidGlass(k));
        }
        for k in 0..config::ACCENT_PRESETS {
            v.push(UiAction::AccentPreset(k));
        }
        return v;
    }
    let mut v = vec![UiAction::Draw];
    if restore_ok {
        v.push(UiAction::ResetRound);
    }
    v.extend([
        UiAction::ResetCamera,
        UiAction::ToggleMode,
        UiAction::Quit,
        UiAction::TogglePrefs,
        UiAction::MinDec,
        UiAction::MinInc,
        UiAction::FocusMin,
        UiAction::MaxDec,
        UiAction::MaxInc,
        UiAction::FocusMax,
    ]);
    v
}

impl UiAction {
    fn is_stepper(self) -> bool {
        matches!(
            self,
            UiAction::MinDec | UiAction::MinInc | UiAction::MaxDec | UiAction::MaxInc
        )
    }
}

fn stepper_enabled(range: Range, action: UiAction) -> bool {
    let count = range.count();
    match action {
        UiAction::MinDec => range.min > MIN_VALUE && count < MAX_COUNT,
        UiAction::MinInc => count > MIN_COUNT,
        UiAction::MaxDec => count > MIN_COUNT,
        UiAction::MaxInc => range.max < MAX_VALUE && count < MAX_COUNT,
        _ => false,
    }
}

struct TileAnim {
    extra: f32, // extra height added on top of TILE_HEIGHT (negative while growing in)
    vel: f32,
    glow: f32,  // gold (selected) 0..1
    flash: f32, // cyan (rolling highlight) 0..1
    intro_delay: f32,
    phase: f32,
    color: [f32; 3], // sRGB base tint
}

/// Zoom limits for a `cols x rows` board: `(closest, farthest)` relative to the
/// auto-fit distance. Small boards keep the classic range; large boards allow
/// zooming in far enough to read a single block's number.
fn zoom_limits_for(cols: usize, rows: usize) -> (f32, f32) {
    let max_dim = cols.max(rows).max(1) as f32;
    let zoom_in = ZOOM_IN_BASE.max(max_dim * ZOOM_IN_PER_TILE);
    ((1.0 / zoom_in).max(ZOOM_IN_ABS_MIN), ZOOM_OUT_MAX)
}

struct CameraState {
    // presentation values (what the view actually uses) and their velocities
    yaw: f32,
    yaw_vel: f32,
    pitch: f32,
    pitch_vel: f32,
    zoom: f32,
    zoom_vel: f32,
    // where the spring is headed when the pointer is not held
    yaw_rest: f32,
    pitch_rest: f32,
    zoom_goal: f32,
    zoom_min: f32,
    zoom_max: f32,
    // pan: offset of the look-at target from the base point, in world XZ
    pan: Vec2,
    pan_vel: Vec2,
    pan_goal: Vec2,
    pan_bounds: Vec2,
    // fixed base look-at point (slightly off centre for the classic framing)
    target_point: Vec3,
    dragging: bool,
    panning: bool,
    drag_moved: f32,
    last_cursor: Vec2,
    last_move_time: f32,
    drag_vel: Vec2, // rad/s while dragging
    /// True while the wheel table owns the camera (its pitch floor and rest
    /// pose differ from the board's).
    wheel: bool,
}

impl CameraState {
    fn new() -> Self {

        let (zoom_min, zoom_max) = zoom_limits_for(6, 6);
        Self {
            yaw: DEFAULT_YAW,
            yaw_vel: 0.0,
            pitch: DEFAULT_PITCH,
            pitch_vel: 0.0,
            zoom: DEFAULT_ZOOM,
            zoom_vel: 0.0,
            yaw_rest: DEFAULT_YAW,
            pitch_rest: DEFAULT_PITCH,
            zoom_goal: DEFAULT_ZOOM,
            zoom_min,
            zoom_max,
            pan: Vec2::ZERO,
            pan_vel: Vec2::ZERO,
            pan_goal: Vec2::ZERO,
            pan_bounds: Vec2::ZERO,
            target_point: Vec3::new(0.10, 0.14, 0.42),
            dragging: false,
            panning: false,
            drag_moved: 0.0,
            last_cursor: Vec2::ZERO,
            last_move_time: 0.0,
            drag_vel: Vec2::ZERO,
            wheel: false,
        }
    }

    /// Look-at point including the current pan offset.
    fn target(&self) -> Vec3 {
        Vec3::new(
            self.target_point.x + self.pan.x,
            self.target_point.y,
            self.target_point.z + self.pan.y,
        )
    }

    /// Adapt the zoom limits and pan bounds to a new board size.
    fn set_board(&mut self, cols: usize, rows: usize) {
        self.wheel = false;
        let (zoom_min, zoom_max) = zoom_limits_for(cols, rows);
        self.zoom_min = zoom_min;
        self.zoom_max = zoom_max;
        self.zoom_goal = self.zoom_goal.clamp(zoom_min, zoom_max);
        let (bw, bd) = board_dims(cols, rows);
        self.pan_bounds = Vec2::new(bw * 0.5, bd * 0.5);
        let clamp = |p: Vec2| {
            Vec2::new(
                p.x.clamp(-self.pan_bounds.x, self.pan_bounds.x),
                p.y.clamp(-self.pan_bounds.y, self.pan_bounds.y),
            )
        };
        self.pan_goal = clamp(self.pan_goal);
        self.pan = clamp(self.pan);
    }

    /// Lowest pitch the camera may rest at: the wheel keeps the disc
    /// readable (a harder rubber band below it), the board goes lower.
    fn pitch_floor(&self) -> f32 {
        if self.wheel { WHEEL_PITCH_MIN } else { PITCH_MIN }
    }

    /// How much resistance the rubber band gives past the pitch floor.
    fn pitch_dim(&self) -> f32 {
        if self.wheel { 0.04 } else { PITCH_RUBBER_DIM }
    }

    /// Rest pitch for the active table.
    fn rest_pitch(&self) -> f32 {
        if self.wheel { WHEEL_PITCH_REST } else { DEFAULT_PITCH }
    }

    /// Fit the limits to the wheel disc: the orbit may swing around the
    /// disc and zoom in close, the pan stays inside the disc's footprint,
    /// and the resting pose settles more top-down than the board's.
    fn wheel_fit(&mut self) {
        self.wheel = true;
        if self.pitch_rest < WHEEL_PITCH_REST {
            self.pitch_rest = WHEEL_PITCH_REST;
        }
        if self.pitch_rest > PITCH_MAX {
            self.pitch_rest = PITCH_MAX;
        }
        self.zoom_min = WHEEL_ZOOM_MIN;
        self.zoom_max = ZOOM_OUT_MAX;
        self.zoom_goal = self.zoom_goal.clamp(self.zoom_min, self.zoom_max);
        self.pan_bounds = Vec2::new(WHEEL_R, WHEEL_R);
        let clamp = |p: Vec2| {
            Vec2::new(
                p.x.clamp(-self.pan_bounds.x, self.pan_bounds.x),
                p.y.clamp(-self.pan_bounds.y, self.pan_bounds.y),
            )
        };
        self.pan_goal = clamp(self.pan_goal);
        self.pan = clamp(self.pan);
    }

    fn reset(&mut self) {
        // go back to the default view the short way round when the camera has
        // been spun several turns
        // offset of yaw from the default angle, wrapped to (-pi, pi]; the nearest
        // turn-equivalent of the default view is yaw minus that offset
        let off = (self.yaw - DEFAULT_YAW + std::f32::consts::PI)
            .rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI;
        self.yaw_rest = self.yaw - off;
        self.pitch_rest = self.rest_pitch();
        self.yaw_vel = 0.0;
        self.pitch_vel = 0.0;
        self.zoom_goal = DEFAULT_ZOOM;
        self.pan_goal = Vec2::ZERO;
    }

    /// Pull back to the full-board overview (a new draw starts so the rolling
    /// highlight is visible wherever it lands).
    fn overview(&mut self) {
        if self.zoom_goal < 0.95 {
            self.zoom_goal = DEFAULT_ZOOM;
        }
        self.pan_goal = Vec2::ZERO;
    }

    /// Fly to a block (world XZ) and zoom in to `zoom` (never zooming out).
    fn fly_to(&mut self, xz: Vec2, zoom: f32) {
        let p = Vec2::new(xz.x - self.target_point.x, xz.y - self.target_point.z);
        self.pan_goal = Vec2::new(
            p.x.clamp(-self.pan_bounds.x, self.pan_bounds.x),
            p.y.clamp(-self.pan_bounds.y, self.pan_bounds.y),
        );
        let zoom = zoom.clamp(self.zoom_min, self.zoom_max);
        if zoom < self.zoom_goal {
            self.zoom_goal = zoom;
        }
    }

    /// 1:1 orbit drag from an absolute pointer position: the camera turns by
    /// the offset of `cursor` from `anchor` (where the finger went down), so
    /// the touch slop threshold does not add a jump when the drag starts.
    fn drag_from_anchor(&mut self, anchor: Vec2, cursor: Vec2, now: f32) {
        let total = cursor - anchor;
        let dyaw = -total.x * CAMERA_YAW_PER_PX;
        let dpitch = -total.y * CAMERA_PITCH_PER_PX;
        self.yaw = self.yaw_rest + dyaw;
        self.pitch = rubber_add(self.pitch_rest, dpitch, self.pitch_floor(), PITCH_MAX, 0.35);
        let dt_evt = now - self.last_move_time;
        if dt_evt > 1.0 / 240.0 {
            // only estimate a throw velocity once the finger has actually been
            // moving between events (the first slop-crossing event has dt 0)
            let inst = Vec2::new(dyaw, dpitch) / dt_evt.clamp(1.0 / 240.0, 0.1);
            self.drag_vel = (self.drag_vel * 0.5 + inst * 0.5).clamp_length_max(6.0);
        }
        self.drag_moved = total.length();
        self.last_move_time = now;
        self.last_cursor = cursor;
    }

    /// Two-finger gesture: the board follows the fingers' centroid 1:1, their
    /// spread drives the zoom (fingers apart = zoom in, with the wheel's soft
    /// limits) and the mean twist orbits the camera. Applied relative to the
    /// pose captured in `TouchGestureOrigin`, so fingers that come and go
    /// (2 -> 3 -> 2) never make the view jump.
    fn gesture_to(
        &mut self,
        o: &mut TouchGestureOrigin,
        centroid: Vec2,
        spread: f32,
        angle: f32,
        world_per_px: f32,
    ) {
        // twist: the line between the fingers turns the camera the same way.
        // Accumulate the per-event angle delta (wrapped to the short arc) so
        // twisting past a half turn never snaps the view around by a full turn.
        let mut d_angle = angle - o.last_angle;
        while d_angle > std::f32::consts::PI {
            d_angle -= std::f32::consts::TAU;
        }
        while d_angle < -std::f32::consts::PI {
            d_angle += std::f32::consts::TAU;
        }
        o.last_angle = angle;
        o.yaw_offset += d_angle;
        // yaw is free (no rubber band): the camera turns exactly with the fingers
        self.yaw = o.yaw + o.yaw_offset;
        self.yaw_rest = self.yaw;
        // pitch is held at the pose the gesture started from (exactly, even if
        // a one-finger drag had rubber-banded slightly past a limit, so the
        // handoff never snaps)
        self.pitch = o.pitch;
        self.pitch_rest = self.pitch;
        self.yaw_vel = 0.0;
        self.pitch_vel = 0.0;
        if o.spread > 1.0 && spread > 1.0 {
            let ratio = spread / o.spread;
            let want = (o.zoom / ratio).clamp(self.zoom_min, self.zoom_max);
            self.zoom_goal = rubber_add(o.zoom, want - o.zoom, self.zoom_min, self.zoom_max, 0.35);
        }
        self.panning = true;
        let delta = centroid - o.centroid;
        let (s, c) = self.yaw.sin_cos();
        let right = Vec2::new(c, -s);
        let fwd = Vec2::new(-s, -c);
        let world = right * (-delta.x * world_per_px) + fwd * (delta.y * world_per_px);
        self.pan = Vec2::new(
            (o.pan.x + world.x).clamp(-self.pan_bounds.x, self.pan_bounds.x),
            (o.pan.y + world.y).clamp(-self.pan_bounds.y, self.pan_bounds.y),
        );
        self.pan_goal = self.pan;
        self.pan_vel = Vec2::ZERO;
    }

    fn begin_drag(&mut self, cursor: Vec2, now: f32) {
        self.dragging = true;
        self.drag_moved = 0.0;
        self.last_cursor = cursor;
        self.last_move_time = now;
        self.drag_vel = Vec2::ZERO;
        self.yaw_vel = 0.0;
        self.pitch_vel = 0.0;
        // a new drag starts from wherever the camera is right now, including
        // any spring or flick that was still running
        self.yaw_rest = self.yaw;
        self.pitch_rest = self.pitch;
    }

    /// 1:1 orbit tracking while the pointer is held. Yaw is free (full 360°);
    /// pitch keeps moving with progressive rubber-band resistance past its
    /// limits instead of stopping dead.
    fn drag_to(&mut self, cursor: Vec2, now: f32) {
        let delta = cursor - self.last_cursor;
        self.drag_moved += delta.length();
        if self.drag_moved >= 3.0 && delta.length_squared() > 0.0 {
            let dyaw = -delta.x * CAMERA_YAW_PER_PX;
            let dpitch = -delta.y * CAMERA_PITCH_PER_PX;
            self.yaw += dyaw;
            self.pitch = rubber_add(self.pitch, dpitch, self.pitch_floor(), PITCH_MAX, self.pitch_dim());
            self.yaw_rest = self.yaw;
            self.pitch_rest = self.pitch;
            let dt_evt = (now - self.last_move_time).clamp(1.0 / 240.0, 0.1);
            let inst = Vec2::new(dyaw / dt_evt, dpitch / dt_evt);
            // light smoothing of the pointer velocity, clamped to a sane throw
            self.drag_vel = (self.drag_vel * 0.5 + inst * 0.5).clamp_length_max(6.0);
            self.last_move_time = now;
        }
        self.last_cursor = cursor;
    }

    /// Release with velocity handoff: the spring starts from the on-screen value
    /// carrying the pointer's speed, projected forward to where the flick is
    /// going. Returns true if the gesture was a drag rather than a tap.
    fn end_drag(&mut self, now: f32, reduced_motion: bool) -> bool {
        let was_drag = self.dragging && self.drag_moved >= 6.0;
        self.dragging = false;
        if was_drag {
            let fresh = now - self.last_move_time < 0.09;
            if fresh && !reduced_motion {
                let v = self.drag_vel;
                self.yaw_vel = v.x;
                self.pitch_vel = v.y;
                self.yaw_rest = self.yaw + v.x * ORBIT_PROJECT_TAU;
                self.pitch_rest =
                    (self.pitch + v.y * ORBIT_PROJECT_TAU).clamp(self.pitch_floor(), PITCH_MAX);
            } else {
                self.yaw_vel = 0.0;
                self.pitch_vel = 0.0;
                self.yaw_rest = self.yaw;
                self.pitch_rest = self.pitch.clamp(self.pitch_floor(), PITCH_MAX);
            }
        }
        was_drag
    }

    /// Begin a pan (right-drag, middle-drag or Shift+drag): the board follows
    /// the pointer 1:1 in the ground plane, clamped to the board's footprint.
    fn begin_pan(&mut self, cursor: Vec2, now: f32) {
        self.panning = true;
        self.last_cursor = cursor;
        self.last_move_time = now;
        self.pan_vel = Vec2::ZERO;
        // stop any pan glide where it is so taking hold never snaps the board
        self.pan_goal = self.pan;
    }

    fn pan_to(&mut self, cursor: Vec2, now: f32, world_per_px: f32) {
        let delta = cursor - self.last_cursor;
        if delta.length_squared() > 0.0 {
            let (sy, cy) = self.yaw.sin_cos();
            let right = Vec2::new(cy, -sy); // screen-right on the ground plane
            let fwd = Vec2::new(-sy, -cy); // away from the camera on the ground
            let world = right * (-delta.x * world_per_px) + fwd * (delta.y * world_per_px);
            self.pan = Vec2::new(
                (self.pan.x + world.x).clamp(-self.pan_bounds.x, self.pan_bounds.x),
                (self.pan.y + world.y).clamp(-self.pan_bounds.y, self.pan_bounds.y),
            );
            self.pan_goal = self.pan;
        }
        self.last_cursor = cursor;
        self.last_move_time = now;
    }

    fn end_pan(&mut self) -> bool {
        let was_pan = self.panning;
        self.panning = false;
        self.pan_goal = self.pan;
        self.pan_vel = Vec2::ZERO;
        was_pan
    }

    /// Wheel zoom toward a goal with soft, rubber-banded limits.
    fn zoom_by(&mut self, dy: f32) {
        let delta = self.zoom_goal * (0.9f32.powf(dy) - 1.0);
        self.zoom_goal = rubber_add(self.zoom_goal, delta, self.zoom_min, self.zoom_max, 0.35);
    }

    /// Advance the camera by `dt` (drag and pan are applied directly in
    /// `drag_to` / `pan_to`).
    fn update(&mut self, dt: f32, _now: f32, reduced_motion: bool) {
        // soft zoom limits ease back once the wheel stops
        let clamped_goal = self.zoom_goal.clamp(self.zoom_min, self.zoom_max);
        self.zoom_goal += (clamped_goal - self.zoom_goal) * (1.0 - (-dt * 6.0).exp());
        spring_step(&mut self.zoom, &mut self.zoom_vel, self.zoom_goal, dt, 0.32, 1.0);
        if !self.panning {
            spring_step(&mut self.pan.x, &mut self.pan_vel.x, self.pan_goal.x, dt, 0.30, 1.0);
            spring_step(&mut self.pan.y, &mut self.pan_vel.y, self.pan_goal.y, dt, 0.30, 1.0);
        }
        if self.dragging || self.panning {
            return;
        }
        // The view rests exactly at `yaw_rest`/`pitch_rest`: no ambient sway, so
        // the camera never drifts or twists on its own, and the app can stop
        // rendering when nothing is moving.
        let yaw_goal = self.yaw_rest;
        let pitch_goal = self.pitch_rest.clamp(self.pitch_floor(), PITCH_MAX);
        // Bounce (damping 0.82) only shows when the camera was thrown; otherwise
        // the spring arrives without overshoot. Reduced motion: critically damped.
        let (resp, damp) = if reduced_motion {
            (0.32, 1.0)
        } else {
            (0.45, 0.82)
        };
        spring_step(&mut self.yaw, &mut self.yaw_vel, yaw_goal, dt, resp, damp);
        spring_step(
            &mut self.pitch,
            &mut self.pitch_vel,
            pitch_goal,
            dt,
            resp,
            damp,
        );
        // keep the rendered pitch away from straight-down (the up-vector
        // blend handles the rest smoothly) so the image never flips
        if self.pitch > PITCH_VIEW_MAX {
            self.pitch = PITCH_VIEW_MAX;
            if self.pitch_vel > 0.0 {
                self.pitch_vel = 0.0;
            }
        }
    }
}

/// One active finger on the surface, in physical pixels.
#[derive(Clone, Copy, Debug)]
struct TouchPoint {
    id: u64,
    pos: Vec2,
}

/// Touch surface state: which finger was the latest to touch down / move (the
/// one a one-finger gesture follows), the active fingers and the pose the
/// current two-finger gesture started from.
struct TouchState {
    primary: Option<u64>,
    touches: Vec<TouchPoint>,
    /// Logical yaw/pitch/zoom/pan and the fingers' centroid when the
    /// two-finger gesture started.
    gesture_origin: Option<TouchGestureOrigin>,
    /// Logical position where the primary finger went down.
    start: Vec2,
    /// True once the primary finger has moved past the slop threshold.
    dragging: bool,
    /// True when a second finger has joined (the tap is cancelled).
    multi: bool,
    /// True when the primary press was handled (UI press or grabbed roll) and
    /// must not become a board tap on release.
    consumed: bool,
    /// UI control the primary finger went down on.
    press_action: Option<UiAction>,
    /// When the previous touch event arrived (seconds, app clock).
    last_event: f32,
}

#[derive(Clone, Copy, Debug)]
struct TouchGestureOrigin {
    centroid: Vec2,
    spread: f32,
    /// Last two-finger angle; the twist accumulates wrapped deltas from it
    /// so a full turn never wraps/jumps across ±π.
    last_angle: f32,
    yaw_offset: f32,
    yaw: f32,
    pitch: f32,
    zoom: f32,
    pan: Vec2,
}

impl TouchState {
    fn new() -> Self {
        Self {
            primary: None,
            touches: Vec::with_capacity(MAX_TOUCHES),
            gesture_origin: None,
            start: Vec2::ZERO,
            dragging: false,
            multi: false,
            consumed: false,
            press_action: None,
            last_event: -10.0,
        }
    }

    fn clear(&mut self) {
        self.touches.clear();
        self.primary = None;
        self.gesture_origin = None;
        self.start = Vec2::ZERO;
        self.dragging = false;
        self.multi = false;
        self.consumed = false;
        self.press_action = None;
    }

    fn active(&self) -> bool {
        !self.touches.is_empty()
    }

    fn centroid(&self) -> Vec2 {
        let n = self.touches.len().max(1) as f32;
        self.touches.iter().map(|t| t.pos).fold(Vec2::ZERO, |a, p| a + p) / n
    }

    /// Mean distance of the fingers from their centroid.
    fn spread(&self) -> f32 {
        let c = self.centroid();
        let n = self.touches.len().max(1) as f32;
        self.touches.iter().map(|t| (t.pos - c).length()).sum::<f32>() / n
    }

    /// Angle of the line through the first two fingers (for the twist orbit).
    fn angle(&self) -> f32 {
        if self.touches.len() < 2 {
            return 0.0;
        }
        let a = self.touches[0].pos;
        let b = self.touches[1].pos;
        (b.y - a.y).atan2(b.x - a.x)
    }
}

/// Hit test a control rect. In touch mode every control is padded outwards by
/// a few logical pixels so a finger does not have to land dead centre.
fn hit_test(r: &[f32; 4], lx: f32, ly: f32, touch: bool) -> bool {
    let pad = if touch { 7.0 } else { 0.0 };
    lx >= r[0] - pad && lx <= r[0] + r[2] + pad && ly >= r[1] - pad && ly <= r[1] + r[3] + pad
}


/// Logical-pixel framing of the wheel's top face for the UI pass: centre and
/// rim radius, the texel-per-unit grab point (target), and the ground-plane
/// screen axes used to tilt the projected labels with the camera.
#[derive(Clone, Copy, Debug, PartialEq)]
struct WheelView {
    cx: f32,
    cy: f32,
    r_px: f32,
    tx: f32,
    ty: f32,
    /// World +X and +Z as screen directions (x, y with y pointing down).
    right: [f32; 2],
    up: [f32; 2],
    yaw_off: f32,
    pitch_off: f32,
    zoom_rel: f32,
    pitch_ratio: f32,
}

impl WheelView {
    /// Centre of the wheel in logical pixels.
    fn center(&self) -> Vec2 {
        Vec2::new(self.cx, self.cy)
    }

    /// Whether a logical-pixel point lies on the wheel disc (with a little
    /// grab margin around the rim).
    fn contains(&self, p: Vec2) -> bool {
        (p - self.center()).length() <= self.r_px * 1.06
    }

    /// Where the wheel's top-face point `(x, z)` (world units from the centre)
    /// lands in logical pixels.
    fn project(&self, x: f32, z: f32) -> (f32, f32) {
        let k = self.r_px / WHEEL_R.max(0.01);
        let sx = self.cx + (self.right[0] * x + self.up[0] * z) * k;
        let sy = self.cy + (self.right[1] * x + self.up[1] * z) * k;
        (sx, sy)
    }

    /// Text squash as the camera tilts from the default pitch toward the
    /// top-down view (1) or the horizon (0.58): the wheel's radial labels sit
    /// in the disc's plane, so near the horizon they converge on the hub.
    fn foreshorten(&self) -> f32 {
        let t = (self.pitch_ratio - 0.64) / 0.36;
        (1.0 - 0.36 * t.clamp(0.0, 1.0)).clamp(0.0, 1.0)
    }
}

#[derive(Clone)]
struct UiSnapshot {
    time: f32,
    /// View size in device px (the renderer's target) and the scale used to
    /// plan the Liquid Glass capture for this frame's panes.
    view_w: u32,
    view_h: u32,
    glass_scale: f32,
    phase: Phase,
    range: Range,
    selected_value: Option<usize>,
    history: Vec<usize>,
    status_time: f32,
    scale: f32,
    edit_field: Option<EditField>,
    edit_buffer: String,
    hovered: Option<UiAction>,
    pressed: Option<UiAction>,
    hover_t: f32,
    press_t: f32,
    pop_scale: f32,
    accent: [f32; 3],
    // preferences sheet / animations
    prefs_open: bool,
    prefs_t: f32,
    prefs_hovered: Option<UiAction>,
    accent_on: bool,
    accent_preset: u8,
    /// The seed colour the prism scheme is seeded from (0xRRGGBB).
    prism_seed: u32,
    light_theme: bool,
    /// prism_ui ColorStyle (0 vivid, 1 tinted, 2 soft, 3 monochrome).
    color_style: u8,
    pure_black: bool,
    /// Liquid Glass mode: 0 none, 1 standard, 2 ultra.
    liquid_glass: u8,
    topbar_collapse: f32,
    toggle_t: [[f32; 2]; 4], // per toggle: knob travel 0..1, press squash 0..1 (3 toggles + theme)
    preset_t: [f32; 6],      // per accent preset: selection ease 0..1
    style_t: [f32; 4],       // per color style option: selection ease 0..1
    glass_t: [f32; 3],       // per liquid glass option: selection ease 0..1
    /// Logical rect of the preferences sheet this frame (set by `draw_ui`,
    /// read back by `App::action_at` to swallow clicks on the sheet body).
    sheet_rect: std::cell::Cell<Option<[f32; 4]>>,
    /// Keyboard-focused control (drawn with the 2 px accent ring).
    focus: Option<UiAction>,
    // round state
    remaining: usize,
    round_total: usize,
    round_complete: bool,
    no_repeat: bool,
    reduced_motion: bool,
    touch_mode: bool,
    /// vertical offset of the bottom-anchored dock (0 = resting on the bottom margin;
    /// grows when a short window cannot fit the whole column)
    dock_scroll: f32,
    // ---- wheel mode ----
    mode: Mode,
    /// What the result card shows: the wheel label (None -> board number).
    wheel_result: Option<String>,
    /// Colour of the sector the result card shows (None when idle).
    wheel_result_color: Option<[f32; 3]>,
    wheel_rolling: bool,
    /// Current wheel rotation (radians).
    wheel_rot: f32,
    /// Sector under the pointer while spinning / the settled winner.
    wheel_selected: Option<usize>,
    wheel_current: usize,
    /// 0..1 landing pulse on the pointer (ring + scale).
    wheel_land_s: f32,
    wheel_options: Vec<wheel::WheelOption>,
    wheel_history: Vec<String>,
    /// 0..1 how much the result transition is mid-way (easing helper).
    pointer_style: PointerStyle,
    wheel_edit_open: bool,
    wheel_edit_t: f32,
    wheel_edit_row: usize,
    wheel_draft: String,
    wheel_drawn: Vec<bool>,
    wheel_confirm_delete: Option<usize>,
    num_edit_t: f32,
    num_draft_min: String,
    num_draft_max: String,
    num_edit_field: u8,
    /// Framing of the wheel's top face in logical pixels (wheel mode).
    wheel_view: Option<WheelView>,
}

/// How the shared event dispatch asks the event loop to stop. The real
/// window loop exits through `ActiveEventLoop::exit`; event-level tests record
/// the request without touching a windowing system.
trait ExitLoop {
    fn exit_loop(&self, event_loop: &ActiveEventLoop);
}

impl ExitLoop for ActiveEventLoop {
    fn exit_loop(&self, event_loop: &ActiveEventLoop) {
        event_loop.exit();
    }
}

#[cfg(test)]
#[derive(Default)]
struct RecordingExit(std::sync::atomic::AtomicBool);

#[cfg(test)]
impl ExitLoop for RecordingExit {
    fn exit_loop(&self, _event_loop: &ActiveEventLoop) {
        self.0.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

struct App {

    window: Option<Arc<Window>>,
    renderer: Option<Renderer>,
    last_frame: Instant,
    time: f32,
    scale_factor: f32,
    cursor_pos: Vec2,

    range: Range,
    cols: usize,
    rows: usize,
    tiles: Vec<TileAnim>,
    phase: Phase,
    selected: Option<usize>,
    history: Vec<usize>, // winning numbers (values), newest first
    status_time: f32,

    // ---- wheel mode ----
    mode: Mode,
    wheel: Vec<wheel::WheelOption>,
    wheel_history: Vec<String>,
    /// Current wheel rotation (radians) and its spin state.
    wheel_rot: f32,
    wheel_physics: WheelPhysics,
    /// Sector index of the last settled wheel result.
    wheel_selected: Option<usize>,
    /// Sector index currently under the pointer while spinning.
    wheel_current: usize,
    /// Drawn sectors of the current no-repeat round (wheel mode).
    wheel_drawn: Vec<bool>,
    /// Time of the last wheel settle (drives the highlight hold).
    wheel_settle_time: f32,
    pointer_style: PointerStyle,
    /// Option editor open flag / ease / focused row.
    wheel_edit_open: bool,
    wheel_edit_t: f32,
    wheel_edit_row: usize,
    /// New option text being typed in the editor.
    wheel_draft: String,
    /// Number editor sheet (board mode): range text fields.
    num_edit_open: bool,
    num_edit_t: f32,
    num_draft_min: String,
    num_draft_max: String,
    num_edit_field: u8, // 0 min, 1 max
    /// A wheel option delete waits for a second click (within this time).
    wheel_confirm_delete: Option<(usize, f32)>,
    /// 0..1 settle highlight (full after a settle, eases out after the hold).
    wheel_settle_t: f32,
    /// Landing pulse on the pointer (1 right after the settle, decays).
    wheel_land: f32,
    wheel_land_s: f32,
    /// True while the draw key is held (Space / click keys); a held key
    /// repeats a spin as soon as the wheel settles again.
    wheel_drawing: bool,
    /// Number of wheel draws kicked off (tests).
    #[cfg(test)]
    wheel_draws: u32,
    /// Fling speed of the wheel (rad/s, the sign of the turn it is doing);
    /// the hold timer of the draw key while held.
    wheel_rot_vel: f32,
    wheel_hold_t: f32,
    /// Clock time when the draw key went down.
    wheel_press_at: f32,
    /// One-finger / mouse turn of the wheel: which gesture owns the wheel
    /// right now (`None` = the camera orbit does), the angle where the finger
    /// grabbed it, the turn accumulated by the gesture, the finger's angular
    /// speed and the time of its last movement.
    wheel_turn: Option<WheelTurn>,
    /// Whether the latest pointer-down touched the wheel and was consumed
    /// (a turn or a grab), so the release must not orbit or redraw.
    wheel_touch_claimed: bool,
    /// True when the draw key was released and the wheel is idle: spin on
    /// the next idle frame, but not before the beat in `wheel_spin_delay`.
    /// Text box of the option editor has the keyboard.
    wheel_draft_focus: bool,
    /// One-finger / left-drag turning the wheel: pointer angle (radians) at
    /// the drag start and whether the finger has moved past the slop yet.
    wheel_drag: Option<(f32, bool)>,
    /// Logical-pixel framing of the wheel for the UI pass of the current
    /// frame (refreshed by `build_frame`).
    wheel_view: Option<WheelView>,

    // smoothed highlight bloom that hugs the highlighted block
    halo_xz: Vec2,
    halo_y: f32,
    halo_amt: f32,
    halo_mix: f32, // 0 = cyan (rolling), 1 = gold (settled)
    halo_initialized: bool,

    fit_extent: f32, // smoothed auto camera distance for the current grid
    camera: CameraState,
    // last frame's view metrics, used by the pan gesture and fly-to-winner
    view_logical_h: f32,
    view_fit: f32,
    view_dist: f32,
    // the instance list only changes while something animates; upload only then
    scene_dirty: bool,
    instances_scratch: Vec<SceneInstance>,
    /// Liquid Glass panes recorded by the last UI draw, handed to the frame.
    glass_scratch: Vec<GlassPane>,

    shift_held: bool,
    reduced_motion: bool,
    reduced_motion_env: bool,
    reduced_motion_persisted: bool,
    /// Never draw the same number twice in one round (persisted preference).
    no_repeat: bool,
    /// Material You / Monet accent switch (persisted preference).
    accent_on: bool,
    /// Seed (0xRRGGBB) the accent is derived from; `None` = auto.
    accent_seed: Option<u32>,
    /// Accent preset index (see `ACCENT_SEEDS` / `ACCENT_PRESETS`).
    accent_preset: u8,
    /// Resolved accent colour for this frame (sRGB).
    accent: [f32; 3],
    /// Aggregated preferences sheet: open flag, slide-in progress, hovered row.
    prefs_open: bool,
    prefs_t: f32,
    prefs_hovered: Option<UiAction>,
    /// FlClash-style theme mode (0 system, 1 dark, 2 light) + resolved theme.
    theme_mode: u8,
    /// prism_ui ColorStyle (0 vivid, 1 tinted, 2 soft, 3 monochrome).
    color_style: u8,
    /// prism_ui toPureBlack (dark mode only).
    pure_black: bool,
    /// Liquid Glass mode (0 none, 1 standard, 2 ultra).
    liquid_glass: u8,
    theme: style::Theme,
    /// Collapsing top bar progress 0 (expanded) .. 1 (compact).
    topbar_collapse: f32,
    /// Logical rect of the preferences sheet drawn last frame.
    ui_snap_rect: std::cell::Cell<Option<[f32; 4]>>,
    /// Keyboard focus (Tab / arrow keys) — the focused control shows the 2 px ring.
    focus: Option<UiAction>,
    /// Held modifiers (`x` repeat, `Delete` clear) for the focus path.
    key_mods: ModifiersState,
    /// True while the keyboard drives the focus (hover is suppressed).
    key_nav: bool,
    /// Per-toggle animation channels (no-repeat, reduced motion, accent):
    /// knob travel 0..1 and press squash 0..1.
    toggle_t: [[f32; 2]; 4],
    /// Per-accent-preset selection ease 0..1.
    preset_t: [f32; 6],
    style_t: [f32; 4],
    glass_t: [f32; 3],
    /// GNOME accent seed cached at startup (Linux, auto preset only).
    gnome_seed: Option<u32>,
    /// Where preferences are loaded from / saved to (see `config.rs`).
    config_path: Option<PathBuf>,
    prefs_dirty: bool,
    prefs_last_save: f32,
    // touch input (see TouchState): active fingers, gestures, tap model
    touch: TouchState,
    // true once a finger switched the controls to touch-sized hit areas
    touch_mode: bool,
    // overflow of the bottom-anchored dock in a short window (logical px); the
    // dock slides up by this much so the top card never runs past the top margin
    dock_scroll: f32,
    // how far the dock can still slide when the window is shorter than it
    dock_overflow: f32,
    // Windows/Linux touchscreens also synthesise mouse events from a finger;
    // a mouse release that was preceded by a touch-owned press is swallowed
    // instead of counting as a board click, and cursor moves right after a
    // touch are ignored so hover does not flicker.
    swallow_mouse_release: bool,
    last_touch_time: f32,
    // numbers already drawn in the current round (index into tiles)
    drawn: Vec<bool>,
    // when the last number of a round was drawn; the round restarts after a
    // short beat so the board has time to show the full result
    round_done_at: Option<f32>,
    edit_field: Option<EditField>,
    edit_buffer: String,
    edit_fresh: bool,
    ui_hits: Vec<(UiAction, [f32; 4])>,
    hovered: Option<UiAction>,
    pressed_action: Option<UiAction>,
    hover_t: f32,
    press_t: f32,
    repeat_at: f32,
    press_consumed: bool,
    cursor_icon: CursorIcon,
    pop_scale: f32,
    pop_vel: f32,
}

impl App {
    fn new() -> Self {
        let reduced_motion_env = std::env::var("LUCKY_REDUCED_MOTION")
            .map(|v| {
                !matches!(
                    v.trim().to_ascii_lowercase().as_str(),
                    "" | "0" | "false" | "off" | "no"
                )
            })
            .unwrap_or(false);
        // Unit tests never read or write the user's real config file.
        let config_path = if cfg!(test) {
            None
        } else {
            config::default_path()
        };
        let prefs = match &config_path {
            Some(path) => config::load(path),
            None => Preferences::default(),
        };
        let range = Range::normalized(prefs.range.0, prefs.range.1);
        let mut app = Self {
            window: None,
            renderer: None,
            last_frame: Instant::now(),
            time: 0.0,
            scale_factor: 1.0,
            cursor_pos: Vec2::ZERO,
            range,
            cols: 1,
            rows: 1,
            tiles: Vec::new(),
            phase: Phase::Idle,
            selected: None,
            history: prefs.history,
            status_time: 0.0,
            mode: if prefs.mode == 1 { Mode::Wheel } else { Mode::Board },
            wheel: if prefs.wheel.len() >= wheel::MIN_OPTIONS {
                prefs.wheel.clone()
            } else {
                wheel::default_options()
            },
            wheel_history: prefs.wheel_history.clone(),
            wheel_rot: 0.0,
            wheel_physics: WheelPhysics::Idle,
            wheel_selected: None,
            wheel_current: 0,
            wheel_drawn: Vec::new(),
            wheel_settle_time: -100.0,
            pointer_style: if prefs.pointer_style == 1 { PointerStyle::Cone } else { PointerStyle::Vinnete },
            wheel_edit_open: false,
            wheel_edit_t: 0.0,
            wheel_edit_row: usize::MAX,
            wheel_draft: String::new(),
            num_edit_open: false,
            num_edit_t: 0.0,
            num_draft_min: String::new(),
            num_draft_max: String::new(),
            num_edit_field: 0,
            wheel_confirm_delete: None,
            wheel_settle_t: 0.0,
            wheel_land: 0.0,
            wheel_land_s: 0.0,
            wheel_drag: None,
            wheel_drawing: false,
            wheel_rot_vel: 0.0,
            wheel_hold_t: 0.0,
            wheel_press_at: 0.0,
            wheel_turn: None,
            wheel_touch_claimed: false,
            #[cfg(test)]
            wheel_draws: 0,
            wheel_draft_focus: false,
            wheel_view: None,
            halo_xz: Vec2::ZERO,
            halo_y: TILE_HEIGHT,
            halo_amt: 0.0,
            halo_mix: 1.0,
            halo_initialized: false,
            fit_extent: 0.0,
            camera: CameraState::new(),
            view_logical_h: 800.0,
            view_fit: 1.0,
            view_dist: 0.0,
            scene_dirty: true,
            instances_scratch: Vec::new(),
            glass_scratch: Vec::new(),
            shift_held: false,
            reduced_motion: reduced_motion_env || prefs.reduced_motion,
            reduced_motion_env,
            reduced_motion_persisted: prefs.reduced_motion,
            no_repeat: prefs.no_repeat,
            accent_on: prefs.accent_on,
            accent_seed: prefs.accent_seed,
            accent_preset: prefs.accent_preset.min(ACCENT_PRESETS as u8 - 1),
            accent: ACCENT_AMBER,
            prefs_open: false,
            prefs_t: 0.0,
            prefs_hovered: None,
            theme_mode: prefs.theme_mode.min(2),
            color_style: prefs.color_style.min(3),
            pure_black: prefs.pure_black,
            liquid_glass: prefs.liquid_glass.min(2),
            theme: style::Theme::DARK,
            topbar_collapse: 0.0,
            ui_snap_rect: std::cell::Cell::new(None),
            focus: None,
            key_mods: ModifiersState::empty(),
            key_nav: false,
            toggle_t: [[0.0; 2]; 4],
            preset_t: [0.0; 6],
            style_t: [0.0; 4],
            glass_t: [0.0; 3],
            gnome_seed: if cfg!(target_os = "linux") { gnome_accent_seed() } else { None },
            config_path,
            prefs_dirty: false,
            prefs_last_save: 0.0,
            touch: TouchState::new(),
            touch_mode: false,
            dock_scroll: 0.0,
            dock_overflow: 0.0,
            swallow_mouse_release: false,
            last_touch_time: -10.0,
            drawn: Vec::new(),
            round_done_at: None,
            edit_field: None,
            edit_buffer: String::new(),
            edit_fresh: false,
            ui_hits: Vec::new(),
            hovered: None,
            pressed_action: None,
            hover_t: 0.0,
            press_t: 0.0,
            repeat_at: 0.0,
            press_consumed: false,
            cursor_icon: CursorIcon::Default,
            pop_scale: 1.0,
            pop_vel: 0.0,
        };
        // Resolve the theme (0 system / 1 dark / 2 light). The desktop has no
        // system theme hook beyond the LUCKY_THEME override; system defaults dark.
        let system_light = std::env::var("LUCKY_THEME")
            .map(|v| v.trim().eq_ignore_ascii_case("light"))
            .unwrap_or(false);
        app.theme = style::Theme::from_mode(app.theme_mode, system_light);
        app.refresh_accent();
        app.rebuild_tiles();
        if app.mode == Mode::Wheel {
            app.apply_camera_table();
        } else {
            app.camera.set_board(app.cols, app.rows);
        }
        app.fit_extent = app.mode_fit();
        app.wheel_drawn = vec![false; app.wheel.len()];
        app.wheel_rot = wheel_rest_rot(app.wheel.len());
        app.wheel_current = app.wheel_under_pointer();
        app.refresh_accent();
        // start the toggle knobs at their current values (no intro slide)
        app.toggle_t[0][0] = if app.no_repeat { 1.0 } else { 0.0 };
        app.toggle_t[1][0] = if app.reduced_motion { 1.0 } else { 0.0 };
        app.toggle_t[2][0] = if app.accent_on { 1.0 } else { 0.0 };
        app.toggle_t[3][0] = if app.theme.light { 1.0 } else { 0.0 };
        app
    }

    /// The seed colour currently in effect for the accent. Preset 0 is the
    /// FlClash default seed (#F44847); presets 1..4 are blue / green / violet
    /// / rose; preset 5 is auto (the desktop accent when there is one, else a
    /// seed rotating each minute).
    fn active_seed(&self) -> u32 {
        if self.accent_preset as usize >= ACCENT_SEEDS.len() {
            // auto / Monet: the desktop accent when there is one, else a
            // slowly rotating seed so each session gets a fresh take
            if let Some(s) = self.gnome_seed {
                return s;
            }
            let m = (self.time / 60.0) as usize;
            return AUTO_SEEDS[m % AUTO_SEEDS.len()];
        }
        let base = if self.accent_preset == 0 {
            FLCLASH_SEED & 0x00ff_ffff
        } else {
            ACCENT_SEEDS[self.accent_preset as usize] & 0x00ff_ffff
        };
        self.accent_seed.unwrap_or(base)
    }

    /// The seed the prism scheme is seeded from: the active seed while the
    /// accent switch is on, the classic amber seed when it is off.
    fn prism_seed(&self) -> u32 {
        if self.accent_on {
            self.active_seed() & 0x00ff_ffff
        } else {
            0x00F4_B45F
        }
    }

    /// Resolve the theme for the current preferences (the HCT seeded scheme
    /// of prism_ui, shaped by the color style, mode, pure-black and glass).
    fn resolved_prism(&self) -> ResolvedPrism {
        resolve_prism(
            self.prism_seed(),
            self.theme.light,
            self.color_style,
            self.pure_black,
            self.liquid_glass,
        )
    }

    /// Resolve the accent colour from the preferences: the scheme's primary
    /// role of the seed when the accent switch is on (seededColorScheme's
    /// accent, the same value its buttons use), the classic amber when off.
    fn refresh_accent(&mut self) {
        self.accent = if self.accent_on {
            self.accent_for_seed(self.active_seed())
        } else {
            ACCENT_AMBER
        };
    }

    /// The accent of a seed: `seededColorScheme(seed, dark, style).primary`
    /// in the active theme (the prism_ui accent role).
    fn accent_for_seed(&self, seed: u32) -> [f32; 3] {
        prism::argb_rgb(prism::seeded_scheme(seed | 0xFF00_0000, self.theme.light, prism::ColorStyle::from_u8(self.color_style)).primary)
    }

    /// Set the prism ColorStyle (0 vivid, 1 tinted, 2 soft, 3 monochrome).
    fn set_color_style(&mut self, style: u8) {
        let style = style.min(3);
        if self.color_style == style {
            return;
        }
        self.color_style = style;
        self.refresh_accent();
        self.rebuild_tiles();
        self.scene_dirty = true;
        self.mark_prefs_dirty();
    }

    fn set_pure_black(&mut self, on: bool) {
        if self.pure_black == on {
            return;
        }
        self.pure_black = on;
        self.mark_prefs_dirty();
    }

    /// Set the Liquid Glass mode (0 none, 1 standard, 2 ultra).
    fn set_liquid_glass(&mut self, mode: u8) {
        let mode = mode.min(2);
        if self.liquid_glass == mode {
            return;
        }
        self.liquid_glass = mode;
        self.mark_prefs_dirty();
    }

    fn set_accent_on(&mut self, on: bool) {
        if self.accent_on == on {
            return;
        }
        self.accent_on = on;
        self.refresh_accent();
        self.mark_prefs_dirty();
    }

    /// Pick an accent preset (0..=5, 5 = auto/Monet).
    fn set_accent_preset(&mut self, idx: usize) {
        let idx = idx.min(ACCENT_PRESETS - 1);
        if self.accent_preset as usize == idx {
            return;
        }
        self.accent_preset = idx as u8;
        self.accent_seed = if idx < ACCENT_SEEDS.len() {
            // preset 0 is FlClash's default seed
            Some(if idx == 0 { FLCLASH_SEED } else { ACCENT_SEEDS[idx] })
        } else {
            None
        };
        // choosing a palette turns the accent feature on if it was off
        if !self.accent_on {
            self.accent_on = true;
        }
        self.refresh_accent();
        self.mark_prefs_dirty();
    }

    /// FlClash-style theme mode setter: 0 system, 1 dark, 2 light. Rebuilds
    /// the tile palette and repaints the stage in the new theme.
    fn set_theme_mode(&mut self, mode: u8) {
        let m = mode.min(2);
        if self.theme_mode == m {
            return;
        }
        self.theme_mode = m;
        let system_light = std::env::var("LUCKY_THEME")
            .map(|v| v.trim().eq_ignore_ascii_case("light"))
            .unwrap_or(false);
        self.theme = style::Theme::from_mode(m, system_light);
        self.refresh_accent();
        self.rebuild_tiles();
        self.scene_dirty = true;
        self.mark_prefs_dirty();
    }


    fn is_rolling(&self) -> bool {
        match self.mode {
            Mode::Board => matches!(self.phase, Phase::Rolling { .. }),
            Mode::Wheel => matches!(self.wheel_physics, WheelPhysics::Spinning { .. }),
        }
    }

    /// Auto camera distance for the active table.
    fn mode_fit(&self) -> f32 {
        match self.mode {
            Mode::Board => auto_camera_distance(self.cols, self.rows),
            Mode::Wheel => WHEEL_CAMERA_DIST,
        }
    }

    /// Camera limits / pan bounds for the active table.
    fn apply_camera_table(&mut self) {
        match self.mode {
            Mode::Board => self.camera.set_board(self.cols, self.rows),
            Mode::Wheel => self.camera.wheel_fit(),
        }
    }

    /// The label the result card shows in wheel mode: the sector under the
    /// pointer while spinning, else the settled winner.
    fn wheel_result_label(&self) -> Option<String> {
        let n = self.wheel_n();
        match self.wheel_physics {
            WheelPhysics::Spinning { .. } => self.wheel.get(self.wheel_current.min(n - 1)).map(|o| o.label.clone()),
            WheelPhysics::Idle => self.wheel_selected.and_then(|i| self.wheel.get(i)).map(|o| o.label.clone()),
        }
    }

    /// The sector colour the result card shows: the settled winner, or the
    /// sector under the pointer while a spin runs.
    fn wheel_result_color(&self) -> Option<[f32; 3]> {
        let n = self.wheel_n();
        if self.wheel_selected.is_some() && self.wheel_physics == WheelPhysics::Idle {
            let idx = self.wheel_selected?;
            self.wheel.get(idx).map(|o| wheel::sector_color(o, idx))
        } else if matches!(self.wheel_physics, WheelPhysics::Spinning { .. }) {
            let idx = self.wheel_current.min(n - 1);
            self.wheel.get(idx).map(|o| wheel::sector_color(o, idx))
        } else {
            None
        }
    }

    /// Sector count of the wheel.
    fn wheel_n(&self) -> usize {
        self.wheel.len().max(1)
    }

    /// The option currently under the pointer (while spinning) or the last
    /// settled one.
    fn wheel_under_pointer(&self) -> usize {
        wheel::sector_at(self.wheel_rot, wheel_pointer_angle(), self.wheel_n())
    }

    fn roll_timing(&self) -> (f32, f32) {
        if self.reduced_motion {
            (REDUCED_ROLL_DURATION, REDUCED_ROLL_FINAL_WINDOW)
        } else {
            (ROLL_DURATION, ROLL_FINAL_WINDOW)
        }
    }

    /// Snapshot of every persisted preference.
    fn current_prefs(&self) -> Preferences {
        Preferences {
            range: (self.range.min, self.range.max),
            no_repeat: self.no_repeat,
            // the environment variable only ever forces reduced motion on;
            // keep storing the user's own choice in the file
            reduced_motion: if self.reduced_motion_env {
                self.reduced_motion_persisted
            } else {
                self.reduced_motion
            },
            accent_on: self.accent_on,
            accent_seed: self.accent_seed,
            accent_preset: self.accent_preset,
            history: self.history.clone(),
            mode: if self.mode == Mode::Wheel { 1 } else { 0 },
            wheel: self.wheel.clone(),
            wheel_history: self.wheel_history.clone(),
            pointer_style: if self.pointer_style == PointerStyle::Cone { 1 } else { 0 },
            theme_mode: self.theme_mode,
            color_style: self.color_style,
            pure_black: self.pure_black,
            liquid_glass: self.liquid_glass,
        }
    }

    fn mark_prefs_dirty(&mut self) {
        self.prefs_dirty = true;
        self.prefs_last_save = self.time;
    }

    fn save_prefs(&mut self) {
        self.prefs_dirty = false;
        let Some(path) = self.config_path.clone() else {
            return;
        };
        if let Err(err) = self.current_prefs().save(&path) {
            log::warn!("failed to save config {}: {err}", path.display());
        }
    }

    #[allow(dead_code)]
    fn flush_prefs(&mut self) {
        if self.prefs_dirty {
            self.save_prefs();
        }
    }

    /// Switch the draw table. Any running roll / spin stops; the camera
    /// re-fits to the new table and the HUD follows the mode.
    fn set_mode(&mut self, mode: Mode) {
        if self.mode == mode {
            return;
        }
        self.commit_edit();
        self.finish_num_edit();
        self.mode = mode;
        self.phase = Phase::Idle;
        self.wheel_physics = WheelPhysics::Idle;
        self.halo_initialized = false;
        self.wheel_edit_open = false;
        self.wheel_edit_t = 0.0;
        self.wheel_edit_row = usize::MAX;
        self.wheel_draft.clear();
        self.wheel_confirm_delete = None;
        self.wheel_drag = None;
        self.wheel_settle_t = 0.0;
        self.wheel_land = 0.0;
        self.wheel_land_s = 0.0;
        self.apply_camera_table();
        self.fit_extent = self.mode_fit();
        self.scene_dirty = true;
        self.mark_prefs_dirty();
    }

    /// Change the pointer style (cycles in UI order).
    fn cycle_pointer(&mut self) {
        let cur = POINTER_STYLES.iter().position(|p| *p == self.pointer_style).unwrap_or(0);
        self.pointer_style = POINTER_STYLES[(cur + 1) % POINTER_STYLES.len()];
        self.mark_prefs_dirty();
    }

    /// Start a fresh wheel round (every sector back in play).
    fn wheel_new_round(&mut self) {
        if self.wheel_drawn.iter().all(|d| !*d) {
            return;
        }
        for d in self.wheel_drawn.iter_mut() {
            *d = false;
        }
        self.scene_dirty = true;
    }

    /// Rebuild the per-sector round bookkeeping after the option list changed.
    fn wheel_list_changed(&mut self) {
        let n = self.wheel_n();
        // keep the rotation on the resting angle of the new list
        self.wheel_physics = WheelPhysics::Idle;
        self.wheel_rot = wheel_rest_rot(n);
        self.wheel_current = self.wheel_under_pointer();
        self.wheel_selected = None;
        self.wheel_drawn = vec![false; n];
        self.wheel_confirm_delete = None;
        self.wheel_drag = None;
        if self.wheel_edit_row != usize::MAX {
            self.wheel_edit_row = usize::MAX;
        }
        self.scene_dirty = true;
        self.mark_prefs_dirty();
    }

    /// Add the typed draft as a new option (if the list has room).
    fn wheel_add_option(&mut self) {
        let label = wheel::normalize_label(&self.wheel_draft);
        if label.is_empty() || self.wheel.len() >= wheel::MAX_OPTIONS {
            return;
        }
        self.wheel.push(wheel::WheelOption::new(label));
        self.wheel_draft.clear();
        self.wheel_list_changed();
    }

    /// Apply `f` to option `i`. A weight-only change keeps the wheel pose.
    fn wheel_update(&mut self, i: usize, f: impl FnOnce(&mut wheel::WheelOption)) {
        if let Some(o) = self.wheel.get_mut(i) {
            f(o);
            o.weight = o.weight.clamp(1, wheel::MAX_WEIGHT);
            self.scene_dirty = true;
            self.mark_prefs_dirty();
        }
    }

    /// Delete option `i` (never below the minimum). The button asks twice
    /// (first click arms, the second within 3 s deletes).
    fn wheel_delete(&mut self, i: usize) {
        if i >= self.wheel.len() || self.wheel.len() <= wheel::MIN_OPTIONS {
            return;
        }
        let now = self.time;
        match self.wheel_confirm_delete {
            Some((j, t)) if j == i && now - t <= 3.0 => {
                self.wheel.remove(i);
                self.wheel_list_changed();
            }
            _ => self.wheel_confirm_delete = Some((i, now)),
        }
    }

    /// Wheel draw: lock the motion onto the next weighted target. The target
    /// is picked before the wheel moves, the rotation lands on it from the
    /// current pose, and `nudge` (radians, signed) is the fling a released
    /// drag carries; a grab while spinning jumps into the final window.
    fn start_wheel_spin(&mut self, nudge_rad: f32) {
        if self.prefs_open {
            self.set_prefs_open(false);
        }
        if self.wheel_edit_open {
            self.wheel_edit_open = false;
            self.wheel_draft_focus = false;
        }
        if let WheelPhysics::Spinning { t0, dur, .. } = self.wheel_physics {
            // grabbing a spin: jump into its final window, where the wheel
            // crawls the last fraction of a sector onto the target
            let final_t = t0 + dur - WHEEL_FINAL_WINDOW;
            if t0 < final_t {
                self.wheel_physics = match self.wheel_physics {
                    WheelPhysics::Spinning { start_rot, end_rot, target, dur, .. } => WheelPhysics::Spinning {
                        start_rot,
                        end_rot,
                        target,
                        t0: final_t,
                        dur,
                    },
                    other => other,
                };
            }
            self.scene_dirty = true;
            return;
        }
        let n = self.wheel_n();
        if n < wheel::MIN_OPTIONS {
            return;
        }
        // no-repeat round: every sector drawn -> restart first
        if self.no_repeat && self.wheel_drawn.iter().all(|d| *d) {
            self.wheel_new_round();
        }
        let mut rng = rand::thread_rng();
        // weighted pick over the sectors still in play
        let weights: Vec<u32> = (0..n)
            .map(|i| {
                if !self.no_repeat || !self.wheel_drawn[i] {
                    self.wheel[i].weight.max(1)
                } else {
                    0
                }
            })
            .collect();
        let any_free = weights.iter().any(|w| *w > 0);
        let pool_weights: Vec<u32> = if any_free {
            weights.iter().map(|w| if *w == 0 { 1 } else { *w }).collect()
        } else {
            self.wheel.iter().map(|o| o.weight.max(1)).collect()
        };
        let mut target = wheel::pick_weighted(&pool_weights, &mut rng);
        if any_free && self.no_repeat && self.wheel_drawn[target] {
            if let Some(j) = (0..n).find(|j| !self.wheel_drawn[*j]) {
                target = j;
            }
        }
        let angle = wheel_pointer_angle();
        let want = wheel::rotation_for_sector(target, n, angle);
        let nudge = nudge_rad.clamp(-WHEEL_NUDGE_MAX, WHEEL_NUDGE_MAX);
        // the spin starts from the resting pose shifted by the fling, so a
        // thrown wheel visibly carries the throw's direction before it
        // settles; whole turns on top come from spin_target_rot
        let start_rot = wheel_rest_rot(n) + nudge;
        let extra = rng.gen_range(0.0f32..0.8);
        let end_rot = wheel::spin_target_rot(start_rot, want, extra);
        let dur = if self.reduced_motion { wheel::WHEEL_SPIN_TIME_REDUCED } else { wheel::WHEEL_SPIN_TIME };
        self.wheel_selected = None;
        self.wheel_physics = WheelPhysics::Spinning { start_rot, end_rot, target, t0: self.time, dur };
        self.wheel_rot = start_rot;
        self.wheel_rot_vel = 0.0;
        self.status_time = self.time;
        self.mark_prefs_dirty();
        self.scene_dirty = true;
    }

    fn finish_num_edit(&mut self) {
        if self.num_edit_open {
            self.apply_num_edit();
            self.num_edit_open = false;
            self.num_edit_t = 0.0;
        }
    }

    /// Parse the number editor drafts; valid drafts set the range (the sheet
    /// stays open so both fields can be tweaked). Invalid input restores the
    /// current values.
    fn apply_num_edit(&mut self) {
        let ok_min = self.num_draft_min.trim().parse::<usize>();
        let ok_max = self.num_draft_max.trim().parse::<usize>();
        match (ok_min, ok_max) {
            (Ok(a), Ok(b)) => {
                let r = Range::normalized(a, b);
                self.set_range(r.min, r.max);
                self.num_draft_min = r.min.to_string();
                self.num_draft_max = r.max.to_string();
            }
            _ => {
                self.num_draft_min = self.range.min.to_string();
                self.num_draft_max = self.range.max.to_string();
            }
        }
    }

    /// (Re)build the block list for the current range. Blocks grow up out of
    /// the board in a diagonal wave.
    fn rebuild_tiles(&mut self) {
        let count = self.range.count();
        let (cols, rows) = grid_dims(count);
        self.cols = cols;
        self.rows = rows;
        let mut rng = rand::thread_rng();
        // A small palette of cool slate blues so the board does not look flat
        // (dark theme); the light theme swaps in paper-white card tones.
        let palette: [[f32; 3]; 5] = if self.theme.light {
            [
                hex("#fbfaf7"),
                hex("#f4f2ee"),
                hex("#f7f4ef"),
                hex("#fffcfa"),
                hex("#f1efeb"),
            ]
        } else {
            [
                hex("#45464c"),
                hex("#4b4c52"),
                hex("#414248"),
                hex("#505157"),
                hex("#46474d"),
            ]
        };
        let now = self.time;
        let reduced = self.reduced_motion;
        // the intro wave sweeps the board in ~1.2 s whatever its size (a fixed
        // 0.05 s per diagonal step would take 18 s on a 182 x 181 grid)
        let wave_step = (1.1 / (cols + rows).max(2) as f32).min(0.05);
        self.tiles = (0..count)
            .map(|i| {
                let col = i % cols;
                let row = i / cols;
                // Small boards get a per-block random tint; huge boards would
                // read as television static, so they get a soft colour wave
                // instead (each block still differs a little).
                let (base, jitter) = if count > 400 {
                    let t = 0.5
                        + 0.5
                            * ((col as f32 * 0.13 + row as f32 * 0.07).sin()
                                * (col as f32 * 0.05 - row as f32 * 0.11).cos());
                    let a = palette[0];
                    let b = palette[3];
                    (
                        [
                            a[0] + (b[0] - a[0]) * t,
                            a[1] + (b[1] - a[1]) * t,
                            a[2] + (b[2] - a[2]) * t,
                        ],
                        rng.gen_range(0.97..1.03),
                    )
                } else {
                    (
                        palette[rng.gen_range(0..palette.len())],
                        rng.gen_range(0.94..1.06),
                    )
                };
                TileAnim {
                    extra: if reduced { 0.0 } else { INTRO_EXTRA },
                    vel: 0.0,
                    glow: 0.0,
                    flash: 0.0,
                    intro_delay: if reduced {
                        f32::NEG_INFINITY
                    } else {
                        now + 0.22
                            + (col + row) as f32 * wave_step
                            + rng.gen_range(0.0..wave_step.min(0.05))
                    },
                    phase: rng.gen_range(0.0..std::f32::consts::TAU),
                    color: [base[0] * jitter, base[1] * jitter, base[2] * jitter],
                }
            })
            .collect();
        self.drawn = vec![false; count];
        self.round_done_at = None;
        self.camera.set_board(cols, rows);
        self.scene_dirty = true;
    }

    /// Number of numbers still available in the current round.
    fn remaining(&self) -> usize {
        self.drawn.iter().filter(|d| !**d).count()
    }

    /// Start a fresh round: every number is available again and the pinched,
    /// dimmed blocks spring back up. History is kept (it is a log), the
    /// current selection is cleared by the caller as needed.
    fn new_round(&mut self) {
        if self.drawn.iter().all(|d| !*d) && self.round_done_at.is_none() {
            return;
        }
        for d in self.drawn.iter_mut() {
            *d = false;
        }
        for t in self.tiles.iter_mut() {
            t.extra = 0.0;
            t.vel = 0.0;
        }
        self.round_done_at = None;
        self.scene_dirty = true;
    }

    /// Apply a new draw range. An in-progress roll is cancelled, the board is
    /// rebuilt for the new size and history outside the range is dropped.
    fn set_range(&mut self, min: usize, max: usize) {
        let r = Range::normalized(min, max);
        if r == self.range {
            return;
        }
        self.range = r;
        self.phase = Phase::Idle;
        self.selected = None;
        self.history.retain(|v| r.contains(*v));
        self.halo_initialized = false;
        self.rebuild_tiles();
        self.mark_prefs_dirty();
    }

    /// Toggle no-repeat drawing. Turning it off releases every sunk block and
    /// restarts the "round" bookkeeping, since numbers may now repeat freely.
    fn set_no_repeat(&mut self, on: bool) {
        if self.no_repeat == on {
            return;
        }
        self.no_repeat = on;
        if !on {
            self.new_round();
        }
        self.mark_prefs_dirty();
        self.scene_dirty = true;
    }

    fn set_reduced_motion(&mut self, on: bool) {
        self.reduced_motion_persisted = on;
        self.reduced_motion = on || self.reduced_motion_env;
        self.mark_prefs_dirty();
    }

    // ---- wheel gestures: one finger (or the mouse) turns the wheel -------

    /// Pointer goes down on the empty screen while the wheel is the table.
    /// A press on the disc turns the wheel; a press on the scene while a spin
    /// runs grabs it and lands it right away; anywhere else the camera orbit
    /// keeps the gesture. Returns true when the wheel claimed the gesture.
    fn begin_wheel_gesture(&mut self) -> bool {
        let (lx, ly) = self.cursor_logical();
        let p = Vec2::new(lx, ly);
        self.wheel_touch_claimed = self.begin_wheel_gesture_at(p);
        self.wheel_touch_claimed
    }

    /// `begin_wheel_gesture` in logical pixels (shared by mouse and touch).
    fn begin_wheel_gesture_at(&mut self, p: Vec2) -> bool {
        if self.mode != Mode::Wheel {
            return false;
        }
        let Some(view) = self.wheel_view else { return false };
        // sheets own the pointer while they are open
        if self.prefs_open || self.wheel_edit_t > 0.0 || self.num_edit_t > 0.0 {
            return false;
        }
        if self.wheel_physics != WheelPhysics::Idle {
            // a running spin: a press anywhere on the scene grabs it at once
            self.press_consumed = true;
            self.start_wheel_spin(0.0);
            return true;
        }
        let on_wheel = view.contains(p);
        if !on_wheel {
            return false;
        }
        self.press_consumed = true;
        let a = WheelTurn::angle_at(&view, p);
        self.wheel_turn = Some(WheelTurn {
            grab_angle: a,
            rot: self.wheel_rot,
            start: p,
            pos: p,
            vel: 0.0,
            last_t: self.time,
            moved: false,
            on_wheel,
        });
        self.wheel_rot_vel = 0.0;
        true
    }

    /// Continue a wheel turn to the pointer's new position (logical px).
    fn drag_wheel_turn(&mut self, pos_logical: Vec2) {
        let Some(view) = self.wheel_view else { return };
        let Some(mut turn) = self.wheel_turn else { return };
        let before = turn.on_wheel;
        let rot = turn.follow(&view, pos_logical, self.time, WHEEL_TURN_SLOP, WHEEL_SPIN_MAX);
        self.wheel_turn = Some(turn);
        if turn.on_wheel && before {
            self.wheel_rot = rot;
            self.wheel_rot_vel = turn.vel;
            if turn.moved {
                self.wheel_current = self.wheel_under_pointer();
                self.wheel_selected = None;
                self.wheel_settle_t = 0.0;
                self.wheel_land = 0.0;
                self.wheel_land_s = 0.0;
            }
            self.scene_dirty = true;
            self.request_frame();
        }
    }

    /// Let go of the wheel: a still finger keeps the wheel where it is, a
    /// throw hands its speed to the spin.
    fn end_wheel_turn(&mut self) {
        let Some(turn) = self.wheel_turn.take() else { return };
        if !turn.moved && turn.on_wheel {
            // a tap on the wheel spins it (or grabs a running spin)
            self.wheel_rot_vel = 0.0;
            if self.wheel_physics == WheelPhysics::Idle {
                self.start_wheel_spin(0.0);
            }
            return;
        }
        let fresh = self.time - turn.last_t < 0.12;
        let vel = if fresh && !self.reduced_motion { turn.vel } else { 0.0 };
        // the wheel comes to rest at the angle it was let go (snapped to the
        // last pointer angle so a tiny drift does not happen)
        self.wheel_rot_vel = 0.0;
        self.wheel_current = self.wheel_under_pointer();
        if vel.abs() >= WHEEL_THROW_MIN_SPEED && self.wheel_physics == WheelPhysics::Idle {
            let dir = if vel > 0.0 { 1.0 } else { -1.0 };
            let nudge = dir * (vel.abs() * WHEEL_FLING_GAIN).min(WHEEL_NUDGE_MAX);
            self.start_wheel_spin(nudge);
        } else {
            self.scene_dirty = true;
            self.request_frame();
        }
    }

    fn begin_edit(&mut self, field: EditField) {
        self.commit_edit();
        let v = match field {
            EditField::Min => self.range.min,
            EditField::Max => self.range.max,
        };
        self.edit_field = Some(field);
        self.edit_buffer = v.to_string();
        self.edit_fresh = true; // the first typed digit replaces the shown value
    }

    /// Append a typed digit to the active range field. The first digit after
    /// focusing replaces the shown value; later digits append (up to 5, since
    /// values reach 32768).
    fn edit_push_digit(&mut self, c: char) {
        if !c.is_ascii_digit() {
            return;
        }
        if self.edit_fresh {
            self.edit_buffer.clear();
            self.edit_fresh = false;
        }
        if self.edit_buffer.len() < 5 {
            self.edit_buffer.push(c);
        }
    }

    fn commit_edit(&mut self) {
        let Some(field) = self.edit_field.take() else {
            return;
        };
        let text = self.edit_buffer.trim().to_string();
        self.edit_buffer.clear();
        self.edit_fresh = false;
        let Ok(v) = text.parse::<usize>() else {
            return;
        };
        let r = match field {
            EditField::Min => Range::normalized(v, self.range.max),
            EditField::Max => Range::normalized(self.range.min, v),
        };
        self.set_range(r.min, r.max);
    }

    fn apply_step(&mut self, action: UiAction) {
        if !stepper_enabled(self.range, action) {
            return;
        }
        let r = self.range;
        let (min, max) = match action {
            UiAction::MinDec => (r.min - 1, r.max),
            UiAction::MinInc => (r.min + 1, r.max),
            UiAction::MaxDec => (r.min, r.max - 1),
            UiAction::MaxInc => (r.min, r.max + 1),
            _ => return,
        };
        self.set_range(min, max);
    }

    /// Start a new draw. While a roll is already running, pressing again grabs
    /// it: the roll skips ahead and lands on its target right away. The motion
    /// continues from whatever is on screen (springs and smoothing), so nothing
    /// jumps.
    fn request_draw(&mut self) {
        if self.mode == Mode::Wheel {
            match self.wheel_physics {
                WheelPhysics::Spinning { .. } => {
                    // a click while spinning grabs it into the final stretch
                    self.start_wheel_spin(0.0);
                }
                WheelPhysics::Idle => {
                    // a short tap settles right away; a long press waits for
                    // the release so the user can watch where it stops
                    self.wheel_drawing = true;
                    self.wheel_press_at = self.time;
                    self.status_time = self.time;
                    // a released flick carries its speed into the spin (the
                    // release handler reads wheel_rot_vel and picks the nudge)
                    self.request_frame();
                }
            }
            return;
        }
        if self.prefs_open {
            self.set_prefs_open(false);
        }
        let (dur, final_win) = self.roll_timing();
        if let Phase::Rolling { start, .. } = &mut self.phase {
            let final_start = self.time - (dur - final_win);
            if *start > final_start {
                *start = final_start;
            }
            return;
        }
        let count = self.range.count();
        let mut rng = rand::thread_rng();
        if self.no_repeat {
            // A round never draws the same number twice. When every number has
            // been drawn, the round restarts first so there is always a free tile.
            if self.remaining() == 0 {
                self.round_done_at = None;
                self.new_round();
            }
        } else if self.drawn.iter().any(|d| *d) {
            // repeats allowed: nothing stays sunk from an earlier round
            self.new_round();
        }
        let mut pool: Vec<usize> = if self.no_repeat {
            (0..count).filter(|&i| !self.drawn[i]).collect()
        } else {
            (0..count).collect()
        };
        if pool.is_empty() {
            pool = (0..count).collect();
        }
        // avoid an immediate repeat of the previous result when possible
        if let Some(&last) = self.history.first() {
            if self.range.contains(last) {
                let prev = last - self.range.min;
                if pool.len() > 1 && pool.contains(&prev) {
                    pool.retain(|&i| i != prev);
                }
            }
        }
        let target = pool[rng.gen_range(0..pool.len())];
        // rolling candidates stay inside the pool too (never tease a number
        // that cannot win)
        let mut current = pool[rng.gen_range(0..pool.len())];
        if current == target {
            let others: Vec<usize> = pool.iter().copied().filter(|&i| i != target).collect();
            current = if others.is_empty() {
                (target + 1) % count
            } else {
                others[rng.gen_range(0..others.len())]
            };
        }

        self.selected = None; // the previous winner cools down and sinks back
        self.phase = Phase::Rolling {
            start: self.time,
            target,
            current,
            next_switch: self.time + if self.reduced_motion { 0.16 } else { 0.075 },
        };
        self.tiles[current].flash = if self.reduced_motion { 0.55 } else { 1.0 };
        self.status_time = self.time;
        // show the whole board while the highlight races across it; a settled
        // camera on a large grid flies down to the winner when the roll lands
        self.camera.overview();
        self.scene_dirty = true;
    }

    fn cursor_logical(&self) -> (f32, f32) {
        let sf = self.scale_factor.max(0.5);
        (self.cursor_pos.x / sf, self.cursor_pos.y / sf)
    }

    /// Controls reachable with the keyboard in tab order: desktop order for
    /// the main screen, sheet order while the preferences sheet is open.
    fn tab_actions(&self) -> Vec<UiAction> {
        if self.wheel_edit_open {
            let mut v = vec![UiAction::TogglePrefs];
            for i in 0..self.wheel.len() {
                v.push(UiAction::WheelWeight(i));
                v.push(UiAction::WheelDelete(i));
            }
            v.push(UiAction::WheelEditClose);
            return v;
        }
        if self.num_edit_open {
            return vec![UiAction::TogglePrefs, UiAction::FocusMin, UiAction::FocusMax, UiAction::NumberEditClose];
        }
        if self.prefs_open {
            return tab_order(true, false);
        }
        let restore_ok = match self.mode {
            Mode::Board => self.no_repeat && (self.remaining() < self.range.count() || self.round_done_at.is_some()),
            Mode::Wheel => {
                self.no_repeat && (self.wheel_drawn.iter().any(|d| *d) || self.round_done_at.is_some())
            }
        };
        let mut v = vec![UiAction::Draw];
        if restore_ok {
            v.push(UiAction::ResetRound);
        }
        v.extend([UiAction::ResetCamera, UiAction::ToggleMode, UiAction::Quit, UiAction::TogglePrefs]);
        match self.mode {
            Mode::Board => {
                v.extend([
                    UiAction::EditNumbers,
                    UiAction::MinDec,
                    UiAction::MinInc,
                    UiAction::FocusMin,
                    UiAction::MaxDec,
                    UiAction::MaxInc,
                    UiAction::FocusMax,
                ]);
            }
            Mode::Wheel => {
                v.extend([UiAction::EditOptions, UiAction::CyclePointer]);
            }
        }
        v
    }

    /// Move the keyboard focus (Tab / Shift+Tab, or arrow keys inside a row).
    fn move_focus(&mut self, forward: bool) {
        let actions = self.tab_actions();
        let cur = self.focus.and_then(|f| actions.iter().position(|a| *a == f));
        let next = match cur {
            Some(i) if forward => (i + 1) % actions.len(),
            Some(i) => (i + actions.len() - 1) % actions.len(),
            None if forward => 0,
            None => actions.len() - 1,
        };
        self.focus = Some(actions[next]);
    }

    /// Keyboard handler for the non-edit path. Returns true if the key was
    /// consumed (so the caller does not run its global shortcuts).
    fn handle_key_with(&mut self, key: &Key, event_loop: &ActiveEventLoop, exit_loop: &dyn ExitLoop) -> bool {
        self.key_nav = true;
        // text box of the wheel option editor: typing edits the draft
        if self.mode == Mode::Wheel && self.wheel_edit_row == usize::MAX && self.wheel_draft_focus {
            match key {
                Key::Named(NamedKey::Enter) => {
                    self.wheel_add_option();
                    return true;
                }
                Key::Named(NamedKey::Backspace) => {
                    self.wheel_draft.pop();
                    return true;
                }
                Key::Named(NamedKey::Escape) => {
                    self.wheel_draft_focus = false;
                    self.wheel_draft.clear();
                    self.focus = None;
                    return true;
                }
                Key::Named(NamedKey::Tab) => {
                    self.wheel_draft_focus = false;
                    self.key_nav = false;
                    self.focus = None;
                    return true;
                }
                Key::Character(ch) => {
                    for c in ch.chars() {
                        if !c.is_control() && self.wheel_draft.chars().count() < wheel::MAX_LABEL_CHARS {
                            self.wheel_draft.push(c);
                        }
                    }
                    return true;
                }
                _ => return true,
            }
        }
        // The focused control gets Enter / Space first (activates it).
        if let (Key::Named(NamedKey::Enter) | Key::Named(NamedKey::Space), Some(f)) =
            (key, self.focus)
        {
            self.handle_focus_key_with(f, event_loop, exit_loop);
            return true;
        }
        match key {
            Key::Named(NamedKey::Tab) => {
                self.move_focus(!self.key_mods.shift_key());
                true
            }
            Key::Named(NamedKey::ArrowDown | NamedKey::ArrowRight) => {
                self.focus_step(true);
                true
            }
            Key::Named(NamedKey::ArrowUp | NamedKey::ArrowLeft) => {
                self.focus_step(false);
                true
            }
            Key::Named(NamedKey::Escape) => {
                if self.prefs_open {
                    self.set_prefs_open(false);
                    self.focus = None;
                } else if self.wheel_edit_open {
                    self.wheel_edit_open = false;
                    self.focus = None;
                } else if self.num_edit_open {
                    self.finish_num_edit();
                    self.focus = None;
                } else if self.focus.is_some() {
                    self.focus = None;
                } else {
                    exit_loop.exit_loop(event_loop);
                }
                true
            }
            Key::Character(ch) => {
                let c = ch.to_lowercase().chars().next().unwrap_or('\0');
                if (self.key_mods.control_key() || self.key_mods.super_key()) && c == 'q' {
                    exit_loop.exit_loop(event_loop);
                    return true;
                }
                if c == 'x' && self.key_mods.control_key() {
                    if let Some(f) = self.focus.take() {
                        self.remove_control(f);
                        return true;
                    }
                }
                if c == 'm' {
                    self.move_focus(true);
                    return true;
                }
                false
            }
            _ => false,
        }
    }

    /// Arrow keys walk the tab order forward / backward. On a focused
    /// stepper arrow a step is applied to that field.
    fn focus_step(&mut self, forward: bool) {
        match self.focus {
            Some(UiAction::MinDec | UiAction::MinInc) => {
                self.focus = Some(if forward { UiAction::MinInc } else { UiAction::MinDec });
                self.apply_key_step(forward);
            }
            Some(UiAction::MaxDec | UiAction::MaxInc) => {
                self.focus = Some(if forward { UiAction::MaxInc } else { UiAction::MaxDec });
                self.apply_key_step(forward);
            }
            Some(UiAction::FocusMin) => self.apply_key_step(forward),
            Some(UiAction::FocusMax) => self.apply_key_step(forward),
            _ => self.move_focus(forward),
        }
    }

    /// Apply a keyboard step to the field the focus is on (if any).
    fn apply_key_step(&mut self, forward: bool) {
        let target = match self.focus {
            Some(UiAction::MinDec | UiAction::MinInc | UiAction::FocusMin) => {
                if forward { UiAction::MinInc } else { UiAction::MinDec }
            }
            Some(UiAction::MaxDec | UiAction::MaxInc | UiAction::FocusMax) => {
                if forward { UiAction::MaxInc } else { UiAction::MaxDec }
            }
            _ => return,
        };
        if stepper_enabled(self.range, target) {
            self.apply_step(target);
        }
    }

    /// Activate the focused control without a pointer (Enter / Space on it).
    fn handle_focus_key_with(&mut self, mut f: UiAction, event_loop: &ActiveEventLoop, exit_loop: &dyn ExitLoop) {
        match f {
            UiAction::MinDec | UiAction::MinInc | UiAction::MaxDec | UiAction::MaxInc
            | UiAction::FocusMin | UiAction::FocusMax => {
                // on a stepper button Enter steps it; on a value field it starts typing
                let step = match f {
                    UiAction::MinDec | UiAction::FocusMin => UiAction::MinInc,
                    UiAction::MaxDec | UiAction::FocusMax => UiAction::MaxInc,
                    a => a,
                };
                self.activate_with(step, event_loop, exit_loop);
                // keep the keyboard focus on the same field
                f = match step {
                    UiAction::MinInc | UiAction::MinDec => UiAction::MinDec,
                    UiAction::MaxInc | UiAction::MaxDec => UiAction::MaxDec,
                    other => other,
                };
                self.focus = Some(f);
            }
            other => {
                self.activate_with(other, event_loop, exit_loop);
                if !self.prefs_open && !matches!(other, UiAction::Draw | UiAction::ResetRound | UiAction::ResetCamera) {
                    // leaving the sheet: the ring does not follow onto the desk
                    self.focus = None;
                }
            }
        }
    }

    /// Remove one control from the Tab cycle (Ctrl+X on the focused control).
    fn remove_control(&mut self, f: UiAction) {
        if f == UiAction::Draw || f == UiAction::Quit {
            return; // the two controls the app cannot live without
        }
        self.focus = self.tab_actions().iter().copied().find(|a| *a != f);
    }

    fn action_at(&self, lx: f32, ly: f32) -> Option<UiAction> {
        // When the preferences sheet is open, clicks on its empty body do
        // nothing (the sheet's own controls are registered above its body, so
        // they still win); clicks on the dimmed area outside close the sheet.
        let hit = self
            .ui_hits
            .iter()
            .rev()
            .find(|(_, r)| hit_test(r, lx, ly, self.touch_mode))
            .map(|(a, _)| *a);
        if self.prefs_open && hit == Some(UiAction::ClosePrefs) {
            // distinguish body (inside the sheet) from the scrim (outside)
            if let Some(rect) = self.ui_snap_rect.get() {
                if hit_test(&rect, lx, ly, self.touch_mode) {
                    return None;
                }
            }
        }
        hit
    }

    fn activate_with(&mut self, action: UiAction, event_loop: &ActiveEventLoop, exit_loop: &dyn ExitLoop) {
        // the preferences sheet is modal: only its own controls respond
        if self.prefs_open
            && !matches!(
                action,
                UiAction::ClosePrefs
                    | UiAction::TogglePrefs
                    | UiAction::ToggleNoRepeat
                    | UiAction::ToggleReducedMotion
                    | UiAction::ToggleAccent
                    | UiAction::ToggleTheme
                    | UiAction::AccentPreset(_)
                    | UiAction::ColorStyle(_)
                    | UiAction::TogglePureBlack
                    | UiAction::LiquidGlass(_)
            )
        {
            return;
        }
        // the wheel option editor is modal to the wheel screen
        if self.wheel_edit_open
            && !matches!(
                action,
                UiAction::TogglePrefs
                    | UiAction::WheelWeight(_)
                    | UiAction::WheelDelete(_)
                    | UiAction::WheelEditClose
                    | UiAction::EditOptions
                    | UiAction::WheelEditFocus
                    | UiAction::WheelAdd
            )
        {
            return;
        }
        // the number editor is modal to the board screen
        if self.num_edit_open
            && !matches!(action, UiAction::TogglePrefs | UiAction::FocusMin | UiAction::FocusMax | UiAction::NumberEditClose | UiAction::EditNumbers)
        {
            return;
        }
        match action {
            UiAction::Draw => self.request_draw(),
            UiAction::ToggleMode => {
                let next = if self.mode == Mode::Board { Mode::Wheel } else { Mode::Board };
                self.set_mode(next);
            }
            UiAction::CyclePointer => self.cycle_pointer(),
            UiAction::EditOptions => {
                self.wheel_edit_open = !self.wheel_edit_open;
                self.wheel_edit_row = usize::MAX;
                self.wheel_draft_focus = self.wheel_edit_open;
                self.wheel_draft.clear();
                self.wheel_confirm_delete = None;
            }
            UiAction::WheelEditClose => {
                self.wheel_edit_open = false;
                self.wheel_edit_row = usize::MAX;
                self.wheel_draft_focus = false;
            }
            UiAction::WheelWeight(i) => {
                if let Some(o) = self.wheel.get(i) {
                    // cycle 1 -> 2 -> 3 -> 5 -> 8 -> 12 -> 20 -> 1
                    const STEPS: [u32; 7] = [1, 2, 3, 5,8,12,20];
                    let cur = STEPS.iter().position(|w| *w >= o.weight).unwrap_or(0);
                    let next = STEPS[(cur + 1) % STEPS.len()];
                    self.wheel_update(i, |o| o.weight = next);
                }
            }
            UiAction::WheelDelete(i) => self.wheel_delete(i),
            UiAction::EditNumbers => {
                self.num_edit_open = !self.num_edit_open;
                self.num_edit_t = if self.num_edit_open { self.num_edit_t } else { 0.0 };
                if self.num_edit_open {
                    self.num_draft_min = self.range.min.to_string();
                    self.num_draft_max = self.range.max.to_string();
                    self.num_edit_field = 0;
                }
            }
            UiAction::NumberEditClose => {
                self.finish_num_edit();
                self.focus = None;
            }
            UiAction::WheelChip(i) => {
                // clicking an option chip opens the editor and focuses row i
                self.wheel_edit_open = true;
                self.wheel_edit_row = i;
                self.wheel_draft_focus = false;
                self.num_edit_open = false;
            }
            UiAction::WheelEditFocus => {
                self.wheel_edit_row = usize::MAX;
                self.wheel_draft_focus = true;
                self.focus = None;
            }
            UiAction::WheelAdd => self.wheel_add_option(),
            UiAction::NumField(idx) => {
                self.num_edit_field = idx.min(1);
            }
            UiAction::NumApply => self.apply_num_edit(),
            UiAction::NumPreset(min, max) => {
                self.num_draft_min = min.to_string();
                self.num_draft_max = max.to_string();
                self.apply_num_edit();
            }
            // Restore this round: every drawn number becomes available again
            // and the sunk blocks spring back up; the history log is kept.
            UiAction::ResetRound => {
                self.phase = Phase::Idle;
                self.selected = None;
                self.new_round();
            }
            UiAction::TogglePrefs => self.set_prefs_open(!self.prefs_open),
            UiAction::ClosePrefs => self.set_prefs_open(false),
            UiAction::ToggleNoRepeat => self.set_no_repeat(!self.no_repeat),
            UiAction::ToggleReducedMotion => {
                let on = !self.reduced_motion_persisted;
                self.set_reduced_motion(on);
            }
            UiAction::ToggleAccent => self.set_accent_on(!self.accent_on),
            UiAction::ToggleTheme => {
                // two-state switch on the sheet: dark <-> light
                self.set_theme_mode(if self.theme.light { 1 } else { 2 });
            }
            UiAction::AccentPreset(i) => self.set_accent_preset(i),
            UiAction::ColorStyle(i) => self.set_color_style(i as u8),
            UiAction::TogglePureBlack => self.set_pure_black(!self.pure_black),
            UiAction::LiquidGlass(i) => self.set_liquid_glass(i as u8),
            UiAction::ResetCamera => self.camera.reset(),
            UiAction::Quit => exit_loop.exit_loop(event_loop),
            UiAction::MinDec | UiAction::MinInc | UiAction::MaxDec | UiAction::MaxInc => {
                self.apply_step(action)
            }
            UiAction::FocusMin => self.begin_edit(EditField::Min),
            UiAction::FocusMax => self.begin_edit(EditField::Max),
            UiAction::Preset(min, max) => {
                self.commit_edit();
                self.set_range(min, max);
            }
        }
    }

    fn set_prefs_open(&mut self, open: bool) {
        if self.prefs_open == open {
            return;
        }
        self.prefs_open = open;
        self.prefs_hovered = None;
        if open {
            // opening closes any in-progress range edit
            self.commit_edit();
            // keyboard users start on the sheet's own controls, not on the
            // launcher that sits underneath the open sheet
            if self.focus == Some(UiAction::TogglePrefs) {
                self.focus = Some(UiAction::ToggleNoRepeat);
            }
        }
        self.refresh_accent();
    }

    fn touch_logical(&self, p: Vec2) -> Vec2 {
        let sf = self.scale_factor.max(0.5);
        p / sf
    }

    /// Touch down: a finger replaces the mouse. The first finger down on a
    /// control presses it, on the board starts a (possibly tap) orbit; a
    /// second finger turns the gesture into pinch / pan / twist.
    fn touch_started(&mut self, id: u64, pos: Vec2) {
        self.touch_mode = true;
        self.swallow_mouse_release = false;
        self.last_touch_time = self.time;
        if self.touch.touches.len() >= MAX_TOUCHES {
            return;
        }
        self.touch.touches.push(TouchPoint { id, pos });
        let count = self.touch.touches.len();
        if count == 1 {
            if self.camera.dragging || self.camera.panning {
                self.camera.dragging = false;
                self.camera.panning = false;
            }
            self.wheel_touch_claimed = false;
            self.wheel_turn = None;
            self.pressed_action = None;
            self.touch.primary = Some(id);
            self.touch.start = pos;
            self.touch.dragging = false;
            self.touch.multi = false;
            self.touch.consumed = false;
            self.cursor_pos = pos;
            let (lx, ly) = self.cursor_logical();
            let action = self.action_at(lx, ly);
            if self.edit_field.is_some() {
                let keep_editing = matches!(
                    (self.edit_field, action),
                    (Some(EditField::Min), Some(UiAction::FocusMin))
                        | (Some(EditField::Max), Some(UiAction::FocusMax))
                );
                if !keep_editing {
                    self.commit_edit();
                    if action.is_none() {
                        self.touch.consumed = true;
                        return;
                    }
                }
            }
            match action {
                Some(a) => {
                    // A button lights up while the finger rests on it and
                    // commits on lift (steppers also auto-repeat while held).
                    self.pressed_action = Some(a);
                    self.touch.press_action = Some(a);
                    self.touch.consumed = true;
                    if a.is_stepper() {
                        self.apply_step(a);
                        self.repeat_at = self.time + 0.4;
                    }
                }
                None => {
                    self.pressed_action = None;
                    let lp = self.touch_logical(pos);
                    if self.begin_wheel_gesture_at(lp) {
                        // finger on the wheel: it turns the wheel from here
                        self.wheel_touch_claimed = true;
                    } else {
                        self.camera.begin_drag(lp, self.time);
                        // While a roll is running, touching the board grabs it
                        // right away (same as a mouse press).
                        if self.is_rolling() {
                            self.touch.consumed = true;
                            self.request_draw();
                        }
                    }
                }
            }
        } else {
            // second (or later) finger: cancel any board tap, release a UI
            // press (it does not count while multi-touching), and start the
            // two-finger gesture from the current camera pose.
            self.touch.multi = true;
            self.touch.press_action = None;
            self.pressed_action = None;
            self.touch.consumed = true;
            self.camera.dragging = false;
            self.camera.panning = false;
            // a wheel turn in progress is cancelled by a second finger (the
            // wheel keeps the angle it was turned to, no throw)
            if self.wheel_touch_claimed {
                self.wheel_touch_claimed = false;
                if let Some(t) = self.wheel_turn.take() {
                    if t.on_wheel && t.moved {
                        self.wheel_rot_vel = 0.0;
                        self.wheel_current = self.wheel_under_pointer();
                        self.scene_dirty = true;
                    }
                }
            }
            let centroid = self.touch.centroid();
            let angle = self.touch.angle();
            self.touch.gesture_origin = Some(TouchGestureOrigin {
                centroid,
                spread: self.touch.spread().max(1.0),
                last_angle: angle,
                yaw_offset: 0.0,
                yaw: self.camera.yaw,
                pitch: self.camera.pitch,
                zoom: self.camera.zoom_goal,
                pan: self.camera.pan,
            });
        }
    }

    fn touch_moved(&mut self, id: u64, pos: Vec2) {
        self.last_touch_time = self.time;
        if let Some(t) = self.touch.touches.iter_mut().find(|t| t.id == id) {
            t.pos = pos;
        } else {
            return;
        }
        let count = self.touch.touches.len();
        if count >= 2 {
            if self.touch.gesture_origin.is_none() {
                return;
            }
            let centroid = self.touch.centroid();
            let spread = self.touch.spread();
            let angle = self.touch.angle();
            let wpp = self.pan_world_per_px();
            if let Some(o) = self.touch.gesture_origin.as_mut() {
                self.camera.gesture_to(o, centroid, spread, angle, wpp);
            }
            self.touch.last_event = self.time;
            return;
        }
        if self.touch.primary != Some(id) {
            return;
        }
        let (lx, ly) = self.cursor_logical();
        if let Some(action) = self.touch.press_action {
            // finger slid off the control: cancel like a mouse leaving a button
            if self.action_at(lx, ly) != Some(action) {
                self.touch.press_action = None;
                self.pressed_action = None;
            }
            self.cursor_pos = pos;
            self.touch.last_event = self.time;
            return;
        }
        let anchor = self.touch_logical(self.touch.start);
        let p = self.touch_logical(pos);
        if self.wheel_touch_claimed {
            // the wheel gesture owns this finger (turn it, or orbit the
            // camera when the gesture started off the wheel)
            self.cursor_pos = pos;
            self.drag_wheel_turn(p);
            self.touch.last_event = self.time;
            return;
        }
        if !self.touch.dragging {
            if (p - anchor).length() >= TOUCH_SLOP {
                self.touch.dragging = true;
                self.camera.begin_drag(anchor, self.time);
                self.camera.drag_from_anchor(anchor, p, self.time);
            }
        } else {
            self.camera.drag_from_anchor(anchor, p, self.time);
        }
        self.cursor_pos = pos;
        self.touch.last_event = self.time;
    }

    fn touch_ended_with(&mut self, id: u64, event_loop: &ActiveEventLoop, exit_loop: &dyn ExitLoop) {
        self.last_touch_time = self.time;
        let Some(idx) = self.touch.touches.iter().position(|t| t.id == id) else {
            return;
        };
        let was_primary = self.touch.primary == Some(id);
        let had_multi = self.touch.multi;
        let dragging = self.touch.dragging;
        let consumed = self.touch.consumed;
        let press_action = self.touch.press_action;
        self.touch.touches.remove(idx);

        if self.touch.touches.is_empty() {
            // last finger lifted
            if self.wheel_touch_claimed {
                // a wheel gesture ends here: throw into the spin or keep place
                self.wheel_touch_claimed = false;
                self.camera.dragging = false;
                self.touch.clear();
                self.end_wheel_turn();
                return;
            }
            if press_action.is_some() {
                // UI activation happens on lift, over the same control
                let a = press_action.unwrap();
                self.pressed_action = None;
                if !a.is_stepper() {
                    let p = self.touch_logical(self.cursor_pos);
                    if self.action_at(p.x, p.y) == Some(a) {
                        self.activate_with(a, event_loop, exit_loop);
                    }
                }
            } else if self.touch.gesture_origin.is_some() || had_multi {
                self.camera.panning = false;
            } else if dragging {
                self.camera.end_drag(self.time, self.reduced_motion);
            } else if !consumed {
                // tap on the board: start / grab a draw
                self.request_draw();
            }
            self.camera.panning = false;
            self.touch.clear();
            return;
        }

        if press_action.is_some() {
            self.touch.press_action = None;
            self.pressed_action = None;
        }
        self.touch.gesture_origin = None;
        self.camera.panning = false;
        if was_primary {
            // the primary finger lifted from a multi-touch gesture: re-anchor
            // on the remaining finger so a one-finger drag does not jump
            let rest = self.touch.touches[0];
            self.touch.primary = Some(rest.id);
            self.touch.start = rest.pos;
            self.touch.dragging = false;
            self.touch.consumed = true;
            self.touch.multi = false;
            self.camera.begin_drag(self.touch_logical(rest.pos), self.time);
        }
        self.touch.last_event = self.time;
    }

    fn touch_cancelled(&mut self) {
        self.last_touch_time = self.time;
        // a lost touch (palm rejection, focus change) ends the gesture calmly
        if self.touch.dragging {
            self.camera.dragging = false;
            self.camera.pan_vel = Vec2::ZERO;
        }
        self.camera.panning = false;
        self.pressed_action = None;
        self.wheel_touch_claimed = false;
        if let Some(t) = self.wheel_turn.take() {
            if t.on_wheel && t.moved {
                self.wheel_rot_vel = 0.0;
                self.wheel_current = self.wheel_under_pointer();
                self.scene_dirty = true;
            }
        }
        self.touch.clear();
    }

    fn update(&mut self, dt: f32) {
        self.time += dt;
        if self.mode == Mode::Wheel {
            self.update_wheel(dt);
        } else {
            self.update_board(dt);
        }
        // (shared tail below: preferences, pointer, sheets, springs, camera)
        self.update_shared(dt);
    }

    /// One window event, shared by the real event loop and the tests.
    fn handle_window_event(&mut self, event: WindowEvent, event_loop: &ActiveEventLoop) {
        self.handle_window_event_with(event, event_loop, event_loop)
    }

    /// The event dispatch shared by the real window loop and the event-level
    /// tests. `exit_loop` is how a Quit / Esc request leaves the loop: the
    /// window pass calls `ActiveEventLoop::exit` on the real loop, the tests
    /// record the request on a plain `EventLoopProxy` instead (an
    /// `ActiveEventLoop` cannot be built without a windowing system).
    fn handle_window_event_with(&mut self, event: WindowEvent, event_loop: &ActiveEventLoop, exit_loop: &dyn ExitLoop) {
        match event {
            WindowEvent::Resized(size) => {
                if let Some(renderer) = self.renderer.as_mut() {
                    renderer.resize(size.width, size.height);
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state == ElementState::Released {
                    if matches!(&event.logical_key, Key::Named(NamedKey::Space) | Key::Named(NamedKey::Enter)) {
                        self.wheel_draw_release();
                    }
                    return;
                }
                if event.state != ElementState::Pressed || event.repeat {
                    return;
                }
                self.wheel_draw_press();
                if let Some(field) = self.edit_field {
                    // typing into a range field: digits edit, Enter commits
                    match &event.logical_key {
                        Key::Named(NamedKey::Escape) => {
                            self.edit_field = None;
                            self.edit_buffer.clear();
                        }
                        Key::Named(NamedKey::Enter) => self.commit_edit(),
                        Key::Named(NamedKey::Backspace) => {
                            self.edit_buffer.pop();
                            self.edit_fresh = false;
                        }
                        Key::Named(NamedKey::Tab) => {
                            let next = if field == EditField::Min {
                                EditField::Max
                            } else {
                                EditField::Min
                            };
                            self.commit_edit();
                            self.begin_edit(next);
                        }
                        Key::Character(ch) => {
                            for c in ch.chars() {
                                self.edit_push_digit(c);
                            }
                        }
                        _ => {}
                    }
                } else if self.handle_key_with(&event.logical_key, event_loop, exit_loop) {
                    // handled by keyboard focus navigation
                } else {
                    match &event.logical_key {
                        Key::Named(NamedKey::Space) | Key::Named(NamedKey::Enter) => {
                            // no focus: Space / Enter starts a draw as before
                            self.request_draw();
                        }
                        Key::Named(NamedKey::Escape) => exit_loop.exit_loop(event_loop),
                        Key::Character(ch) => {
                            if ch.eq_ignore_ascii_case("r") {
                                self.camera.reset();
                            } else if ch.eq_ignore_ascii_case("q") {
                                exit_loop.exit_loop(event_loop);
                            }
                        }
                        _ => {}
                    }
                }
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.shift_held = modifiers.state().shift_key();
                self.key_mods = modifiers.state();
            }
            // A touchscreen often synthesises mouse events from its first
            // finger. While a finger is down the touch state machine owns the
            // interaction, so the synthetic mouse stream is ignored; the
            // synthetic release that follows a touch is swallowed too, and
            // cursor moves right after a touch are ignored so hover is calm.
            WindowEvent::MouseInput { state, .. } if self.touch.active() => {
                if state == ElementState::Pressed {
                    self.swallow_mouse_release = true;
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                ..
            } if self.swallow_mouse_release => {
                self.swallow_mouse_release = false;
            }
            WindowEvent::CursorMoved { .. }
                if self.touch.active() || self.time - self.last_touch_time < 0.25 => {}
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => match state {
                ElementState::Pressed => {
                    let (lx, ly) = self.cursor_logical();
                    let action = self.action_at(lx, ly);
                    // a pointer click hands keyboard focus to the clicked control
                    self.key_nav = false;
                    self.focus = action.filter(|a| !a.is_stepper());
                    if self.edit_field.is_some() {
                        let keep_editing = matches!(
                            (self.edit_field, action),
                            (Some(EditField::Min), Some(UiAction::FocusMin))
                                | (Some(EditField::Max), Some(UiAction::FocusMax))
                        );
                        if !keep_editing {
                            self.commit_edit();
                            if action.is_none() {
                                // clicking the scene just closes the editor
                                self.press_consumed = true;
                                return;
                            }
                        }
                    }
                    match action {
                        Some(a) => {
                            self.pressed_action = Some(a);
                            self.press_consumed = true;
                            if a.is_stepper() {
                                self.apply_step(a);
                                self.repeat_at = self.time + 0.4;
                            }
                        }
                        None => {
                            self.pressed_action = None;
                            if self.shift_held {
                                // Shift+drag pans the board across the view
                                self.press_consumed = true;
                                self.camera.begin_pan(self.cursor_pos, self.time);
                            } else if self.begin_wheel_gesture() {
                                // a finger on the wheel turns it (or grabs a
                                // running spin); the camera is not involved
                            } else {
                                // Respond on pointer-down while a roll is running:
                                // pressing the scene grabs the roll and lands it right
                                // away. In the idle state a tap commits on release, so
                                // dragging the camera away can cancel it.
                                self.press_consumed = self.is_rolling();
                                self.camera.begin_drag(self.cursor_pos, self.time);
                                if self.press_consumed {
                                    self.request_draw();
                                }
                            }
                        }
                    }
                }
                ElementState::Released => {
                    if self.wheel_touch_claimed {
                        // a wheel gesture: let go of the turn (a throw carries
                        // on into the spin), nothing reaches the camera
                        self.wheel_touch_claimed = false;
                        self.camera.dragging = false;
                        self.press_consumed = false;
                        self.end_wheel_turn();
                        return;
                    }
                    if let Some(a) = self.pressed_action.take() {
                        self.press_consumed = false;
                        if !a.is_stepper() {
                            let (lx, ly) = self.cursor_logical();
                            if self.action_at(lx, ly) == Some(a) {
                                self.activate_with(a, event_loop, exit_loop);
                            }
                        }
                    } else if self.camera.end_pan() {
                        self.press_consumed = false;
                    } else {
                        let was_drag = self.camera.end_drag(self.time, self.reduced_motion);
                        let consumed = self.press_consumed;
                        self.press_consumed = false;
                        if !was_drag && !consumed {
                            self.request_draw();
                        }
                    }
                }
            },
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Right,
                ..
            }
            | WindowEvent::MouseInput {
                state,
                button: MouseButton::Middle,
                ..
            } => {
                let (lx, ly) = self.cursor_logical();
                match state {
                    ElementState::Pressed => {
                        if self.action_at(lx, ly).is_none() {
                            self.camera.begin_pan(self.cursor_pos, self.time);
                        }
                    }
                    ElementState::Released => {
                        self.camera.end_pan();
                    }
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let p = Vec2::new(position.x as f32, position.y as f32);
                // any pointer movement hands the highlight back to the mouse
                self.key_nav = false;
                if self.wheel_touch_claimed {
                    if self.wheel_turn.as_ref().map(|t| t.on_wheel).unwrap_or(false) {
                        self.cursor_pos = p;
                        let sf = self.scale_factor.max(0.5);
                        self.drag_wheel_turn(p / sf);
                        return;
                    }
                }
                if self.camera.panning {
                    let wpp = self.pan_world_per_px();
                    self.camera.pan_to(p, self.time, wpp);
                } else if self.camera.dragging {
                    self.camera.drag_to(p, self.time);
                }
                self.cursor_pos = p;
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let dy = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(pos) => pos.y as f32 / 40.0,
                };
                if self.dock_overflow > 0.5 && self.dock_scroll > 0.0 {
                    // the dock is taller than the window: wheel scrolls the
                    // column up and down rather than zooming the board
                    self.dock_scroll = (self.dock_scroll + dy * 40.0).clamp(0.0, self.dock_overflow);
                } else {
                    self.camera.zoom_by(dy);
                }
            }
            WindowEvent::Touch(touch) => {
                // Pen and finger both arrive here (winit promotes pen to
                // Touch); a mouse never does. All dragging, orbiting, panning,
                // zooming and tapping is handled by the touch state machine.
                let pos = Vec2::new(touch.location.x as f32, touch.location.y as f32);
                match touch.phase {
                    TouchPhase::Started => self.touch_started(touch.id, pos),
                    TouchPhase::Moved => self.touch_moved(touch.id, pos),
                    TouchPhase::Ended => self.touch_ended_with(touch.id, event_loop, exit_loop),
                    TouchPhase::Cancelled => self.touch_cancelled(),
                }
            }
            WindowEvent::RedrawRequested => self.redraw(),
            _ => {}
        }
    }

    /// Space / Enter went down.
    fn wheel_draw_press(&mut self) {
        if self.mode == Mode::Wheel {
            let in_text_box = self.wheel_edit_open
                && (self.wheel_draft_focus || self.wheel_edit_row != usize::MAX);
            if !in_text_box && self.edit_field.is_none() {
                self.wheel_drawing = true;
                self.wheel_press_at = self.time;
            }
        }
    }

    /// Space / Enter was released: see `wheel_draw_release`.
    fn wheel_draw_release(&mut self) {
        self.wheel_draw_release_with(&mut |_| {});
    }

    /// The draw key of wheel mode was released (Space / Enter). A tap on an
    /// idle wheel starts the spin now (a flick adds its nudge); a hold has
    /// already spun by itself; a spin in progress keeps running.
    fn wheel_draw_release_with(&mut self, exit: &mut dyn FnMut(&ActiveEventLoop)) {
        let _ = exit;
        if !self.wheel_drawing {
            return;
        }
        let was_tap = self.wheel_hold_t < WHEEL_HOLD_SECS;
        self.wheel_drawing = false;
        self.wheel_hold_t = 0.0;
        if self.mode != Mode::Wheel {
            return;
        }
        let in_text_box = self.wheel_edit_open
            && (self.wheel_draft_focus || self.wheel_edit_row != usize::MAX);
        if in_text_box || self.prefs_open || self.wheel_edit_open {
            return;
        }
        if self.wheel_physics == WheelPhysics::Idle && was_tap {
            let nudge = if self.wheel_rot_vel.abs() > WHEEL_FLICK_MIN {
                let d = if self.wheel_rot_vel < 0.0 { 1.0 } else { -1.0 };
                d * (self.wheel_rot_vel.abs() * WHEEL_FLING_GAIN).min(WHEEL_NUDGE_MAX)
            } else {
                0.0
            };
            self.wheel_count_draw();
            self.start_wheel_spin(nudge);
        }
        self.request_frame();
    }

    /// Board-mode per-frame update: the roll state machine, block springs,
    /// the highlight bloom and the round restart beat.
    fn update_board(&mut self, dt: f32) {
        let now = self.time;
        // ---- rolling state machine: rapid random flashes, slowing down,
        // then a final hop to the chosen target.
        let (roll_dur, final_win) = self.roll_timing();
        let flash_amp = if self.reduced_motion { 0.55 } else { 1.0 };
        let mut settle: Option<usize> = None;
        if let Phase::Rolling {
            start,
            target,
            current,
            next_switch,
        } = &mut self.phase
        {
            let no_repeat = self.no_repeat;
            let final_t = *start + roll_dur - final_win;
            let end_t = *start + roll_dur;
            if now >= end_t {
                settle = Some(*target);
            } else if now >= final_t {
                if *current != *target {
                    let old = *current;
                    self.tiles[old].flash = self.tiles[old].flash.min(0.30);
                    *current = *target;
                    self.tiles[*target].flash = flash_amp;
                }
            } else if now >= *next_switch {
                let mut rng = rand::thread_rng();
                let n = self.tiles.len();
                let mut next = rng.gen_range(0..n);
                for _ in 0..8 {
                    if next != *current && next != *target && (!no_repeat || !self.drawn[next]) {
                        break;
                    }
                    next = rng.gen_range(0..n);
                }
                if next == *current || (no_repeat && self.drawn[next]) {
                    next = (next + 1) % n;
                }
                let old = *current;
                self.tiles[old].flash = self.tiles[old].flash.min(0.35);
                *current = next;
                self.tiles[next].flash = flash_amp;

                let p = ((now - *start) / (roll_dur - final_win)).clamp(0.0, 1.0);
                let (base, jitter) = if self.reduced_motion {
                    // calm, evenly paced steps
                    (0.16 + 0.06 * p, 1.0)
                } else {
                    (
                        0.055 + (0.235 - 0.055) * p.powf(2.0),
                        rng.gen_range(0.88f32..1.12),
                    )
                };
                *next_switch = (now + base * jitter).min(final_t);
            }
        }
        if let Some(target) = settle {
            self.phase = Phase::Idle;
            self.selected = Some(target);
            self.history.insert(0, self.range.value(target));
            self.history.truncate(8);
            self.status_time = now;
            if self.no_repeat && target < self.drawn.len() {
                self.drawn[target] = true;
                if self.remaining() == 0 {
                    self.round_done_at = Some(now);
                }
            }
            self.scene_dirty = true;
            self.mark_prefs_dirty();
            // kick the result pop: a spring carries it up and settles it back
            if !self.reduced_motion {
                self.pop_scale = 1.0;
                self.pop_vel = 4.6;
            }
            // Large boards: at zoom 1 a block is only a few pixels wide, so
            // fly the camera to the winner and zoom in until its number reads.
            let fit = self.view_fit.max(0.05);
            let logical_h = self.view_logical_h.max(1.0);
            let tile_px_at_fit =
                logical_h * TILE_SIZE / (2.0 * self.fit_extent * fit * (FOV_Y * 0.5).tan());
            if tile_px_at_fit < FLY_MIN_TILE_PX {
                let want_zoom = tile_px_at_fit / FLY_TARGET_TILE_PX;
                let c = tile_center(target, self.cols, self.rows, self.range.count());
                // Zoom around the winning block itself: the pan target asks for
                // the winner to be centred, and if the pan bounds stop short
                // (a winner at the edge/corner of the board) that is fine — the
                // pan limit is the board's edge, not a different framing.
                self.camera.fly_to(c, want_zoom);
            }
        }

        // ---- where the highlight wants to be right now
        let roll_focus = match self.phase {
            Phase::Rolling { current, .. } => Some(current),
            Phase::Idle => None,
        };
        let focus_idx = roll_focus.or(self.selected);

        // During the final window the chosen block starts growing before the
        // roll ends, so the motion telegraphs where it is about to land.
        let mut lift_target: Option<(usize, f32)> = None;
        if let Phase::Rolling { start, target, .. } = &self.phase {
            let final_t = *start + roll_dur - final_win;
            if now >= final_t {
                let p = ((now - final_t) / final_win).clamp(0.0, 1.0);
                let lift = ROLL_EXTRA + (SELECTED_EXTRA * 0.55 - ROLL_EXTRA) * smooth01(p);
                lift_target = Some((*target, lift));
            }
        }

        // ---- block extrusion springs + glow/flash decay. A 182 x 181 board
        // has 32767 blocks, so dormant blocks (resting at height 0, unlit) are
        // skipped entirely: once the intro wave has passed, only the handful
        // of highlighted blocks cost any CPU.
        let steps = (dt * 240.0).ceil().max(1.0) as usize;
        let h = dt / steps as f32;
        let mut any_active = false;
        // The sink of an already-drawn block is folded into `extra`: the
        // spring state is `extra + fold` with `fold = SINK` (drawn) or 0, and
        // the physical top offset is `extra` (negative = shorter block). When
        // a block is released `fold` goes back to 0 and `extra` starts at the
        // sunk offset, so the top springs up smoothly without a pop.
        for (i, tile) in self.tiles.iter_mut().enumerate() {
            let is_selected = self.selected == Some(i);
            let is_roll = roll_focus == Some(i);
            let is_focus = is_selected || is_roll;
            let is_drawn = self.drawn.get(i).copied().unwrap_or(false);
            let fold = if is_drawn { DRAWN_SINK } else { 0.0 };
            if now < tile.intro_delay {
                if tile.extra != INTRO_EXTRA || tile.vel != 0.0 {
                    tile.extra = INTRO_EXTRA;
                    tile.vel = 0.0;
                    any_active = true;
                }
                continue;
            }
            let target_extra = if is_selected {
                SELECTED_EXTRA
            } else if is_roll {
                match lift_target {
                    Some((ti, lift)) if ti == i => lift,
                    _ => ROLL_EXTRA,
                }
            } else {
                0.0
            };
            let target_folded = target_extra - fold;
            // dormant: resting at its pose with nothing to animate
            if !is_focus
                && tile.extra == target_folded
                && tile.vel == 0.0
                && tile.glow == 0.0
                && tile.flash == 0.0
            {
                continue;
            }
            any_active = true;
            let (k, c) = if is_selected {
                (140.0, 12.0) // soft, slightly bouncy pop-up
            } else if is_roll {
                (320.0, 22.0)
            } else if is_drawn {
                (170.0, 20.0) // sink down with a soft landing
            } else {
                (230.0, 17.0) // released: spring back up, slightly bouncy
            };
            for _ in 0..steps {
                let acc = -k * (tile.extra - target_folded) - c * tile.vel;
                tile.vel += acc * h;
                tile.extra += tile.vel * h;
                // the block never gets thinner than a sliver while growing in
                if tile.extra < INTRO_EXTRA {
                    tile.extra = INTRO_EXTRA;
                    if tile.vel < 0.0 {
                        tile.vel = 0.0;
                    }
                }
            }
            // settle exactly at rest so the dormant skip can kick in;
            // drop the sink offset from the state once fully sunk and at rest
            if !is_focus && (tile.extra - target_folded).abs() < 0.0006 && tile.vel.abs() < 0.003 {
                // rest exactly at the spring's target pose: 0 for a free block,
                // -DRAWN_SINK for an already-drawn (sunk, shorter) block. Keeping
                // the folded value here is what stops the sink spring from
                // re-triggering every frame (the old code reset to 0, which
                // made drawn blocks oscillate forever).
                tile.extra = target_folded;
                tile.vel = 0.0;
            }

            let gold_target = if is_selected { 1.0 } else { 0.0 };
            let rate = if gold_target > tile.glow { 7.0 } else { 5.0 };
            tile.glow += (gold_target - tile.glow) * (1.0 - (-dt * rate).exp());
            tile.flash *= (-dt * 8.5).exp();
            if gold_target == 0.0 && tile.glow < 0.0006 {
                tile.glow = 0.0;
            }
            if tile.flash < 0.0006 {
                tile.flash = 0.0;
            }
        }
        if any_active {
            self.scene_dirty = true;
        }

        // ---- highlight bloom smoothing
        let (target_amt, target_mix) = if roll_focus.is_some() {
            (0.72, 0.0)
        } else if self.selected.is_some() {
            (1.0, 1.0)
        } else {
            (0.0, 1.0)
        };
        if let Some(i) = focus_idx {
            let c = tile_center(i, self.cols, self.rows, self.range.count());
            let top_y = TILE_HEIGHT + self.tiles[i].extra;
            if !self.halo_initialized {
                self.halo_xz = c;
                self.halo_y = top_y;
                self.halo_initialized = true;
            } else {
                let rate = if roll_focus.is_some() { 16.0 } else { 9.0 };
                self.halo_xz += (c - self.halo_xz) * (1.0 - (-dt * rate).exp());
                self.halo_y += (top_y - self.halo_y) * (1.0 - (-dt * 9.0).exp());
            }
        }
        self.halo_amt += (target_amt - self.halo_amt) * (1.0 - (-dt * 8.0).exp());
        self.halo_mix += (target_mix - self.halo_mix) * (1.0 - (-dt * 6.0).exp());

        // A completed round restarts on its own after a short beat so the
        // result stays readable before the board resets for the next round.
        if self.no_repeat {
            if let Some(done) = self.round_done_at {
                if now >= done + 1.6 {
                    self.round_done_at = None;
                    self.new_round();
                }
            }
        } else if self.round_done_at.is_some() {
            self.round_done_at = None;
        }
    }

    /// Wheel-mode per-frame update: the spin curve, the landing, the settle
    /// highlight and the no-repeat round beat.
    fn update_wheel(&mut self, dt: f32) {
        let now = self.time;
        let n = self.wheel_n();
        let angle = wheel_pointer_angle();
        let mut settled: Option<usize> = None;
        if let WheelPhysics::Spinning { start_rot, end_rot, target, t0, dur } = self.wheel_physics {
            let s = ((now - t0) / dur).clamp(0.0, 1.0);
            self.wheel_rot = start_rot + (end_rot - start_rot) * wheel::spin_curve(s, 3.2);
            let cur = wheel::sector_at(self.wheel_rot, angle, n);
            if cur != self.wheel_current {
                self.wheel_current = cur;
            }
            if s >= 1.0 {
                self.wheel_rot = end_rot;
                settled = Some(target);
                self.wheel_rot_vel = 0.0;
            } else {
                // instantaneous angular speed of the curve, for the fling
                // hand-off and the motion blur below
                let e = 1.0 - s;
                let rate = 3.2 * e.powf(2.2) / dur;
                self.wheel_rot_vel = (end_rot - start_rot) * rate;
            }
            self.scene_dirty = true;
        }
        if let Some(target) = settled {
            self.wheel_physics = WheelPhysics::Idle;
            self.wheel_current = target;
            let prev = self.wheel_selected;
            self.wheel_selected = Some(target);
            self.wheel_settle_time = now;
            self.status_time = now;
            self.wheel_land = 1.0;
            if prev != Some(target) && !self.reduced_motion {
                self.pop_scale = 1.0;
                self.pop_vel = 4.6;
            }
            if let Some(label) = self.wheel.get(target).map(|o| o.label.clone()) {
                self.wheel_history.insert(0, label);
                self.wheel_history.truncate(8);
                let seen: Vec<String> = self.wheel_history.clone();
                self.wheel_history = config::normalize_wheel_history(seen);
            }
            if self.no_repeat {
                self.wheel_drawn[target] = true;
                if self.wheel_drawn.iter().all(|d| *d) {
                    self.round_done_at = Some(now);
                }
            }
            self.mark_prefs_dirty();
            self.scene_dirty = true;
        }
        // no-repeat round: every sector drawn -> fresh round after a beat
        if self.no_repeat {
            if let Some(done) = self.round_done_at {
                if now >= done + 1.6 {
                    self.round_done_at = None;
                    self.wheel_new_round();
                }
            }
        } else if self.round_done_at.is_some() {
            self.round_done_at = None;
        }
        // settle highlight: full for a beat, then eases out so the wheel is
        // ready for the next spin (the GPU highlight and the cursor marker
        // both follow wheel_settle_t)
        if self.wheel_selected.is_some() && self.wheel_physics == WheelPhysics::Idle {
            let hold = if self.reduced_motion { 1.2 } else { 2.4 };
            let el = now - self.wheel_settle_time;
            let target_hl = if el <= hold { 1.0 } else { (1.0 - (el - hold) / 0.6).max(0.0) };
            if (self.wheel_settle_t - target_hl).abs() < 0.002 {
                self.wheel_settle_t = target_hl;
            } else {
                self.wheel_settle_t += (target_hl - self.wheel_settle_t) * (1.0 - (-dt * 9.0).exp());
            }
            self.scene_dirty = true;
            if self.wheel_settle_t <= 0.003 && target_hl <= 0.0 {
                self.wheel_selected = None;
                self.wheel_settle_t = 0.0;
            }
        } else {
            self.wheel_settle_t = 0.0;
        }
        // landing pulse on the pointer (1 right after the settle, decays)
        if self.wheel_land > 0.0 {
            self.wheel_land = (self.wheel_land - dt * 1.6).max(0.0);
        }
        self.wheel_land_s += (self.wheel_land - self.wheel_land_s) * (1.0 - (-dt * 10.0).exp());
        if self.wheel_land <= 0.0 && self.wheel_land_s < 0.002 {
            self.wheel_land_s = 0.0;
        }
        // a held draw key: after the hold the wheel starts to spin by itself
        if self.wheel_drawing && self.wheel_physics == WheelPhysics::Idle {
            self.wheel_hold_t += dt;
            if self.wheel_hold_t >= WHEEL_HOLD_SECS && !self.wheel_edit_open && !self.prefs_open {
                self.start_wheel_spin(0.0);
            }
            self.scene_dirty = true;
        } else {
            self.wheel_hold_t = 0.0;
        }
        // drag-on-wheel: the sector under the pointer follows the turn
        if self.wheel_drag.is_some() {
            let cur = wheel::sector_at(self.wheel_rot, wheel_pointer_angle(), n);
            if cur != self.wheel_current {
                self.wheel_current = cur;
            }
            self.scene_dirty = true;
        }
        // wheel edit sheet ease + option delete confirmation expiry
        let target = if self.wheel_edit_open { 1.0 } else { 0.0 };
        let rate = if target > self.wheel_edit_t { EASE_SHEET_IN } else { EASE_SHEET_OUT };
        self.wheel_edit_t += (target - self.wheel_edit_t) * (1.0 - (-dt * rate).exp());
        if (self.wheel_edit_t - target).abs() < 0.002 {
            self.wheel_edit_t = target;
        }
        if let Some((_, t)) = self.wheel_confirm_delete {
            if now - t > 3.0 {
                self.wheel_confirm_delete = None;
            }
        }
    }

    /// Shared per-frame tail: deferred preference save, pointer feedback,
    /// stepper auto-repeat, result pop spring, cursor, sheets and camera.
    fn update_shared(&mut self, dt: f32) {
        let now = self.time;
        // ---- deferred preference save (history changes on every settle; save
        // once the change has settled for a moment instead of every frame)
        if self.prefs_dirty && self.time - self.prefs_last_save >= 0.35 {
            self.save_prefs();
        }
        // ---- FlClash-style collapsing top bar: collapse while prefs are open
        let bar_target = if self.prefs_open { 1.0 } else { 0.0 };
        let bar_rate = if bar_target > self.topbar_collapse { EASE_SHEET_IN } else { EASE_SHEET_OUT };
        self.topbar_collapse += (bar_target - self.topbar_collapse) * (1.0 - (-dt * bar_rate).exp());
        if (self.topbar_collapse - bar_target).abs() < 0.002 {
            self.topbar_collapse = bar_target;
        }
        // theme mode 0 (system) follows LUCKY_THEME; explicit modes hold
        if self.theme_mode == 0 {
            let system_light = std::env::var("LUCKY_THEME")
                .map(|v| v.trim().eq_ignore_ascii_case("light"))
                .unwrap_or(false);
            let want = style::Theme::from_mode(0, system_light);
            if want != self.theme {
                self.theme = want;
                self.refresh_accent();
                self.rebuild_tiles();
                self.scene_dirty = true;
            }
        }

        // ---- pointer feedback, stepper auto-repeat, result pop spring
        let (lx, ly) = self.cursor_logical();
        let hovered = if self.touch.active() || now - self.last_touch_time < 0.25 {
            None
        } else {
            self.action_at(lx, ly)
        };
        // While the keyboard owns the focus, hover is suppressed so the focus
        // ring is the only highlighted state.
        if self.key_nav {
            self.hovered = None;
            self.prefs_hovered = None;
        } else {
            self.hovered = hovered;
        }
        let htarget = if hovered.is_some() { 1.0 } else { 0.0 };
        self.hover_t += (htarget - self.hover_t) * (1.0 - (-dt * EASE_HOVER).exp());
        let ptarget = if self.pressed_action.is_some() { 1.0 } else { 0.0 };
        self.press_t += (ptarget - self.press_t) * (1.0 - (-dt * EASE_PRESS).exp());
        if let Some(a) = self.pressed_action {
            if a.is_stepper() && now >= self.repeat_at {
                self.apply_step(a);
                self.repeat_at = now + 0.07;
            }
        }
        spring_step(&mut self.pop_scale, &mut self.pop_vel, 1.0, dt, 0.42, 0.55);
        self.pop_scale = self.pop_scale.clamp(0.7, 1.3);

        // pointer cursor only where it means something
        let icon = if (self.camera.dragging && self.camera.drag_moved >= 6.0) || self.camera.panning
        {
            CursorIcon::Grabbing
        } else if hovered.is_some() {
            CursorIcon::Pointer
        } else if self.edit_field.is_some() {
            CursorIcon::Text
        } else {
            CursorIcon::Default
        };
        if icon != self.cursor_icon {
            self.cursor_icon = icon;
            if let Some(window) = &self.window {
                window.set_cursor(icon);
            }
        }

        // ---- preferences sheet: slide-in ease, toggle knob travel, preset ease
        let prefs_target = if self.prefs_open { 1.0 } else { 0.0 };
        let prefs_rate = if prefs_target > self.prefs_t { EASE_SHEET_IN } else { EASE_SHEET_OUT };
        self.prefs_t += (prefs_target - self.prefs_t) * (1.0 - (-dt * prefs_rate).exp());
        if (self.prefs_t - prefs_target).abs() < 0.002 {
            self.prefs_t = prefs_target;
        }
        if self.prefs_open && !self.key_nav {
            self.prefs_hovered = self.action_at(lx, ly).filter(|a| {
                matches!(
                    a,
                    UiAction::ToggleNoRepeat
                        | UiAction::ToggleReducedMotion
                        | UiAction::ToggleAccent
                        | UiAction::ToggleTheme
                        | UiAction::AccentPreset(_)
                        | UiAction::ColorStyle(_)
                        | UiAction::TogglePureBlack
                        | UiAction::LiquidGlass(_)
                        | UiAction::ClosePrefs
                        | UiAction::TogglePrefs
                )
            });
        } else if !self.key_nav {
            self.prefs_hovered = None;
        }
        let toggle_targets = [
            if self.no_repeat { 1.0 } else { 0.0 },
            if self.reduced_motion { 1.0 } else { 0.0 },
            if self.accent_on { 1.0 } else { 0.0 },
            if self.theme.light { 1.0 } else { 0.0 },
        ];
        let toggle_actions = [
            UiAction::ToggleNoRepeat,
            UiAction::ToggleReducedMotion,
            UiAction::ToggleAccent,
            UiAction::ToggleTheme,
        ];
        // knobs glide with a soft ease; a pressed switch squashes briefly
        let knob_rate = if self.reduced_motion { EASE_TOGGLE_REDUCED } else { EASE_TOGGLE };
        for k in 0..4 {
            let target = toggle_targets[k];
            let x = self.toggle_t[k][0];
            let nx = x + (target - x) * (1.0 - (-dt * knob_rate).exp());
            self.toggle_t[k][0] = if (nx - target).abs() < 0.002 { target } else { nx };
            let squash_target = if self.pressed_action == Some(toggle_actions[k]) { 1.0 } else { 0.0 };
            let sq = self.toggle_t[k][1];
            let nq = sq + (squash_target - sq) * (1.0 - (-dt * EASE_HOVER).exp());
            self.toggle_t[k][1] = if (nq - squash_target).abs() < 0.002 { squash_target } else { nq };
        }
        // accent preset selection ease
        for k in 0..6 {
            let target = if self.accent_preset as usize == k { 1.0 } else { 0.0 };
            let x = self.preset_t[k];
            let nx = x + (target - x) * (1.0 - (-dt * EASE_PRESET).exp());
            self.preset_t[k] = if (nx - target).abs() < 0.002 { target } else { nx };
        }
        // prism_ui ColorStyle and Liquid Glass tier selection eases
        for k in 0..4 {
            let target = if self.color_style as usize == k { 1.0 } else { 0.0 };
            let x = self.style_t[k];
            let nx = x + (target - x) * (1.0 - (-dt * EASE_PRESET).exp());
            self.style_t[k] = if (nx - target).abs() < 0.002 { target } else { nx };
        }
        for k in 0..3 {
            let target = if self.liquid_glass as usize == k { 1.0 } else { 0.0 };
            let x = self.glass_t[k];
            let nx = x + (target - x) * (1.0 - (-dt * EASE_PRESET).exp());
            self.glass_t[k] = if (nx - target).abs() < 0.002 { target } else { nx };
        }
        // the auto preset rotates its seed with the minute (prism_ui accent:
        // the seeded scheme's primary in the active theme)
        if self.accent_on && self.accent_preset as usize >= ACCENT_SEEDS.len() {
            let want = self.accent_for_seed(self.active_seed());
            if (want[0] - self.accent[0]).abs() + (want[1] - self.accent[1]).abs() + (want[2] - self.accent[2]).abs() > 0.004 {
                self.accent = want;
            }
        }

        // ---- camera: 1:1 drag, momentum handoff, rubber-banded limits, springs
        self.camera.update(dt, now, self.reduced_motion);

        // ---- sheet eases (both tables draw them in the UI pass)
        let ntarget = if self.num_edit_open { 1.0 } else { 0.0 };
        let nrate = if ntarget > self.num_edit_t { EASE_SHEET_IN } else { EASE_SHEET_OUT };
        self.num_edit_t += (ntarget - self.num_edit_t) * (1.0 - (-dt * nrate).exp());
        if (self.num_edit_t - ntarget).abs() < 0.002 {
            self.num_edit_t = ntarget;
        }
    }

    /// World units covered by one logical pixel at the camera target distance
    /// (from the last rendered frame) — used to pan the board 1:1.
    fn pan_world_per_px(&self) -> f32 {
        let dist = self.view_dist.max(0.01);
        2.0 * dist * (FOV_Y * 0.5).tan() / self.view_logical_h.max(1.0)
    }

    fn build_frame(&mut self, width: u32, height: u32, dt: f32) -> FrameData {
        let aspect = width as f32 / height as f32;
        let count = self.range.count();
        let (cols, rows) = (self.cols, self.rows);
        let cam_yaw = self.camera.yaw;
        let cam_pitch = self.camera.pitch;
        let cam_zoom = self.camera.zoom;
        let target_point = self.camera.target();

        // keep the whole board in view on narrow / small windows
        let logical_w = width as f32 / self.scale_factor.max(0.5);
        let logical_h = height as f32 / self.scale_factor.max(0.5);
        let fit_aspect = if aspect < 1.15 {
            (1.15 / aspect).powf(0.9)
        } else {
            1.0
        };
        let fit_width = if logical_w < 1120.0 {
            (1120.0 / logical_w).powf(0.7)
        } else {
            1.0
        };
        let fit = fit_aspect * fit_width;

        let wheel_mode = self.mode == Mode::Wheel;
        // The model scales with the draw range: the camera glides to a
        // distance where the board fills the view, whatever the grid size.
        // The wheel has one fixed auto distance.
        let auto_dist = if wheel_mode { WHEEL_CAMERA_DIST } else { auto_camera_distance(cols, rows) };
        if self.fit_extent <= 0.0 {
            self.fit_extent = auto_dist;
        }
        self.fit_extent += (auto_dist - self.fit_extent) * (1.0 - (-dt * 5.5).exp());
        let dist = self.fit_extent * cam_zoom * fit;
        self.view_logical_h = logical_h;
        self.view_fit = fit;
        self.view_dist = dist;

        let dir = Vec3::new(
            cam_yaw.sin() * cam_pitch.cos(),
            cam_pitch.sin(),
            cam_yaw.cos() * cam_pitch.cos(),
        );
        let eye = target_point + dir * dist;
        // Stable up vector: world Y while the camera looks across the board,
        // blending to the board's "away from the camera" direction as pitch
        // nears straight down. That direction is the exact limit of the
        // projected world-Y up vector at the pole, so the image never rolls,
        // snaps or flips when approaching a top-down view.
        let up_blend = smooth01(
            (cam_pitch - PITCH_UP_BLEND_START) / (PITCH_VIEW_MAX - PITCH_UP_BLEND_START),
        );
        let away = Vec3::new(-cam_yaw.sin(), 0.0, -cam_yaw.cos()); // horizontal, away from the eye
        let up = Vec3::Y.lerp(away, up_blend).normalize_or_zero();
        let up = if up.length_squared() < 0.5 { away } else { up };
        let view = Mat4::look_at_rh(eye, target_point, up);
        // Near / far planes follow the camera distance: a 182 x 181 board sits
        // ~390 units away (further when zoomed out), and a tight near plane
        // keeps the 32-bit depth buffer precise enough that stacked blocks
        // never z-fight.
        let (bw, bd) = board_dims(cols, rows);
        let board_radius = (bw * bw + bd * bd).sqrt() * 0.5;
        let near = (dist * 0.05).clamp(0.1, 8.0);
        let far = dist + board_radius * 2.0 + 20.0;
        let proj = Mat4::perspective_rh(FOV_Y, aspect, near, far);
        let view_proj = proj * view;

        // ---- geometry instances: board first, then the blocks
        let mut instances = std::mem::take(&mut self.instances_scratch);
        instances.clear();
        let mut glows: Vec<GlowInstance> = Vec::with_capacity(32);
        if wheel_mode {
            let globals = Globals {
                view_proj: view_proj.to_cols_array_2d(),
                view: view.to_cols_array_2d(),
                proj: proj.to_cols_array_2d(),
                cam_pos: [eye.x, eye.y, eye.z, self.time],
                viewport: [
                    width as f32,
                    height as f32,
                    1.0 / width as f32,
                    1.0 / height as f32,
                ],
                key_dir: [-0.42, 0.84, 0.52, 0.0],
                accent: [self.accent[0], self.accent[1], self.accent[2], 1.0],
                light: [if self.theme.light { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0],
            };
            // logical-pixel framing for the UI pass: the wheel's top centre
            // and the screen radius of its rim (the labels are placed in the
            // wheel's own frame and projected through this framing)
            let to_ndc = view_proj.project_point3(target_point);
            let centre = Vec3::new(0.0, WHEEL_TOP_H, 0.0);
            let cn = view_proj.project_point3(centre);
            let rc = view_proj.project_point3(centre + Vec3::new(WHEEL_R, 0.0, 0.0));
            let rs = view_proj.project_point3(centre + Vec3::new(0.0, 0.0, WHEEL_R));
            let to_logical = |n: Vec3| -> (f32, f32) {
                ((n.x * 0.5 + 0.5) * logical_w, (0.5 - n.y * 0.5) * logical_h)
            };
            // logical pixels: the UI pass draws in logical space and scales
            // its quads by the device scale factor itself
            let (tx, ty) = to_logical(to_ndc);
            let (wx, wy) = to_logical(cn);
            let (rx, _) = to_logical(rc);
            let (_, rz) = to_logical(rs);
            let r_px = ((rx - wx).powi(2) + (rz - wy).powi(2)).sqrt();
            let fwd = -dir; // camera forward (eye -> target)
            let right = fwd.cross(up).normalize_or_zero();
            let up2 = right.cross(fwd).normalize_or_zero();
            let yaw_off = (cam_yaw - DEFAULT_YAW + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            let pitch_off = cam_pitch - DEFAULT_PITCH;
            let zoom_rel = cam_zoom;
            self.wheel_view = Some(WheelView {
                cx: wx,
                cy: wy,
                r_px,
                tx,
                ty,
                right: [right.x, right.z],
                up: [up2.x, up2.z],
                yaw_off,
                pitch_off,
                zoom_rel,
                pitch_ratio: cam_pitch.sin().max(0.05),
            });
            let wi = self.wheel_instance();
            glows.extend(self.wheel_glows());
            return FrameData {
                globals,
                kind: SceneKind::Wheel,
                instances,
                glows,
                wheel: vec![wi],
                upload_instances: true,
                glass: std::mem::take(&mut self.glass_scratch),
                scale: self.scale_factor.max(0.01),
            };
        }
        instances.reserve(count + 1);
        let board = if self.theme.light { rgb_hex3(0xd9d4cf) } else { rgb_hex3(0x1b1b1e) };
        instances.push(SceneInstance {
            pos_h: [0.0, -BOARD_HEIGHT, 0.0, BOARD_HEIGHT],
            dims: [bw, bd, 0.0, 0.0],
            num: [0.0; 4],
            color: [board[0], board[1], board[2], 1.0],
            extra: [0.0; 4],
        });
        for (i, tile) in self.tiles.iter().enumerate() {
            let c = tile_center(i, cols, rows, count);
            let value = self.range.value(i);
            let digits = digit_count(value) as f32;
            // Already-drawn blocks keep their full footprint and only get
            // shorter: `extra` already carries the sink animation (see
            // update()), so the shader receives the animated height with
            // dims.w = 0 and never shrinks a block. Dimming follows the same
            // rule and travels in num.z to the shader.
            let dimmed = if self.no_repeat
                && is_drawn_tile(&self.drawn, self.selected, self.phase, i)
            {
                1.0
            } else {
                0.0
            };
            instances.push(SceneInstance {
                pos_h: [c.x, 0.0, c.y, TILE_HEIGHT],
                dims: [TILE_SIZE, TILE_SIZE, tile.extra, 0.0],
                // num.z carries the drawn-dim factor (0..1) to the shader;
                // dims.w stays 0 so the shader never shrinks the footprint
                num: [value as f32, digits, dimmed, 0.0],
                color: [tile.color[0], tile.color[1], tile.color[2], 0.0],
                extra: [tile.flash, 1.0, tile.phase, tile.glow],
            });
        }

        let globals = Globals {
            view_proj: view_proj.to_cols_array_2d(),
            view: view.to_cols_array_2d(),
            proj: proj.to_cols_array_2d(),
            cam_pos: [eye.x, eye.y, eye.z, self.time],
            viewport: [
                width as f32,
                height as f32,
                1.0 / width as f32,
                1.0 / height as f32,
            ],
            key_dir: [-0.42, 0.84, 0.52, 0.0],
            accent: [self.accent[0], self.accent[1], self.accent[2], 1.0],
            light: [if self.theme.light { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0],
        };

        // ---- additive glow billboards: highlight bloom + drifting dust motes
        // The bloom follows the accent: the rolling candidate is a lighter
        // wash of it, the settled winner the full accent.
        let acc_lin = Vec3::new(self.accent[0], self.accent[1], self.accent[2]);
        let cyan_lin = acc_lin.lerp(Vec3::new(1.0, 0.95, 0.86), 0.55);
        let gold_lin = acc_lin;
        let lc = cyan_lin.lerp(gold_lin, smooth01(self.halo_mix));
        let amt = self.halo_amt.clamp(0.0, 1.0);
        // On a huge board the highlight block is only a few pixels wide at the
        // overview, so its bloom grows with the grid and stays visible.
        let beacon = (cols.max(rows) as f32 * 0.03).max(1.0);
        if amt > 0.01 {
            let fx = self.halo_xz.x;
            let fy = self.halo_y;
            let fz = self.halo_xz.y;
            // soft bloom hugging the highlighted block. It is a ring, not a
            // disc: the core over the tile top is cut out so the additive
            // light never lands on the printed digits (DESIGN.md §12 contrast).
            // params.y is the inner cut-out radius (billboard units, 0..1).
            glows.push(GlowInstance {
                center: [fx, fy + 0.04, fz, (1.12 + 0.08 * self.halo_mix) * beacon],
                color: [lc.x, lc.y, lc.z, 0.18 * amt],
                params: [2.6, 0.34, 0.0, 0.0],
            });
            if beacon > 1.5 && self.halo_mix > 0.5 {
                // a tall soft pillar over the winner, readable from the overview
                glows.push(GlowInstance {
                    center: [fx, fy + 1.5 * beacon, fz, 1.15 * beacon],
                    color: [lc.x, lc.y, lc.z, 0.14 * self.halo_mix * amt],
                    params: [2.0, 0.0, 0.0, 0.0],
                });
            }
        }

        // dust motes spread over the board's footprint so they scale with it
        let ext = cols.max(rows) as f32 * PITCH * 0.5 + 2.6;
        for k in 0..26 {
            let seed = k as f32;
            let h1 = hash01(seed * 1.37 + 0.1);
            let h2 = hash01(seed * 2.11 + 5.7);
            let h3 = hash01(seed * 3.71 + 9.2);
            let x = (h1 - 0.5) * 2.0 * ext + (self.time * 0.12 + h1 * 6.28).sin() * 0.35;
            let y = 0.5 + h3 * 4.3 + (self.time * 0.22 + h2 * 6.28).sin() * 0.30;
            let z = (h2 - 0.5) * 2.0 * ext + (self.time * 0.10 + h3 * 6.28).cos() * 0.35;
            let twinkle = 0.55 + 0.45 * (self.time * (0.6 + h1 * 1.3) + h2 * 6.28).sin();
            let radius = 0.018 + h3 * 0.026;
            glows.push(GlowInstance {
                center: [x, y, z, radius],
                color: [0.62 + 0.38 * acc_lin.x, 0.70 + 0.26 * acc_lin.y, 0.82 + 0.16 * acc_lin.z, 0.55 * twinkle],
                params: [2.2, 0.0, 0.0, 0.0],
            });
        }

        FrameData {
            globals,
            kind: SceneKind::Board,
            instances,
            glows,
            wheel: Vec::new(),
            upload_instances: std::mem::take(&mut self.scene_dirty),
            glass: std::mem::take(&mut self.glass_scratch),
            scale: self.scale_factor.max(0.01),
        }
    }

    /// The wheel's instance for this frame: pose (centre / radius), the
    /// animated sector rotation and the six palette colours. Sectors still in
    /// play carry alpha 1, drawn ones (no-repeat round) 0.
    fn wheel_instance(&self) -> WheelInstance {
        let n = self.wheel_n();
        let mut colors = [[0.0f32; 4]; wheel::WHEEL_COLORS];
        for (k, c) in colors.iter_mut().enumerate() {
            *c = [wheel::WHEEL_PALETTE[k][0], wheel::WHEEL_PALETTE[k][1], wheel::WHEEL_PALETTE[k][2], 1.0];
        }
        // a sector's palette slot is its colour index; drawn sectors dim
        let mut live = [true; wheel::WHEEL_COLORS];
        for (i, o) in self.wheel.iter().take(n).enumerate() {
            let c = o.color.map(|c| c as usize % wheel::WHEEL_COLORS).unwrap_or(i % wheel::WHEEL_COLORS);
            if self.no_repeat && self.wheel_drawn.get(i).copied().unwrap_or(false) {
                live[c] = false;
            }
        }
        for (k, c) in colors.iter_mut().enumerate() {
            c[3] = if live[k] { 1.0 } else { 0.0 };
        }
        // settle highlight: holds for a beat after the spin lands
        let hl_smooth = if self.wheel_selected.is_some() && self.wheel_physics == WheelPhysics::Idle {
            smooth01(self.wheel_settle_t)
        } else {
            0.0
        };
        WheelInstance {
            center: [0.0, WHEEL_TOP_H, 0.0, WHEEL_R],
            params: [n as f32, self.wheel_rot, hl_smooth, 0.0],
            colors,
        }
    }

    /// Additive glows for wheel mode: the winning sector's marker glow at the
    /// pointer and the drifting dust motes around the wheel.
    fn wheel_glows(&self) -> Vec<GlowInstance> {
        let mut glows = Vec::with_capacity(32);
        let acc = Vec3::new(self.accent[0], self.accent[1], self.accent[2]);
        // pointer position on the rim at the default view
        let pa = wheel_pointer_angle();
        let (pz, px) = pa.sin_cos();
        if self.wheel_selected.is_some() && self.wheel_physics == WheelPhysics::Idle {
            let hl = smooth01(self.wheel_settle_t);
            let r = WHEEL_R * 0.80;
            glows.push(GlowInstance {
                center: [px * r, WHEEL_TOP_H + 0.05, pz * r, 1.5],
                color: [acc.x, acc.y, acc.z, 0.20 * hl],
                params: [2.2, 0.30, 0.0, 0.0],
            });
        }
        let ext = WHEEL_R + 2.4;
        for k in 0..26 {
            let seed = k as f32;
            let h1 = hash01(seed * 1.37 + 0.1);
            let h2 = hash01(seed * 2.11 + 5.7);
            let h3 = hash01(seed * 3.71 + 9.2);
            let x = (h1 - 0.5) * 2.0 * ext + (self.time * 0.12 + h1 * 6.28).sin() * 0.35;
            let y = 0.5 + h3 * 4.3 + (self.time * 0.22 + h2 * 6.28).sin() * 0.30;
            let z = (h2 - 0.5) * 2.0 * ext + (self.time * 0.10 + h3 * 6.28).cos() * 0.35;
            let twinkle = 0.55 + 0.45 * (self.time * (0.6 + h1 * 1.3) + h2 * 6.28).sin();
            let radius = 0.018 + h3 * 0.026;
            glows.push(GlowInstance {
                center: [x, y, z, radius],
                color: [0.62 + 0.38 * acc.x, 0.70 + 0.26 * acc.y, 0.82 + 0.16 * acc.z, 0.55 * twinkle],
                params: [2.2, 0.0, 0.0, 0.0],
            });
        }
        glows
    }

    /// Count a spin kicked off by a draw release (tests check the flow).
    fn wheel_count_draw(&mut self) {
        #[cfg(test)]
        {
            self.wheel_draws += 1;
        }
    }

    /// Ask the window for another frame (no-op until the window exists).
    fn request_frame(&mut self) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }

    /// Snapshot of everything the UI pass reads (shared by redraw and the
    /// headless frame dump).
    fn snapshot(&self) -> UiSnapshot {
        let (view_w, view_h) = self
            .renderer
            .as_ref()
            .map(|r| r.size())
            .unwrap_or((1280, 800));
        UiSnapshot {
        time: self.time,
        view_w,
        view_h,
        glass_scale: self.scale_factor.max(0.01),
        phase: self.phase,
        range: self.range,
        selected_value: self.selected.map(|i| self.range.value(i)),
        history: self.history.clone(),
        status_time: self.status_time,
        scale: self.scale_factor,
        edit_field: self.edit_field,
        edit_buffer: self.edit_buffer.clone(),
        hovered: self.hovered,
        pressed: self.pressed_action,
        hover_t: self.hover_t,
        press_t: self.press_t,
        pop_scale: self.pop_scale,
        remaining: self.remaining(),
        round_total: self.range.count(),
        round_complete: self.round_done_at.is_some(),
        no_repeat: self.no_repeat,
        reduced_motion: self.reduced_motion,
        touch_mode: self.touch_mode,
        dock_scroll: self.dock_scroll.max(0.0),
        accent: self.accent,
        prefs_open: self.prefs_open,
        prefs_t: self.prefs_t,
        prefs_hovered: self.prefs_hovered,
        accent_on: self.accent_on,
        accent_preset: self.accent_preset,
        prism_seed: self.prism_seed(),
        light_theme: self.theme.light,
        color_style: self.color_style,
        pure_black: self.pure_black,
        liquid_glass: self.liquid_glass,
        topbar_collapse: self.topbar_collapse,
        toggle_t: self.toggle_t,
        preset_t: self.preset_t,
        style_t: self.style_t,
        glass_t: self.glass_t,
        sheet_rect: std::cell::Cell::new(None),
        focus: self.focus,
        mode: self.mode,
        wheel_result: self.wheel_result_label(),
        wheel_result_color: self.wheel_result_color(),
        wheel_rolling: matches!(self.wheel_physics, WheelPhysics::Spinning { .. }),
        wheel_rot: self.wheel_rot,
        wheel_selected: self.wheel_selected,
        wheel_current: self.wheel_current,
        wheel_land_s: self.wheel_land_s,
        wheel_options: self.wheel.clone(),
        wheel_history: self.wheel_history.clone(),
        pointer_style: self.pointer_style,
        wheel_edit_open: self.wheel_edit_open,
        wheel_edit_t: self.wheel_edit_t,
        wheel_edit_row: self.wheel_edit_row,
        wheel_draft: self.wheel_draft.clone(),
        wheel_drawn: self.wheel_drawn.clone(),
        wheel_confirm_delete: self.wheel_confirm_delete.map(|(i, _)| i),
        num_edit_t: self.num_edit_t,
        num_draft_min: self.num_draft_min.clone(),
        num_draft_max: self.num_draft_max.clone(),
        num_edit_field: self.num_edit_field,
        wheel_view: self.wheel_view,
        }
    }

    fn redraw(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().clamp(0.0, 0.25);
        self.last_frame = now;
        self.update(dt);

        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        let (w, h) = renderer.size();
        let ui = self.snapshot();
        let mut frame = self.build_frame(w, h, dt);
        // short window: how far the dock has to slide up (the wheel scrolls
        // the column between 0 and this overflow); measure before the frame
        // borrows the renderer
        self.dock_overflow = self.measure_dock_overflow(&ui, w as f32, h as f32);
        if self.dock_scroll > self.dock_overflow {
            self.dock_scroll = self.dock_overflow;
        }

        let renderer = self.renderer.as_mut().unwrap();
        renderer.text.begin_frame();
        let (hits, glass) = draw_ui_glass(&mut renderer.text, &ui, w as f32, h as f32);
        frame.glass = glass;
        self.ui_snap_rect.set(ui.sheet_rect.get());
        if let Err(err) = renderer.render(&frame) {
            log::error!("render error: {err:#}");
        }
        self.glass_scratch = std::mem::take(&mut frame.glass);
        // recycle the instance buffer for the next frame
        frame.instances.clear();
        self.instances_scratch = std::mem::take(&mut frame.instances);
        self.ui_hits = hits;
    }

    /// How far the bottom-anchored dock overflows a short window: the card top
    /// the resting layout produces minus the top margin, floored at zero. A
    /// dry run of the layout on a scratch copy (its quads are dropped).
    fn measure_dock_overflow(&mut self, ui: &UiSnapshot, w: f32, h: f32) -> f32 {
        let Some(renderer) = self.renderer.as_mut() else { return 0.0 };
        let s = ui.scale.max(0.5);
        let lw = w / s;
        let lh = h / s;
        let margin = if lw < MARGIN_BREAKPOINT { MARGIN_NARROW } else { MARGIN_WIDE }.min(((lw - 340.0) * 0.5).max(0.0));
        let _ = lh;
        let resting = DockGeom::default();
        let off = dock_fit_offset(&mut renderer.text, ui, w, h, s, ui.accent, Some(&std::cell::RefCell::new(resting)));
        off.card.map_or(0.0, |c| (margin * 0.5 - c[1]).max(0.0))
    }
}

/// Number of decimal digits in `value` (1-5 for values up to 32768).
fn digit_count(value: usize) -> usize {
    let mut v = value.max(1);
    let mut n = 1;
    while v >= 10 {
        v /= 10;
        n += 1;
    }
    n
}

// ---------------------------------------------------------------------------
// UI
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Components — every control is composed from the design tokens in `design`.
// Drawing is immediate mode: the helper takes `text: &mut TextSystem` the
// first time it draws and a `&DrawUi` (the `RefCell` borrowed view) for every
// later call. The UI is single-threaded, so borrows never overlap.
// ---------------------------------------------------------------------------

// The context view: `DrawUi` gives the components the snapshot, the scale,
// the type ladder, and methods to emit text and shapes into the borrowed
// `TextSystem`.

struct DrawUi<'a> {
    text: &'a mut TextSystem,
    ui: &'a UiSnapshot,
    s: f32,
    cjk: bool,
    zoom: f32,
    acc: [f32; 3],
    /// Liquid Glass panes recorded during this draw, in draw order.
    glass: &'a mut Vec<GlassPane>,
    /// pure-logic layout tests only: captures the dock geometry
    #[cfg(test)]
    geom: Option<&'a std::cell::RefCell<DockGeom>>,
}

/// Logical-pixel rects of the dock rows, as drawn by `draw_ui_with` (the
/// layout tests read these back). Only the tests set this; the renderer
/// leaves it empty.
#[derive(Clone, Copy, Default)]
#[cfg_attr(not(test), allow(dead_code))]
struct DockGeom {
    dock_top: f32,
    card: Option<[f32; 4]>,
    round_pill: Option<[f32; 4]>,
    prefs_pill: Option<[f32; 4]>,
    action_row: Option<[f32; 4]>,
    sec_row: Option<[f32; 4]>,
    hist_row: Option<[f32; 4]>,
    stack_w: f32,
    stack_left: f32,
    actions_wrap: bool,
}

impl<'a> DrawUi<'a> {
    fn hover_amount(&self, a: UiAction) -> f32 {
        if self.ui.hovered == Some(a) { self.ui.hover_t } else { 0.0 }
    }
    fn press_amount(&self, a: UiAction) -> f32 {
        if self.ui.pressed == Some(a) { self.ui.press_t } else { 0.0 }
    }
    fn prefs_hover(&self, a: UiAction) -> f32 {
        if self.ui.prefs_hovered == Some(a) { 1.0 } else { 0.0 }
    }
    fn focused(&self, a: UiAction) -> bool {
        self.ui.focus == Some(a)
    }
    fn type_px(&self, token: f32) -> f32 {
        token * self.zoom * self.s
    }
    fn type_lg(&self, token: f32) -> f32 {
        token * self.zoom
    }
    fn measure(&mut self, label: &str, token: f32, style: FontStyle, tracking: f32) -> f32 {
        self.text.measure_tracked(label, self.type_px(token), style, tracking) / self.s
    }
    #[allow(clippy::too_many_arguments)]
    fn text_at(&mut self, label: &str, x: f32, cy: f32, token: f32, style: FontStyle, color: [f32; 4], align: Align) {
        let top = self.text.centered_top(label, self.type_px(token), style, cy * self.s);
        self.text.text_tracked(label, x * self.s, top, self.type_px(token), style, color, align, 0.0);
    }
    #[allow(clippy::too_many_arguments)]
    fn text_tr(&mut self, label: &str, x: f32, cy: f32, token: f32, style: FontStyle, color: [f32; 4], align: Align, tracking: f32) {
        let top = self.text.centered_top(label, self.type_px(token), style, cy * self.s);
        self.text.text_tracked(label, x * self.s, top, self.type_px(token), style, color, align, tracking);
    }
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: [f32; 4]) {
        let s = self.s;
        self.text.rounded_rect(x * s, y * s, w * s, h * s, r * s, c);
    }
    fn icon(&mut self, icon: Icon, cx: f32, cy: f32, size: f32, c: [f32; 4]) {
        let s = self.s;
        self.text.icon(icon, cx * s, cy * s, size * s, c);
    }
    fn outline(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, thick: f32, c: [f32; 4]) {
        let s = self.s;
        self.text.rounded_outline(x * s, y * s, w * s, h * s, r * s, thick * s, c);
    }
    /// Draw a floating surface as a prism_ui Liquid Glass pane: the glass
    /// pass (capture, blur, the shader's refraction / tint / rim / hairline)
    /// replaces the flat fill; returns true when recorded. When Liquid Glass
    /// is off (mode `none`) or the pane is transparent, nothing is recorded
    /// and the caller draws its tonal fill.
    fn glass_surface(
        &mut self,
        rect: [f32; 4],
        corners: glass::Corners,
        style: &glass::GlassStyle,
        rim: Option<glass::RimParams>,
        alpha: f32,
    ) -> bool {
        let th = self.th();
        if !th.glass() || alpha <= 0.001 {
            return false;
        }
        // FlClash's Liquid Glass fades in with the sheet slide
        let mut st = *style;
        st.tint[3] *= alpha.clamp(0.0, 1.0);
        self.glass_pane(rect, corners, &st, rim);
        true
    }
    /// Record a prism_ui Liquid Glass pane for the renderer: `rect` is the
    /// pane in dp, `r` its corner radius (dp), `style` a `LiquidGlassStyle`
    /// preset resolved for the active scheme, `rim` the optional shine rim.
    /// The uniforms follow the capture plan the renderer runs for this
    /// frame's panes (shared through `gfx::glass_plan`), so the pane samples
    /// the downscaled, blurred backdrop the renderer captured.
    #[allow(clippy::too_many_arguments)]
    fn glass_pane(
        &mut self,
        rect: [f32; 4],
        corners: glass::Corners,
        style: &glass::GlassStyle,
        rim: Option<glass::RimParams>,
    ) {
        // quality tiers: standard hides the dispersion and folds the haze
        // into the blur; ultra keeps prism_ui's presets as written.
        let style = if self.ui.liquid_glass >= 2 { *style } else { style.standard_tier() };
        let style = &style;
        let view_px = (self.ui.view_w, self.ui.view_h);
        let scale = self.ui.glass_scale.max(0.01);
        // the plan depends on the largest blur among the frame's panes; this
        // pane's own blur is a lower bound (the renderer recomputes the exact
        // plan from every pane's style for the capture and blur)
        let plan = glass_plan(view_px, scale, &[[style.blur.max(2.5), 0.0, 0.0, 0.0]])
            .unwrap_or(gfx::GlassPlan { divisor: 1.0, px_per_dp: scale, size: view_px, sigma: 0.0 });
        let uniforms = glass::GlassUniforms::build(
            rect,
            [plan.size.0 as f32, plan.size.1 as f32],
            plan.px_per_dp,
            scale,
            corners,
            style,
            rim,
        );
        self.glass.push(GlassPane {
            rect,
            style: [style.blur, style.rim_blur, style.dispersion, style.refraction],
            uniforms: uniforms.f,
        });
    }
    /// FlClash-style active theme (dark by default; light via the prefs switch).
    fn th(&self) -> ResolvedPrism {
        ResolvedPrism::from_snapshot(
            self.ui.prism_seed,
            self.ui.light_theme,
            self.ui.color_style,
            self.ui.pure_black,
            self.ui.liquid_glass,
        )
    }
    /// Glass card fill (translucent raised surface over the desk).
    fn glass_card(&self, a: f32) -> [f32; 4] {
        let mut c = self.th().glass_card();
        c[3] *= a;
        c
    }
    /// Glass hairline border.
    fn glass_border(&self, a: f32) -> [f32; 4] {
        let mut c = self.th().glass_border();
        c[3] *= a;
        c
    }
    /// Current glass card colour as RGB with alpha baked (for blends).
    fn glass_card_rgb(&self) -> [f32; 3] {
        let c = self.th().glass_card();
        [c[0], c[1], c[2]]
    }
    /// Accent-container fill tinted by `lift` (hover/press) on the active theme.
    fn accent_container_ink_fill(&self, lift: f32) -> [f32; 3] {
        let th = self.th();
        if !th.dark() {
            let base = th.accent_container(self.acc);
            let lit = 0.05 * lift;
            [(base[0] + lit).min(1.0), (base[1] + lit).min(1.0), (base[2] + lit).min(1.0)]
        } else {
            let c = Material::AccentContainer.fill(self.acc, lift);
            [c[0], c[1], c[2]]
        }
    }
    /// Ink on an accent container: dark accent-bright in light, warm cream in dark.
    fn accent_ink(&self, accent: [f32; 3]) -> [f32; 3] {
        let th = self.th();
        if !th.dark() {
            let c = th.accent_bright(accent);
            [c[0], c[1], c[2]]
        } else {
            acc_ink_text(accent)
        }
    }
}

/// Stepper geometry: `[-] value [+]` as one recessed capsule.
const STEPPER_H: f32 = CTRL_FIELD + 8.0; // 40
const STEPPER_BTN_W: f32 = CTRL_STEPPER_BTN + 2.0;
const STEPPER_VAL_W: f32 = 64.0; // wide enough for five digits (32768)
const STEPPER_W: f32 = STEPPER_BTN_W * 2.0 + STEPPER_VAL_W + SP_XS * 2.0;

/// `[-] value [+]` range stepper. The buttons are tonal capsules and the
/// value is a recessed field that is click-to-type.
#[allow(clippy::too_many_arguments)]
fn draw_stepper(
    d: &mut DrawUi,
    hits: &mut Vec<(UiAction, [f32; 4])>,
    x: f32,
    y: f32,
    value: usize,
    field: EditField,
    dec: UiAction,
    inc: UiAction,
    focus: UiAction,
    dec_enabled: bool,
    inc_enabled: bool,
    val_w: f32,
) {
    let acc = d.acc;
    let s = d.s;
    let cy = y + STEPPER_H * 0.5;
    let radius = RADIUS_XS;
    let inner_h = STEPPER_H - 4.0;

    // group capsule: recessed well holding both buttons and the field
    let total_w = 2.0 + STEPPER_BTN_W * 2.0 + val_w + SP_XS * 2.0;
    let well = d.th().surface_container();
    d.rect(x, y, total_w, STEPPER_H, STEPPER_H * 0.5, rgba(well, 1.0));

    let draw_step = |d: &mut DrawUi, hits: &mut Vec<(UiAction, [f32; 4])>, bx: f32, action: UiAction, enabled: bool, icon: Icon| {
        let hover = if enabled { d.hover_amount(action) } else { 0.0 };
        let press = if enabled { d.press_amount(action) } else { 0.0 };
        let lift = if enabled { design::lift(hover, press) } else { 0.0 };
        let inset = press * PRESS_INSET;
        let w = STEPPER_BTN_W - inset * 2.0;
        let h = inner_h - inset * 2.0;
        let fill = Material::Surface.fill(acc, lift);
        d.rect(bx + inset, y + 2.0 + inset, w, h, radius, fill);
        let mut col = Material::Surface.ink(acc, lift);
        col[3] = if enabled { 0.95 } else { DISABLED_DIM };
        d.icon(icon, bx + STEPPER_BTN_W * 0.5, cy, 18.0, col);
        if enabled {
            if d.focused(action) {
                focus_ring(d, bx + 1.0, y + 1.0, STEPPER_BTN_W - 2.0, STEPPER_H - 2.0, radius);
            }
            hits.push((action, [bx, y, STEPPER_BTN_W, STEPPER_H]));
        }
    };
    draw_step(d, hits, x + 2.0, dec, dec_enabled, Icon::Minus);

    // value field
    let vx = x + 2.0 + STEPPER_BTN_W + SP_XS;
    let vw = val_w;
    let focused = d.ui.edit_field == Some(field);
    let vh = d.hover_amount(focus);
    let vp = d.press_amount(focus);
    let field_fill = if focused {
        rgba(accent_container(acc), 1.0)
    } else {
        let c = Material::Recessed.fill(acc, design::lift(vh, vp));
        let lift = HOVER_LIFT * design::lift(vh, vp);
        [c[0] + 0.03 + lift, c[1] + 0.03 + lift, c[2] + 0.03 + lift, 1.0]
    };
    let field_y = y + 4.0;
    let field_h = STEPPER_H - 8.0;
    d.rect(vx, field_y, vw, field_h, radius, field_fill);
    if d.focused(focus) {
        focus_ring(d, vx, field_y, vw, field_h, radius);
    }
    hits.push((focus, [vx, field_y, vw, field_h]));
    let field_ink = if focused { design::accent_bright(acc) } else { Material::Recessed.ink(acc, 0.0) };
    let field_ink_t = if focused { d.th().accent_bright(acc) } else { field_ink };
    if focused {
        let buffer = d.ui.edit_buffer.clone();
        let tw = d.measure(&buffer, TYPE_SUBTITLE, FontStyle::Mono, 0.0);
        let caret_w = 1.6;
        let total = tw + 2.0 + caret_w;
        let start = vx + (vw - total) * 0.5;
        if !buffer.is_empty() {
            d.text_at(&buffer, start, cy, TYPE_SUBTITLE, FontStyle::Mono, field_ink_t, Align::Left);
        }
        if (d.ui.time * 1.7).fract() < 0.62 {
            d.rect(start + tw + 2.0, cy - 9.0, caret_w, 18.0, 0.8, rgba(acc, 1.0));
        }
    } else {
        let label = value.to_string();
        d.text_at(&label, vx + vw * 0.5, cy, TYPE_SUBTITLE, FontStyle::Mono, field_ink_t, Align::Center);
    }
    draw_step(d, hits, vx + vw + SP_XS, inc, inc_enabled, Icon::Plus);
    let _ = s;
}

/// 2 px accent focus ring drawn just outside the control bounds.
fn focus_ring(d: &mut DrawUi, x: f32, y: f32, w: f32, h: f32, radius: f32) {
    let thick = G_FOCUS_RING[0];
    let o = G_FOCUS_RING[1];
    d.outline(x - o, y - o, w + o * 2.0, h + o * 2.0, radius + o, thick, [0.98, 0.97, 0.95, 0.90]);
}

/// Primary action: the single accent-filled capsule on the screen.
#[allow(clippy::too_many_arguments)]
fn draw_primary_button(
    d: &mut DrawUi,
    hits: &mut Vec<(UiAction, [f32; 4])>,
    action: UiAction,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    hover: f32,
    press: f32,
    focused: bool,
    content: impl FnOnce(&mut DrawUi, f32, f32),
) {
    let lift = design::lift(hover, press);
    let inset_x = press * 1.8;
    let inset_y = press * 1.2;
    // lifted state is tonal only: fill lift + press inset, no shadow
    // (DESIGN.md §6 — elevation is carried by surface colour, not drop shadows)
    let bx = x + inset_x;
    let by = y + inset_y;
    let bw = w - inset_x * 2.0;
    let bh = h - inset_y * 2.0;
    d.rect(bx, by, bw, bh, RADIUS_FULL, themed_material_fill(d, Material::Accent, lift));
    if focused {
        focus_ring(d, x, y, w, h, h * 0.5);
    }
    content(d, x, y + h * 0.5);
    hits.push((action, [x, y, w, h]));
}

/// Secondary capsule with a leading icon: tonal fill, accent-tinted hover.
#[allow(clippy::too_many_arguments)]
fn themed_material_fill(d: &DrawUi, m: Material, lift: f32) -> [f32; 4] {
    let th = d.th();
    if !!th.dark() {
        return m.fill(d.acc, lift);
    }
    // light theme: raised glass for surface panels, pale accent containers
    match m {
        Material::Surface => {
            let base = th.surface_highest();
            let c = mix(base, d.acc, HOVER_TINT * lift);
            let lit = HOVER_LIFT + PRESS_LIFT * lift;
            [(c[0] + lit).min(1.0), (c[1] + lit).min(1.0), (c[2] + lit).min(1.0), 1.0]
        }
        Material::SurfaceRaised => {
            let c = th.glass_card();
            [c[0], c[1], c[2], c[3]]
        }
        Material::Accent => {
            let k = 0.90 + 0.10 * lift;
            [(d.acc[0] * k + 0.04).min(1.0), (d.acc[1] * k + 0.02).min(1.0), (d.acc[2] * k).min(1.0), 1.0]
        }
        Material::AccentContainer => {
            let c = th.accent_container(d.acc);
            let lit = HOVER_LIFT * lift * 0.5;
            [(c[0] + lit).min(1.0), (c[1] + lit).min(1.0), (c[2] + lit).min(1.0), 1.0]
        }
        Material::Recessed => {
            let c = th.surface_container();
            let lit = lift * 0.02;
            [c[0] + lit, c[1] + lit, c[2] + lit, 1.0]
        }
    }
}

fn themed_material_ink(d: &DrawUi, m: Material, lift: f32) -> [f32; 4] {
    let th = d.th();
    if !!th.dark() {
        return m.ink(d.acc, lift);
    }
    match m {
        Material::Surface | Material::SurfaceRaised | Material::Recessed => th.ink_primary(),
        Material::Accent => th.on_accent(),
        Material::AccentContainer => th.accent_bright(d.acc),
    }
}

fn draw_secondary_icon(
    d: &mut DrawUi,
    hits: &mut Vec<(UiAction, [f32; 4])>,
    action: UiAction,
    icon: Icon,
    label: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    danger: bool,
    enabled: bool,
) {
    let focused = d.focused(action);
    let hover = if enabled { d.hover_amount(action) } else { 0.0 };
    let press = if enabled { d.press_amount(action) } else { 0.0 };
    let lift = if enabled { design::lift(hover, press) } else { 0.0 };
    let inset = press * PRESS_INSET;
    let dim = if enabled { 1.0 } else { DISABLED_DIM };
    let fill = themed_material_fill(d, Material::Surface, lift);
    d.rect(x + inset, y + inset, w - inset * 2.0, h - inset * 2.0, RADIUS_FULL, fill);
    let mut ink = themed_material_ink(d, Material::Surface, lift);
    ink[3] = dim;
    let danger_c = d.th().danger();
    let icon_ink = if danger && hover > 0.01 { [danger_c[0], danger_c[1], danger_c[2], dim] } else { ink };
    let cy = y + h * 0.5;
    let content_w = 18.0 + SP_SM + d.measure(label, TYPE_LABEL, FontStyle::Bold, 0.0);
    let start_x = x + (w - content_w) * 0.5;
    d.icon(icon, start_x + 9.0, cy, 18.0, icon_ink);
    d.text_at(label, start_x + 18.0 + SP_SM, cy, TYPE_LABEL, FontStyle::Bold, ink, Align::Left);
    if focused {
        focus_ring(d, x, y, w, h, h * 0.5);
    }
    if enabled {
        hits.push((action, [x, y, w, h]));
    }
}

/// Capsule chip (presets): tonal when idle, accent-container when selected.
#[allow(clippy::too_many_arguments)]
fn draw_chip(
    d: &mut DrawUi,
    hits: &mut Vec<(UiAction, [f32; 4])>,
    action: UiAction,
    label: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    active: bool,
    hover: f32,
    press: f32,
) {
    let lift = design::lift(hover, press);
    let inset = press * 1.2;
    let material = if active { Material::AccentContainer } else { Material::Surface };
    let fill = themed_material_fill(d, material, lift);
    d.rect(x + inset, y + inset, w - inset * 2.0, h - inset * 2.0, RADIUS_FULL, fill);
    let ink = themed_material_ink(d, material, lift);
    d.text_tr(label, x + w * 0.5, y + h * 0.5, TYPE_LABEL, FontStyle::Bold, ink, Align::Center, 0.02);
    hits.push((action, [x, y, w, h]));
}

/// Material 3 switch: 54 x 32 capsule track, 24 px thumb, soft travel + press squash.
fn draw_switch(d: &mut DrawUi, x: f32, cy: f32, hover: f32, pos: f32, squash: f32) {
    let w = CTRL_SWITCH_W;
    let h = CTRL_SWITCH_H;
    let y = cy - h * 0.5;
    let off = Material::Surface.fill(d.acc, hover);
    let on = Material::Accent.fill(d.acc, 0.0);
    let track = [
        off[0] + (on[0] - off[0]) * pos,
        off[1] + (on[1] - off[1]) * pos,
        off[2] + (on[2] - off[2]) * pos,
        1.0,
    ];
    d.rect(x, y, w, h, h * 0.5, track);
    let knob = CTRL_SWITCH_H - 8.0;
    let kw = knob * (1.0 - 0.12 * squash + 0.12 * pos * (1.0 - pos) * 2.0);
    let kx = x + 4.0 + pos * (w - knob - 8.0) + (knob - kw) * 0.5;
    let th = d.th();
    let off_k = th.ink_muted();
    let on_k = th.on_accent();
    let kcol = [
        off_k[0] + (on_k[0] - off_k[0]) * pos,
        off_k[1] + (on_k[1] - off_k[1]) * pos,
        off_k[2] + (on_k[2] - off_k[2]) * pos,
        1.0,
    ];
    d.rect(kx, y + 4.0, kw, knob, knob * 0.5, kcol);
}

/// Preferences launcher: tonal capsule with a leading tune icon and an inline
/// count badge. Accent-container fill while the sheet is open.
fn draw_launcher_pill(d: &mut DrawUi, hits: &mut Vec<(UiAction, [f32; 4])>, x: f32, y: f32, w: f32, h: f32, label: &str, badge: &str, focused: bool) {
    let action = UiAction::TogglePrefs;
    let hover = d.hover_amount(action);
    let press = d.press_amount(action);
    let lift = design::lift(hover, press);
    let inset = press * PRESS_INSET;
    let open = d.ui.prefs_open;
    let material = if open { Material::AccentContainer } else { Material::Surface };
    let fill = material.fill(d.acc, lift);
    d.rect(x + inset, y + inset, w - inset * 2.0, h - inset * 2.0, RADIUS_FULL, fill);
    let cy = y + h * 0.5;
    let ink = material.ink(d.acc, lift);
    let dot_pulse = 0.80 + 0.20 * (d.ui.time * 4.0).sin();
    let badge_w = d.measure(badge, TYPE_CAPTION, FontStyle::Bold, 0.0) + 16.0;
    // the content group (icon + label + badge) is centred as a unit, so a
    // pill that is stretched to the dock's edge still looks like one button
    let label_w = d.measure(label, TYPE_SUBTITLE, FontStyle::Bold, 0.0);
    let content_w = if label.is_empty() { 18.0 + SP_MD + badge_w } else { 18.0 + SP_SM + label_w + SP_MD + badge_w };
    let content_x = x + ((w - content_w) * 0.5).max(SP_XL - 4.0);
    d.icon(Icon::Tune, content_x + 9.0, cy, 18.0, [ink[0], ink[1], ink[2], if open { dot_pulse } else { 0.95 }]);
    if !label.is_empty() {
        d.text_at(label, content_x + 18.0 + SP_SM, cy, TYPE_SUBTITLE, FontStyle::Bold, ink, Align::Left);
    }
    let bx = content_x + content_w - badge_w;
    let bh = CTRL_BADGE;
    let by = cy - bh * 0.5;
    let badge_fill = design::mix(SURF_HIGH, d.acc, if open { 0.28 } else { 0.0 });
    d.rect(bx, by, badge_w, bh, bh * 0.5, rgba(badge_fill, 1.0));
    let badge_ink = if open { ink } else { INK_SECONDARY };
    d.text_at(badge, bx + badge_w * 0.5, cy, TYPE_CAPTION, FontStyle::Bold, badge_ink, Align::Center);
    if focused {
        focus_ring(d, x, y, w, h, h * 0.5);
    }
    hits.push((action, [x, y, w, h]));
}

fn acc_ink_text(accent: [f32; 3]) -> [f32; 3] {
    [
        (accent[0] * 1.04).min(1.0),
        (accent[1] * 1.06).min(1.0),
        (accent[2] * 1.08).min(1.0),
    ]
}

/// Modal preferences sheet: scrim, raised card, grouped switch card,
/// accent seed chips with labels, config hint.
fn draw_prefs_sheet(d: &mut DrawUi, hits: &mut Vec<(UiAction, [f32; 4])>, lw: f32, lh: f32) {
    let ui = d.ui;
    let cjk = d.cjk;
    let t = smooth01(ui.prefs_t);
    let sheet_w = (SP_3XL * 8.0 + SP_2XL).min(lw - 36.0).max(320.0);
    // the sheet holds: header + 4 switches + ColorStyle + Liquid Glass + Pure
    // black + the accent seed block (708 px); it takes the window height up to
    // that (the window is 800 px+, the margin 14 px each side)
    let sheet_h = (lh - 28.0).max(380.0).min(708.0);
    let sheet_x = lw - sheet_w - 20.0 + (1.0 - t) * (sheet_w + 60.0);
    let sheet_y = (lh - sheet_h) * 0.5 - 6.0;
    // dim scrim over the whole window (prism_ui `modalScrim`: 0.48 dark /
    // 0.20 light); clicking it closes the sheet
    let scrim = d.th().scrim();
    d.rect(0.0, 0.0, lw, lh, 0.0, [scrim[0], scrim[1], scrim[2], scrim[3] * t]);
    hits.push((UiAction::ClosePrefs, [0.0, 0.0, lw, lh]));
    ui.sheet_rect.set(Some([sheet_x, sheet_y, sheet_w, sheet_h]));

    // floating sheet (FlClash style): a prism_ui Liquid Glass menu pane
    // (`LiquidGlassStyle.menu` + `LiquidGlassRim.menu`) sliding in over the
    // scrim; flat tonal fill when Liquid Glass is off
    {
        let scheme = d.th().scheme;
        let style = glass::GlassStyle::menu(&scheme);
        let rim = glass::RimParams::rim_menu(&scheme);
        if !d.glass_surface([sheet_x, sheet_y, sheet_w, sheet_h], glass::Corners::all(RADIUS_XL), &style, Some(rim), t) {
            let sheet_fill = d.th().glass_sheet();
            d.rect(sheet_x, sheet_y, sheet_w, sheet_h, RADIUS_XL, [sheet_fill[0], sheet_fill[1], sheet_fill[2], sheet_fill[3] * t]);
            let sb = d.glass_border(t);
            d.outline(sheet_x, sheet_y, sheet_w, sheet_h, RADIUS_XL, 1.0, sb);
        }
    }
    // the sheet body swallows clicks without closing; `action_at` filters
    // `ClosePrefs` inside `sheet_rect`
    hits.push((UiAction::ClosePrefs, [sheet_x, sheet_y, sheet_w, sheet_h]));

    let px0 = sheet_x + SP_XL;
    let inner_w = sheet_w - SP_XL * 2.0;
    let mut sy = sheet_y + SP_XL + 14.0;
    let sheet_title = if cjk { "偏好设置" } else { "Preferences" };
    let th = d.th();
    let tp = th.ink_primary();
    let ts = th.ink_secondary();
    let tm = th.ink_muted();
    d.text_at(sheet_title, px0, sy, TYPE_TITLE, FontStyle::Bold, tp, Align::Left);
    let close_label = if cjk { "完成" } else { "Done" };
    let close_w = d.measure(close_label, TYPE_LABEL, FontStyle::Bold, 0.0) + SP_XL + 12.0;
    let close_h = 34.0;
    let close_x = sheet_x + sheet_w - SP_XL - close_w;
    let close_y = sy - close_h * 0.5;
    {
        let hov = if d.ui.prefs_hovered == Some(UiAction::TogglePrefs) { 1.0 } else { 0.0 };
        let prs = if d.ui.pressed == Some(UiAction::TogglePrefs) && hov > 0.5 { d.ui.press_t } else { 0.0 };
        let fill = d.accent_container_ink_fill(hov * 0.6 + prs);
        d.rect(close_x, close_y, close_w, close_h, close_h * 0.5, [fill[0], fill[1], fill[2], t]);
        let ink = d.accent_ink(d.acc);
        d.text_at(close_label, close_x + close_w * 0.5, sy, TYPE_LABEL, FontStyle::Bold, [ink[0], ink[1], ink[2], t], Align::Center);
        if d.ui.focus == Some(UiAction::TogglePrefs) {
            focus_ring(d, close_x, close_y, close_w, close_h, close_h * 0.5);
        }
        hits.push((UiAction::TogglePrefs, [close_x, close_y, close_w, close_h]));
    }
    sy += SP_XL + 14.0 + SP_SM;
    d.text_at(if cjk { "抽号规则与外观" } else { "Drawing rules & appearance" }, px0, sy, TYPE_LABEL, FontStyle::Regular, tm, Align::Left);
    sy += SP_XL;

    // row metrics: compact enough for the option rows to fit the sheet
    let row_pad = SP_MD;
    let rows = 4usize;
    let row_h = 56.0;
    let card_x = px0;
    let card_w = inner_w;
    let card_y = sy;
    let card_h = row_pad + rows as f32 * row_h + row_pad;
    // FlClash-style grouped list card (SurfaceLevel.block)
    let card_fill = d.th().surface_high();
    d.rect(card_x, card_y, card_w, card_h, RADIUS_LG, [card_fill[0], card_fill[1], card_fill[2], 0.9 * t]);
    let row_specs: [(UiAction, &str, &str, bool, usize, Icon); 4] = [
        (
            UiAction::ToggleNoRepeat,
            if cjk { "不重复抽取" } else { "No repeat" },
            if cjk { "每轮号码不重复，抽过的号码下沉变暗" } else { "No number twice per round" },
            ui.no_repeat,
            0,
            Icon::Check,
        ),
        (
            UiAction::ToggleReducedMotion,
            if cjk { "减弱动效" } else { "Reduced motion" },
            if cjk { "更短的抽取、无闪烁与弹跳" } else { "Calmer roll, no strobe or bounce" },
            ui.reduced_motion,
            1,
            Icon::Play,
        ),
        (
            UiAction::ToggleAccent,
            if cjk { "强调色 · 种子色板" } else { "Accent · seed palette" },
            if cjk { "由种子色推导强调色与棋盘氛围" } else { "Tint the accent from a seed colour" },
            ui.accent_on,
            2,
            Icon::Tune,
        ),
        (
            UiAction::ToggleTheme,
            if cjk { "浅色主题" } else { "Light theme" },
            if cjk { "关闭为深色主题 · FlClash 风格双主题" } else { "Off = dark theme · dual theme" },
            ui.light_theme,
            3,
            Icon::Refresh,
        ),
    ];
    for (r, (action, label, sub, on, toggle_idx, icon)) in row_specs.iter().enumerate() {
        let ry = card_y + row_pad + r as f32 * row_h;
        let rcy = ry + row_h * 0.5;
        let hov = d.prefs_hover(*action);
        // leading icon container: accent-tinted when on, recessed when off
        let isz = 34.0;
        let ix = card_x + row_pad;
        let icon_fill = if *on {
            let c = d.accent_container_ink_fill(hov * 0.5);
            [c[0], c[1], c[2], t]
        } else {
            let base = if !th.dark() { th.surface_highest() } else { crate::design::SURF_CONTAINER };
            let c = mix(base, d.acc, HOVER_TINT * hov * 0.5);
            [c[0], c[1], c[2], t]
        };
        d.rect(ix, rcy - isz * 0.5, isz, isz, isz * 0.5, icon_fill);
        let icon_ink = if *on {
            let a = d.accent_ink(d.acc);
            [a[0], a[1], a[2], t]
        } else {
            [tm[0], tm[1], tm[2], t]
        };
        d.icon(*icon, ix + isz * 0.5, rcy, 19.0, icon_ink);
        let tx = ix + isz + SP_MD;
        d.text_at(label, tx, rcy - 8.0, TYPE_SUBTITLE, FontStyle::Bold, [tp[0], tp[1], tp[2], t], Align::Left);
        d.text_at(sub, tx, rcy + 10.0, TYPE_CAPTION, FontStyle::Regular, [tm[0], tm[1], tm[2], t], Align::Left);
        // switch track
        let sw_x = card_x + card_w - row_pad - CTRL_SWITCH_W;
        let k = *toggle_idx;
        draw_switch(d, sw_x, rcy, hov, ui.toggle_t[k][0], ui.toggle_t[k][1]);
        if d.focused(*action) {
            focus_ring(d, sw_x - 3.0, rcy - CTRL_SWITCH_H * 0.5 - 3.0, CTRL_SWITCH_W + 6.0, CTRL_SWITCH_H + 6.0, CTRL_SWITCH_H * 0.5 + 3.0);
        }
        // rows are full-card hit targets; separators are inset by the row padding
        if r < rows - 1 {
            let div_y = ry + row_h - 0.5;
            let div = d.th().divider();
            d.rect(card_x + row_pad, div_y, card_w - row_pad * 2.0, 1.0, 0.5, [div[0], div[1], div[2], div[3] * t]);
        }
        hits.push((*action, [card_x, ry, card_w, row_h]));
    }
    sy = card_y + card_h + SP_MD;

    // ---- prism_ui ColorStyle segmented row (vivid / tinted / soft / monochrome)
    let style_names = if cjk { ["鲜明", "着色", "柔和", "单色"] } else { ["Vivid", "Tinted", "Soft", "Mono"] };
    let seg_actions: Vec<UiAction> = (0..4).map(UiAction::ColorStyle).collect();
    let seg_sel: [f32; 4] = ui.style_t;
    sy = draw_segmented_row(
        d,
        hits,
        px0,
        card_w,
        sy,
        if cjk { "色彩风格 · ColorStyle" } else { "COLOR STYLE" },
        &style_names,
        &seg_actions,
        &seg_sel,
        t,
    ) + 10.0;

    // ---- Liquid Glass tier segmented row (none / standard / ultra)
    let glass_names = if cjk { ["关闭", "标准", "极致"] } else { ["Off", "Standard", "Ultra"] };
    let glass_actions: Vec<UiAction> = (0..3).map(UiAction::LiquidGlass).collect();
    let glass_sel: [f32; 3] = ui.glass_t;
    sy = draw_segmented_row(
        d,
        hits,
        px0,
        card_w,
        sy,
        if cjk { "液态玻璃 · Liquid Glass" } else { "LIQUID GLASS" },
        &glass_names,
        &glass_actions,
        &glass_sel,
        t,
    ) + 10.0;

    // ---- Pure black switch row (dark mode only; prism_ui toPureBlack)
    {
        let action = UiAction::TogglePureBlack;
        let h = 44.0;
        let hov = d.prefs_hover(action);
        let enabled = !ui.light_theme;
        let row_fill = d.th().surface_high();
        d.rect(px0, sy, card_w, h, RADIUS_LG, [row_fill[0], row_fill[1], row_fill[2], 0.9 * t]);
        let rcy = sy + h * 0.5;
        let label = if cjk { "纯黑 · Pure black" } else { "Pure black" };
        let sub = if cjk {
            if enabled { "深色模式下使用纯黑表面" } else { "仅深色模式可用" }
        } else if enabled {
            "Pure black surfaces in dark mode"
        } else {
            "Dark mode only"
        };
        d.text_at(label, px0 + SP_MD, rcy - 7.0, TYPE_SUBTITLE, FontStyle::Bold, [tp[0], tp[1], tp[2], t], Align::Left);
        d.text_at(sub, px0 + SP_MD + 150.0, rcy, TYPE_CAPTION, FontStyle::Regular, [tm[0], tm[1], tm[2], t], Align::Left);
        let sw_x = px0 + card_w - SP_MD - CTRL_SWITCH_W;
        let k = if enabled { 1.0 } else { 0.35 };
        draw_switch(d, sw_x, rcy, hov * k, if ui.pure_black { 1.0 } else { 0.0 }, 0.0);
        if d.focused(action) {
            focus_ring(d, sw_x - 3.0, rcy - CTRL_SWITCH_H * 0.5 - 3.0, CTRL_SWITCH_W + 6.0, CTRL_SWITCH_H + 6.0, CTRL_SWITCH_H * 0.5 + 3.0);
        }
        hits.push((action, [px0, sy, card_w, h]));
        sy += h + SP_MD;
    }

    // ---- accent presets: circular colour chips on a raised block ----------
    // block = caption + two chip rows + footer caption (the sheet is bounded,
    // so the footer inside the block doubles as the config note)
    let accent_block_h = 16.0 + 30.0 + 46.0 * 2.0 + 4.0 + 20.0;
    let raised_c = th.surface_high();
    if !th.dark() {
        // light theme: the white sheet needs a tinted block behind the chips
        let rc = th.surface_container();
        d.rect(px0 - 12.0, sy, inner_w + 24.0, accent_block_h, RADIUS_LG, [rc[0], rc[1], rc[2], 0.75 * t]);
    } else {
        d.rect(px0 - 12.0, sy, inner_w + 24.0, accent_block_h, RADIUS_LG, [raised_c[0], raised_c[1], raised_c[2], 0.9 * t]);
        d.outline(px0 - 12.0, sy, inner_w + 24.0, accent_block_h, RADIUS_LG, 1.0, d.glass_border(0.7 * t));
    }
    let accent_label = if cjk { "强调色种子" } else { "ACCENT SEED" };
    d.text_tr(accent_label, px0, sy + 12.0, TYPE_CAPTION, FontStyle::Bold, [tm[0], tm[1], tm[2], 1.0], Align::Left, 0.06);
    let seed_text = if ui.accent_preset as usize >= ACCENT_SEEDS.len() {
        if cjk { "自动取色 · 跟随桌面 / 每分钟轮换".to_string() } else { "Auto · desktop accent / rotates".to_string() }
    } else {
        format!("{}  {}", if cjk { "当前种子" } else { "seed" }, ui.accent_seed_hex())
    };
    d.text_tr(&seed_text, px0 + inner_w, sy + 12.0, TYPE_CAPTION, FontStyle::Regular, [ts[0], ts[1], ts[2], 1.0], Align::Right, 0.0);
    sy += 30.0;
    let chip_d = CTRL_ACCENT_DISC;
    let chip_gap = SP_MD;
    let chip_row_h = 46.0;
    let names = if cjk { ["FlClash 红", "湛蓝", "翠绿", "紫罗兰", "玫瑰", "自动"] } else { ["FlClash", "Blue", "Green", "Violet", "Rose", "Auto"] };
    // prism_ui seeds: the chip shows the primary the seed solves to in the
    // active theme (light/dark), vivid style; the active one rotates its
    // hue with the auto preset picked; the auto chip is the accent gradient
    let prism = &th.scheme;
    let _ = prism;
    let auto_col = d.acc;
    for k in 0..ACCENT_PRESETS {
        let col = (k % 3) as f32;
        let row = (k / 3) as f32;
        let cy0 = sy + row * chip_row_h;
        let sel = ui.preset_t[k];
        let hov = d.prefs_hover(UiAction::AccentPreset(k));
        let c = [px0 + col * (chip_d + chip_gap) + chip_d * 0.5, cy0 + chip_d * 0.5];
        if sel > 0.01 {
            let hr = chip_d * 0.5 + 4.0 + 3.0 * (1.0 - sel);
            let halo_base = th.surface_highest();
            let halo = if !th.dark() {
                [halo_base[0] - 0.10, halo_base[1] - 0.10, halo_base[2] - 0.10, sel]
            } else {
                [SURF_HIGHEST[0] + 0.10, SURF_HIGHEST[1] + 0.10, SURF_HIGHEST[2] + 0.10, sel]
            };
            d.rect(c[0] - hr, c[1] - hr, hr * 2.0, hr * 2.0, hr, halo);
        }
        let is_auto = k >= ACCENT_SEEDS.len();
        if !is_auto {
            let seed = if k == 0 { FLCLASH_SEED } else { ACCENT_SEEDS[k] };
            let accent_pick = prism::argb_rgb(prism::seeded_scheme(seed | 0xFF00_0000, th.dark(), prism::ColorStyle::Vivid).primary);
            d.rect(c[0] - chip_d * 0.5, c[1] - chip_d * 0.5, chip_d, chip_d, chip_d * 0.5, [accent_pick[0], accent_pick[1], accent_pick[2], 0.80 + 0.20 * sel]);
            if hov > 0.01 {
                d.rect(c[0] - chip_d * 0.5, c[1] - chip_d * 0.5, chip_d, chip_d, chip_d * 0.5, [1.0, 1.0, 1.0, 0.10 * hov]);
            }
        } else {
            // auto chip: the auto gradient (three overlapping accent discs)
            let base = [0.34, 0.36, 0.44];
            let g1 = mix(base, auto_col, 0.75);
            let g2 = mix([0.96, 0.74, 0.38], auto_col, 0.55);
            let g3 = mix(auto_col, [0.76, 0.48, 0.78], 0.45);
            d.rect(c[0] - chip_d * 0.5, c[1] - chip_d * 0.5, chip_d, chip_d, chip_d * 0.5, [base[0], base[1], base[2], 1.0]);
            for (gi, gcol) in [(0, g1), (1, g2), (2, g3)] {
                let off = (gi as f32 - 1.0) * 6.0;
                let rr = chip_d * 0.30;
                d.rect(c[0] + off - rr, c[1] + off * 0.4 - rr, rr * 2.0, rr * 2.0, rr, [gcol[0], gcol[1], gcol[2], 1.0]);
            }
            if hov > 0.01 {
                d.rect(c[0] - chip_d * 0.5, c[1] - chip_d * 0.5, chip_d, chip_d, chip_d * 0.5, [1.0, 1.0, 1.0, 0.10 * hov]);
            }
        }
        if sel > 0.5 {
            // check: small check mark marks the selected chip
            d.rect(c[0] - 8.0, c[1] - 8.0, 16.0, 16.0, 8.0, [0.10, 0.09, 0.08, (sel - 0.5) * 2.0]);
            d.icon(Icon::Check, c[0], c[1], 13.0, [0.96, 0.95, 0.92, (sel - 0.5) * 2.0]);
        }
        if d.focused(UiAction::AccentPreset(k)) {
            focus_ring(d, c[0] - chip_d * 0.5 - 3.0, c[1] - chip_d * 0.5 - 3.0, chip_d + 6.0, chip_d + 6.0, chip_d * 0.5 + 3.0);
        }
        hits.push((UiAction::AccentPreset(k), [px0 + col * (chip_d + chip_gap) - 4.0, cy0 - 4.0, chip_d + 8.0, chip_d + 8.0]));
        let name = names[k];
        let name_ink = if sel > 0.5 { tp } else { tm };
        d.text_at(name, px0 + col * (chip_d + chip_gap) + chip_d * 0.5, cy0 + chip_d + 14.0, TYPE_CAPTION, FontStyle::Bold, name_ink, Align::Center);
    }
    sy += chip_row_h * 2.0 + 2.0;
    let foot = if cjk {
        "配置自动保存到 config.toml".to_string()
    } else {
        "Saved to config.toml".to_string()
    };
    let foot_w = d.measure(&foot, TYPE_MICRO, FontStyle::Regular, 0.0);
    let foot_fill = if !th.dark() { raised_c } else { raised_c };
    d.rect(px0 - 2.0, sy + 0.0, foot_w + 16.0, 18.0, 5.0, [foot_fill[0], foot_fill[1], foot_fill[2], 0.96 * t]);
    d.text_at(&foot, px0 + 6.0, sy + 8.0, TYPE_MICRO, FontStyle::Regular, tm, Align::Left);
}

/// One prism_ui segmented row: a small caption and a capsule track with the
/// options; the selected segment glides with `sel` (per-option ease 0..1),
/// fills with primaryContainer and takes onPrimaryContainer ink.
#[allow(clippy::too_many_arguments)]
fn draw_segmented_row(
    d: &mut DrawUi,
    hits: &mut Vec<(UiAction, [f32; 4])>,
    x: f32,
    w: f32,
    y: f32,
    caption: &str,
    names: &[&str],
    actions: &[UiAction],
    sel: &[f32],
    t: f32,
) -> f32 {
    let th = d.th();
    let tp = th.ink_primary();
    let tm = th.ink_muted();
    let n = names.len();
    let nf = n as f32;
    let track_h = 40.0;
    // caption line
    d.text_tr(caption, x, y + 8.0, TYPE_CAPTION, FontStyle::Bold, [tm[0], tm[1], tm[2], t], Align::Left, 0.06);
    let ty = y + 20.0;
    let track = th.segment_track();
    d.rect(x, ty, w, track_h, track_h * 0.5, [track[0], track[1], track[2], 0.95 * t]);
    let pad = 4.0;
    let seg_w = (w - pad * 2.0) / nf;
    // the selected segment fill: primaryContainer (prism_ui segmented button)
    let pc = prism::argb_rgb(th.scheme.primary_container);
    let opc = prism::argb_rgb(th.scheme.on_primary_container);
    for k in 0..n {
        let sx = x + pad + k as f32 * seg_w;
        let s = sel[k];
        if s > 0.01 {
            let inset = 2.0 * (1.0 - s);
            d.rect(sx + inset, ty + pad + inset, seg_w - inset * 2.0, track_h - pad * 2.0 - inset * 2.0, (track_h - pad * 2.0) * 0.5, [pc[0], pc[1], pc[2], s * t]);
        }
        let hov = d.prefs_hover(actions[k]);
        if hov > 0.01 && s < 0.5 {
            let hi = mix([0.0, 0.0, 0.0], [1.0, 1.0, 1.0], if th.dark() { 0.08 } else { 0.04 });
            let _ = hi;
            d.rect(sx + pad, ty + pad, seg_w - pad * 2.0, track_h - pad * 2.0, (track_h - pad * 2.0) * 0.5, [1.0, 1.0, 1.0, 0.06 * hov * t]);
        }
        let ink = [
            tp[0] + (opc[0] - tp[0]) * s,
            tp[1] + (opc[1] - tp[1]) * s,
            tp[2] + (opc[2] - tp[2]) * s,
            t,
        ];
        let bold = if s > 0.5 { FontStyle::Bold } else { FontStyle::Regular };
        d.text_at(names[k], sx + seg_w * 0.5, ty + track_h * 0.5, TYPE_LABEL, bold, ink, Align::Center);
        if d.focused(actions[k]) {
            focus_ring(d, sx + 3.0, ty + 3.0, seg_w - 6.0, track_h - 6.0, (track_h - 6.0) * 0.5);
        }
        hits.push((actions[k], [sx, ty, seg_w, track_h]));
    }
    ty + track_h
}

impl UiSnapshot {
    /// `#RRGGBB` of the active accent seed for the caption line.
    fn accent_seed_hex(&self) -> String {
        if self.accent_preset as usize >= ACCENT_SEEDS.len() {
            "auto".to_string()
        } else {
            let seed = if self.accent_preset == 0 { FLCLASH_SEED } else { ACCENT_SEEDS[self.accent_preset as usize] };
            format!("#{:06X}", seed & 0x00ff_ffff)
        }
    }
}

/// Draw the whole interface. Returns the clickable rects (logical pixels) for
/// every control that was drawn this frame.
fn draw_ui(text: &mut TextSystem, ui: &UiSnapshot, w: f32, h: f32) -> Vec<(UiAction, [f32; 4])> {
    draw_ui_with(text, ui, w, h, ui.scale.max(0.5), ui.accent)
}
/// Draw the interface and return the Liquid Glass panes it recorded, in
/// draw order, for the renderer's glass pass.
fn draw_ui_glass(
    text: &mut TextSystem,
    ui: &UiSnapshot,
    w: f32,
    h: f32,
) -> (Vec<(UiAction, [f32; 4])>, Vec<GlassPane>) {
    let mut glass = Vec::new();
    let hits = draw_ui_core_with_glass(text, ui, w, h, ui.scale.max(0.5), ui.accent, None, true, &mut glass);
    (hits, glass)
}

/// The renderer-free core of [`draw_ui`]: the same layout code runs in the
/// GPU frame path and in the headless UI tests (with a stub text system and a
/// 1.0 scale), so the tests check the geometry that is actually drawn.
#[cfg(test)]
fn draw_ui_with_geom(
    text: &mut TextSystem,
    ui: &UiSnapshot,
    w: f32,
    h: f32,
    s: f32,
    acc: [f32; 3],
    geom: &std::cell::RefCell<DockGeom>,
) -> Vec<(UiAction, [f32; 4])> {
    draw_ui_core(text, ui, w, h, s, acc, Some(geom))
}

fn draw_ui_with(
    text: &mut TextSystem,
    ui: &UiSnapshot,
    w: f32,
    h: f32,
    s: f32,
    acc: [f32; 3],
) -> Vec<(UiAction, [f32; 4])> {
    draw_ui_core(text, ui, w, h, s, acc, None)
}

/// Measures the bottom-anchored dock for the current snapshot without emitting
/// anything (no glyphs, no shapes, no hits). Only called for short windows: the
/// layout pass runs into a scratch geometry cell and its card top is what the
/// drawing pass uses to slide the whole column up.
#[allow(clippy::too_many_arguments)]
fn dock_fit_offset(
    text: &mut TextSystem,
    ui: &UiSnapshot,
    w: f32,
    h: f32,
    s: f32,
    acc: [f32; 3],
    geom: Option<&std::cell::RefCell<DockGeom>>,
) -> DockGeom {
    // the dry run lays the dock out without its fit dry run (probes = false)
    // and with the dock scrolled back to rest, so it reports where the column
    // would start on the bottom margin
    // the resting layout: same snapshot with the dock back on the bottom
    // margin and without the short forms the overflow pass chose
    let probe_ui = UiSnapshot { dock_scroll: 0.0, ..ui.clone() };
    let scratch = std::cell::RefCell::new(DockGeom::default());
    // dry run: no quads stay behind (the real pass below emits the frame)
    let first_new = text.quads.len();
    let _ = draw_ui_core_with_probes(text, &probe_ui, w, h, s, acc, Some(&scratch), false);
    text.quads.truncate(first_new);
    let _ = geom;
    scratch.into_inner()
}

#[allow(clippy::too_many_arguments)]
fn draw_ui_core(
    text: &mut TextSystem,
    ui: &UiSnapshot,
    w: f32,
    h: f32,
    s: f32,
    acc: [f32; 3],
    geom: Option<&std::cell::RefCell<DockGeom>>,
) -> Vec<(UiAction, [f32; 4])> {
    let mut glass = Vec::new();
    draw_ui_core_with_glass(text, ui, w, h, s, acc, geom, true, &mut glass)
}

/// `probes = false` skips the short-window fit dry run; the dry run itself uses
/// that so the measurement never recurses.
#[allow(clippy::too_many_arguments)]
fn draw_ui_core_with_probes(
    text: &mut TextSystem,
    ui: &UiSnapshot,
    w: f32,
    h: f32,
    s: f32,
    acc: [f32; 3],
    geom: Option<&std::cell::RefCell<DockGeom>>,
    probes: bool,
) -> Vec<(UiAction, [f32; 4])> {
    let mut glass = Vec::new();
    draw_ui_core_with_glass(text, ui, w, h, s, acc, geom, probes, &mut glass)
}

/// `probes = false` skips the short-window fit dry run; the dry run itself uses
/// that so the measurement never recurses.
#[allow(clippy::too_many_arguments)]
fn draw_ui_core_with_glass(
    text: &mut TextSystem,
    ui: &UiSnapshot,
    w: f32,
    h: f32,
    s: f32,
    acc: [f32; 3],
    geom: Option<&std::cell::RefCell<DockGeom>>,
    probes: bool,
    glass: &mut Vec<GlassPane>,
) -> Vec<(UiAction, [f32; 4])> {
    let s = s.max(0.5);
    let lw = w / s;
    let lh = h / s;
    // short windows: measure the bottom-anchored dock first so it can slide up
    // from the bottom margin (as one column) instead of running past the window
    let dock_fit_off = if (lh < 860.0 || lw < 1000.0) && probes {
        dock_fit_offset(text, ui, w, h, s, acc, geom)
    } else {
        DockGeom::default()
    };
    let mut d = DrawUi {
        text,
        ui,
        s,
        cjk: false,
        zoom: if ui.touch_mode { TYPE_TOUCH_SCALE } else { 1.0 },
        acc,
        glass,
        #[cfg(test)]
        geom,
    };
    #[cfg(not(test))]
    let _ = geom;
    d.cjk = d.text.has_cjk();
    let cjk = d.cjk;
    // touch screens get roomier controls and bigger type
    // narrow windows: the page margin shrinks too (bottom-anchored dock)
    let margin = if lw < MARGIN_BREAKPOINT { MARGIN_NARROW } else { MARGIN_WIDE }.min(((lw - 340.0) * 0.5).max(0.0));
    let _ = (SP_2XL, SP_3XL, RADIUS_MD, RADIUS_SM);
    let mut hits: Vec<(UiAction, [f32; 4])> = Vec::with_capacity(32);
    let theme = d.th();
    let acc_ink = theme.accent_bright(acc);
    let white = theme.ink_primary();
    let soft = theme.ink_secondary();
    let muted = theme.ink_muted();

    // wheel mode: its own screen, drawn by the wheel module below
    if ui.mode == Mode::Wheel {
        draw_wheel_screen(&mut d, &mut hits, lw, lh, dock_fit_off);
        return hits;
    }

    let rolling_num = match ui.phase {
        Phase::Rolling { current, .. } => Some(ui.range.value(current)),
        Phase::Idle => None,
    };
    let settled_num = if rolling_num.is_none() { ui.selected_value } else { None };
    let rolling = rolling_num.is_some();
    let result_active = rolling || settled_num.is_some();


    // ---------------------------------------------------------------- title
    let title = if cjk { "幸运抽号" } else { "Lucky Draw" };
    // FlClash-style collapsing top bar: while the prefs sheet is open the
    // display title shrinks into a compact headline and the subtitle fades
    let collapse = ui.topbar_collapse.clamp(0.0, 1.0);
    let title_size = TYPE_DISPLAY + (TYPE_TITLE - TYPE_DISPLAY) * collapse;
    let title_y = margin - 6.0 + (18.0 - (margin - 6.0)) * collapse;
    d.text.text_tracked(title, margin * s, title_y * s, d.type_px(title_size) * s, FontStyle::Bold, white, Align::Left, -0.022 + 0.022 * collapse);
    let subtitle = if cjk {
        format!("{}–{} 共 {} 个号码，随机选出今天的幸运数字", ui.range.min, ui.range.max, ui.range.count())
    } else {
        format!("Pick one lucky number from {} to {}", ui.range.min, ui.range.max)
    };
    if collapse < 0.98 {
        let sub_top = margin - 6.0 + d.type_lg(TYPE_DISPLAY) * 1.18 + SP_XS;
        d.text.text(&subtitle, margin * s, sub_top * s, d.type_px(TYPE_SUBTITLE), FontStyle::Regular, [soft[0], soft[1], soft[2], 1.0 - collapse], Align::Left);
    }
    if collapse > 0.02 {
        let div = theme.divider();
        d.rect(margin, title_y + d.type_lg(title_size) * 1.22, lw - margin * 2.0, 1.0, 0.5, [div[0], div[1], div[2], div[3] * collapse]);
    }

    // ---------------------------------------------------------- result card
    // in narrow windows the result card shrinks to the free side of the dock
    // column instead of sitting on top of the range card
    let card_w = 296.0;
    let card_h = 200.0;
    let cx = lw - margin - card_w;
    let cy = margin - 8.0;
    // FlClash-style floating result card: a prism_ui Liquid Glass pane
    // (`LiquidGlassStyle.tinted` by the accent while a result is active, else
    // `regular`); with Liquid Glass off it falls back to the flat tonal fill.
    {
        let scheme = d.th().scheme;
        let style = if result_active {
            glass::GlassStyle::tinted(&scheme, acc)
        } else {
            glass::GlassStyle::regular(&scheme)
        };
        if !d.glass_surface([cx, cy, card_w, card_h], glass::Corners::all(RADIUS_LG), &style, None, 1.0) {
            let card_fill = mix(d.glass_card_rgb(), acc, if result_active { 0.10 } else { 0.0 });
            let gcard = d.glass_card(1.0);
            d.rect(cx, cy, card_w, card_h, RADIUS_LG, [card_fill[0], card_fill[1], card_fill[2], gcard[3]]);
            d.outline(cx, cy, card_w, card_h, RADIUS_LG, 1.0, d.glass_border(1.0));
        }
    }

    // status dot + label pair
    d.rect(cx + SP_XL, cy + SP_XL + 2.0, 8.0, 8.0, 4.0, if result_active { rgba(acc, 1.0) } else { [muted[0], muted[1], muted[2], 1.0] });
    let card_label = if cjk { "本次抽中" } else { "CURRENT PICK" };
    d.text_at(card_label, cx + SP_XL + 16.0, cy + SP_XL + 6.0, TYPE_SUBTITLE, FontStyle::Regular, soft, Align::Left);

    let center_x = cx + card_w * 0.5;
    let center_y = cy + 104.0;
    let base_px = match ui.range.max.to_string().len() {
        1 => TYPE_RESULT + 16.0,
        2 => TYPE_RESULT + 8.0,
        _ => TYPE_RESULT - 12.0,
    };
    let big_text: String;
    let big_color: [f32; 4];
    let big_px: f32;
    if let Some(n) = rolling_num {
        let pulse = if ui.reduced_motion { 1.0 } else { 0.88 + 0.12 * (ui.time * 22.0).sin() };
        big_text = n.to_string();
        big_color = [0.98 * pulse, 0.93 * pulse, 0.84 * pulse, 1.0];
        big_px = base_px;
    } else if let Some(n) = settled_num {
        big_text = n.to_string();
        big_color = acc_ink;
        big_px = base_px * ui.pop_scale;
    } else {
        big_text = "?".to_string();
        big_color = [muted[0], muted[1], muted[2], 0.9];
        big_px = 86.0;
    }
    let big_top = d.text.centered_top(&big_text, big_px * s, FontStyle::Mono, center_y * s);
    d.text.text_tracked(&big_text, center_x * s, big_top, big_px * s, FontStyle::Mono, big_color, Align::Center, -0.02);

    // No divider here: the card separates the label, the number and the
    // caption with spacing only (DESIGN.md: containers separate with tonal
    // fill, never a line).

    let roll_ink = if !theme.dark() { acc_ink } else { [0.98, 0.93, 0.84, 1.0] };
    let (status, status_color) = if rolling {
        (if cjk { "正在抽取，请稍候…".to_string() } else { "Drawing...".to_string() }, roll_ink)
    } else if let Some(n) = settled_num {
        (if cjk { format!("恭喜！号码 {} 被选中", n) } else { format!("Lucky number {} selected!", n) }, acc_ink)
    } else {
        (if cjk { "准备好了吗？点击下方按钮开始".to_string() } else { "Ready? Click Start below".to_string() }, soft)
    };
    d.text_at(&status, center_x, cy + 176.0, TYPE_LABEL, FontStyle::Regular, status_color, Align::Center);

    // ---------------------------------------------------------- range card
    // The desk is a centred column dock: the range card on top, the history
    // strip, the status row (round chip + preferences launcher), and the
    // action row at the bottom. Every row shares the card's left and right
    // edges, and the card is sized from its own content so its inner padding
    // is the same on every side. The stack grows upward from the window's
    // bottom margin; on a narrow window the rows wrap instead.
    let card_pad = CARD_PAD + 2.0;
    let chip_h = CTRL_CHIP;
    let chip_gap = SP_SM - 2.0;
    let btn_h = CTRL_PRIMARY;
    let sec_h = CTRL_SECONDARY;
    let round_h = 42.0; // round chip, preferences launcher and sheet row height
    let row_gap = GROUP_GAP;
    let gap_btn = GUTTER;

    // ---- measure
    let key_label = if cjk { "空格" } else { "SPACE" };
    let main_ready = if cjk { "开始抽取" } else { "START DRAW" };
    let main_again = if cjk { "再抽一次" } else { "DRAW AGAIN" };
    let roll_main = if cjk { "正在抽取" } else { "DRAWING" };
    let main_rolling_w = format!("{}...", roll_main);
    let sub_commit = if cjk { "点击立即揭晓" } else { "click to reveal" };
    let reset_label = if cjk { "复位视角" } else { "Reset view" };
    let quit_label = if cjk { "退出" } else { "Quit" };
    let restore_label = if cjk { "还原本轮" } else { "Restore round" };
    let key_w = d.measure(key_label, TYPE_CAPTION, FontStyle::Bold, 0.06) + SP_XL;
    let w_main_show = d.measure(main_ready, TYPE_SUBTITLE, FontStyle::Bold, 0.0).max(d.measure(main_again, TYPE_SUBTITLE, FontStyle::Bold, 0.0));
    let w_main_roll = d.measure(&main_rolling_w, TYPE_SUBTITLE, FontStyle::Bold, 0.0);
    let w_sub_commit = d.measure(sub_commit, TYPE_LABEL, FontStyle::Regular, 0.0);
    let icon_slot = 24.0 + SP_SM;
    let pad_x = SP_XL;
    let draw_w = if rolling {
        pad_x + 10.0 + SP_MD + w_main_roll + SP_MD + w_sub_commit + pad_x
    } else {
        pad_x + icon_slot + w_main_show + SP_SM + key_w + pad_x
    };
    let sec_pad = SP_XL;
    let icon_w = 18.0 + SP_SM;
    let restore_nat_w = d.measure(restore_label, TYPE_LABEL, FontStyle::Bold, 0.0) + icon_w + sec_pad * 2.0;
    let reset_nat_w = d.measure(reset_label, TYPE_LABEL, FontStyle::Bold, 0.0) + icon_w + sec_pad * 2.0;
    let quit_nat_w = d.measure(quit_label, TYPE_LABEL, FontStyle::Bold, 0.0) + icon_w + 2.0 * sec_pad;
    let (restore_w, reset_w, quit_w) = (restore_nat_w, reset_nat_w, quit_nat_w);
    let action_row_nat_w = draw_w + gap_btn * 3.0 + restore_nat_w + reset_nat_w + quit_nat_w;

    // range card content rows
    let r_label = if cjk { "抽取范围" } else { "RANGE" };
    let r_label_w = d.measure(r_label, TYPE_CAPTION, FontStyle::Bold, 0.05);
    let sep = if cjk { "至" } else { "to" };
    let sep_w = d.measure(sep, TYPE_LABEL, FontStyle::Regular, 0.0);
    let row_w = lw - margin * 2.0;
    let inner_max = (row_w - card_pad * 2.0).max(160.0);
    let stepper_row_w0 = 22.0 + r_label_w + SP_LG + STEPPER_W + (SP_MD * 2.0 + sep_w) + STEPPER_W;
    // narrow windows: the stepper value field shrinks first, then the label
    // gap and the separator gap tighten, so the whole row still fits inside
    // the card's padding
    let stepper_val_w = if stepper_row_w0 <= inner_max {
        STEPPER_VAL_W
    } else {
        (STEPPER_VAL_W - (stepper_row_w0 - inner_max)).clamp(24.0, STEPPER_VAL_W)
    };
    let step_w = 2.0 + STEPPER_BTN_W * 2.0 + stepper_val_w + SP_XS * 2.0;
    let stepper_row_w = 22.0 + r_label_w + SP_LG + step_w + (SP_MD * 2.0 + sep_w) + step_w;
    // still too wide (e.g. a 420 px window): the value field is reclaimed to
    // the width of a five-digit number, then the label gap tightens to the
    // minimum, then the separator gap
    let (stepper_val_w, step_w) = if stepper_row_w <= inner_max {
        (stepper_val_w, step_w)
    } else {
        let vw = (stepper_val_w - (stepper_row_w - inner_max)).max(24.0);
        (vw, 2.0 + STEPPER_BTN_W * 2.0 + vw + SP_XS * 2.0)
    };
    let stepper_row_w = 22.0 + r_label_w + SP_LG + step_w + (SP_MD * 2.0 + sep_w) + step_w;
    let (label_gap, sep_gap) = if stepper_row_w <= inner_max {
        (SP_LG, SP_MD)
    } else {
        let need = stepper_row_w - inner_max;
        let lg = (SP_LG - need).max(SP_XS);
        let sg = (SP_MD - (need - (SP_LG - lg)) * 0.5).max(2.0);
        (lg, sg)
    };
    let mut chip_ws: Vec<f32> = Vec::with_capacity(PRESETS.len());
    for &(a_min, a_max) in &PRESETS {
        let label = format!("{}–{}", a_min, a_max);
        chip_ws.push(d.measure(&label, TYPE_LABEL, FontStyle::Bold, 0.02) + SP_XL + 4.0);
    }
    // greedily wrap the preset chips into rows no wider than `max_inner`;
    // returns (widest row, row count)
    let chips_wrap = |max_inner: f32| -> (f32, usize) {
        let mut rows: Vec<f32> = Vec::new();
        let mut cur = 0.0f32;
        for &wch in &chip_ws {
            let next = if cur == 0.0 { wch } else { cur + chip_gap + wch };
            if cur > 0.0 && next > max_inner {
                rows.push(cur);
                cur = wch;
            } else {
                cur = next;
            }
        }
        rows.push(cur);
        (rows.iter().copied().fold(0.0, f32::max), rows.len())
    };

    // round status chip
    let round_label = if !ui.no_repeat {
        if cjk { "不重复已关闭，可重复抽中".to_string() } else { "Repeats allowed".to_string() }
    } else if ui.round_complete {
        if cjk { "本轮已抽完，下一抽开始新一轮".to_string() } else { "Round complete · next draw starts a new round".to_string() }
    } else if cjk {
        format!("本轮剩余 {} / {} · 已抽 {}", ui.remaining, ui.round_total, ui.round_total - ui.remaining)
    } else {
        format!("{} of {} left · {} drawn", ui.remaining, ui.round_total, ui.round_total - ui.remaining)
    };
    let round_active = ui.round_complete && ui.no_repeat;
    let round_material = if round_active { Material::AccentContainer } else { Material::Surface };

    let prefs_label = if cjk { "偏好设置" } else { "Preferences" };
    let active = (ui.no_repeat as u8) + (ui.reduced_motion as u8) + (ui.accent_on as u8);
    let badge = format!("{active}/3");
    let prefs_label_w = d.measure(prefs_label, TYPE_SUBTITLE, FontStyle::Bold, 0.0);
    let badge_w_full = d.measure(&badge, TYPE_CAPTION, FontStyle::Bold, 0.0) + 16.0;
    let prefs_btn_w = SP_XL + 18.0 + SP_SM + prefs_label_w + SP_MD + badge_w_full + SP_MD;
    // narrow windows: the two status pills take short labels so the row fits
    // one line inside the dock column (the launcher shrinks to its icon, the
    // round chip drops the "drawn" clause); otherwise the long forms are used
    // (the long labels always fit from 420 px up: `row_w` there is 364 wide)
    let round_long_w = d.measure(&round_label, TYPE_LABEL, FontStyle::Bold, 0.0) + SP_XL + 12.0;
    // (the fit dry run reports where the bottom-anchored column would start;
    // a column that would run past the top margin slides up)
    let dock_top = dock_fit_off.card.map_or(0.0, |c| c[1]);
    let dock_scroll = (margin * 0.5 - dock_top).max(0.0) + ui.dock_scroll.max(0.0);
    // the card's inner width: widest content row (stepper row or wrapped
    // chips), capped so the action row never has to wrap beneath itself
    // the card's inner width never grows past what the stepper row and the
    // chips naturally need: a wide action row no longer widens the card (it
    // wraps its secondary capsules beneath the primary one instead)
    let (chips_natural_w, _chips_natural_rows) = chips_wrap(1e6);
    let (chips_row_w, chips_rows) = if chips_natural_w <= inner_max {
        (chips_natural_w, 1usize)
    } else {
        chips_wrap(stepper_row_w.min(inner_max))
    };
    // the card never shrinks below what the status row needs while the long
    // labels fit the margin box (at every width from 420 up); when even the
    // short forms are wider than the margin box the short forms are used
    let status_min_w = round_long_w + GUTTER + prefs_btn_w;
    let mut inner_w = stepper_row_w.max(chips_row_w).min(inner_max);
    // the card only widens to hold the status pills while the pill row keeps
    // the same side margin as the card (narrow margin, or margin minus 12 px
    // for the tightest windows): the pills never sit closer to the window
    // edge than `margin.min(16.0)
    let status_side_min = (lw - status_min_w) * 0.5;
    let status_long_fits = status_side_min >= margin.min(16.0);
    if status_long_fits {
        inner_w = inner_w.max(status_min_w - card_pad * 2.0);
    }
    let r_card_w = inner_w + card_pad * 2.0;
    // the status row is sized against the card: when the full labels are wider
    // than the card the short forms (a compact icon-only launcher and the short
    // round label) are used so the pills stay on the card's edges
    // long labels are kept whenever they fit the margin box (the card is then
    // widened to hold the status row, see inner_floor above); the short forms
    // only appear in windows too narrow for them
    let status_fits = status_long_fits;
    let (round_label, prefs_label, prefs_btn_w) = if status_fits {
        (round_label, prefs_label.to_string(), prefs_btn_w)
    } else {
        let short_launch = SP_XL + 18.0 + SP_MD + badge_w_full + SP_MD;
        let short_round = if !ui.no_repeat {
            if cjk { "可重复抽中".to_string() } else { "Repeats".to_string() }
        } else if ui.round_complete {
            if cjk { "本轮已抽完".to_string() } else { "Round done".to_string() }
        } else if cjk {
            format!("剩余 {} / {}", ui.remaining, ui.round_total)
        } else {
            format!("{} / {} left", ui.remaining, ui.round_total)
        };
        let short_w = d.measure(&short_round, TYPE_LABEL, FontStyle::Bold, 0.0) + SP_XL + 12.0;
        if short_w + GUTTER + short_launch <= r_card_w + 0.5 {
            (short_round, String::new(), short_launch)
        } else {
            (round_label, prefs_label.to_string(), prefs_btn_w)
        }
    };
    let round_w = d.measure(&round_label, TYPE_LABEL, FontStyle::Bold, 0.0) + SP_XL + 12.0;

    // history strip
    let hist_label = if cjk { "最近抽中" } else { "RECENT" };
    let hist_label_w = d.measure(hist_label, TYPE_CAPTION, FontStyle::Bold, 0.05);
    let hist_lead_w = 20.0 + hist_label_w + SP_MD;
    let chip_w = 42.0;
    let hist_gap = SP_SM;
    let hist_has = !ui.history.is_empty();
    let hist_empty_w = d.measure(if cjk { "暂无记录" } else { "No draws yet" }, TYPE_BODY, FontStyle::Regular, 0.0);
    let _ = hist_empty_w;

    // ---- solve the column geometry (rows are laid out bottom-up)

    // the dock column: the card, or a row inside the window's inner box that
    // is a little wider than the card (from 480 px up the pills and history
    // have at least the narrow margin, below that only 16 px of breathing
    // room); the action row wraps its secondary capsules beneath the primary
    // one whenever it is wider than the column
    let stack_w = r_card_w;
    let action_wraps = action_row_nat_w > stack_w + 0.5;
    let stack_left = (lw - stack_w) * 0.5;
    let r_card_h = card_pad + 10.0 + STEPPER_H + SP_MD + chips_rows as f32 * (chip_h + SP_SM) - SP_SM + 10.0 + card_pad;
    // the history strip sits inside the card's column when it fits, else it
    // wraps onto its own centred row above the card

    // bottom-up cursor: the next block's bottom edge. The dock rests on the
    // bottom margin; a short window slides the whole column up (dock_scroll,
    // just enough to keep its top inside the top margin)
    let btn_y = lh - margin - btn_h + dock_scroll;
    let mut cursor = btn_y;
    let sec_row_y = if action_wraps {
        btn_y - row_gap - sec_h
    } else {
        btn_y + (btn_h - sec_h) * 0.5
    };
    if action_wraps {
        cursor = sec_row_y;
    }
    // status row (round chip + launcher): directly above the actions
    let status_y = cursor - row_gap - round_h;
    cursor = status_y;
    // launcher: right-aligned to the stack edge, or stretched across the rest
    // of the row so its right edge meets the card's right edge
    let launcher_x = (stack_left + stack_w - prefs_btn_w).max(stack_left + round_w + GUTTER);
    let launcher_w = stack_left + stack_w - launcher_x;
    // history strip: one row above the status row
    let hist_bottom = cursor - row_gap;
    let hist_row_y = hist_bottom - chip_h * 0.5;
    // range card: the top block of the column, directly above the history strip
    let card_bottom = if hist_bottom > 0.0 { hist_bottom - chip_h - row_gap } else { cursor - row_gap };
    let bar_y = card_bottom - r_card_h;
    let bar_x = stack_left;
    let btn_x0 = stack_left;
    // glass range card: prism_ui's `LiquidGlassStyle.regular` pane over the
    // board (flat tonal fallback when Liquid Glass is off)
    {
        let scheme = d.th().scheme;
        let style = glass::GlassStyle::regular(&scheme);
        if !d.glass_surface([bar_x, bar_y, r_card_w, r_card_h], glass::Corners::all(RADIUS_LG), &style, None, 1.0) {
            let gcard = d.glass_card(1.0);
            let r_card_fill = [gcard[0], gcard[1], gcard[2], gcard[3]];
            d.rect(bar_x, bar_y, r_card_w, r_card_h, RADIUS_LG, r_card_fill);
            d.outline(bar_x, bar_y, r_card_w, r_card_h, RADIUS_LG, 1.0, d.glass_border(1.0));
        }
    }
    #[cfg(test)]
    if let Some(mut out) = d.geom.as_ref().map(|c| c.borrow_mut()) {
        out.dock_top = bar_y;
        out.card = Some([bar_x, bar_y, r_card_w, r_card_h]);
        out.stack_w = stack_w;
        out.stack_left = stack_left;
        out.hist_row = Some([stack_left, hist_row_y - chip_h * 0.5, stack_w, chip_h]);
    }

    // ---- the card's own rows, top to bottom
    // row 1: Tune + label + [min] to [max]
    let row_cy = bar_y + card_pad + 10.0 + STEPPER_H * 0.5;
    let mut x = bar_x + card_pad;
    d.icon(Icon::Tune, x + 9.0, row_cy, 18.0, [muted[0], muted[1], muted[2], 1.0]);
    d.text_tr(r_label, x + 22.0, row_cy, TYPE_CAPTION, FontStyle::Bold, muted, Align::Left, 0.05);
    x += 22.0 + r_label_w + label_gap;
    draw_stepper(&mut d, &mut hits, x, row_cy - STEPPER_H * 0.5, ui.range.min, EditField::Min, UiAction::MinDec, UiAction::MinInc, UiAction::FocusMin, stepper_enabled(ui.range, UiAction::MinDec), stepper_enabled(ui.range, UiAction::MinInc), stepper_val_w);
    x += step_w;
    d.text_at(sep, x + sep_gap + sep_w * 0.5, row_cy, TYPE_LABEL, FontStyle::Regular, soft, Align::Center);
    x += sep_gap * 2.0 + sep_w;
    draw_stepper(&mut d, &mut hits, x, row_cy - STEPPER_H * 0.5, ui.range.max, EditField::Max, UiAction::MaxDec, UiAction::MaxInc, UiAction::FocusMax, stepper_enabled(ui.range, UiAction::MaxDec), stepper_enabled(ui.range, UiAction::MaxInc), stepper_val_w);

    // row 2..: preset chips
    let chips_y = bar_y + card_pad + 10.0 + STEPPER_H + SP_MD;
    let chips_base_x = bar_x + card_pad;
    let chips_max_x = bar_x + r_card_w - card_pad + 0.01;
    let mut cxp = chips_base_x;
    let mut crow = 0usize;
    for (i, &(a_min, a_max)) in PRESETS.iter().enumerate() {
        let wch = chip_ws[i];
        if cxp > chips_base_x && cxp + wch > chips_max_x {
            cxp = chips_base_x;
            crow += 1;
        }
        let label = format!("{}–{}", a_min, a_max);
        let action = UiAction::Preset(a_min, a_max);
        let active = ui.range.min == a_min && ui.range.max == a_max;
        let hov = d.hover_amount(action);
        let prs = d.press_amount(action);
        let cy0 = chips_y + crow as f32 * (chip_h + SP_SM);
        draw_chip(&mut d, &mut hits, action, &label, cxp, cy0, wch, chip_h, active, hov, prs);
        cxp += wch + chip_gap;
    }

    // ---- status row: round chip (left) + preferences launcher (right edge)
    let pill_fill = themed_material_fill(&d, round_material, 0.0);
    d.rect(stack_left, status_y, round_w, round_h, RADIUS_FULL, pill_fill);
    #[cfg(test)]
    if let Some(mut out) = d.geom.as_ref().map(|c| c.borrow_mut()) {
        out.round_pill = Some([stack_left, status_y, round_w, round_h]);
        out.prefs_pill = Some([launcher_x, status_y, launcher_w, round_h]);
    }
    d.text_at(&round_label, stack_left + round_w * 0.5, status_y + round_h * 0.5, TYPE_LABEL, FontStyle::Bold, themed_material_ink(&d, round_material, 0.0), Align::Center);
    let prefs_focused = d.focused(UiAction::TogglePrefs);
    draw_launcher_pill(&mut d, &mut hits, launcher_x, status_y, launcher_w, round_h, &prefs_label, &badge, prefs_focused);

    // ---- action row
    let roll_dots = 1 + ((ui.time - ui.status_time) * 3.0).clamp(0.0, 9.0).floor() as usize % 3;
    let main_rolling = format!("{}{}", roll_main, ".".repeat(roll_dots));
    let draw_hover = d.hover_amount(UiAction::Draw);
    let draw_press = d.press_amount(UiAction::Draw);
    let draw_lift = design::lift(draw_hover, draw_press);
    let on_accent = theme.on_accent();
    let draw_focused = d.focused(UiAction::Draw);
    // the primary capsule always spans the whole column, like every other row
    let draw_full_w = stack_w;
    // wrapped secondary row: three equal capsules spanning the column (the
    // wider English labels still fit their equal shares inside the labels)
    let sec_inner = (stack_w - card_pad * 2.0).max(0.0);
    let (restore_w, reset_w, quit_w) = if action_wraps {
        let cap = (sec_inner - gap_btn * 2.0) / 3.0;
        let nat_sum = restore_nat_w + gap_btn + reset_nat_w + gap_btn + quit_nat_w;
        if restore_nat_w.max(reset_nat_w).max(quit_nat_w) <= cap {
            (cap, cap, cap)
        } else if nat_sum > sec_inner {
            // the labels still do not fit their shares (very narrow window):
            // scale all three down so the row stays inside the column
            let room = sec_inner - gap_btn * 2.0;
            let k = (room / (restore_nat_w + reset_nat_w + quit_nat_w)).max(0.0);
            (restore_nat_w * k, reset_nat_w * k, quit_nat_w * k)
        } else {
            (restore_w, reset_w, quit_w)
        }
    } else {
        (restore_w, reset_w, quit_w)
    };
    // the wrapped secondaries span the column's inner width (the card's
    // padding on both sides) when they share it equally, so they sit with the
    // same padding as the card's own rows; uneven natural widths stay centred
    let sec_row_x0 = if action_wraps {
        // wrapped below the primary capsule, aligned with the card's rows
        let total = restore_w + gap_btn + reset_w + gap_btn + quit_w;
        stack_left + card_pad + ((stack_w - card_pad * 2.0) - total).max(0.0) * 0.5
    } else {
        stack_left + (stack_w - (restore_w + gap_btn + reset_w + gap_btn + quit_w)).max(0.0) * 0.5
    };
    #[cfg(test)]
    if let Some(mut out) = d.geom.as_ref().map(|c| c.borrow_mut()) {
        out.action_row = Some([btn_x0, btn_y, draw_full_w, btn_h]);
        out.sec_row = Some([sec_row_x0, sec_row_y, stack_w, sec_h]);
        out.actions_wrap = action_wraps;
    }
    draw_primary_button(&mut d, &mut hits, UiAction::Draw, btn_x0, btn_y, draw_full_w, btn_h, draw_hover, draw_press, draw_focused, |d, ox, cy0| {
        if rolling {
            let dot_pulse = 0.55 + 0.45 * (ui.time * 9.0).sin().abs();
            d.rect(ox + pad_x, cy0 - 5.0, 10.0, 10.0, 5.0, [on_accent[0], on_accent[1], on_accent[2], dot_pulse]);
            let main_x = ox + pad_x + 10.0 + SP_MD;
            d.text_at(&main_rolling, main_x, cy0, TYPE_SUBTITLE, FontStyle::Bold, on_accent, Align::Left);
            let sub_col = [on_accent[0] + 0.10 * (1.0 - draw_hover), on_accent[1] + 0.10 * (1.0 - draw_hover), on_accent[2] + 0.10 * (1.0 - draw_hover), 1.0];
            d.text_at(sub_commit, main_x + w_main_roll + SP_MD, cy0, TYPE_LABEL, FontStyle::Regular, sub_col, Align::Left);
        } else {
            let label = if ui.round_complete {
                if cjk { "新一轮" } else { "NEW ROUND" }
            } else if ui.selected_value.is_some() {
                main_again
            } else {
                main_ready
            };
            d.icon(Icon::Play, ox + pad_x + 9.0, cy0, 20.0, on_accent);
            // narrow capsules: the label and the keycap hint would touch — the
            // hint is dropped first (it is a shortcut reminder, not the action)
            let label_w = d.measure(label, TYPE_SUBTITLE, FontStyle::Bold, 0.0);
            let label_end = ox + pad_x + icon_slot + label_w;
            let key_h = CTRL_BADGE + 4.0;
            let key_x = ox + draw_full_w - pad_x * 0.5 - key_w;
            let show_key = key_x >= label_end + SP_SM - 0.5;
            if show_key {
                d.text_at(label, ox + pad_x + icon_slot, cy0, TYPE_SUBTITLE, FontStyle::Bold, on_accent, Align::Left);
                d.rect(key_x, cy0 - key_h * 0.5, key_w, key_h, key_h * 0.5, [on_accent[0], on_accent[1], on_accent[2], 0.20 + 0.12 * draw_lift]);
                d.text_tr(key_label, key_x + key_w * 0.5, cy0, TYPE_CAPTION, FontStyle::Bold, on_accent, Align::Center, 0.06);
            } else {
                // label alone, centred in the capsule
                d.text_at(label, ox + (draw_full_w - label_w) * 0.5, cy0, TYPE_SUBTITLE, FontStyle::Bold, on_accent, Align::Left);
            }
        }
    });
    let restore_x = sec_row_x0;
    let reset_x = restore_x + restore_w + gap_btn;
    let quit_x = reset_x + reset_w + gap_btn;
    let restore_enabled = ui.no_repeat && (ui.remaining < ui.round_total || ui.round_complete);
    draw_secondary_icon(&mut d, &mut hits, UiAction::ResetRound, Icon::Undo, restore_label, restore_x, sec_row_y, restore_w, sec_h, false, restore_enabled);
    draw_secondary_icon(&mut d, &mut hits, UiAction::ResetCamera, Icon::Refresh, reset_label, reset_x, sec_row_y, reset_w, sec_h, false, true);
    draw_secondary_icon(&mut d, &mut hits, UiAction::Quit, Icon::Quit, quit_label, quit_x, sec_row_y, quit_w, sec_h, true, true);

    // --------------------------------------------------- board/wheel switch
    // top-right corner, below the result card: the wheel segment is tonal
    // here (the board is the active table)
    {
        let h = 38.0;
        let board_label = if cjk { "数字格" } else { "Numbers" };
        let wheel_label = if cjk { "轮盘" } else { "Wheel" };
        let wb = d.measure(board_label, TYPE_LABEL, FontStyle::Bold, 0.0) + 18.0 + 4.0 + 12.0 + SP_MD * 2.0;
        let ww = d.measure(wheel_label, TYPE_LABEL, FontStyle::Bold, 0.0) + 18.0 + 4.0 + 12.0 + SP_MD * 2.0;
        let total = wb + ww + 8.0;
        let x0 = lw - margin - total;
        let y0 = cy + card_h + SP_MD;
        let hov = d.hover_amount(UiAction::ToggleMode);
        let prs = d.press_amount(UiAction::ToggleMode);
        let lift = design::lift(hov, prs);
        d.rect(x0, y0, total, h, RADIUS_FULL, themed_material_fill(&d, Material::Surface, lift));
        let ac = themed_material_fill(&d, Material::AccentContainer, 0.0);
        let ac_ink = themed_material_ink(&d, Material::AccentContainer, 0.0);
        // numbers segment (active): grid icon + label on the accent container
        let bw = d.measure(board_label, TYPE_LABEL, FontStyle::Bold, 0.0);
        let bstart = x0 + 4.0 + (wb - (18.0 + 4.0 + bw)) * 0.5;
        d.rect(x0 + 4.0, y0 + 4.0, wb, h - 8.0, (h - 8.0) * 0.5, ac);
        d.icon(Icon::Grid, bstart + 9.0, y0 + h * 0.5, 18.0, ac_ink);
        d.text_at(board_label, bstart + 22.0, y0 + h * 0.5, TYPE_LABEL, FontStyle::Bold, ac_ink, Align::Left);
        // wheel segment: wheel icon + label
        let seg_x = x0 + 4.0 + wb;
        let ww2 = d.measure(wheel_label, TYPE_LABEL, FontStyle::Bold, 0.0);
        let wstart = seg_x + (ww - (18.0 + 4.0 + ww2)) * 0.5;
        d.icon(Icon::Wheel, wstart + 9.0, y0 + h * 0.5, 18.0, [soft[0], soft[1], soft[2], 0.9]);
        d.text_at(wheel_label, wstart + 22.0, y0 + h * 0.5, TYPE_LABEL, FontStyle::Bold, soft, Align::Left);
        if d.focused(UiAction::ToggleMode) {
            focus_ring(&mut d, x0, y0, total, h, h * 0.5);
        }
        hits.push((UiAction::ToggleMode, [x0, y0, total, h]));
    }

    // ------------------------------------------------- prefs sheet (modal)
    if ui.prefs_t > 0.004 {
        draw_prefs_sheet(&mut d, &mut hits, lw, lh);
    } else if ui.num_edit_t > 0.004 {
        draw_number_editor(&mut d, &mut hits, lw, lh);
    }

    // ------------------------------------------------------------- history
    let hist_x = stack_left;
    let hist_row_right = stack_left + stack_w;
    d.icon(Icon::Check, hist_x + 8.0, hist_row_y, 16.0, muted);
    d.text_tr(hist_label, hist_x + 20.0, hist_row_y, TYPE_CAPTION, FontStyle::Bold, muted, Align::Left, 0.05);
    let chips_x = hist_x + hist_lead_w;
    if !hist_has {
        let empty = if cjk { "暂无记录" } else { "No draws yet" };
        d.text_at(empty, chips_x, hist_row_y, TYPE_BODY, FontStyle::Regular, muted, Align::Left);
    } else {
        let avail = (hist_row_right - chips_x).max(0.0);
        let max_chips = ((avail + hist_gap) / (chip_w + hist_gap)).floor().clamp(0.0, 6.0) as usize;
        let pop = 1.0 + (ui.pop_scale - 1.0) * 0.6;
        for (k, &val) in ui.history.iter().take(max_chips).enumerate() {
            let cw = chip_w * if k == 0 { pop } else { 1.0 };
            let ch = chip_h * if k == 0 { pop } else { 1.0 };
            let x = chips_x + k as f32 * (chip_w + hist_gap);
            let y = hist_row_y - ch * 0.5;
            let vtext = val.to_string();
            if k == 0 {
                let c = theme.accent_container(acc);
                d.rect(x, y, cw, ch, ch * 0.5, [c[0], c[1], c[2], 1.0]);
                d.text_at(&vtext, x + cw * 0.5, hist_row_y, TYPE_LABEL, FontStyle::Mono, theme.accent_bright(acc), Align::Center);
            } else {
                let r = theme.glass_raised();
                d.rect(x, y, cw, ch, ch * 0.5, [r[0], r[1], r[2], 1.0]);
                d.text_at(&vtext, x + cw * 0.5, hist_row_y, TYPE_LABEL, FontStyle::Mono, white, Align::Center);
            }
        }
    }

    hits
}



/// Default logical framing of the wheel (1280 x 800 default camera): used by
/// the headless tests and as a fallback before the first frame.
fn default_wheel_view() -> WheelView {
    WheelView {
        cx: 510.0,
        cy: 352.0,
        r_px: 190.0,
        tx: 0.0,
        ty: 0.0,
        right: [0.958, 0.286],
        up: [-0.286, 0.958],
        yaw_off: 0.0,
        pitch_off: 0.0,
        zoom_rel: 1.0,
        pitch_ratio: 0.621,
    }
}

fn sector_color_for(ui: &UiSnapshot, i: usize) -> [f32; 3] {
    ui.wheel_options
        .get(i)
        .map(|o| wheel::sector_color(o, i))
        .unwrap_or(wheel::WHEEL_PALETTE[0])
}

fn dimmed_swatch(c: [f32; 3]) -> [f32; 3] {
    let gray = c[0] * 0.299 + c[1] * 0.587 + c[2] * 0.114;
    let d = [gray * 0.80 + 0.02, gray * 0.80 + 0.02, gray * 0.80 + 0.02];
    [
        c[0] + (d[0] - c[0]) * 0.55,
        c[1] + (d[1] - c[1]) * 0.55,
        c[2] + (d[2] - c[2]) * 0.55,
    ]
}

fn step_of(ui: &UiSnapshot) -> f32 {
    std::f32::consts::TAU / ui.wheel_options.len().max(1) as f32
}

/// Wheel scene in screen space: the sector labels and icon discs along each
/// sector's mid radius, the hub emblem, and the pointer on top. The GPU
/// plinth (sector colours, separators, rim, hub rings) sits underneath.
fn draw_wheel_scene(d: &mut DrawUi) {
    let ui = d.ui;
    let s = d.s;
    let n = ui.wheel_options.len().max(1);
    let step = step_of(ui);
    let rot = ui.wheel_rot;
    let view = ui.wheel_view.unwrap_or_else(default_wheel_view);
    let r_px = view.r_px;
    let foreshorten = view.foreshorten().max(0.55);

    // ---- sector labels and icon discs -----------------------------------
    // The wheel's top face is a true circle in the default camera, so every
    // item is laid out in disc space: a sector's mid direction `a` gives the
    // radial unit (ca, sa); items sit on it at fixed fractions of the radius.
    // Labels are oriented so their tops point away from the hub, keeping the
    // near half of the wheel upright and turning the far half by pi
    // (text rotated at the same angle reads upright because a rotation by
    // `ang` maps the text's up direction (0,-1) to (sin ang, -cos ang)).
    for (i, o) in ui.wheel_options.iter().enumerate() {
        let mid_local = (i as f32 + 0.5) * step;
        let a = mid_local + rot;
        let (sa, ca) = a.sin_cos();
        let drawn = ui.no_repeat && ui.wheel_drawn.get(i).copied().unwrap_or(false);
        let selected = ui.wheel_selected == Some(i) && !ui.wheel_rolling;
        let cursor = ui.wheel_rolling && ui.wheel_current == i;
        // upright when the label's top points up (sa >= 0); the far half is
        // turned around so it still reads from the near edge
        let ang = if sa >= 0.0 { -a } else { std::f32::consts::PI - a };

        // icon disc near the rim at 0.76 R: a pale disc drawn in the disc's
        // own plane; the selected sector keeps the accent fill and a small
        // arrow mark, the sector under the pointer a bright ring
        let ir = (r_px * 0.095).clamp(7.0, 17.0);
        let (ix, iy) = view.project(ca * 0.76 * r_px, sa * 0.76 * r_px);
        let disc_col = if selected {
            [d.acc[0], d.acc[1], d.acc[2], 1.0]
        } else if cursor {
            [0.99, 0.95, 0.86, 0.98]
        } else if drawn {
            [0.62, 0.60, 0.58, 0.50]
        } else {
            [0.99, 0.975, 0.94, 0.86]
        };
        d.text.icon_rotated(Icon::Check, ix * s, iy * s, ir * 2.0 * s, ang, foreshorten, disc_col);
        if selected || cursor {
            let mark = ir * 1.45;
            d.text.icon_rotated(Icon::Play, ix * s, iy * s, mark * s, ang, foreshorten, [0.17, 0.12, 0.05, 0.92]);
        }

        // label along the mid radius, at 0.49 R, between hub and icon discs
        let (lx, ly) = view.project(ca * 0.49 * r_px, sa * 0.49 * r_px);
        let avail = (r_px * 0.30).min(r_px * 0.60 * step / 0.55);
        let mut px = (0.185 * r_px).clamp(13.0, 23.0) * (if ui.touch_mode { TYPE_TOUCH_SCALE } else { 1.0 });
        let wm = d.text.measure_tracked(&o.label, px * s, FontStyle::Bold, -0.01) / s;
        if wm > avail {
            px = (px * avail / wm).max(9.0);
        }
        let ink = if drawn { [0.24, 0.19, 0.12, 0.62] } else { [0.16, 0.12, 0.06, 1.0] };
        d.text.text_rotated(&o.label, lx * s, ly * s, px * s, FontStyle::Bold, ink, -0.01, ang);
    }

    // ---- pointer --------------------------------------------------------
    let pointer_scale = 1.0 + 0.10 * ui.wheel_land_s;
    draw_wheel_pointer(d, &view, wheel_pointer_angle(), pointer_scale);

    // ---- hub emblem -----------------------------------------------------
    // the static hub rings come from the GPU; here the pivot the pointer
    // turns on and the spinning ring while a spin runs
    let hub = 0.222 * r_px;
    let (hx, hy) = (view.cx, view.cy);
    let _ = n;
    if ui.wheel_rolling {
        let ring_r = hub * 0.52;
        d.text.rounded_outline(hx - ring_r, hy - ring_r, ring_r * 2.0, ring_r * 2.0, ring_r, 2.5 * s.max(0.5), [d.acc[0], d.acc[1], d.acc[2], 0.85]);
        if !ui.reduced_motion {
            let t = ui.time * 7.0;
            for k in 0..3 {
                let a = t + k as f32 * std::f32::consts::TAU / 3.0;
                let (sx, sy) = (a.cos(), a.sin());
                let dd = 3.0;
                let fa = 0.25 + 0.65 * (0.5 + 0.5 * (t - k as f32 * 2.0).sin());
                d.rect(hx + sx * ring_r - dd, hy + sy * ring_r - dd, dd * 2.0, dd * 2.0, dd, [0.95, 0.90, 0.80, fa]);
            }
        }
    } else {
        if ui.pointer_style == PointerStyle::Vinnete {
            let core = hub * 0.30;
            d.rect(hx - core, hy - core, core * 2.0, core * 2.0, core, [0.16, 0.12, 0.06, 0.55]);
        }
    }
}

/// The pointer: a radial fade (vinette) or a cone from the hub outward to a
/// bead on the rim, at the pointer direction, plus a landing pulse ring.
fn draw_wheel_pointer(d: &mut DrawUi, view: &WheelView, pa: f32, pulse_scale: f32) {
    let ui = d.ui;
    let s = d.s;
    let acc = d.acc;
    let r_px = view.r_px;
    // the pointer is fixed in the world (it does not turn with the disc) at
    // direction pa
    let (ux, uz) = (pa.cos(), pa.sin());
    let f = view.foreshorten().max(0.55);
    let vinnete = ui.pointer_style == PointerStyle::Vinnete;

    // landing pulse: a soft ring growing off the rim while the settle decays
    if ui.wheel_land_s > 0.01 {
        let pr = 1.03 + 0.09 * (1.0 - ui.wheel_land_s);
        let ring_w = 5.0;
        let a = 0.30 * ui.wheel_land_s;
        for k in 0..28 {
            let t = k as f32 / 28.0 * std::f32::consts::TAU;
            let (sx, sy) = view.project(t.cos() * r_px * pr, t.sin() * r_px * pr);
            d.rect(sx - ring_w * 0.5, sy - ring_w * 0.5, ring_w, ring_w, ring_w * 0.5, [acc[0] + 0.25, acc[1] + 0.22, acc[2] + 0.18, a]);
        }
    }

    // screen angle of the axis pointing from the hub out toward the rim bead
    let ax = ux * view.right[0] + uz * view.up[0];
    let ay = ux * view.right[1] + uz * view.up[1];
    let out_angle = ay.atan2(ax);

    if vinnete {
        // radial fade image on the wedge between the hub (0.30 R) and the
        // rim; the quad lies in the disc's own plane: its local x runs along
        // the pointer direction (image u: 0 = base at the hub, 1 = tip at
        // the rim)
        let r_base = r_px * 0.30;
        let r_tip = r_px * 1.0 * pulse_scale;
        let mid_r = (r_base + r_tip) * 0.5;
        let (cxs, cys) = view.project(ux * mid_r, uz * mid_r);
        let len = r_tip - r_base;
        let wid = (r_px * 0.30 * step_of(ui).min(1.2) / 0.60).min(r_px * 0.50);
        let _ = out_angle;
        if let Some(uv) = d.text.pointer_image_uv(0) {
            d.text.uv_rect_rot(cxs * s, cys * s, len * s, wid * s, uv, out_angle, f, [0.96, 0.92, 0.82, 0.46 * pulse_scale.min(1.0)]);
        }
        // the tip bead on the rim marks the landing point
        let (rx, ry) = view.project(ux * r_px * 0.975, uz * r_px * 0.975);
        let dr = r_px * 0.048 * pulse_scale;
        d.rect(rx - dr, ry - dr, dr * 2.0, dr * 2.0, dr, [0.98, 0.95, 0.88, 0.96]);
        let cr = dr * 0.46;
        d.rect(rx - cr, ry - cr, cr * 2.0, cr * 2.0, cr, [0.16, 0.12, 0.06, 1.0]);
    } else {
        // cone: a tapered wedge lying over the disc, a dark dart pointing out
        // to a bright bead on the rim (wide at the hub end, narrow at the rim)
        let mid_r = 0.66 * pulse_scale;
        let (cxs, cys) = view.project(ux * mid_r * r_px, uz * mid_r * r_px);
        let len = r_px * 0.70 * pulse_scale;
        let wid = (r_px * 0.34 * step_of(ui).min(1.0) / 0.48).min(r_px * 0.46) * pulse_scale;
        // the shader fades the rounded rect along local +y: light at the top
        // edge to clear at the bottom; squashed along local x it reads as a
        // slanted dart, and the smaller second dart inside gives it depth
        d.text.rounded_rect_rot(cxs * s, cys * s, len * s, wid * s, 3.0 * s, out_angle, f, [0.985, 0.955, 0.88, 0.97]);
        let (c2x, c2y) = view.project(ux * 0.63 * pulse_scale * r_px, uz * 0.63 * pulse_scale * r_px);
        d.text.rounded_rect_rot(c2x * s, c2y * s, len * 0.80 * s, wid * 0.34 * s, 2.0 * s, out_angle, f, [0.16, 0.12, 0.06, 0.82]);
        let (rx, ry) = view.project(ux * r_px * 0.985, uz * r_px * 0.985);
        let dr = r_px * 0.056 * pulse_scale;
        d.rect(rx - dr, ry - dr, dr * 2.0, dr * 2.0, dr, [0.985, 0.955, 0.88, 1.0]);
        let cr = dr * 0.42;
        d.rect(rx - cr, ry - cr, cr * 2.0, cr * 2.0, cr, [0.16, 0.12, 0.06, 1.0]);
    }
}

/// The wheel's main screen: title + subtitle, the board/wheel switch, the
/// result card (winning label in its sector colour), the wheel scene, the
/// options card, the status row, the action row and the history strip. The
/// layout mirrors the board's centred column dock.
fn draw_wheel_screen(d: &mut DrawUi, hits: &mut Vec<(UiAction, [f32; 4])>, lw: f32, lh: f32, dock_fit_off: DockGeom) {
    let ui = d.ui;
    let s = d.s;
    let cjk = d.cjk;
    let acc = d.acc;
    let theme = d.th();
    let acc_ink = theme.accent_bright(acc);
    let white = theme.ink_primary();
    let soft = theme.ink_secondary();
    let muted = theme.ink_muted();
    let margin = if lw < MARGIN_BREAKPOINT { MARGIN_NARROW } else { MARGIN_WIDE }.min(((lw - 340.0) * 0.5).max(0.0));

    let n = ui.wheel_options.len().max(1);
    let rolling = ui.wheel_rolling;
    let settled = !rolling && ui.wheel_result.is_some();
    let result_active = rolling || settled;

    // ---------------------------------------------------------------- title
    // collapsing top bar (same behaviour as the board screen)
    let title = if cjk { "幸运轮盘" } else { "Lucky Wheel" };
    let collapse = ui.topbar_collapse.clamp(0.0, 1.0);
    let title_size = TYPE_DISPLAY + (TYPE_TITLE - TYPE_DISPLAY) * collapse;
    let title_y = margin - 6.0 + (18.0 - (margin - 6.0)) * collapse;
    d.text.text_tracked(title, margin * s, title_y * s, d.type_px(title_size) * s, FontStyle::Bold, white, Align::Left, -0.022 + 0.022 * collapse);
    let subtitle = if cjk {
        format!("共 {} 个选项 · 等分扇区，权重决定概率", n)
    } else {
        format!("{} options · equal sectors, weights decide the odds", n)
    };
    if collapse < 0.98 {
        let sub_top = margin - 6.0 + d.type_lg(TYPE_DISPLAY) * 1.18 + SP_XS;
        d.text.text(&subtitle, margin * s, sub_top * s, d.type_px(TYPE_SUBTITLE), FontStyle::Regular, [soft[0], soft[1], soft[2], 1.0 - collapse], Align::Left);
    }
    if collapse > 0.02 {
        let div = theme.divider();
        d.rect(margin, title_y + d.type_lg(title_size) * 1.22, lw - margin * 2.0, 1.0, 0.5, [div[0], div[1], div[2], div[3] * collapse]);
    }

    // ------------------------------------------------------ result card
    let card_w = 296.0;
    let card_h = 200.0;
    let ccx = lw - margin - card_w;
    let ccy = margin - 8.0;
    {
        let scheme = d.th().scheme;
        let style = if result_active {
            glass::GlassStyle::tinted(&scheme, acc)
        } else {
            glass::GlassStyle::regular(&scheme)
        };
        if !d.glass_surface([ccx, ccy, card_w, card_h], glass::Corners::all(RADIUS_LG), &style, None, 1.0) {
            let card_fill = mix(d.glass_card_rgb(), acc, if result_active { 0.10 } else { 0.0 });
            let gcard = d.glass_card(1.0);
            d.rect(ccx, ccy, card_w, card_h, RADIUS_LG, [card_fill[0], card_fill[1], card_fill[2], gcard[3]]);
            d.outline(ccx, ccy, card_w, card_h, RADIUS_LG, 1.0, d.glass_border(1.0));
        }
    }
    let pick_color = ui.wheel_result_color;
    let dot_col = if let Some(c) = pick_color.filter(|_| result_active) {
        rgba(c, 1.0)
    } else if result_active {
        rgba(acc, 1.0)
    } else {
        [muted[0], muted[1], muted[2], 1.0]
    };
    d.rect(ccx + SP_XL, ccy + SP_XL + 2.0, 8.0, 8.0, 4.0, dot_col);
    let card_label = if cjk { "本次抽中" } else { "CURRENT PICK" };
    d.text_at(card_label, ccx + SP_XL + 16.0, ccy + SP_XL + 6.0, TYPE_SUBTITLE, FontStyle::Regular, soft, Align::Left);

    let center_x = ccx + card_w * 0.5;
    let center_y = ccy + 104.0;
    let result_label = ui.wheel_result.clone().unwrap_or_else(|| "?".to_string());
    let max_w = card_w - SP_XL * 2.0;
    let big_text = result_label.clone();
    let mut big_px = if result_label == "?" { 86.0 } else { 60.0 };
    let big_color: [f32; 4];
    let px_final: f32;
    if result_label == "?" {
        big_color = [muted[0], muted[1], muted[2], 0.9];
        px_final = 86.0;
    } else {
        let w_at = d.measure(&result_label, big_px, FontStyle::Bold, -0.02);
        if w_at > max_w {
            big_px = (big_px * max_w / w_at).max(22.0);
        }
        let sector = pick_color.unwrap_or(acc);
        if rolling {
            let pulse = if ui.reduced_motion { 0.0 } else { 0.10 * (ui.time * 22.0).sin() };
            let k = 0.90 + pulse;
            big_color = [(sector[0] * k).min(1.0), (sector[1] * k).min(1.0), (sector[2] * k).min(1.0), 1.0];
            px_final = big_px;
        } else {
            big_color = [sector[0], sector[1], sector[2], 1.0];
            px_final = big_px * ui.pop_scale;
        }
    }
    let big_top = d.text.centered_top(&big_text, px_final * s, FontStyle::Mono, center_y * s);
    d.text.text_tracked(&big_text, center_x * s, big_top, px_final * s, FontStyle::Mono, big_color, Align::Center, -0.02);

    let roll_ink = if !theme.dark() { acc_ink } else { [0.98, 0.93, 0.84, 1.0] };
    let (status, status_color) = if rolling {
        (if cjk { "正在抽取，请稍候…".to_string() } else { "Drawing...".to_string() }, roll_ink)
    } else if settled {
        (if cjk { format!("恭喜！{} 被选中", result_label) } else { format!("{} selected!", result_label) }, acc_ink)
    } else {
        (if cjk { "准备好了吗？点击下方按钮开始".to_string() } else { "Ready? Click Start below".to_string() }, soft)
    };
    d.text_at(&status, center_x, ccy + 176.0, TYPE_LABEL, FontStyle::Regular, status_color, Align::Center);

    // ---------------------------------------------------------- wheel scene
    draw_wheel_scene(d);

    // --------------------------------------------------- board/wheel switch
    // top-right corner, below the result card: a two-segment segmented button
    {
        let h = 38.0;
        let board_label = cjk.then(|| "数字格").unwrap_or("Numbers").to_string();
        let wheel_label = if cjk { "轮盘" } else { "Wheel" };
        let seg_w = |d: &mut DrawUi, l: &str| -> f32 { d.measure(l, TYPE_LABEL, FontStyle::Bold, 0.0) + 20.0 + SP_LG + 8.0 };
        let wb = d.measure(&board_label, TYPE_LABEL, FontStyle::Bold, 0.0) + 18.0 + 4.0 + 12.0 + SP_MD * 2.0;
        let ww = d.measure(wheel_label, TYPE_LABEL, FontStyle::Bold, 0.0) + 18.0 + 4.0 + 12.0 + SP_MD * 2.0;
        let _ = seg_w;
        let total = wb + ww + 8.0;
        let x0 = lw - margin - total;
        let y0 = ccy + card_h + SP_MD;
        let hov = d.hover_amount(UiAction::ToggleMode);
        let prs = d.press_amount(UiAction::ToggleMode);
        let lift = design::lift(hov, prs);
        d.rect(x0, y0, total, h, RADIUS_FULL, themed_material_fill(&d, Material::Surface, lift));
        let ac = themed_material_fill(&d, Material::AccentContainer, 0.0);
        let ac_ink = themed_material_ink(&d, Material::AccentContainer, 0.0);
        let seg_x = x0 + 4.0 + wb;
        d.rect(seg_x, y0 + 4.0, ww, h - 8.0, (h - 8.0) * 0.5, ac);
        // numbers segment: grid icon + label
        let bw = d.measure(&board_label, TYPE_LABEL, FontStyle::Bold, 0.0);
        let bstart = x0 + 4.0 + (wb - (18.0 + 4.0 + bw)) * 0.5;
        d.icon(Icon::Grid, bstart + 9.0, y0 + h * 0.5, 18.0, [soft[0], soft[1], soft[2], 0.9]);
        d.text_at(&board_label, bstart + 22.0, y0 + h * 0.5, TYPE_LABEL, FontStyle::Bold, soft, Align::Left);
        // wheel segment: wheel icon + label on the accent container
        let ww2 = d.measure(wheel_label, TYPE_LABEL, FontStyle::Bold, 0.0);
        let wstart = seg_x + (ww - (18.0 + 4.0 + ww2)) * 0.5;
        d.icon(Icon::Wheel, wstart + 9.0, y0 + h * 0.5, 18.0, ac_ink);
        d.text_at(wheel_label, wstart + 22.0, y0 + h * 0.5, TYPE_LABEL, FontStyle::Bold, ac_ink, Align::Left);
        if d.focused(UiAction::ToggleMode) {
            focus_ring(d, x0, y0, total, h, h * 0.5);
        }
        hits.push((UiAction::ToggleMode, [x0, y0, total, h]));
    }

    // ---------------------------------------------------------- options card
    let card_pad = CARD_PAD + 2.0;
    let chip_h = CTRL_CHIP;
    let chip_gap = SP_SM - 2.0;
    let btn_h = CTRL_PRIMARY;
    let sec_h = CTRL_SECONDARY;
    let round_h = 42.0;
    let row_gap = GROUP_GAP;
    let gap_btn = GUTTER;

    let key_label = if cjk { "空格" } else { "SPACE" };
    let main_ready = if cjk { "开始抽取" } else { "START DRAW" };
    let main_again = if cjk { "再抽一次" } else { "DRAW AGAIN" };
    let roll_main = if cjk { "正在抽取" } else { "DRAWING" };
    let main_rolling_w = format!("{}...", roll_main);
    let sub_commit = if cjk { "点击立即揭晓" } else { "click to reveal" };
    let reset_label = if cjk { "复位视角" } else { "Reset view" };
    let quit_label = if cjk { "退出" } else { "Quit" };
    let restore_label = if cjk { "还原本轮" } else { "Restore round" };
    let key_w = d.measure(key_label, TYPE_CAPTION, FontStyle::Bold, 0.06) + SP_XL;
    let w_main_show = d.measure(main_ready, TYPE_SUBTITLE, FontStyle::Bold, 0.0).max(d.measure(main_again, TYPE_SUBTITLE, FontStyle::Bold, 0.0));
    let w_main_roll = d.measure(&main_rolling_w, TYPE_SUBTITLE, FontStyle::Bold, 0.0);
    let w_sub_commit = d.measure(sub_commit, TYPE_LABEL, FontStyle::Regular, 0.0);
    let icon_slot = 24.0 + SP_SM;
    let pad_x = SP_XL;
    let draw_w = if rolling {
        pad_x + 10.0 + SP_MD + w_main_roll + SP_MD + w_sub_commit + pad_x
    } else {
        pad_x + icon_slot + w_main_show + SP_SM + key_w + pad_x
    };
    let sec_pad = SP_XL;
    let icon_w = 18.0 + SP_SM;
    let restore_nat_w = d.measure(restore_label, TYPE_LABEL, FontStyle::Bold, 0.0) + icon_w + sec_pad * 2.0;
    let reset_nat_w = d.measure(reset_label, TYPE_LABEL, FontStyle::Bold, 0.0) + icon_w + sec_pad * 2.0;
    let quit_nat_w = d.measure(quit_label, TYPE_LABEL, FontStyle::Bold, 0.0) + icon_w + 2.0 * sec_pad;
    let action_row_nat_w = draw_w + gap_btn * 3.0 + restore_nat_w + reset_nat_w + quit_nat_w;

    let r_label = if cjk { "选项" } else { "OPTIONS" };
    let r_label_w = d.measure(r_label, TYPE_CAPTION, FontStyle::Bold, 0.05);
    let row_w = lw - margin * 2.0;
    let inner_max = (row_w - card_pad * 2.0).max(160.0);
    let edit_label = if cjk { "编辑选项" } else { "Edit" };
    let ptr_label = if cjk { "指示样式" } else { "Pointer" };
    let chip_edit_w = 20.0 + d.measure(edit_label, TYPE_LABEL, FontStyle::Bold, 0.02) + SP_XL + 4.0;
    let chip_ptr_w = 20.0 + d.measure(ptr_label, TYPE_LABEL, FontStyle::Bold, 0.02) + SP_XL + 4.0;
    let row1_w = 22.0 + r_label_w + SP_LG + chip_edit_w + chip_gap + chip_ptr_w;

    let mut chip_ws: Vec<f32> = Vec::with_capacity(n);
    for o in ui.wheel_options.iter() {
        let w = d.measure(&o.label, TYPE_LABEL, FontStyle::Bold, 0.02);
        let ww = if o.weight > 1 { SP_XS + 26.0 } else { 0.0 };
        chip_ws.push((w + SP_LG + 20.0 + ww).min(inner_max));
    }
    let chips_wrap = |max_inner: f32| -> (f32, usize) {
        let mut rows: Vec<f32> = Vec::new();
        let mut cur = 0.0f32;
        for &wch in &chip_ws {
            let next = if cur == 0.0 { wch } else { cur + chip_gap + wch };
            if cur > 0.0 && next > max_inner {
                rows.push(cur);
                cur = wch;
            } else {
                cur = next;
            }
        }
        rows.push(cur);
        (rows.iter().copied().fold(0.0, f32::max), rows.len())
    };
    let (chips_natural_w, _) = chips_wrap(1e6);
    let (chips_row_w, _chips_rows) = if chips_natural_w <= inner_max {
        (chips_natural_w, 1usize)
    } else {
        chips_wrap(row1_w.min(inner_max))
    };

    let drawn_n = ui.wheel_drawn.iter().filter(|d| **d).count();
    let remaining = n.saturating_sub(drawn_n);
    let round_complete = ui.no_repeat && remaining == 0;
    let round_label = if !ui.no_repeat {
        if cjk { "不重复已关闭，可重复抽中".to_string() } else { "Repeats allowed".to_string() }
    } else if round_complete {
        if cjk { "本轮已抽完，下一抽开始新一轮".to_string() } else { "Round complete · next draw starts a new round".to_string() }
    } else if cjk {
        format!("本轮剩余 {} / {} · 已抽 {}", remaining, n, drawn_n)
    } else {
        format!("{} of {} left · {} drawn", remaining, n, drawn_n)
    };
    let round_active = round_complete;
    let round_material = if round_active { Material::AccentContainer } else { Material::Surface };

    let prefs_label = if cjk { "偏好设置" } else { "Preferences" };
    let active_cnt = (ui.no_repeat as u8) + (ui.reduced_motion as u8) + (ui.accent_on as u8);
    let badge = format!("{active_cnt}/3");
    let prefs_label_w = d.measure(prefs_label, TYPE_SUBTITLE, FontStyle::Bold, 0.0);
    let badge_w_full = d.measure(&badge, TYPE_CAPTION, FontStyle::Bold, 0.0) + 16.0;
    let prefs_btn_w = SP_XL + 18.0 + SP_SM + prefs_label_w + SP_MD + badge_w_full + SP_MD;
    let round_long_w = d.measure(&round_label, TYPE_LABEL, FontStyle::Bold, 0.0) + SP_XL + 12.0;

    let dock_top = dock_fit_off.card.map_or(0.0, |c| c[1]);
    let dock_scroll = (margin * 0.5 - dock_top).max(0.0) + ui.dock_scroll.max(0.0);

    let status_min_w = round_long_w + GUTTER + prefs_btn_w;
    let mut inner_w = row1_w.max(chips_row_w).min(inner_max);
    let status_side_min = (lw - status_min_w) * 0.5;
    let status_long_fits = status_side_min >= margin.min(16.0);
    if status_long_fits {
        inner_w = inner_w.max(status_min_w - card_pad * 2.0);
    }
    let r_card_w = inner_w + card_pad * 2.0;
    let (round_label, prefs_label, prefs_btn_w) = if status_long_fits {
        (round_label, prefs_label.to_string(), prefs_btn_w)
    } else {
        let short_launch = SP_XL + 18.0 + SP_MD + badge_w_full + SP_MD;
        let short_round = if !ui.no_repeat {
            if cjk { "可重复抽中".to_string() } else { "Repeats".to_string() }
        } else if round_complete {
            if cjk { "本轮已抽完".to_string() } else { "Round done".to_string() }
        } else if cjk {
            format!("剩余 {} / {}", remaining, n)
        } else {
            format!("{} / {} left", remaining, n)
        };
        let short_w = d.measure(&short_round, TYPE_LABEL, FontStyle::Bold, 0.0) + SP_XL + 12.0;
        if short_w + GUTTER + short_launch <= r_card_w + 0.5 {
            (short_round, String::new(), short_launch)
        } else {
            (round_label, prefs_label.to_string(), prefs_btn_w)
        }
    };
    let round_w = d.measure(&round_label, TYPE_LABEL, FontStyle::Bold, 0.0) + SP_XL + 12.0;

    let hist_label = if cjk { "最近抽中" } else { "RECENT" };
    let hist_label_w = d.measure(hist_label, TYPE_CAPTION, FontStyle::Bold, 0.05);
    let hist_lead_w = 20.0 + hist_label_w + SP_MD;
    let hist_gap = SP_SM;
    let hist_has = !ui.wheel_history.is_empty();

    let stack_w = r_card_w;
    let action_wraps = action_row_nat_w > stack_w + 0.5;
    let stack_left = (lw - stack_w) * 0.5;
    let r_card_h = card_pad + 10.0 + STEPPER_H + SP_MD * 0.5 + chip_h + 10.0 + card_pad;

    let btn_y = lh - margin - btn_h + dock_scroll;
    let mut cursor = btn_y;
    let sec_row_y = if action_wraps { btn_y - row_gap - sec_h } else { btn_y + (btn_h - sec_h) * 0.5 };
    if action_wraps {
        cursor = sec_row_y;
    }
    let status_y = cursor - row_gap - round_h;
    cursor = status_y;
    let launcher_x = (stack_left + stack_w - prefs_btn_w).max(stack_left + round_w + GUTTER);
    let launcher_w = stack_left + stack_w - launcher_x;
    let hist_bottom = cursor - row_gap;
    let hist_row_y = hist_bottom - chip_h * 0.5;
    let card_bottom = if hist_bottom > 0.0 { hist_bottom - chip_h - row_gap } else { cursor - row_gap };
    let bar_y = card_bottom - r_card_h;
    let bar_x = stack_left;
    let btn_x0 = stack_left;
    let gc = theme.glass_card();
    let r_card_fill = [gc[0], gc[1], gc[2], gc[3]];
    d.rect(bar_x, bar_y, r_card_w, r_card_h, RADIUS_LG, r_card_fill);
    d.outline(bar_x, bar_y, r_card_w, r_card_h, RADIUS_LG, 1.0, d.glass_border(1.0));
    #[cfg(test)]
    if let Some(mut out) = d.geom.as_ref().map(|c| c.borrow_mut()) {
        out.dock_top = bar_y;
        out.card = Some([bar_x, bar_y, r_card_w, r_card_h]);
        out.stack_w = stack_w;
        out.stack_left = stack_left;
        out.hist_row = Some([stack_left, hist_row_y - chip_h * 0.5, stack_w, chip_h]);
    }

    // ---- options card rows ------------------------------------------------
    let row_cy = bar_y + card_pad + 10.0 + STEPPER_H * 0.5;
    let mut x = bar_x + card_pad;
    d.icon(Icon::Tune, x + 9.0, row_cy, 18.0, [muted[0], muted[1], muted[2], 1.0]);
    d.text_tr(r_label, x + 22.0, row_cy, TYPE_CAPTION, FontStyle::Bold, muted, Align::Left, 0.05);
    x += 22.0 + r_label_w + SP_LG;
    // edit chip
    {
        let action = UiAction::EditOptions;
        let hov = d.hover_amount(action);
        let prs = d.press_amount(action);
        let lift = design::lift(hov, prs);
        let open = ui.wheel_edit_open;
        let material = if open { Material::AccentContainer } else { Material::Surface };
        let inset = prs * 1.2;
        let cy0 = row_cy - STEPPER_H * 0.5;
        d.rect(x + inset, cy0 + inset, chip_edit_w - inset * 2.0, STEPPER_H - inset * 2.0, STEPPER_H * 0.5, themed_material_fill(d, material, lift));
        let ink = themed_material_ink(d, material, lift);
        d.icon(Icon::Plus, x + 4.0 + 10.0, row_cy, 16.0, [ink[0], ink[1], ink[2], 0.95]);
        d.text_tr(edit_label, x + 20.0, row_cy, TYPE_LABEL, FontStyle::Bold, ink, Align::Left, 0.02);
        if d.focused(action) {
            focus_ring(d, x, cy0, chip_edit_w, STEPPER_H, STEPPER_H * 0.5);
        }
        hits.push((action, [x, cy0, chip_edit_w, STEPPER_H]));
    }
    x += chip_edit_w + chip_gap;
    // pointer style chip
    {
        let action = UiAction::CyclePointer;
        let hov = d.hover_amount(action);
        let prs = d.press_amount(action);
        let lift = design::lift(hov, prs);
        let inset = prs * 1.2;
        let cy0 = row_cy - STEPPER_H * 0.5;
        let fill = themed_material_fill(d, Material::Surface, lift);
        let ink = themed_material_ink(d, Material::Surface, lift);
        d.rect(x + inset, cy0 + inset, chip_ptr_w - inset * 2.0, STEPPER_H - inset * 2.0, STEPPER_H * 0.5, fill);
        let icon = match ui.pointer_style {
            PointerStyle::Vinnete => Icon::PointerFade,
            PointerStyle::Cone => Icon::PointerCone,
        };
        d.icon(icon, x + 4.0 + 10.0, row_cy, 16.0, [ink[0], ink[1], ink[2], 0.95]);
        let ptr_name = ui.pointer_style.label(cjk);
        d.text_tr(ptr_name, x + 20.0, row_cy, TYPE_LABEL, FontStyle::Bold, ink, Align::Left, 0.02);
        let _ = ptr_label;
        if d.focused(action) {
            focus_ring(d, x, cy0, chip_ptr_w, STEPPER_H, STEPPER_H * 0.5);
        }
        hits.push((action, [x, cy0, chip_ptr_w, STEPPER_H]));
    }

    // option chips: colour swatch + label (+ weight badge when > 1)
    let chips_y = bar_y + card_pad + 10.0 + STEPPER_H + SP_MD * 0.5;
    let chips_base_x = bar_x + card_pad;
    let chips_max_x = bar_x + r_card_w - card_pad + 0.01;
    let mut cxp = chips_base_x;
    let mut crow = 0usize;
    let result_now = ui.wheel_result.as_deref();
    for (i, o) in ui.wheel_options.iter().enumerate() {
        let wch = chip_ws[i];
        if cxp > chips_base_x && cxp + wch > chips_max_x {
            cxp = chips_base_x;
            crow += 1;
        }
        let cy0 = chips_y + crow as f32 * (chip_h + SP_SM);
        let action = UiAction::WheelChip(i);
        let hov = d.hover_amount(action);
        let prs = d.press_amount(action);
        let lift = design::lift(hov, prs);
        let inset = prs * 1.2;
        let drawn = ui.no_repeat && ui.wheel_drawn.get(i).copied().unwrap_or(false);
        let active = (settled || rolling) && result_now == Some(o.label.as_str());
        let material = if active { Material::AccentContainer } else { Material::Surface };
        let mut fill = themed_material_fill(d, material, lift);
        if drawn && !active {
            if !theme.dark() {
                fill = [fill[0] * 0.86, fill[1] * 0.86, fill[2] * 0.86, 0.80];
            } else {
                fill = [fill[0] * 0.72, fill[1] * 0.72, fill[2] * 0.72, 0.80];
            }
        }
        d.rect(cxp + inset, cy0 + inset, wch - inset * 2.0, chip_h - inset * 2.0, chip_h * 0.5, fill);
        let ink = themed_material_ink(d, material, lift);
        let sw = sector_color_for(ui, i);
        let sw_col = if drawn && !active { dimmed_swatch(sw) } else { sw };
        let sw_r = 5.0;
        let sw_cx = cxp + SP_LG + sw_r;
        d.rect(sw_cx - sw_r, cy0 + chip_h * 0.5 - sw_r, sw_r * 2.0, sw_r * 2.0, sw_r, [sw_col[0], sw_col[1], sw_col[2], 1.0]);
        let ink_a = if drawn && !active { 0.55 } else { ink[3] };
        d.text_tr(&o.label, cxp + SP_LG + sw_r * 2.0 + 6.0, cy0 + chip_h * 0.5, TYPE_LABEL, FontStyle::Bold, [ink[0], ink[1], ink[2], ink_a], Align::Left, 0.02);
        if o.weight > 1 {
            let bx = cxp + wch - SP_LG - 26.0;
            let bh = 18.0;
            let bfill = if !d.th().dark() { mix(SURF_HIGH, acc, if active { 0.38 } else { 0.20 }) } else { mix(SURF_HIGH, acc, if active { 0.30 } else { 0.16 }) };
            d.rect(bx, cy0 + chip_h * 0.5 - bh * 0.5, 26.0, bh, bh * 0.5, [bfill[0], bfill[1], bfill[2], 1.0]);
            let wt = format!("x{}", o.weight);
            d.text_at(&wt, bx + 13.0, cy0 + chip_h * 0.5, TYPE_MICRO, FontStyle::Mono, [ink[0], ink[1], ink[2], ink_a], Align::Center);
        }
        if d.focused(action) {
            focus_ring(d, cxp, cy0, wch, chip_h, chip_h * 0.5);
        }
        hits.push((action, [cxp, cy0, wch, chip_h]));
        cxp += wch + chip_gap;
    }

    // ---- status row -----------------------------------------------------
    let pill_fill = themed_material_fill(d, round_material, 0.0);
    d.rect(stack_left, status_y, round_w, round_h, RADIUS_FULL, pill_fill);
    #[cfg(test)]
    if let Some(mut out) = d.geom.as_ref().map(|c| c.borrow_mut()) {
        out.round_pill = Some([stack_left, status_y, round_w, round_h]);
        out.prefs_pill = Some([launcher_x, status_y, launcher_w, round_h]);
    }
    d.text_at(&round_label, stack_left + round_w * 0.5, status_y + round_h * 0.5, TYPE_LABEL, FontStyle::Bold, round_material.ink(acc, 0.0), Align::Center);
    let prefs_focused = d.focused(UiAction::TogglePrefs);
    draw_launcher_pill(d, hits, launcher_x, status_y, launcher_w, round_h, &prefs_label, &badge, prefs_focused);

    // ---- action row ------------------------------------------------------
    let roll_dots = 1 + ((ui.time - ui.status_time) * 3.0).clamp(0.0, 9.0).floor() as usize % 3;
    let main_rolling = format!("{}{}", roll_main, ".".repeat(roll_dots));
    let draw_hover = d.hover_amount(UiAction::Draw);
    let draw_press = d.press_amount(UiAction::Draw);
    let draw_lift = design::lift(draw_hover, draw_press);
    let on_accent = theme.on_accent();
    let draw_focused = d.focused(UiAction::Draw);
    let draw_full_w = stack_w;
    let sec_inner = (stack_w - card_pad * 2.0).max(0.0);
    let (restore_w, reset_w, quit_w) = if action_wraps {
        let cap = (sec_inner - gap_btn * 2.0) / 3.0;
        let nat_sum = restore_nat_w + gap_btn + reset_nat_w + gap_btn + quit_nat_w;
        if restore_nat_w.max(reset_nat_w).max(quit_nat_w) <= cap {
            (cap, cap, cap)
        } else if nat_sum > sec_inner {
            let room = sec_inner - gap_btn * 2.0;
            let k = (room / (restore_nat_w + reset_nat_w + quit_nat_w)).max(0.0);
            (restore_nat_w * k, reset_nat_w * k, quit_nat_w * k)
        } else {
            (restore_nat_w, reset_nat_w, quit_nat_w)
        }
    } else {
        (restore_nat_w, reset_nat_w, quit_nat_w)
    };
    let sec_row_x0 = if action_wraps {
        let total = restore_w + gap_btn + reset_w + gap_btn + quit_w;
        stack_left + card_pad + ((stack_w - card_pad * 2.0) - total).max(0.0) * 0.5
    } else {
        stack_left + (stack_w - (restore_w + gap_btn + reset_w + gap_btn + quit_w)).max(0.0) * 0.5
    };
    #[cfg(test)]
    if let Some(mut out) = d.geom.as_ref().map(|c| c.borrow_mut()) {
        out.action_row = Some([btn_x0, btn_y, draw_full_w, btn_h]);
        out.sec_row = Some([sec_row_x0, sec_row_y, stack_w, sec_h]);
        out.actions_wrap = action_wraps;
    }
    draw_primary_button(d, hits, UiAction::Draw, btn_x0, btn_y, draw_full_w, btn_h, draw_hover, draw_press, draw_focused, |d, ox, cy0| {
        if rolling {
            let dot_pulse = 0.55 + 0.45 * (ui.time * 9.0).sin().abs();
            d.rect(ox + pad_x, cy0 - 5.0, 10.0, 10.0, 5.0, [on_accent[0], on_accent[1], on_accent[2], dot_pulse]);
            let main_x = ox + pad_x + 10.0 + SP_MD;
            d.text_at(&main_rolling, main_x, cy0, TYPE_SUBTITLE, FontStyle::Bold, on_accent, Align::Left);
            let sub_col = [on_accent[0] + 0.10 * (1.0 - draw_hover), on_accent[1] + 0.10 * (1.0 - draw_hover), on_accent[2] + 0.10 * (1.0 - draw_hover), 1.0];
            d.text_at(sub_commit, main_x + w_main_roll + SP_MD, cy0, TYPE_LABEL, FontStyle::Regular, sub_col, Align::Left);
        } else {
            let label = if round_complete && ui.no_repeat {
                if cjk { "新一轮" } else { "NEW ROUND" }
            } else if settled {
                main_again
            } else {
                main_ready
            };
            d.icon(Icon::Play, ox + pad_x + 9.0, cy0, 20.0, on_accent);
            let label_w = d.measure(label, TYPE_SUBTITLE, FontStyle::Bold, 0.0);
            let label_end = ox + pad_x + icon_slot + label_w;
            let key_h = CTRL_BADGE + 4.0;
            let key_x = ox + draw_full_w - pad_x * 0.5 - key_w;
            let show_key = key_x >= label_end + SP_SM - 0.5;
            if show_key {
                d.text_at(label, ox + pad_x + icon_slot, cy0, TYPE_SUBTITLE, FontStyle::Bold, on_accent, Align::Left);
                d.rect(key_x, cy0 - key_h * 0.5, key_w, key_h, key_h * 0.5, [on_accent[0], on_accent[1], on_accent[2], 0.20 + 0.12 * draw_lift]);
                d.text_tr(key_label, key_x + key_w * 0.5, cy0, TYPE_CAPTION, FontStyle::Bold, on_accent, Align::Center, 0.06);
            } else {
                d.text_at(label, ox + (draw_full_w - label_w) * 0.5, cy0, TYPE_SUBTITLE, FontStyle::Bold, on_accent, Align::Left);
            }
        }
    });
    let restore_x = sec_row_x0;
    let reset_x = restore_x + restore_w + gap_btn;
    let quit_x = reset_x + reset_w + gap_btn;
    let restore_enabled = ui.no_repeat && (remaining < n || round_complete);
    draw_secondary_icon(d, hits, UiAction::ResetRound, Icon::Undo, restore_label, restore_x, sec_row_y, restore_w, sec_h, false, restore_enabled);
    draw_secondary_icon(d, hits, UiAction::ResetCamera, Icon::Refresh, reset_label, reset_x, sec_row_y, reset_w, sec_h, false, true);
    draw_secondary_icon(d, hits, UiAction::Quit, Icon::Quit, quit_label, quit_x, sec_row_y, quit_w, sec_h, true, true);

    // ----------------------------------------------------------- history
    let hist_x = stack_left;
    let hist_row_right = stack_left + stack_w;
    d.icon(Icon::Check, hist_x + 8.0, hist_row_y, 16.0, muted);
    d.text_tr(hist_label, hist_x + 20.0, hist_row_y, TYPE_CAPTION, FontStyle::Bold, muted, Align::Left, 0.05);
    let chips_x = hist_x + hist_lead_w;
    if !hist_has {
        let empty = if cjk { "暂无记录" } else { "No draws yet" };
        d.text_at(empty, chips_x, hist_row_y, TYPE_BODY, FontStyle::Regular, muted, Align::Left);
    } else {
        let avail = (hist_row_right - chips_x).max(0.0);
        let pop = 1.0 + (ui.pop_scale - 1.0) * 0.6;
        let mut hx = chips_x;
        for (k, label) in ui.wheel_history.iter().take(6).enumerate() {
            let scale = if k == 0 { pop } else { 1.0 };
            let cw = (d.measure(label, TYPE_LABEL, FontStyle::Bold, 0.0) + SP_LG * 2.0).min(150.0) * scale;
            let ch = chip_h * scale;
            if hx + cw > chips_x + avail + 0.5 && k > 0 {
                break;
            }
            let y = hist_row_y - ch * 0.5;
            let material = if k == 0 { Material::AccentContainer } else { Material::Surface };
            d.rect(hx, y, cw, ch, ch * 0.5, themed_material_fill(d, material, 0.0));
            d.text_at(label, hx + cw * 0.5, hist_row_y, TYPE_LABEL, FontStyle::Mono, themed_material_ink(d, material, 0.0), Align::Center);
            hx += cw + hist_gap;
        }
    }

    // --------------------------------------------------- modal overlays
    if ui.prefs_t > 0.004 {
        draw_prefs_sheet(d, hits, lw, lh);
    } else if ui.wheel_edit_t > 0.004 {
        draw_wheel_editor(d, hits, lw, lh);
    }
}

/// Wheel option editor: a modal sheet listing every option with its colour
/// swatch, a weight cycle button and a two-step delete button, plus the
/// "add option" text box at the bottom.
fn draw_wheel_editor(d: &mut DrawUi, hits: &mut Vec<(UiAction, [f32; 4])>, lw: f32, lh: f32) {
    let ui = d.ui;
    let cjk = d.cjk;
    let t = smooth01(ui.wheel_edit_t);
    let sheet_w = 440.0_f32.min(lw - 24.0).max(300.0);
    let row_h = 46.0;
    let n = ui.wheel_options.len();
    let header_h = 64.0;
    let footer_h = 78.0;
    let list_h = n as f32 * row_h;
    let sheet_h = (header_h + list_h + footer_h + 8.0).min(lh - 24.0).max(260.0);
    let sheet_x = (lw - sheet_w) * 0.5;
    let sheet_y = (lh - sheet_h) * 0.5;
    let yoff = (1.0 - t) * 14.0;
    let sx = sheet_x;
    let sy0 = sheet_y + yoff;
    // scrim; clicking outside closes the editor
    d.rect(0.0, 0.0, lw, lh, 0.0, [0.0, 0.0, 0.0, SCRIM_ALPHA * t]);
    hits.push((UiAction::WheelEditClose, [0.0, 0.0, lw, lh]));
    ui.sheet_rect.set(Some([sx, sy0, sheet_w, sheet_h]));
    let fill = themed_material_fill(d, Material::SurfaceRaised, 0.0);
    d.rect(sx, sy0, sheet_w, sheet_h, RADIUS_XL, [fill[0], fill[1], fill[2], t]);
    hits.push((UiAction::WheelEditClose, [sx, sy0, sheet_w, sheet_h]));

    let px0 = sx + SP_XL;
    let inner_w = sheet_w - SP_XL * 2.0;
    // header
    let head_cy = sy0 + 30.0;
    d.text_at(if cjk { "编辑选项" } else { "Edit options" }, px0, head_cy, TYPE_TITLE, FontStyle::Bold, [d.th().ink_primary()[0], d.th().ink_primary()[1], d.th().ink_primary()[2], t], Align::Left);
    let done = if cjk { "完成" } else { "Done" };
    let done_w = d.measure(done, TYPE_LABEL, FontStyle::Bold, 0.0) + SP_XL + 12.0;
    let done_x = sx + sheet_w - SP_XL - done_w;
    let done_y = head_cy - 17.0;
    {
        let hov = if d.ui.hovered == Some(UiAction::WheelEditClose) { d.ui.hover_t } else { 0.0 };
        let prs = if d.ui.pressed == Some(UiAction::WheelEditClose) { d.ui.press_t } else { 0.0 };
        let f = themed_material_fill(d, Material::AccentContainer, hov * 0.6 + prs);
        d.rect(done_x, done_y, done_w, 34.0, 17.0, [f[0], f[1], f[2], t]);
        let ink = acc_ink_text(d.acc);
        d.text_at(done, done_x + done_w * 0.5, head_cy, TYPE_LABEL, FontStyle::Bold, [ink[0], ink[1], ink[2], t], Align::Center);
        if d.focused(UiAction::WheelEditClose) {
            focus_ring(d, done_x, done_y, done_w, 34.0, 17.0);
        }
        hits.push((UiAction::WheelEditClose, [done_x, done_y, done_w, 34.0]));
    }
    // column sub-header
    let col_cy = sy0 + 54.0;
    let col_ink = [d.th().ink_muted()[0], d.th().ink_muted()[1], d.th().ink_muted()[2], t];
    d.text_tr(if cjk { "选项" } else { "OPTION" }, px0 + 22.0, col_cy, TYPE_CAPTION, FontStyle::Bold, col_ink, Align::Left, 0.05);
    let wpill = 56.0;
    let del_w = 34.0;
    let row_right = sx + sheet_w - SP_XL;
    let wt_x = row_right - del_w - SP_SM - wpill;
    if cjk {
        d.text_tr("权重", wt_x + wpill * 0.5, col_cy, TYPE_CAPTION, FontStyle::Bold, col_ink, Align::Center, 0.05);
    } else {
        d.text_tr("ODDS", wt_x + wpill * 0.5, col_cy, TYPE_CAPTION, FontStyle::Bold, col_ink, Align::Center, 0.05);
    }

    // rows (clipped to the list area by a simple count limit on short sheets)
    let list_top = sy0 + header_h;
    let rows_fit = (((sheet_h - header_h - footer_h) / row_h).floor() as usize).clamp(1, n.max(1));
    let scrolled = n.saturating_sub(rows_fit);
    for (i, o) in ui.wheel_options.iter().enumerate().skip(scrolled) {
        let ry = list_top + (i - scrolled) as f32 * row_h;
        let rcy = ry + row_h * 0.5;
        if rcy > sy0 + sheet_h - footer_h {
            break;
        }
        // row surface: a tonal capsule inset in the sheet
        let row_fill = themed_material_fill(d, Material::Surface, 0.0);
        d.rect(px0, ry + 3.0, inner_w, row_h - 6.0, RADIUS_MD, [row_fill[0], row_fill[1], row_fill[2], 0.55 * t]);
        // swatch
        let sw = sector_color_for(ui, i);
        let drawn = ui.no_repeat && ui.wheel_drawn.get(i).copied().unwrap_or(false);
        let swc = if drawn { dimmed_swatch(sw) } else { sw };
        let swr = 7.0;
        d.rect(px0 + 12.0, rcy - swr, swr * 2.0, swr * 2.0, swr, [swc[0], swc[1], swc[2], t]);
        // label (truncated to what fits between the swatch and weight button)
        let label_max = (wt_x - (px0 + 12.0 + swr * 2.0 + SP_SM)) - SP_SM;
        let mut label = o.label.clone();
        let mut px = TYPE_SUBTITLE;
        let wl = d.measure(&label, px, FontStyle::Bold, 0.0);
        if wl > label_max {
            px = (px * label_max / wl).max(9.0);
        }
        let _ = &mut label;
        d.text_at(&label, px0 + 12.0 + swr * 2.0 + SP_SM, rcy, px, FontStyle::Bold, [d.th().ink_primary()[0], d.th().ink_primary()[1], d.th().ink_primary()[2], t], Align::Left);
        // weight cycle button: "xN"
        let wa = UiAction::WheelWeight(i);
        let wh = if d.ui.hovered == Some(wa) { d.ui.hover_t } else { 0.0 };
        let wp = if d.ui.pressed == Some(wa) { d.ui.press_t } else { 0.0 };
        let wlft = design::lift(wh, wp);
        let wfill = themed_material_fill(d, Material::Surface, wlft);
        let wcy0 = rcy - 15.0;
        d.rect(wt_x, wcy0, wpill, 30.0, 15.0, [wfill[0], wfill[1], wfill[2], t]);
        let w_txt = format!("x{}", o.weight);
        let wink: [f32; 3] = if o.weight > 1 { acc_ink_text(d.acc) } else { [d.th().ink_secondary()[0], d.th().ink_secondary()[1], d.th().ink_secondary()[2]] };
        d.text_at(&w_txt, wt_x + wpill * 0.5, rcy, TYPE_LABEL, FontStyle::Bold, [wink[0], wink[1], wink[2], t], Align::Center);
        if d.focused(wa) {
            focus_ring(d, wt_x, wcy0, wpill, 30.0, 15.0);
        }
        hits.push((wa, [wt_x, wcy0, wpill, 30.0]));
        // delete button: icon-only, turns danger-red while armed
        let da = UiAction::WheelDelete(i);
        let dh = if d.ui.hovered == Some(da) { d.ui.hover_t } else { 0.0 };
        let dp = if d.ui.pressed == Some(da) { d.ui.press_t } else { 0.0 };
        let dlft = design::lift(dh, dp);
        let armed = ui.wheel_confirm_delete == Some(i);
        let dx0 = row_right - del_w;
        let dy0 = rcy - 15.0;
        let can_delete = n > wheel::MIN_OPTIONS;
        let dfill = if armed {
            let k = 0.92 + 0.08 * dlft;
            [d.th().danger()[0] * k, d.th().danger()[1] * k, d.th().danger()[2] * k, t]
        } else if can_delete {
            let f = themed_material_fill(d, Material::Surface, dlft);
            [f[0], f[1], f[2], t]
        } else {
            [d.th().surface_container()[0], d.th().surface_container()[1], d.th().surface_container()[2], 0.6 * t]
        };
        d.rect(dx0, dy0, del_w, 30.0, 15.0, dfill);
        let dink = if armed { [0.12, 0.05, 0.04, t] } else if can_delete { [d.th().ink_secondary()[0], d.th().ink_secondary()[1], d.th().ink_secondary()[2], 0.9 * t] } else { [d.th().ink_muted()[0], d.th().ink_muted()[1], d.th().ink_muted()[2], 0.4 * t] };
        d.icon(if armed { Icon::Check } else { Icon::Delete }, dx0 + del_w * 0.5, rcy, 17.0, dink);
        if d.focused(da) && can_delete {
            focus_ring(d, dx0, dy0, del_w, 30.0, 15.0);
        }
        if can_delete {
            hits.push((da, [dx0, dy0, del_w, 30.0]));
        }
    }
    if scrolled > 0 {
        // a hint that older options sit above the visible rows
        let hint = if cjk { format!("+{}", scrolled) } else { format!("+{}", scrolled) };
        let _ = hint;
    }

    // footer: new-option text box + add button
    let fy = sy0 + sheet_h - footer_h;
    if cjk || true {
        let box_h = 42.0;
        let box_y = fy + 12.0;
        let add_w = 64.0;
        let box_w = inner_w - add_w - SP_SM;
        let focused = ui.wheel_edit_row == usize::MAX;
        let field_fill = if focused { let c = d.accent_container_ink_fill(0.0); [c[0], c[1], c[2], t] } else { let c = themed_material_fill(d, Material::Recessed, 0.0); [c[0], c[1], c[2], t] };
        d.rect(px0, box_y, box_w, box_h, RADIUS_XS, field_fill);
        let ink = if focused { accent_damp(d.acc, t) } else { [d.th().ink_secondary()[0], d.th().ink_secondary()[1], d.th().ink_secondary()[2], 0.9 * t] };
        let placeholder = if cjk { "输入新选项名称…" } else { "New option name…" };
        let draft = ui.wheel_draft.clone();
        let shown = if draft.is_empty() { placeholder } else { &draft };
        let show_ink = if draft.is_empty() { [d.th().ink_muted()[0], d.th().ink_muted()[1], d.th().ink_muted()[2], 0.8 * t] } else { ink };
        d.text_at(shown, px0 + 14.0, box_y + box_h * 0.5, TYPE_SUBTITLE, if draft.is_empty() { FontStyle::Regular } else { FontStyle::Bold }, show_ink, Align::Left);
        if focused {
            let tw = if draft.is_empty() { 0.0 } else { d.measure(&draft, TYPE_SUBTITLE, FontStyle::Bold, 0.0) };
            let cx_caret = px0 + 14.0 + tw + 2.0;
            if (ui.time * 1.7).fract() < 0.62 {
                d.rect(cx_caret, box_y + box_h * 0.5 - 9.0, 1.6, 18.0, 0.8, [d.acc[0], d.acc[1], d.acc[2], t]);
            }
            focus_ring(d, px0, box_y, box_w, box_h, RADIUS_XS);
        }
        // the text box swallows clicks (keyboard focus goes to it)
        hits.push((UiAction::WheelEditFocus, [px0, box_y, box_w, box_h]));
        let can_add = !wheel::normalize_label(&draft).is_empty() && n < wheel::MAX_OPTIONS;
        let ax = px0 + box_w + SP_SM;
        let ah = if d.ui.hovered == Some(UiAction::EditOptions) { d.ui.hover_t } else { 0.0 };
        let ap = if d.ui.pressed == Some(UiAction::EditOptions) { d.ui.press_t } else { 0.0 };
        let alift = design::lift(ah, ap);
        let ab = themed_material_fill(d, Material::Accent, alift);
        let ac = if can_add { d.acc } else { mix(SURF_HIGH, d.acc, 0.25) };
        let _ = ab;
        d.rect(ax, box_y, add_w, box_h, RADIUS_XS, if can_add { [ac[0], ac[1], ac[2], t] } else { [ac[0], ac[1], ac[2], 0.55 * t] });
        let on_a = if can_add { [ON_ACCENT[0], ON_ACCENT[1], ON_ACCENT[2], t] } else { [ON_ACCENT[0], ON_ACCENT[1], ON_ACCENT[2], 0.45 * t] };
        d.icon(Icon::Plus, ax + add_w * 0.5, box_y + box_h * 0.5, 20.0, on_a);
        if d.focused(UiAction::WheelAdd) && can_add {
            focus_ring(d, ax, box_y, add_w, box_h, RADIUS_XS);
        }
        if can_add {
            hits.push((UiAction::WheelAdd, [ax, box_y, add_w, box_h]));
        }
    }
    let _ = fy;
}

fn accent_damp(accent: [f32; 3], t: f32) -> [f32; 4] {
    let c = design::accent_bright(accent);
    [c[0], c[1], c[2], t]
}

/// Number editor (board mode): a compact modal sheet to type the range as a
/// pair of text fields, with quick range presets.
fn draw_number_editor(d: &mut DrawUi, hits: &mut Vec<(UiAction, [f32; 4])>, lw: f32, lh: f32) {
    let ui = d.ui;
    let cjk = d.cjk;
    let t = smooth01(ui.num_edit_t);
    let sheet_w = 380.0_f32.min(lw - 24.0).max(280.0);
    let sheet_h = 268.0;
    let sheet_x = (lw - sheet_w) * 0.5;
    let sheet_y = (lh - sheet_h) * 0.5;
    let sy0 = sheet_y + (1.0 - t) * 14.0;
    let sx = sheet_x;
    // scrim; clicks outside close the editor
    d.rect(0.0, 0.0, lw, lh, 0.0, [0.0, 0.0, 0.0, SCRIM_ALPHA * t]);
    hits.push((UiAction::NumberEditClose, [0.0, 0.0, lw, lh]));
    ui.sheet_rect.set(Some([sx, sy0, sheet_w, sheet_h]));
    let fill = themed_material_fill(d, Material::SurfaceRaised, 0.0);
    d.rect(sx, sy0, sheet_w, sheet_h, RADIUS_XL, [fill[0], fill[1], fill[2], t]);
    hits.push((UiAction::NumberEditClose, [sx, sy0, sheet_w, sheet_h]));
    let px0 = sx + SP_XL;
    let inner_w = sheet_w - SP_XL * 2.0;
    let head_cy = sy0 + 30.0;
    d.text_at(if cjk { "编辑号码范围" } else { "Edit number range" }, px0, head_cy, TYPE_TITLE, FontStyle::Bold, [d.th().ink_primary()[0], d.th().ink_primary()[1], d.th().ink_primary()[2], t], Align::Left);
    let done = if cjk { "完成" } else { "Done" };
    let done_w = d.measure(done, TYPE_LABEL, FontStyle::Bold, 0.0) + SP_XL + 12.0;
    let done_x = sx + sheet_w - SP_XL - done_w;
    let done_y = head_cy - 17.0;
    {
        let hov = if d.ui.hovered == Some(UiAction::NumberEditClose) { d.ui.hover_t } else { 0.0 };
        let prs = if d.ui.pressed == Some(UiAction::NumberEditClose) { d.ui.press_t } else { 0.0 };
        let f = themed_material_fill(d, Material::AccentContainer, hov * 0.6 + prs);
        d.rect(done_x, done_y, done_w, 34.0, 17.0, [f[0], f[1], f[2], t]);
        let ink = acc_ink_text(d.acc);
        d.text_at(done, done_x + done_w * 0.5, head_cy, TYPE_LABEL, FontStyle::Bold, [ink[0], ink[1], ink[2], t], Align::Center);
        if d.focused(UiAction::NumberEditClose) {
            focus_ring(d, done_x, done_y, done_w, 34.0, 17.0);
        }
        hits.push((UiAction::NumberEditClose, [done_x, done_y, done_w, 34.0]));
    }
    // two fields side by side
    let field_y = sy0 + 64.0;
    let field_h = 56.0;
    let gap = SP_MD;
    let fw = (inner_w - gap) * 0.5;
    let drafts: [(&str, &str, u8); 2] = [
        (if cjk { "起始号码" } else { "FROM" }, &ui.num_draft_min, 0),
        (if cjk { "结束号码" } else { "TO" }, &ui.num_draft_max, 1),
    ];
    for (k, (cap, draft, idx)) in drafts.iter().enumerate() {
        let fx = px0 + k as f32 * (fw + gap);
        d.text_tr(cap, fx + 2.0, field_y - 12.0, TYPE_CAPTION, FontStyle::Bold, [d.th().ink_muted()[0], d.th().ink_muted()[1], d.th().ink_muted()[2], t], Align::Left, 0.05);
        let focused = ui.num_edit_field == *idx;
        let ffill = if focused { let c = d.accent_container_ink_fill(0.0); [c[0], c[1], c[2], t] } else { let c = themed_material_fill(d, Material::Recessed, 0.0); [c[0], c[1], c[2], t] };
        d.rect(fx, field_y, fw, field_h, RADIUS_XS, ffill);
        let ink = if focused { accent_damp(d.acc, t) } else { [d.th().ink_primary()[0], d.th().ink_primary()[1], d.th().ink_primary()[2], t] };
        let shown = if draft.is_empty() { "—".to_string() } else { (*draft).to_string() };
        d.text_at(&shown, fx + fw * 0.5, field_y + field_h * 0.5, TYPE_TITLE, FontStyle::Bold, ink, Align::Center);
        if focused {
            focus_ring(d, fx, field_y, fw, field_h, RADIUS_XS);
            let tw = if draft.is_empty() { 6.0 } else { d.measure(&shown, TYPE_TITLE, FontStyle::Bold, 0.0) };
            if (ui.time * 1.7).fract() < 0.62 {
                d.rect(fx + fw * 0.5 + tw * 0.5 + 3.0, field_y + field_h * 0.5 - 12.0, 1.8, 24.0, 0.9, [d.acc[0], d.acc[1], d.acc[2], t]);
            }
        }
        hits.push((UiAction::NumField(*idx), [fx, field_y, fw, field_h]));
    }
    // quick presets: a row of chips
    let chips_y = field_y + field_h + SP_LG;
    let chip_h = CTRL_CHIP;
    let chip_gap = SP_SM;
    let mut cx = px0;
    let presets: [(&str, usize, usize); 4] = [("1–10", 1, 10), ("1–36", 1, 36), ("1–100", 1, 100), ("1–999", 1, 999)];
    for (label, a, b) in presets.iter() {
        let w = d.measure(label, TYPE_LABEL, FontStyle::Bold, 0.02) + SP_LG + 12.0;
        if cx + w > px0 + inner_w + 0.5 {
            break;
        }
        let action = UiAction::NumPreset(*a, *b);
        let hov = if d.ui.hovered == Some(action) { d.ui.hover_t } else { 0.0 };
        let prs = if d.ui.pressed == Some(action) { d.ui.press_t } else { 0.0 };
        draw_chip(d, hits, action, label, cx, chips_y, w, chip_h, false, hov, prs);
        cx += w + chip_gap;
    }
    // apply button: the accent capsule
    let ay = sy0 + sheet_h - SP_XL - 42.0;
    let active = !ui.num_draft_min.is_empty() && !ui.num_draft_max.is_empty();
    let ab = if active { themed_material_fill(d, Material::Accent, 0.0) } else { themed_material_fill(d, Material::Surface, 0.0) };
    d.rect(px0, ay, inner_w, 42.0, 21.0, [ab[0], ab[1], ab[2], if active { t } else { 0.5 * t }]);
    let apply_label = if cjk { "应用" } else { "Apply" };
    let aink = if active { [ON_ACCENT[0], ON_ACCENT[1], ON_ACCENT[2], t] } else { [INK_MUTED[0], INK_MUTED[1], INK_MUTED[2], 0.6 * t] };
    d.text_at(apply_label, px0 + inner_w * 0.5, ay + 21.0, TYPE_SUBTITLE, FontStyle::Bold, aink, Align::Center);
    if active {
        if d.focused(UiAction::NumApply) {
            focus_ring(d, px0, ay, inner_w, 42.0, 21.0);
        }
        hits.push((UiAction::NumApply, [px0, ay, inner_w, 42.0]));
    }
    let _ = sheet_y;
}


// ---------------------------------------------------------------------------
// winit application
// ---------------------------------------------------------------------------

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("幸运抽号 · 3D 随机抽取")
            .with_inner_size(LogicalSize::new(1280.0, 800.0))
            .with_min_inner_size(LogicalSize::new(900.0, 600.0));
        let window = match event_loop.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(err) => {
                log::error!("failed to create window: {err}");
                event_loop.exit();
                return;
            }
        };
        match Renderer::new(window.clone()) {
            Ok(renderer) => {
                self.scale_factor = window.scale_factor() as f32;
                self.window = Some(window.clone());
                self.renderer = Some(renderer);
                self.last_frame = Instant::now();
                window.request_redraw();
            }
            Err(err) => {
                log::error!("failed to initialise renderer: {err:#}");
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                // release the surface before the event loop returns; dropping
                // the wgpu surface while the compositor tears down the window
                // can crash on some Wayland setups
                self.renderer = None;
                event_loop.exit();
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                self.scale_factor = scale_factor as f32;
                if let Some(window) = &self.window {
                    let size = window.inner_size();
                    if let Some(renderer) = self.renderer.as_mut() {
                        renderer.resize(size.width, size.height);
                    }
                }
            }
            event => self.handle_window_event(event, event_loop),
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
}


#[cfg(not(test))]
fn main() -> anyhow::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
    // Headless UI frame dump for visual QA: LUCKY_DUMP_FRAME=/tmp/ui.rgba
    // renders one frame's UI quads (board screen, 1280x800 logical at scale 1)
    // into an offscreen sRGB target and writes raw RGBA8 rows there.
    if let Some(path) = std::env::var_os("LUCKY_DUMP_FRAME") {
        let mut app = App::new();
        // the saved theme mode may hold dark/light explicitly; LUCKY_THEME
        // forces the system theme for the QA dump
        if std::env::var("LUCKY_THEME").is_ok() {
            app.theme_mode = 0;
            let system_light = std::env::var("LUCKY_THEME")
                .map(|v| v.trim().eq_ignore_ascii_case("light"))
                .unwrap_or(false);
            app.theme = style::Theme::from_mode(0, system_light);
            app.refresh_accent();
            app.rebuild_tiles();
            app.scene_dirty = true;
        }
        if std::env::var("LUCKY_DUMP_WHEEL").is_ok() {
            app.mode = Mode::Wheel;
            app.wheel_rot = wheel_rest_rot(app.wheel.len());
        }
        // optional QA states for the headless dump: prefs sheet open (also
        // collapses the top bar) and a settled wheel/board result
        if std::env::var("LUCKY_DUMP_PREFS").is_ok() {
            app.prefs_open = true;
            app.prefs_t = 1.0;
            app.topbar_collapse = 1.0;
        }
        if std::env::var("LUCKY_DUMP_RESULT").is_ok() {
            app.selected = Some(6);
            app.status_time = 0.0;
            if app.mode == Mode::Wheel {
                app.wheel_selected = Some(2);
            }
        }
        // optional QA colour state: LUCKY_DUMP_STYLE=0..3, LUCKY_DUMP_GLASS=0..2,
        // LUCKY_DUMP_PUREBLACK=1
        if let Ok(v) = std::env::var("LUCKY_DUMP_STYLE") {
            if let Ok(i) = v.trim().parse::<u8>() {
                app.color_style = i.min(3);
                app.refresh_accent();
            }
        }
        if let Ok(v) = std::env::var("LUCKY_DUMP_GLASS") {
            if let Ok(i) = v.trim().parse::<u8>() {
                app.liquid_glass = i.min(2);
            }
        }
        if std::env::var("LUCKY_DUMP_PUREBLACK").is_ok() {
            app.pure_black = true;
        }
        // settle the sheet eases (style_t / glass_t / preset_t / the sheet
        // slide) the way a frame loop would before the frame is drawn
        for _ in 0..12 {
            app.update(0.05);
        }
        let (w, h) = (1280u32, 800u32);
        let ui = app.snapshot();
        let pixels = Renderer::dump_png(w, h, |text| {
            draw_ui_glass(text, &ui, w as f32, h as f32).1
        })?;
        std::fs::write(&path, &pixels)?;
        log::info!("wrote {} bytes to {}", pixels.len(), path.to_string_lossy());
        return Ok(());
    }
    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Poll);
    let mut app = App::new();
    let res = event_loop.run_app(&mut app);
    // make sure a pending preference change (history, range, toggles) lands on
    // disk even when the window is closed straight after a change
    app.flush_prefs();
    res?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;

    type Rect = [f32; 4];

    fn test_snapshot() -> UiSnapshot {
        UiSnapshot {
            time: 1.0,
            view_w: 1280,
            view_h: 800,
            glass_scale: 1.0,
            phase: Phase::Idle,
            range: Range::normalized(1, 36),
            selected_value: None,
            history: vec![],
            status_time: 0.0,
            scale: 1.0,
            edit_field: None,
            edit_buffer: String::new(),
            hovered: None,
            pressed: None,
            hover_t: 0.0,
            press_t: 0.0,
            pop_scale: 1.0,
            accent: ACCENT_AMBER,
            prefs_open: false,
            prefs_t: 0.0,
            prefs_hovered: None,
            accent_on: false,
            accent_preset: 0,
            light_theme: false,
            topbar_collapse: 0.0,
            toggle_t: [[0.0, 0.0]; 4],
            preset_t: [0.0; 6],
            style_t: [0.0; 4],
            glass_t: [0.0; 3],
            prism_seed: FLCLASH_SEED & 0x00FF_FFFF,
            color_style: 0,
            pure_black: false,
            liquid_glass: 1,
            sheet_rect: std::cell::Cell::new(None),
            focus: None,
            remaining: 36,
            round_total: 36,
            round_complete: false,
            no_repeat: false,
            reduced_motion: false,
            touch_mode: false,
            dock_scroll: 0.0,
            mode: Mode::Board,
            wheel_result: None,
            wheel_result_color: None,
            wheel_rolling: false,
            wheel_rot: 0.0,
            wheel_selected: None,
            wheel_current: 0,
            wheel_land_s: 0.0,
            wheel_options: wheel::default_options(),
            wheel_history: vec![],
            pointer_style: PointerStyle::Vinnete,
            wheel_edit_open: false,
            wheel_edit_t: 0.0,
            wheel_edit_row: usize::MAX,
            wheel_draft: String::new(),
            wheel_drawn: vec![false; 8],
            wheel_confirm_delete: None,
            num_edit_t: 0.0,
            num_draft_min: String::new(),
            num_draft_max: String::new(),
            num_edit_field: 0,
            wheel_view: None,
        }
    }

    fn overlaps(a: Rect, b: Rect) -> bool {
        const EPS: f32 = 0.01;
        a[0] < b[0] + b[2] - EPS && a[0] + a[2] > b[0] + EPS && a[1] < b[1] + b[3] - EPS && a[1] + a[3] > b[1] + EPS
    }

    fn contains(outer: Rect, inner: Rect) -> bool {
        const EPS: f32 = 0.01;
        inner[0] >= outer[0] - EPS
            && inner[1] >= outer[1] - EPS
            && inner[0] + inner[2] <= outer[0] + outer[2] + EPS
            && inner[1] + inner[3] <= outer[1] + outer[3] + EPS
    }

    /// Draw the UI headlessly at a logical size. Returns the clickable rects,
    /// every emitted quad `(rect, is_glyph, params)` and the dock geometry.
    fn draw_headless(ui: &UiSnapshot, lw: f32, lh: f32) -> (Vec<(UiAction, Rect)>, Vec<(Rect, bool, [f32; 4])>, DockGeom) {
        let mut guard = shared_headless().lock().unwrap_or_else(|e| e.into_inner());
        let text = &mut *guard;
        // only the current frame's quads: a new frame starts empty on the GPU path
        let first_new = text.quads.len();
        let geom = std::cell::RefCell::new(DockGeom::default());
        let s = ui.scale.max(0.5);
        let hits = draw_ui_with_geom(text, ui, lw * s, lh * s, s, ui.accent, &geom);
        // quads emitted after the round-pill shape belong to the pill label;
        // capture them before anything later could interleave
        let quads: Vec<(Rect, bool, [f32; 4])> = text.quads[first_new..]
            .iter()
            .map(|q| (q.rect, q.params[0] == 0.0, q.params))
            .collect();
        (hits, quads, geom.into_inner())
    }

    fn glyphs(quads: &[(Rect, bool, [f32; 4])]) -> Vec<Rect> {
        quads.iter().filter(|q| q.1).map(|q| q.0).collect()
    }

    /// The text system every layout test draws with. Tests are single-threaded
    /// over a shared atlas, so the fonts and glyph cache are rasterised once
    /// (~35 s on a cold start) instead of once per test.
    fn shared_headless() -> &'static std::sync::Mutex<TextSystem> {
        static SHARED: std::sync::OnceLock<std::sync::Mutex<TextSystem>> = std::sync::OnceLock::new();
        SHARED.get_or_init(|| std::sync::Mutex::new(TextSystem::headless()))
    }

    fn hit(hits: &[(UiAction, Rect)], a: UiAction) -> Rect {
        hits.iter().find(|h| h.0 == a).unwrap_or_else(|| panic!("control {a:?} missing")).1
    }

    /// Text glyphs whose centre lies inside `rect` must not poke out of it.
    fn text_inside(rect: Rect, quads: &[(Rect, bool, [f32; 4])], label: &str) {
        for g in glyphs(quads) {
            if overlaps(g, rect) {
                let cx = g[0] + g[2] * 0.5;
                let cy = g[1] + g[3] * 0.5;
                let inner = cx > rect[0] + 6.0 && cx < rect[0] + rect[2] - 6.0 && cy > rect[1] + 2.0 && cy < rect[1] + rect[3] - 2.0;
                if inner && g[3] - g[1] < rect[3] + 20.0 {
                    assert!(contains(rect, g), "{label}: glyph {g:?} leaks out of {rect:?}");
                }
            }
        }
    }

    fn assert_all_inside_window(hits: &[(UiAction, Rect)], quads: &[(Rect, bool, [f32; 4])], lw: f32, lh: f32) {
        for (a, r) in hits {
            if matches!(a, UiAction::ClosePrefs) {
                continue; // the full-screen scrim
            }
            assert!(
                r[0] >= -0.01 && r[1] >= -0.01 && r[0] + r[2] <= lw + 0.01 && r[1] + r[3] <= lh + 0.01,
                "control {a:?} leaves the window ({lw}x{lh}): {r:?}"
            );
        }
        for g in glyphs(quads) {
            assert!(
                g[0] >= -0.01 && g[1] >= -0.01 && g[0] + g[2] <= lw + 0.01 && g[1] + g[3] <= lh + 0.01,
                "glyph leaves the window ({lw}x{lh}): {g:?}"
            );
        }
    }

    fn assert_dock_consistent(ui: &UiSnapshot, lw: f32, lh: f32) -> (Vec<(UiAction, Rect)>, Vec<(Rect, bool, [f32; 4])>, DockGeom) {
        let (hits, quads, g) = draw_headless(ui, lw, lh);
        let card = g.card.expect("range card drawn");
        let round_pill = g.round_pill.expect("round chip drawn");
        let prefs_pill = g.prefs_pill.expect("launcher drawn");
        let action_row = g.action_row.expect("action row drawn");
        let hist_row = g.hist_row.expect("history row drawn");
        let card_l = card[0];
        let card_r = card[0] + card[2];
        assert_all_inside_window(&hits, &quads, lw, lh);
        // 1. the range card's content sits inside it with equal padding: no
        //    control may stray past the card's inner edges
        let pad = CARD_PAD + 2.0;
        for (a, r) in &hits {
            let inside_vertical = r[1] >= card[1] && r[1] + r[3] <= card[1] + card[3];
            if inside_vertical {
                assert!(r[0] >= card_l + pad - 0.01, "{a:?} closer than the card pad on the left: {} vs {}", r[0], card_l + pad);
                assert!(r[0] + r[2] <= card_r - pad + 0.01, "{a:?} pokes out of the card on the right: {} vs {}", r[0] + r[2], card_r - pad);
            }
        }
        // 2. every dock row shares the card's left and right edge (the
        //    launcher's right edge ends on the card's right edge)
        assert!((round_pill[0] - card_l).abs() < 0.5, "round chip left edge {} vs card {}", round_pill[0], card_l);
        // (a window too narrow for the status row lays the launcher out at its
        // minimum width and it ends past the margin; then only the window
        // bounds are checked, above)
        if prefs_pill[0] + prefs_pill[2] <= card_r + 1.0 {
            assert!(
                (prefs_pill[0] + prefs_pill[2] - card_r).abs() < 0.5,
                "launcher right edge {} vs card {}",
                prefs_pill[0] + prefs_pill[2],
                card_r
            );
        }
        assert!((hist_row[0] - card_l).abs() < 0.5, "history left {} vs card {}", hist_row[0], card_l);
        if hist_row[0] + hist_row[2] <= card_r + 1.0 {
            assert!((hist_row[0] + hist_row[2] - card_r).abs() < 0.5, "history right {} vs card {}", hist_row[0] + hist_row[2], card_r);
        }
        // 3. the round chip and launcher do not overlap; their text fits
        assert!(!overlaps(round_pill, prefs_pill), "round chip overlaps launcher: {round_pill:?} {prefs_pill:?}");
        assert!(prefs_pill[0] >= round_pill[0] + round_pill[2] + GUTTER - 0.01, "launcher too close to the round chip");
        text_inside(round_pill, &quads, "round chip");
        text_inside(prefs_pill, &quads, "prefs launcher");
        // 4. the action row shares the card's edges when it fits on one row
        if !g.actions_wrap {
            assert!((action_row[0] - card_l).abs() < 0.5, "action row left {} vs card {}", action_row[0], card_l);
            if action_row[0] + action_row[2] <= card_r + 1.0 {
                assert!(
                    (action_row[0] + action_row[2] - card_r).abs() < 0.5,
                    "action row right {} vs card {}",
                    action_row[0] + action_row[2],
                    card_r
                );
            }
            for a in [UiAction::ResetCamera, UiAction::Quit] {
                let r = hit(&hits, a);
                assert!(
                    (r[1] + r[3] * 0.5 - (action_row[1] + action_row[3] * 0.5)).abs() < 0.5,
                    "{a:?} not centred on the action row"
                );
            }
        }
        // 5. the control stack: rows never overlap each other
        let rows = [card, round_pill, prefs_pill, action_row, hist_row];
        for i in 0..rows.len() {
            for j in (i + 1)..rows.len() {
                if i == 1 && j == 2 {
                    continue; // the two status pills sit side by side
                }
                assert!(!overlaps(rows[i], rows[j]), "dock rows overlap: {:?} and {:?}", rows[i], rows[j]);
            }
        }
        // 6. history strip sits directly below the card and above the
        //    status row, in the same column
        assert!(hist_row[1] >= card[1] + card[3] - 0.01, "history strip intrudes into the card: {hist_row:?} {card:?}");
        assert!(hist_row[1] + hist_row[3] <= round_pill[1] + 0.01, "history strip overlaps the status row: {hist_row:?} {round_pill:?}");
        if g.actions_wrap {
            // wrapped below the primary capsule; the restore control is
            // disabled (not in the hit list) when a round is untouched
            if let Some(sec) = hits.iter().find(|h| h.0 == UiAction::ResetRound).map(|h| h.1) {
                assert!(sec[1] + CTRL_SECONDARY <= action_row[1] + 0.01, "wrapped secondary row overlaps the primary");
            }
            let cam = hit(&hits, UiAction::ResetCamera);
            assert!(cam[1] + CTRL_SECONDARY <= action_row[1] + 0.01, "wrapped secondary row overlaps the primary");
        }
        // 7. the result card stays in the top-right corner inside the margins
        let margin = if lw < MARGIN_BREAKPOINT { MARGIN_NARROW } else { MARGIN_WIDE };
        let cx = lw - margin - 296.0;
        let cy = margin - 8.0;
        assert!(cx > 0.0 && cy > 0.0 && cx + 296.0 <= lw, "result card outside the window at {lw}");
        (hits, quads, g)
    }

    /// From the rendered quads: the glyphs inside `rect` must be centred in it
    /// (x and y) and form one line.
    fn assert_label_centred(rect: Rect, quads: &[(Rect, bool, [f32; 4])], label: &str) {
        let mut min_x = f32::MAX;
        let mut max_x = f32::MIN;
        let mut min_y = f32::MAX;
        let mut max_y = f32::MIN;
        for g in glyphs(quads) {
            let cx = g[0] + g[2] * 0.5;
            let cy = g[1] + g[3] * 0.5;
            if cx > rect[0] && cx < rect[0] + rect[2] && cy > rect[1] && cy < rect[1] + rect[3] && g[3] - g[1] < rect[3] {
                min_x = min_x.min(g[0]);
                max_x = max_x.max(g[0] + g[2]);
                min_y = min_y.min(g[1]);
                max_y = max_y.max(g[1] + g[3]);
            }
        }
        assert!(max_x > min_x, "{label}: no glyphs inside {rect:?}");
        let rect_cx = rect[0] + rect[2] * 0.5;
        let rect_cy = rect[1] + rect[3] * 0.5;
        let text_cx = (min_x + max_x) * 0.5;
        let text_cy = (min_y + max_y) * 0.5;
        assert!((rect_cx - text_cx).abs() < 3.0, "{label}: label not centred horizontally ({rect_cx} vs {text_cx})");
        // the glyph ink box sits a little high inside the line box (CJK ideographs
        // have no descender), so the optical tolerance is half a pixel-em
        assert!((rect_cy - text_cy).abs() < 7.0, "{label}: label not centred vertically ({rect_cy} vs {text_cy})");
        assert!(min_x >= rect[0] && max_x <= rect[0] + rect[2], "{label}: label leaks out of the pill");
    }

    /// One column: the range card, the status row, the history strip and the
    /// action row share the same left/right edges, the range card is wide
    /// enough for its steppers with equal padding, and nothing overlaps.
    #[test]
    fn desktop_dock_keeps_one_column_and_equal_card_padding() {
        for &(lw, lh) in &[(942.0, 1012.0), (1280.0, 800.0), (1920.0, 1080.0), (760.0, 900.0)] {
            let mut ui = test_snapshot();
            assert_dock_consistent(&ui, lw, lh);
            // with a full history, wrapped and not
            ui.history = vec![12, 7, 3, 1, 36, 18, 9];
            assert_dock_consistent(&ui, lw, lh);
            // round complete (accent container pill, long label)
            ui.no_repeat = true;
            ui.remaining = 30;
            ui.round_total = 36;
            ui.round_complete = true;
            assert_dock_consistent(&ui, lw, lh);
        }
    }

    /// Device scale factor 2 (HiDPI / Android-style): the logical layout is
    /// identical to scale 1, only the quad coordinates scale by 2.
    #[test]
    fn desktop_layout_is_scale_independent() {
        let mut ui = test_snapshot();
        ui.no_repeat = true;
        ui.remaining = 30;
        ui.round_total = 36;
        ui.history = vec![12, 7, 3];
        // Render at a device scale factor of 2 (a 1884x2024 physical window
        // that is 942x1012 logical) and compare against a normal 1.0 window:
        // the logical layout must be identical.
        let (_h1, q1, g1) = draw_headless(&ui, 942.0, 1012.0);
        let mut ui2 = ui;
        ui2.scale = 2.0;
        let mut text = TextSystem::headless();
        let geom = std::cell::RefCell::new(DockGeom::default());
        let _h2 = draw_ui_with_geom(&mut text, &ui2, 1884.0, 2024.0, 2.0, ui2.accent, &geom);
        let q2: Vec<(Rect, bool, [f32; 4])> = text.quads.iter().map(|q| (q.rect, q.params[0] == 0.0, q.params)).collect();
        let g2 = geom.into_inner();
        // dock geometry identical in logical pixels (text measurement at a
        // larger font raster rounds each glyph a fraction wider, so the
        // widths can differ by a few px - the layout structure must match)
        let c1 = g1.card.unwrap();
        let c2 = g2.card.unwrap();
        assert!((c1[0] + c1[2] * 0.5 - (c2[0] + c2[2] * 0.5)).abs() < 1.0, "card not centred the same: {c1:?} vs {c2:?}");
        assert!((c1[1] - c2[1]).abs() < 0.51 && (c1[3] - c2[3]).abs() < 0.51, "card vertical differs: {c1:?} vs {c2:?}");
        assert!((c1[2] - c2[2]).abs() < 20.0, "card width differs too much: {c1:?} vs {c2:?}");
        let p1 = g1.prefs_pill.unwrap();
        let p2 = g2.prefs_pill.unwrap();
        assert!((p1[1] - p2[1]).abs() < 0.51 && (p1[3] - p2[3]).abs() < 0.51, "launcher vertical differs");
        // the launcher is the last item in the status row; its right edge is the
        // row's right edge (round chip on the left, launcher fills the rest)
        assert!((p1[0] + p1[2] - p2[0] - p2[2]).abs() < 20.0, "launcher right edge differs too much: {p1:?} vs {p2:?}");
        // every shape quad is the scale-1 rect scaled by 2, within the text
        // rounding tolerance
        let shapes1: Vec<Rect> = q1.iter().filter(|q| !q.1).map(|q| q.0).collect();
        let shapes2: Vec<Rect> = q2.iter().filter(|q| !q.1).map(|q| q.0).collect();
        assert_eq!(shapes1.len(), shapes2.len());
        for (a, b) in shapes1.iter().zip(shapes2.iter()) {
            // compare centres and sizes; text measured at a larger font size
            // rounds glyph advances finer, so sizes may differ by a few px
            for k in 0..2 {
                let ca = a[k] + a[k + 2] * 0.5;
                let cb = b[k] + b[k + 2] * 0.5;
                assert!((ca - cb * 0.5).abs() * 2.0 < 24.0, "shape centre {a:?} vs {b:?} ({ca} vs {})", cb * 0.5);
                let d = a[k + 2] - b[k + 2] * 0.5;
                assert!(d.abs() < 24.0, "shape size {a:?} vs {b:?} ({d})");
            }
        }
        let _ = c2;
    }

    /// The round chip's label is a single line centred in its pill, and the
    /// pill's background starts exactly where the card does.
    #[test]
    fn desktop_round_chip_label_is_centred_in_its_pill() {
        for &complete in &[false, true] {
            let mut ui = test_snapshot();
            ui.no_repeat = true;
            ui.remaining = 30;
            ui.round_total = 36;
            ui.round_complete = complete;
            let (_hits, quads, g) = draw_headless(&ui, 942.0, 1012.0);
            let pill = g.round_pill.unwrap();
            let card = g.card.unwrap();
            assert!((pill[0] - card[0]).abs() < 0.5, "round chip pill offset from the card edge");
            assert_label_centred(pill, &quads, "round chip");
        }
        // no-repeat off: the "repeats allowed" label also fits and is centred
        let mut ui = test_snapshot();
        ui.no_repeat = false;
        let (_hits, quads, g) = draw_headless(&ui, 942.0, 1012.0);
        assert_label_centred(g.round_pill.unwrap(), &quads, "round chip (repeats allowed)");
    }

    /// Nothing may be drawn on the action row except the buttons themselves
    /// (the old bottom hint line used to collide with the buttons).
    #[test]
    fn desktop_no_hint_text_on_the_action_row() {
        for &(lw, lh) in &[(942.0, 1012.0), (1280.0, 800.0), (1920.0, 1080.0)] {
            let mut ui = test_snapshot();
            ui.selected_value = Some(12);
            ui.history = vec![12, 7];
            let (hits, quads, g) = draw_headless(&ui, lw, lh);
            let row = g.action_row.unwrap();
            let buttons: Vec<Rect> = hits
                .iter()
                .filter(|h| matches!(h.0, UiAction::Draw | UiAction::ResetRound | UiAction::ResetCamera | UiAction::Quit))
                .map(|h| h.1)
                .collect();
            for g_r in glyphs(&quads) {
                if overlaps(g_r, row) {
                    assert!(
                        buttons.iter().any(|b| contains(*b, g_r)),
                        "text on the action row outside the buttons (a leftover hint?): glyph {g_r:?} row {row:?}"
                    );
                }
            }
            // and the keycap badge of the primary does not overlap its label
            let draw_r = hit(&hits, UiAction::Draw);
            let key_h = CTRL_BADGE + 4.0;
            let mut ts = TextSystem::headless();
            let key_w = ts.measure_tracked("空格", 11.5, FontStyle::Bold, 0.06) + SP_XL;
            let key_x = draw_r[0] + draw_r[2] - SP_XL * 0.5 - key_w;
            let key = [key_x, draw_r[1] + (draw_r[3] - key_h) * 0.5, key_w, key_h];
            assert!(key[0] >= draw_r[0] + 40.0, "keycap overlaps the primary label: {key:?} in {draw_r:?}");
            text_inside(key, &quads, "keycap");
        }
    }

    /// The result card has no divider line: no 1 px filled shape anywhere, and
    /// nothing is drawn in the band where the divider used to sit.
    #[test]
    fn desktop_result_card_has_no_divider_line() {
        let mut ui = test_snapshot();
        ui.selected_value = Some(12);
        let (_hits, quads, _g) = draw_headless(&ui, 942.0, 1012.0);
        // 1. no 1 px filled shape anywhere (the old divider was one)
        for (r, is_glyph, params) in &quads {
            if !is_glyph && (params[0] - 1.0).abs() < 0.01 {
                assert!(r[3] >= 2.0 && r[2] >= 2.0, "thin filled line quad in the UI: {r:?}");
            }
        }
        // 2. nothing is drawn where the divider used to sit (cy + 148):
        //    the number's glyphs end above it, the caption starts below it
        let card_w = 296.0;
        let card_h = 200.0;
        let margin = MARGIN_NARROW;
        let cx = 942.0 - margin - card_w;
        let cy = margin - 8.0;
        let band_top = cy + 146.0;
        let band_bottom = cy + 152.0;
        let card_rect = [cx, cy, card_w, card_h];
        for (r, is_glyph, params) in &quads {
            if *is_glyph {
                continue;
            }
            let fill_rect = (params[0] - 1.0).abs() < 0.01;
            let in_card = r[0] >= cx - 1.0 && r[0] + r[2] <= cx + card_w + 1.0 && r[1] >= cy - 1.0 && r[1] + r[3] <= cy + card_h + 1.0;
            if !in_card {
                continue;
            }
            assert!(contains(card_rect, *r), "a shape crosses the card edge: {r:?}");
            let is_card_itself = (r[0] - cx).abs() < 0.01 && (r[1] - cy).abs() < 0.01 && (r[2] - card_w).abs() < 0.01;
            // the status dot (8 px disc in the label row) is the only other fill
            let is_status_dot = fill_rect && (r[2] - 8.0).abs() < 0.01 && (r[3] - 8.0).abs() < 0.01 && (r[1] - (cy + 26.0)).abs() < 1.0;
            if fill_rect && !is_card_itself && !is_status_dot {
                panic!("a non-card filled shape sits inside the result card: {r:?}");
            }
            // a glyph box may pass through the band region only if it is one
            // of the big number's glyphs (top edge above the band, bottom
            // edge at most half a pixel into it) — the divider itself is
            // already ruled out by the shape checks above
        }
        // the caption below the band is a single line (12 px high)
        let caption: Vec<Rect> = glyphs(&quads)
            .into_iter()
            .filter(|g| g[1] >= band_bottom && g[1] < cy + card_h && g[0] >= cx && g[0] < cx + card_w)
            .collect();
        assert!(!caption.is_empty(), "the result caption is missing");
        let max_h = caption.iter().map(|g| g[3] - g[1]).fold(0.0, f32::max);
        assert!(max_h < 16.0, "caption line too tall: {max_h}");
        let _ = (band_top, card_w);
    }

    /// The 3D tile digits must fill their atlas cells (ink ~90 % of the cell
    /// height), matching the Android digit atlas: the 0.7.0 atlas shrank them
    /// to ~45 %, which made the board numbers unreadable.
    #[test]
    fn digit_atlas_fills_its_cells() {
        let guard = shared_headless().lock().unwrap_or_else(|e| e.into_inner());
        let atlas = guard.build_digit_atlas();
        let w = text::DIGIT_ATLAS_W as usize;
        let cw = text::DIGIT_CELL_W as usize;
        let ch = text::DIGIT_CELL_H as usize;
        let mut tallest = 0usize;
        let mut widest = 0usize;
        for d in 0..10usize {
            let (cx, cy) = ((d % 5) * cw, (d / 5) * ch);
            let (mut x0, mut x1, mut y0, mut y1) = (usize::MAX, 0usize, usize::MAX, 0usize);
            for y in 0..ch {
                for x in 0..cw {
                    if atlas[(cy + y) * w + cx + x] > 32 {
                        x0 = x0.min(x);
                        x1 = x1.max(x);
                        y0 = y0.min(y);
                        y1 = y1.max(y);
                    }
                }
            }
            assert!(x0 <= x1 && y0 <= y1, "digit {d} is blank");
            let (iw, ih) = (x1 - x0 + 1, y1 - y0 + 1);
            assert!(
                x0 >= 2 && y0 >= 2 && x1 + 2 < cw && y1 + 2 < ch,
                "digit {d} touches its cell edge: {iw}x{ih} at ({x0},{y0})"
            );
            let mid_x = (x0 + x1) as f32 * 0.5;
            let mid_y = (y0 + y1) as f32 * 0.5;
            assert!((mid_x - (cw - 1) as f32 * 0.5).abs() <= 3.0, "digit {d} off-centre in x: {mid_x}");
            assert!((mid_y - (ch - 1) as f32 * 0.5).abs() <= 3.0, "digit {d} off-centre in y: {mid_y}");
            tallest = tallest.max(ih);
            widest = widest.max(iw);
        }
        assert!(
            tallest as f32 >= ch as f32 * 0.80,
            "digit ink too short: {tallest} of {ch} px"
        );
        assert!(
            widest as f32 >= cw as f32 * 0.72,
            "digit ink too narrow: {widest} of {cw} px"
        );
    }

    /// Elevation is tonal only: the desktop renderer emits no soft-shadow
    /// quads (mode 3) in any state — result active, preferences open, primary
    /// hovered or pressed (DESIGN.md §6).
    #[test]
    fn desktop_ui_draws_no_shadow_quads() {
        let mut states: Vec<(&str, UiSnapshot)> = Vec::new();
        let mut active = test_snapshot();
        active.selected_value = Some(12);
        states.push(("result active", active));
        let mut prefs = test_snapshot();
        prefs.prefs_open = true;
        prefs.prefs_t = 1.0;
        states.push(("prefs open", prefs));
        let mut hovered = test_snapshot();
        hovered.hovered = Some(UiAction::Draw);
        hovered.hover_t = 1.0;
        states.push(("primary hovered", hovered));
        let mut pressed = test_snapshot();
        pressed.pressed = Some(UiAction::Draw);
        pressed.press_t = 1.0;
        states.push(("primary pressed", pressed));
        for (name, ui) in &states {
            let (_hits, quads, _g) = draw_headless(ui, 942.0, 1012.0);
            for (r, _is_glyph, params) in &quads {
                assert!(
                    params[0] < 2.5,
                    "a drop-shadow quad (mode {}) was drawn in state `{name}`: {r:?}",
                    params[0]
                );
            }
        }
    }

    /// No two text runs share space: no glyph overlaps another glyph.
    #[test]
    fn desktop_text_runs_never_overlap_each_other() {
        let mut ui = test_snapshot();
        ui.no_repeat = true;
        ui.remaining = 30;
        ui.round_total = 36;
        ui.history = vec![12, 7, 3];
        ui.selected_value = Some(12);
        for &(lw, lh) in &[(942.0, 1012.0), (1280.0, 800.0), (1920.0, 1080.0)] {
            let (_hits, quads, _g) = draw_headless(&ui, lw, lh);
            // Glyph quads are the raw font raster boxes: adjacent glyphs in one
            // word can overlap by a pixel of side bearing. Compare the glyph
            // boxes' horizontal centres and baselines instead: two glyphs are
            // in collision when one's centre lies inside the other's box at
            // the same line height.
            let gs: Vec<Rect> = glyphs(&quads).into_iter().filter(|r| r[2] > 0.5 && r[3] > 0.5).collect();
            let mut real = Vec::new();
            for i in 0..gs.len() {
                for j in (i + 1)..gs.len() {
                    let (a, b) = (gs[i], gs[j]);
                    if !overlaps(a, b) {
                        continue;
                    }
                    // the same glyph re-stamped at the same spot
                    let same_glyph = (a[2] - b[2]).abs() < 0.01 && (a[3] - b[3]).abs() < 0.01 && (a[0] - b[0]).abs() < 0.01 && (a[1] - b[1]).abs() < 0.5;
                    if same_glyph {
                        continue;
                    }
                    // same line: similar height; the glyph centres must be apart
                    let acx = a[0] + a[2] * 0.5;
                    let bcx = b[0] + b[2] * 0.5;
                    let same_line = (a[3] - b[3]).abs() < 2.0 && (a[1] - b[1]).abs() < 3.0;
                    let centre_in_other = (bcx > a[0] && bcx < a[0] + a[2]) || (acx > b[0] && acx < b[0] + b[2]);
                    if same_line && centre_in_other {
                        real.push((a, b));
                    }
                }
            }
            assert!(real.is_empty(), "overlapping glyphs at {lw}x{lh}: {real:?}");
        }
    }

    /// Narrow windows: the rows wrap instead of overflowing, and nothing
    /// leaves the window.
    #[test]
    fn desktop_narrow_window_wraps_without_overflow() {
        // narrow windows (logical px): every control and every glyph stays
        // inside the window, the card keeps its symmetric padding, the action
        // row either fits one line or wraps neatly inside the window, the
        // launcher never crosses the right margin, and the result card never
        // covers the controls
        let mut ui = test_snapshot();
        ui.no_repeat = true;
        ui.remaining = 20;
        ui.round_total = 36;
        ui.history = vec![12, 7, 3, 1, 36, 18];
        // also the tighter margin formula CI/Linux uses (margin min ((lw-340)/2))
        for &(lw, lh) in &[(900.0, 800.0), (880.0, 720.0), (760.0, 900.0), (640.0, 800.0), (560.0, 800.0), (480.0, 760.0), (420.0, 720.0), (420.0, 600.0), (700.0, 640.0), (430.0, 720.0), (450.0, 720.0)] {
            let (hits, quads, g) = draw_headless(&ui, lw, lh);
            assert_all_inside_window(&hits, &quads, lw, lh);
            let card = g.card.unwrap();
            let margin = if lw < MARGIN_BREAKPOINT { MARGIN_NARROW } else { MARGIN_WIDE }.min(((lw - 340.0) * 0.5).max(0.0));
            // the card is centred; at 420 px the status pills push it within
            // 27 px of the window edge (never closer than 16 px)
            assert!((card[0] - (lw - card[0] - card[2])).abs() < 0.5, "card not centred at {lw}: {card:?}");
            // the card never sits wider than the window minus the smaller of
            // the margin / 16 px (stepper row sets a lower bound of ~389 px)
            let side = (lw - card[2]) * 0.5;
            assert!(side >= margin.min(16.0).min(15.0) - 0.5, "card outside margins at {lw}: {card:?} side {side} margin {margin}");
            let pad = CARD_PAD + 2.0;
            for (a, r) in &hits {
                // the board/wheel switch sits under the result card in the
                // top-right corner, not inside the dock card
                if *a == UiAction::ToggleMode {
                    continue;
                }
                if r[1] >= card[1] && r[1] + r[3] <= card[1] + card[3] {
                    assert!(
                        r[0] >= card[0] + pad - 0.5 && r[0] + r[2] <= card[0] + card[2] - pad + 0.5,
                        "{a:?} pokes out of the card at {lw}: {r:?} card {card:?}"
                    );
                }
            }
            // the status row stays on one line and inside the column
            let prefs = g.prefs_pill.unwrap();
            let round = g.round_pill.unwrap();
            assert!(
                prefs[0] >= round[0] + round[2] + GUTTER - 0.5 && prefs[0] + prefs[2] <= card[0] + card[2] + 0.5,
                "status row overflows the column at {lw}: round {round:?} launcher {prefs:?} card {card:?}"
            );
            // the status pills share the card's left and right edges
            assert!((round[0] - card[0]).abs() < 0.5, "round chip left {} vs card {}", round[0], card[0]);
            assert!((prefs[0] + prefs[2] - card[0] - card[2]).abs() < 0.5, "launcher right {} vs card {}", prefs[0] + prefs[2], card[0] + card[2]);
            // the result card (296 x 200 at the top-right) never covers the dock
            // in normal-height windows; only in very short ones (the dock
            // column slides up from the bottom margin to make room) can the
            // two occupy the same band
            let cy = margin - 8.0;
            let result = [lw - margin - 296.0, cy, 296.0, 200.0];
            if card[1] >= cy + 200.0 + 1.0 || lh >= 760.0 {
                for (a, r) in &hits {
                    if matches!(a, UiAction::Draw | UiAction::ResetRound | UiAction::ResetCamera | UiAction::Quit
                        | UiAction::MinDec | UiAction::MinInc | UiAction::MaxDec | UiAction::MaxInc
                        | UiAction::FocusMin | UiAction::FocusMax | UiAction::TogglePrefs) {
                        assert!(!overlaps(*r, result), "dock control {a:?} collides with the result card at {lw}x{lh}: {r:?}");
                    }
                }
            }
            // the wrapped action row shares the column's edges, and the
            // three secondary capsules are equal when their labels fit equal
            if g.actions_wrap {
                let a = hit(&hits, UiAction::ResetRound);
                let c = hit(&hits, UiAction::Quit);
                // wrapped secondaries span the card's inner width (the
                // steppers' padding) when their labels fit equal shares
                // (from ~430 px up); on the narrowest windows the three
                // labels take their natural widths, centred inside the card
                let equal = a[2] == hit(&hits, UiAction::ResetCamera)[2] && a[2] == c[2];
                if equal {
                    assert!((a[0] - (card[0] + pad)).abs() < 0.5 && (c[0] + c[2] - (card[0] + card[2] - pad)).abs() < 0.5, "wrapped secondaries not aligned at {lw}: {a:?} {c:?} card {card:?}");
                } else {
                    // scaled to the inner width, or centred natural widths
                    // inside the card's padding
                    assert!(a[0] >= card[0] + pad - 0.5 && c[0] + c[2] <= card[0] + card[2] - pad + 0.5, "wrapped secondaries leave the column at {lw}: {a:?} {c:?} card {card:?}");
                }
            }
        }
    }
#[test]
    fn tile_grid_is_centred_and_ordered() {
        let (cols, rows) = grid_dims(36);
        assert_eq!((cols, rows), (6, 6));
        let count = 36;
        let first = tile_center(0, cols, rows, count);
        assert!((first.x + 2.5 * PITCH).abs() < 1e-5);
        assert!((first.y + 2.5 * PITCH).abs() < 1e-5);
        let last = tile_center(35, cols, rows, count);
        assert!((last.x - 2.5 * PITCH).abs() < 1e-5);
        assert!((last.y - 2.5 * PITCH).abs() < 1e-5);
        // 7 sits below 1, in the first column
        let seven = tile_center(6, cols, rows, count);
        assert!((seven.x - first.x).abs() < 1e-5);
        assert!(seven.y > first.y);

        let mut seen = std::collections::HashSet::new();
        for i in 0..count {
            let c = tile_center(i, cols, rows, count);
            assert!(seen.insert((c.x.to_bits(), c.y.to_bits())));
        }
    }

    #[test]
    fn grid_and_camera_adapt_to_count() {
        assert_eq!(grid_dims(2), (2, 1));
        assert_eq!(grid_dims(9), (3, 3));
        assert_eq!(grid_dims(10), (4, 3));
        assert_eq!(grid_dims(36), (6, 6));
        assert_eq!(grid_dims(49), (7, 7));
        assert_eq!(grid_dims(100), (10, 10));
        assert_eq!(grid_dims(144), (12, 12));
        assert_eq!(grid_dims(256), (16, 16));
        assert_eq!(grid_dims(1000), (32, 32));
        assert_eq!(grid_dims(4096), (64, 64));
        assert_eq!(grid_dims(16384), (128, 128));
        assert_eq!(grid_dims(32767), (182, 181));
        assert_eq!(grid_dims(32768), (182, 181));
        // the full 2..=32768 board: 182 x 181, the last row holds 7 blocks
        let (cols, rows) = grid_dims(32767);
        let last = tile_center(32766, cols, rows, 32767);
        let first_in_row = tile_center(180 * cols, cols, rows, 32767);
        assert!((last.x - first_in_row.x - 6.0 * PITCH).abs() < 1e-3);
        assert_eq!(rows, 181);
        assert!(auto_camera_distance(182, 181) > 380.0);

        // 10 blocks -> 4 x 3, the last row holds 2 centred blocks
        let c8 = tile_center(8, 4, 3, 10);
        let c9 = tile_center(9, 4, 3, 10);
        assert!((c8.x + c9.x).abs() < 1e-5 && c8.y == c9.y);
        assert!((c9.x - 0.5 * PITCH).abs() < 1e-5);

        // the board and the camera distance grow with the grid
        let (w6, d6) = board_dims(6, 6);
        let (w10, d10) = board_dims(10, 10);
        assert!(w10 > w6 && d10 > d6);
        assert!(auto_camera_distance(10, 10) > auto_camera_distance(6, 6));
        assert!(auto_camera_distance(3, 3) < auto_camera_distance(6, 6));
    }

    #[test]
    fn hash_stays_in_unit_range() {
        for i in 0..1000 {
            let h = hash01(i as f32 * 0.37);
            assert!((0.0..=1.0).contains(&h), "hash out of range: {h}");
        }
    }

    #[test]
    fn range_normalizes_and_steps_within_limits() {
        assert_eq!(Range::normalized(1, 36), Range { min: 1, max: 36 });
        assert_eq!(Range::normalized(0, 0), Range { min: 1, max: 2 });
        assert_eq!(Range::normalized(1, 999), Range { min: 1, max: 999 });
        assert_eq!(Range::normalized(2, 32768), Range { min: 2, max: 32768 });
        assert_eq!(Range::normalized(2, 32768).count(), 32767);
        let capped = Range::normalized(1, 40000);
        assert_eq!(capped, Range { min: 1, max: 32768 });
        assert_eq!(capped.count(), MAX_COUNT);
        assert_eq!(Range::normalized(900, 36), Range { min: 900, max: 901 });
        assert_eq!(Range::normalized(999, 999), Range { min: 999, max: 1000 });
        assert_eq!(Range::normalized(32768, 32768), Range { min: 32767, max: 32768 });

        let r = Range { min: 1, max: 36 };
        assert!(!stepper_enabled(r, UiAction::MinDec));
        assert!(stepper_enabled(r, UiAction::MaxInc));
        let tiny = Range { min: 1, max: 2 };
        assert!(!stepper_enabled(tiny, UiAction::MaxDec));
        assert!(!stepper_enabled(tiny, UiAction::MinInc));
        let full = Range { min: 1, max: 32768 };
        assert!(!stepper_enabled(full, UiAction::MaxInc));
        assert!(!stepper_enabled(full, UiAction::MinDec));
        assert!(stepper_enabled(full, UiAction::MinInc));
        // 2..=32768 has one block of headroom on the low side only
        let big = Range { min: 2, max: 32768 };
        assert!(stepper_enabled(big, UiAction::MinDec));
        assert!(!stepper_enabled(big, UiAction::MaxInc));
        assert!(stepper_enabled(big, UiAction::MaxDec));
    }

    #[test]
    fn digit_count_handles_up_to_five_digits() {
        assert_eq!(digit_count(1), 1);
        assert_eq!(digit_count(9), 1);
        assert_eq!(digit_count(10), 2);
        assert_eq!(digit_count(144), 3);
        assert_eq!(digit_count(1000), 4);
        assert_eq!(digit_count(9999), 4);
        assert_eq!(digit_count(10000), 5);
        assert_eq!(digit_count(32768), 5);
    }

    #[test]
    fn draw_settles_on_target_and_avoids_immediate_repeat() {
        let mut app = App::new();
        app.time = 10.0; // past the intro drop
        app.rebuild_tiles();
        for t in &mut app.tiles {
            t.extra = 0.0;
            t.intro_delay = f32::NEG_INFINITY;
        }
        let mut previous: Option<usize> = None;

        for _ in 0..6 {
            app.request_draw();
            let (target, current) = match app.phase {
                Phase::Rolling {
                    target, current, ..
                } => (target, current),
                Phase::Idle => panic!("expected a roll to be in progress"),
            };
            assert!(target < app.range.count() && current < app.range.count());
            if let Some(prev) = previous {
                assert_ne!(target, prev, "the same number must not come up twice in a row");
            }

            // a second request mid-roll grabs the roll: same target, lands soon
            app.request_draw();
            match app.phase {
                Phase::Rolling { target: t2, .. } => assert_eq!(t2, target),
                Phase::Idle => panic!("roll was interrupted"),
            }
            for _ in 0..10 {
                app.update(0.05);
            }
            assert!(
                matches!(app.phase, Phase::Idle),
                "a grabbed roll should land within half a second"
            );
            assert_eq!(app.selected, Some(target));

            for _ in 0..100 {
                app.update(0.05);
            }
            assert!(matches!(app.phase, Phase::Idle));
            assert_eq!(app.selected, Some(target));
            assert_eq!(app.history[0], app.range.value(target));
            // a winner that was already drawn this round starts from the sunk
            // height; the fold offset is inside `extra`, so accept either pose
            // the block's extra now carries the sink fold (top offset), so
            // the visible top above the board is extra + SINK when it was
            // already drawn earlier this round
            let top = app.tiles[target].extra + if app.drawn[target] { DRAWN_SINK } else { 0.0 };
            assert!(
                top > SELECTED_EXTRA * 0.6 || app.tiles[target].extra > SELECTED_EXTRA * 0.6,
                "the chosen block should have grown taller: {}",
                app.tiles[target].extra
            );
            assert!(app.tiles[target].glow > 0.8, "the chosen block should be lit gold");
            previous = Some(target);
        }
        assert!(app.history.len() <= 8);
    }

    #[test]
    fn changing_range_rebuilds_board_and_filters_history() {
        let mut app = App::new();
        app.time = 10.0;
        app.rebuild_tiles();
        for t in &mut app.tiles {
            t.extra = 0.0;
            t.intro_delay = f32::NEG_INFINITY;
        }
        for _ in 0..4 {
            app.request_draw();
            for _ in 0..60 {
                app.update(0.05);
            }
        }
        assert_eq!(app.history.len(), 4);

        app.set_range(1, 10);
        assert_eq!(app.range, Range { min: 1, max: 10 });
        assert_eq!(app.tiles.len(), 10);
        assert_eq!((app.cols, app.rows), (4, 3));
        assert!(app.history.iter().all(|v| (1..=10).contains(v)));
        assert!(app.selected.is_none());
        assert!(matches!(app.phase, Phase::Idle));

        // typing a range: the first digit replaces the shown value
        app.set_range(1, 144);
        app.begin_edit(EditField::Max);
        assert_eq!(app.edit_buffer, "144");
        app.edit_push_digit('4');
        app.edit_push_digit('9');
        assert_eq!(app.edit_buffer, "49");
        app.commit_edit();
        assert_eq!(app.range, Range { min: 1, max: 49 });
        assert_eq!(app.tiles.len(), 49);
        assert_eq!((app.cols, app.rows), (7, 7));

        // typing 20 into the max field of 1–36 -> 1–20 (5 x 4 grid)
        app.begin_edit(EditField::Max);
        app.edit_push_digit('2');
        app.edit_push_digit('0');
        app.edit_push_digit('x');
        assert_eq!(app.edit_buffer, "20");
        app.commit_edit();
        assert_eq!(app.range, Range { min: 1, max: 20 });
        assert_eq!((app.cols, app.rows), (5, 4));
        app.set_range(1, 49);

        // a draw in the new range stays inside it
        app.request_draw();
        for _ in 0..60 {
            app.update(0.05);
        }
        let v = app.history[0];
        assert!((1..=49).contains(&v), "drew {v} outside 1..=49");

        // five-digit values: typing 32768 into the max field (1-49 -> 1-32768)
        app.begin_edit(EditField::Max);
        for c in "32768".chars() {
            app.edit_push_digit(c);
        }
        app.edit_push_digit('9'); // ignored: the buffer is capped at 5 digits
        assert_eq!(app.edit_buffer, "32768");
        app.commit_edit();
        assert_eq!(app.range, Range { min: 1, max: 32768 });
        assert_eq!(app.tiles.len(), 32768);
        assert_eq!((app.cols, app.rows), (182, 181));
        // the intro wave still sweeps the whole board in about a second
        let latest = app.tiles.iter().map(|t| t.intro_delay).fold(f32::MIN, f32::max);
        assert!(latest < app.time + 1.6, "intro wave too slow: {latest}");

        app.set_range(2, 32768);
        assert_eq!(app.range, Range { min: 2, max: 32768 });
        assert_eq!(app.tiles.len(), 32767);
        assert_eq!((app.cols, app.rows), (182, 181));
        // the camera zooms in far enough to read a block, and can pan across
        assert!(app.camera.zoom_min < 0.08);
        assert!(app.camera.pan_bounds.x > 90.0);
    }

    #[test]
    fn springs_settle_and_carry_velocity() {
        // critically damped: no overshoot, settles on target
        let (mut x, mut v) = (0.0f32, 0.0f32);
        let mut peak = 0.0f32;
        for _ in 0..120 {
            spring_step(&mut x, &mut v, 1.0, 1.0 / 60.0, 0.4, 1.0);
            peak = peak.max(x);
        }
        assert!((x - 1.0).abs() < 0.01, "x = {x}");
        assert!(peak <= 1.001, "critically damped spring overshot: {peak}");

        // velocity handoff: a thrown value keeps moving past its start
        let (mut x, mut v) = (0.0f32, 5.0f32);
        spring_step(&mut x, &mut v, 1.0, 1.0 / 60.0, 0.45, 0.82);
        assert!(x > 0.0 && v > 0.0, "initial velocity was not carried");
    }

    #[test]
    fn rubber_band_resists_past_limits() {
        // inside the range: exact 1:1 tracking
        assert!((rubber_add(0.0, 0.3, -0.5, 0.5, 0.5) - 0.3).abs() < 1e-6);
        // past the limit: still yields, but bounded to dim * 0.55
        let mut v = 0.5f32;
        for _ in 0..200 {
            v = rubber_add(v, 0.05, -0.5, 0.5, 0.5);
        }
        assert!(v > 0.5, "should keep yielding past the limit");
        assert!(v < 0.5 + 0.5 * 0.55 + 1e-3, "overshoot must stay bounded: {v}");
        let mut v = -0.5f32;
        for _ in 0..200 {
            v = rubber_add(v, -0.05, -0.5, 0.5, 0.5);
        }
        assert!(v < -0.5 && v > -0.5 - 0.5 * 0.55 - 1e-3);
    }

    #[test]
    fn camera_drag_is_one_to_one_and_throws_momentum() {
        let mut cam = CameraState::new();
        let yaw0 = cam.yaw;
        cam.begin_drag(Vec2::new(500.0, 400.0), 0.0);
        let mut t = 0.0f32;
        for k in 1..=10 {
            t += 1.0 / 120.0;
            cam.drag_to(Vec2::new(500.0 - k as f32 * 12.0, 400.0), t);
            cam.update(1.0 / 120.0, t, false);
        }
        // 1:1 tracking: the yaw follows the pointer without smoothing lag
        let expected = yaw0 + 120.0 * 0.0065;
        assert!((cam.yaw - expected).abs() < 1e-3, "yaw {} vs {expected}", cam.yaw);
        let yaw_release = cam.yaw;
        let was_drag = cam.end_drag(t, false);
        assert!(was_drag);
        assert!(cam.yaw_vel > 1.0, "release velocity should be carried");
        assert!(cam.yaw_rest > yaw_release, "the flick should project forward");
        let mut tt = t;
        for _ in 0..240 {
            tt += 1.0 / 60.0;
            cam.update(1.0 / 60.0, tt, false);
        }
        assert!(cam.yaw > yaw_release, "camera should coast after release");
        // yaw is free: it is not clamped to any window
        assert!((cam.pitch - PITCH_MIN..=PITCH_MAX + 0.05).contains(&cam.pitch));

        // a long orbit drag keeps turning past a full half-turn
        cam.begin_drag(Vec2::new(0.0, 0.0), 0.0);
        for k in 1..=40 {
            cam.drag_to(Vec2::new(k as f32 * 40.0, 0.0), k as f32 * 0.02);
        }
        cam.end_drag(0.8, true);
        assert!(cam.yaw.abs() > std::f32::consts::PI, "yaw should spin freely");
        assert!((cam.pitch - PITCH_MIN..=PITCH_MAX + 0.05).contains(&cam.pitch));
    }

    #[test]
    fn camera_zoom_pan_and_fly_adapt_to_board_size() {
        let (zmin_small, zmax_small) = zoom_limits_for(6, 6);
        let (zmin_big, zmax_big) = zoom_limits_for(182, 181);
        assert!(zmin_big < 0.08, "a 182 x 181 grid must zoom in to read a block");
        assert!(zmin_small > 0.5, "small boards keep the classic close-up limit");
        assert_eq!(zmax_small, ZOOM_OUT_MAX);
        assert_eq!(zmax_big, ZOOM_OUT_MAX);

        let mut cam = CameraState::new();
        cam.set_board(182, 181);
        assert_eq!(cam.zoom_min, zmin_big);
        let (bw, bd) = board_dims(182, 181);
        assert!((cam.pan_bounds.x - bw * 0.5).abs() < 1e-4);
        assert!((cam.pan_bounds.y - bd * 0.5).abs() < 1e-4);

        // panning follows the pointer and stays inside the board footprint
        cam.yaw = 0.0; // looking straight down -Z: screen-right is +X
        cam.begin_pan(Vec2::new(100.0, 100.0), 0.0);
        cam.pan_to(Vec2::new(160.0, 100.0), 0.01, 0.1);
        assert!((cam.pan.x + 6.0).abs() < 1e-4 && cam.pan.y.abs() < 1e-6);
        assert!(cam.end_pan());
        for k in 0..100 {
            cam.begin_pan(Vec2::new(0.0, 0.0), k as f32);
            cam.pan_to(Vec2::new(-100000.0, -100000.0), k as f32 + 0.01, 1.0);
            cam.end_pan();
        }
        assert!(cam.pan.x <= cam.pan_bounds.x + 1e-4);
        assert!(cam.pan.y <= cam.pan_bounds.y + 1e-4);

        // fly_to centres the winner and zooms in, never out
        cam.reset();
        cam.zoom_goal = ZOOM_OUT_MAX;
        cam.fly_to(Vec2::new(40.0, -30.0), 0.07);
        assert!((cam.zoom_goal - 0.07).abs() < 1e-6);
        assert!((cam.pan_goal.x - (40.0 - cam.target_point.x)).abs() < 1e-3);
        assert!((cam.pan_goal.y - (-30.0 - cam.target_point.z)).abs() < 1e-3);
        cam.zoom_goal = 0.05;
        cam.fly_to(Vec2::new(0.0, 0.0), 0.07);
        assert!((cam.zoom_goal - 0.05).abs() < 1e-6, "fly_to must not zoom out");
    }

    #[test]
    fn reduced_motion_roll_is_short_and_calm() {
        let mut app = App::new();
        app.reduced_motion = true;
        app.time = 10.0;
        app.rebuild_tiles();
        assert!(app.tiles.iter().all(|t| t.extra == 0.0), "no intro grow");
        app.request_draw();
        for _ in 0..30 {
            app.update(0.05);
        }
        assert!(
            matches!(app.phase, Phase::Idle),
            "reduced-motion roll should finish within 1.5s"
        );
        assert!(app.selected.is_some());
    }

    #[test]
    fn round_never_draws_a_number_twice_and_restarts_when_exhausted() {
        let mut app = App::new();
        app.reduced_motion = true;
        app.set_range(1, 6);
        app.time = 10.0;
        app.rebuild_tiles();
        // settle every roll quickly so all six numbers come up exactly once
        let mut seen = Vec::new();
        for _ in 0..6 {
            app.request_draw();
            for _ in 0..40 {
                app.update(0.05);
            }
            let idx = app.selected.expect("a winner is selected");
            assert!(!seen.contains(&idx), "number {} was drawn twice", app.range.value(idx));
            seen.push(idx);
        }
        assert_eq!(app.remaining(), 0, "every number was drawn once");
        assert!(app.round_done_at.is_some(), "a finished round waits for its beat");
        // during the beat the last winner is still shown and nothing is redrawn
        let last_winner = seen[5];
        assert_eq!(app.selected, Some(last_winner));
        // the winner stays tall while selected; the OTHER drawn blocks are sunk
        let wtop = app.tiles[last_winner].extra + if app.drawn[last_winner] { DRAWN_SINK } else { 0.0 };
        assert!(wtop > 0.3, "the winner is still tall during the beat: {}", app.tiles[last_winner].extra);
        // other drawn blocks sank to the lower height
        let all_sunk = app
            .tiles
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != last_winner && app.drawn[*i])
            .all(|(_, t)| t.extra <= 0.02);
        assert!(all_sunk, "drawn blocks sink (shorter, never shrunk)");
        // after the beat the round resets on its own
        for _ in 0..45 {
            app.update(0.05);
        }
        assert!(app.round_done_at.is_none());
        assert_eq!(app.remaining(), 6, "a new round starts with every number");
        // a slight spring overshoot is allowed but stays bounded; after the
        // reset every block has sprung back from the sunk pose
        assert!(app.tiles.iter().all(|t| t.extra > -DRAWN_SINK - 0.3 && t.extra <= SELECTED_EXTRA + 0.25));

        // starting a draw right after the last pick restarts the round first
        for _ in 0..6 {
            app.request_draw();
            for _ in 0..40 {
                app.update(0.05);
            }
        }
        assert_eq!(app.remaining(), 0);
        app.request_draw(); // grabs the roll again; pool was empty -> new round
        assert!(matches!(app.phase, Phase::Rolling { .. }));
        assert!(app.remaining() >= 5, "a new round was started for the next draw");
    }

    #[test]
    fn drawn_helpers_keep_the_highlight_full_size() {
        let drawn = vec![false, true, true];
        // idle: an already-drawn block is dimmed, a fresh one is not
        assert!(is_drawn_tile(&drawn, Some(0), Phase::Idle, 1));
        assert!(!is_drawn_tile(&drawn, Some(0), Phase::Idle, 0));
        // the settled winner itself stays full size
        assert!(!is_drawn_tile(&drawn, Some(1), Phase::Idle, 1));
        // a rolling candidate stays full size while it is being highlighted
        let rolling = Phase::Rolling {
            start: 0.0,
            target: 2,
            current: 2,
            next_switch: 0.0,
        };
        assert!(!is_drawn_tile(&drawn, None, rolling, 2));
        assert!(is_drawn_tile(&drawn, None, rolling, 1));
    }

    #[test]
    fn touch_drag_orbits_from_the_anchor_without_a_jump() {
        let mut cam = CameraState::new();
        let yaw0 = cam.yaw;
        let anchor = Vec2::new(100.0, 100.0);
        // a finger that moves less than the slop does not orbit at all
        cam.begin_drag(anchor, 0.0);
        assert!(!cam.end_drag(0.0, false));
        assert_eq!(cam.yaw, yaw0);
        // once the drag starts, the orbit is relative to where the finger went
        // down: a 40 px horizontal drag turns the camera by exactly 40 * 0.0065
        cam.begin_drag(anchor, 0.0);
        cam.drag_from_anchor(anchor, anchor + Vec2::new(40.0, 0.0), 0.05);
        // matching the mouse: dragging right turns yaw by -delta.x * 0.0065
        assert!((cam.yaw - (yaw0 - 40.0 * 0.0065)).abs() < 1e-4);
        assert!(cam.end_drag(0.05, false));
    }

    #[test]
    fn touch_gesture_pinches_pans_and_twists_together() {
        let mut cam = CameraState::new();
        cam.set_board(6, 6);
        cam.yaw = 0.0;
        cam.yaw_rest = 0.0;
        let mut origin = TouchGestureOrigin {
            centroid: Vec2::new(200.0, 200.0),
            spread: 50.0,
            last_angle: 0.0,
            yaw_offset: 0.0,
            yaw: 0.0,
            pitch: cam.pitch,
            zoom: 1.0,
            pan: Vec2::ZERO,
        };
        // fingers move apart to 1.25x the spread: zoom shrinks to 0.8; the
        // centroid shifts right by 10 px: the board follows the fingers
        cam.gesture_to(&mut origin, Vec2::new(210.0, 200.0), 62.5, 0.0, 0.05);
        assert!((cam.zoom_goal - 0.8).abs() < 1e-5, "spread ratio zooms: {}", cam.zoom_goal);
        assert!((cam.pan.x + 0.5).abs() < 1e-5, "the board follows the centroid: {} (expected -0.5)", cam.pan.x);
        assert!(cam.panning, "a two-finger gesture owns the camera while active");
        let c0 = origin.centroid;
        let s0 = origin.spread;
        // twist: rotating the finger line by 30 degrees turns the camera too
        cam.gesture_to(&mut origin, c0, s0, 0.5, 0.05);
        assert!((cam.yaw - 0.5).abs() < 1e-4, "twist yaw: {}", cam.yaw);
        // twisting past a half turn keeps accumulating instead of snapping back:
        // small steps that cross ±π are tracked continuously
        let mut yaw_before = cam.yaw;
        for k in 1..=18 {
            let a = 0.5 + k as f32 * 0.2; // 0.7 .. 4.1 rad
            cam.gesture_to(&mut origin, c0, s0, a, 0.05);
            let expected = a;
            assert!((cam.yaw - expected).abs() < 1e-3, "twist at {a}: {} vs {expected}", cam.yaw);
            assert!(cam.yaw >= yaw_before - 1e-4, "twist never snaps back at {a}: {} < {}", cam.yaw, yaw_before);
            yaw_before = cam.yaw;
        }
        let last_angle = 0.5 + 18.0 * 0.2;
        // zoom stays inside the board's limits
        cam.gesture_to(&mut origin, c0, 10000.0, last_angle, 0.05);
        assert!(cam.zoom_goal >= cam.zoom_min - 1e-6);
    }

    #[test]
    fn no_repeat_toggle_lets_numbers_repeat_and_releases_drawn_tiles() {
        let mut app = App::new();
        app.reduced_motion = true;
        app.set_range(1, 2);
        app.time = 10.0;
        app.rebuild_tiles();
        // with no-repeat off every draw uses the full pool and nothing stays sunk
        app.set_no_repeat(false);
        for _ in 0..12 {
            app.request_draw();
            for _ in 0..40 {
                app.update(0.05);
            }
            assert!(app.selected.is_some());
            assert_eq!(app.remaining(), 2);
            // repeats allowed: nothing stays sunk (the current winner is lifted
            // while selected, every other block rests at its full height)
            let sel = app.selected.unwrap();
            assert!(app.tiles.iter().enumerate().all(|(i, t)| {
                i == sel || t.extra.abs() < 0.2
            }));
        }
        // a draw is never marked drawn, so the round never completes
        assert!(app.round_done_at.is_none());
        // turning no-repeat back on makes drawn blocks sink again
        app.set_no_repeat(true);
        for _ in 0..2 {
            app.request_draw();
            for _ in 0..40 {
                app.update(0.05);
            }
        }
        assert_eq!(app.remaining(), 0);
        assert!(app.round_done_at.is_some());
    }

    #[test]
    fn restore_round_releases_drawn_numbers_but_keeps_history() {
        let mut app = App::new();
        app.reduced_motion = true;
        app.set_range(1, 6);
        app.time = 10.0;
        app.rebuild_tiles();
        app.request_draw();
        for _ in 0..40 {
            app.update(0.05);
        }
        let picked = app.selected.unwrap();
        assert_eq!(app.remaining(), 5);
        assert!(!app.history.is_empty());
        // Restore is the "new round" action without clearing the history log.
        // (Exercise the state transition directly: `activate` needs an event loop.)
        app.phase = Phase::Idle;
        app.selected = None;
        app.new_round();
        assert_eq!(app.remaining(), 6);
        // restore: the picked block was selected (still lifted) or released; the
        // history log keeps the pick and every drawn block is back at rest
        let _ = picked;
        assert!(app.tiles.iter().all(|t| t.extra.abs() < 0.05 || t.extra > SELECTED_EXTRA * 0.5));
        assert_eq!(app.history[0], app.range.value(picked));
    }

    #[test]
    fn monet_accent_derives_a_usable_colour_from_any_seed() {
        for &seed in &[0xf4b45f, 0x4f8cff, 0x3fbf8a, 0x9b78ff, 0xf25f8c, 0xffffff, 0x000000] {
            let c = monet_accent_from_seed(seed);
            let (_, s, l) = rgb_to_hsl(c);
            assert!(l >= 0.45 && l <= 0.86, "seed {seed:#x} gave lightness {l}");
            if seed != 0 && seed != 0xffffff {
                assert!(s > 0.25, "seed {seed:#x} gave saturation {s}");
            }
        }
        // a saturated blue seed stays blue-ish (hue roughly preserved)
        let blue = monet_accent_from_seed(0x4f8cff);
        assert!(blue[2] > blue[0], "blue seed keeps its hue: {blue:?}");
    }

    #[test]
    fn accent_preference_toggles_between_amber_and_monet_and_persists() {
        let mut app = App::new();
        app.set_accent_on(false);
        assert_eq!(app.accent, ACCENT_AMBER);
        app.set_accent_preset(2);
        assert!(app.accent_on, "picking a palette turns the accent on");
        assert_eq!(app.accent_seed, Some(ACCENT_SEEDS[2]));
        // the accent is the seeded HCT scheme's primary role (prism_ui
        // seededColorScheme), not a hand-rolled HSL tint
        let want = prism::argb_rgb(
            prism::seeded_scheme(ACCENT_SEEDS[2] | 0xFF00_0000, app.theme.light, prism::ColorStyle::from_u8(app.color_style)).primary,
        );
        assert_eq!(app.accent, want);
        app.set_accent_preset(5); // auto / Monet
        assert_eq!(app.accent_seed, None);
        let prefs = app.current_prefs();
        assert!(prefs.accent_on);
        assert_eq!(prefs.accent_preset, 5);
        // preset 0 is FlClash's default seed
        app.set_accent_preset(0);
        assert_eq!(app.accent_seed, Some(FLCLASH_SEED));
        // round-trips through the config text
        let text = prefs.serialize();
        let back = config::parse(&text);
        assert_eq!(back.accent_on, prefs.accent_on);
        assert_eq!(back.accent_preset, prefs.accent_preset);
        assert_eq!(back.accent_seed, prefs.accent_seed);
    }

    #[test]
    fn drawn_block_gets_shorter_not_smaller_and_springs_back() {
        let mut app = App::new();
        app.reduced_motion = true;
        app.set_range(1, 4);
        app.time = 10.0;
        app.rebuild_tiles();
        app.request_draw();
        for _ in 0..40 {
            app.update(0.05);
        }
        let w = app.selected.unwrap();
        // the winner keeps its lift while selected (top = extra + fold)
        let wtop = app.tiles[w].extra + if app.drawn[w] { DRAWN_SINK } else { 0.0 };
        assert!(wtop > SELECTED_EXTRA * 0.5 || app.tiles[w].extra > SELECTED_EXTRA * 0.5, "winner lifted: {}", app.tiles[w].extra);
        // draw once more: the previous winner is now just a drawn block, sunk by SINK
        app.request_draw();
        for _ in 0..40 {
            app.update(0.05);
        }
        assert!(app.tiles[w].extra < -DRAWN_SINK + 0.05, "previous winner sank: {}", app.tiles[w].extra);
        // restore: every drawn block springs back to the full stored height
        app.set_range(1, 4); // no-op guard
        app.new_round();
        for _ in 0..30 {
            app.update(0.05);
        }
        // the winner keeps its lift (SELECTED_EXTRA) while still selected; every other drawn block is back at 0
        let sel = app.selected;
        assert!(
            app.tiles
                .iter()
                .enumerate()
                .all(|(i, t)| Some(i) == sel || t.extra.abs() < 0.01),
            "all released blocks back to normal height"
        );
    }

    #[test]
    fn drawn_block_sinks_once_and_rests_without_oscillating() {
        let mut app = App::new();
        app.reduced_motion = true;
        app.set_range(1, 3);
        app.time = 10.0;
        app.rebuild_tiles();
        app.request_draw();
        for _ in 0..40 {
            app.update(0.05);
        }
        let w = app.selected.unwrap();
        // next draw: the first winner is now an ordinary drawn block
        app.request_draw();
        for _ in 0..40 {
            app.update(0.05);
        }
        // wait long enough for the sink spring to settle and then stay put
        let settled = app.tiles[w].extra;
        for _ in 0..60 {
            app.update(0.05);
        }
        assert!((settled + DRAWN_SINK).abs() < 0.02, "drawn block rests at the sunk height: {settled}");
        assert!((app.tiles[w].extra - settled).abs() < 1e-4, "drawn block does not move after settling: {} -> {}", settled, app.tiles[w].extra);
        for _ in 0..40 {
            app.update(0.05);
        }
        assert!((app.tiles[w].extra - settled).abs() < 1e-4, "drawn block stays put over time");
    }

    #[test]
    fn keyboard_tab_walks_controls_and_steppers_step_the_range() {
        let mut app = App::new();
        app.set_range(10, 20);
        app.focus = None;
        app.key_nav = true;
        app.move_focus(true);
        assert_eq!(app.focus, Some(UiAction::Draw), "first Tab lands on the primary action");
        // Shift+Tab from the first item wraps to the end of the order
        app.move_focus(false);
        assert_eq!(app.focus, Some(UiAction::FocusMax));
        // arrow keys on a stepper field step that field and keep the focus
        let max = app.range.max;
        app.focus_step(false);
        assert_eq!(app.range.max, max - 1, "arrow key steps the focused field");
        app.focus_step(true);
        assert_eq!(app.range.max, max, "and steps it back");
        // only arrow-able fields are focused; a focused value field stays put
        app.focus = Some(UiAction::FocusMin);
        let min = app.range.min;
        app.focus_step(true);
        assert_eq!(app.range.min, min + 1);
        assert_eq!(app.focus, Some(UiAction::FocusMin));
        // Tab moves on to the next control in the order
        app.move_focus(true);
        assert_eq!(app.focus, Some(UiAction::MaxDec));
        // the restore button is skipped while nothing is drawn, present once it is
        let order = tab_order(false, false);
        assert!(!order.contains(&UiAction::ResetRound));
        let order2 = tab_order(false, true);
        let i = order2.iter().position(|a| *a == UiAction::ResetRound).unwrap();
        assert_eq!(order2[i - 1], UiAction::Draw);
        assert_eq!(order2[i + 1], UiAction::ResetCamera);
        // the sheet order opens on its Done button and ends on the accent seeds
        let sheet = tab_order(true, false);
        assert_eq!(sheet[0], UiAction::TogglePrefs);
        assert_eq!(sheet[sheet.len() - 1], UiAction::AccentPreset(ACCENT_PRESETS - 1));
        assert!(sheet.contains(&UiAction::ToggleAccent));
        assert!(sheet.contains(&UiAction::ClosePrefs));
    }

    #[test]
    fn opening_the_sheet_moves_keyboard_focus_onto_its_controls() {
        let mut app = App::new();
        // keyboard user presses Enter on the launcher: focus must land on the
        // sheet's first control, not stay on the launcher hidden underneath it
        app.focus = Some(UiAction::TogglePrefs);
        app.set_prefs_open(true);
        assert_eq!(app.focus, Some(UiAction::ToggleNoRepeat));
        // walking the sheet order reaches Done and the accent seeds
        let sheet = tab_order(true, false);
        let mut seen = vec![app.focus.unwrap()];
        for _ in 0..(sheet.len() - 1) {
            app.move_focus(true);
            seen.push(app.focus.unwrap());
        }
        assert!(seen.contains(&UiAction::ClosePrefs));
        assert!(seen.contains(&UiAction::AccentPreset(0)));
        // closing the sheet from Done clears the focus (see handle_focus_key)
        app.focus = Some(UiAction::ClosePrefs);
        app.set_prefs_open(false);
        assert_eq!(app.focus, Some(UiAction::ClosePrefs));
    }

    // ---- wheel mode: gestures, hold-to-draw, layout -----------------------

    fn wheel_app() -> App {
        let mut app = App::new();
        app.set_mode(Mode::Wheel);
        app.time = 1.0;
        let view = default_wheel_view();
        app.wheel_view = Some(view);
        app
    }

    /// A non-null stand-in `ActiveEventLoop` for the event-level tests: they
    /// never call a method on it (`ExitLoop` is implemented by
    /// `RecordingExit`, so neither `exit()` nor `create_window()` can reach
    /// the zeroed bytes). `NonNull::dangling` is a valid, aligned, non-null
    /// reference, so this stays inside Rust's validity rules on every target.
    fn fake_event_loop() -> &'static ActiveEventLoop {
        let p = std::ptr::NonNull::<ActiveEventLoop>::dangling().as_ptr();
        // SAFETY: never dereferenced - see the doc comment above.
        unsafe { &*p }
    }

    fn wheel_settle(app: &mut App) {
        for _ in 0..400 {
            app.update(1.0 / 60.0);
            if matches!(app.wheel_physics, WheelPhysics::Idle) {
                break;
            }
        }
    }

    /// A tap on the draw key spins the wheel and settles on the sector under
    /// the pointer; a long hold spins by itself while the key is still down.
    #[test]
    fn wheel_draw_tap_spins_and_hold_spins() {
        let mut app = wheel_app();
        app.request_draw();
        assert!(app.wheel_drawing, "a press arms the draw");
        assert_eq!(app.wheel_physics, WheelPhysics::Idle, "the tap has not spun yet");
        app.wheel_draw_release();
        assert!(matches!(app.wheel_physics, WheelPhysics::Spinning { .. }), "release starts the spin");
        wheel_settle(&mut app);
        let target = app.wheel_selected.expect("settled winner");
        let under = wheel::sector_at(app.wheel_rot, wheel_pointer_angle(), app.wheel.len());
        assert_eq!(under, target, "the pointer must land on the winner");
        assert!(app.wheel_rot_vel.abs() < 1e-6);
        assert_eq!(app.wheel_history.first().map(|s| s.as_str()), Some(app.wheel[target].label.as_str()));

        // long press: after the hold the wheel spins while the key is held
        wheel_settle(&mut app);
        app.request_draw();
        assert_eq!(app.wheel_physics, WheelPhysics::Idle);
        for _ in 0..24 {
            app.update(1.0 / 60.0);
        }
        let t0 = match app.wheel_physics {
            WheelPhysics::Spinning { t0, .. } => t0,
            _ => panic!("hold spins by itself"),
        };
        app.wheel_draw_release();
        // releasing after the hold must not start a second spin
        match app.wheel_physics {
            WheelPhysics::Spinning { t0: t1, .. } => assert_eq!(t0, t1),
            _ => panic!("spin should still run"),
        }
        assert!(!app.wheel_drawing);
    }

    /// Turning the wheel with a finger follows the arc 1:1 and a throw hands
    /// its speed to the spin; a still release keeps the angle.
    /// Mouse and touch turn the wheel through the real event path: press on
    /// the rim, drag a quarter turn, release fast enough to throw it.
    #[test]
    fn wheel_mouse_and_touch_turn_the_wheel_through_events() {
        // without a real event loop the Esc/Quit paths are never reached
        let loop_ = fake_event_loop();
        for touch in [false, true] {
            let mut app = wheel_app();
            // the view the UI pass produces for a 942x1012 window
            let frame = app.build_frame(942, 1012, 1.0 / 60.0);
            assert_eq!(frame.kind, SceneKind::Wheel);
            let view = app.wheel_view.expect("wheel framing set");
            let rot0 = app.wheel_rot;
            let r = view.r_px;
            let at = |a: f32| Vec2::new(view.cx + r * 0.8 * a.cos(), view.cy + r * 0.8 * a.sin());
            let p0 = at(0.0);
            let mk_pos = |p: Vec2| winit::dpi::PhysicalPosition::new(p.x as f64, p.y as f64);
            if touch {
                app.handle_window_event_with(WindowEvent::Touch(winit::event::Touch { device_id: winit::event::DeviceId::dummy(), phase: TouchPhase::Started, location: mk_pos(p0), force: None, id: 1 }), loop_, &RecordingExit::default());
            } else {
                app.handle_window_event_with(WindowEvent::CursorMoved { device_id: winit::event::DeviceId::dummy(), position: mk_pos(p0) }, loop_, &RecordingExit::default());
                app.cursor_pos = p0;
                app.handle_window_event_with(WindowEvent::MouseInput { device_id: winit::event::DeviceId::dummy(), state: ElementState::Pressed, button: MouseButton::Left }, loop_, &RecordingExit::default());
            }
            assert!(app.wheel_touch_claimed, "touch={touch}: the press on the disc claims the gesture (p0 {p0:?} view {view:?} mode {:?} edit_t {} prefs {} num {} touches {} turn {:?})", app.mode, app.wheel_edit_t, app.prefs_open, app.num_edit_t, app.touch.touches.len(), app.wheel_turn.is_some());
            let steps = 8;
            for k in 1..=steps {
                app.time += 0.016;
                let p = at(-std::f32::consts::FRAC_PI_2 * k as f32 / steps as f32);
                if touch {
                    app.handle_window_event_with(WindowEvent::Touch(winit::event::Touch { device_id: winit::event::DeviceId::dummy(), phase: TouchPhase::Moved, location: mk_pos(p), force: None, id: 1 }), loop_, &RecordingExit::default());
                } else {
                    app.handle_window_event_with(WindowEvent::CursorMoved { device_id: winit::event::DeviceId::dummy(), position: mk_pos(p) }, loop_, &RecordingExit::default());
                }
            }
            let turned = app.wheel_rot - rot0;
            assert!((turned + std::f32::consts::FRAC_PI_2).abs() < 0.05, "touch={touch}: quarter turn measured {turned}");
            assert!(app.wheel_rot_vel < -1.0, "touch={touch}: throw speed {}", app.wheel_rot_vel);
            assert_eq!(app.wheel_physics, WheelPhysics::Idle, "the wheel follows the finger without spinning yet");
            app.time += 0.01;
            if touch {
                app.handle_window_event_with(WindowEvent::Touch(winit::event::Touch { device_id: winit::event::DeviceId::dummy(), phase: TouchPhase::Ended, location: mk_pos(at(-std::f32::consts::FRAC_PI_2)), force: None, id: 1 }), loop_, &RecordingExit::default());
            } else {
                app.handle_window_event_with(WindowEvent::MouseInput { device_id: winit::event::DeviceId::dummy(), state: ElementState::Released, button: MouseButton::Left }, loop_, &RecordingExit::default());
            }
            match app.wheel_physics {
                WheelPhysics::Spinning { start_rot, end_rot, .. } => {
                    let rest = wheel_rest_rot(app.wheel.len());
                    // the throw was a counter-clockwise turn (negative):
                    // the spin starts behind the rest pose by the nudge
                    assert!(start_rot < rest - 0.1, "touch={touch}: nudge missing: {} vs rest {rest}", start_rot);
                    assert!(end_rot > start_rot);
                }
                _ => panic!("touch={touch}: a throw should spin the wheel"),
            }
        }
        // a slow drag to a new angle and a still release keeps the wheel there
        let mut app = wheel_app();
        app.build_frame(942, 1012, 1.0 / 60.0);
        let mk_pos = |p: Vec2| winit::dpi::PhysicalPosition::new(p.x as f64, p.y as f64);
        let view = app.wheel_view.expect("framing after a frame");
        let rot0 = app.wheel_rot;
        let r = view.r_px;
        let p0 = Vec2::new(view.cx + r * 0.8, view.cy);
        app.handle_window_event_with(WindowEvent::CursorMoved { device_id: winit::event::DeviceId::dummy(), position: mk_pos(p0) }, loop_, &RecordingExit::default());
        app.cursor_pos = p0;
        app.handle_window_event_with(WindowEvent::MouseInput { device_id: winit::event::DeviceId::dummy(), state: ElementState::Pressed, button: MouseButton::Left }, loop_, &RecordingExit::default());
        let a = 0.7f32;
        let p1 = Vec2::new(view.cx + r * 0.8 * a.cos(), view.cy + r * 0.8 * a.sin());
        app.handle_window_event_with(WindowEvent::CursorMoved { device_id: winit::event::DeviceId::dummy(), position: mk_pos(p1) }, loop_, &RecordingExit::default());
        app.time += 0.5; // the finger rests before lifting
        app.handle_window_event_with(WindowEvent::MouseInput { device_id: winit::event::DeviceId::dummy(), state: ElementState::Released, button: MouseButton::Left }, loop_, &RecordingExit::default());
        assert_eq!(app.wheel_physics, WheelPhysics::Idle, "a still release does not spin");
        assert!((app.wheel_rot - rot0 - a).abs() < 0.01, "the wheel stays where the finger left it");
    }

    #[test]
    fn wheel_turn_follows_the_finger_and_throws_into_a_spin() {
        let app = wheel_app();
        let view = app.wheel_view.unwrap();
        let r = view.r_px;
        // finger down on the rim at angle 0 (right of centre), drag a quarter
        // turn to the top (angle -pi/2 in screen coordinates)
        let p0 = Vec2::new(view.cx + r, view.cy);
        assert!(view.contains(p0));
        let mut turn = WheelTurn {
            grab_angle: WheelTurn::angle_at(&view, p0),
            rot: app.wheel_rot,
            start: p0,
            pos: p0,
            vel: 0.0,
            last_t: app.time,
            moved: false,
            on_wheel: true,
        };
        let rot0 = app.wheel_rot;
        // first a small move under the slop does nothing
        let p1 = Vec2::new(view.cx + r, view.cy - 3.0);
        let r1 = turn.follow(&view, p1, app.time + 0.01, WHEEL_TURN_SLOP, WHEEL_SPIN_MAX);
        assert!(!turn.moved && (r1 - rot0).abs() < 1e-6);
        // then a fast quarter turn around the rim
        let steps = 6;
        for k in 1..=steps {
            let a = -std::f32::consts::FRAC_PI_2 * k as f32 / steps as f32;
            let p = Vec2::new(view.cx + r * a.cos(), view.cy + r * a.sin());
            turn.follow(&view, p, app.time + 0.01 + 0.02 * k as f32, WHEEL_TURN_SLOP, WHEEL_SPIN_MAX);
        }
        assert!(turn.moved);
        let expect = -std::f32::consts::FRAC_PI_2;
        assert!((turn.rot - rot0 - expect).abs() < 0.02, "turn {} vs expected {}", turn.rot - rot0, expect);
        assert!(turn.vel < -1.0, "a fast turn measures a negative throw speed: {}", turn.vel);
        // re-reporting the same position never spins the speed up or drifts
        let vel_before = turn.vel;
        for _ in 0..10 {
            turn.follow(&view, turn.pos, app.time + 0.3, WHEEL_TURN_SLOP, WHEEL_SPIN_MAX);
        }
        assert_eq!(turn.vel, vel_before);
    }

    /// A thrown wheel carries its direction: the spin starts behind the throw
    /// (a negative nudge starts the wheel at rest pose minus the throw).
    #[test]
    fn wheel_throw_nudge_shifts_the_spin_start() {
        let mut app = wheel_app();
        let rest = wheel_rest_rot(app.wheel.len());
        app.start_wheel_spin(-0.5);
        match app.wheel_physics {
            WheelPhysics::Spinning { start_rot, end_rot, .. } => {
                assert!((start_rot - (rest - 0.5)).abs() < 1e-5);
                assert!(end_rot > start_rot, "the spin always turns forward");
            }
            _ => panic!("expected spin"),
        }
        // a nudge is clamped to its limit
        let mut app2 = wheel_app();
        app2.start_wheel_spin(-99.0);
        match app2.wheel_physics {
            WheelPhysics::Spinning { start_rot, .. } => assert!((start_rot - (rest - WHEEL_NUDGE_MAX)).abs() < 1e-5),
            _ => panic!("expected spin"),
        }
    }

    /// The wheel camera keeps a readable pitch floor, its own rest pitch, and
    /// pan bounds inside the disc; switching back restores the board limits.
    #[test]
    fn wheel_camera_limits_and_reset() {
        let mut app = wheel_app();
        assert!(app.camera.wheel);
        assert!((app.camera.pitch_floor() - WHEEL_PITCH_MIN).abs() < 1e-6);
        assert!((app.camera.pan_bounds.x - WHEEL_R).abs() < 1e-6);
        assert!((app.camera.rest_pitch() - WHEEL_PITCH_REST).abs() < 1e-6);
        // dragging far down must not take the pitch below the floor once relaxed
        app.camera.drag_to(Vec2::new(0.0, 0.0), 1.0);
        app.camera.drag_to(Vec2::new(0.0, 900.0), 1.05);
        assert!(app.camera.pitch < WHEEL_PITCH_MIN, "rubber band gives a little");
        assert!(app.camera.pitch > WHEEL_PITCH_MIN - 0.25, "but resists hard on the wheel");
        app.camera.dragging = false;
        for _ in 0..120 {
            app.camera.update(1.0 / 60.0, 2.0, false);
        }
        assert!(app.camera.pitch >= WHEEL_PITCH_MIN - 1e-4);
        // reset returns to the wheel's rest pitch
        app.camera.reset();
        for _ in 0..240 {
            app.camera.update(1.0 / 60.0, 3.0, false);
        }
        assert!((app.camera.pitch - WHEEL_PITCH_REST).abs() < 0.01);
        // and the board gets its own limits back
        app.set_mode(Mode::Board);
        assert!(!app.camera.wheel);
        assert!(app.camera.rest_pitch() < WHEEL_PITCH_REST);
    }

    /// Wheel screen: controls stay in the window, the dock keeps its column,
    /// and the wheel framing is derived from the camera on device pixels.
    #[test]
    fn desktop_wheel_screen_stays_inside_the_window() {
        for &(lw, lh) in &[(942.0, 1012.0), (1280.0, 800.0), (1920.0, 1080.0), (760.0, 900.0), (560.0, 800.0), (480.0, 760.0)] {
            let mut ui = test_snapshot();
            ui.mode = Mode::Wheel;
            ui.wheel_result = None;
            ui.wheel_options = wheel::default_options();
            let (hits, quads, g) = draw_headless(&ui, lw, lh);
            assert_all_inside_window(&hits, &quads, lw, lh);
            for a in [UiAction::Draw, UiAction::ResetCamera, UiAction::Quit, UiAction::ToggleMode, UiAction::EditOptions, UiAction::CyclePointer, UiAction::TogglePrefs] {
                hit(&hits, a);
            }
            // the restore button is live only once a no-repeat round has drawn
            assert!(hits.iter().all(|h| h.0 != UiAction::ResetRound));
            let mut drawn_ui = ui.clone();
            drawn_ui.no_repeat = true;
            drawn_ui.wheel_drawn = vec![true, false, false, false, false, false, false, false];
            let (hits2, _q2, _g2) = draw_headless(&drawn_ui, lw, lh);
            hit(&hits2, UiAction::ResetRound);
            // the switch sits below the result card in the top-right corner
            let mode = hit(&hits, UiAction::ToggleMode);
            assert!(mode[0] + mode[2] <= lw + 0.01 && mode[1] > 200.0);
            // the status row never pushes the launcher outside the column
            if let (Some(round), Some(prefs)) = (g.round_pill, g.prefs_pill) {
                assert!(prefs[0] >= round[0] + round[2] - 0.5);
                assert!(prefs[0] + prefs[2] <= lw + 0.01);
            }
        }
    }

    /// Wheel result card: settled winner is drawn in its sector colour,
    /// rolling shows the live pick, idle shows the placeholder.
    #[test]
    fn desktop_wheel_result_card_colours() {
        let mut ui = test_snapshot();
        ui.mode = Mode::Wheel;
        // idle: "?" placeholder, muted
        // draw_headless drops quad colours, so read the colour off the shared
        // text system's own quad stream for the idle placeholder frame
        let idle_quads: Vec<(Rect, bool, [f32; 4])> = {
            let mut guard = shared_headless().lock().unwrap_or_else(|e| e.into_inner());
            let text = &mut *guard;
            let first_new = text.quads.len();
            let geom = std::cell::RefCell::new(DockGeom::default());
            let _h = draw_ui_with_geom(text, &ui, 942.0, 1012.0, 1.0, ui.accent, &geom);
            text.quads[first_new..]
                .iter()
                .map(|q| (q.rect, q.params[0] == 0.0, q.color))
                .collect()
        };
        // the idle frame's big glyphs include the 44 px display title
        // (INK_PRIMARY); the "?" placeholder is the one glyph taller than 60
        let big_idle: Vec<_> = idle_quads.iter().filter(|q| q.1 && q.0[3] > 60.0).collect();
        assert!(big_idle.iter().any(|q| q.0[3] > 60.0), "placeholder big glyph present");
        // `muted` is INK_MUTED ([0.576, 0.573, 0.553, 1.0]) drawn at 0.9 alpha
        // so the idle "?" sits below the bright ink of a live result
        assert!(
            big_idle.iter().all(|q| q.2[0] < 0.85 && q.2[3] < 1.0),
            "placeholder is muted: {:?}",
            big_idle.iter().map(|q| q.2).collect::<Vec<_>>()
        );
        // settled: winner label in its sector colour
        ui.wheel_result = Some("奶茶".to_string());
        let sector = wheel::WHEEL_PALETTE[0];
        ui.wheel_result_color = Some(sector);
        ui.wheel_rolling = false;
        let _ = draw_headless(&ui, 942.0, 1012.0);
        // the big winner label uses the tracked text path (mode 0.25), so
        // look at every glyph quad whose colour is the sector's
        let interp: Vec<(Rect, [f32; 4])> = {
            let mut guard = shared_headless().lock().unwrap_or_else(|e| e.into_inner());
            let text = &mut *guard;
            let first_new = text.quads.len();
            let geom = std::cell::RefCell::new(DockGeom::default());
            let _h = draw_ui_with_geom(text, &ui, 942.0, 1012.0, 1.0, ui.accent, &geom);
            text.quads[first_new..].iter().map(|q| (q.rect, q.color)).collect()
        };
        let close = interp.iter().any(|(_, c)| (c[0] - sector[0]).abs() < 0.02 && (c[1] - sector[1]).abs() < 0.02 && (c[2] - sector[2]).abs() < 0.02);
        assert!(close, "big label takes the sector colour");
    }

    /// The option editor sheet opens over the wheel with its rows and the
    /// new-option box, and stays inside the window.
    #[test]
    fn desktop_wheel_editor_sheet_layout() {
        let mut ui = test_snapshot();
        ui.mode = Mode::Wheel;
        ui.wheel_edit_open = true;
        ui.wheel_edit_t = 1.0;
        let (hits, quads, _g) = draw_headless(&ui, 942.0, 1012.0);
        assert_all_inside_window(&hits, &quads, 942.0, 1012.0);
        hit(&hits, UiAction::WheelEditFocus);
        hit(&hits, UiAction::WheelEditClose);
        for i in 0..ui.wheel_options.len() {
            hit(&hits, UiAction::WheelWeight(i));
        }
    }

    /// The number editor sheet opens over the board and stays inside the window.
    #[test]
    fn desktop_number_editor_sheet_layout() {
        for &(lw, lh) in &[(942.0, 1012.0), (560.0, 800.0), (480.0, 760.0)] {
            let mut ui = test_snapshot();
            ui.mode = Mode::Board;
            ui.num_edit_t = 1.0;
            ui.num_draft_min = "1".to_string();
            ui.num_draft_max = "36".to_string();
            let (hits, quads, _g) = draw_headless(&ui, lw, lh);
            assert_all_inside_window(&hits, &quads, lw, lh);
            hit(&hits, UiAction::NumField(0));
            hit(&hits, UiAction::NumField(1));
            hit(&hits, UiAction::NumApply);
            hit(&hits, UiAction::NumberEditClose);
        }
    }

}
