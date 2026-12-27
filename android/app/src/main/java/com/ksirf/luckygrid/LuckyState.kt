package com.ksirf.luckygrid

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlin.math.abs
import kotlin.math.exp
import kotlin.math.sin
import kotlin.random.Random

/**
 * Holds the draw state and drives every animation step. The board itself is
 * drawn in software 3D by [BoardCanvas]; it reads the plain float arrays below
 * and is invalidated whenever [frame] is bumped.
 */
class LuckyState(
    initialRange: NumberRange = NumberRange(1, 36),
    initialHistory: List<Int> = emptyList(),
    val reducedMotion: Boolean = false,
    seed: Long = System.nanoTime(),
) {
    private val rng = Random(seed)

    var range by mutableStateOf(initialRange)
        private set
    var rolling by mutableStateOf(false)
        private set
    /** Tile index currently highlighted while rolling, -1 when idle. */
    var rollCurrent by mutableIntStateOf(-1)
        private set
    /** The winning number of the last settled draw, or null before the first draw. */
    var selected by mutableStateOf<Int?>(null)
        private set
    var history by mutableStateOf<List<Int>>(emptyList())
        private set

    /** Bumped whenever the board needs a redraw. Read at the top of the draw lambda. */
    var frame by mutableIntStateOf(0)
    /** Result badge pop scale, driven by a spring with initial velocity on settle. */
    var popScale by mutableFloatStateOf(1f)
    private var popVel = 0f

    // Grid geometry
    var cols = 1
        private set
    var rows = 1
        private set
    var count = 0
        private set
    var tileX = FloatArray(0)
        private set
    var tileZ = FloatArray(0)
        private set

    // Per-tile animation channels (plain arrays, read directly by the renderer)
    var extra = FloatArray(0)
        private set
    var extraVel = FloatArray(0)
        private set
    var glow = FloatArray(0)
        private set
    var flash = FloatArray(0)
        private set
    var introDelay = FloatArray(0)
        private set
    var phase = FloatArray(0)
        private set
    var colorSeed = FloatArray(0)
        private set

    // Halo over the highlighted block
    var haloX = 0f
        private set
    var haloZ = 0f
        private set
    var haloY = 0f
        private set
    var haloAmt = 0f
        private set
    var haloMix = 0f // 0 = primary (winner), 1 = tertiary (rolling)
        private set
    private var haloPulseUntil = 0f

    // Camera fit
    var fitExtent = 0f
        private set
    private var fitTarget = 0f
    val camera = CameraState()

    var time = 0f
        private set
    private var rollStart = 0f
    private var rollAccum = 0f

    init {
        range = NumberRange.normalized(initialRange.min, initialRange.max)
        rebuildTiles(snapFit = true)
        this.history = initialHistory.filter { range.contains(it) }.distinct().take(8)
        frame = 1
    }

    private val rollDuration: Float get() = if (reducedMotion) REDUCED_ROLL_DURATION else ROLL_DURATION
    private val finalWindow: Float get() = if (reducedMotion) REDUCED_ROLL_FINAL_WINDOW else ROLL_FINAL_WINDOW
    private val inFinalWindow: Boolean get() = rolling && time - rollStart >= rollDuration - finalWindow

    /** True while the roll is locked onto its winner and the block is rising. */
    val lockingIn: Boolean get() = inFinalWindow

    // -----------------------------------------------------------------------
    // Range editing
    // -----------------------------------------------------------------------

    fun setRange(min: Int, max: Int) {
        val r = NumberRange.normalized(min, max)
        if (r == range) return
        range = r
        rebuildTiles(snapFit = false)
        frame++
    }

    fun applyStep(action: StepAction) {
        if (!stepperEnabled(range, action)) return
        when (action) {
            StepAction.MinDec -> setRange(range.min - 1, range.max)
            StepAction.MinInc -> setRange(range.min + 1, range.max)
            StepAction.MaxDec -> setRange(range.min, range.max - 1)
            StepAction.MaxInc -> setRange(range.min, range.max + 1)
        }
    }

    fun restoreHistory(saved: List<Int>) {
        history = saved.filter { range.contains(it) }.distinct().take(8)
    }

    private fun rebuildTiles(snapFit: Boolean) {
        val n = range.count
        val (c, r) = gridDims(n)
        count = n
        cols = c
        rows = r
        tileX = FloatArray(n)
        tileZ = FloatArray(n)
        extra = FloatArray(n)
        extraVel = FloatArray(n)
        glow = FloatArray(n)
        flash = FloatArray(n)
        introDelay = FloatArray(n)
        phase = FloatArray(n)
        colorSeed = FloatArray(n)
        for (i in 0 until n) {
            val (x, z) = tileCenter(i, c, r, n)
            tileX[i] = x
            tileZ[i] = z
            extra[i] = INTRO_EXTRA
            val col = i % c
            val row = i / c
            introDelay[i] = time + 0.22f + (col + row) * 0.05f + rng.nextFloat() * 0.08f
            phase[i] = rng.nextFloat() * 6.2831853f
            colorSeed[i] = rng.nextFloat()
        }
        rolling = false
        rollCurrent = -1
        if (selected != null && !range.contains(selected!!)) selected = null
        history = history.filter { range.contains(it) }
        fitTarget = maxOf(c, r) + 1.1f
        if (snapFit || fitExtent <= 0f) fitExtent = fitTarget
        haloAmt = 0f
    }

    // -----------------------------------------------------------------------
    // Drawing
    // -----------------------------------------------------------------------

    /**
     * Starts a draw. If a roll is already running the tap "catches" it: the roll
     * jumps to its final window so the current highlight becomes the winner.
     */
    fun requestDraw() {
        if (rolling) {
            // Pull rollStart back so the roll is already inside its final window.
            rollStart = minOf(rollStart, time - (rollDuration - finalWindow))
            frame++
            return
        }
        if (count < 2) return
        rolling = true
        selected = null
        rollStart = time
        rollAccum = 1f // pick a candidate immediately
        frame++
    }

    private fun pickNext() {
        if (count < 2) {
            rollCurrent = 0
            return
        }
        var next = rng.nextInt(count)
        if (next == rollCurrent) next = (next + 1 + rng.nextInt(count - 1)) % count
        if (rollCurrent >= 0) flash[rollCurrent] = 1f
        rollCurrent = next
        flash[next] = 1f
        haloX = tileX[next]
        haloZ = tileZ[next]
    }

    private fun liftTarget(i: Int): Float = when {
        rolling && i == rollCurrent -> if (inFinalWindow) SELECTED_EXTRA else ROLL_EXTRA
        !rolling && selected != null && selected == range.value(i) -> SELECTED_EXTRA
        else -> 0f
    }

    private fun glowTarget(i: Int): Float = when {
        rolling && i == rollCurrent -> if (inFinalWindow) 1f else 0.55f
        !rolling && selected != null && selected == range.value(i) -> 1f
        else -> 0f
    }

    /** Advances every animation by [dt] seconds and bumps [frame] while anything is moving. */
    fun step(dt: Float) {
        if (dt <= 0f) return
        val d = dt.coerceAtMost(0.1f)
        time += d
        var active = false

        // --- Roll state machine -------------------------------------------
        if (rolling) {
            active = true
            val t = time - rollStart
            val dur = rollDuration
            val fw = finalWindow
            val progress = (t / dur).coerceIn(0f, 1f)
            if (t < dur - fw) {
                rollAccum += d
                // Candidate changes start fast and slow down toward the final window.
                val interval = 0.05f + 0.11f * progress * progress
                if (rollAccum >= interval || rollCurrent < 0) {
                    rollAccum = 0f
                    pickNext()
                }
            }
            if (t >= dur) {
                rolling = false
                val winner = rollCurrent
                rollCurrent = -1
                if (winner in 0 until count) {
                    val v = range.value(winner)
                    selected = v
                    history = (listOf(v) + history).take(8)
                    popVel = 4.6f
                    haloPulseUntil = time + 3.5f
                }
            }
        }

        // --- Result badge pop ---------------------------------------------
        if (abs(popScale - 1f) > 0.0004f || abs(popVel) > 0.0004f) {
            val (s, v) = springStep(popScale, popVel, 1f, d, 0.42f, 0.55f)
            popScale = s
            popVel = v
            active = true
        } else if (popScale != 1f) {
            popScale = 1f
            popVel = 0f
        }

        // --- Camera fit easing --------------------------------------------
        if (abs(fitExtent - fitTarget) > 0.0004f) {
            fitExtent += (fitTarget - fitExtent) * (1f - exp(-d * 5.5f))
            active = true
        } else if (fitExtent != fitTarget) {
            fitExtent = fitTarget
        }

        // --- Per-tile springs ---------------------------------------------
        val introDur = 0.45f
        for (i in 0 until count) {
            var target = liftTarget(i)
            val it = (time - introDelay[i]) / introDur
            if (it < 1f) {
                val s = smooth01(it)
                target = INTRO_EXTRA + (target - INTRO_EXTRA) * s
                active = true
            }
            val moving = rolling && i == rollCurrent
            val response = when {
                moving && inFinalWindow -> 0.50f
                moving -> 0.35f
                target > 0.01f -> 0.53f
                else -> 0.36f
            }
            val damping = when {
                moving -> 0.60f
                target > 0.01f -> 0.52f
                else -> 0.70f
            }
            if (abs(extra[i] - target) > 0.0004f || abs(extraVel[i]) > 0.0004f) {
                val (x, v) = springStep(extra[i], extraVel[i], target, d, response, damping)
                extra[i] = if (x < INTRO_EXTRA) INTRO_EXTRA else x
                extraVel[i] = v
                active = true
            }
            val gt = glowTarget(i)
            if (abs(glow[i] - gt) > 0.0006f) {
                glow[i] += (gt - glow[i]) * (1f - exp(-d * 11f))
                if (abs(glow[i] - gt) < 0.0006f) glow[i] = gt
                active = true
            }
            if (flash[i] > 0.001f) {
                flash[i] *= exp(-d * 9f)
                if (flash[i] < 0.001f) flash[i] = 0f
                active = true
            }
        }

        // --- Halo ----------------------------------------------------------
        var hx = haloX
        var hz = haloZ
        var hy = BOARD_HEIGHT + TILE_HEIGHT
        var hAmt = 0f
        var hMix = 0f
        val cur = rollCurrent
        if (rolling && cur in 0 until count) {
            hx = tileX[cur]
            hz = tileZ[cur]
            hy = BOARD_HEIGHT + TILE_HEIGHT + extra[cur]
            hAmt = if (inFinalWindow) 1f else 0.55f
            hMix = if (inFinalWindow) 0f else 1f
            active = true
        } else if (!rolling && selected != null) {
            val idx = selected!! - range.min
            if (idx in 0 until count) {
                hx = tileX[idx]
                hz = tileZ[idx]
                hy = BOARD_HEIGHT + TILE_HEIGHT + extra[idx]
                hAmt = 1f
                hMix = 0f
            }
        }
        val haloRate = 1f - exp(-d * 12f)
        haloX += (hx - haloX) * haloRate
        haloZ += (hz - haloZ) * haloRate
        haloY += (hy - haloY) * haloRate
        haloMix += (hMix - haloMix) * haloRate
        if (abs(haloAmt - hAmt) > 0.0006f) {
            haloAmt += (hAmt - haloAmt) * (1f - exp(-d * 10f))
            active = true
        } else if (haloAmt != hAmt) {
            haloAmt = hAmt
        }
        if (haloAmt > 0.002f && (rolling || time < haloPulseUntil)) active = true

        // --- Camera --------------------------------------------------------
        val (oy, op, oz) = Triple(camera.yaw, camera.pitch, camera.zoom)
        camera.update(d, reducedMotion)
        if (camera.yaw != oy || camera.pitch != op || camera.zoom != oz) active = true

        if (active) frame++
    }

    /** Small breathing pulse (0..1) for the halo, frozen to a still value in reduced motion. */
    fun haloPulse(): Float = if (reducedMotion) 0.5f else 0.5f + 0.5f * sin(time * 2.6f)
}
