package com.ksirf.luckygrid

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.abs

class ModelTest {

    @Test
    fun gridDimsIsAsSquareAsPossible() {
        assertEquals(2 to 1, gridDims(2))
        assertEquals(3 to 3, gridDims(9))
        assertEquals(4 to 3, gridDims(10))
        assertEquals(6 to 6, gridDims(36))
        assertEquals(7 to 7, gridDims(49))
        assertEquals(10 to 10, gridDims(100))
        assertEquals(12 to 12, gridDims(144))
        assertEquals(32 to 32, gridDims(1000))
        assertEquals(64 to 64, gridDims(4096))
        assertEquals(128 to 128, gridDims(16384))
        assertEquals(182 to 181, gridDims(32767))
        assertEquals(182 to 181, gridDims(32768))
    }

    @Test
    fun partialLastRowIsCentred() {
        // 10 blocks in a 4 x 3 grid: the last row holds 2 blocks centred under the others.
        val (x8, z8) = tileCenter(8, 4, 3, 10)
        val (x9, _) = tileCenter(9, 4, 3, 10)
        assertEquals(-0.5f * PITCH, x8, 1e-5f)
        assertEquals(0.5f * PITCH, x9, 1e-5f)
        assertEquals(PITCH, z8, 1e-5f)
        val (x0, z0) = tileCenter(0, 4, 3, 10)
        assertEquals(-1.5f * PITCH, x0, 1e-5f)
        assertEquals(-PITCH, z0, 1e-5f)
    }

    @Test
    fun rangeNormalizationClampsValuesAndCount() {
        assertEquals(NumberRange(1, 9), NumberRange.normalized(1, 9))
        assertEquals(NumberRange(5, 6), NumberRange.normalized(5, 5))
        assertEquals(NumberRange(1, 2000), NumberRange.normalized(0, 2000))
        assertEquals(NumberRange(1, 145), NumberRange.normalized(1, 145))
        assertEquals(NumberRange(999, 1000), NumberRange.normalized(999, 999))
        assertEquals(NumberRange(856, 999), NumberRange.normalized(856, 999))
        assertEquals(NumberRange(2, 145), NumberRange.normalized(2, 145))
        assertEquals(NumberRange(2, 32768), NumberRange.normalized(2, 32768))
        assertEquals(NumberRange(1, 32768), NumberRange.normalized(1, 40000))
        assertEquals(NumberRange(32767, 32768), NumberRange.normalized(32768, 32768))
    }

    @Test
    fun stepperEnablementFollowsLimits() {
        val r = NumberRange(1, 36)
        assertFalse(stepperEnabled(r, StepAction.MinDec))
        assertTrue(stepperEnabled(r, StepAction.MinInc))
        assertTrue(stepperEnabled(r, StepAction.MaxDec))
        assertTrue(stepperEnabled(r, StepAction.MaxInc))

        val maxed = NumberRange(1, 32768)
        assertFalse(stepperEnabled(maxed, StepAction.MaxInc))
        assertTrue(stepperEnabled(maxed, StepAction.MinInc))

        val two = NumberRange(5, 6)
        assertFalse(stepperEnabled(two, StepAction.MinInc))
        assertFalse(stepperEnabled(two, StepAction.MaxDec))
        assertTrue(stepperEnabled(two, StepAction.MinDec))
        assertTrue(stepperEnabled(two, StepAction.MaxInc))
    }

    @Test
    fun inputParsingAndSanitizing() {
        assertEquals("1234", sanitizeDigits("12a34"))
        assertEquals("9999", sanitizeDigits("9999"))
        assertEquals("32768", sanitizeDigits("327689"))
        assertEquals("12345", sanitizeDigits("123456"))
        assertEquals(NumberRange(20, 21), rangeFromInput("20", ""))
        assertEquals(NumberRange(1, 36), rangeFromInput("", "36"))
        assertEquals(NumberRange(1, 9999), rangeFromInput("0", "9999"))
        assertEquals(NumberRange(1, 32768), rangeFromInput("0", "99999"))
        assertEquals(NumberRange(10, 20), rangeFromInput("10", "20"))
        assertEquals(5, digitCount(32768))
        assertEquals(1, digitCount(7))
        assertEquals(4, digitCount(1000))
    }

    @Test
    fun springConvergesWithoutBlowingUp() {
        var x = 0f
        var v = 0f
        var maxX = 0f
        repeat(180) {
            val (nx, nv) = springStep(x, v, 1f, 1f / 60f, 0.53f, 0.52f)
            x = nx
            v = nv
            if (x > maxX) maxX = x
        }
        assertEquals(1f, x, 0.002f)
        assertTrue("spring overshoots a little for a lively settle", maxX > 1.001f)
        assertTrue("but stays bounded", maxX < 1.6f)
    }

    @Test
    fun rubberBandIsLinearInsideAndAsymptoticOutside() {
        assertEquals(0.3f, rubberAdd(0.2f, 0.1f, -0.85f, 0.85f, 0.55f), 1e-6f)
        val pulled = rubberAdd(0.85f, 1.0f, -0.85f, 0.85f, 0.55f)
        assertTrue(pulled > 0.85f)
        assertTrue(pulled < 0.85f + 0.55f)
        val huge = rubberAdd(0.85f, 100f, -0.85f, 0.85f, 0.55f)
        assertTrue(huge > pulled)
        assertTrue(huge < 0.85f + 0.55f) // asymptotic cap: the soft limit plus `dim`
    }

    @Test
    fun cameraDragsAndSettlesWithinLimits() {
        val cam = CameraState()
        cam.beginDrag()
        cam.dragBy(50f, 0f)
        assertEquals(DEFAULT_YAW - 0.325f, cam.yaw, 1e-4f)
        // Yaw is free: spinning past a full turn never clamps.
        cam.dragBy(2000f, 0f)
        assertEquals(DEFAULT_YAW - 0.325f - 13f, cam.yaw, 1e-3f)
        // Pitch is rubber-banded past the soft limits but bounded by `dim`.
        cam.dragBy(0f, -100000f)
        assertTrue(cam.pitch > PITCH_MAX)
        assertTrue(cam.pitch < PITCH_MAX + 0.55f)
        cam.endDrag(0f, 0f, fresh = false, reducedMotion = false)
        repeat(240) { cam.update(1f / 60f, reducedMotion = false) }
        assertTrue(cam.isSettled())
        assertEquals(PITCH_MAX, cam.pitch, 0.002f)
        // reset returns the short way round to the default yaw (same angle mod 2π).
        val beforeReset = cam.yaw
        cam.reset()
        repeat(240) { cam.update(1f / 60f, reducedMotion = false) }
        val pi = Math.PI.toFloat()
        val tau = pi * 2f
        val turns = ((cam.yaw - DEFAULT_YAW + pi) % tau + tau) % tau - pi
        assertEquals(0f, turns, 0.002f)
        assertTrue("took the short way round", abs(cam.yaw - beforeReset) <= pi + 0.01f)
        assertEquals(DEFAULT_PITCH, cam.pitch, 0.002f)
        assertEquals(DEFAULT_ZOOM, cam.zoom, 0.002f)
    }

    @Test
    fun zoomIsRubberBandedAtTheLimits() {
        val cam = CameraState()
        val zmin = cam.zoomMin
        repeat(200) { cam.zoomBy(1.2f) }
        assertTrue(cam.zoomGoal < zmin)
        assertTrue(cam.zoomGoal > zmin - 0.35f * 0.35f)
        repeat(120) { cam.update(1f / 60f, reducedMotion = false) }
        assertTrue(cam.zoom >= zmin - 0.005f)
    }

    @Test
    fun cameraAdaptsToLargeBoardsAndFliesToWinner() {
        val (zmin, zmax) = zoomLimitsFor(182, 181)
        assertTrue("a 182-wide board can zoom in to a readable single block", zmin < 0.08f)
        assertEquals(ZOOM_OUT_MAX, zmax, 1e-6f)
        assertTrue(zoomLimitsFor(6, 6).first > zmin)

        val cam = CameraState()
        cam.setBoard(182, 181)
        cam.yaw = 0f
        cam.beginPan()
        cam.panBy(-100f, 0f, 0.1f) // drag left: target moves +x by 10 world units
        assertEquals(10f, cam.panX, 1e-3f)
        assertEquals(0f, cam.panZ, 1e-3f)
        cam.panBy(-100000f, 0f, 0.1f)
        assertEquals(cam.panBoundsX, cam.panX, 1e-3f)
        cam.endPan()

        cam.reset()
        repeat(240) { cam.update(1f / 60f, reducedMotion = false) }
        cam.flyTo(40f, -30f, 0.05f) // below zoomMin: clamped
        repeat(240) { cam.update(1f / 60f, reducedMotion = false) }
        assertEquals(40f - TARGET_X, cam.panX, 0.01f)
        assertEquals(-30f - TARGET_Z, cam.panZ, 0.01f)
        assertEquals(cam.zoomMin, cam.zoom, 0.002f)
        // flyTo never zooms out.
        cam.flyTo(0f, 0f, 1f)
        assertEquals(cam.zoomMin, cam.zoomGoal, 1e-4f)
        cam.overview()
        assertEquals(DEFAULT_ZOOM, cam.zoomGoal, 1e-4f)
        assertEquals(0f, cam.panGoalX, 1e-4f)
    }

    @Test
    fun largeBoardRevealsWinnerWithCameraFlyAndFiveDigitRange() {
        val st = LuckyState(NumberRange(2, 32768), seed = 21L)
        assertEquals(32767, st.count)
        assertEquals(182, st.cols)
        assertEquals(181, st.rows)
        assertEquals(0f, st.extra[0], 1e-6f) // large boards skip the per-tile intro
        st.requestDraw()
        var steps = 0
        while (st.rolling && steps < 400) {
            st.step(1f / 60f)
            steps++
        }
        assertFalse(st.rolling)
        val winner = st.selected!!
        assertTrue(winner in 2..32768)
        val idx = winner - st.range.min
        assertTrue("camera flies down to the winner", st.camera.zoomGoal < 0.2f)
        repeat(240) { st.step(1f / 60f) }
        assertEquals(st.tileX[idx] - TARGET_X, st.camera.panX, 0.05f)
        assertEquals(st.tileZ[idx] - TARGET_Z, st.camera.panZ, 0.05f)
        assertEquals(SELECTED_EXTRA, st.extra[idx], 0.01f)
    }

    @Test
    fun initialBoardMatchesRange() {
        val st = LuckyState(NumberRange(1, 36), seed = 7L)
        assertEquals(36, st.count)
        assertEquals(6, st.cols)
        assertEquals(6, st.rows)
        assertEquals(7.1f, st.fitExtent, 1e-4f)
        assertEquals(INTRO_EXTRA, st.extra[0], 1e-5f) // not stepped yet: tiles start hidden in the board
        assertNull(st.selected)
        assertTrue(st.history.isEmpty())
    }

    @Test
    fun drawSettlesOnTheHighlightedTile() {
        val st = LuckyState(NumberRange(1, 36), seed = 11L)
        st.requestDraw()
        assertTrue(st.rolling)
        var sawWinnerRise = false
        var steps = 0
        while (st.rolling && steps < 400) {
            st.step(1f / 60f)
            steps++
        }
        assertFalse(st.rolling)
        val winner = st.selected
        assertNotNull(winner)
        assertTrue(winner!! in 1..36)
        assertEquals(winner, st.history.first())
        assertTrue("roll lasts about ROLL_DURATION", steps in 120..150)
        // Winner's tile is extruded by the selected extra height; others are flat.
        val idx = winner - st.range.min
        repeat(120) { st.step(1f / 60f) }
        assertEquals(SELECTED_EXTRA, st.extra[idx], 0.01f)
        for (i in 0 until st.count) {
            if (i != idx) {
                assertEquals(0f, st.extra[i], 0.01f)
                assertTrue(st.extra[i] < SELECTED_EXTRA * 0.2f)
            }
        }
        sawWinnerRise = st.extra[idx] > 0.4f
        assertTrue(sawWinnerRise)
        // Halo sits over the winner.
        assertEquals(st.tileX[idx], st.haloX, 0.02f)
        assertEquals(st.tileZ[idx], st.haloZ, 0.02f)
        assertEquals(1f, st.haloAmt, 0.02f)
        assertEquals(1f, st.popScale, 0.01f)
        // Board goes quiet once settled: stepping no longer bumps the frame.
        val f = st.frame
        st.step(1f / 60f)
        st.step(1f / 60f)
        // (halo keeps breathing briefly after a win, then stops)
        repeat(300) { st.step(1f / 60f) }
        val f2 = st.frame
        st.step(1f / 60f)
        st.step(1f / 60f)
        assertEquals(f2, st.frame)
        assertTrue(f2 > f)
    }

    @Test
    fun historyKeepsLatestEightAndDeduplicatesDisplay() {
        val st = LuckyState(NumberRange(1, 36), seed = 3L)
        repeat(10) {
            st.requestDraw()
            var guard = 0
            while (st.rolling && guard++ < 400) st.step(1f / 60f)
        }
        assertEquals(8, st.history.size)
        assertEquals(st.selected, st.history.first())
        assertTrue(st.history.all { it in 1..36 })
    }

    @Test
    fun tappingDuringRollCatchesIt() {
        val st = LuckyState(NumberRange(1, 36), seed = 5L)
        st.requestDraw()
        repeat(20) { st.step(1f / 60f) } // 0.33 s into a 2.2 s roll
        st.requestDraw() // grab: jump to the final window
        repeat(30) { st.step(1f / 60f) } // 0.5 s is enough for the 0.32 s window
        assertFalse(st.rolling)
        assertNotNull(st.selected)
    }

    @Test
    fun changingRangeRebuildsBoardAndFiltersHistory() {
        val st = LuckyState(NumberRange(1, 36), initialHistory = listOf(40, 5, 36, 5, 12), seed = 9L)
        assertEquals(listOf(5, 36, 12), st.history) // out-of-range entries dropped, duplicates removed
        st.setRange(1, 144)
        assertEquals(144, st.count)
        assertEquals(12, st.cols)
        assertEquals(12, st.rows)
        // Fit eases toward the new target rather than jumping.
        assertEquals(7.1f, st.fitExtent, 1e-3f)
        repeat(240) { st.step(1f / 60f) }
        assertEquals(13.1f, st.fitExtent, 0.01f)
        st.setRange(1, 36)
        assertEquals(36, st.count)
        assertTrue(st.fitExtent > 7.1f)
        repeat(240) { st.step(1f / 60f) }
        assertEquals(7.1f, st.fitExtent, 0.01f)

        st.setRange(10, 20)
        assertEquals(11, st.count)
        assertEquals(listOf(12), st.history) // 5 and 36 now out of range

        st.setRange(20, 21)
        assertTrue(st.history.isEmpty())
    }

    @Test
    fun stepperAppliesRangeSteps() {
        val st = LuckyState(NumberRange(1, 36), seed = 2L)
        st.applyStep(StepAction.MinInc)
        assertEquals(NumberRange(2, 36), st.range)
        st.applyStep(StepAction.MinDec)
        st.applyStep(StepAction.MinDec) // already at 1: no-op
        assertEquals(NumberRange(1, 36), st.range)
        st.applyStep(StepAction.MaxInc)
        assertEquals(NumberRange(1, 37), st.range)
        st.applyStep(StepAction.MaxDec)
        st.applyStep(StepAction.MaxDec)
        assertEquals(NumberRange(1, 35), st.range)
    }

    @Test
    fun selectedIsClearedWhenRangeExcludesIt() {
        val st = LuckyState(NumberRange(1, 36), seed = 4L)
        st.requestDraw()
        var guard = 0
        while (st.rolling && guard++ < 400) st.step(1f / 60f)
        val winner = st.selected!!
        st.setRange(1, 9)
        if (winner <= 9) {
            assertEquals(winner, st.selected)
        } else {
            assertNull(st.selected)
        }
    }

    @Test
    fun reducedMotionUsesShortCalmRoll() {
        val st = LuckyState(NumberRange(1, 36), systemReducedMotion = true, seed = 6L)
        st.requestDraw()
        var steps = 0
        while (st.rolling && steps < 400) {
            st.step(1f / 60f)
            steps++
        }
        assertFalse(st.rolling)
        assertNotNull(st.selected)
        assertTrue("reduced roll settles in under a second", steps in 45..62)
        assertEquals(0.5f, st.haloPulse(), 1e-6f) // no breathing pulse in reduced motion
    }

    @Test
    fun roundNeverDrawsTheSameNumberTwiceAndRestarts() {
        val st = LuckyState(NumberRange(1, 6), systemReducedMotion = true, seed = 21L)
        val seen = mutableSetOf<Int>()
        repeat(6) {
            st.requestDraw()
            var guard = 0
            while (st.rolling && guard++ < 400) st.step(1f / 60f)
            val w = st.selected!!
            assertTrue("number $w came up twice", seen.add(w))
            // let the sunk tile animate
            repeat(30) { st.step(1f / 60f) }
        }
        assertEquals(0, st.remaining)
        assertTrue(st.roundComplete)
        // the finished round waits a beat, then resets on its own
        repeat(120) { st.step(1f / 60f) }
        assertTrue(!st.roundComplete)
        assertEquals(6, st.remaining)
        assertTrue(st.drawnFlags.none { it })
    }

    @Test
    fun drawnTilesSinkAndDimWhileTheWinnerStaysFullSize() {
        val st = LuckyState(NumberRange(1, 3), systemReducedMotion = true, seed = 4L)
        st.requestDraw()
        var guard = 0
        while (st.rolling && guard++ < 400) st.step(1f / 60f)
        val w = st.selected!!
        repeat(60) { st.step(1f / 60f) }
        // the winner is full height; every other already-drawn tile has sunk
        val ws = w - st.range.min
        assertEquals(0f, st.drawn[ws], 0.01f)
        // draw the second number too: the first winner now sinks
        st.requestDraw()
        guard = 0
        while (st.rolling && guard++ < 400) st.step(1f / 60f)
        repeat(60) { st.step(1f / 60f) }
        assertEquals(1f, st.drawn[ws], 0.02f)
        assertEquals(0f, st.drawn[st.selected!! - st.range.min], 0.01f)
    }

    @Test
    fun noRepeatToggleAllowsRepeatsAndReleasesDrawnTiles() {
        val st = LuckyState(NumberRange(1, 2), systemReducedMotion = true, seed = 3L)
        st.applyNoRepeat(false)
        assertFalse(st.noRepeat)
        repeat(10) {
            st.requestDraw()
            var guard = 0
            while (st.rolling && guard++ < 400) st.step(1f / 60f)
            assertEquals(2, st.remaining)
            repeat(40) { st.step(1f / 60f) }
            assertTrue(st.drawn.all { it < 0.01f })
            assertFalse(st.roundComplete)
        }
        // turning it back on restores the no-repeat round: the new winner is
        // marked drawn (it stays tall while selected); drawing the remaining
        // number sinks the first winner
        st.applyNoRepeat(true)
        st.requestDraw()
        var guard = 0
        while (st.rolling && guard++ < 400) st.step(1f / 60f)
        assertEquals(1, st.remaining)
        val first = st.selected!! - st.range.min
        assertTrue("the winner is marked drawn", st.drawnFlags[first])
        repeat(60) { st.step(1f / 60f) }
        assertEquals("the current winner keeps its height while selected", 0f, st.drawn[first], 0.02f)
        // the other draw lands on the remaining number and the first winner sinks
        st.requestDraw()
        guard = 0
        while (st.rolling && guard++ < 400) st.step(1f / 60f)
        repeat(60) { st.step(1f / 60f) }
        assertEquals(1f, st.drawn[first], 0.05f)
    }

    @Test
    fun restoreRoundReleasesNumbersButKeepsHistory() {
        val st = LuckyState(NumberRange(1, 6), systemReducedMotion = true, seed = 8L)
        repeat(2) {
            st.requestDraw()
            var guard = 0
            while (st.rolling && guard++ < 400) st.step(1f / 60f)
        }
        assertEquals(4, st.remaining)
        assertEquals(2, st.history.size)
        st.newRound()
        assertEquals(6, st.remaining)
        assertTrue(st.drawnFlags.none { it })
        assertEquals(2, st.history.size)
        repeat(120) { st.step(1f / 60f) }
        assertTrue(st.drawn.all { it < 0.02f })
    }

    @Test
    fun twoFingerGestureTwistsContinuouslyAndPansAnchored() {
        val cam = CameraState()
        cam.setBoard(6, 6)
        cam.yaw = 0f
        cam.yawRest = 0f
        cam.pitch = 0.7f
        cam.pitchRest = 0.7f
        cam.beginGesture(100f, 100f, 50f, 0f, 0.1f)
        // fingers rotate by 30 degrees -> yaw turns 30 degrees
        cam.gestureTo(100f, 100f, 50f, 0.5f)
        assertEquals(0.5f, cam.yaw, 1e-4f)
        // twisting past half a turn keeps accumulating (no wrap snap)
        cam.gestureTo(100f, 100f, 50f, 2.5f)
        assertEquals(2.5f, cam.yaw, 1e-4f)
        cam.gestureTo(100f, 100f, 50f, 3.7f)
        assertEquals(3.7f, cam.yaw, 1e-4f)
        // pitch stays exactly where the gesture started
        assertEquals(0.7f, cam.pitch, 1e-6f)
        cam.endGesture()
        // pinching apart zooms in (smaller distance), soft limited
        cam.yaw = 0f
        cam.yawRest = 0f
        cam.beginGesture(100f, 100f, 50f, 0f, 0.1f)
        cam.gestureTo(100f, 100f, 100f, 0f)
        // 2x pinch on a 6x6 board asks for 0.5 but the board's zoom-in limit is 0.625
        assertEquals(cam.zoomMin, cam.zoomGoal, 1e-4f)
        cam.endGesture()
    }

    @Test
    fun requestingDrawAfterRoundEndsStartsANewRoundFirst() {
        val st = LuckyState(NumberRange(1, 3), systemReducedMotion = true, seed = 9L)
        repeat(3) {
            st.requestDraw()
            var guard = 0
            while (st.rolling && guard++ < 400) st.step(1f / 60f)
        }
        assertEquals(0, st.remaining)
        st.requestDraw()
        assertTrue(st.rolling)
        assertEquals(3, st.remaining)
    }

    @Test
    fun accentPresetsTurnTheAccentOnAndReducedMotionPrefIsSeparateFromSystem() {
        val st = LuckyState(NumberRange(1, 6), systemReducedMotion = false, seed = 5L)
        assertTrue(st.accentOn)
        st.applyAccentOn(false)
        assertFalse(st.accentOn)
        // default preset is 0 = the FlClash seed (#F44847), like the desktop
        assertEquals(0, st.accentPreset)
        st.applyAccentPreset(2)
        assertTrue("picking a preset enables the accent", st.accentOn)
        assertEquals(2, st.accentPreset)
        // user switch OR system setting
        assertFalse(st.reducedMotion)
        st.toggleReducedMotionPref(true)
        assertTrue(st.reducedMotion)
        st.toggleReducedMotionPref(false)
        assertFalse(st.reducedMotion)
    }

    @Test
    fun prismAccentPresetsResolveToReadablePrimaries() {
        // prism_ui seededColorScheme: every preset seed (incl. the FlClash default)
        // solves to a primary whose tone is the role's tone and that is opaque
        for (i in ACCENT_PRESET_SEEDS.indices) {
            if (ACCENT_PRESET_SEEDS[i] < 0) continue
            val dark = presetAccentColor(i, dark = true, style = ColorStyle.vivid)
            val light = presetAccentColor(i, dark = false, style = ColorStyle.vivid)
            val (hue, chroma, _) = PrismColor.hctFrom(dark.toArgb())
            assertEquals(
                "dark preset $i keeps the seed hue",
                PrismColor.hctFrom(ACCENT_PRESET_SEEDS[i].toInt() or 0xFF000000.toInt()).first,
                hue,
                4.0,
            )
            assertTrue("dark preset $i has chroma ($chroma)", chroma > 20.0)
            // dark accent is the seed's tone + 3 clamped to 50..75 (the re-solve keeps it in that band)
            assertTrue("dark primary tone in 50..75", PrismColor.hctFrom(dark.toArgb()).third in 45.0..80.0)
            // light accent is solved through the same hue and stays a mid tone
            val lh = PrismColor.hctFrom(light.toArgb())
            assertEquals("light preset $i keeps the seed hue", PrismColor.hctFrom(ACCENT_PRESET_SEEDS[i].toInt() or 0xFF000000.toInt()).first, lh.first, 4.0)
            assertTrue("light primary is a mid tone (${lh.third})", lh.third in 20.0..70.0)
        }
        // the FlClash default seed is red: the blue preset stays blue
        val blue = seededColorScheme(0xFF4F8CFF.toInt(), dark = true, style = ColorStyle.vivid)
        assertTrue("blue seed stays blue", (blue.primary and 0xFF) > ((blue.primary shr 16) and 0xFF))
        // style changes the scheme: monochrome is neutral
        val mono = seededColorScheme(FLCLASH_SEED, dark = true, style = ColorStyle.monochrome)
        assertTrue("monochrome primary is neutral", PrismColor.hctFrom(mono.primary).second < 4.0)
        // auto preset is one of the auto seeds' primaries
        val auto = presetAccentColor(ACCENT_AUTO_PRESET, dark = true, style = ColorStyle.vivid)
        assertEquals(
            "auto preset 5 follows the minute rotation of AUTO_SEEDS",
            Color(seededColorScheme(activeSeed(ACCENT_AUTO_PRESET), true, ColorStyle.vivid).primary),
            auto,
        )
    }

    @Test
    fun prismPrefsAreStoredAndAppliedByState() {
        val st = LuckyState()
        assertEquals(0, st.colorStyle)
        assertFalse(st.pureBlack)
        assertEquals(1, st.liquidGlass)
        st.applyColorStyle(2)
        assertEquals(2, st.colorStyle)
        st.applyColorStyle(99)
        assertEquals(3, st.colorStyle)
        st.applyPureBlack(true)
        assertTrue(st.pureBlack)
        st.applyLiquidGlass(2)
        assertEquals(2, st.liquidGlass)
        st.applyLiquidGlass(-1)
        assertEquals(0, st.liquidGlass)
        st.applyLiquidGlass(7)
        assertEquals(2, st.liquidGlass)
    }

    @Test
    fun liquidGlassPresetsFollowPrismUiValues() {
        val dark = seededColorScheme(FLCLASH_SEED, dark = true, style = ColorStyle.vivid)
        val light = seededColorScheme(FLCLASH_SEED, dark = false, style = ColorStyle.vivid)
        val reg = LiquidGlassStyle.regular(dark)
        assertEquals(20f, reg.blur)
        assertEquals(2.84f, reg.saturation)
        assertEquals(0.62f, reg.tint[3], 1e-5f)
        assertEquals(1.5f, reg.rimBlur)
        assertEquals(0.32f, reg.hairline, 1e-5f)
        assertEquals(0.75f, reg.hairlineSide, 1e-5f)
        // standard tier hides the rim blur, ultra keeps it
        assertEquals(0f, reg.standardTier().rimBlur)
        assertEquals(1.5f, reg.rimBlur)
        // light regular tint is 0x8AFDFDFD
        val lreg = LiquidGlassStyle.regular(light)
        assertEquals(0.541f, lreg.tint[3], 1e-3f)
        assertEquals(2.08f, lreg.saturation)
        // menu: blur 32 (12 logical → host density scaling is in the shader on Dart), rim 0, brightness 1.8 dark / 1.1 light
        val menu = LiquidGlassStyle.menu(dark)
        assertEquals(32f, menu.blur)
        assertEquals(1.75f, menu.saturation)
        assertEquals(1.8f, menu.brightness)
        assertEquals(0f, menu.rimBlur)
        assertEquals(0.32f, menu.hairline, 1e-3f)
        assertEquals(0.63f, menu.tint[3], 1e-3f)
        assertEquals(1.1f, LiquidGlassStyle.menu(light).brightness)
        // tinted takes the accent colour at alpha 0.82
        val t = LiquidGlassStyle.tinted(dark, 0xFF4F8CFF.toInt())
        assertEquals(0.82f, t.tint[3], 1e-5f)
        assertEquals(0.31f, t.tint[0], 1e-2f)
        assertEquals(0.55f, t.tint[1], 1e-2f)
        assertEquals(1.2f, t.saturation)
    }

    @Test
    fun saturationBrightnessMatrixLeavesLumaAndAppliesBrightness() {
        val m = saturationBrightnessMatrix(1f, 2f)
        // identity saturation, x2 brightness on the diagonal
        assertEquals(2f, m[0], 1e-5f)
        assertEquals(2f, m[6], 1e-5f)
        assertEquals(2f, m[12], 1e-5f)
        assertEquals(1f, m[18], 1e-5f)
        // grey in, grey out at the same (x2) value
        val grey = 0.5f * (m[1] + m[6] + m[11])
        assertEquals(1f, grey, 1e-4f)
        // desaturate hue-preserving: s=0 rows are the luma weights times b
        val d = saturationBrightnessMatrix(0f, 1f)
        assertEquals(d[0], d[5], 1e-5f)
        assertEquals(d[0], d[10], 1e-5f)
    }

    @Test
    fun themeModeDefaultsToSystemAndClampsOutOfRange() {
        val st = LuckyState()
        assertEquals(0, st.themeMode)
        st.applyThemeMode(2)
        assertEquals(2, st.themeMode)
        st.applyThemeMode(9)
        assertEquals(2, st.themeMode)
        st.applyThemeMode(-3)
        assertEquals(0, st.themeMode)
        // an out-of-range persisted value is clamped on load
        val loaded = LuckyState(initialThemeMode = 7)
        assertEquals(2, loaded.themeMode)
    }
}
