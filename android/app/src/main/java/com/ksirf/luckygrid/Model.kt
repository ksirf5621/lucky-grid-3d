package com.ksirf.luckygrid

import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.sin

// ---------------------------------------------------------------------------
// Board layout constants (same proportions as the desktop build)
// ---------------------------------------------------------------------------

const val MIN_VALUE = 1
const val MAX_VALUE = 32768
const val MIN_COUNT = 2
const val MAX_COUNT = 32768 // up to 182 x 181

const val PITCH = 1.035f // block footprint 1.0 + a 0.035 seam
const val TILE_SIZE = 1.0f
const val TILE_HEIGHT = 0.46f
const val BOARD_PAD = 0.46f // board rim around the block grid
const val BOARD_HEIGHT = 0.46f // taller plinth (kept in proportion with the rim)

// Blocks never move off the board: highlighting extrudes them upward.
const val SELECTED_EXTRA = 0.52f // extra height of the winning block
const val ROLL_EXTRA = 0.10f // extra height of the rolling candidate
const val INTRO_EXTRA = -TILE_HEIGHT + 0.015f // intro grows blocks out of the board
// Already-drawn numbers (this round): the block ONLY gets shorter (its top
// drops, its footprint stays the full tile size) and is dimmed; the free
// numbers stand proud and bright. Never shrunk sideways.
const val DRAWN_SINK = 0.32f

const val ROLL_DURATION = 2.2f
const val ROLL_FINAL_WINDOW = 0.32f
// Reduced-motion alternative: a short, calm roll with no fast highlight strobe.
const val REDUCED_ROLL_DURATION = 0.9f
const val REDUCED_ROLL_FINAL_WINDOW = 0.24f

const val DEFAULT_YAW = -0.28f
const val DEFAULT_PITCH = 0.67f
const val DEFAULT_ZOOM = 1f
// Yaw is free (full 360°). Pitch swings from a low, grazing angle to almost
// straight down; below PITCH_MIN the camera would dip under the board.
const val PITCH_MIN = 0.10f
const val PITCH_MAX = 1.50f
// Rendered pitch never crosses straight down (where an up-vector of world Y
// would flip the image); the rubber band stays far from the pole.
const val PITCH_VIEW_MAX = 1.52f
const val PITCH_UP_BLEND_START = 1.15f
const val PITCH_RUBBER_DIM = 0.10f
// Zoom is relative to the auto-fit distance (1.0 = the whole board fills the
// stage). Zooming out is soft-limited; zooming in adapts to the grid so a
// single block of a 182 x 181 board can still be brought up to a readable size.
const val ZOOM_OUT_MAX = 2.2f
const val ZOOM_IN_BASE = 1.6f
const val ZOOM_IN_PER_TILE = 0.08f
const val ZOOM_IN_ABS_MIN = 0.04f
// When a board is so large that its blocks are smaller than this at zoom 1,
// revealing the winner flies the camera down to it (at FLY_TARGET_TILE_PX).
const val FLY_MIN_TILE_PX = 34f
const val FLY_TARGET_TILE_PX = 48f
// Vertical field of view in degrees; shared with the projection and pan math.
const val FOV_Y = 34f
// Base look-at point of the camera (the pan offset is added on top).
const val TARGET_X = 0f
const val TARGET_Y = 0.16f
const val TARGET_Z = 0.08f
// Auto camera distance = CAMERA_K * (grid side + 1.1); 6 x 6 lands at ~15.2.
const val CAMERA_K = 2.14f
// Orbit flick projection: how far (seconds of coasting) release velocity
// carries the camera before the spring settles it.
const val ORBIT_PROJECT_TAU = 0.22f
// Boards up to this many blocks use the per-tile painter's renderer (full 3D
// faces, depth-sorted); larger boards use the batched drawVertices renderer.
const val SMALL_BOARD_LIMIT = 400

val PRESETS: List<Pair<Int, Int>> = listOf(
    1 to 9,
    1 to 36,
    1 to 49,
    1 to 100,
    1 to 144,
    1 to 256,
    1 to 1000,
    1 to 4096,
    1 to 16384,
    1 to 32768,
    2 to 32768,
)

/** Zoom limits for a [cols] x [rows] board: (closest, farthest) relative to the auto-fit distance. */
fun zoomLimitsFor(cols: Int, rows: Int): Pair<Float, Float> {
    val maxDim = maxOf(cols, rows).coerceAtLeast(1).toFloat()
    val zoomIn = maxOf(ZOOM_IN_BASE, maxDim * ZOOM_IN_PER_TILE)
    return maxOf(1f / zoomIn, ZOOM_IN_ABS_MIN) to ZOOM_OUT_MAX
}

/** Number of decimal digits in [value] (1-5 for values up to 32768). */
fun digitCount(value: Int): Int {
    var v = maxOf(value, 1)
    var n = 1
    while (v >= 10) {
        v /= 10
        n++
    }
    return n
}

/** Inclusive number range that is drawn from, e.g. 1..=36. */
data class NumberRange(val min: Int, val max: Int) {
    val count: Int get() = max - min + 1

    /** The number printed on block [index] (0-based). */
    fun value(index: Int): Int = min + index

    fun contains(v: Int): Boolean = v in min..max

    companion object {
        /** Clamp any user input into a valid range: values 1..=32768 and 2..=32768 numbers. */
        fun normalized(min: Int, max: Int): NumberRange {
            val lo = min.coerceIn(MIN_VALUE, MAX_VALUE - MIN_COUNT + 1)
            var hi = maxOf(max, lo + MIN_COUNT - 1).coerceAtMost(MAX_VALUE)
            if (hi - lo + 1 > MAX_COUNT) hi = lo + MAX_COUNT - 1
            return NumberRange(lo, hi)
        }
    }
}

/**
 * Grid shape for [count] blocks: as square as possible, e.g. 36 -> 6 x 6,
 * 10 -> 4 x 3, 100 -> 10 x 10.
 */
fun gridDims(count: Int): Pair<Int, Int> {
    val n = count.coerceAtLeast(1)
    var cols = 1
    while (cols * cols < n) cols++
    return cols to (n + cols - 1) / cols
}

fun boardDims(cols: Int, rows: Int): Pair<Float, Float> =
    (cols * PITCH + BOARD_PAD * 2f) to (rows * PITCH + BOARD_PAD * 2f)

/**
 * World-space centre of block [index] as (x, z): row-major from the back-left,
 * with an incomplete last row centred under the rows above it.
 */
fun tileCenter(index: Int, cols: Int, rows: Int, count: Int): Pair<Float, Float> {
    val col = index % cols
    val row = index / cols
    val rowLen = if (row + 1 == rows) count - row * cols else cols
    val colOff = (cols - rowLen) * 0.5f
    val x = (col + colOff - (cols - 1) * 0.5f) * PITCH
    val z = (row - (rows - 1) * 0.5f) * PITCH
    return x to z
}

/** Camera distance at which a [cols] x [rows] board fills the stage. */
fun autoCameraDistance(cols: Int, rows: Int): Float = CAMERA_K * (maxOf(cols, rows) + 1.1f)

enum class StepAction { MinDec, MinInc, MaxDec, MaxInc }

fun stepperEnabled(range: NumberRange, action: StepAction): Boolean {
    val count = range.count
    return when (action) {
        StepAction.MinDec -> range.min > MIN_VALUE && count < MAX_COUNT
        StepAction.MinInc -> count > MIN_COUNT
        StepAction.MaxDec -> count > MIN_COUNT
        StepAction.MaxInc -> range.max < MAX_VALUE && count < MAX_COUNT
    }
}

/** Keeps only digits in a range text field (at most five: values are 1..=32768). */
fun sanitizeDigits(text: String, maxLen: Int = 5): String = text.filter { it.isDigit() }.take(maxLen)

/** Parses the two text fields of the range dialog; empty fields fall back sensibly. */
fun rangeFromInput(minText: String, maxText: String): NumberRange {
    val a = minText.toIntOrNull() ?: MIN_VALUE
    val b = maxText.toIntOrNull() ?: (a + MIN_COUNT - 1)
    return NumberRange.normalized(a, b)
}

fun smooth01(x: Float): Float {
    val t = x.coerceIn(0f, 1f)
    return t * t * (3f - 2f * t)
}

fun hash01(x: Float): Float {
    val s = kotlin.math.sin(x * 127.1f + 311.7f) * 43758.5453f
    return s - kotlin.math.floor(s)
}

/** Rubber-banding past a soft limit: 1:1 inside, asymptotically at most `0.55 * dim` past it. */
fun rubberAdd(value: Float, delta: Float, min: Float, max: Float, dim: Float): Float {
    val c = 0.55f
    val raw = value + delta
    val inside = raw.coerceIn(min, max)
    val over = raw - inside
    return if (over == 0f) raw else inside + over * dim * c / (dim + c * abs(over))
}

/**
 * Critically/under-damped spring step (Apple fluid-interface terms): [response]
 * is the time to reach the target, [damping] 1.0 = no overshoot, < 1.0 = bounce.
 * Writes (x, v) into [out] so per-tile loops do not allocate.
 */
fun springStepInto(
    x: Float, v: Float, target: Float, dt: Float, response: Float, damping: Float, out: FloatArray,
) {
    if (dt <= 0f) {
        out[0] = x
        out[1] = v
        return
    }
    val omega = (Math.PI * 2.0 / maxOf(response, 0.05f)).toFloat()
    val steps = ceil(dt * 240f).toInt().coerceAtLeast(1)
    val h = dt / steps
    var px = x
    var pv = v
    var k = 0
    while (k < steps) {
        val acc = omega * omega * (target - px) - 2f * damping * omega * pv
        pv += acc * h
        px += pv * h
        k++
    }
    out[0] = px
    out[1] = pv
}

private val springTmp = FloatArray(2)

fun springStep(x: Float, v: Float, target: Float, dt: Float, response: Float, damping: Float): Pair<Float, Float> {
    springStepInto(x, v, target, dt, response, damping, springTmp)
    return springTmp[0] to springTmp[1]
}

/**
 * Orbit/pan camera: 1:1 drag with free 360° yaw, flick momentum, rubber-banded
 * pitch, ground-plane pan clamped to the board, and zoom limits that adapt to
 * the board size.
 */
class CameraState {
    var yaw = DEFAULT_YAW
    var yawVel = 0f
    var pitch = DEFAULT_PITCH
    var pitchVel = 0f
    var zoom = DEFAULT_ZOOM
    var zoomVel = 0f
    var yawRest = DEFAULT_YAW
    var pitchRest = DEFAULT_PITCH
    var zoomGoal = DEFAULT_ZOOM
    var zoomMin = zoomLimitsFor(6, 6).first
    var zoomMax = zoomLimitsFor(6, 6).second
    // pan: offset of the look-at target from the base point, in world XZ
    var panX = 0f
    var panZ = 0f
    var panGoalX = 0f
    var panGoalZ = 0f
    var panVelX = 0f
    var panVelZ = 0f
    var panBoundsX = 0f
    var panBoundsZ = 0f
    var dragging = false
    var panning = false

    /** Look-at point including the current pan offset. */
    fun targetX(): Float = TARGET_X + panX
    fun targetZ(): Float = TARGET_Z + panZ

    /** Adapt zoom limits and pan bounds to a new board size. */
    fun setBoard(cols: Int, rows: Int) {
        val (zmin, zmax) = zoomLimitsFor(cols, rows)
        zoomMin = zmin
        zoomMax = zmax
        zoomGoal = zoomGoal.coerceIn(zoomMin, zoomMax)
        val (bw, bd) = boardDims(cols, rows)
        panBoundsX = bw * 0.5f
        panBoundsZ = bd * 0.5f
        panGoalX = panGoalX.coerceIn(-panBoundsX, panBoundsX)
        panGoalZ = panGoalZ.coerceIn(-panBoundsZ, panBoundsZ)
        panX = panX.coerceIn(-panBoundsX, panBoundsX)
        panZ = panZ.coerceIn(-panBoundsZ, panBoundsZ)
    }

    fun reset() {
        // back to the default view the short way round when the camera has been
        // spun several turns
        val tau = (Math.PI * 2.0).toFloat()
        val pi = Math.PI.toFloat()
        // offset of yaw from the default angle, wrapped to (-pi, pi]; the nearest
        // turn-equivalent of the default view is yaw minus that offset
        val off = ((yaw - DEFAULT_YAW + pi) % tau + tau) % tau - pi
        yawRest = yaw - off
        pitchRest = DEFAULT_PITCH
        yawVel = 0f
        pitchVel = 0f
        zoomGoal = DEFAULT_ZOOM
        panGoalX = 0f
        panGoalZ = 0f
    }

    /** Pull back to the full-board overview (a new draw starts). */
    fun overview() {
        if (zoomGoal < 0.95f) zoomGoal = DEFAULT_ZOOM
        panGoalX = 0f
        panGoalZ = 0f
    }

    /** Fly to a block (world XZ) and zoom in to [zoom] (never zooming out). */
    fun flyTo(x: Float, z: Float, zoom: Float) {
        panGoalX = (x - TARGET_X).coerceIn(-panBoundsX, panBoundsX)
        panGoalZ = (z - TARGET_Z).coerceIn(-panBoundsZ, panBoundsZ)
        val zGoal = zoom.coerceIn(zoomMin, zoomMax)
        if (zGoal < zoomGoal) zoomGoal = zGoal
    }

    fun beginDrag() {
        dragging = true
        yawVel = 0f
        pitchVel = 0f
        // take hold of the view exactly where it is right now (any flick or
        // spring still running stops here instead of snapping later)
        yawRest = yaw
        pitchRest = pitch
    }

    /** 1:1 orbit tracking while the finger is down; yaw is free, pitch is rubber-banded. */
    fun dragBy(dxPx: Float, dyPx: Float) {
        val dyaw = -dxPx * 0.0065f
        val dpitch = -dyPx * 0.005f
        yaw += dyaw
        pitch = rubberAdd(pitch, dpitch, PITCH_MIN, PITCH_MAX, PITCH_RUBBER_DIM)
        yawRest = yaw
        pitchRest = pitch
    }

    /**
     * Release with velocity handoff: the spring starts from the on-screen value
     * carrying the finger's speed, projected forward to where the flick is going.
     */
    fun endDrag(velXPxPerSec: Float, velYPxPerSec: Float, fresh: Boolean, reducedMotion: Boolean) {
        dragging = false
        if (fresh && !reducedMotion) {
            val vYaw = (-velXPxPerSec * 0.0065f).coerceIn(-6f, 6f)
            val vPitch = (-velYPxPerSec * 0.005f).coerceIn(-6f, 6f)
            yawVel = vYaw
            pitchVel = vPitch
            yawRest = yaw + vYaw * ORBIT_PROJECT_TAU
            pitchRest = (pitch + vPitch * ORBIT_PROJECT_TAU).coerceIn(PITCH_MIN, PITCH_MAX)
        } else {
            yawVel = 0f
            pitchVel = 0f
            yawRest = yaw
            pitchRest = pitch.coerceIn(PITCH_MIN, PITCH_MAX)
        }
    }

    // ---- two-finger anchored gesture (pinch + pan + twist) ---------------
    // Mirrors the desktop `TouchGestureOrigin` / `CameraState::gesture_to`:
    // the board follows the fingers' centroid 1:1, their spread drives the
    // zoom and their twist turns the camera, all relative to the pose captured
    // when the second finger went down. Accumulating the per-event angle delta
    // (wrapped to the short arc) lets the twist go freely past a half turn
    // without ever snapping the view around.
    private var gActive = false
    private var gCentroidX = 0f
    private var gCentroidY = 0f
    private var gSpread = 1f
    private var gLastAngle = 0f
    private var gYawOffset = 0f
    private var gYaw = DEFAULT_YAW
    private var gZoom = DEFAULT_ZOOM
    private var gPanX = 0f
    private var gPanZ = 0f
    private var gWorldPerPx = 0.1f

    fun beginGesture(centroidX: Float, centroidY: Float, spread: Float, angle: Float, worldPerPx: Float) {
        dragging = false
        panning = true
        yawVel = 0f
        pitchVel = 0f
        panVelX = 0f
        panVelZ = 0f
        gActive = true
        gCentroidX = centroidX
        gCentroidY = centroidY
        gSpread = spread.coerceAtLeast(1f)
        gLastAngle = angle
        gYawOffset = 0f
        gYaw = yaw
        gZoom = zoomGoal
        gPanX = panX
        gPanZ = panZ
        gWorldPerPx = worldPerPx
        // the pitch stays exactly where it is for the whole two-finger gesture
        pitchRest = pitch
    }

    fun gestureTo(centroidX: Float, centroidY: Float, spread: Float, angle: Float) {
        if (!gActive) return
        var dAngle = angle - gLastAngle
        val pi = Math.PI.toFloat()
        val tau = pi * 2f
        while (dAngle > pi) dAngle -= tau
        while (dAngle < -pi) dAngle += tau
        gLastAngle = angle
        gYawOffset += dAngle
        yaw = gYaw + gYawOffset
        yawRest = yaw
        if (gSpread > 1f && spread > 1f) {
            val ratio = spread / gSpread
            val want = (gZoom / ratio).coerceIn(zoomMin, zoomMax)
            zoomGoal = rubberAdd(gZoom, want - gZoom, zoomMin, zoomMax, 0.35f)
        }
        val dx = centroidX - gCentroidX
        val dy = centroidY - gCentroidY
        val s = sin(yaw)
        val c = cos(yaw)
        // screen-right and away-from-camera directions on the ground plane
        val wx = c * (-dx * gWorldPerPx) + (-s) * (dy * gWorldPerPx)
        val wz = (-s) * (-dx * gWorldPerPx) + (-c) * (dy * gWorldPerPx)
        panX = (gPanX + wx).coerceIn(-panBoundsX, panBoundsX)
        panZ = (gPanZ + wz).coerceIn(-panBoundsZ, panBoundsZ)
        panGoalX = panX
        panGoalZ = panZ
    }

    fun endGesture() {
        gActive = false
        panning = false
        panGoalX = panX
        panGoalZ = panZ
        panVelX = 0f
        panVelZ = 0f
    }

    /** Two-finger pan: the board follows the fingers 1:1 in the ground plane. */
    fun beginPan() {
        panning = true
        panVelX = 0f
        panVelZ = 0f
        // hold the board where it is so a running pan spring never snaps away
        panGoalX = panX
        panGoalZ = panZ
    }

    fun panBy(dxPx: Float, dyPx: Float, worldPerPx: Float) {
        val s = sin(yaw)
        val c = cos(yaw)
        // screen-right and away-from-camera directions on the ground plane
        val wx = c * (-dxPx * worldPerPx) + (-s) * (dyPx * worldPerPx)
        val wz = (-s) * (-dxPx * worldPerPx) + (-c) * (dyPx * worldPerPx)
        panX = (panX + wx).coerceIn(-panBoundsX, panBoundsX)
        panZ = (panZ + wz).coerceIn(-panBoundsZ, panBoundsZ)
        panGoalX = panX
        panGoalZ = panZ
    }

    fun endPan() {
        panning = false
        panGoalX = panX
        panGoalZ = panZ
        panVelX = 0f
        panVelZ = 0f
    }

    /** Pinch zoom: [scale] > 1 (fingers apart) zooms in, with soft limits. */
    fun zoomBy(scale: Float) {
        if (scale <= 0f) return
        val delta = zoomGoal * (1f / scale - 1f)
        zoomGoal = rubberAdd(zoomGoal, delta, zoomMin, zoomMax, 0.35f)
    }

    fun update(dt: Float, reducedMotion: Boolean) {
        val clampedGoal = zoomGoal.coerceIn(zoomMin, zoomMax)
        zoomGoal += (clampedGoal - zoomGoal) * (1f - exp(-dt * 6f))
        if (abs(zoomGoal - clampedGoal) < 1e-5f) zoomGoal = clampedGoal
        val (nz, nv) = springStep(zoom, zoomVel, zoomGoal, dt, 0.32f, 1.0f)
        zoom = nz
        zoomVel = nv
        if (abs(zoom - zoomGoal) < 0.0002f && abs(zoomVel) < 0.0002f) {
            zoom = zoomGoal
            zoomVel = 0f
        }
        if (!panning) {
            val (px, pvx) = springStep(panX, panVelX, panGoalX, dt, 0.30f, 1.0f)
            panX = px
            panVelX = pvx
            if (abs(panX - panGoalX) < 0.0002f && abs(panVelX) < 0.0002f) {
                panX = panGoalX
                panVelX = 0f
            }
            val (pz, pvz) = springStep(panZ, panVelZ, panGoalZ, dt, 0.30f, 1.0f)
            panZ = pz
            panVelZ = pvz
            if (abs(panZ - panGoalZ) < 0.0002f && abs(panVelZ) < 0.0002f) {
                panZ = panGoalZ
                panVelZ = 0f
            }
        }
        if (dragging || panning) return
        val yawGoal = yawRest
        val pitchGoal = pitchRest.coerceIn(PITCH_MIN, PITCH_MAX)
        val resp = if (reducedMotion) 0.32f else 0.45f
        val damp = if (reducedMotion) 1.0f else 0.82f
        val (ny, nyv) = springStep(yaw, yawVel, yawGoal, dt, resp, damp)
        yaw = ny
        yawVel = nyv
        if (abs(yaw - yawGoal) < 0.0002f && abs(yawVel) < 0.0002f) {
            yaw = yawGoal
            yawVel = 0f
        }
        val (np, npv) = springStep(pitch, pitchVel, pitchGoal, dt, resp, damp)
        pitch = np
        pitchVel = npv
        if (abs(pitch - pitchGoal) < 0.0002f && abs(pitchVel) < 0.0002f) {
            pitch = pitchGoal
            pitchVel = 0f
        }
        // keep the rendered pitch away from straight-down so the image never flips
        if (pitch > PITCH_VIEW_MAX) {
            pitch = PITCH_VIEW_MAX
            if (pitchVel > 0f) pitchVel = 0f
        }
    }

    fun isSettled(): Boolean =
        !dragging &&
            !panning &&
            abs(yaw - yawRest) < 0.0004f &&
            abs(pitch - pitchRest.coerceIn(PITCH_MIN, PITCH_MAX)) < 0.0004f &&
            abs(yawVel) < 0.0004f &&
            abs(pitchVel) < 0.0004f &&
            abs(zoom - zoomGoal) < 0.0004f &&
            abs(zoomVel) < 0.0004f &&
            abs(panX - panGoalX) < 0.0004f &&
            abs(panZ - panGoalZ) < 0.0004f &&
            abs(panVelX) < 0.0004f &&
            abs(panVelZ) < 0.0004f
}
