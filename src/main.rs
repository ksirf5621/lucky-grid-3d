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

mod gfx;
mod mesh;
mod text;

use std::sync::Arc;
use std::time::Instant;

use glam::{Mat4, Vec2, Vec3};
use rand::Rng;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{CursorIcon, Window, WindowId};

use gfx::{FrameData, Globals, GlowInstance, Renderer, SceneInstance};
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
const BOARD_PAD: f32 = 0.42; // board rim around the block grid
const BOARD_HEIGHT: f32 = 0.34;

// Blocks never move off the board: highlighting extrudes them upward.
const SELECTED_EXTRA: f32 = 0.52; // extra height of the winning block
const ROLL_EXTRA: f32 = 0.10; // extra height of the rolling candidate
const INTRO_EXTRA: f32 = -TILE_HEIGHT + 0.015; // intro grows blocks out of the board
// Numbers already drawn in the current round sink (in the shader: sink 0.25
// and 30% smaller footprint, from dims.w) and are dimmed, so they sit clearly
// lower than the normal blocks and the remaining pool reads at a glance.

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

fn rgb(hex: u32) -> [f32; 3] {
    [
        ((hex >> 16) & 0xff) as f32 / 255.0,
        ((hex >> 8) & 0xff) as f32 / 255.0,
        (hex & 0xff) as f32 / 255.0,
    ]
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
    NewRound,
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
    drawn: f32,      // 0..1: 1 = already drawn this round (pinched + dimmed)
    drawn_vel: f32,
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
        let dyaw = -total.x * 0.0065;
        let dpitch = -total.y * 0.005;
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
        o: &TouchGestureOrigin,
        centroid: Vec2,
        spread: f32,
        angle: f32,
        world_per_px: f32,
    ) {
        // twist: the line between the fingers turns the camera the same way
        let mut delta_angle = angle - o.angle;
        while delta_angle > std::f32::consts::PI {
            delta_angle -= std::f32::consts::TAU;
        }
        while delta_angle < -std::f32::consts::PI {
            delta_angle += std::f32::consts::TAU;
        }
        self.yaw = o.yaw + delta_angle;
        self.yaw_rest = self.yaw;
        self.pitch = o.pitch;
        self.pitch_rest = o.pitch;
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
    }

    /// 1:1 orbit tracking while the pointer is held. Yaw is free (full 360°);
    /// pitch keeps moving with progressive rubber-band resistance past its
    /// limits instead of stopping dead.
    fn drag_to(&mut self, cursor: Vec2, now: f32) {
        let delta = cursor - self.last_cursor;
        self.drag_moved += delta.length();
        if self.drag_moved >= 3.0 && delta.length_squared() > 0.0 {
            let dyaw = -delta.x * 0.0065;
            let dpitch = -delta.y * 0.005;
            self.yaw += dyaw;
            self.pitch = rubber_add(self.pitch, dpitch, PITCH_MIN, PITCH_MAX, 0.35);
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
        was_pan
    }

    /// Wheel zoom toward a goal with soft, rubber-banded limits.
    fn zoom_by(&mut self, dy: f32) {
        let delta = self.zoom_goal * (0.9f32.powf(dy) - 1.0);
        self.zoom_goal = rubber_add(self.zoom_goal, delta, self.zoom_min, self.zoom_max, 0.35);
    }

    /// Advance the camera by `dt` (drag and pan are applied directly in
    /// `drag_to` / `pan_to`).
    fn update(&mut self, dt: f32, now: f32, reduced_motion: bool) {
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
        let sway_yaw = if reduced_motion {
            0.0
        } else {
            (now * 0.23).sin() * 0.028
        };
        let sway_pitch = if reduced_motion {
            0.0
        } else {
            (now * 0.19).sin() * 0.012
        };
        let yaw_goal = self.yaw_rest + sway_yaw;
        let pitch_goal = self.pitch_rest.clamp(PITCH_MIN, PITCH_MAX) + sway_pitch;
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
    /// Angle of the line between the first two fingers at gesture start.
    angle: f32,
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

/// One colour system for the desktop UI. A single warm accent marks the
/// primary action and the current result; everything else is a neutral ink on
/// a charcoal surface (no secondary hue).
const ACCENT: [f32; 3] = [0.957, 0.706, 0.372]; // warm amber (sRGB)
const INK: [f32; 4] = [0.945, 0.940, 0.925, 1.0];
const INK_SOFT: [f32; 4] = [0.760, 0.755, 0.735, 1.0];
const INK_MUTED: [f32; 4] = [0.575, 0.570, 0.550, 1.0];
const SURFACE: [f32; 3] = [0.118, 0.115, 0.112];

fn accent_a(a: f32) -> [f32; 4] {
    [ACCENT[0], ACCENT[1], ACCENT[2], a]
}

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
    // derived palette for the stepper helpers
    ink: [f32; 4],
    accent: [f32; 3],
    // round state
    remaining: usize,
    round_total: usize,
    round_complete: bool,
    touch_mode: bool,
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
    // touch input (see TouchState): active fingers, gestures, tap model
    touch: TouchState,
    // true once a finger switched the controls to touch-sized hit areas
    touch_mode: bool,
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
        let reduced_motion = std::env::var("LUCKY_REDUCED_MOTION")
            .map(|v| {
                !matches!(
                    v.trim().to_ascii_lowercase().as_str(),
                    "" | "0" | "false" | "off" | "no"
                )
            })
            .unwrap_or(false);
        let mut app = Self {
            window: None,
            renderer: None,
            last_frame: Instant::now(),
            time: 0.0,
            scale_factor: 1.0,
            cursor_pos: Vec2::ZERO,
            range: Range {
                min: DEFAULT_RANGE.0,
                max: DEFAULT_RANGE.1,
            },
            cols: 1,
            rows: 1,
            tiles: Vec::new(),
            phase: Phase::Idle,
            selected: None,
            history: Vec::new(),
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
            reduced_motion,
            touch: TouchState::new(),
            touch_mode: false,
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
        app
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
            rgb(0x45464c),
            rgb(0x4b4c52),
            rgb(0x414248),
            rgb(0x505157),
            rgb(0x46474d),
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
                    drawn: 0.0,
                    drawn_vel: 0.0,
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
        let (dur, final_win) = self.roll_timing();
        if let Phase::Rolling { start, .. } = &mut self.phase {
            let final_start = self.time - (dur - final_win);
            if *start > final_start {
                *start = final_start;
            }
            return;
        }
        let count = self.range.count();
        // A round never draws the same number twice. When every number has
        // been drawn, the round restarts first so there is always a free tile.
        if self.remaining() == 0 {
            self.round_done_at = None;
            self.new_round();
        }
        let mut rng = rand::thread_rng();
        let mut pool: Vec<usize> = (0..count).filter(|&i| !self.drawn[i]).collect();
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

    fn action_at(&self, lx: f32, ly: f32) -> Option<UiAction> {
        self.ui_hits
            .iter()
            .rev()
            .find(|(_, r)| hit_test(r, lx, ly, self.touch_mode))
            .map(|(a, _)| *a)
    }

    fn activate(&mut self, action: UiAction, event_loop: &ActiveEventLoop) {
        match action {
            UiAction::Draw => self.request_draw(),
            UiAction::NewRound => {
                self.phase = Phase::Idle;
                self.selected = None;
                self.history.clear();
                self.new_round();
            }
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
            self.camera.panning = true;
            let centroid = self.touch.centroid();
            self.touch.gesture_origin = Some(TouchGestureOrigin {
                centroid,
                spread: self.touch.spread().max(1.0),
                angle: self.touch.angle(),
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
            let Some(o) = self.touch.gesture_origin else {
                return;
            };
            let centroid = self.touch.centroid();
            let spread = self.touch.spread();
            let angle = self.touch.angle();
            let wpp = self.pan_world_per_px();
            self.camera.gesture_to(&o, centroid, spread, angle, wpp);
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
            self.camera.yaw_vel = 0.0;
            self.camera.pitch_vel = 0.0;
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
                    if next != *current && next != *target && !self.drawn[next] {
                        break;
                    }
                    next = rng.gen_range(0..n);
                }
                if next == *current || self.drawn[next] {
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
            if target < self.drawn.len() {
                self.drawn[target] = true;
            }
            if self.remaining() == 0 {
                self.round_done_at = Some(now);
            }
            self.scene_dirty = true;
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
        for (i, tile) in self.tiles.iter_mut().enumerate() {
            let is_selected = self.selected == Some(i);
            let is_roll = roll_focus == Some(i);
            let is_focus = is_selected || is_roll;
            let is_drawn = self.drawn.get(i).copied().unwrap_or(false);
            // already-drawn numbers: spring the pinch down while keeping lift
            // separate (a winner stays tall and gold until the next draw)
            let drawn_target = if is_drawn { 1.0 } else { 0.0 };
            if (tile.drawn - drawn_target).abs() > 0.0006 || tile.drawn_vel.abs() > 0.002 {
                any_active = true;
                let (k, c) = if drawn_target > tile.drawn {
                    (170.0, 20.0) // pinch in with a soft landing
                } else {
                    (230.0, 17.0) // fresh round: spring back up, slightly bouncy
                };
                for _ in 0..steps {
                    let acc = -k * (tile.drawn - drawn_target) - c * tile.drawn_vel;
                    tile.drawn_vel += acc * h;
                    tile.drawn += tile.drawn_vel * h;
                }
                if (tile.drawn - drawn_target).abs() < 0.0008 && tile.drawn_vel.abs() < 0.004 {
                    tile.drawn = drawn_target;
                    tile.drawn_vel = 0.0;
                }
                tile.drawn = tile.drawn.clamp(0.0, 1.4);
            }
            if now < tile.intro_delay {
                if tile.extra != INTRO_EXTRA || tile.vel != 0.0 {
                    tile.extra = INTRO_EXTRA;
                    tile.vel = 0.0;
                    any_active = true;
                }
                continue;
            }
            if !is_focus
                && tile.extra == 0.0
                && tile.vel == 0.0
                && tile.glow == 0.0
                && tile.flash == 0.0
            {
                continue;
            }
            any_active = true;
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
            let (k, c) = if is_selected {
                (140.0, 12.0) // soft, slightly bouncy pop-up
            } else if is_roll {
                (320.0, 22.0)
            } else {
                (300.0, 24.0)
            };
            for _ in 0..steps {
                let acc = -k * (tile.extra - target_extra) - c * tile.vel;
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
            // settle exactly at rest so the dormant skip can kick in
            if !is_focus && tile.extra.abs() < 0.0006 && tile.vel.abs() < 0.003 {
                tile.extra = 0.0;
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
        if let Some(done) = self.round_done_at {
            if now >= done + 1.6 {
                self.round_done_at = None;
                self.new_round();
            }
        }

        // ---- pointer feedback, stepper auto-repeat, result pop spring
        let (lx, ly) = self.cursor_logical();
        let hovered = if self.touch.active() || now - self.last_touch_time < 0.25 {
            None
        } else {
            self.action_at(lx, ly)
        };
        self.hovered = hovered;
        let htarget = if hovered.is_some() { 1.0 } else { 0.0 };
        self.hover_t += (htarget - self.hover_t) * (1.0 - (-dt * 20.0).exp());
        let ptarget = if self.pressed_action.is_some() { 1.0 } else { 0.0 };
        self.press_t += (ptarget - self.press_t) * (1.0 - (-dt * 28.0).exp());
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
        let view = Mat4::look_at_rh(eye, target_point, Vec3::Y);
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
        let board = rgb(0x1b1b1e);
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
            // the current highlight keeps its full size and brightness even
            // though it is already marked drawn; it sinks once released
            let drawn = if is_drawn_tile(&self.drawn, self.selected, self.phase, i) {
                tile.drawn.clamp(0.0, 1.0)
            } else {
                0.0
            };
            instances.push(SceneInstance {
                pos_h: [c.x, 0.0, c.y, TILE_HEIGHT],
                dims: [TILE_SIZE, TILE_SIZE, tile.extra, drawn],
                num: [value as f32, digits, 0.0, 0.0],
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
        };

        // ---- additive glow billboards: highlight bloom + drifting dust motes
        let cyan_lin = Vec3::new(0.35, 0.72, 1.0);
        let gold_lin = Vec3::new(1.0, 0.50, 0.13);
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
            // soft bloom hugging the highlighted block
            glows.push(GlowInstance {
                center: [fx, fy + 0.04, fz, (1.12 + 0.08 * self.halo_mix) * beacon],
                color: [lc.x, lc.y, lc.z, 0.16 * amt],
                params: [2.6, 0.0, 0.0, 0.0],
            });
            if self.halo_mix > 0.15 {
                glows.push(GlowInstance {
                    center: [fx, fy + 0.08, fz, 0.60 * beacon],
                    color: [lc.x, lc.y, lc.z, 0.12 * self.halo_mix * amt],
                    params: [3.0, 0.0, 0.0, 0.0],
                });
            }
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
                color: [0.55, 0.72, 1.0, 0.55 * twinkle],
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
            ink: INK,
            accent: ACCENT,
            remaining: self.remaining(),
            round_total: self.range.count(),
            round_complete: self.round_done_at.is_some(),
            touch_mode: self.touch_mode,
        };
        let mut frame = self.build_frame(w, h, dt);

        let renderer = self.renderer.as_mut().unwrap();
        renderer.text.begin_frame();
        let hits = draw_ui(&mut renderer.text, &ui, w as f32, h as f32);
        if let Err(err) = renderer.render(&frame) {
            log::error!("render error: {err:#}");
        }
        // recycle the instance buffer for the next frame
        frame.instances.clear();
        self.instances_scratch = std::mem::take(&mut frame.instances);
        self.ui_hits = hits;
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

/// Draw one line of text centred vertically on `cy`, with size-specific
/// tracking in ems; coordinates are logical.
#[allow(clippy::too_many_arguments)]
fn text_at_tr(
    text: &mut TextSystem,
    s: &str,
    x: f32,
    cy: f32,
    px: f32,
    style: FontStyle,
    color: [f32; 4],
    align: Align,
    tracking: f32,
    scale: f32,
) -> f32 {
    let top = text.centered_top(s, px * scale, style, cy * scale);
    text.text_tracked(s, x * scale, top, px * scale, style, color, align, tracking) / scale
}

/// Draw one line of text centred vertically on `cy`; coordinates are logical.
#[allow(clippy::too_many_arguments)]
fn text_at(
    text: &mut TextSystem,
    s: &str,
    x: f32,
    cy: f32,
    px: f32,
    style: FontStyle,
    color: [f32; 4],
    align: Align,
    scale: f32,
) -> f32 {
    text_at_tr(text, s, x, cy, px, style, color, align, 0.0, scale)
}

const CTRL_H: f32 = 28.0;
const STEP_W: f32 = 26.0;
const STEP_VAL_W: f32 = 58.0; // wide enough for five digits (32768)
const STEP_GAP: f32 = 4.0;
const STEPPER_W: f32 = STEP_W * 2.0 + STEP_VAL_W + STEP_GAP * 2.0;

/// A `[−] [value] [+]` range stepper. The value box is click-to-type.
#[allow(clippy::too_many_arguments)]
fn draw_stepper(
    text: &mut TextSystem,
    hits: &mut Vec<(UiAction, [f32; 4])>,
    x: f32,
    y: f32,
    s: f32,
    ui: &UiSnapshot,
    value: usize,
    field: EditField,
    dec: UiAction,
    inc: UiAction,
    focus: UiAction,
    dec_enabled: bool,
    inc_enabled: bool,
) {
    let cy = y + CTRL_H * 0.5;
    let white = ui.ink;

    let draw_step = |text: &mut TextSystem, bx: f32, hover: f32, press: f32, enabled: bool, plus: bool| {
        let lift = if enabled { hover * 0.6 + press } else { 0.0 };
        let a = if enabled { 1.0 } else { 0.38 };
        let inset = press * 1.0;
        text.rounded_rect(
            (bx + inset) * s,
            (y + inset) * s,
            (STEP_W - inset * 2.0) * s,
            (CTRL_H - inset * 2.0) * s,
            8.0 * s,
            [1.0, 1.0, 1.0, (0.055 + 0.09 * lift) * a],
        );
        text.rounded_outline(
            bx * s,
            y * s,
            STEP_W * s,
            CTRL_H * s,
            8.0 * s,
            1.2 * s,
            [
                if lift > 0.01 { ui.accent[0] } else { 1.0 },
                if lift > 0.01 { ui.accent[1] } else { 1.0 },
                if lift > 0.01 { ui.accent[2] } else { 1.0 },
                (0.20 + 0.45 * lift) * a,
            ],
        );
        let cxm = bx + STEP_W * 0.5;
        let col = [ui.ink[0], ui.ink[1], ui.ink[2], 0.92 * a];
        text.rounded_rect((cxm - 5.0) * s, (cy - 1.0) * s, 10.0 * s, 2.0 * s, 1.0 * s, col);
        if plus {
            text.rounded_rect((cxm - 1.0) * s, (cy - 5.0) * s, 2.0 * s, 10.0 * s, 1.0 * s, col);
        }
    };

    // minus
    let hov = if ui.hovered == Some(dec) { ui.hover_t } else { 0.0 };
    let prs = if ui.pressed == Some(dec) { ui.press_t } else { 0.0 };
    draw_step(text, x, hov, prs, dec_enabled, false);
    if dec_enabled {
        hits.push((dec, [x, y, STEP_W, CTRL_H]));
    }

    // value box
    let vx = x + STEP_W + STEP_GAP;
    let focused = ui.edit_field == Some(field);
    let vh = if ui.hovered == Some(focus) { ui.hover_t } else { 0.0 };
    let vp = if ui.pressed == Some(focus) { ui.press_t } else { 0.0 };
    text.rounded_rect(vx * s, y * s, STEP_VAL_W * s, CTRL_H * s, 8.0 * s, [0.02, 0.02, 0.025, 0.70]);
    if focused {
        text.rounded_outline(
            vx * s,
            y * s,
            STEP_VAL_W * s,
            CTRL_H * s,
            8.0 * s,
            1.6 * s,
            [ui.accent[0], ui.accent[1], ui.accent[2], 0.95],
        );
    } else {
        let mix = 0.18 + 0.40 * vh + 0.20 * vp;
        text.rounded_outline(
            vx * s,
            y * s,
            STEP_VAL_W * s,
            CTRL_H * s,
            8.0 * s,
            1.2 * s,
            [
                1.0 + (ui.accent[0] - 1.0) * mix,
                1.0 + (ui.accent[1] - 1.0) * mix,
                1.0 + (ui.accent[2] - 1.0) * mix,
                0.20 + 0.35 * vh + 0.20 * vp,
            ],
        );
    }
    hits.push((focus, [vx, y, STEP_VAL_W, CTRL_H]));
    if focused {
        let tw = text.measure_tracked(&ui.edit_buffer, 14.0 * s, FontStyle::Bold, 0.0) / s;
        let caret_w = 1.5;
        let total = tw + 2.0 + caret_w;
        let start = vx + (STEP_VAL_W - total) * 0.5;
        if !ui.edit_buffer.is_empty() {
            text_at(
                text,
                &ui.edit_buffer,
                start,
                cy,
                14.0,
                FontStyle::Bold,
                white,
                Align::Left,
                s,
            );
        }
        if (ui.time * 1.7).fract() < 0.62 {
            text.rounded_rect(
                (start + tw + 2.0) * s,
                (cy - 8.0) * s,
                caret_w * s,
                16.0 * s,
                0.75 * s,
                [ui.accent[0], ui.accent[1], ui.accent[2], 1.0],
            );
        }
    } else {
        text_at(
            text,
            &value.to_string(),
            vx + STEP_VAL_W * 0.5,
            cy,
            14.0,
            FontStyle::Bold,
            white,
            Align::Center,
            s,
        );
    }

    // plus
    let px = vx + STEP_VAL_W + STEP_GAP;
    let hov = if ui.hovered == Some(inc) { ui.hover_t } else { 0.0 };
    let prs = if ui.pressed == Some(inc) { ui.press_t } else { 0.0 };
    draw_step(text, px, hov, prs, inc_enabled, true);
    if inc_enabled {
        hits.push((inc, [px, y, STEP_W, CTRL_H]));
    }
}

/// Draw the whole interface. Returns the clickable rects (logical pixels) for
/// every control that was drawn this frame.
fn draw_ui(text: &mut TextSystem, ui: &UiSnapshot, w: f32, h: f32) -> Vec<(UiAction, [f32; 4])> {
    let s = ui.scale.max(0.5);
    let lw = w / s;
    let lh = h / s;
    let cjk = text.has_cjk();
    // touch screens get roomier controls and bigger type
    let touch = ui.touch_mode;
    let zoom = if touch { 1.18 } else { 1.0 };
    let margin = if lw < 1100.0 { 28.0 } else { 44.0 };
    let mut hits: Vec<(UiAction, [f32; 4])> = Vec::with_capacity(28);

    let rolling_num = match ui.phase {
        Phase::Rolling { current, .. } => Some(ui.range.value(current)),
        Phase::Idle => None,
    };
    let settled_num = if rolling_num.is_none() {
        ui.selected_value
    } else {
        None
    };
    let rolling = rolling_num.is_some();

    // One accent, one ink. No secondary hue anywhere in the interface.
    let white = INK;
    let soft = INK_SOFT;
    let muted = INK_MUTED;
    let accent = accent_a(1.0);
    let accent_bright = [ACCENT[0] * 1.04, ACCENT[1] * 1.06, ACCENT[2] * 1.08, 1.0];

    // ---------------------------------------------------------------- title
    let title = if cjk { "幸运抽号" } else { "Lucky Draw" };
    text.text_shadowed(
        title,
        margin * s,
        (margin - 6.0) * s,
        (46.0 * zoom) * s,
        FontStyle::Bold,
        white,
        Align::Left,
        2.0 * s,
        -0.022,
    );
    let subtitle = if cjk {
        format!(
            "{}–{} 共 {} 个号码，随机选出今天的幸运数字",
            ui.range.min,
            ui.range.max,
            ui.range.count()
        )
    } else {
        format!(
            "Pick one lucky number from {} to {}",
            ui.range.min, ui.range.max
        )
    };
    text.text(
        &subtitle,
        margin * s,
        (margin + 54.0 * zoom) * s,
        (15.0 * zoom) * s,
        FontStyle::Regular,
        soft,
        Align::Left,
    );

    // ---------------------------------------------------------- result card
    let card_w = 286.0;
    let card_h = 196.0;
    let cx = lw - margin - card_w;
    let cy = margin - 8.0;

    let blur = 24.0;
    text.soft_shadow(
        (cx - blur) * s,
        (cy + 10.0 - blur) * s,
        (card_w + blur * 2.0) * s,
        (card_h + blur * 2.0) * s,
        (26.0 + blur * 0.4) * s,
        blur * s,
        [0.0, 0.0, 0.0, 0.50],
    );
    text.rounded_rect(
        cx * s,
        cy * s,
        card_w * s,
        card_h * s,
        26.0 * s,
        [SURFACE[0], SURFACE[1], SURFACE[2], 0.92],
    );
    if rolling || settled_num.is_some() {
        text.rounded_rect(
            cx * s,
            cy * s,
            card_w * s,
            card_h * s,
            26.0 * s,
            accent_a(0.05),
        );
    }
    text.rounded_outline(
        cx * s,
        cy * s,
        card_w * s,
        card_h * s,
        26.0 * s,
        1.5 * s,
        if rolling || settled_num.is_some() { accent_a(0.50) } else { [1.0, 1.0, 1.0, 0.10] },
    );

    // status dot + label pair
    text.rounded_rect(
        (cx + 24.0) * s,
        (cy + 26.0) * s,
        8.0 * s,
        8.0 * s,
        4.0 * s,
        if rolling || settled_num.is_some() { accent } else { muted },
    );
    let card_label = if cjk { "本次抽中" } else { "CURRENT PICK" };
    text_at(
        text,
        card_label,
        cx + 40.0,
        cy + 30.0,
        15.0,
        FontStyle::Regular,
        soft,
        Align::Left,
        s,
    );
    text_at_tr(
        text,
        "LUCKY NUMBER",
        cx + card_w - 24.0,
        cy + 30.0,
        10.5,
        FontStyle::Bold,
        muted,
        Align::Right,
        0.085,
        s,
    );

    let center_x = cx + card_w * 0.5;
    let center_y = cy + 101.0;
    let base_px = match ui.range.max.to_string().len() {
        1 => 102.0,
        2 => 94.0,
        _ => 74.0,
    };
    let (big_text, big_color, big_px) = if let Some(n) = rolling_num {
        // the rolling number is a bright warm ink, not a hue change
        let pulse = 0.88 + 0.12 * (ui.time * 22.0).sin();
        (
            n.to_string(),
            [0.98 * pulse, 0.93 * pulse, 0.84 * pulse, 1.0],
            base_px,
        )
    } else if let Some(n) = settled_num {
        (n.to_string(), accent_bright, base_px * ui.pop_scale)
    } else {
        ("?".to_string(), [0.42, 0.41, 0.40, 0.95], 84.0)
    };
    let big_top = text.centered_top(&big_text, big_px * s, FontStyle::Bold, center_y * s);
    text.text_tracked(
        &big_text,
        center_x * s,
        big_top + 3.0 * s,
        big_px * s,
        FontStyle::Bold,
        [0.0, 0.0, 0.0, 0.45],
        Align::Center,
        -0.02,
    );
    text.text_tracked(
        &big_text,
        center_x * s,
        big_top,
        big_px * s,
        FontStyle::Bold,
        big_color,
        Align::Center,
        -0.02,
    );

    text.rounded_rect(
        (cx + 24.0) * s,
        (cy + 146.0) * s,
        (card_w - 48.0) * s,
        1.0 * s,
        0.5 * s,
        [1.0, 1.0, 1.0, 0.08],
    );

    let (status, status_color) = if rolling {
        (
            if cjk {
                "正在抽取，请稍候…".to_string()
            } else {
                "Drawing...".to_string()
            },
            [0.98, 0.93, 0.84, 1.0],
        )
    } else if let Some(n) = settled_num {
        (
            if cjk {
                format!("恭喜！号码 {} 被选中", n)
            } else {
                format!("Lucky number {} selected!", n)
            },
            accent_bright,
        )
    } else {
        (
            if cjk {
                "准备好了吗？点击下方按钮开始".to_string()
            } else {
                "Ready? Click Start below".to_string()
            },
            soft,
        )
    };
    text_at(
        text,
        &status,
        center_x,
        cy + 168.0,
        13.5,
        FontStyle::Regular,
        status_color,
        Align::Center,
        s,
    );

    // ---------------------------------------------------------- range editor
    let bar_x = margin;
    let bar_y = margin + 90.0 * zoom;
    let bar_cy = bar_y + CTRL_H * 0.5;
    let r_label = if cjk { "抽取范围" } else { "RANGE" };
    let r_label_px = 12.0;
    let r_label_w = text.measure_tracked(r_label, r_label_px * s, FontStyle::Bold, 0.05) / s;
    text_at_tr(
        text,
        r_label,
        bar_x,
        bar_cy,
        r_label_px,
        FontStyle::Bold,
        muted,
        Align::Left,
        0.05,
        s,
    );
    let mut x = bar_x + r_label_w + 12.0;

    draw_stepper(
        text,
        &mut hits,
        x,
        bar_y,
        s,
        ui,
        ui.range.min,
        EditField::Min,
        UiAction::MinDec,
        UiAction::MinInc,
        UiAction::FocusMin,
        stepper_enabled(ui.range, UiAction::MinDec),
        stepper_enabled(ui.range, UiAction::MinInc),
    );
    x += STEPPER_W;

    let sep = if cjk { "至" } else { "to" };
    let sep_px = 12.0;
    let sep_w = text.measure(sep, sep_px * s, FontStyle::Regular) / s;
    text_at(
        text,
        sep,
        x + 9.0,
        bar_cy,
        sep_px,
        FontStyle::Regular,
        soft,
        Align::Left,
        s,
    );
    x += 9.0 + sep_w + 9.0;

    draw_stepper(
        text,
        &mut hits,
        x,
        bar_y,
        s,
        ui,
        ui.range.max,
        EditField::Max,
        UiAction::MaxDec,
        UiAction::MaxInc,
        UiAction::FocusMax,
        stepper_enabled(ui.range, UiAction::MaxDec),
        stepper_enabled(ui.range, UiAction::MaxInc),
    );
    x += STEPPER_W;

    // round status: how many numbers are still in the pool
    let round_label = if ui.round_complete {
        if cjk {
            "本轮已抽完，即将开始新一轮".to_string()
        } else {
            "Round complete - starting a new round".to_string()
        }
    } else if cjk {
        format!("本轮剩余 {} / {}", ui.remaining, ui.round_total)
    } else {
        format!("{} of {} left this round", ui.remaining, ui.round_total)
    };
    x += 16.0;
    text_at(
        text,
        &round_label,
        x,
        bar_cy,
        12.5,
        FontStyle::Bold,
        if ui.round_complete { accent_a(1.0) } else { soft },
        Align::Left,
        s,
    );
    x += text.measure(&round_label, 12.5 * s, FontStyle::Bold) / s;

    // presets: inline after the steppers when there is room, else wrap onto
    // as many rows as needed
    let chip_px = 12.0;
    let chip_h = 26.0;
    let chip_gap = 6.0;
    let row_gap = 6.0;
    let chips_max_x = cx - 16.0;
    let mut chips: Vec<(UiAction, String, f32)> = Vec::with_capacity(PRESETS.len());
    for (a, b) in PRESETS {
        let label = format!("{}–{}", a, b);
        let wch = text.measure_tracked(&label, chip_px * s, FontStyle::Bold, 0.02) / s + 22.0;
        chips.push((UiAction::Preset(a, b), label, wch));
    }
    let chips_w: f32 =
        chips.iter().map(|c| c.2).sum::<f32>() + chip_gap * (chips.len() as f32 - 1.0);
    let inline = x + 16.0 + chips_w <= chips_max_x;
    let mut cxp = if inline { x + 16.0 } else { bar_x };
    let mut chips_y = if inline {
        bar_y + (CTRL_H - chip_h) * 0.5
    } else {
        bar_y + CTRL_H + 8.0
    };
    for (action, label, wch) in &chips {
        if cxp > if inline { x + 16.0 } else { bar_x } && cxp + *wch > chips_max_x {
            cxp = bar_x;
            chips_y += chip_h + row_gap;
        }
        let active = *action == UiAction::Preset(ui.range.min, ui.range.max);
        let hov = if ui.hovered == Some(*action) { ui.hover_t } else { 0.0 };
        let prs = if ui.pressed == Some(*action) { ui.press_t } else { 0.0 };
        let lift = hov * 0.6 + prs;
        let (fill, line, col) = if active {
            (
                accent_a(0.20 + 0.10 * lift),
                accent_a(0.85),
                [0.98, 0.96, 0.92, 1.0],
            )
        } else {
            (
                [1.0, 1.0, 1.0, 0.045 + 0.06 * lift],
                [1.0, 1.0, 1.0, 0.14 + 0.28 * lift],
                [
                    0.78 + 0.14 * lift,
                    0.77 + 0.14 * lift,
                    0.75 + 0.14 * lift,
                    1.0,
                ],
            )
        };
        let inset = prs * 1.0;
        text.rounded_rect(
            (cxp + inset) * s,
            (chips_y + inset) * s,
            (*wch - inset * 2.0) * s,
            (chip_h - inset * 2.0) * s,
            ((chip_h - inset * 2.0) * 0.5) * s,
            fill,
        );
        text.rounded_outline(
            cxp * s,
            chips_y * s,
            *wch * s,
            chip_h * s,
            (chip_h * 0.5) * s,
            1.2 * s,
            line,
        );
        text_at_tr(
            text,
            label,
            cxp + *wch * 0.5,
            chips_y + chip_h * 0.5,
            chip_px,
            FontStyle::Bold,
            col,
            Align::Center,
            0.02,
            s,
        );
        hits.push((*action, [cxp, chips_y, *wch, chip_h]));
        cxp += *wch + chip_gap;
    }

    // ------------------------------------------------------- action buttons
    let key_label = if cjk { "空格" } else { "SPACE" };
    let main_ready = if cjk { "开始抽取" } else { "START DRAW" };
    let main_again = if cjk { "再抽一次" } else { "DRAW AGAIN" };
    let main_label = if ui.selected_value.is_some() && !ui.round_complete {
        main_again
    } else {
        main_ready
    };
    let roll_main = if cjk { "正在抽取" } else { "DRAWING" };
    let roll_dots = 1 + ((ui.time - ui.status_time) * 3.0).clamp(0.0, 9.0).floor() as usize % 3;
    let main_rolling = format!("{}{}", roll_main, ".".repeat(roll_dots));
    let main_rolling_w = format!("{}...", roll_main);
    let sub_commit = if cjk { "点击立即揭晓" } else { "click to reveal" };
    let reset_label = if cjk { "复位视角" } else { "Reset view" };
    let quit_label = if cjk { "退出" } else { "Quit" };
    let new_round_label = if cjk { "新一轮" } else { "New round" };

    let key_px = 12.5;
    let main_px = 15.0;
    let sub_px = 13.0;
    let sec_px = 13.5;
    let key_w = text.measure_tracked(key_label, key_px * s, FontStyle::Bold, 0.06) / s + 24.0;
    let w_main_ready = text.measure(main_ready, main_px * s, FontStyle::Bold) / s;
    let w_main_again = text.measure(main_again, main_px * s, FontStyle::Bold) / s;
    let w_main_show = w_main_ready.max(w_main_again);
    let w_main_roll = text.measure(&main_rolling_w, main_px * s, FontStyle::Bold) / s;
    let w_sub_commit = text.measure(sub_commit, sub_px * s, FontStyle::Regular) / s;

    let btn_h = 46.0;
    let draw_w = if rolling {
        18.0 + 9.0 + 10.0 + w_main_roll + 10.0 + w_sub_commit + 20.0
    } else if ui.round_complete {
        w_main_ready + 44.0
    } else {
        10.0 + key_w + 12.0 + w_main_show + 22.0
    };
    let sec_h = 36.0;
    let reset_w = text.measure(reset_label, sec_px * s, FontStyle::Bold) / s + 30.0;
    let quit_w = text.measure(quit_label, sec_px * s, FontStyle::Bold) / s + 30.0;
    let new_w = text.measure(new_round_label, sec_px * s, FontStyle::Bold) / s + 30.0;
    let gap_btn = 10.0;
    let total_w = draw_w + gap_btn + new_w + gap_btn + reset_w + gap_btn + quit_w;
    let btn_x0 = (lw - total_w) * 0.5;
    let btn_y = lh - margin - btn_h;
    let btn_cy = btn_y + btn_h * 0.5;

    // primary draw / reveal button: the accent is the only saturated surface
    let hov = if ui.hovered == Some(UiAction::Draw) { ui.hover_t } else { 0.0 };
    let prs = if ui.pressed == Some(UiAction::Draw) { ui.press_t } else { 0.0 };
    let lift = hov * 0.6 + prs;
    let inset = prs * 1.6;
    let bx = btn_x0 + inset;
    let by = btn_y + inset * 0.8;
    let bw = draw_w - inset * 2.0;
    let bh = btn_h - inset * 1.6;
    let br = bh * 0.5;
    let pblur = 16.0;
    text.soft_shadow(
        (btn_x0 - pblur) * s,
        (btn_y + 6.0 - pblur) * s,
        (draw_w + pblur * 2.0) * s,
        (btn_h + pblur * 2.0) * s,
        (btn_h * 0.5 + pblur * 0.4) * s,
        pblur * s,
        [0.0, 0.0, 0.0, 0.42],
    );
    text.rounded_rect(
        bx * s,
        by * s,
        bw * s,
        bh * s,
        br * s,
        [
            ACCENT[0] * (0.92 + 0.08 * lift),
            ACCENT[1] * (0.90 + 0.10 * lift),
            ACCENT[2] * (0.90 + 0.10 * lift),
            0.98,
        ],
    );
    hits.push((UiAction::Draw, [btn_x0, btn_y, draw_w, btn_h]));

    let on_accent = [0.11, 0.085, 0.045, 1.0];
    if rolling {
        let dot_pulse = 0.55 + 0.45 * (ui.time * 9.0).sin().abs();
        text.rounded_rect(
            (btn_x0 + 18.0) * s,
            (btn_cy - 4.5) * s,
            9.0 * s,
            9.0 * s,
            4.5 * s,
            [on_accent[0], on_accent[1], on_accent[2], dot_pulse],
        );
        let main_x = btn_x0 + 18.0 + 9.0 + 10.0;
        text_at(
            text,
            &main_rolling,
            main_x,
            btn_cy,
            main_px,
            FontStyle::Bold,
            on_accent,
            Align::Left,
            s,
        );
        text_at(
            text,
            sub_commit,
            main_x + w_main_roll + 10.0,
            btn_cy,
            sub_px,
            FontStyle::Regular,
            [on_accent[0] + 0.10 * (1.0 - hov), on_accent[1] + 0.10 * (1.0 - hov), on_accent[2] + 0.10 * (1.0 - hov), 1.0],
            Align::Left,
            s,
        );
    } else if ui.round_complete {
        // round complete: the primary action restarts the pool
        let label = if cjk { "新一轮" } else { "NEW ROUND" };
        text_at(
            text,
            label,
            btn_x0 + draw_w * 0.5,
            btn_cy,
            main_px,
            FontStyle::Bold,
            on_accent,
            Align::Center,
            s,
        );
    } else {
        let key_x = btn_x0 + 10.0;
        let key_h = 28.0;
        let key_y = btn_y + (btn_h - key_h) * 0.5;
        text.rounded_rect(
            key_x * s,
            key_y * s,
            key_w * s,
            key_h * s,
            8.0 * s,
            [on_accent[0], on_accent[1], on_accent[2], 0.16 + 0.10 * lift],
        );
        text.rounded_outline(
            key_x * s,
            key_y * s,
            key_w * s,
            key_h * s,
            8.0 * s,
            1.2 * s,
            [on_accent[0], on_accent[1], on_accent[2], 0.42 + 0.20 * lift],
        );
        text_at_tr(
            text,
            key_label,
            key_x + key_w * 0.5,
            btn_cy,
            key_px,
            FontStyle::Bold,
            on_accent,
            Align::Center,
            0.06,
            s,
        );
        let main_x = key_x + key_w + 12.0;
        text_at(
            text,
            main_label,
            main_x,
            btn_cy,
            main_px,
            FontStyle::Bold,
            on_accent,
            Align::Left,
            s,
        );
    }

    // secondary buttons: new round + reset view + quit
    let draw_secondary = |text: &mut TextSystem,
                          hits: &mut Vec<(UiAction, [f32; 4])>,
                          action: UiAction,
                          label: &str,
                          bx0: f32,
                          bw: f32,
                          danger: bool,
                          enabled: bool| {
        let hov = if ui.hovered == Some(action) { ui.hover_t } else { 0.0 };
        let prs = if ui.pressed == Some(action) { ui.press_t } else { 0.0 };
        let lift = if enabled { hov * 0.6 + prs } else { 0.0 };
        let y = btn_y + (btn_h - sec_h) * 0.5;
        let inset = prs * 1.2;
        let dim = if enabled { 1.0 } else { 0.38 };
        text.rounded_rect(
            (bx0 + inset) * s,
            (y + inset) * s,
            (bw - inset * 2.0) * s,
            (sec_h - inset * 2.0) * s,
            ((sec_h - inset * 2.0) * 0.5) * s,
            [
                SURFACE[0] + 0.06 * lift,
                SURFACE[1] + 0.06 * lift,
                SURFACE[2] + 0.06 * lift,
                0.88 * dim,
            ],
        );
        let line = if danger && hov > 0.01 {
            [0.90, 0.42, 0.38, (0.35 + 0.35 * hov + 0.15 * prs) * dim]
        } else {
            [1.0, 1.0, 1.0, (0.16 + 0.28 * lift) * dim]
        };
        text.rounded_outline(
            bx0 * s,
            y * s,
            bw * s,
            sec_h * s,
            (sec_h * 0.5) * s,
            1.3 * s,
            line,
        );
        let col = if danger && hov > 0.01 {
            [0.98, 0.72, 0.70, dim]
        } else {
            [0.82 + 0.14 * lift, 0.81 + 0.14 * lift, 0.80 + 0.14 * lift, dim]
        };
        text_at(
            text,
            label,
            bx0 + bw * 0.5,
            btn_cy,
            sec_px,
            FontStyle::Bold,
            col,
            Align::Center,
            s,
        );
        if enabled {
            hits.push((action, [bx0, y, bw, sec_h]));
        }
    };
    let new_x = btn_x0 + draw_w + gap_btn;
    let reset_x = new_x + new_w + gap_btn;
    let quit_x = reset_x + reset_w + gap_btn;
    draw_secondary(
        text,
        &mut hits,
        UiAction::NewRound,
        new_round_label,
        new_x,
        new_w,
        false,
        !ui.round_complete && ui.remaining < ui.round_total,
    );
    draw_secondary(
        text,
        &mut hits,
        UiAction::ResetCamera,
        reset_label,
        reset_x,
        reset_w,
        false,
        true,
    );
    draw_secondary(
        text,
        &mut hits,
        UiAction::Quit,
        quit_label,
        quit_x,
        quit_w,
        true,
        true,
    );

    // ------------------------------------------------------------- history
    let hist_label = if cjk { "最近抽中" } else { "RECENT" };
    let hist_px = 12.0;
    let hist_label_w = text.measure_tracked(hist_label, hist_px * s, FontStyle::Bold, 0.05) / s;
    let hist_x = margin;
    text_at_tr(
        text,
        hist_label,
        hist_x,
        btn_cy,
        hist_px,
        FontStyle::Bold,
        muted,
        Align::Left,
        0.05,
        s,
    );

    let chips_x = hist_x + hist_label_w + 12.0;
    if ui.history.is_empty() {
        let empty = if cjk { "暂无记录" } else { "No draws yet" };
        text_at(
            text,
            empty,
            chips_x,
            btn_cy,
            13.0,
            FontStyle::Regular,
            muted,
            Align::Left,
            s,
        );
    } else {
        let avail = btn_x0 - 18.0 - chips_x;
        let max_chips = ((avail + 8.0) / 46.0).floor().clamp(0.0, 6.0) as usize;
        let chip_w = 38.0;
        let chip_h = 28.0;
        let gap = 8.0;
        let pop = 1.0 + (ui.pop_scale - 1.0) * 0.6;
        for (k, &val) in ui.history.iter().take(max_chips).enumerate() {
            let cw = chip_w * if k == 0 { pop } else { 1.0 };
            let ch = chip_h * if k == 0 { pop } else { 1.0 };
            let x = chips_x + k as f32 * (chip_w + gap);
            let y = btn_cy - ch * 0.5;
            let (fill, line, col) = if k == 0 {
                (accent_a(0.18), accent_a(0.78), accent_bright)
            } else {
                (
                    [1.0, 1.0, 1.0, 0.05],
                    [1.0, 1.0, 1.0, 0.14],
                    [0.80, 0.79, 0.78, 0.96],
                )
            };
            text.rounded_rect(x * s, y * s, cw * s, ch * s, (ch * 0.5) * s, fill);
            text.rounded_outline(x * s, y * s, cw * s, ch * s, (ch * 0.5) * s, 1.2 * s, line);
            text_at(
                text,
                &val.to_string(),
                x + cw * 0.5,
                btn_cy,
                13.0,
                FontStyle::Bold,
                col,
                Align::Center,
                s,
            );
        }
    }

    // ---------------------------------------------------------- bottom hint
    let hint = if touch {
        if cjk {
            "单指拖动旋转 · 双指缩放平移 · 点按抽取"
        } else {
            "Drag to orbit · Two fingers to pan/zoom · Tap to draw"
        }
    } else if cjk {
        "左键拖动旋转 · 右键拖动平移 · 滚轮缩放"
    } else {
        "Drag to orbit · Right-drag to pan · Scroll to zoom"
    };
    text_at(
        text,
        hint,
        lw - margin,
        btn_cy,
        12.0,
        FontStyle::Regular,
        muted,
        Align::Right,
        s,
    );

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
            WindowEvent::CloseRequested => event_loop.exit(),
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
                } else {
                    match &event.logical_key {
                        Key::Named(NamedKey::Space) | Key::Named(NamedKey::Enter) => {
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
                self.camera.zoom_by(dy);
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
    event_loop.run_app(&mut app)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
            assert!(
                app.tiles[target].extra > SELECTED_EXTRA * 0.6,
                "the chosen block should have grown taller"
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
        assert!(app.tiles[last_winner].drawn > 0.6, "drawn blocks sink");
        // after the beat the round resets on its own
        for _ in 0..45 {
            app.update(0.05);
        }
        assert!(app.round_done_at.is_none());
        assert_eq!(app.remaining(), 6, "a new round starts with every number");
        // a slight spring overshoot is allowed but stays bounded
        assert!(app.tiles.iter().all(|t| t.drawn <= 1.4));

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
        let origin = TouchGestureOrigin {
            centroid: Vec2::new(200.0, 200.0),
            spread: 50.0,
            angle: 0.0,
            yaw: 0.0,
            pitch: cam.pitch,
            zoom: 1.0,
            pan: Vec2::ZERO,
        };
        // fingers move apart to 1.25x the spread: zoom shrinks to 0.8; the
        // centroid shifts right by 10 px: the board follows the fingers
        cam.gesture_to(&origin, Vec2::new(210.0, 200.0), 62.5, 0.0, 0.05);
        assert!((cam.zoom_goal - 0.8).abs() < 1e-5, "spread ratio zooms: {}", cam.zoom_goal);
        assert!((cam.pan.x + 0.5).abs() < 1e-5, "the board follows the centroid: {} (expected -0.5)", cam.pan.x);
        assert!(cam.panning, "a two-finger gesture owns the camera while active");
        // twist: rotating the finger line by 30 degrees turns the camera too
        let origin2 = TouchGestureOrigin { angle: 0.0, ..origin };
        cam.gesture_to(&origin2, origin.centroid, origin.spread, 0.5, 0.05);
        assert!((cam.yaw - 0.5).abs() < 1e-4, "twist yaw: {}", cam.yaw);
        // zoom stays inside the board's limits
        cam.gesture_to(&origin, origin.centroid, 10000.0, 0.0, 0.05);
        assert!(cam.zoom_goal >= cam.zoom_min - 1e-6);
    }
}
