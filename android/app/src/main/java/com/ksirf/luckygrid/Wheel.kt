package com.ksirf.luckygrid

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.pow
import kotlin.math.sin
import kotlin.random.Random

// ---------------------------------------------------------------------------
// Wheel (轮盘) mode: option list, weighted pick, spin physics, palette.
// Mirrors the desktop `src/wheel.rs` so both builds share the same rules:
//  * sectors share the circle EQUALLY no matter their weight (the "小决定"
//    fairness model: a weight-3 option looks the same as a weight-1 option,
//    it just occupies three times the chance);
//  * sector `i` spans `[i * TAU / n, (i + 1) * TAU / n)` in the wheel's local
//    frame, measured from the +X axis toward +Z (screen-down);
//  * the pointer sits at a fixed direction `POINTER_ANGLE` in world space.
// ---------------------------------------------------------------------------

const val WHEEL_MAX_OPTIONS = 12
const val WHEEL_MIN_OPTIONS = 2
const val WHEEL_MAX_LABEL_CHARS = 12
const val WHEEL_MAX_WEIGHT = 20
const val WHEEL_COLORS = 6

/** Spin durations (seconds): the classic spin and the calm reduced-motion one. */
const val WHEEL_SPIN_TIME = 4.2f
const val WHEEL_SPIN_TIME_REDUCED = 1.6f
/** How long the winning sector stays highlighted before the wheel may dim it. */
const val WHEEL_HIGHLIGHT_HOLD = 2.4f
/** The last stretch of a spin during which the result is locked and the pointer pulses. */
const val WHEEL_FINAL_WINDOW = 0.42f
/** Hold this long after touching the wheel and the spin starts on its own. */
const val WHEEL_HOLD_SECS = 0.18f
/** Release speed (rad/s) a turn needs to fling into a spin. */
const val WHEEL_THROW_MIN_SPEED = 0.9f
/** Largest nudge (radians) a fling adds to the spin's start rotation. */
const val WHEEL_NUDGE_MAX = 0.9f

val WHEEL_DEFAULT_OPTIONS: List<String> = listOf(
    "选项 1", "选项 2", "选项 3", "选项 4", "选项 5", "选项 6", "选项 7", "选项 8",
)

/** Sector palette (same order as the desktop WHEEL_PALETTE): amber, sky, mint, violet, rose, teal. */
val WHEEL_PALETTE: List<Color> = listOf(
    Color(0xFFF5A761),
    Color(0xFF61A0F9),
    Color(0xFF5CC79E),
    Color(0xFFB08EF9),
    Color(0xFFF57394),
    Color(0xFF5ACAD8),
)

/** ARGB copies of the palette for the software canvas renderer. */
val WHEEL_PALETTE_ARGB: IntArray = IntArray(WHEEL_PALETTE.size) { WHEEL_PALETTE[it].toArgb() }

/** Display colour of option [index] (its own palette slot, else coloured by position). */
fun wheelSectorColor(option: WheelOption, index: Int): Color {
    val k = (option.color ?: index) % WHEEL_COLORS
    return WHEEL_PALETTE[k]
}

fun wheelSectorArgb(option: WheelOption, index: Int): Int {
    val k = (option.color ?: index) % WHEEL_COLORS
    return WHEEL_PALETTE_ARGB[k]
}

/** One wheel option: label, weight (1..=WHEEL_MAX_WEIGHT) and a palette index (or null = by position). */
data class WheelOption(val label: String, val weight: Int = 1, val color: Int? = null)

/** Trim a label, collapse whitespace and keep at most WHEEL_MAX_LABEL_CHARS characters. */
fun normalizeWheelLabel(raw: String): String {
    val out = StringBuilder()
    var lastSpace = false
    var count = 0
    for (ch in raw) {
        val c = if (ch == '\n' || ch == '\r' || ch == '\t') ' ' else ch
        if (c == ' ') {
            if (count == 0 || lastSpace) continue
            lastSpace = true
        } else {
            lastSpace = false
        }
        if (count >= WHEEL_MAX_LABEL_CHARS) break
        out.append(c)
        count++
    }
    return out.toString().trimEnd()
}

fun normalizeWheelOption(label: String, weight: Int, color: Int?): WheelOption =
    WheelOption(
        normalizeWheelLabel(label),
        weight.coerceIn(1, WHEEL_MAX_WEIGHT),
        color?.let { ((it % WHEEL_COLORS) + WHEEL_COLORS) % WHEEL_COLORS },
    )

fun defaultWheelOptions(): List<WheelOption> = WHEEL_DEFAULT_OPTIONS.map { WheelOption(it) }

private val TAU_F: Float = (PI * 2.0).toFloat()

/** The pointer direction in world space for the wheel camera (radians, atan2(y, x)). */
val POINTER_ANGLE: Float = atan2(-cos(DEFAULT_YAW.toDouble()), -sin(DEFAULT_YAW.toDouble())).toFloat()

/** Sector [index] of [n] spans `[i * TAU / n, (i + 1) * TAU / n)`; returns (start, end). */
fun wheelSectorSpan(index: Int, n: Int): Pair<Float, Float> {
    val step = TAU_F / n.coerceAtLeast(1)
    val start = index * step
    return start to (start + step)
}

/** The sector under the pointer for wheel rotation [rot]. */
fun wheelSectorAt(rot: Float, n: Int): Int {
    if (n <= 0) return 0
    val step = TAU_F / n
    val local = ((POINTER_ANGLE - rot) % TAU_F + TAU_F) % TAU_F
    return floor(local / step).toInt().coerceIn(0, n - 1)
}

/** Weighted pick; zero weights are treated as 1. */
fun wheelPickWeighted(weights: List<Int>, rng: Random): Int {
    if (weights.isEmpty()) return 0
    val eff = weights.map { it.coerceAtLeast(1) }
    val total = eff.sum()
    var roll = rng.nextInt(total)
    for ((i, w) in eff.withIndex()) {
        if (roll < w) return i
        roll -= w
    }
    return weights.size - 1
}

/** Rotation at which sector [target] sits centred under the pointer. */
fun wheelRotationForSector(target: Int, n: Int): Float {
    val step = TAU_F / n.coerceAtLeast(1)
    val centre = (target + 0.5f) * step
    var rot = ((POINTER_ANGLE - centre) % TAU_F + TAU_F) % TAU_F
    val local = ((POINTER_ANGLE - rot) % TAU_F + TAU_F) % TAU_F
    if (local >= TAU_F - 1e-4f || local <= 1e-4f) rot += 1e-3f
    return rot
}

/** Rotation the idle wheel rests at (sector 0 under the pointer). */
fun wheelRestRot(n: Int): Float = wheelRotationForSector(0, n)

/** Absolute rotation a spin ends on: from [startRot] turning forward to the first equivalent of [targetRot]. */
fun wheelSpinTargetRot(startRot: Float, targetRot: Float): Float {
    var delta = ((targetRot - startRot) % TAU_F + TAU_F) % TAU_F
    if (delta < 0.05f) delta += TAU_F
    var end = startRot + delta
    if (end < startRot + TAU_F - 0.05f) end += TAU_F
    return end
}

/** Decelerating spin curve `s -> 1 - (1 - s)^k`. */
fun wheelSpinCurve(s: Float, k: Float): Float {
    val t = s.coerceIn(0f, 1f)
    return 1f - (1f - t).pow(k)
}

// ---------------------------------------------------------------------------
// 3D pose of the wheel (the software renderer shares the board's camera model)
// ---------------------------------------------------------------------------

// Same world proportions as the desktop wheel (src/main.rs WHEEL_R / WHEEL_TOP_H
// / WHEEL_CAMERA_DIST): the disc radius 4.6, top surface 0.58 above the floor.
const val WHEEL_RADIUS = 4.6f
const val WHEEL_TOP_Y = 0.58f
const val WHEEL_BODY_HEIGHT = 0.62f
const val WHEEL_PITCH_REST = 0.86f
const val WHEEL_PITCH_MIN = 0.46f
const val WHEEL_ZOOM_MIN = 0.45f
/** Fixed auto-fit camera distance of the wheel scene. */
const val WHEEL_CAMERA_DIST = 15.4f

/** Camera distance at which the wheel fills the stage. */
fun wheelCameraDistance(): Float = WHEEL_CAMERA_DIST

// ---------------------------------------------------------------------------
// Wheel state: options, spin physics, turn gestures, round bookkeeping.
// Owned by [WheelStage]; the board state lives in [LuckyState] so switching
// modes keeps both alive.
// ---------------------------------------------------------------------------

class WheelState(
    initialOptions: List<WheelOption>? = null,
    initialHistory: List<String> = emptyList(),
    seed: Long = System.nanoTime(),
) {
    private val rng = Random(seed)

    var options by mutableStateOf(
        (initialOptions?.takeIf { it.size >= WHEEL_MIN_OPTIONS } ?: defaultWheelOptions())
            .take(WHEEL_MAX_OPTIONS)
            .map { normalizeWheelOption(it.label, it.weight, it.color) },
    )
        private set

    /** Label history, newest first (kept across rounds). */
    var history by mutableStateOf<List<String>>(initialHistory.filter { it.isNotBlank() }.take(8))
        private set

    /** Spin rotation in radians (grows clockwise seen from the wheel camera). */
    var rot by mutableFloatStateOf(wheelRestRot(options.size))
        private set

    /** Rotation velocity (rad/s) while the finger turns the wheel. */
    var rotVel by mutableFloatStateOf(0f)
        private set

    var spinning by mutableStateOf(false)
        private set
    private var spinStart = 0f
    private var spinDur = WHEEL_SPIN_TIME
    private var spinFrom = 0f
    private var spinTo = 0f

    /** Index of the settled winner, or -1 before the first spin / after a turn. */
    var winner by mutableIntStateOf(-1)
        private set

    /** The option currently under the pointer while spinning, or the winner when settled, -1 otherwise. */
    var current by mutableIntStateOf(wheelSectorAt(wheelRestRot(options.size), options.size))
        private set

    /** Options drawn in the current "no repeat" round. */
    var drawn by mutableStateOf(BooleanArray(options.size))
        private set

    /** Time of the last settle (drives the highlight hold). */
    var settleAt = -100f
        private set

    /** Screen-space metrics of the last wheel frame, written by the renderer (px). */
    var viewCx = 0f
    var viewCy = 0f
    var viewR = 0f
    /**
     * Pointer style persisted with the rest of the preferences (0 = fade wedge,
     * 1 = cone). The Android renderer draws the fade wedge; the value is kept
     * so the setting round-trips with the desktop config.
     */
    var pointerStyle by mutableIntStateOf(0)

    // One-finger turn gesture state.
    private var turnActive = false
    private var turnMoved = false
    private val turnStart = FloatArray(2)
    private var turnGrab = 0f
    private var turnLastT = 0L

    val count: Int get() = options.size
    val drawnCount: Int get() = drawn.count { it }
    val remaining: Int get() = (count - drawnCount).coerceAtLeast(0)
    val roundComplete: Boolean get() = count > 0 && remaining == 0 && drawnCount > 0

    fun optionAt(index: Int): WheelOption? = options.getOrNull(index)

    /** Replace the option list (editor / add / delete). */
    fun replaceOptions(list: List<WheelOption>) {
        if (list.size < WHEEL_MIN_OPTIONS) return
        val next = list.take(WHEEL_MAX_OPTIONS).map { normalizeWheelOption(it.label, it.weight, it.color) }
        options = next
        if (drawn.size != next.size) drawn = BooleanArray(next.size)
        if (winner >= next.size) winner = -1
        if (!spinning) current = wheelSectorAt(rot, next.size)
    }

    /** Add an option (if there is room) and return its index, or -1 when full. */
    fun addOption(): Int {
        if (options.size >= WHEEL_MAX_OPTIONS) return -1
        val label = "选项 ${options.size + 1}"
        replaceOptions(options + WheelOption(label))
        return options.size - 1
    }

    fun updateOption(index: Int, f: (WheelOption) -> WheelOption) {
        if (index !in options.indices) return
        val n = f(options[index])
        val o = normalizeWheelOption(n.label, n.weight, n.color)
        replaceOptions(options.toMutableList().also { it[index] = o })
    }

    fun deleteOption(index: Int) {
        if (options.size <= WHEEL_MIN_OPTIONS || index !in options.indices) return
        replaceOptions(options.filterIndexed { i, _ -> i != index })
        // after a delete, colour-by-position is recomputed implicitly; keep the rotation
    }

    /** Start a new round ("还原"): every option is available again. */
    fun newRound() {
        drawn = BooleanArray(options.size)
        rot = wheelRestRot(options.size)
        current = wheelSectorAt(rot, options.size)
        winner = -1
        spinning = false
        settleAt = -100f
    }

    /** Whether the round can be restored (some options were drawn or it finished). */
    val canRestoreRound: Boolean get() = drawnCount > 0

    /**
     * Start a spin now. If a spin is running it is caught: the spin jumps to its
     * final window so the sector currently under the pointer becomes the winner.
     * [nudgeRad] is the carry-over from a flung turn (clamped).
     */
    fun startSpin(nudgeRad: Float = 0f, reducedMotion: Boolean = false, time: Float = lastTime) {
        val n = options.size
        if (n < 2) return
        if (spinning) {
            val left = spinDur - WHEEL_FINAL_WINDOW
            val passed = time - spinStart
            if (passed < left) spinStart -= (left - passed)
            return
        }
        // a round never wins the same option twice: restart when every option
        // is drawn; a stale drawn array from an earlier option list is rebuilt
        val cur = drawn
        if (cur.size != n || cur.all { it }) drawn = BooleanArray(n)
        // pick a weighted target among options still in play
        val round = drawn
        val live = (0 until n).filter { !round.getOrElse(it) { false } }
        var target = if (live.isEmpty()) rng.nextInt(n) else live[wheelPickWeighted(live.map { options[it].weight.coerceAtLeast(1) }, rng)]
        // never land on the option that just won when there is an alternative
        if (n > 2 && target == winner) {
            val others = live.filter { it != winner }
            target = if (others.isNotEmpty()) others[rng.nextInt(others.size)] else (target + 1) % n
        }
        target = target.coerceIn(0, n - 1)
        val want = wheelRotationForSector(target, n)
        val nudge = nudgeRad.coerceIn(-WHEEL_NUDGE_MAX, WHEEL_NUDGE_MAX)
        val start = rot + nudge
        val step = TAU_F / n
        val end = wheelSpinTargetRot(start, want + rng.nextFloat() * step * 0.30f)
        spinFrom = start
        spinTo = end
        spinStart = time
        spinDur = if (reducedMotion) WHEEL_SPIN_TIME_REDUCED else WHEEL_SPIN_TIME
        rot = start
        rotVel = 0f
        spinning = true
        winner = -1
        settleAt = -100f
        current = wheelSectorAt(rot, n)
    }

    private var lastTime = 0f

    /** Progress 0..1 of the running spin (1 when idle). */
    fun spinProgress(): Float = if (!spinning) 1f else ((lastTime - spinStart) / spinDur).coerceIn(0f, 1f)

    /** True during the final stretch of a spin: the result is locked and the pointer pulses. */
    val lockingIn: Boolean get() = spinning && (lastTime - spinStart) >= spinDur - WHEEL_FINAL_WINDOW

    /** Advance the spin clock by [dt]; returns true while something animates. */
    fun step(dt: Float): Boolean {
        lastTime += dt
        if (!spinning) return false
        val s = ((lastTime - spinStart) / spinDur).coerceIn(0f, 1f)
        rot = spinFrom + (spinTo - spinFrom) * wheelSpinCurve(s, 2.2f)
        rotVel = (spinTo - spinFrom) * 2.2f * (1f - s).pow(1.2f) / spinDur
        current = wheelSectorAt(rot, options.size)
        if (s >= 1f) {
            rot = spinTo
            rotVel = 0f
            spinning = false
            val win = wheelSectorAt(rot, options.size)
            winner = win
            current = win
            settleAt = lastTime
            val label = options[win].label
            history = (listOf(label) + history).take(8)
            if (win in drawn.indices && !drawn[win]) {
                drawn = drawn.copyOf().also { it[win] = true }
            }
        }
        return true
    }

    /** 0..1 settle highlight: full for a beat after landing, then eases out. */
    fun settleHighlight(): Float {
        if (spinning || winner < 0) return 0f
        val el = lastTime - settleAt
        return when {
            el <= WHEEL_HIGHLIGHT_HOLD -> 1f
            el >= WHEEL_HIGHLIGHT_HOLD + 0.8f -> 0f
            else -> 1f - (el - WHEEL_HIGHLIGHT_HOLD) / 0.8f
        }
    }

    /** Landing pulse 0..1 (drives the pointer ring and scale). */
    fun landPulse(): Float {
        if (spinning || winner < 0) return 0f
        val el = lastTime - settleAt
        if (el < 0f || el > 0.75f) return 0f
        return 1f - el / 0.75f
    }

    // ---- one-finger turn: drag around the wheel to rotate, fling to spin ----
    /** Pointer went down inside the wheel: begin the turn. A tap while spinning catches it. */
    fun beginTurn(x: Float, y: Float, cx: Float, cy: Float, timeMs: Long): Boolean {
        turnActive = true
        turnMoved = false
        turnStart[0] = x
        turnStart[1] = y
        turnLastT = timeMs
        if (spinning) {
            startSpin(0f, false, lastTime)
            return true
        }
        turnGrab = atan2(y - cy, x - cx)
        rotVel = 0f
        return true
    }

    /** Follow the finger: turns the wheel 1:1 around its centre. */
    fun followTurn(x: Float, y: Float, cx: Float, cy: Float, timeMs: Long, slop: Float) {
        if (!turnActive || spinning) return
        if (!turnMoved) {
            if (hypot(x - turnStart[0], y - turnStart[1]) <= slop) return
            turnMoved = true
        }
        val a = atan2(y - cy, x - cx)
        var delta = a - turnGrab
        while (delta > PI) delta -= TAU_F
        while (delta < -PI) delta += TAU_F
        turnGrab = a
        val dt = ((timeMs - turnLastT).coerceAtLeast(1L)) / 1000f
        turnLastT = timeMs
        val d = delta.toFloat()
        rot += d
        val inst = d / dt
        rotVel = (0.55f * rotVel + 0.45f * inst).coerceIn(-26f, 26f)
        winner = -1
        settleAt = -100f
        current = wheelSectorAt(rot, options.size)
    }

    /**
     * Release the finger: a tap (no movement) spins; a fast turn becomes a fling
     * that carries the wheel into a spin; a slow turn just stays where it is.
     */
    fun endTurn(fresh: Boolean, reducedMotion: Boolean) {
        if (!turnActive) return
        turnActive = false
        if (spinning) return
        if (!turnMoved) {
            rotVel = 0f
            startSpin(0f, reducedMotion, lastTime)
            return
        }
        val speed = if (fresh && !reducedMotion) rotVel else 0f
        if (abs(speed) >= WHEEL_THROW_MIN_SPEED) {
            startSpin((speed * 0.6f).coerceIn(-WHEEL_NUDGE_MAX, WHEEL_NUDGE_MAX), reducedMotion, lastTime)
        } else {
            rotVel = 0f
            current = wheelSectorAt(rot, options.size)
        }
    }

    /** Second finger / cancel: stop turning, keep the current rotation, no spin yet. */
    fun cancelTurn() {
        turnActive = false
        rotVel = 0f
        if (!spinning) current = wheelSectorAt(rot, options.size)
    }

    /** Cycle the pointer style (0 fade -> 1 cone -> 0). */
    fun cyclePointerStyle() {
        pointerStyle = (pointerStyle + 1) % 2
    }

    fun isSettled(): Boolean = !spinning
}
