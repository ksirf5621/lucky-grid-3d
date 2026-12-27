package com.ksirf.luckygrid

import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.exp

// ---------------------------------------------------------------------------
// Board layout constants (same proportions as the desktop build)
// ---------------------------------------------------------------------------

const val MIN_VALUE = 1
const val MAX_VALUE = 999
const val MIN_COUNT = 2
const val MAX_COUNT = 144 // 12 x 12

const val PITCH = 1.035f // block footprint 1.0 + a 0.035 seam
const val TILE_SIZE = 1.0f
const val TILE_HEIGHT = 0.42f
const val BOARD_PAD = 0.42f // board rim around the block grid
const val BOARD_HEIGHT = 0.34f

// Blocks never move off the board: highlighting extrudes them upward.
const val SELECTED_EXTRA = 0.52f // extra height of the winning block
const val ROLL_EXTRA = 0.10f // extra height of the rolling candidate
const val INTRO_EXTRA = -TILE_HEIGHT + 0.015f // intro grows blocks out of the board

const val ROLL_DURATION = 2.2f
const val ROLL_FINAL_WINDOW = 0.32f
// Reduced-motion alternative: a short, calm roll with no fast highlight strobe.
const val REDUCED_ROLL_DURATION = 0.9f
const val REDUCED_ROLL_FINAL_WINDOW = 0.24f

const val DEFAULT_YAW = -0.28f
const val DEFAULT_PITCH = 0.67f
const val DEFAULT_ZOOM = 1f
const val YAW_MIN = -0.85f
const val YAW_MAX = 0.85f
const val PITCH_MIN = 0.36f
const val PITCH_MAX = 1.2f
const val ZOOM_MIN = 0.62f
const val ZOOM_MAX = 1.35f
// Auto camera distance = CAMERA_K * (grid side + 1.1); 6 x 6 lands at ~15.2.
const val CAMERA_K = 2.14f
// Orbit flick projection: how far (seconds of coasting) release velocity
// carries the camera before the spring settles it.
const val ORBIT_PROJECT_TAU = 0.22f

val PRESETS: List<Pair<Int, Int>> = listOf(1 to 9, 1 to 36, 1 to 49, 1 to 100, 1 to 144)

/** Inclusive number range that is drawn from, e.g. 1..=36. */
data class NumberRange(val min: Int, val max: Int) {
    val count: Int get() = max - min + 1

    /** The number printed on block [index] (0-based). */
    fun value(index: Int): Int = min + index

    fun contains(v: Int): Boolean = v in min..max

    companion object {
        /** Clamp any user input into a valid range: values 1..=999 and 2..=144 numbers. */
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

/** Keeps only digits in a range text field (at most three: values are 1..=999). */
fun sanitizeDigits(text: String, maxLen: Int = 3): String = text.filter { it.isDigit() }.take(maxLen)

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
 */
fun springStep(x: Float, v: Float, target: Float, dt: Float, response: Float, damping: Float): Pair<Float, Float> {
    if (dt <= 0f) return x to v
    val omega = (Math.PI * 2.0 / maxOf(response, 0.05f)).toFloat()
    val steps = ceil(dt * 240f).toInt().coerceAtLeast(1)
    val h = dt / steps
    var px = x
    var pv = v
    repeat(steps) {
        val acc = omega * omega * (target - px) - 2f * damping * omega * pv
        pv += acc * h
        px += pv * h
    }
    return px to pv
}

/** Orbit camera with 1:1 drag, flick momentum, rubber-banded limits and springs. */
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
    var resetting = false
    var dragging = false

    fun reset() {
        resetting = true
        yawRest = DEFAULT_YAW
        pitchRest = DEFAULT_PITCH
        yawVel = 0f
        pitchVel = 0f
        zoomGoal = DEFAULT_ZOOM
    }

    fun beginDrag() {
        dragging = true
        resetting = false
        yawVel = 0f
        pitchVel = 0f
    }

    /** 1:1 orbit tracking while the finger is down, rubber-banded past the limits. */
    fun dragBy(dxPx: Float, dyPx: Float) {
        val dyaw = -dxPx * 0.0065f
        val dpitch = -dyPx * 0.005f
        yaw = rubberAdd(yaw, dyaw, YAW_MIN, YAW_MAX, 0.55f)
        pitch = rubberAdd(pitch, dpitch, PITCH_MIN, PITCH_MAX, 0.35f)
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
            yawRest = (yaw + vYaw * ORBIT_PROJECT_TAU).coerceIn(YAW_MIN, YAW_MAX)
            pitchRest = (pitch + vPitch * ORBIT_PROJECT_TAU).coerceIn(PITCH_MIN, PITCH_MAX)
        } else {
            yawVel = 0f
            pitchVel = 0f
            yawRest = yaw.coerceIn(YAW_MIN, YAW_MAX)
            pitchRest = pitch.coerceIn(PITCH_MIN, PITCH_MAX)
        }
    }

    /** Pinch zoom: [scale] > 1 (fingers apart) zooms in, with soft limits. */
    fun zoomBy(scale: Float) {
        if (scale <= 0f) return
        val delta = zoomGoal * (1f / scale - 1f)
        zoomGoal = rubberAdd(zoomGoal, delta, ZOOM_MIN, ZOOM_MAX, 0.35f)
    }

    fun update(dt: Float, reducedMotion: Boolean) {
        val clampedGoal = zoomGoal.coerceIn(ZOOM_MIN, ZOOM_MAX)
        zoomGoal += (clampedGoal - zoomGoal) * (1f - exp(-dt * 6f))
        if (abs(zoomGoal - clampedGoal) < 1e-5f) zoomGoal = clampedGoal
        val (nz, nv) = springStep(zoom, zoomVel, zoomGoal, dt, 0.32f, 1.0f)
        zoom = nz
        zoomVel = nv
        if (abs(zoom - zoomGoal) < 0.0002f && abs(zoomVel) < 0.0002f) {
            zoom = zoomGoal
            zoomVel = 0f
        }
        if (dragging) return
        if (resetting) {
            yawRest = DEFAULT_YAW
            pitchRest = DEFAULT_PITCH
        }
        val yawGoal = yawRest.coerceIn(YAW_MIN, YAW_MAX)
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
    }

    fun isSettled(): Boolean =
        !dragging &&
            abs(yaw - yawRest.coerceIn(YAW_MIN, YAW_MAX)) < 0.0004f &&
            abs(pitch - pitchRest.coerceIn(PITCH_MIN, PITCH_MAX)) < 0.0004f &&
            abs(yawVel) < 0.0004f &&
            abs(pitchVel) < 0.0004f &&
            abs(zoom - zoomGoal) < 0.0004f &&
            abs(zoomVel) < 0.0004f
}
