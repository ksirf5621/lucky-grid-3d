package com.ksirf.luckygrid

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.exp
import kotlin.math.sin
import kotlin.math.tan
import kotlin.random.Random

/**
 * Holds the draw state and drives every animation step. The board itself is
 * drawn in software 3D by [BoardCanvas]; it reads the plain float arrays below
 * and is invalidated whenever [frame] is bumped.
 */
class LuckyState(
    initialRange: NumberRange = NumberRange(1, 36),
    initialHistory: List<Int> = emptyList(),
    initialNoRepeat: Boolean = true,
    val systemReducedMotion: Boolean = false,
    initialReducedMotionPref: Boolean = false,
    initialAccentOn: Boolean = true,
    initialAccentPreset: Int = 0, // 0 = FlClash default seed (#F44847)
    initialThemeMode: Int = 0,
    initialColorStyle: Int = 0,
    initialPureBlack: Boolean = false,
    initialLiquidGlass: Int = 1,
    initialOptions: List<WheelOption>? = null,
    initialWheelHistory: List<String> = emptyList(),
    initialPointerStyle: Int = 0,
    initialModeWheel: Boolean = false,
    seed: Long = System.nanoTime(),
) {
    private val rng = Random(seed)

    /** Wheel (轮盘) mode state: options, spin physics and history. */
    val wheel = WheelState(initialOptions, initialWheelHistory, seed + 7919L)

    /** Which stage is on screen: false = 3D number board, true = 3D wheel. */
    var modeWheel by mutableStateOf(initialModeWheel)
        private set

    var range by mutableStateOf(initialRange)
        private set
    /** Never draw the same number twice in one round (user preference, persisted). */
    var noRepeat by mutableStateOf(initialNoRepeat)
        private set
    /** User-facing reduced-motion switch (the system setting can also force it on). */
    var reducedMotionPref by mutableStateOf(initialReducedMotionPref)
        private set
    /** Whether animations are calm: user switch OR system "Remove animations". */
    val reducedMotion: Boolean get() = reducedMotionPref || systemReducedMotion
    /** Material You / Monet accent master switch. */
    var accentOn by mutableStateOf(initialAccentOn)
        private set
    /** Accent preset index (0..4 seeds, 5 = auto / Monet follows the wallpaper). */
    var accentPreset by mutableStateOf(initialAccentPreset.coerceIn(0, ACCENT_PRESET_SEEDS.size - 1))
        private set
    /** FlClash-style theme mode: 0 = follow system, 1 = dark, 2 = light. */
    var themeMode by mutableIntStateOf(initialThemeMode.coerceIn(0, 2))
        private set
    /** prism_ui colour style: 0 vivid, 1 tinted, 2 soft, 3 monochrome. */
    var colorStyle by mutableIntStateOf(initialColorStyle.coerceIn(0, 3))
        private set
    /** prism_ui pure black (dim dark surfaces to black). */
    var pureBlack by mutableStateOf(initialPureBlack)
        private set
    /** Liquid Glass mode: 0 none, 1 standard, 2 ultra. */
    var liquidGlass by mutableIntStateOf(initialLiquidGlass.coerceIn(0, 2))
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
    /** 1 while a tile's number has been drawn in the current round (sunk, dimmed), 0 otherwise. */
    var drawn = FloatArray(0)
        private set
    /** Per-tile boolean mirror of the round state: true once the number was drawn. */
    var drawnFlags = BooleanArray(0)
        private set
    /** How many numbers are still available in the current round. */
    var remaining = 0
        private set
    /** When the last number of a round was drawn; a new round starts after a short beat. */
    var roundDoneAt = -1f
        private set
    val roundComplete: Boolean get() = roundDoneAt >= 0f
    /** Bumped whenever drawn flags change, so the renderer can refresh cached batch colours. */
    var drawnVersion = 0
        private set
    /**
     * Bumped whenever a tile's sink/rise animation starts, stops or changes
     * direction, so the renderer knows when the batch vertices must follow the
     * animated sink height (without scanning every tile every frame).
     */
    var drawnAnimVersion = 0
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

    // Last frame's view metrics (written by the renderer): logical stage height,
    // aspect fit factor and camera distance. Used by the pan gesture and the
    // fly-to-winner on reveal.
    var viewLogicalH = 800f
    var viewFit = 1f
    var viewDist = 0f
    var viewHpx = 1f
    /** Time the current board was built (large boards fade in as a whole). */
    var boardBuiltAt = 0f
        private set

    private val springOut = FloatArray(2)

    /** World units covered by one stage pixel at the camera target distance. */
    fun worldPerPx(): Float {
        val dist = viewDist.coerceAtLeast(0.01f)
        return 2f * dist * tan(FOV_Y * 0.5f * PI.toFloat() / 180f) / viewHpx.coerceAtLeast(1f)
    }

    var time = 0f
        private set
    private var rollStart = 0f
    private var rollAccum = 0f

    init {
        range = NumberRange.normalized(initialRange.min, initialRange.max)
        rebuildTiles(snapFit = true)
        this.history = initialHistory.filter { range.contains(it) }.distinct().take(8)
        if (initialPointerStyle in 0..1) wheel.pointerStyle = initialPointerStyle
        if (initialModeWheel) enterWheelCamera()
        frame = 1
    }

    /** Switch between the number board and the wheel stage (persisted by the host). */
    fun switchStage(on: Boolean) {
        if (modeWheel == on) return
        modeWheel = on
        if (on) enterWheelCamera() else exitWheelCamera()
        frame++
    }

    // Wheel camera limits: a higher rest pitch and a lower zoom floor than the board.
    private var wheelCam = false
    private fun enterWheelCamera() {
        wheelCam = true
        if (camera.pitchRest < WHEEL_PITCH_REST) camera.pitchRest = WHEEL_PITCH_REST
        camera.zoomMin = WHEEL_ZOOM_MIN
        camera.zoomMax = ZOOM_OUT_MAX
        camera.zoomGoal = camera.zoomGoal.coerceIn(camera.zoomMin, camera.zoomMax)
        camera.panBoundsX = WHEEL_RADIUS
        camera.panBoundsZ = WHEEL_RADIUS
    }

    private fun exitWheelCamera() {
        if (!wheelCam) return
        wheelCam = false
        camera.setBoard(cols, rows)
        if (camera.pitchRest > PITCH_MAX) camera.pitchRest = PITCH_MAX
        camera.zoomMin = zoomLimitsFor(cols, rows).first
        camera.zoomMax = zoomLimitsFor(cols, rows).second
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

    /** Toggle no-repeat drawing. Turning it off releases every sunk block. */
    fun applyNoRepeat(on: Boolean) {
        if (noRepeat == on) return
        noRepeat = on
        if (!on) newRound()
        frame++
    }

    /** Toggle the user's reduced-motion preference (the system setting ORs in). */
    fun toggleReducedMotionPref(on: Boolean) {
        if (reducedMotionPref == on) return
        reducedMotionPref = on
        frame++
    }

    /** Toggle the Material You / Monet accent. */
    fun applyAccentOn(on: Boolean) {
        if (accentOn == on) return
        accentOn = on
        frame++
    }

    /** Pick the theme mode (0 system / 1 dark / 2 light). */
    fun applyThemeMode(mode: Int) {
        val c = mode.coerceIn(0, 2)
        if (themeMode == c) return
        themeMode = c
    }

    /** Pick the prism_ui colour style (0 vivid / 1 tinted / 2 soft / 3 monochrome). */
    fun applyColorStyle(style: Int) {
        val c = style.coerceIn(0, 3)
        if (colorStyle == c) return
        colorStyle = c
        frame++
    }

    /** Toggle the prism_ui pure-black transform. */
    fun applyPureBlack(on: Boolean) {
        if (pureBlack == on) return
        pureBlack = on
        frame++
    }

    /** Pick the Liquid Glass mode (0 none / 1 standard / 2 ultra). */
    fun applyLiquidGlass(mode: Int) {
        val c = mode.coerceIn(0, 2)
        if (liquidGlass == c) return
        liquidGlass = c
        frame++
    }

    /** Pick an accent preset; choosing one turns the accent on if it was off. */
    fun applyAccentPreset(idx: Int) {
        val c = idx.coerceIn(0, ACCENT_PRESET_SEEDS.size - 1)
        if (accentPreset == c) return
        accentPreset = c
        if (!accentOn) accentOn = true
        frame++
    }

    /** Starts a fresh round: every number is available again and the sunk tiles spring back. */
    fun newRound() {
        if (!drawnFlags.any { it } && roundDoneAt < 0f) return
        drawnFlags.fill(false)
        remaining = count
        roundDoneAt = -1f
        drawnVersion++
        frame++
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
        drawn = FloatArray(n)
        drawnFlags = BooleanArray(n)
        remaining = n
        roundDoneAt = -1f
        drawnVersion++
        // The intro wave sweeps the board in ~1.2 s whatever its size. Boards
        // above the small-renderer limit skip the per-tile grow entirely (the
        // renderer fades the whole batch in instead): animating 32767 springs
        // on a phone is wasted work.
        val large = n > SMALL_BOARD_LIMIT
        val waveStep = minOf(1.1f / (c + r).coerceAtLeast(2), 0.05f)
        for (i in 0 until n) {
            val (x, z) = tileCenter(i, c, r, n)
            tileX[i] = x
            tileZ[i] = z
            extra[i] = if (large) 0f else INTRO_EXTRA
            val col = i % c
            val row = i / c
            introDelay[i] = if (large) {
                Float.NEGATIVE_INFINITY
            } else {
                time + 0.22f + (col + row) * waveStep + rng.nextFloat() * waveStep
            }
            phase[i] = rng.nextFloat() * 6.2831853f
            colorSeed[i] = rng.nextFloat()
        }
        rolling = false
        rollCurrent = -1
        if (selected != null && !range.contains(selected!!)) selected = null
        history = history.filter { range.contains(it) }
        fitTarget = maxOf(c, r) + 1.1f
        if (snapFit || fitExtent <= 0f) fitExtent = fitTarget
        if (wheelCam) {
            // keep the wheel's camera limits (only the pan bounds follow the board)
            val (bw, bd) = boardDims(c, r)
            camera.panBoundsX = bw * 0.5f
            camera.panBoundsZ = bd * 0.5f
            camera.zoomMin = WHEEL_ZOOM_MIN
            camera.zoomMax = ZOOM_OUT_MAX
        } else {
            camera.setBoard(c, r)
        }
        boardBuiltAt = time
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
        // A round never draws a number twice. Once every number was drawn the
        // round restarts first, so there is always a free tile to land on.
        // With repeats allowed every number is always fair game and nothing
        // stays sunk from an earlier round.
        if (noRepeat) {
            if (remaining == 0) newRound()
        } else if (drawnFlags.any { it } || roundDoneAt >= 0f) {
            newRound()
        }
        rolling = true
        selected = null
        rollStart = time
        rollAccum = 1f // pick a candidate immediately
        // show the whole board while the highlight races across it; a settled
        // camera on a large grid flies down to the winner when the roll lands
        camera.overview()
        frame++
    }

    private fun pickNext() {
        if (count < 2) {
            rollCurrent = 0
            return
        }
        // Rolling candidates only visit numbers still in the round's pool (and
        // never the previous highlight), so a roll can only land on a free tile.
        var free = 0
        for (i in 0 until count) if ((!noRepeat || !drawnFlags[i]) && i != rollCurrent) free++
        var next = -1
        if (free > 0) {
            var pick = rng.nextInt(free)
            for (i in 0 until count) {
                if ((noRepeat && drawnFlags[i]) || i == rollCurrent) continue
                if (pick == 0) {
                    next = i
                    break
                }
                pick--
            }
        }
        if (next < 0) {
            next = rng.nextInt(count)
            if (next == rollCurrent) next = (next + 1) % count
        }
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

        // --- Wheel spin -----------------------------------------------------
        if (wheel.step(d)) active = true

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
                    if (noRepeat && !drawnFlags[winner]) {
                        drawnFlags[winner] = true
                        remaining = (remaining - 1).coerceAtLeast(0)
                        if (remaining == 0) roundDoneAt = time
                        drawnVersion++
                    }
                    frame++                    // Large boards: at zoom 1 a block is only a few pixels
                    // wide, so fly the camera to the winner and zoom in until
                    // its number reads.
                    val fit = viewFit.coerceAtLeast(0.05f)
                    val logicalH = viewLogicalH.coerceAtLeast(1f)
                    val tilePxAtFit = logicalH * TILE_SIZE /
                        (2f * CAMERA_K * fitExtent * fit * tan(FOV_Y * 0.5f * PI.toFloat() / 180f))
                    if (tilePxAtFit < FLY_MIN_TILE_PX) {
                        val wantZoom = tilePxAtFit / FLY_TARGET_TILE_PX
                        camera.flyTo(tileX[winner], tileZ[winner], wantZoom)
                    }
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
        // A 182 x 181 board has 32767 blocks, so dormant blocks (resting at
        // height 0, unlit) are skipped entirely: once the intro wave has
        // passed, only the handful of highlighted blocks cost any work.
        val introDur = 0.45f
        val selIdx = if (!rolling && selected != null) selected!! - range.min else -1
        for (i in 0 until count) {
            val isSel = i == selIdx
            val moving = rolling && i == rollCurrent
            val it = (time - introDelay[i]) / introDur
            val inIntro = it < 1f
            if (!inIntro && !isSel && !moving &&
                extra[i] == 0f && extraVel[i] == 0f && glow[i] == 0f && flash[i] == 0f
            ) {
                continue
            }
            var target = liftTarget(i)
            if (inIntro) {
                val s = smooth01(it)
                target = INTRO_EXTRA + (target - INTRO_EXTRA) * s
                active = true
            }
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
                springStepInto(extra[i], extraVel[i], target, d, response, damping, springOut)
                val x = springOut[0]
                extra[i] = if (x < INTRO_EXTRA) INTRO_EXTRA else x
                extraVel[i] = springOut[1]
                active = true
            }
            // settle exactly at rest so the dormant skip can kick in
            if (!inIntro && !moving && !isSel && abs(extra[i]) < 0.0006f && abs(extraVel[i]) < 0.002f) {
                extra[i] = 0f
                extraVel[i] = 0f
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

        // --- Round: a completed round restarts on its own after a short beat --
        if (roundDoneAt >= 0f && time >= roundDoneAt + 1.6f && noRepeat) {
            roundDoneAt = -1f
            drawnFlags.fill(false)
            remaining = count
            drawnVersion++
            active = true
        }
        val selIdxNow = if (!rolling && selected != null) selected!! - range.min else -1
        val beatActive = roundDoneAt >= 0f
        var anyDrawnMoving = false
        for (i in 0 until count) {
            val isSelected = i == selIdxNow
            val isRolling = rolling && i == rollCurrent
            val target = if (noRepeat && drawnFlags[i] && !isSelected && !isRolling) 1f else 0f
            if (abs(drawn[i] - target) > 0.0006f) {
                // ease with a slight overshoot when a new round releases the block
                val rate = if (target > drawn[i]) 9f else 12f
                val next = drawn[i] + (target - drawn[i]) * (1f - exp(-d * rate))
                drawn[i] = if (abs(next - target) < 0.0008f) target else next.coerceIn(0f, 1.02f)
                active = true
                anyDrawnMoving = true
            } else if (drawn[i] != target) {
                drawn[i] = target
            }
        }
        if (anyDrawnMoving) drawnAnimVersion++
        if (beatActive) active = true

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
        val oy = camera.yaw
        val op = camera.pitch
        val oz = camera.zoom
        val ox = camera.panX
        val ozz = camera.panZ
        camera.update(d, reducedMotion)
        if (camera.yaw != oy || camera.pitch != op || camera.zoom != oz ||
            camera.panX != ox || camera.panZ != ozz
        ) {
            active = true
        }

        if (active) frame++
    }

    /** Small breathing pulse (0..1) for the halo, frozen to a still value in reduced motion. */
    fun haloPulse(): Float = if (reducedMotion) 0.5f else 0.5f + 0.5f * sin(time * 2.6f)

    /** Reset the camera to the current stage's default view. */
    fun resetCamera() {
        camera.reset()
        if (modeWheel && camera.pitchRest < WHEEL_PITCH_REST) camera.pitchRest = WHEEL_PITCH_REST
        frame++
    }
}
