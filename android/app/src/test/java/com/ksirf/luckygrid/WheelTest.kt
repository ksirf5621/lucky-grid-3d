package com.ksirf.luckygrid

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import androidx.compose.ui.graphics.toArgb
import kotlin.math.PI
import kotlin.math.abs
import kotlin.random.Random

class WheelTest {
    private val tau = (PI * 2.0).toFloat()

    private fun angDiff(a: Float, b: Float): Float {
        var d = (a - b) % tau
        if (d > PI) d -= tau
        if (d < -PI) d += tau
        return abs(d)
    }

    @Test
    fun sectorLookupMatchesTheSpan() {
        for (n in 2..WHEEL_MAX_OPTIONS) {
            val step = tau / n
            for (rot in floatArrayOf(0f, 0.37f, -1.9f, 5.2f)) {
                for (i in 0 until n) {
                    // a rotation that puts sector i's centre under the pointer
                    val want = wheelRotationForSector(i, n)
                    assertEquals(i, wheelSectorAt(want, n))
                            // every sector spans the same arc length
                    assertEquals(step, wheelSectorSpan(i, n).second - wheelSectorSpan(i, n).first, 1e-4f)
                }
                // rotation by a whole turn does not move the sector under the pointer
                assertEquals(wheelSectorAt(rot, n), wheelSectorAt(rot + tau, n))
            }
        }
    }

    @Test
    fun spinLandsOnTheTargetSector() {
        val rng = Random(42)
        for (n in 2..WHEEL_MAX_OPTIONS) {
            for (target in 0 until n) {
                val want = wheelRotationForSector(target, n)
                val start = rng.nextFloat() * tau
                val end = wheelSpinTargetRot(start, want + rng.nextFloat() * (tau / n) * 0.30f)
                assertEquals("lands on $target of $n", target, wheelSectorAt(end, n))
                // at least one full turn forward
                assertTrue("full turn for $n", end - start >= tau - 0.06f)
                assertTrue(end >= start)
            }
        }
    }

    @Test
    fun weightedPickFollowsTheWeights() {
        val rng = Random(7)
        val weights = listOf(1, 3, 1, 1) // option 1 gets 3/6 of the chance
        val counts = IntArray(4)
        for (k in 0 until 6000) {
            counts[wheelPickWeighted(weights, rng)]++
        }
        // expected 1000 / 3000 / 1000 / 1000; allow generous noise
        assertTrue("weight-3 wins about 3x: ${counts[1]} vs ${counts[0]}", counts[1] > counts[0] * 2)
        assertTrue("all options reachable: ${counts.toList()}", counts.all { it > 300 })
    }

    @Test
    fun spinCurveStartsAtZeroEndsAtOneAndDecelerates() {
        assertEquals(0f, wheelSpinCurve(0f, 2.2f))
        assertEquals(1f, wheelSpinCurve(1f, 2.2f))
        val a = wheelSpinCurve(0.2f, 2.2f)
        val b = wheelSpinCurve(0.7f, 2.2f)
        assertTrue(a > 0.2f)
        // decelerating: the same time slice covers less ground later in the spin
        val early = wheelSpinCurve(0.15f, 2.2f) - wheelSpinCurve(0.05f, 2.2f)
        val late = wheelSpinCurve(0.95f, 2.2f) - wheelSpinCurve(0.85f, 2.2f)
        assertTrue("early $early > late $late", early > late * 3f)
        assertTrue(b in 0.7f..1f)
    }

    @Test
    fun spinLandsAndRecordsHistoryWithNoRepeat() {
        val ws = WheelState(
            defaultWheelOptions().take(4),
            seed = 3L,
        )
        val drawn = mutableSetOf<Int>()
        repeat(4) {
            ws.startSpin(0f, false)
            // advance frames until settled
            var guard = 0
            while (ws.spinning && guard < 1000) {
                ws.step(1f / 60f)
                guard++
            }
            assertFalse(ws.spinning)
            assertTrue("spinning for the full duration", guard >= 60)
            val win = ws.winner
            assertTrue(win in 0 until 4)
            assertEquals(win, wheelSectorAt(ws.rot, 4))
            drawn.add(win)
            assertEquals(ws.options[win].label, ws.history.firstOrNull())
        }
        assertEquals("no-repeat round covers every option", 4, drawn.size)
        assertTrue(ws.canRestoreRound)
        // the next spin starts a fresh round (all options back in play)
        ws.startSpin(0f, false)
        assertTrue(ws.spinning)
        assertEquals("old round cleared for the new spin", 0, ws.drawnCount)
        assertEquals("fresh round rounds select from every option", 0, ws.drawnCount)
    }

    @Test
    fun tapSpinsAndCatchJumpsToTheFinalWindow() {
        val ws = WheelState(defaultWheelOptions(), seed = 11L)
        val cx = 100f
        val cy = 100f
        ws.beginTurn(cx, cy, cx, cy, 1000L)
        ws.endTurn(false, false)
        assertTrue("tap starts a spin", ws.spinning)
        // catching mid-spin ends the spin sooner
        ws.beginTurn(cx, cy, cx, cy, 1010L)
        ws.endTurn(false, false)
        var frames = 0
        while (ws.spinning && frames < 2000) {
            ws.step(1f / 60f)
            frames++
        }
        assertFalse(ws.spinning)
        assertTrue("caught spin lands within the final window", frames <= 30)
    }

    @Test
    fun turnRotatesWithTheFingerAndFlingSpins() {
        val ws = WheelState(defaultWheelOptions().take(6), seed = 2L)
        val cx = 200f
        val cy = 200f
        ws.beginTurn(cx + 80f, cy, cx, cy, 0L)
        // drag clockwise around the centre by 0.6 rad in a few fast steps
        for (k in 1..6) {
            val a = k * 0.10f
            ws.followTurn(cx + kotlin.math.cos(a) * 80f, cy + kotlin.math.sin(a) * 80f, cx, cy, k * 16L, 6f)
        }
        assertTrue("wheel followed the finger", ws.rot > 0.4f)
        assertTrue("velocity tracked", ws.rotVel > 0.5f)
        ws.endTurn(true, false)
        assertTrue("fast fling starts a spin", ws.spinning)
    }

    @Test
    fun slowTurnStaysPutAndDoesNotSpin() {
        val ws = WheelState(defaultWheelOptions().take(6), seed = 2L)
        val cx = 200f
        val cy = 200f
        ws.beginTurn(cx + 80f, cy, cx, cy, 0L)
        ws.followTurn(cx + 80f, cy + 1f, cx, cy, 16L, 6f) // under the slop: no rotation
        assertEquals(wheelRestRot(6), ws.rot)
        ws.followTurn(cx + 76f, cy + 24f, cx, cy, 600L, 6f) // slow move
        assertFalse(ws.spinning)
        val before = ws.rot
        assertTrue(before != wheelRestRot(6))
        ws.endTurn(false, false)
        assertFalse("slow release stays where it is", ws.spinning)
        assertEquals(before, ws.rot)
    }

    @Test
    fun optionsAddDeleteClampAndNormalize() {
        val ws = WheelState(defaultWheelOptions().take(2), seed = 1L)
        ws.deleteOption(0)
        assertEquals("cannot delete below the minimum", 2, ws.count)
        val added = ws.addOption()
        assertEquals(2, added)
        ws.updateOption(0) { it.copy(weight = 99) }
        assertEquals(WHEEL_MAX_WEIGHT, ws.options[0].weight)
        ws.updateOption(0) { it.copy(weight = 0) }
        assertEquals(1, ws.options[0].weight)
        // long labels are truncated and whitespace collapsed
        ws.updateOption(1) { it.copy(label = "  a   b\tc d e f g h i j k l m n  ") }
        assertTrue(ws.options[1].label.length <= WHEEL_MAX_LABEL_CHARS)
        assertFalse(ws.options[1].label.contains("  "))
        // fill to the max and try one more
        while (ws.count < WHEEL_MAX_OPTIONS) assertTrue(ws.addOption() >= 0)
        assertEquals(-1, ws.addOption())
    }

    @Test
    fun restoreRoundClearsDrawnAndRewinds() {
        val ws = WheelState(defaultWheelOptions().take(3), seed = 5L)
        ws.startSpin(0f, false)
        while (ws.spinning) ws.step(1f / 60f)
        assertTrue(ws.drawnCount >= 1)
        val winner = ws.winner
        assertTrue(ws.canRestoreRound)
        ws.newRound()
        assertEquals(0, ws.drawnCount)
        assertEquals(-1, ws.winner)
        assertFalse(ws.canRestoreRound)
        assertEquals(wheelRestRot(3), ws.rot)
        assertTrue(winner in 0..2)
    }

    @Test
    fun pointerHistoryAndModePersistRoundTrip() {
        val options = listOf(
            WheelOption("A", 2, 3),
            WheelOption("B", 1, null),
            WheelOption("C|含竖线", 20, 5),
        )
        val encoded = encodeWheelOptions(options)
        val decoded = decodeWheelOptions(encoded)!!
        assertEquals(3, decoded.size)
        assertEquals("A", decoded[0].label)
        assertEquals(2, decoded[0].weight)
        assertEquals(3, decoded[0].color)
        assertEquals(null, decoded[1].color)
        assertEquals(20, decoded[2].weight)
        // invalid / too-short input falls back
        assertEquals(null, decodeWheelOptions("only-one|1|"))
        assertEquals(null, decodeWheelOptions(""))
        // mode switch keeps the board state and adjusts the camera limits
        val st = LuckyState(NumberRange(1, 36), seed = 9L)
        st.switchStage(true)
        assertTrue(st.modeWheel)
        assertEquals(WHEEL_PITCH_REST, st.camera.pitchRest)
        assertEquals(WHEEL_ZOOM_MIN, st.camera.zoomMin)
        st.switchStage(false)
        assertFalse(st.modeWheel)
        assertTrue(st.camera.zoomMin > WHEEL_ZOOM_MIN)
        assertEquals(36, st.count)
    }

    @Test
    fun paletteHasSixDistinctColours() {
        assertEquals(6, WHEEL_PALETTE.size)
        assertEquals(6, WHEEL_PALETTE.map { Triple(it.red, it.green, it.blue) }.toSet().size)
    }
}
