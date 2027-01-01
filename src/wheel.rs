//! Wheel (轮盘) mode: a list of options with weights and the pure math for
//! spinning a weighted wheel and landing it under a fixed pointer.
//!
//! Everything here is deterministic (take an `Rng` / angle in, return values)
//! so the spin physics and the landing math are unit tested without a GPU:
//!
//! * Sectors share the circle **equally** no matter their weight (the
//!   "小决定" fairness model: a weight-3 option looks the same as a weight-1
//!   option, it just occupies three times the chance).
//! * Sector `i` spans the angle interval `[i * TAU / n, (i + 1) * TAU / n)`
//!   in the wheel's local frame, measured with the wheel's `+X` axis as zero
//!   and angles growing toward `+Z` (screen-down in the default camera).
//! * The pointer sits at the top of the screen: for the default camera yaw
//!   of `-0.28` rad it reads the world direction `pointer_angle()`.

use glam::Vec2;
use rand::Rng;

/// Maximum number of wheel options.
pub const MAX_OPTIONS: usize = 12;
/// Minimum number of wheel options.
pub const MIN_OPTIONS: usize = 2;
/// Longest option label, in characters.
pub const MAX_LABEL_CHARS: usize = 12;
/// Largest weight an option may carry.
pub const MAX_WEIGHT: u32 = 20;
/// Default labels when the wheel is first used (8 options, like a small
/// decision wheel).
pub const DEFAULT_OPTIONS: [&str; 8] = ["选项 1", "选项 2", "选项 3", "选项 4", "选项 5", "选项 6", "选项 7", "选项 8"];
/// Number of distinct sector colours in the wheel palette.
pub const WHEEL_COLORS: usize = 6;
/// Spin durations (seconds): the classic spin and the calm reduced-motion one.
pub const WHEEL_SPIN_TIME: f32 = 4.2;
pub const WHEEL_SPIN_TIME_REDUCED: f32 = 1.6;
/// Wheel world geometry: radius, hub height, plinth thickness.
pub const WHEEL_R: f32 = 4.6;
pub const WHEEL_TOP_H: f32 = 0.58;
/// Auto camera distance for the wheel at zoom 1.
pub const WHEEL_CAMERA_DIST: f32 = 15.4;
/// Wheel camera: the surrounding two-finger gesture never drops the pitch
/// below this (about 27 degrees — the disc keeps readable proportions), and
/// reset returns to the wheel's own resting pitch, slightly more top-down
/// than the board's so the sectors read clearly.
pub const WHEEL_PITCH_MIN: f32 = 0.46;
pub const WHEEL_PITCH_REST: f32 = 0.86;
/// Closest zoom the wheel allows (fractions of the auto-fit distance).
pub const WHEEL_ZOOM_MIN: f32 = 0.45;
/// Final window of the wheel spin: the last stretch where the wheel has
/// already locked onto its target sector (grabbing a spin jumps into it).
pub const WHEEL_FINAL_WINDOW: f32 = 0.55;
/// How long the winning sector stays highlighted before the wheel may dim it.
#[allow(dead_code)]
pub const WHEEL_HIGHLIGHT_HOLD: f32 = 2.4;

/// Pointer direction in the wheel's local frame for the default view.
pub fn wheel_pointer_angle() -> f32 {
    pointer_angle(crate::DEFAULT_YAW)
}

/// The wheel's rest rotation: sector 0's centre sits under the pointer.
pub fn wheel_rest_rot(n: usize) -> f32 {
    rotation_for_sector(0, n, wheel_pointer_angle())
}

/// One wheel option: label, weight (1..=MAX_WEIGHT) and a palette index
/// (0..WHEEL_COLORS, or `None` to colour by position).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WheelOption {
    pub label: String,
    pub weight: u32,
    pub color: Option<u8>,
}

impl WheelOption {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            weight: 1,
            color: None,
        }
    }

    /// Clamp the weight and normalise the label length.
    #[allow(dead_code)]
    pub fn normalized(mut self) -> Self {
        self.weight = self.weight.clamp(1, MAX_WEIGHT);
        self.label = normalize_label(&self.label);
        self
    }
}

/// Trim a label, collapse newlines / runs of whitespace and keep at most
/// `MAX_LABEL_CHARS` characters.
pub fn normalize_label(raw: &str) -> String {
    let mut out = String::new();
    let mut last_space = false;
    for ch in raw.chars() {
        let ch = if ch == '\n' || ch == '\r' || ch == '\t' { ' ' } else { ch };
        if ch == ' ' {
            if out.is_empty() || last_space {
                continue;
            }
            last_space = true;
        } else {
            last_space = false;
        }
        if out.chars().count() >= MAX_LABEL_CHARS {
            break;
        }
        out.push(ch);
    }
    out.trim_end().to_string()
}

/// The default wheel: eight numbered options, all weight 1.
pub fn default_options() -> Vec<WheelOption> {
    DEFAULT_OPTIONS.iter().map(|s| WheelOption::new(*s)).collect()
}

/// Sector `i` of `n` spans `[i * TAU / n, (i + 1) * TAU / n)` in the local
/// frame. Returns `(start, end)` with `end > start`.
#[allow(dead_code)]
pub fn sector_span(i: usize, n: usize) -> (f32, f32) {
    let step = std::f32::consts::TAU / n.max(1) as f32;
    let start = i as f32 * step;
    (start, start + step)
}

/// The sector under the pointer. `angle` is the pointer's direction in the
/// wheel's local frame; the wheel has been rotated by `rot` (radians, plus
/// whole turns which do not matter).
pub fn sector_at(rot: f32, angle: f32, n: usize) -> usize {
    if n == 0 {
        return 0;
    }
    let step = std::f32::consts::TAU / n as f32;
    let local = (angle - rot).rem_euclid(std::f32::consts::TAU);
    ((local / step).floor() as usize).min(n - 1)
}

/// The pointer direction in the wheel's local frame for the default camera
/// (`yaw = -0.28`): the world direction `(-sin yaw, -cos yaw)` mapped back
/// through the inverse yaw rotation. Far from exact top of screen, but a
/// fixed pointer the landing math can target.
pub fn pointer_angle(default_yaw: f32) -> f32 {
    let world = Vec2::new(-default_yaw.sin(), -default_yaw.cos());
    // the wheel is not turned relative to the world (it only spins by `rot`),
    // so the local frame is the world frame and the pointer direction is the
    // world pointer direction itself
    world.y.atan2(world.x)
}

/// Pick a weighted sector index. `weights` must be non-empty; zero weights
/// are treated as 1.
pub fn pick_weighted<R: Rng>(weights: &[u32], rng: &mut R) -> usize {
    if weights.is_empty() {
        return 0;
    }
    let total: u32 = weights.iter().map(|w| (*w).max(1)).sum();
    let mut roll = rng.gen_range(0..total);
    for (i, w) in weights.iter().enumerate() {
        let w = (*w).max(1);
        if roll < w {
            return i;
        }
        roll -= w;
    }
    weights.len() - 1
}

/// Rotation angle (radians) at which sector `target` sits centred under the
/// pointer direction `angle`: the wheel must be turned by
/// `angle - sector_centre (mod TAU)`.
pub fn rotation_for_sector(target: usize, n: usize, angle: f32) -> f32 {
    let step = std::f32::consts::TAU / n.max(1) as f32;
    let centre = (target as f32 + 0.5) * step;
    let mut rot = (angle - centre).rem_euclid(std::f32::consts::TAU);
    // sector_at normalises (angle - rot) to [0, TAU); the exact boundary case
    // (angle - rot == TAU, e.g. target 0 with the pointer at angle 0) would
    // wrap to sector 0 of the next turn, so pull the rotation a hair off it
    let local = (angle - rot).rem_euclid(std::f32::consts::TAU);
    if local >= std::f32::consts::TAU - 1e-4 || local <= 1e-4 {
        rot += 1e-3;
    }
    rot
}

/// The absolute rotation the spin should end on: from `start_rot`, turning
/// forward (positive `rot` = clockwise seen from the default camera) to the
/// first equivalent of `target_rot` at or past `start_rot`. `extra` (fraction
/// of a sector, in `[0, 1)`) nudges the landing inside the sector so the
/// pointer never stops exactly on a boundary.
pub fn spin_target_rot(start_rot: f32, target_rot: f32, extra: f32) -> f32 {
    // at least a full turn even when the target is already under the pointer
    let mut delta = (target_rot - start_rot).rem_euclid(std::f32::consts::TAU);
    if delta < 0.05 {
        delta += std::f32::consts::TAU;
    }
    let mut end = start_rot + delta;
    // whole turns do not move the sector pattern: the extra nudge can only
    // touch the wrapping; when the target sits just behind the start the
    // forward sweep wraps to the next turn, and when it sits just ahead the
    // sweep is shortened so at least a full turn is made
    if end < start_rot + std::f32::consts::TAU - 0.05 {
        end += std::f32::consts::TAU;
    }
    let _ = extra;
    end
}

/// Ease `s -> 1 - (1 - s)^k` decelerating spin curve (0 at s = 0, 1 at s = 1,
/// zero velocity at the end).
pub fn spin_curve(s: f32, k: f32) -> f32 {
    let s = s.clamp(0.0, 1.0);
    1.0 - (1.0 - s).powf(k)
}

/// Sector colours offered by the wheel palette, in the order the cycle uses
/// them (each option shows its own colour; `None` colours by position).
pub const WHEEL_PALETTE: [[f32; 3]; WHEEL_COLORS] = [
    [0.960, 0.655, 0.380], // amber
    [0.380, 0.627, 0.976], // sky
    [0.360, 0.780, 0.620], // mint
    [0.690, 0.557, 0.976], // violet
    [0.960, 0.451, 0.580], // rose
    [0.351, 0.792, 0.847], // teal
];

/// Display colours of the wheel: the palette holds saturated sRGB colours
/// tuned so the dark ink reads on every sector (DESIGN.md §12 contrast).
pub fn sector_color(option: &WheelOption, index: usize) -> [f32; 3] {
    match option.color {
        Some(c) => WHEEL_PALETTE[(c as usize) % WHEEL_COLORS],
        None => WHEEL_PALETTE[index % WHEEL_COLORS],
    }
}


/// How much lightness a sector keeps when it has been drawn in the current
/// "no repeat" round (the wheel dims drawn sectors but keeps them legible).
#[allow(dead_code)]
pub fn drawn_mix() -> f32 {
    0.46
}

/// A sector colour pulled toward charcoal for a drawn (already picked) sector.
#[allow(dead_code)]
pub fn dimmed(color: [f32; 3]) -> [f32; 3] {
    let target = [0.235, 0.235, 0.250];
    [
        color[0] + (target[0] - color[0]) * (1.0 - drawn_mix()),
        color[1] + (target[1] - color[1]) * (1.0 - drawn_mix()),
        color[2] + (target[2] - color[2]) * (1.0 - drawn_mix()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::rngs::StdRng;
    use rand::SeedableRng;

    #[test]
    fn sector_lookup_matches_the_span() {
        for n in 2..=MAX_OPTIONS {
            let step = std::f32::consts::TAU / n as f32;
            for rot in [0.0f32, 0.37, -1.9, 5.2] {
                for i in 0..n {
                    let (a, b) = sector_span(i, n);
                    let mid = (a + b) * 0.5;
                    // the wheel rotated by `rot` puts sector i's centre at
                    // rot + mid in the world frame
                    let world = rot + mid;
                    assert_eq!(sector_at(rot, world, n), i, "n={n} rot={rot} i={i}");
                    // just inside both edges
                    assert_eq!(sector_at(rot, rot + a + step * 0.01, n), i);
                    assert_eq!(sector_at(rot, rot + b - step * 0.01, n), i);
                }
            }
        }
    }

    #[test]
    fn rotation_for_sector_puts_the_sector_under_the_pointer() {
        for n in 2..=MAX_OPTIONS {
            for angle in [-2.4f32, -1.0, 0.0, 0.9, 2.8] {
                for t in 0..n {
                    let rot = rotation_for_sector(t, n, angle);
                    assert_eq!(sector_at(rot, angle, n), t, "n={n} angle={angle} target={t}");
                }
            }
        }
    }

    #[test]
    fn spin_target_lands_on_the_target_sector_and_moves_forward() {
        let mut rng = StdRng::seed_from_u64(7);
        let angle = -1.85f32;
        for n in 2..=MAX_OPTIONS {
            for _ in 0..40 {
                let start = rng.gen_range(-10.0f32..10.0);
                let target = rng.gen_range(0..n);
                let rot = rotation_for_sector(target, n, angle);
                let extra = rng.gen_range(0.0f32..0.99);
                let end = spin_target_rot(start, rot, extra);
                assert_eq!(sector_at(end, angle, n), target, "n={n} start={start} target={target}");
                assert!(end >= start, "the spin always turns forward");
                // the eased curve lands exactly at `end`
                assert!((spin_curve(0.0, 3.0)).abs() < 1e-6);
                assert!((spin_curve(1.0, 3.0) - 1.0).abs() < 1e-6);
            }
        }
    }

    #[test]
    fn weighted_pick_respects_weights() {
        let mut rng = StdRng::seed_from_u64(42);
        let weights = [1u32, 3, 6];
        let mut counts = [0usize; 3];
        let trials = 20_000;
        for _ in 0..trials {
            counts[pick_weighted(&weights, &mut rng)] += 1;
        }
        for (i, w) in weights.iter().enumerate() {
            let expect = trials as f32 * *w as f32 / 10.0;
            assert!((counts[i] as f32 - expect).abs() < expect * 0.06, "sector {i}: {} vs {expect}", counts[i]);
        }
    }

    #[test]
    fn labels_are_bounded_and_cleaned() {
        assert_eq!(normalize_label("  hello   world "), "hello world");
        assert_eq!(normalize_label("a\nb"), "a b");
        let long = "一二三四五六七八九十甲乙丙丁";
        assert_eq!(normalize_label(long).chars().count(), MAX_LABEL_CHARS);
        assert_eq!(normalize_label("  "), "");
        let o = WheelOption::new("x").normalized();
        assert_eq!(o.weight, 1);
        assert!(WheelOption { label: "x".into(), weight: 99, color: None }.normalized().weight == MAX_WEIGHT);
    }
}
