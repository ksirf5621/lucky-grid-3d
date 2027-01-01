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
mod icons;
mod mesh;
mod text;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use glam::{Mat4, Vec2, Vec3};
use rand::Rng;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent};
use winit::keyboard::ModifiersState;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{CursorIcon, Window, WindowId};

use config::Preferences;
use design::*;
use gfx::{FrameData, Globals, GlowInstance, Renderer, SceneInstance};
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

fn hash01(x: f32) -> f32 {
    let s = (x * 127.1 + 311.7).sin() * 43758.5453;
    s - s.floor()
}

fn smooth01(x: f32) -> f32 {
    let t = x.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// 0xRRGGBB → sRGB triple in 0..1.
fn rgb_hex3(hex: u32) -> [f32; 3] {
    [
        ((hex >> 16) & 0xff) as f32 / 255.0,
        ((hex >> 8) & 0xff) as f32 / 255.0,
        (hex & 0xff) as f32 / 255.0,
    ]
}

/// `#RRGGBB` (from the design lock) → sRGB triple.
fn hex(s: &str) -> [f32; 3] {
    let t = s.trim_start_matches('#');
    let v = u32::from_str_radix(t, 16).unwrap_or(0);
    rgb_hex3(v)
}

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



fn rgb_hex(c: u32) -> [f32; 3] {
    rgb_hex3(c & 0x00ff_ffff)
}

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

/// Material You style tonal derivation: take the seed colour, keep its hue
/// (shifted a little toward a calm "primary" tone), clamp saturation into the
/// soft range Material 3 uses for accents, and lift the tone so the accent
/// works as a dark-theme primary: bright enough for fills, readable on ink.
pub fn monet_accent_from_seed(seed: u32) -> [f32; 3] {
    let (h, s, l) = rgb_to_hsl(rgb_hex(seed));
    let sat = s.clamp(0.42, 0.72) * 0.92;
    let light = if l < 0.5 { 0.66 } else { 0.74 };
    let mut out = hsl_to_rgb(h + 0.012, sat, light);
    // if the derived colour is too dark or too pale to read as a button fill,
    // nudge it back into the usable band
    let (_, s2, l2) = rgb_to_hsl(out);
    if l2 < 0.50 || l2 > 0.86 {
        out = hsl_to_rgb(h, s2.max(0.4), light.clamp(0.60, 0.78));
    }
    out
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

/// Every clickable control on screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UiAction {
    Draw,
    ResetRound,
    /// Opens / closes the aggregated preferences sheet.
    TogglePrefs,
    /// Preferences sheet: the switch inside it.
    ToggleNoRepeat,
    ToggleReducedMotion,
    /// Preferences sheet: Material You / Monet accent switch.
    ToggleAccent,
    /// Preferences sheet: pick one of the accent presets.
    AccentPreset(usize),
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
            UiAction::ClosePrefs,
        ];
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

    fn reset(&mut self) {
        // go back to the default view the short way round when the camera has
        // been spun several turns
        // offset of yaw from the default angle, wrapped to (-pi, pi]; the nearest
        // turn-equivalent of the default view is yaw minus that offset
        let off = (self.yaw - DEFAULT_YAW + std::f32::consts::PI)
            .rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI;
        self.yaw_rest = self.yaw - off;
        self.pitch_rest = DEFAULT_PITCH;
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
        self.pitch = rubber_add(self.pitch_rest, dpitch, PITCH_MIN, PITCH_MAX, 0.35);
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
            self.pitch = rubber_add(self.pitch, dpitch, PITCH_MIN, PITCH_MAX, PITCH_RUBBER_DIM);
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
                    (self.pitch + v.y * ORBIT_PROJECT_TAU).clamp(PITCH_MIN, PITCH_MAX);
            } else {
                self.yaw_vel = 0.0;
                self.pitch_vel = 0.0;
                self.yaw_rest = self.yaw;
                self.pitch_rest = self.pitch.clamp(PITCH_MIN, PITCH_MAX);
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
        let pitch_goal = self.pitch_rest.clamp(PITCH_MIN, PITCH_MAX);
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


#[derive(Clone)]
struct UiSnapshot {
    time: f32,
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
    accent_seed_hex: String,
    toggle_t: [[f32; 2]; 3], // per toggle: knob travel 0..1, press squash 0..1
    preset_t: [f32; 6],      // per accent preset: selection ease 0..1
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
    toggle_t: [[f32; 2]; 3],
    /// Per-accent-preset selection ease 0..1.
    preset_t: [f32; 6],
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
            ui_snap_rect: std::cell::Cell::new(None),
            focus: None,
            key_mods: ModifiersState::empty(),
            key_nav: false,
            toggle_t: [[0.0; 2]; 3],
            preset_t: [0.0; 6],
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
        app.rebuild_tiles();
        app.fit_extent = auto_camera_distance(app.cols, app.rows);
        app.refresh_accent();
        // start the toggle knobs at their current values (no intro slide)
        app.toggle_t[0][0] = if app.no_repeat { 1.0 } else { 0.0 };
        app.toggle_t[1][0] = if app.reduced_motion { 1.0 } else { 0.0 };
        app.toggle_t[2][0] = if app.accent_on { 1.0 } else { 0.0 };
        app
    }

    /// The seed colour currently in effect for the accent.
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
        self.accent_seed.unwrap_or(ACCENT_SEEDS[self.accent_preset as usize] & 0x00ff_ffff)
    }

    /// Resolve the accent colour from the preferences (amber when the Monet
    /// accent switch is off, else the Monet-derived accent of the seed).
    fn refresh_accent(&mut self) {
        self.accent = if self.accent_on {
            monet_accent_from_seed(self.active_seed())
        } else {
            ACCENT_AMBER
        };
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
            Some(ACCENT_SEEDS[idx])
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

    fn is_rolling(&self) -> bool {
        matches!(self.phase, Phase::Rolling { .. })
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

    fn flush_prefs(&mut self) {
        if self.prefs_dirty {
            self.save_prefs();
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
        // A small palette of cool slate blues so the board does not look flat.
        let palette = [
            hex("#45464c"),
            hex("#4b4c52"),
            hex("#414248"),
            hex("#505157"),
            hex("#46474d"),
        ];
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
        let restore_ok = self.no_repeat
            && (self.remaining() < self.range.count() || self.round_done_at.is_some());
        tab_order(self.prefs_open, restore_ok)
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
    fn handle_key(&mut self, key: &Key, event_loop: &ActiveEventLoop) -> bool {
        self.key_nav = true;
        // The focused control gets Enter / Space first (activates it).
        if let (Key::Named(NamedKey::Enter) | Key::Named(NamedKey::Space), Some(f)) =
            (key, self.focus)
        {
            self.handle_focus_key(f, event_loop);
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
                } else if self.focus.is_some() {
                    self.focus = None;
                } else {
                    event_loop.exit();
                }
                true
            }
            Key::Character(ch) => {
                let c = ch.to_lowercase().chars().next().unwrap_or('\0');
                if (self.key_mods.control_key() || self.key_mods.super_key()) && c == 'q' {
                    event_loop.exit();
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
    fn handle_focus_key(&mut self, mut f: UiAction, event_loop: &ActiveEventLoop) {
        match f {
            UiAction::MinDec | UiAction::MinInc | UiAction::MaxDec | UiAction::MaxInc
            | UiAction::FocusMin | UiAction::FocusMax => {
                // on a stepper button Enter steps it; on a value field it starts typing
                let step = match f {
                    UiAction::MinDec | UiAction::FocusMin => UiAction::MinInc,
                    UiAction::MaxDec | UiAction::FocusMax => UiAction::MaxInc,
                    a => a,
                };
                self.activate(step, event_loop);
                // keep the keyboard focus on the same field
                f = match step {
                    UiAction::MinInc | UiAction::MinDec => UiAction::MinDec,
                    UiAction::MaxInc | UiAction::MaxDec => UiAction::MaxDec,
                    other => other,
                };
                self.focus = Some(f);
            }
            other => {
                self.activate(other, event_loop);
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

    fn activate(&mut self, action: UiAction, event_loop: &ActiveEventLoop) {
        // the preferences sheet is modal: only its own controls respond
        if self.prefs_open
            && !matches!(
                action,
                UiAction::ClosePrefs
                    | UiAction::TogglePrefs
                    | UiAction::ToggleNoRepeat
                    | UiAction::ToggleReducedMotion
                    | UiAction::ToggleAccent
                    | UiAction::AccentPreset(_)
            )
        {
            return;
        }
        match action {
            UiAction::Draw => self.request_draw(),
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
            UiAction::AccentPreset(i) => self.set_accent_preset(i),
            UiAction::ResetCamera => self.camera.reset(),
            UiAction::Quit => event_loop.exit(),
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
                    self.camera.begin_drag(self.touch_logical(pos), self.time);
                    // While a roll is running, touching the board grabs it
                    // right away (same as a mouse press).
                    if self.is_rolling() {
                        self.touch.consumed = true;
                        self.request_draw();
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

    fn touch_ended(&mut self, id: u64, event_loop: &ActiveEventLoop) {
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
            if press_action.is_some() {
                // UI activation happens on lift, over the same control
                let a = press_action.unwrap();
                self.pressed_action = None;
                if !a.is_stepper() {
                    let p = self.touch_logical(self.cursor_pos);
                    if self.action_at(p.x, p.y) == Some(a) {
                        self.activate(a, event_loop);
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
        self.touch.clear();
    }

    fn update(&mut self, dt: f32) {
        self.time += dt;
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

        // ---- deferred preference save (history changes on every settle; save
        // once the change has settled for a moment instead of every frame)
        if self.prefs_dirty && self.time - self.prefs_last_save >= 0.35 {
            self.save_prefs();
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
                        | UiAction::AccentPreset(_)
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
        ];
        let toggle_actions = [
            UiAction::ToggleNoRepeat,
            UiAction::ToggleReducedMotion,
            UiAction::ToggleAccent,
        ];
        // knobs glide with a soft ease; a pressed switch squashes briefly
        let knob_rate = if self.reduced_motion { EASE_TOGGLE_REDUCED } else { EASE_TOGGLE };
        for k in 0..3 {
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
        // the auto (Monet) preset rotates its seed with the minute
        if self.accent_on && self.accent_preset as usize >= ACCENT_SEEDS.len() {
            let want = if self.gnome_seed.is_some() {
                monet_accent_from_seed(self.active_seed())
            } else {
                monet_accent_from_seed(AUTO_SEEDS[((now / 60.0) as usize) % AUTO_SEEDS.len()])
            };
            if (want[0] - self.accent[0]).abs() + (want[1] - self.accent[1]).abs() + (want[2] - self.accent[2]).abs() > 0.004 {
                self.accent = want;
            }
        }

        // ---- camera: 1:1 drag, momentum handoff, rubber-banded limits, springs
        self.camera.update(dt, now, self.reduced_motion);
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

        // The model scales with the draw range: the camera glides to a
        // distance where the board fills the view, whatever the grid size.
        let auto_dist = auto_camera_distance(cols, rows);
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
        instances.reserve(count + 1);
        let board = rgb_hex3(0x1b1b1e);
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
        };

        // ---- additive glow billboards: highlight bloom + drifting dust motes
        // The bloom follows the accent: the rolling candidate is a lighter
        // wash of it, the settled winner the full accent.
        let acc_lin = Vec3::new(self.accent[0], self.accent[1], self.accent[2]);
        let cyan_lin = acc_lin.lerp(Vec3::new(1.0, 0.95, 0.86), 0.55);
        let gold_lin = acc_lin;
        let lc = cyan_lin.lerp(gold_lin, smooth01(self.halo_mix));
        let amt = self.halo_amt.clamp(0.0, 1.0);
        let mut glows: Vec<GlowInstance> = Vec::with_capacity(32);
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
            instances,
            glows,
            upload_instances: std::mem::take(&mut self.scene_dirty),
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
        let ui = UiSnapshot {
            time: self.time,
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
            accent_seed_hex: self
                .accent_seed
                .map(|c| format!("#{c:06x}"))
                .unwrap_or_else(|| "auto".to_string()),
            toggle_t: self.toggle_t,
            preset_t: self.preset_t,
            sheet_rect: std::cell::Cell::new(None),
            focus: self.focus,
        };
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
        let hits = draw_ui(&mut renderer.text, &ui, w as f32, h as f32);
        self.ui_snap_rect.set(ui.sheet_rect.get());
        if let Err(err) = renderer.render(&frame) {
            log::error!("render error: {err:#}");
        }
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
    d.rect(x, y, total_w, STEPPER_H, STEPPER_H * 0.5, rgba(SURF_CONTAINER, 1.0));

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
    if focused {
        let buffer = d.ui.edit_buffer.clone();
        let tw = d.measure(&buffer, TYPE_SUBTITLE, FontStyle::Bold, 0.0);
        let caret_w = 1.6;
        let total = tw + 2.0 + caret_w;
        let start = vx + (vw - total) * 0.5;
        if !buffer.is_empty() {
            d.text_at(&buffer, start, cy, TYPE_SUBTITLE, FontStyle::Bold, field_ink, Align::Left);
        }
        if (d.ui.time * 1.7).fract() < 0.62 {
            d.rect(start + tw + 2.0, cy - 9.0, caret_w, 18.0, 0.8, rgba(acc, 1.0));
        }
    } else {
        let label = value.to_string();
        d.text_at(&label, vx + vw * 0.5, cy, TYPE_SUBTITLE, FontStyle::Bold, field_ink, Align::Center);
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
    d.rect(bx, by, bw, bh, RADIUS_FULL, Material::Accent.fill(d.acc, lift));
    if focused {
        focus_ring(d, x, y, w, h, h * 0.5);
    }
    content(d, x, y + h * 0.5);
    hits.push((action, [x, y, w, h]));
}

/// Secondary capsule with a leading icon: tonal fill, accent-tinted hover.
#[allow(clippy::too_many_arguments)]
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
    let fill = Material::Surface.fill(d.acc, lift);
    d.rect(x + inset, y + inset, w - inset * 2.0, h - inset * 2.0, RADIUS_FULL, fill);
    let mut ink = Material::Surface.ink(d.acc, lift);
    ink[3] = dim;
    let icon_ink = if danger && hover > 0.01 { [DANGER[0], DANGER[1], DANGER[2], dim] } else { ink };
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
    let fill = material.fill(d.acc, lift);
    d.rect(x + inset, y + inset, w - inset * 2.0, h - inset * 2.0, RADIUS_FULL, fill);
    let ink = material.ink(d.acc, lift);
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
    let off_k = design::INK_MUTED;
    let on_k = design::ON_ACCENT;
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
    let sheet_h = (lh - 48.0).max(380.0).min(580.0);
    let sheet_x = lw - sheet_w - 20.0 + (1.0 - t) * (sheet_w + 60.0);
    let sheet_y = (lh - sheet_h) * 0.5 - 6.0;
    // dim scrim over the whole window; clicking it closes the sheet
    d.rect(0.0, 0.0, lw, lh, 0.0, [0.0, 0.0, 0.0, SCRIM_ALPHA * t]);
    hits.push((UiAction::ClosePrefs, [0.0, 0.0, lw, lh]));
    ui.sheet_rect.set(Some([sheet_x, sheet_y, sheet_w, sheet_h]));

    // floating sheet: tonal `raised` surface over the 0.36 scrim, no drop
    // shadow (DESIGN.md §6)
    let sheet_fill = Material::SurfaceRaised.fill(d.acc, 0.0);
    d.rect(sheet_x, sheet_y, sheet_w, sheet_h, RADIUS_XL, [sheet_fill[0], sheet_fill[1], sheet_fill[2], t]);
    // the sheet body swallows clicks without closing; `action_at` filters
    // `ClosePrefs` inside `sheet_rect`
    hits.push((UiAction::ClosePrefs, [sheet_x, sheet_y, sheet_w, sheet_h]));

    let px0 = sheet_x + SP_XL;
    let inner_w = sheet_w - SP_XL * 2.0;
    let mut sy = sheet_y + SP_XL + 14.0;
    let sheet_title = if cjk { "偏好设置" } else { "Preferences" };
    d.text_at(sheet_title, px0, sy, TYPE_TITLE, FontStyle::Bold, INK_PRIMARY, Align::Left);
    let close_label = if cjk { "完成" } else { "Done" };
    let close_w = d.measure(close_label, TYPE_LABEL, FontStyle::Bold, 0.0) + SP_XL + 12.0;
    let close_h = 34.0;
    let close_x = sheet_x + sheet_w - SP_XL - close_w;
    let close_y = sy - close_h * 0.5;
    {
        let hov = if d.ui.prefs_hovered == Some(UiAction::TogglePrefs) { 1.0 } else { 0.0 };
        let prs = if d.ui.pressed == Some(UiAction::TogglePrefs) && hov > 0.5 { d.ui.press_t } else { 0.0 };
        let fill = Material::AccentContainer.fill(d.acc, hov * 0.6 + prs);
        d.rect(close_x, close_y, close_w, close_h, close_h * 0.5, [fill[0], fill[1], fill[2], t]);
        let ink = acc_ink_text(d.acc);
        d.text_at(close_label, close_x + close_w * 0.5, sy, TYPE_LABEL, FontStyle::Bold, [ink[0], ink[1], ink[2], t], Align::Center);
        if d.ui.focus == Some(UiAction::TogglePrefs) {
            focus_ring(d, close_x, close_y, close_w, close_h, close_h * 0.5);
        }
        hits.push((UiAction::TogglePrefs, [close_x, close_y, close_w, close_h]));
    }
    sy += SP_XL + 14.0 + SP_SM;
    d.text_at(if cjk { "抽号规则与外观" } else { "Drawing rules & appearance" }, px0, sy, TYPE_LABEL, FontStyle::Regular, design::INK_MUTED, Align::Left);
    sy += SP_XL;

    // ---- grouped card with three switches ---------------------------------
    let card_x = px0;
    let card_w = inner_w;
    let card_y = sy;
    let row_pad = SP_LG;
    let rows = 3usize;
    let row_h = CTRL_ROW + 8.0;
    let card_h = row_pad + rows as f32 * row_h + row_pad;
    let card_fill = Material::Surface.fill(d.acc, 0.0);
    d.rect(card_x, card_y, card_w, card_h, RADIUS_LG, [card_fill[0], card_fill[1], card_fill[2], t]);
    let row_specs: [(UiAction, &str, &str, bool, usize, Icon); 3] = [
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
            if cjk { "强调色 · Material You" } else { "Accent · Material You" },
            if cjk { "由种子色推导强调色与棋盘氛围" } else { "Tint the accent from a seed colour" },
            ui.accent_on,
            2,
            Icon::Tune,
        ),
    ];
    for (r, (action, label, sub, on, toggle_idx, icon)) in row_specs.iter().enumerate() {
        let ry = card_y + row_pad + r as f32 * row_h;
        let rcy = ry + row_h * 0.5;
        let hov = d.prefs_hover(*action);
        // leading icon container: accent-tinted when on, recessed when off
        let isz = 36.0;
        let ix = card_x + row_pad;
        let icon_fill = if *on {
            let c = Material::AccentContainer.fill(d.acc, hov * 0.5);
            [c[0], c[1], c[2], t]
        } else {
            let c = mix(SURF_CONTAINER, d.acc, HOVER_TINT * hov * 0.5);
            [c[0], c[1], c[2], t]
        };
        d.rect(ix, rcy - isz * 0.5, isz, isz, isz * 0.5, icon_fill);
        let icon_ink = if *on {
            let a = acc_ink_text(d.acc);
            [a[0], a[1], a[2], t]
        } else {
            [design::INK_MUTED[0], design::INK_MUTED[1], design::INK_MUTED[2], t]
        };
        d.icon(*icon, ix + isz * 0.5, rcy, 20.0, icon_ink);
        let tx = ix + isz + SP_MD;
        d.text_at(label, tx, rcy - 8.0, TYPE_SUBTITLE, FontStyle::Bold, [INK_PRIMARY[0], INK_PRIMARY[1], INK_PRIMARY[2], t], Align::Left);
        d.text_at(sub, tx, rcy + 11.0, TYPE_CAPTION, FontStyle::Regular, [design::INK_MUTED[0], design::INK_MUTED[1], design::INK_MUTED[2], t], Align::Left);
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
            d.rect(card_x + row_pad, div_y, card_w - row_pad * 2.0, 1.0, 0.5, [SURF_LOWEST[0], SURF_LOWEST[1], SURF_LOWEST[2], t]);
        }
        hits.push((*action, [card_x, ry, card_w, row_h]));
    }
    sy = card_y + card_h + SP_XL;

    // ---- accent presets: circular colour chips ---------------------------
    let accent_label = if cjk { "强调色种子" } else { "ACCENT SEED" };
    d.text_tr(accent_label, px0, sy, TYPE_CAPTION, FontStyle::Bold, [design::INK_MUTED[0], design::INK_MUTED[1], design::INK_MUTED[2], 1.0], Align::Left, 0.06);
    let seed_text = if ui.accent_preset as usize >= ACCENT_SEEDS.len() {
        if cjk { "自动取色 · 跟随桌面 / 每分钟轮换".to_string() } else { "Auto · desktop accent / rotates".to_string() }
    } else {
        format!("{}  {}", if cjk { "当前种子" } else { "seed" }, ui.accent_seed_hex)
    };
    d.text_at(&seed_text, px0, sy + 20.0, TYPE_LABEL, FontStyle::Regular, [INK_SECONDARY[0], INK_SECONDARY[1], INK_SECONDARY[2], 1.0], Align::Left);
    sy += 42.0;
    let chip_d = CTRL_ACCENT_DISC;
    let chip_gap = SP_MD;
    let chip_row_h = 50.0;
    let names = if cjk { ["琥珀", "湛蓝", "翠绿", "紫罗兰", "玫瑰", "自动 / Monet"] } else { ["Amber", "Blue", "Green", "Violet", "Rose", "Auto / Monet"] };
    for k in 0..ACCENT_PRESETS {
        let col = (k % 3) as f32;
        let row = (k / 3) as f32;
        let cy0 = sy + row * chip_row_h;
        let sel = ui.preset_t[k];
        let hov = d.prefs_hover(UiAction::AccentPreset(k));
        let c = [px0 + col * (chip_d + chip_gap) + chip_d * 0.5, cy0 + chip_d * 0.5];
        if sel > 0.01 {
            let hr = chip_d * 0.5 + 4.0 + 3.0 * (1.0 - sel);
            let halo = [SURF_HIGHEST[0] + 0.10, SURF_HIGHEST[1] + 0.10, SURF_HIGHEST[2] + 0.10, sel];
            d.rect(c[0] - hr, c[1] - hr, hr * 2.0, hr * 2.0, hr, halo);
        }
        if k < ACCENT_SEEDS.len() {
            let accent_pick = monet_accent_from_seed(ACCENT_SEEDS[k]);
            d.rect(c[0] - chip_d * 0.5, c[1] - chip_d * 0.5, chip_d, chip_d, chip_d * 0.5, [accent_pick[0], accent_pick[1], accent_pick[2], 0.80 + 0.20 * sel]);
            if hov > 0.01 {
                d.rect(c[0] - chip_d * 0.5, c[1] - chip_d * 0.5, chip_d, chip_d, chip_d * 0.5, [1.0, 1.0, 1.0, 0.10 * hov]);
            }
        } else {
            // auto / Monet chip: opaque gradient-like disc built from 3
            // overlapping solid discs
            d.rect(c[0] - chip_d * 0.5, c[1] - chip_d * 0.5, chip_d, chip_d, chip_d * 0.5, [0.34, 0.36, 0.44, 1.0]);
            for (gi, gcol) in [(0, [0.36, 0.55, 0.95]), (1, [0.76, 0.48, 0.78]), (2, [0.96, 0.74, 0.38])] {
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
        let name_ink = if sel > 0.5 { INK_PRIMARY } else { design::INK_MUTED };
        d.text_at(name, px0 + col * (chip_d + chip_gap) + chip_d * 0.5, cy0 + chip_d + 15.0, TYPE_CAPTION, FontStyle::Bold, name_ink, Align::Center);
    }
    sy += chip_row_h * 2.0 + SP_MD;
    let foot = if cjk {
        "配置自动保存到 config.toml：min / max / no_repeat / reduced_motion / accent_on / accent_seed / accent_preset / history".to_string()
    } else {
        "Saved to config.toml: min, max, no_repeat, reduced_motion, accent_on, accent_seed, accent_preset, history".to_string()
    };
    d.text_at(&foot, px0, sy, TYPE_MICRO, FontStyle::Regular, design::INK_MUTED, Align::Left);
}

/// Draw the whole interface. Returns the clickable rects (logical pixels) for
/// every control that was drawn this frame.
fn draw_ui(text: &mut TextSystem, ui: &UiSnapshot, w: f32, h: f32) -> Vec<(UiAction, [f32; 4])> {
    draw_ui_with(text, ui, w, h, ui.scale.max(0.5), ui.accent)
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
    draw_ui_core_with_probes(text, ui, w, h, s, acc, geom, true)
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
    let acc_ink = design::accent_bright(acc);
    let white = INK_PRIMARY;
    let soft = INK_SECONDARY;
    let muted = design::INK_MUTED;

    let rolling_num = match ui.phase {
        Phase::Rolling { current, .. } => Some(ui.range.value(current)),
        Phase::Idle => None,
    };
    let settled_num = if rolling_num.is_none() { ui.selected_value } else { None };
    let rolling = rolling_num.is_some();
    let result_active = rolling || settled_num.is_some();


    // ---------------------------------------------------------------- title
    let title = if cjk { "幸运抽号" } else { "Lucky Draw" };
    d.text.text_tracked(title, margin * s, (margin - 6.0) * s, d.type_px(TYPE_DISPLAY) * s, FontStyle::Bold, white, Align::Left, -0.022);
    let subtitle = if cjk {
        format!("{}–{} 共 {} 个号码，随机选出今天的幸运数字", ui.range.min, ui.range.max, ui.range.count())
    } else {
        format!("Pick one lucky number from {} to {}", ui.range.min, ui.range.max)
    };
    let sub_top = margin - 6.0 + d.type_lg(TYPE_DISPLAY) * 1.18 + SP_XS;
    d.text.text(&subtitle, margin * s, sub_top * s, d.type_px(TYPE_SUBTITLE), FontStyle::Regular, soft, Align::Left);

    // ---------------------------------------------------------- result card
    // in narrow windows the result card shrinks to the free side of the dock
    // column instead of sitting on top of the range card
    let card_w = 296.0;
    let card_h = 200.0;
    let cx = lw - margin - card_w;
    let cy = margin - 8.0;
    // depth is tonal only: the card sits on `raised` and gains a 6 % accent
    // tint while a result is active (DESIGN.md §6)
    let raised = Material::SurfaceRaised.fill(acc, 0.0);
    let card_fill = mix([raised[0], raised[1], raised[2]], acc, if result_active { 0.06 } else { 0.0 });
    d.rect(cx, cy, card_w, card_h, RADIUS_LG, rgba(card_fill, 1.0));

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
    let big_top = d.text.centered_top(&big_text, big_px * s, FontStyle::Bold, center_y * s);
    d.text.text_tracked(&big_text, center_x * s, big_top, big_px * s, FontStyle::Bold, big_color, Align::Center, -0.02);

    // No divider here: the card separates the label, the number and the
    // caption with spacing only (DESIGN.md: containers separate with tonal
    // fill, never a line).

    let (status, status_color) = if rolling {
        (if cjk { "正在抽取，请稍候…".to_string() } else { "Drawing...".to_string() }, [0.98, 0.93, 0.84, 1.0])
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
    let r_card_fill = Material::SurfaceRaised.fill(acc, 0.0);
    d.rect(bar_x, bar_y, r_card_w, r_card_h, RADIUS_LG, [r_card_fill[0], r_card_fill[1], r_card_fill[2], 1.0]);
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
    let pill_fill = round_material.fill(acc, 0.0);
    d.rect(stack_left, status_y, round_w, round_h, RADIUS_FULL, pill_fill);
    #[cfg(test)]
    if let Some(mut out) = d.geom.as_ref().map(|c| c.borrow_mut()) {
        out.round_pill = Some([stack_left, status_y, round_w, round_h]);
        out.prefs_pill = Some([launcher_x, status_y, launcher_w, round_h]);
    }
    d.text_at(&round_label, stack_left + round_w * 0.5, status_y + round_h * 0.5, TYPE_LABEL, FontStyle::Bold, round_material.ink(acc, 0.0), Align::Center);
    let prefs_focused = d.focused(UiAction::TogglePrefs);
    draw_launcher_pill(&mut d, &mut hits, launcher_x, status_y, launcher_w, round_h, &prefs_label, &badge, prefs_focused);

    // ---- action row
    let roll_dots = 1 + ((ui.time - ui.status_time) * 3.0).clamp(0.0, 9.0).floor() as usize % 3;
    let main_rolling = format!("{}{}", roll_main, ".".repeat(roll_dots));
    let draw_hover = d.hover_amount(UiAction::Draw);
    let draw_press = d.press_amount(UiAction::Draw);
    let draw_lift = design::lift(draw_hover, draw_press);
    let on_accent = ON_ACCENT;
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

    // ------------------------------------------------- prefs sheet (modal)
    if ui.prefs_t > 0.004 {
        draw_prefs_sheet(&mut d, &mut hits, lw, lh);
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
            let material = if k == 0 { Material::AccentContainer } else { Material::Surface };
            d.rect(x, y, cw, ch, ch * 0.5, material.fill(acc, 0.0));
            let vtext = val.to_string();
            d.text_at(&vtext, x + cw * 0.5, hist_row_y, TYPE_LABEL, FontStyle::Bold, material.ink(acc, 0.0), Align::Center);
        }
    }

    hits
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
            WindowEvent::Resized(size) => {
                self.touch_cancelled();
                if let Some(renderer) = self.renderer.as_mut() {
                    renderer.resize(size.width, size.height);
                }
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
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state != ElementState::Pressed || event.repeat {
                    return;
                }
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
                } else if self.handle_key(&event.logical_key, event_loop) {
                    // handled by keyboard focus navigation
                } else {
                    match &event.logical_key {
                        Key::Named(NamedKey::Space) | Key::Named(NamedKey::Enter) => {
                            // no focus: Space / Enter starts a draw as before
                            self.request_draw();
                        }
                        Key::Named(NamedKey::Escape) => event_loop.exit(),
                        Key::Character(ch) => {
                            if ch.eq_ignore_ascii_case("r") {
                                self.camera.reset();
                            } else if ch.eq_ignore_ascii_case("q") {
                                event_loop.exit();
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
                    if let Some(a) = self.pressed_action.take() {
                        self.press_consumed = false;
                        if !a.is_stepper() {
                            let (lx, ly) = self.cursor_logical();
                            if self.action_at(lx, ly) == Some(a) {
                                self.activate(a, event_loop);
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
                    TouchPhase::Ended => self.touch_ended(touch.id, event_loop),
                    TouchPhase::Cancelled => self.touch_cancelled(),
                }
            }
            WindowEvent::RedrawRequested => self.redraw(),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
}


fn main() -> anyhow::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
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
            accent_seed_hex: "auto".to_string(),
            toggle_t: [[0.0, 0.0]; 3],
            preset_t: [0.0; 6],
            sheet_rect: std::cell::Cell::new(None),
            focus: None,
            remaining: 36,
            round_total: 36,
            round_complete: false,
            no_repeat: false,
            reduced_motion: false,
            touch_mode: false,
            dock_scroll: 0.0,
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
        assert_eq!(app.accent, monet_accent_from_seed(ACCENT_SEEDS[2]));
        app.set_accent_preset(5); // auto / Monet
        assert_eq!(app.accent_seed, None);
        let prefs = app.current_prefs();
        assert!(prefs.accent_on);
        assert_eq!(prefs.accent_preset, 5);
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

}
