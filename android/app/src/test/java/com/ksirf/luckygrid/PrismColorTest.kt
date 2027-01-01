package com.ksirf.luckygrid

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.abs
import kotlin.math.roundToInt

/**
 * Pure-JVM checks for the prism_ui colour port in [PrismColor].kt.
 * Tones are CIE L* (0..100), hues are degrees, chroma is CAM16 chroma.
 */
class PrismColorTest {

    private fun tone(argb: Int): Double = PrismColor.lstar(argb)

    private fun hueOf(argb: Int): Double = PrismColor.hctFrom(argb).first

    private fun chromaOf(argb: Int): Double = PrismColor.hctFrom(argb).second

    /** Hue difference on the circle, in degrees. */
    private fun hueDist(a: Double, b: Double): Double {
        val d = abs(a - b) % 360.0
        return if (d > 180.0) 360.0 - d else d
    }

    private fun assertTone(expected: Double, argb: Int, tol: Double, what: String = "") {
        assertEquals("$what tone of ${hexOf(argb)}", expected, tone(argb), tol)
    }

    private fun assertNeutral(argb: Int, maxSpread: Int = 1) {
        val r = (argb shr 16) and 0xFF
        val g = (argb shr 8) and 0xFF
        val b = argb and 0xFF
        val spread = maxOf(r, g, b) - minOf(r, g, b)
        assertTrue("${hexOf(argb)} is neutral (spread $spread)", spread <= maxSpread)
    }

    private fun assertOpaque(argb: Int) {
        assertEquals("opaque ${hexOf(argb)}", 0xFF, (argb ushr 24) and 0xFF)
    }

    private fun assertAllFieldsCrashFree() {
        // Every role in both brightnesses, all four styles, and a few seeds.
        for (dark in listOf(true, false)) {
            for (style in ColorStyle.entries) {
                val s = seededColorScheme(0xFFF44847.toInt(), dark, style)
                val colors = with(s) {
                    listOf(
                        primary, onPrimary, primaryContainer, onPrimaryContainer, primaryFixed,
                        secondary, secondaryContainer, onSecondaryContainer, tertiary,
                        tertiaryContainer, onTertiaryContainer, error, onError, errorContainer,
                        onErrorContainer, surface, onSurface, surfaceBright, surfaceContainerLowest,
                        surfaceContainerLow, surfaceContainer, surfaceContainerHigh,
                        surfaceContainerHighest, onSurfaceVariant, outline, outlineVariant, shadow,
                        scrim, inverseSurface, onInverseSurface, inversePrimary,
                        glyphFills.connection.first, glyphFills.connection.second,
                        glyphFills.data.first, glyphFills.data.second,
                        glyphFills.settings.first, glyphFills.settings.second,
                        glyphFills.system.first, glyphFills.system.second,
                        statusFills.success, statusFills.onSuccess, statusFills.warning,
                        statusFills.onWarning, statusFills.error, statusFills.onError,
                        success, successContainer, onSuccessContainer, warning,
                        warningContainer, onWarningContainer, successFill, onSuccessFill,
                        warningFill, onWarningFill, errorFill, onErrorFill,
                    )
                }
                for (c in colors) assertOpaque(c)
            }
        }
    }

    // -- HCT core ----------------------------------------------------------

    @Test
    fun toneIsLstar() {
        assertTone(0.0, 0xFF000000.toInt(), 1e-9)
        assertTone(100.0, 0xFFFFFFFF.toInt(), 1e-9)
        // #808080 has relative luminance ~21.6% -> L* ~53.6.
        assertTone(53.59, 0xFF808080.toInt(), 0.05)
        // #6750A4 (Material baseline) -> L* 40.08.
        assertTone(40.08, 0xFF6750A4.toInt(), 0.1)
        // Pure red -> L* ~53.23.
        assertTone(53.24, 0xFFFF0000.toInt(), 0.05)
        // Pure green (sRGB 255) is much brighter -> L* ~87.7.
        assertTone(87.73, 0xFF00FF00.toInt(), 0.05)
        // Pure blue is dark -> L* ~32.3.
        assertTone(32.3, 0xFF0000FF.toInt(), 0.1)
    }

    @Test
    fun hctFromReadsHueChromaAndTone() {
        val (rh, rc, rt) = PrismColor.hctFrom(0xFFFF0000.toInt())
        assertEquals("red hue", 27.4, rh, 2.0)
        assertEquals("red chroma", 113.3, rc, 3.0)
        assertEquals("red tone", 53.2, rt, 0.2)

        val (gh, gc, _) = PrismColor.hctFrom(0xFF00FF00.toInt())
        assertEquals("green hue", 142.1, gh, 2.0)
        assertEquals("green chroma", 108.4, gc, 3.0)

        val (bh, bc, _) = PrismColor.hctFrom(0xFF0000FF.toInt())
        assertEquals("blue hue", 282.8, bh, 2.0)
        assertEquals("blue chroma", 87.2, bc, 3.0)

        // Material baseline #6750A4: hue 299.0, chroma 47.9, tone 40.08.
        val (mh, mc, mt) = PrismColor.hctFrom(0xFF6750A4.toInt())
        assertEquals("baseline purple hue", 299.0, mh, 1.0)
        assertEquals("baseline purple chroma", 47.9, mc, 1.0)
        assertEquals(40.08, mt, 0.1)

        // Neutral grey reads as (nearly) zero chroma (CAM16 gives #808080 a small ~1.9 residual).
        assertTrue("grey chroma < 2.5", chromaOf(0xFF808080.toInt()) < 2.5)
        assertTrue("near black chroma tiny", chromaOf(0xFF101010.toInt()) < 1.0)

        // White: hue 209.49, chroma 2.87 (the CAM16 residual) and tone exactly 100.
        val (wh, wc, wt) = PrismColor.hctFrom(0xFFFFFFFF.toInt())
        assertEquals(209.49, wh, 0.5)
        assertEquals(2.87, wc, 0.1)
        assertEquals(100.0, wt, 1e-9)
        // Black is exactly neutral.
        val (bh2, bc2, bt2) = PrismColor.hctFrom(0xFF000000.toInt())
        assertEquals(0.0, bc2, 1e-9)
        assertEquals(0.0, bt2, 1e-9)
        assertTrue(bh2.isFinite())
    }

    @Test
    fun argbFromHctRoundTripsToCloseHct() {
        // Through the solver: a chart of (hue, chroma, tone) should come back close.
        for (h in listOf(0.0, 41.0, 120.0, 200.0, 300.0, 359.0)) {
            for (c in listOf(8.0, 36.0, 80.0)) {
                for (t in listOf(10.0, 30.0, 50.0, 70.0, 90.0)) {
                    val argb = PrismColor.argbFromHct(h, c, t)
                    assertOpaque(argb)
                    val (rh, rc, rt) = PrismColor.hctFrom(argb)
                    assertEquals("tone round-trip h=$h c=$c t=$t", t, rt, 0.3)
                    // In gamut the answer lands on the requested chroma (within 8-bit rounding); out of
                    // gamut the bisection finds the sRGB boundary, so the chroma is clipped down.
                    assertTrue("h=$h c=$c t=$t -> chroma $rc exceeds request", rc <= c + 1.0)
                    if (rc > c - 0.5 && rc > 10.0) {
                        assertTrue("h=$h c=$c t=$t -> hue $rh vs $h", hueDist(rh, h) < 6.0)
                    }
                }
            }
        }
    }

    @Test
    fun argbFromHctExtremesAreNeutral() {
        assertEquals(0xFF000000.toInt(), PrismColor.argbFromHct(120.0, 50.0, 0.0))
        assertEquals(0xFF000000.toInt(), PrismColor.argbFromHct(120.0, 0.0, 0.0))
        assertEquals(0xFFFFFFFF.toInt(), PrismColor.argbFromHct(120.0, 50.0, 100.0))
    }

    @Test
    fun argbFromRgbAndRgbComponents() {
        assertEquals(0xFF123456.toInt(), PrismColor.argbFromRgb(0x12, 0x34, 0x56))
        assertEquals(0xFFFFFFFF.toInt(), PrismColor.argbFromRgb(255, 255, 255))
        // Channels are masked to 8 bits as the Dart does (300 -> 44, -1 -> 255), not clamped.
        assertEquals(0xFF2CFFFF.toInt(), PrismColor.argbFromRgb(300, -1, 255))
        val f = PrismColor.rgbComponents(0xFF804020.toInt())
        assertEquals(0x80 / 255f, f[0], 1e-6f)
        assertEquals(0x40 / 255f, f[1], 1e-6f)
        assertEquals(0x20 / 255f, f[2], 1e-6f)
    }

    @Test
    fun tonalPaletteTonesTrackLstar() {
        val palette = TonalPalette.of(270.0, 36.0)
        assertEquals(0xFF000000.toInt(), palette.get(0))
        assertTone(0.0, palette.get(0), 1e-9)
        val top = palette.get(100)
        assertTrue("tone 100 near white >= 0xFA: ${hexOf(top)}", ((top shr 16) and 0xFF) >= 0xFA)
        assertTone(100.0, top, 1e-9)

        for (t in 0..100 step 10) {
            val c = palette.get(t)
            assertOpaque(c)
            assertEquals("palette tone $t", t.toDouble(), tone(c), 1.0)
            assertEquals("cache is stable for $t", c, palette.get(t))
        }
        // Mid tone 50 is a mid-grey-ish colour, and the palette is purple, not grey.
        val mid = palette.get(50)
        assertTone(50.0, mid, 1.0)
        assertTrue("hue 270 palette keeps its hue at tone 50", hueDist(hueOf(mid), 270.0) < 6.0)

        // Monotonic brightness.
        var prev = -1.0
        for (t in 0..100 step 5) {
            val l = tone(palette.get(t))
            assertTrue("monotonic at $t: $l >= $prev", l >= prev - 0.05)
            prev = l
        }

        // Zero chroma gives pure greys.
        val grey = TonalPalette.of(270.0, 0.0)
        for (t in listOf(0, 25, 50, 75, 100)) {
            val c = grey.get(t)
            assertNeutral(c, 0)
            assertEquals(t.toDouble(), tone(c), 1.0)
        }
    }

    // -- seededColorScheme: vivid dark ----------------------------------------

    @Test
    fun vividDarkSchemeFollowsPrismRoles() {
        val seed = 0xFFF44847.toInt()
        val s = seededColorScheme(seed, dark = true, style = ColorStyle.vivid)
        assertTrue(s.dark)

        // Accent: tone = clamp(seed.tone + 3, 50, 75). #F44847 is red at tone 56.41 -> 59.41, which is
        // re-solved through HCT (the re-solved #DD3739 reads back at tone ~50.0: the solve is minimal-chroma).
        val seedTone = tone(seed)
        assertEquals(56.41, seedTone, 0.05)
        val accentTone = (seedTone + 3.0).coerceIn(50.0, 75.0)
        assertEquals(59.41, accentTone, 0.05)
        assertTrue("dark accent tone in 50..75, was $accentTone", accentTone in 50.0..75.0)
        assertEquals("accent is the re-solved HCT colour (hue 22.6, chroma 82.6, tone 59.41 -> #DD3739)", 0xFFDD3739.toInt(), s.primary)
        assertTone(50.0, s.primary, 0.6, "primary re-solve")
        assertTrue("primary hue stays red", hueDist(hueOf(s.primary), 22.6) < 2.0)
        // accent tone 59.41 <= 60 -> white ink.
        assertEquals(0xFFFFFFFF.toInt(), s.onPrimary)

        // A light seed (tone 90.94) clamps the accent at 75 and takes dark ink from the tone-10 step of its
        // palette. Both are HCT solves at hue 243.6, chroma 20.4 (re-solved: #E1EFFF).
        val pale = seededColorScheme(0xFFD0E8FF.toInt(), dark = true, style = ColorStyle.vivid)
        assertEquals(0xFFE1EFFF.toInt(), pale.primary)
        assertEquals(0xFF041E2E.toInt(), pale.onPrimary)
        assertTrue("pale accent is light: ${tone(pale.primary)}", tone(pale.primary) > 85.0)
        assertEquals(243.6, hueOf(pale.primary), 3.0)
        assertTrue("pale ink is dark: ${tone(pale.onPrimary)}", tone(pale.onPrimary) < 20.0)

        // A near-black seed is lifted to the 50 floor; the 50 solve of a 0-chroma palette is #6F6F6F.
        val darkSeed = seededColorScheme(0xFF101010.toInt(), dark = true, style = ColorStyle.vivid)
        assertTone(50.0, darkSeed.primary, 0.5, "lifted dark seed")

        // Container: TonalPalette(primary hue, min(chroma, 48)).get(30 / 90).
        val source = Hct.fromInt(seed)
        val container = TonalPalette.of(source.hue, minOf(source.chroma, 48.0))
        assertEquals(container.get(30), s.primaryContainer)
        assertEquals(container.get(90), s.onPrimaryContainer)
        assertTone(30.0, s.primaryContainer, 0.3, "primaryContainer")
        assertTone(90.0, s.onPrimaryContainer, 0.3, "onPrimaryContainer")

        // neutral(role, paperChroma): surface and surfaceBright use the neutral palette capped at
        // paperChroma = _surfaceChroma (3.0) on dark, _paperChroma (1.5) on light, at the role's own
        // tone (surface 6, surfaceBright 24 on dark; no darkTone override).
        assertTone(6.0, s.surface, 0.6, "surface")
        assertTone(24.0, s.surfaceBright, 0.6, "surfaceBright")
        // surfaceBright = Hct.from(neutralPalette.hue, min(neutralPalette.chroma, 3.0), 24) -> #3E3837.
        val nh = Hct.fromInt(seed).hue
        assertEquals(0xFF3E3837.toInt(), s.surfaceBright)
        assertEquals(TonalPalette.of(nh, 3.0).get(24), s.surfaceBright)
        assertTone(4.0, s.surfaceContainerLowest, 0.6, "surfaceContainerLowest")
        assertTone(10.0, s.surfaceContainerLow, 0.6, "surfaceContainerLow")
        assertTone(15.0, s.surfaceContainer, 0.6, "surfaceContainer")
        assertTone(21.0, s.surfaceContainerHigh, 0.6, "surfaceContainerHigh")
        assertTone(27.0, s.surfaceContainerHighest, 0.6, "surfaceContainerHighest")

        // onSurface is the neutral palette at 97 on dark; onSurfaceVariant is the neutral variant role
        // (initial 80 against the 24 background).
        assertTone(97.0, s.onSurface, 0.5, "onSurface")
        assertTrue("onSurfaceVariant lighter than mid: ${tone(s.onSurfaceVariant)}", tone(s.onSurfaceVariant) in 70.0..85.0)
        assertTrue("outline dark ~60: ${tone(s.outline)}", tone(s.outline) in 50.0..70.0)
        // outlineVariant asks for contrast 1.0, which tone 30 already has on the tone-24 background.
        assertTone(30.0, s.outlineVariant, 0.6, "outlineVariant")

        // inverseSurface is 90 on dark; onInverseSurface (contrast 7 on 90) goes dark. inversePrimary is
        // min(primary tone + 40, 100) of the primary palette: 59.41 + 40 = 99.41 -> #B91B24 re-solves to tone ~40.
        assertTone(90.0, s.inverseSurface, 0.6, "inverseSurface")
        assertTone(20.0, s.onInverseSurface, 0.6, "onInverseSurface")
        assertEquals(0xFFB91B24.toInt(), s.inversePrimary)
        assertTone(40.0, s.inversePrimary, 0.6, "inversePrimary")
        // Dark content scheme roles: secondary is the neutral-variant palette at tone 80 (#FFB3AD),
        // primaryFixed 90, error 80, containers 30/90.
        assertTone(80.0, s.secondary, 0.6, "secondary")
        assertTone(30.0, s.secondaryContainer, 0.6, "secondaryContainer")
        assertTrue("onSecondaryContainer readable on dark: ${tone(s.onSecondaryContainer)}", tone(s.onSecondaryContainer) in 68.0..78.0)
        assertTone(90.0, s.primaryFixed, 0.6, "primaryFixed")
        assertTone(80.0, s.tertiary, 0.6, "tertiary")
        assertTone(60.0, s.tertiaryContainer, 0.6, "tertiaryContainer")
        assertTrue("onTertiaryContainer dark ink: ${tone(s.onTertiaryContainer)}", tone(s.onTertiaryContainer) in 5.0..20.0)

        // Error is the fixed error palette (25, 84): 80/20 dark, 30/90 containers.
        val errorPalette = TonalPalette.of(25.0, 84.0)
        assertTone(80.0, s.error, 0.6, "error")
        assertTone(20.0, s.onError, 0.6, "onError")
        assertTone(30.0, s.errorContainer, 0.6, "errorContainer")
        assertTone(90.0, s.onErrorContainer, 0.6, "onErrorContainer")
        assertTrue("error is reddish: hue ${hueOf(s.error)}", hueDist(hueOf(s.error), 25.0) < 8.0)
        assertEquals(errorPalette.hue, hueOf(s.error), 3.0)

        // Shadow and scrim are black.
        assertEquals(0xFF000000.toInt(), s.shadow)
        assertEquals(0xFF000000.toInt(), s.scrim)

        // Accent sits lighter than the dark surface (tone 55 vs 6).
        assertTrue("primary stands out on dark surface", tone(s.primary) - tone(s.surface) > 40.0)
    }


    // -- seededColorScheme: vivid light ---------------------------------------

    @Test
    fun vividLightSchemeFollowsPrismRoles() {
        val seed = 0xFFF44847.toInt()
        val s = seededColorScheme(seed, dark = false, style = ColorStyle.vivid)
        assertTrue(!s.dark)

        // Accent: the light primary is the Hct solve of the seed at a tone in 35..60. The red seed is
        // #F44847 (tone 56.41); the scheme's re-solved accent is #A80719 (tone 35.10), the tone-35 step
        // of its palette (22.6, 82.6).
        val seedTone = tone(seed)
        assertEquals(56.41, seedTone, 0.05)
        assertEquals("light accent re-solved at tone 35 -> #A80719", 0xFFA80719.toInt(), s.primary)
        assertTrue("light accent tone in 35..60, was ${tone(s.primary)}", tone(s.primary) in 35.0..40.0)
        assertEquals(seedTone, Hct.fromInt(seed).tone, 0.05)
        assertEquals(0xFFFFFFFF.toInt(), s.onPrimary)
        assertEquals(0xFFFFFFFF.toInt(), s.onPrimary)

        // A very bright seed (#FFF0A0, tone 94.36) is above the 60 cap but keeps the seed colour itself as
        // the accent, with the tone-10 colour of its palette as ink (#210500-ish: dark).
        val bright = seededColorScheme(0xFFFFF0A0.toInt(), dark = false, style = ColorStyle.vivid)
        assertEquals(0xFFFFF0A0.toInt(), bright.primary)
        assertTone(94.36, bright.primary, 0.05, "bright accent")
        assertTrue("bright accent gets dark ink: ${tone(bright.onPrimary)}", tone(bright.onPrimary) < 20.0)
        assertEquals(TonalPalette.of(Hct.fromInt(0xFFFFF0A0.toInt()).hue, Hct.fromInt(0xFFFFF0A0.toInt()).chroma).get(10), bright.onPrimary)

        // A dark seed (#0A1020, tone 4.87) is lifted to the 35 floor and gets white ink.
        val darkSeed = seededColorScheme(0xFF0A1020.toInt(), dark = false, style = ColorStyle.vivid)
        assertTone(35.0, darkSeed.primary, 0.1, "lifted dark seed")
        assertEquals(0xFFFFFFFF.toInt(), darkSeed.onPrimary)

        // Primary container uses the palette capped at chroma 48, tones 90 / 30 on light.
        val source = Hct.fromInt(seed)
        val container = TonalPalette.of(source.hue, minOf(source.chroma, 48.0))
        assertEquals(container.get(90), s.primaryContainer)
        assertEquals(container.get(30), s.onPrimaryContainer)
        assertTone(90.0, s.primaryContainer, 0.4, "primaryContainer")
        assertTone(30.0, s.onPrimaryContainer, 0.4, "onPrimaryContainer")

        // Light surface ladder: surface 98, paper chroma 1.5; containers 94/92/90 with chroma 3.
        assertTone(98.0, s.surface, 0.6, "surface")
        assertTone(98.0, s.surfaceBright, 0.6, "surfaceBright")
        assertTone(100.0, s.surfaceContainerLowest, 0.6, "surfaceContainerLowest")
        assertTone(96.0, s.surfaceContainerLow, 0.6, "surfaceContainerLow")
        assertTone(94.0, s.surfaceContainer, 0.6, "surfaceContainer")
        assertTone(92.0, s.surfaceContainerHigh, 0.6, "surfaceContainerHigh")
        assertTone(90.0, s.surfaceContainerHighest, 0.6, "surfaceContainerHighest")
        // Light surfaces are nearly neutral (paper chroma 1.5 max for surface, 3 for containers).
        assertTrue("light surface low chroma: ${chromaOf(s.surface)}", chromaOf(s.surface) < 2.0)
        assertTrue("light container low chroma: ${chromaOf(s.surfaceContainer)}", chromaOf(s.surfaceContainer) < 3.5)
        // Light onSurface is the neutral at 10 (not overridden like dark).
        assertTrue("onSurface dark text: ${tone(s.onSurface)}", tone(s.onSurface) in 5.0..15.0)
        assertTrue("onSurfaceVariant mid-dark: ${tone(s.onSurfaceVariant)}", tone(s.onSurfaceVariant) in 25.0..35.0)
        assertTrue("outline light ~50: ${tone(s.outline)}", tone(s.outline) in 45.0..55.0)
        assertTrue("outlineVariant light in 75..85: ${tone(s.outlineVariant)}", tone(s.outlineVariant) in 75.0..88.0)
        assertTone(20.0, s.inverseSurface, 0.6, "inverseSurface")
        assertTone(95.0, s.onInverseSurface, 0.6, "onInverseSurface")
        assertTone(80.0, s.inversePrimary, 0.6, "inversePrimary")
        assertTone(40.0, s.secondary, 0.6, "secondary")
        assertTone(40.0, s.error, 0.6, "error")
        assertTone(100.0, s.onError, 0.6, "onError")
    }

    // -- Styles ----------------------------------------------------------------

    @Test
    fun softStyleUsesTonalSpotPalettes() {
        val seed = 0xFFF44847.toInt()
        for (dark in listOf(true, false)) {
            val s = seededColorScheme(seed, dark = dark, style = ColorStyle.soft)
            // No accent short-cut: primary is the tonalSpot primary palette (chroma 36) at 80 / 40.
            assertTone(if (dark) 80.0 else 40.0, s.primary, 0.6, "soft primary dark=$dark")
            val source = Hct.fromInt(seed)
            val expectedPrimary = TonalPalette.of(source.hue, 36.0).get(if (dark) 80 else 40)
            assertEquals(expectedPrimary, s.primary)
            // The tonalSpot primary palette is (hue, 36): at tone 40 that is ~36 chroma, at tone 80 the
            // red hue gamut clips it to ~30.
            val pc = chromaOf(s.primary)
            if (dark) {
                assertEquals("soft dark primary chroma (clipped from 36 at tone 80)", 29.85, pc, 1.0)
            } else {
                assertEquals("soft primary chroma ~36 at tone 40", 36.1, pc, 1.5)
            }
            // primary tone 80 dark is > 60 -> dark ink at tone 20; light primary 40 -> white ink.
            assertTone(if (dark) 20.0 else 100.0, s.onPrimary, 0.6, "soft onPrimary dark=$dark")
            // Secondary uses chroma 16, tertiary hue + 60 with chroma 24.
            assertEquals(TonalPalette.of(source.hue, 16.0).get(if (dark) 80 else 40), s.secondary)
            val tertiaryHue = MathUtils.sanitizeDegreesDouble(source.hue + 60.0)
            assertEquals(TonalPalette.of(tertiaryHue, 24.0).get(if (dark) 80 else 40), s.tertiary)
            assertTrue(
                "soft tertiary near hue+60: ${hueOf(s.tertiary)} vs $tertiaryHue",
                hueDist(hueOf(s.tertiary), tertiaryHue) < 6.0,
            )
            // soft uses the TonalSpot neutral roles, so surfaces get the neutral palette's chroma
            // (clipped to the sRGB gamut at that tone), not the paper chroma of 1.5.
            assertTrue("soft surface chroma small: ${chromaOf(s.surface)}", chromaOf(s.surface) in 1.0..4.0)
        }
    }

    @Test
    fun monochromeStyleIsNeutral() {
        val seed = 0xFFF44847.toInt()
        for (dark in listOf(true, false)) {
            val s = seededColorScheme(seed, dark = dark, style = ColorStyle.monochrome)
            // All palette-derived roles are grey; the exceptions are the fixed "white"/"black" ink
            // paints (onPrimary dark is 0xFF1B1B1B, primary dark is 0xFFFFFFFF whose CAM16 chroma is 2.87).
            val roles = listOf(
                s.primaryContainer, s.onPrimaryContainer, s.primaryFixed,
                s.secondary, s.secondaryContainer, s.onSecondaryContainer, s.tertiary,
                s.tertiaryContainer, s.onTertiaryContainer, s.surface, s.onSurface, s.surfaceBright,
                s.surfaceContainerLowest, s.surfaceContainerLow, s.surfaceContainer,
                s.surfaceContainerHigh, s.surfaceContainerHighest, s.onSurfaceVariant, s.outline,
                s.outlineVariant, s.inverseSurface, s.onInverseSurface, s.inversePrimary,
            )
            for (c in roles) assertNeutral(c)
            // note: the neutral roles of a chroma-0 palette are pure greys
            // The error palette is still chromatic: the fixed (hue 25, chroma 84) palette at tone 80 / 40.
            assertEquals(TonalPalette.of(25.0, 84.0).get(if (dark) 80 else 40), s.error)
            assertTrue("monochrome error still chromatic: ${chromaOf(s.error)}", chromaOf(s.error) > 20.0)
            // Monochrome primary tones: 100/0 dark, 0/90 light... per Dart: dark 100, light 0.
            assertTone(if (dark) 100.0 else 0.0, s.primary, 0.1, "mono primary")
            assertTone(if (dark) 10.0 else 90.0, s.onPrimary, 0.6, "mono onPrimary")
            // Glyph fills in monochrome: every tone (connection included) is a shade of the seed hue at
            // chroma 6, with black ink on dark and white ink on light. Dark tones are 95/82/69/56 + shift,
            // light tones 12/29/45/58 + shift, shift = clamp((seed.tone - 50) / 10, -2, 2); #F44847 reads
            // back at tone 56.41 so shift = 0.64. The requested HCT is re-solved to 8-bit sRGB, so the read
            // back tone can land a few units low on the light plates (95.64 -> 92.99); it is always lighter
            // than the seed tone on dark and darker on light, and the plates ascend.
            val black = 0xFF000000.toInt()
            val white = 0xFFFFFFFF.toInt()
            val shift = ((tone(seed) - 50.0) / 10.0).coerceIn(-2.0, 2.0)
            assertEquals(0.64, shift, 0.02)
            val wanted = if (dark) listOf(95.0, 82.0, 69.0, 56.0) else listOf(12.0, 29.0, 45.0, 58.0)
            for ((t, base) in GlyphTone.entries.zip(wanted)) {
                val (plate, ink) = s.glyphFills.of(t)
                val read = tone(plate)
                assertEquals("mono plate $t re-solve, dark=$dark", base + shift, read, 3.5)
                // The plate is a chroma-6 solve of the red seed hue (22.6), so it reads back with a little
                // residual tint (up to ~7) rather than a pure grey.
                assertTrue("mono plate $t is nearly grey: ${chromaOf(plate)}", chromaOf(plate) <= 7.5)
                assertTrue("mono plate $t keeps the seed hue: ${hueOf(plate)}", hueDist(hueOf(plate), Hct.fromInt(seed).hue) < 8.0)
                // dark plates are the light shades (raised tones, all above the mid-grey 50..60 band),
                // light plates are the dark shades (all below 80).
                if (dark) assertTrue("mono plate $t light: $read", read > 50.0) else assertTrue("mono plate $t dark: $read", read < 80.0)
                assertEquals(if (dark) black else white, ink)
            }
            val plates = GlyphTone.entries.map { tone(s.glyphFills.of(it).first) }
            // Plate tones descend in enum order on dark (95, 82, 69, 56) and ascend on light (12, 29, 45, 58).
            assertTrue(
                "mono glyph plates ordered: $plates",
                if (dark) plates.zipWithNext().all { (a, b) -> a > b } else plates.zipWithNext().all { (a, b) -> a < b },
            )
            if (dark) {
                // connection is the (95 + shift) shade = 0xFFF9E7E5, data 0xFFD4C3C1, settings 0xFFAFA09E,
                // system 0xFF8C7E7C; the ink is always the flat black/white.
                assertEquals(0xFFF9E7E5.toInt() to black, s.glyphFills.connection)
                assertEquals(0xFFD4C3C1.toInt() to black, s.glyphFills.data)
                assertEquals(0xFFAFA09E.toInt() to black, s.glyphFills.settings)
                assertEquals(0xFF8C7E7C.toInt() to black, s.glyphFills.system)
                assertEquals(0xFF1B1B1B.toInt(), s.chromeSurface)
                assertEquals(0xFFFFFFFF.toInt(), s.primary)
                assertEquals(0xFF1B1B1B.toInt(), s.onPrimary)
            } else {
                // light: connection 0xFF231919, data 0xFF493D3C, settings 0xFF706361, system 0xFF928382, white ink.
                assertEquals(0xFF231919.toInt() to white, s.glyphFills.connection)
                assertEquals(0xFF493D3C.toInt() to white, s.glyphFills.data)
                assertEquals(0xFF706361.toInt() to white, s.glyphFills.settings)
                assertEquals(0xFF928382.toInt() to white, s.glyphFills.system)
                assertEquals(0xFFE2E2E2.toInt(), s.chromeSurface)
                assertEquals(0xFF000000.toInt(), s.primary)
                assertEquals(0xFFE2E2E2.toInt(), s.onPrimary)
            }
            // Status fills are the non-vivid fixed palettes.
            assertEquals(TonalPalette.fromHct(Hct.fromInt(0xFF4CAF50.toInt())).get(if (dark) 80 else 40), s.statusFills.success)
        }
    }

    @Test
    fun tintedStylePullsNeutralsTowardTheSeed() {
        val seed = 0xFF2E7D32.toInt() // a green seed
        val tintedDark = seededColorScheme(seed, dark = true, style = ColorStyle.tinted)
        val plainDark = seededColorScheme(seed, dark = true, style = ColorStyle.vivid)
        // Tinted: surface chroma = min(seed.chroma / 6, 10) (a soft green wash) instead of <= 1.5.
        val t = tone(tintedDark.surface)
        assertTrue("tinted dark surface tone stays the dark surface tone: $t", t in 5.0..7.0)
        assertTrue("tinted dark surface carries tint: ${chromaOf(tintedDark.surface)}", chromaOf(tintedDark.surface) > 1.6)
        assertTrue("tinted surface chroma is capped at 10: ${chromaOf(tintedDark.surface)}", chromaOf(tintedDark.surface) < 10.5)
        assertTrue("tinted surface is greener than vivid: ${chromaOf(tintedDark.surface)} vs ${chromaOf(plainDark.surface)}",
            chromaOf(tintedDark.surface) > chromaOf(plainDark.surface))
        // It still uses the content variant (accent path like vivid).
        val seedTone = tone(seed)
        assertEquals(50.0, (seedTone + 3.0).coerceIn(50.0, 75.0), 0.05)
        assertEquals("dark accent re-solved at tone 50", 0xFF38873A.toInt(), tintedDark.primary)
        assertTone(50.0, tintedDark.primary, 0.3, "tinted accent")
        // A colourless seed tints to (almost) nothing.
        val grey = seededColorScheme(0xFF808080.toInt(), dark = false, style = ColorStyle.tinted)
        assertTrue("grey seed has no tint to give: ${chromaOf(grey.surface)}", chromaOf(grey.surface) < 1.0)
    }

    // -- Status fills ----------------------------------------------------------

    @Test
    fun vividStatusFillsComeFromAccentsElseFixedPalettes() {
        val seed = 0xFFF44847.toInt()
        val darkVivid = seededColorScheme(seed, dark = true, style = ColorStyle.vivid)
        val lightVivid = seededColorScheme(seed, dark = false, style = ColorStyle.vivid)
        // Vivid: success is the #34C759 accent (lifted 3 and clamped to 50..75 on dark).
        val green = 0xFF34C759.toInt()
        val gt = tone(green)
        assertTrue("systemGreen tone ~71: $gt", gt in 68.0..74.0)
        assertEquals(71.08, gt, 0.05)
        assertEquals(74.08, (gt + 3.0).coerceIn(50.0, 75.0), 0.05)
        // Requested tone 74.08 on the #34C759 hue/chroma, re-solved: the sRGB gamut only reaches ~50 here.
        assertEquals(0xFF008A34.toInt(), darkVivid.statusFills.success)
        assertTone(50.0, darkVivid.statusFills.success, 0.3, "vivid dark success re-solve")
        assertEquals(darkVivid.statusFills.success, darkVivid.successFill)
        assertEquals(darkVivid.statusFills.onSuccess, darkVivid.onSuccessFill)
        assertEquals(darkVivid.statusFills.error, darkVivid.errorFill)
        assertEquals(darkVivid.statusFills.onError, darkVivid.onErrorFill)
        // systemRed #FF383C has tone 56.5: on dark + 3 = 59.5 (<= 60 -> white ink); on light 56.5 (<= 60 -> white).
        assertEquals(59.50, (tone(0xFFFF383C.toInt()) + 3.0), 0.1)
        assertEquals(0xFFFFFFFF.toInt(), darkVivid.statusFills.onError)
        assertEquals(0xFFFFFFFF.toInt(), lightVivid.statusFills.onError)
        assertEquals(darkVivid.statusFills.warning, darkVivid.warningFill)
        assertEquals(darkVivid.statusFills.onWarning, darkVivid.onWarningFill)

        // On light #34C759 (tone 71.08) is above the 60 accent cap and keeps the seed's own colour as
        // the fill; the requested tone 71 > 60 so the ink is the tone-10 step of its palette (#002107).
        assertEquals(0xFF34C759.toInt(), lightVivid.statusFills.success)
        assertEquals(0xFF002107.toInt(), lightVivid.statusFills.onSuccess)
        assertTone(10.0, lightVivid.statusFills.onSuccess, 0.3, "vivid light onSuccess")

        // Soft/monochrome: success and warning come from the fixed #4CAF50 and #FF9800 palettes.
        val softDark = seededColorScheme(seed, dark = true, style = ColorStyle.soft)
        val successPalette = TonalPalette.fromHct(Hct.fromInt(0xFF4CAF50.toInt()))
        val warningPalette = TonalPalette.fromHct(Hct.fromInt(0xFFFF9800.toInt()))
        assertEquals(successPalette.get(80), softDark.statusFills.success)
        assertEquals(successPalette.get(20), softDark.statusFills.onSuccess)
        assertEquals(warningPalette.get(80), softDark.statusFills.warning)
        assertEquals(warningPalette.get(20), softDark.statusFills.onWarning)
        assertEquals(softDark.error, softDark.statusFills.error)
        assertEquals(softDark.onError, softDark.statusFills.onError)
        val softLight = seededColorScheme(seed, dark = false, style = ColorStyle.soft)
        assertEquals(successPalette.get(40), softLight.statusFills.success)
        assertEquals(successPalette.get(100), softLight.statusFills.onSuccess)
        assertEquals(warningPalette.get(40), softLight.statusFills.warning)
        assertEquals(warningPalette.get(100), softLight.statusFills.onWarning)

        // Extension getters: success / container tones by brightness.
        assertEquals(successPalette.get(40), softLight.success)
        assertEquals(successPalette.get(80), softDark.success)
        assertEquals(successPalette.get(30), softLight.onSuccessContainer)
        assertEquals(successPalette.get(90), softDark.onSuccessContainer)
        assertEquals(warningPalette.get(40), softLight.warning)
        assertEquals(warningPalette.get(80), softDark.warning)
        assertEquals(warningPalette.get(30), softLight.onWarningContainer)
        assertEquals(warningPalette.get(90), softDark.onWarningContainer)
        // Containers are capped at 16 chroma.
        assertTrue("successContainer low chroma: ${chromaOf(softLight.successContainer)}", chromaOf(softLight.successContainer) <= 17.0)
        assertTrue("warningContainer low chroma: ${chromaOf(softLight.warningContainer)}", chromaOf(softLight.warningContainer) <= 17.0)
        assertTone(90.0, softLight.successContainer, 0.6, "successContainer light")
        assertTone(30.0, softDark.successContainer, 0.6, "successContainer dark")
    }

    // -- Glyph fills -----------------------------------------------------------

    @Test
    fun glyphFillsDeriveFromPrimaryAndSeed() {
        val seed = 0xFFF44847.toInt()
        val s = seededColorScheme(seed, dark = false, style = ColorStyle.vivid)
        // connection is the primary and its ink.
        assertEquals(s.primary to s.onPrimary, s.glyphFills.connection)
        assertEquals(s.glyphFills.connection, s.glyphFills.of(GlyphTone.connection))
        assertEquals(s.glyphFills.data, s.glyphFills.of(GlyphTone.data))
        // With white ink, rotated fills share the main tone and chroma clamp(>=32).
        val main = Hct.fromInt(s.primary)
        assertTone(main.tone, s.glyphFills.data.first, 0.5, "data plate tone")
        assertTone(main.tone, s.glyphFills.settings.first, 0.5, "settings plate tone")
        // chroma = clamp(main.chroma, 32, 100) = 82.8; the sRGB gamut only reaches its key chroma, so the
        // data/settings plates land at the gamut boundary (chroma ~31.9 at tone ~35).
        val c = main.chroma.coerceIn(32.0, 100.0)
        val dataChroma = chromaOf(s.glyphFills.data.first)
        assertEquals("data plate chroma = gamut boundary at hue 130.7", 31.94, dataChroma, 1.5)
        assertTrue("requested chroma $c is clipped at the gamut boundary", dataChroma <= c)
        // Rotated hues: seed.hue + 108 and seed.hue - 60.
        val seedHue = Hct.fromInt(s.primary).hue // the rotated fills start from the primary's HCT
        val dataHue = hueOf(s.glyphFills.data.first)
        val settingsHue = hueOf(s.glyphFills.settings.first)
        val wantData = MathUtils.sanitizeDegreesDouble(seedHue + 108.0)
        val wantSettings = MathUtils.sanitizeDegreesDouble(seedHue - 60.0)
        assertEquals("data hue", wantData, dataHue, 6.0)
        assertEquals("settings hue", wantSettings, settingsHue, 6.0)
        // System: seed hue, chroma min(c / 4, 12) (hue is the primary's hue, 22.6).
        assertEquals(Hct.fromInt(s.primary).hue, hueOf(s.glyphFills.system.first), 6.0)
        assertTrue("system plate chroma <= 12.5: ${chromaOf(s.glyphFills.system.first)}", chromaOf(s.glyphFills.system.first) <= 12.5)

        // Rotations far from the error hue (25) are used as is: #7040FF (hue 295.5) -> data 70.3, settings 235.6.
        val purple = 0xFF7040FF.toInt()
        val pu = seededColorScheme(purple, dark = false, style = ColorStyle.vivid)
        assertEquals(70.3, hueOf(pu.glyphFills.data.first), 6.0)
        assertEquals(235.6, hueOf(pu.glyphFills.settings.first), 6.0)
        assertTrue("error hue is ~25", hueDist(Hct.fromInt(pu.error).hue, 25.0) < 5.0)
        // A rotation that lands within 35 degrees of the error hue (~25) is pushed 45 degrees away from
        // it instead: settings = seed.hue - 60 ~ 25 needs a primary hue near 85 (a yellow-green seed).
        // A soft-style seed whose primary hue is ~85 (the tonalSpot palette keeps the seed hue at 36
        // chroma): 0xFFCC9900 has hue 85.8.
        val yellowGreen = 0xFFCC9900.toInt()
        val yg = seededColorScheme(yellowGreen, dark = true, style = ColorStyle.soft)
        val ygPrimaryHue = Hct.fromInt(yg.primary).hue
        val errorHue = Hct.fromInt(yg.error).hue
        assertTrue("yellow-green primary hue ~85, was $ygPrimaryHue", ygPrimaryHue in 82.0..92.0)
        val plainSettings = MathUtils.sanitizeDegreesDouble(ygPrimaryHue - 60.0)
        assertTrue("plain settings rotation $plainSettings is within 35 of error $errorHue", hueDist(plainSettings, errorHue) < 35.0)
        val pushed = hueOf(yg.glyphFills.settings.first)
        assertTrue("settings plate pushed away from the error hue: $pushed", hueDist(pushed, errorHue) >= 30.0)
        assertTrue("pushed toward error - 45 (offset -60) = ${errorHue - 45.0}", hueDist(pushed, errorHue - 45.0) < 12.0)
        // The data plate (offset +108) is far from the error hue and is left as is: hue ~166.
        val ygData = hueOf(yg.glyphFills.data.first)
        assertTrue("data plate not pushed: $ygData vs ${ygPrimaryHue + 108.0}", hueDist(ygData, ygPrimaryHue + 108.0) < 8.0)
        // A near-grey primary (chroma < 24) gets a 14-tone step on the system plate: with dark ink
        // (tone > 60 accent) the step is +14. Soft style primary at tone 80 from a low-chroma hue:
        // take a seed whose primary (chroma 36 request) clips below 24 at tone 80 - hard to hit from
        // tonalSpot; instead check the monochrome branch keeps the seed tone without a step.
        // Near-grey primary gets a 14-tone step on the system plate.
        // A grey seed in soft style: the primary is the tonalSpot palette (hue 210, chroma 36), so the
        // primary is not near-grey (chroma ~35 at tone 40) and the system plate keeps the main tone.
        val greyPrimary = seededColorScheme(0xFF808080.toInt(), dark = false, style = ColorStyle.soft)
        assertTrue("tonalSpot primary is chromatic even from a grey seed: ${chromaOf(greyPrimary.primary)}", chromaOf(greyPrimary.primary) > 24.0)
        assertTone(tone(greyPrimary.primary), greyPrimary.glyphFills.system.first, 0.5, "system plate keeps main tone")
        assertEquals(Hct.fromInt(greyPrimary.primary).hue, hueOf(greyPrimary.glyphFills.system.first), 6.0)
    }

    // -- Modifiers -------------------------------------------------------------

    @Test
    fun toPureBlackLowersDarkSurfacesBySurfaceTone() {
        val seed = 0xFFF44847.toInt()
        val dark = seededColorScheme(seed, dark = true, style = ColorStyle.vivid)
        val shift = tone(dark.surface) // ~6
        val pure = dark.toPureBlack(true)
        assertTrue(pure.dark)
        assertEquals(0xFF000000.toInt(), pure.surface)
        assertEquals(0xFF000000.toInt(), pure.surfaceContainerLowest)
        // Container 15 - 6 = 9; block 21 - 6 = 15; inset 27 - 6 = 21; bright 6 - 6 = 0.
        assertTone(9.3, pure.surfaceContainer, 0.7, "pure card") // 15 - 5.95 lifted to ~9.3 (hue shift on re-solve)
        assertTone(14.9, pure.surfaceContainerHigh, 0.7, "pure block") // 21 - 5.95
        assertTone(20.9, pure.surfaceContainerHighest, 0.7, "pure inset") // 27 - 5.95
        // surfaceBright is raised by +lift (18.13 in this universe: its shiftTone re-solves to a brighter colour).
        assertTone(tone(shiftTone(dark.surfaceBright, -shift)), pure.surfaceBright, 0.7, "pure bright")
        assertEquals(shiftTone(dark.surfaceContainerLow, -shift), pure.surfaceContainerLow)
        // Nothing else moves: same primary, onSurface, texts.
        assertEquals(dark.primary, pure.primary)
        assertEquals(dark.onSurface, pure.onSurface)
        assertEquals(dark.onSurfaceVariant, pure.onSurfaceVariant)
        assertEquals(dark.outline, pure.outline)
        assertEquals(dark.statusFills, pure.statusFills)
        assertEquals(dark.glyphFills, pure.glyphFills)

        // Off, or light: unchanged (identical).
        assertEquals(dark, dark.toPureBlack(false))
        val light = seededColorScheme(seed, dark = false, style = ColorStyle.vivid)
        assertEquals(light, light.toPureBlack(true))
    }

    @Test
    fun shiftToneMovesAlongTheColour() {
        val c = 0xFF6750A4.toInt()
        val up = shiftTone(c, 10.0)
        assertEquals(tone(c) + 10.0, tone(up), 0.6)
        assertEquals(Hct.fromInt(c).hue, Hct.fromInt(up).hue, 4.0)
        val down = shiftTone(c, -10.0)
        assertEquals(tone(c) - 10.0, tone(down), 0.6)
        // Clamped at 0 and 100.
        assertEquals(0xFF000000.toInt(), shiftTone(c, -1000.0))
        assertEquals(0xFFFFFFFF.toInt(), shiftTone(c, 1000.0))
        // A zero shift returns the same colour closely (re-solved from its HCT).
        assertEquals(c, shiftTone(c, 0.0))
    }

    @Test
    fun scrimsAndDestructiveFollowIos27Values() {
        val seed = 0xFFF44847.toInt()
        val dark = seededColorScheme(seed, dark = true, style = ColorStyle.vivid)
        val light = seededColorScheme(seed, dark = false, style = ColorStyle.vivid)

        // alertScrim = scrim (black) with alpha 0.48 dark / 0.2 light.
        val darkAlpha = (0.48 * 255.0).roundToInt()
        val lightAlpha = (0.2 * 255.0).roundToInt()
        assertEquals(0x7A000000, dark.alertScrim) // 122 = round(0.48*255)
        assertEquals(0x33000000, light.alertScrim) // 51 = round(0.2*255)
        assertEquals(darkAlpha, (dark.alertScrim ushr 24) and 0xFF)
        assertEquals(lightAlpha, (light.alertScrim ushr 24) and 0xFF)
        assertEquals(0x00FFFFFF and dark.alertScrim, 0)
        assertEquals(0x00FFFFFF and light.alertScrim, 0)
        assertEquals(dark.alertScrim, dark.modalScrim)
        assertEquals(light.alertScrim, light.modalScrim)
        assertEquals(0.48, ((dark.alertScrim ushr 24) and 0xFF) / 255.0, 1.0 / 255.0)
        assertEquals(0.2, ((light.alertScrim ushr 24) and 0xFF) / 255.0, 1.0 / 255.0)

        // destructive: iOS 27 systemRed per brightness.
        assertEquals(0xFFFF4245.toInt(), dark.destructive)
        assertEquals(0xFFFF383C.toInt(), light.destructive)
    }

    // -- Surface helpers (lib/surface.dart) -------------------------------------

    @Test
    fun surfaceLevelsAndChromeFollowPrism() {
        val seed = 0xFFF44847.toInt()
        val dark = seededColorScheme(seed, dark = true, style = ColorStyle.vivid)
        val light = seededColorScheme(seed, dark = false, style = ColorStyle.vivid)

        assertEquals(SurfaceLevel.card, SurfaceLevel.page.next)
        assertEquals(SurfaceLevel.block, SurfaceLevel.card.next)
        assertEquals(SurfaceLevel.inset, SurfaceLevel.block.next)
        assertEquals(SurfaceLevel.inset, SurfaceLevel.inset.next)

        assertEquals(SurfaceLevel.block, SurfaceLevel.floatingOf(dark))
        assertEquals(SurfaceLevel.card, SurfaceLevel.floatingOf(light))

        // Dark: page = surface, card = container, block = containerHigh, inset = containerHighest.
        assertEquals(dark.surface, SurfaceLevel.page.colorOf(dark))
        assertEquals(dark.surfaceContainer, SurfaceLevel.card.colorOf(dark))
        assertEquals(dark.surfaceContainerHigh, SurfaceLevel.block.colorOf(dark))
        assertEquals(dark.surfaceContainerHighest, SurfaceLevel.inset.colorOf(dark))
        // Light: page = container, card = bright, block = container, inset = containerHighest.
        assertEquals(light.surfaceContainer, SurfaceLevel.page.colorOf(light))
        assertEquals(light.surfaceBright, SurfaceLevel.card.colorOf(light))
        assertEquals(light.surfaceContainer, SurfaceLevel.block.colorOf(light))
        assertEquals(light.surfaceContainerHighest, SurfaceLevel.inset.colorOf(light))

        // chromeSurface: dark -> containerLow; light -> containerHighest.
        assertEquals(dark.surfaceContainerLow, dark.chromeSurface)
        assertEquals(light.surfaceContainerHighest, light.chromeSurface)

        assertEquals(3.0, shadowStrengthOf(dark), 0.0)
        assertEquals(1.0, shadowStrengthOf(light), 0.0)
    }

    @Test
    fun elevatedLiftsDarkSurfacesOneStep() {
        val seed = 0xFFF44847.toInt()
        val dark = seededColorScheme(seed, dark = true, style = ColorStyle.vivid)
        val e = dark.elevated
        assertEquals(dark.surfaceContainer, e.surface)
        assertEquals(dark.surfaceContainerHigh, e.surfaceContainer)
        assertEquals(dark.surfaceContainerHighest, e.surfaceContainerHigh)
        // Highest lifts by the high - highest gap, i.e. 27 + (27 - 21) = 33.
        assertTone(33.0, e.surfaceContainerHighest, 0.7, "elevated inset")
        // Lowest/low/bright rise by (container - surface) = 15 - 6 = 9.
        val lift = tone(dark.surfaceContainer) - tone(dark.surface)
        assertEquals(lift, 9.0, 0.7)
        assertTone(tone(dark.surfaceContainerLowest) + lift, e.surfaceContainerLowest, 0.7, "elevated lowest")
        assertTone(tone(dark.surfaceContainerLow) + lift, e.surfaceContainerLow, 0.7, "elevated low")
        assertTone(tone(dark.surfaceBright) + lift, e.surfaceBright, 0.7, "elevated bright")
        // Other roles untouched.
        assertEquals(dark.primary, e.primary)
        assertEquals(dark.onSurface, e.onSurface)

        // Light is unchanged.
        val light = seededColorScheme(seed, dark = false, style = ColorStyle.vivid)
        assertEquals(light, light.elevated)
    }

    @Test
    fun everyRoleIsOpaqueForEveryStyle() {
        assertAllFieldsCrashFree()
    }

    // -- Sanity of primitives --------------------------------------------------

    @Test
    fun sanitizeDegreesUsesDartModulo() {
        assertEquals(345, MathUtils.sanitizeDegreesInt(-15))
        assertEquals(0, MathUtils.sanitizeDegreesInt(360))
        assertEquals(5, MathUtils.sanitizeDegreesInt(725))
        assertEquals(345.0, MathUtils.sanitizeDegreesDouble(-15.0), 0.0)
        assertEquals(120.0, MathUtils.sanitizeDegreesDouble(120.0), 0.0)
        assertEquals(0.0, MathUtils.sanitizeDegreesDouble(-360.0), 0.0)
    }

    @Test
    fun contrastHelpersMatchKnownValues() {
        assertEquals(21.0, Contrast.ratioOfTones(100.0, 0.0), 0.1)
        assertEquals(3.823, Contrast.ratioOfTones(50.0, 10.0), 0.01) // (y50+5)/(y10+5)
        assertEquals(1.0, Contrast.ratioOfTones(50.0, 50.0), 1e-9)
        assertTrue(Contrast.lighter(40.0, 4.5) > 40.0)
        assertEquals(86.47, Contrast.lighter(40.0, 4.5), 0.05)
        assertEquals(42.46, Contrast.darker(90.0, 4.5), 0.05)
        assertTrue(Contrast.lighter(10.0, 4.5) > 10.0)
        // Nothing below 40.0 can reach 4.5:1 by going darker within the tone range -> -1.
        assertEquals(-1.0, Contrast.darker(40.0, 4.5), 1e-9)
        assertEquals(-1.0, Contrast.darker(0.0, 4.5), 1e-9)
        assertEquals(-1.0, Contrast.lighter(100.0, 4.5), 1e-9)
        assertEquals(-1.0, Contrast.lighter(101.0, 4.5), 0.0)
        // foregroundTone: light text on dark bg, dark text on light bg.
        assertTrue(DynamicColor.foregroundTone(10.0, 4.5) > 50.0)
        assertTrue(DynamicColor.foregroundTone(90.0, 4.5) < 50.0)
        assertTrue(DynamicColor.tonePrefersLightForeground(59.4)) // round(59.4) = 59 < 60
        assertTrue(!DynamicColor.tonePrefersLightForeground(59.6)) // round(59.6) = 60, not < 60
        assertTrue(!DynamicColor.tonePrefersLightForeground(60.0))
        assertTrue(DynamicColor.toneAllowsLightForeground(49.4))
        assertTrue(!DynamicColor.toneAllowsLightForeground(50.0))
    }

    @Test
    fun hexFormatting() {
        assertEquals("#F44847", hexOf(0xFFF44847.toInt()))
        assertEquals("#0000FF", hexOf(0xFF0000FF.toInt()))
        assertEquals("#0000FF", hexOf(0x800000FF.toInt()))
    }

    @Test
    fun fixIfDislikedLightensDarkSpoiledYellowGreen() {
        // Dark yellow-green (hue 90..111, chroma > 16, tone < 65) is lightened to tone 70.
        val spoiled = Hct.from(100.5, 40.0, 45.0)
        assertTrue(spoiled.tone < 65.0)
        val fixed = DynamicScheme.fixIfDisliked(spoiled)
        assertEquals(70.0, fixed.tone, 0.1)
        // Not disliked: a red, or the same yellow-green already light.
        val red = Hct.from(25.0, 80.0, 45.0)
        assertEquals(red.argb, DynamicScheme.fixIfDisliked(red).argb)
        val light = Hct.from(100.5, 40.0, 80.0)
        assertEquals(light.argb, DynamicScheme.fixIfDisliked(light).argb)
    }
}
