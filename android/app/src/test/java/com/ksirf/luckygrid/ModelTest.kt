package com.ksirf.luckygrid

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
        assertEquals(NumberRange(1, 144), NumberRange.normalized(0, 2000))
        assertEquals(NumberRange(1, 144), NumberRange.normalized(1, 145))
        assertEquals(NumberRange(998, 999), NumberRange.normalized(999, 999))
        assertEquals(NumberRange(856, 999), NumberRange.normalized(856, 999))
        assertEquals(NumberRange(2, 145), NumberRange.normalized(2, 145))
    }

    @Test
    fun stepperEnablementFollowsLimits() {
        val r = NumberRange(1, 36)
        assertFalse(stepperEnabled(r, StepAction.MinDec))
        assertTrue(stepperEnabled(r, StepAction.MinInc))
        assertTrue(stepperEnabled(r, StepAction.MaxDec))
        assertTrue(stepperEnabled(r, StepAction.MaxInc))

        val maxed = NumberRange(1, 144)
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
        assertEquals("123", sanitizeDigits("12a34"))
        assertEquals("999", sanitizeDigits("9999"))
        assertEquals(NumberRange(20, 21), rangeFromInput("20", ""))
        assertEquals(NumberRange(1, 36), rangeFromInput("", "36"))
        assertEquals(NumberRange(1, 144), rangeFromInput("0", "9999"))
        assertEquals(NumberRange(10, 20), rangeFromInput("10", "20"))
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
        // Far beyond the limit: rubber-banded past the soft limit but bounded by `dim`.
        cam.dragBy(100000f, 0f)
        assertTrue(cam.yaw < YAW_MIN)
        assertTrue(cam.yaw > YAW_MIN - 0.55f)
        cam.endDrag(4000f, 0f, fresh = true, reducedMotion = false)
        assertEquals(YAW_MIN, cam.yawRest, 1e-4f)
        repeat(240) { cam.update(1f / 60f, reducedMotion = false) }
        assertTrue(cam.isSettled())
        assertEquals(YAW_MIN, cam.yaw, 0.002f)

        cam.reset()
        repeat(240) { cam.update(1f / 60f, reducedMotion = false) }
        assertEquals(DEFAULT_YAW, cam.yaw, 0.002f)
        assertEquals(DEFAULT_PITCH, cam.pitch, 0.002f)
        assertEquals(DEFAULT_ZOOM, cam.zoom, 0.002f)
    }

    @Test
    fun zoomIsRubberBandedAtTheLimits() {
        val cam = CameraState()
        repeat(200) { cam.zoomBy(1.2f) }
        assertTrue(cam.zoomGoal < ZOOM_MIN)
        assertTrue(cam.zoomGoal > ZOOM_MIN - 0.35f * 0.35f)
        repeat(120) { cam.update(1f / 60f, reducedMotion = false) }
        assertTrue(cam.zoom >= ZOOM_MIN - 0.005f)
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
        val st = LuckyState(NumberRange(1, 36), reducedMotion = true, seed = 6L)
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
}
