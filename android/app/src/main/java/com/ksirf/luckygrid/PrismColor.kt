// prism_ui colour system for Android: a port of chen08209/prism_ui's
// `lib/theme.dart`, `lib/color_style.dart` and `lib/hct/*` (GPL-3.0;
// https://github.com/chen08209/prism_ui). HCT solver transcribed from the
// Material color-utilities (Apache-2.0); kept numerically identical to the
// Dart original and to the desktop `src/hct.rs` / `src/prism.rs`.
package com.ksirf.luckygrid

import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.ceil
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.round
import kotlin.math.sin
import kotlin.math.sqrt

/*
 * Faithful pure-Kotlin port of the prism_ui colour engine (Flutter/Dart),
 * https://github.com/chen08209/prism_ui, the `hct/` directory, `color.dart`
 * and `surface.dart`.
 *
 * The HCT / CAM16 core (ColorUtils, MathUtils, ViewingConditions, hct.dart,
 * hct_solver.dart, tonal_palette.dart, dynamic_scheme.dart, dynamic_color.dart,
 * material_dynamic_colors.dart) is derived from Google's Material Color
 * Utilities, Copyright 2021 Google LLC, Apache License 2.0.
 *
 * No Android or Flutter imports: everything is plain `Double` / `Int` math
 * that mirrors the Dart source constant-for-constant and in the same order.
 * Colours are opaque ARGB ints (0xFFRRGGBB) unless stated otherwise.
 */

// ===========================================================================
// ColorUtils + MathUtils (hct/color_math.dart)
// ===========================================================================

/** Port of prism_ui's `ColorUtils` (sRGB <-> XYZ <-> L*). */
internal object ColorUtils {
    private val SRGB_TO_XYZ = arrayOf(
        doubleArrayOf(0.41233895, 0.35762064, 0.18051042),
        doubleArrayOf(0.2126, 0.7152, 0.0722),
        doubleArrayOf(0.01932141, 0.11916382, 0.95034478),
    )

    private val WHITE_POINT_D65 = doubleArrayOf(95.047, 100.0, 108.883)

    fun whitePointD65(): DoubleArray = WHITE_POINT_D65.copyOf()

    fun argbFromRgb(red: Int, green: Int, blue: Int): Int =
        (255 shl 24) or ((red and 255) shl 16) or ((green and 255) shl 8) or (blue and 255)

    fun argbFromLinrgb(linrgb: DoubleArray): Int {
        val r = delinearized(linrgb[0])
        val g = delinearized(linrgb[1])
        val b = delinearized(linrgb[2])
        return argbFromRgb(r, g, b)
    }

    fun redFromArgb(argb: Int): Int = (argb shr 16) and 255

    fun greenFromArgb(argb: Int): Int = (argb shr 8) and 255

    fun blueFromArgb(argb: Int): Int = argb and 255

    fun xyzFromArgb(argb: Int): DoubleArray {
        val r = linearized(redFromArgb(argb))
        val g = linearized(greenFromArgb(argb))
        val b = linearized(blueFromArgb(argb))
        return MathUtils.matrixMultiply(doubleArrayOf(r, g, b), SRGB_TO_XYZ)
    }

    fun labFromArgb(argb: Int): DoubleArray {
        val linearR = linearized(redFromArgb(argb))
        val linearG = linearized(greenFromArgb(argb))
        val linearB = linearized(blueFromArgb(argb))
        val m = SRGB_TO_XYZ
        val x = m[0][0] * linearR + m[0][1] * linearG + m[0][2] * linearB
        val y = m[1][0] * linearR + m[1][1] * linearG + m[1][2] * linearB
        val z = m[2][0] * linearR + m[2][1] * linearG + m[2][2] * linearB
        val wp = WHITE_POINT_D65
        val xNormalized = x / wp[0]
        val yNormalized = y / wp[1]
        val zNormalized = z / wp[2]
        val fx = labF(xNormalized)
        val fy = labF(yNormalized)
        val fz = labF(zNormalized)
        val l = 116.0 * fy - 16.0
        val a = 500.0 * (fx - fy)
        val b = 200.0 * (fy - fz)
        return doubleArrayOf(l, a, b)
    }

    fun argbFromLstar(lstar: Double): Int {
        val y = yFromLstar(lstar)
        val component = delinearized(y)
        return argbFromRgb(component, component, component)
    }

    fun lstarFromArgb(argb: Int): Double {
        val y = xyzFromArgb(argb)[1]
        return 116.0 * labF(y / 100.0) - 16.0
    }

    fun yFromLstar(lstar: Double): Double = 100.0 * labInvf((lstar + 16.0) / 116.0)

    fun lstarFromY(y: Double): Double = labF(y / 100.0) * 116.0 - 16.0

    fun linearized(rgbComponent: Int): Double {
        val normalized = rgbComponent / 255.0
        return if (normalized <= 0.040449936) {
            normalized / 12.92 * 100.0
        } else {
            ((normalized + 0.055) / 1.055).pow(2.4) * 100.0
        }
    }

    fun delinearized(rgbComponent: Double): Int {
        val normalized = rgbComponent / 100.0
        val delinearized = if (normalized <= 0.0031308) {
            normalized * 12.92
        } else {
            1.055 * normalized.pow(1.0 / 2.4) - 0.055
        }
        // Dart `.round()` rounds half away from zero, as kotlin.math.round does.
        return MathUtils.clampInt(0, 255, round(delinearized * 255.0).toInt())
    }

    private fun labF(t: Double): Double {
        val e = 216.0 / 24389.0
        val kappa = 24389.0 / 27.0
        return if (t > e) t.pow(1.0 / 3.0) else (kappa * t + 16.0) / 116.0
    }

    private fun labInvf(ft: Double): Double {
        val e = 216.0 / 24389.0
        val kappa = 24389.0 / 27.0
        val ft3 = ft * ft * ft
        return if (ft3 > e) ft3 else (116.0 * ft - 16.0) / kappa
    }
}

/** Port of prism_ui's `MathUtils`. */
internal object MathUtils {
    fun signum(num: Double): Int = when {
        num < 0.0 -> -1
        num == 0.0 -> 0
        else -> 1
    }

    fun lerp(start: Double, stop: Double, amount: Double): Double =
        (1.0 - amount) * start + amount * stop

    fun clampInt(min: Int, max: Int, input: Int): Int = when {
        input < min -> min
        input > max -> max
        else -> input
    }

    // Dart signature: clampDouble(min, max, input).
    fun clampDouble(min: Double, max: Double, input: Double): Double = when {
        input < min -> min
        input > max -> max
        else -> input
    }

    /** Dart `%`: the result takes the sign of the divisor, so `0..359` here. */
    fun sanitizeDegreesInt(degreesIn: Int): Int {
        var degrees = degreesIn % 360
        if (degrees < 0) {
            degrees += 360
        }
        return degrees
    }

    /** Dart `%`: the result takes the sign of the divisor, so `[0, 360)` here. */
    fun sanitizeDegreesDouble(degreesIn: Double): Double {
        var degrees = degreesIn % 360.0
        if (degrees < 0.0) {
            degrees += 360.0
        }
        return degrees
    }

    fun matrixMultiply(row: DoubleArray, matrix: Array<DoubleArray>): DoubleArray {
        val a = row[0] * matrix[0][0] + row[1] * matrix[0][1] + row[2] * matrix[0][2]
        val b = row[0] * matrix[1][0] + row[1] * matrix[1][1] + row[2] * matrix[1][2]
        val c = row[0] * matrix[2][0] + row[1] * matrix[2][1] + row[2] * matrix[2][2]
        return doubleArrayOf(a, b, c)
    }
}

/** Port of prism_ui's `ViewingConditions.sRgb`. */
internal class ViewingConditions private constructor(
    val backgroundYTowhitePointY: Double,
    val aw: Double,
    val nbb: Double,
    val ncb: Double,
    val c: Double,
    val nC: Double,
    val rgbD: DoubleArray,
    val fl: Double,
    val fLRoot: Double,
    val z: Double,
) {
    companion object {
        /** Lazily built once, like the Dart `static final sRgb`. */
        val sRgb: ViewingConditions by lazy { make() }

        private fun make(): ViewingConditions {
            val whitePoint = ColorUtils.whitePointD65()
            val adaptingLuminance = 200.0 / Math.PI * ColorUtils.yFromLstar(50.0) / 100.0
            val backgroundLstar = 50.0
            val surround = 2.0
            val xyz = whitePoint
            val rW = xyz[0] * 0.401288 + xyz[1] * 0.650173 + xyz[2] * -0.051461
            val gW = xyz[0] * -0.250268 + xyz[1] * 1.204414 + xyz[2] * 0.045854
            val bW = xyz[0] * -0.002079 + xyz[1] * 0.048952 + xyz[2] * 0.953127

            val f = 0.8 + (surround / 10.0)
            val c = if (f >= 0.9) {
                MathUtils.lerp(0.59, 0.69, (f - 0.9) * 10.0)
            } else {
                MathUtils.lerp(0.525, 0.59, (f - 0.8) * 10.0)
            }
            var d = f * (1.0 - ((1.0 / 3.6) * exp((-adaptingLuminance - 42.0) / 92.0)))
            d = if (d > 1.0) 1.0 else if (d < 0.0) 0.0 else d
            val nc = f

            val rgbD = doubleArrayOf(
                d * (100.0 / rW) + 1.0 - d,
                d * (100.0 / gW) + 1.0 - d,
                d * (100.0 / bW) + 1.0 - d,
            )

            val k = 1.0 / (5.0 * adaptingLuminance + 1.0)
            val k4 = k * k * k * k
            val k4F = 1.0 - k4

            val fl = (k4 * adaptingLuminance) +
                (0.1 * k4F * k4F * (5.0 * adaptingLuminance).pow(1.0 / 3.0))
            val n = ColorUtils.yFromLstar(backgroundLstar) / whitePoint[1]

            val z = 1.48 + sqrt(n)

            val nbb = 0.725 / n.pow(0.2)
            val ncb = nbb

            val rgbAFactors = doubleArrayOf(
                (fl * rgbD[0] * rW / 100.0).pow(0.42),
                (fl * rgbD[1] * gW / 100.0).pow(0.42),
                (fl * rgbD[2] * bW / 100.0).pow(0.42),
            )

            val rgbA = doubleArrayOf(
                (400.0 * rgbAFactors[0]) / (rgbAFactors[0] + 27.13),
                (400.0 * rgbAFactors[1]) / (rgbAFactors[1] + 27.13),
                (400.0 * rgbAFactors[2]) / (rgbAFactors[2] + 27.13),
            )

            val aw = (40.0 * rgbA[0] + 20.0 * rgbA[1] + rgbA[2]) / 20.0 * nbb

            return ViewingConditions(
                backgroundYTowhitePointY = n,
                aw = aw,
                nbb = nbb,
                ncb = ncb,
                c = c,
                nC = nc,
                rgbD = rgbD,
                fl = fl,
                fLRoot = fl.pow(0.25),
                z = z,
            )
        }
    }
}

// ===========================================================================
// Hct (hct/hct.dart)
// ===========================================================================

/** Port of prism_ui's `Hct`: a colour's CAM16 hue/chroma and its CIE L* tone. */
internal class Hct private constructor(
    val argb: Int,
    val hue: Double,
    val chroma: Double,
    val tone: Double,
) {
    companion object {
        /** `Hct.fromInt(argb)`. */
        fun fromInt(argb: Int): Hct {
            val (hue, chroma) = hueAndChroma(argb)
            return Hct(argb, hue, chroma, ColorUtils.lstarFromArgb(argb))
        }

        /** `Hct.from(hue, chroma, tone)` — solved back to sRGB by [HctSolver]. */
        fun from(hue: Double, chroma: Double, tone: Double): Hct =
            fromInt(HctSolver.solveToInt(hue, chroma, tone))

        private fun hueAndChroma(argb: Int): Pair<Double, Double> {
            val viewingConditions = ViewingConditions.sRgb
            val xyz = ColorUtils.xyzFromArgb(argb)
            val x = xyz[0]
            val y = xyz[1]
            val z = xyz[2]

            val rC = 0.401288 * x + 0.650173 * y - 0.051461 * z
            val gC = -0.250268 * x + 1.204414 * y + 0.045854 * z
            val bC = -0.002079 * x + 0.048952 * y + 0.953127 * z

            val rD = viewingConditions.rgbD[0] * rC
            val gD = viewingConditions.rgbD[1] * gC
            val bD = viewingConditions.rgbD[2] * bC

            val rAF = (viewingConditions.fl * abs(rD) / 100.0).pow(0.42)
            val gAF = (viewingConditions.fl * abs(gD) / 100.0).pow(0.42)
            val bAF = (viewingConditions.fl * abs(bD) / 100.0).pow(0.42)
            val rA = MathUtils.signum(rD) * 400.0 * rAF / (rAF + 27.13)
            val gA = MathUtils.signum(gD) * 400.0 * gAF / (gAF + 27.13)
            val bA = MathUtils.signum(bD) * 400.0 * bAF / (bAF + 27.13)

            val a = (11.0 * rA + -12.0 * gA + bA) / 11.0
            val b = (rA + gA - 2.0 * bA) / 9.0
            val u = (20.0 * rA + 20.0 * gA + 21.0 * bA) / 20.0
            val p2 = (40.0 * rA + 20.0 * gA + bA) / 20.0

            val atanDegrees = atan2(b, a) * 180.0 / Math.PI
            val hue = when {
                atanDegrees < 0.0 -> atanDegrees + 360.0
                atanDegrees >= 360.0 -> atanDegrees - 360.0
                else -> atanDegrees
            }

            val ac = p2 * viewingConditions.nbb
            val j = 100.0 * (ac / viewingConditions.aw).pow(viewingConditions.c * viewingConditions.z)

            val huePrime = if (hue < 20.14) hue + 360.0 else hue
            val eHue = (1.0 / 4.0) * (cos(huePrime * Math.PI / 180.0 + 2.0) + 3.8)
            val p1 = 50000.0 / 13.0 * eHue * viewingConditions.nC * viewingConditions.ncb
            val t = p1 * sqrt(a * a + b * b) / (u + 0.305)
            val alpha = t.pow(0.9) *
                (1.64 - 0.29.pow(viewingConditions.backgroundYTowhitePointY)).pow(0.73)
            return Pair(hue, alpha * sqrt(j / 100.0))
        }
    }
}

// ===========================================================================
// HctSolver (hct/hct_solver.dart)
// ===========================================================================

/** Port of prism_ui's `HctSolver`: (hue, chroma, tone) -> ARGB int. */
internal object HctSolver {
    private val SCALED_DISCOUNT_FROM_LINRGB = arrayOf(
        doubleArrayOf(0.001200833568784504, 0.002389694492170889, 0.0002795742885861124),
        doubleArrayOf(0.0005891086651375999, 0.0029785502573438758, 0.0003270666104008398),
        doubleArrayOf(0.00010146692491640572, 0.0005364214359186694, 0.0032979401770712076),
    )

    private val LINRGB_FROM_SCALED_DISCOUNT = arrayOf(
        doubleArrayOf(1373.2198709594231, -1100.4251190754821, -7.278681089101213),
        doubleArrayOf(-271.815969077903, 559.6580465940733, -32.46047482791194),
        doubleArrayOf(1.9622899599665666, -57.173814538844006, 308.7233197812385),
    )

    private val Y_FROM_LINRGB = doubleArrayOf(0.2126, 0.7152, 0.0722)

    private val CRITICAL_PLANES = doubleArrayOf(
        0.015176349177441876, 0.045529047532325624, 0.07588174588720938, 0.10623444424209313,
        0.13658714259697685, 0.16693984095186062, 0.19729253930674434, 0.2276452376616281,
        0.2579979360165119, 0.28835063437139563, 0.3188300904430532, 0.350925934958123,
        0.3848314933096426, 0.42057480301049466, 0.458183274052838, 0.4976837250274023,
        0.5391024159806381, 0.5824650784040898, 0.6277969426914107, 0.6751227633498623,
        0.7244668422128921, 0.775853049866786, 0.829304845476233, 0.8848452951698498,
        0.942497089126609, 1.0022825574869039, 1.0642236851973577, 1.1283421258858297,
        1.1946592148522128, 1.2631959812511864, 1.3339731595349034, 1.407011200216447,
        1.4823302800086415, 1.5599503113873272, 1.6398909516233677, 1.7221716113234105,
        1.8068114625156377, 1.8938294463134073, 1.9832442801866852, 2.075074464868551,
        2.1693382909216234, 2.2660538449872063, 2.36523901573795, 2.4669114995532007,
        2.5710888059345764, 2.6777882626779785, 2.7870270208169257, 2.898822059350997,
        3.0131901897720907, 3.1301480604002863, 3.2497121605402226, 3.3718988244681087,
        3.4967242352587946, 3.624204428461639, 3.754355295633311, 3.887192587735158,
        4.022731918402185, 4.160988767090289, 4.301978482107941, 4.445716283538092,
        4.592217266055746, 4.741496401646282, 4.893568542229298, 5.048448422192488,
        5.20615066083972, 5.3666897647573375, 5.5300801301023865, 5.696336044816294,
        5.865471690767354, 6.037501145825082, 6.212438385869475, 6.390297286737924,
        6.571091626112461, 6.7548350853498045, 6.941541251256611, 7.131223617812143,
        7.323895587840543, 7.5195704746346665, 7.7182615035334345, 7.919981813454504,
        8.124744458384042, 8.332562408825165, 8.543448553206703, 8.757415699253682,
        8.974476575321063, 9.194643831691977, 9.417930041841839, 9.644347703669503,
        9.873909240696694, 10.106627003236781, 10.342513269534024, 10.58158024687427,
        10.8238400726681, 11.069304815507364, 11.317986476196008, 11.569896988756009,
        11.825048221409341, 12.083451977536606, 12.345119996613247, 12.610063955123938,
        12.878295467455942, 13.149826086772048, 13.42466730586372, 13.702830557985108,
        13.984327217668513, 14.269168601521828, 14.55736596900856, 14.848930523210871,
        15.143873411576273, 15.44220572664832, 15.743938506781891, 16.04908273684337,
        16.35764934889634, 16.66964922287304, 16.985093187232053, 17.30399201960269,
        17.62635644741625, 17.95219714852476, 18.281524751807332, 18.614349837764564,
        18.95068293910138, 19.290534541298456, 19.633915083172692, 19.98083495742689,
        20.331304511189067, 20.685334046541502, 21.042933821039977, 21.404114048223256,
        21.76888489811322, 22.137256497705877, 22.50923893145328, 22.884842241736916,
        23.264076429332462, 23.6469514538663, 24.033477234264016, 24.42366364919083,
        24.817520537484558, 25.21505769858089, 25.61628489293138, 26.021211842414342,
        26.429848230738664, 26.842203703840827, 27.258287870275353, 27.678110301598522,
        28.10168053274597, 28.529008062403893, 28.96010235337422, 29.39497283293396,
        29.83362889318845, 30.276079891419332, 30.722335150426627, 31.172403958865512,
        31.62629557157785, 32.08401920991837, 32.54558406207592, 33.010999283389665,
        33.4802739966603, 33.953417292456834, 34.430438229418264, 34.911345834551085,
        35.39614910352207, 35.88485700094671, 36.37747846067349, 36.87402238606382,
        37.37449765026789, 37.87891309649659, 38.38727753828926, 38.89959975977785,
        39.41588851594697, 39.93615253289054, 40.460400508064545, 40.98864111053629,
        41.520882981230194, 42.05713473317016, 42.597404951718396, 43.141702194811224,
        43.6900349931913, 44.24241185063697, 44.798841244188324, 45.35933162437017,
        45.92389141541209, 46.49252901546552, 47.065252796817916, 47.64207110610409,
        48.22299226451468, 48.808024568002054, 49.3971762874833, 49.9904556690408,
        50.587870934119984, 51.189430279724725, 51.79514187861014, 52.40501387947288,
        53.0190544071392, 53.637271562750364, 54.259673423945976, 54.88626804504493,
        55.517063457223934, 56.15206766869424, 56.79128866487574, 57.43473440856916,
        58.08241284012621, 58.734331877617365, 59.39049941699807, 60.05092333227251,
        60.715611475655585, 61.38457167773311, 62.057811747619894, 62.7353394731159,
        63.417162620860914, 64.10328893648692, 64.79372614476921, 65.48848194977529,
        66.18756403501224, 66.89098006357258, 67.59873767827808, 68.31084450182222,
        69.02730813691093, 69.74813616640164, 70.47333615344107, 71.20291564160104,
        71.93688215501312, 72.67524319850172, 73.41800625771542, 74.16517879925733,
        74.9167682708136, 75.67278210128072, 76.43322770089146, 77.1981124613393,
        77.96744375590167, 78.74122893956174, 79.51947534912904, 80.30219030335869,
        81.08938110306934, 81.88105503125999, 82.67721935322541, 83.4778813166706,
        84.28304815182372, 85.09272707154808, 85.90692527145302, 86.72564993000343,
        87.54890820862819, 88.3767072518277, 89.2090541872801, 90.04595612594655,
        90.88742016217518, 91.73345337380438, 92.58406282226491, 93.43925555268066,
        94.29903859396902, 95.16341895893969, 96.03240364439274, 96.9059996312159,
        97.78421388448044, 98.6670533535366, 99.55452497210776,
    )

    /** Dart `%` (non-negative for the positive divisor `2*pi`) instead of Kotlin's signed `%`. */
    private fun sanitizeRadians(angle: Double): Double {
        val v = (angle + Math.PI * 8) % (Math.PI * 2)
        return if (v < 0.0) v + Math.PI * 2 else v
    }

    private fun trueDelinearized(rgbComponent: Double): Double {
        val normalized = rgbComponent / 100.0
        val delinearized = if (normalized <= 0.0031308) {
            normalized * 12.92
        } else {
            1.055 * normalized.pow(1.0 / 2.4) - 0.055
        }
        return delinearized * 255.0
    }

    private fun chromaticAdaptation(component: Double): Double {
        val af = abs(component).pow(0.42)
        return MathUtils.signum(component) * 400.0 * af / (af + 27.13)
    }

    private fun hueOf(linrgb: DoubleArray): Double {
        val scaledDiscount = MathUtils.matrixMultiply(linrgb, SCALED_DISCOUNT_FROM_LINRGB)
        val rA = chromaticAdaptation(scaledDiscount[0])
        val gA = chromaticAdaptation(scaledDiscount[1])
        val bA = chromaticAdaptation(scaledDiscount[2])
        val a = (11.0 * rA + -12.0 * gA + bA) / 11.0
        val b = (rA + gA - 2.0 * bA) / 9.0
        return atan2(b, a)
    }

    private fun areInCyclicOrder(a: Double, b: Double, c: Double): Boolean {
        val deltaAB = sanitizeRadians(b - a)
        val deltaAC = sanitizeRadians(c - a)
        return deltaAB < deltaAC
    }

    private fun intercept(source: Double, mid: Double, target: Double): Double =
        (mid - source) / (target - source)

    private fun lerpPoint(source: DoubleArray, t: Double, target: DoubleArray): DoubleArray =
        doubleArrayOf(
            source[0] + (target[0] - source[0]) * t,
            source[1] + (target[1] - source[1]) * t,
            source[2] + (target[2] - source[2]) * t,
        )

    private fun setCoordinate(source: DoubleArray, coordinate: Double, target: DoubleArray, axis: Int): DoubleArray {
        val t = intercept(source[axis], coordinate, target[axis])
        return lerpPoint(source, t, target)
    }

    private fun isBounded(x: Double): Boolean = 0.0 <= x && x <= 100.0

    private fun nthVertex(y: Double, n: Int): DoubleArray {
        val kR = Y_FROM_LINRGB[0]
        val kG = Y_FROM_LINRGB[1]
        val kB = Y_FROM_LINRGB[2]
        val coordA = if (n % 4 <= 1) 0.0 else 100.0
        val coordB = if (n % 2 == 0) 0.0 else 100.0
        if (n < 4) {
            val g = coordA
            val b = coordB
            val r = (y - g * kG - b * kB) / kR
            return if (isBounded(r)) doubleArrayOf(r, g, b) else doubleArrayOf(-1.0, -1.0, -1.0)
        } else if (n < 8) {
            val b = coordA
            val r = coordB
            val g = (y - r * kR - b * kB) / kG
            return if (isBounded(g)) doubleArrayOf(r, g, b) else doubleArrayOf(-1.0, -1.0, -1.0)
        } else {
            val r = coordA
            val g = coordB
            val b = (y - r * kR - g * kG) / kB
            return if (isBounded(b)) doubleArrayOf(r, g, b) else doubleArrayOf(-1.0, -1.0, -1.0)
        }
    }

    private fun bisectToSegment(y: Double, targetHue: Double): Array<DoubleArray> {
        var left = doubleArrayOf(-1.0, -1.0, -1.0)
        var right = left
        var leftHue = 0.0
        var rightHue = 0.0
        var initialized = false
        var uncut = true
        for (n in 0 until 12) {
            val mid = nthVertex(y, n)
            if (mid[0] < 0) {
                continue
            }
            val midHue = hueOf(mid)
            if (!initialized) {
                left = mid
                right = mid
                leftHue = midHue
                rightHue = midHue
                initialized = true
                continue
            }
            if (uncut || areInCyclicOrder(leftHue, midHue, rightHue)) {
                uncut = false
                if (areInCyclicOrder(leftHue, targetHue, midHue)) {
                    right = mid
                    rightHue = midHue
                } else {
                    left = mid
                    leftHue = midHue
                }
            }
        }
        return arrayOf(left, right)
    }

    private fun midpoint(a: DoubleArray, b: DoubleArray): DoubleArray =
        doubleArrayOf((a[0] + b[0]) / 2, (a[1] + b[1]) / 2, (a[2] + b[2]) / 2)

    private fun criticalPlaneBelow(x: Double): Int = floor(x - 0.5).toInt()

    private fun criticalPlaneAbove(x: Double): Int = ceil(x - 0.5).toInt()

    /** Largest radius² of the sRGB gamut for the given Y and hue: bisect the gamut planes. */
    private fun bisectToLimit(y: Double, targetHue: Double): DoubleArray {
        val segment = bisectToSegment(y, targetHue)
        var left = segment[0]
        var leftHue = hueOf(left)
        var right = segment[1]
        for (axis in 0 until 3) {
            if (left[axis] != right[axis]) {
                var lPlane: Int
                var rPlane: Int
                if (left[axis] < right[axis]) {
                    lPlane = criticalPlaneBelow(trueDelinearized(left[axis]))
                    rPlane = criticalPlaneAbove(trueDelinearized(right[axis]))
                } else {
                    lPlane = criticalPlaneAbove(trueDelinearized(left[axis]))
                    rPlane = criticalPlaneBelow(trueDelinearized(right[axis]))
                }
                for (i in 0 until 8) {
                    if (abs(rPlane - lPlane) <= 1) {
                        break
                    } else {
                        val mPlane = floor((lPlane + rPlane) / 2.0).toInt()
                        val midPlaneCoordinate = CRITICAL_PLANES[mPlane]
                        val mid = setCoordinate(left, midPlaneCoordinate, right, axis)
                        val midHue = hueOf(mid)
                        if (areInCyclicOrder(leftHue, targetHue, midHue)) {
                            right = mid
                            rPlane = mPlane
                        } else {
                            left = mid
                            leftHue = midHue
                            lPlane = mPlane
                        }
                    }
                }
            }
        }
        return midpoint(left, right)
    }

    private fun inverseChromaticAdaptation(adapted: Double): Double {
        val adaptedAbs = abs(adapted)
        val base = max(0.0, 27.13 * adaptedAbs / (400.0 - adaptedAbs))
        return MathUtils.signum(adapted) * base.pow(1.0 / 0.42)
    }

    private fun findResultByJ(hueRadians: Double, chroma: Double, y: Double): Int {
        var j = sqrt(y) * 11.0
        val viewingConditions = ViewingConditions.sRgb
        val tInnerCoeff = 1.0 / (1.64 - 0.29.pow(viewingConditions.backgroundYTowhitePointY)).pow(0.73)
        val eHue = 0.25 * (cos(hueRadians + 2.0) + 3.8)
        val p1 = eHue * (50000.0 / 13.0) * viewingConditions.nC * viewingConditions.ncb
        val hSin = sin(hueRadians)
        val hCos = cos(hueRadians)
        for (iterationRound in 0 until 5) {
            val jNormalized = j / 100.0
            val alpha = if (chroma == 0.0 || j == 0.0) 0.0 else chroma / sqrt(jNormalized)
            val t = (alpha * tInnerCoeff).pow(1.0 / 0.9)
            val ac = viewingConditions.aw *
                jNormalized.pow(1.0 / viewingConditions.c / viewingConditions.z)
            val p2 = ac / viewingConditions.nbb
            val gamma = 23.0 * (p2 + 0.305) * t /
                (23.0 * p1 + 11 * t * hCos + 108.0 * t * hSin)
            val a = gamma * hCos
            val b = gamma * hSin
            val rA = (460.0 * p2 + 451.0 * a + 288.0 * b) / 1403.0
            val gA = (460.0 * p2 - 891.0 * a - 261.0 * b) / 1403.0
            val bA = (460.0 * p2 - 220.0 * a - 6300.0 * b) / 1403.0
            val rCScaled = inverseChromaticAdaptation(rA)
            val gCScaled = inverseChromaticAdaptation(gA)
            val bCScaled = inverseChromaticAdaptation(bA)
            val linrgb = MathUtils.matrixMultiply(
                doubleArrayOf(rCScaled, gCScaled, bCScaled),
                LINRGB_FROM_SCALED_DISCOUNT,
            )
            if (linrgb[0] < 0 || linrgb[1] < 0 || linrgb[2] < 0) {
                return 0
            }
            val kR = Y_FROM_LINRGB[0]
            val kG = Y_FROM_LINRGB[1]
            val kB = Y_FROM_LINRGB[2]
            val fnj = kR * linrgb[0] + kG * linrgb[1] + kB * linrgb[2]
            if (fnj <= 0) {
                return 0
            }
            if (iterationRound == 4 || abs(fnj - y) < 0.002) {
                if (linrgb[0] > 100.01 || linrgb[1] > 100.01 || linrgb[2] > 100.01) {
                    return 0
                }
                return ColorUtils.argbFromLinrgb(linrgb)
            }
            j = j - (fnj - y) * j / (2 * fnj)
        }
        return 0
    }

    /** `HctSolver.solveToInt`: hue in degrees, chroma, tone (L*) -> 0xFFRRGGBB. */
    fun solveToInt(hueDegreesIn: Double, chroma: Double, lstar: Double): Int {
        if (chroma < 0.0001 || lstar < 0.0001 || lstar > 99.9999) {
            return ColorUtils.argbFromLstar(lstar)
        }
        val hueDegrees = MathUtils.sanitizeDegreesDouble(hueDegreesIn)
        val hueRadians = hueDegrees / 180.0 * Math.PI
        val y = ColorUtils.yFromLstar(lstar)
        val exactAnswer = findResultByJ(hueRadians, chroma, y)
        if (exactAnswer != 0) {
            return exactAnswer
        }
        val linrgb = bisectToLimit(y, hueRadians)
        return ColorUtils.argbFromLinrgb(linrgb)
    }
}

// ===========================================================================
// TonalPalette (hct/tonal_palette.dart)
// ===========================================================================

/** Port of prism_ui's `TonalPalette`: a hue/chroma family keyed by tone 0..100. */
internal class TonalPalette private constructor(
    val hue: Double,
    val chroma: Double,
) {
    private val cache = HashMap<Int, Int>()

    /** ARGB of this palette at [tone] (0..100); `TonalPalette.get`. */
    fun get(tone: Int): Int = cache.getOrPut(tone) {
        Hct.from(hue, chroma, tone.toDouble()).argb
    }

    /** `TonalPalette.getHct(tone)` — the solved colour (hue and chroma of the answer, not of the palette). */
    fun getHct(tone: Double): Hct = Hct.from(hue, chroma, tone)

    companion object {
        fun of(hue: Double, chroma: Double): TonalPalette = TonalPalette(hue, chroma)

        fun fromHct(hct: Hct): TonalPalette = TonalPalette(hct.hue, hct.chroma)
    }
}

// ===========================================================================
// DynamicScheme (hct/dynamic_scheme.dart)
// ===========================================================================

/** Port of prism_ui's `enum Variant`. */
internal enum class Variant { monochrome, tonalSpot, content }

/** Port of prism_ui's `DynamicScheme`. */
internal class DynamicScheme(
    val sourceColorHct: Hct,
    val variant: Variant,
    val isDark: Boolean,
    val primaryPalette: TonalPalette,
    val secondaryPalette: TonalPalette,
    val tertiaryPalette: TonalPalette,
    val neutralPalette: TonalPalette,
    val neutralVariantPalette: TonalPalette,
) {
    val sourceColorArgb: Int = sourceColorHct.argb
    val errorPalette: TonalPalette = TonalPalette.of(25.0, 84.0)

    companion object {
        fun content(sourceColorHct: Hct, isDark: Boolean): DynamicScheme = DynamicScheme(
            sourceColorHct = sourceColorHct,
            variant = Variant.content,
            isDark = isDark,
            primaryPalette = TonalPalette.of(sourceColorHct.hue, sourceColorHct.chroma),
            secondaryPalette = TonalPalette.of(
                sourceColorHct.hue,
                max(sourceColorHct.chroma - 32.0, sourceColorHct.chroma * 0.5),
            ),
            tertiaryPalette = TonalPalette.fromHct(
                fixIfDisliked(analogue(sourceColorHct)),
            ),
            neutralPalette = TonalPalette.of(sourceColorHct.hue, sourceColorHct.chroma / 8.0),
            neutralVariantPalette = TonalPalette.of(
                sourceColorHct.hue,
                (sourceColorHct.chroma / 8.0) + 4.0,
            ),
        )

        fun tonalSpot(sourceColorHct: Hct, isDark: Boolean): DynamicScheme = DynamicScheme(
            sourceColorHct = sourceColorHct,
            variant = Variant.tonalSpot,
            isDark = isDark,
            primaryPalette = TonalPalette.of(sourceColorHct.hue, 36.0),
            secondaryPalette = TonalPalette.of(sourceColorHct.hue, 16.0),
            tertiaryPalette = TonalPalette.of(
                MathUtils.sanitizeDegreesDouble(sourceColorHct.hue + 60.0),
                24.0,
            ),
            neutralPalette = TonalPalette.of(sourceColorHct.hue, 6.0),
            neutralVariantPalette = TonalPalette.of(sourceColorHct.hue, 8.0),
        )

        fun monochrome(sourceColorHct: Hct, isDark: Boolean): DynamicScheme = DynamicScheme(
            sourceColorHct = sourceColorHct,
            variant = Variant.monochrome,
            isDark = isDark,
            primaryPalette = TonalPalette.of(sourceColorHct.hue, 0.0),
            secondaryPalette = TonalPalette.of(sourceColorHct.hue, 0.0),
            tertiaryPalette = TonalPalette.of(sourceColorHct.hue, 0.0),
            neutralPalette = TonalPalette.of(sourceColorHct.hue, 0.0),
            neutralVariantPalette = TonalPalette.of(sourceColorHct.hue, 0.0),
        )

        /** "A dark yellow-green that is not neutral reads as spoiled, so it is lightened." */
        fun fixIfDisliked(hct: Hct): Hct {
            val disliked = round(hct.hue) >= 90.0 &&
                round(hct.hue) <= 111.0 &&
                round(hct.chroma) > 16.0 &&
                round(hct.tone) < 65.0
            return if (disliked) Hct.from(hct.hue, hct.chroma, 70.0) else hct
        }

        private const val ANALOGUE_DIVISIONS = 6

        /**
         * The first hue a sixth of the way round the wheel from [input], counting
         * by warmth rather than by degrees. Solves 361 HCT colours per call.
         */
        private fun analogue(input: Hct): Hct {
            val hcts = Array(361) { i -> Hct.from(i.toDouble(), input.chroma, input.tone) }
            val temperatures = DoubleArray(361) { i -> rawTemperature(hcts[i].argb) }
            val inputTemperature = rawTemperature(input.argb)
            val coldest = min(temperatures.min(), inputTemperature)
            val warmest = max(temperatures.max(), inputTemperature)
            val range = warmest - coldest
            fun relative(hue: Int): Double {
                if (range == 0.0) {
                    return 0.5
                }
                return (temperatures[hue] - coldest) / range
            }

            val startHue = round(input.hue).toInt()
            var lastTemperature = relative(startHue)
            var total = 0.0
            for (i in 0 until 360) {
                val temperature = relative(MathUtils.sanitizeDegreesInt(startHue + i))
                total += abs(temperature - lastTemperature)
                lastTemperature = temperature
            }
            val step = total / ANALOGUE_DIVISIONS

            lastTemperature = relative(startHue)
            var travelled = 0.0
            for (addend in 1..360) {
                val hue = MathUtils.sanitizeDegreesInt(startHue + addend)
                val temperature = relative(hue)
                travelled += abs(temperature - lastTemperature)
                if (travelled >= step) {
                    return hcts[hue]
                }
                lastTemperature = temperature
            }
            return hcts[MathUtils.sanitizeDegreesInt(startHue)]
        }

        private fun rawTemperature(argb: Int): Double {
            val lab = ColorUtils.labFromArgb(argb)
            val hue = MathUtils.sanitizeDegreesDouble(atan2(lab[2], lab[1]) * 180.0 / Math.PI)
            val chroma = sqrt((lab[1] * lab[1]) + (lab[2] * lab[2]))
            return -0.5 + 0.02 * chroma.pow(1.07) *
                cos(MathUtils.sanitizeDegreesDouble(hue - 50.0) * Math.PI / 180.0)
        }
    }
}

// ===========================================================================
// DynamicColor (hct/dynamic_color.dart)
// ===========================================================================

/** Port of prism_ui's `enum TonePolarity`. */
internal enum class TonePolarity { lighter, nearer }

/** Port of prism_ui's `ToneDeltaPair`. */
internal class ToneDeltaPair(
    val roleA: DynamicColor,
    val roleB: DynamicColor,
    val delta: Double,
    val polarity: TonePolarity,
    val stayTogether: Boolean,
)

/**
 * Port of prism_ui's `DynamicColor`. `tone` and `contrast` are nullable only so
 * that the self-referencing role tables can be built as Kotlin `val`s; the
 * roles in [MaterialDynamicColors] always fill them where the Dart code does.
 */
internal class DynamicColor(
    val palette: (DynamicScheme) -> TonalPalette,
    val tone: (DynamicScheme) -> Double,
    val isBackground: Boolean = false,
    val background: ((DynamicScheme) -> DynamicColor)? = null,
    val secondBackground: ((DynamicScheme) -> DynamicColor)? = null,
    val contrast: Double? = null,
    val toneDeltaPair: ((DynamicScheme) -> ToneDeltaPair)? = null,
) {
    // The Dart instance caches up to 5 schemes per colour.
    private val hctCache = LinkedHashMap<DynamicScheme, Hct>()

    fun getArgb(scheme: DynamicScheme): Int = getHct(scheme).argb

    fun getHct(scheme: DynamicScheme): Hct {
        val cachedAnswer = hctCache[scheme]
        if (cachedAnswer != null) {
            return cachedAnswer
        }
        val tone = getTone(scheme)
        val answer = palette(scheme).getHct(tone)
        if (hctCache.size > 4) {
            hctCache.clear()
        }
        hctCache[scheme] = answer
        return answer
    }

    fun getTone(scheme: DynamicScheme): Double {
        val pairFn = toneDeltaPair
        if (pairFn != null) {
            val pair = pairFn(scheme)
            val roleA = pair.roleA
            val roleB = pair.roleB
            val delta = pair.delta
            val polarity = pair.polarity
            val stayTogether = pair.stayTogether

            val bg = background!!(scheme)
            val bgTone = bg.getTone(scheme)

            val aIsNearer = polarity == TonePolarity.nearer ||
                (polarity == TonePolarity.lighter && !scheme.isDark)
            val nearer = if (aIsNearer) roleA else roleB
            val farther = if (aIsNearer) roleB else roleA
            val amNearer = this === nearer
            val expansionDir = if (scheme.isDark) 1.0 else -1.0

            val nContrast = nearer.contrast!!
            val fContrast = farther.contrast!!

            val nInitialTone = nearer.tone(scheme)
            var nTone = if (Contrast.ratioOfTones(bgTone, nInitialTone) >= nContrast) {
                nInitialTone
            } else {
                foregroundTone(bgTone, nContrast)
            }
            val fInitialTone = farther.tone(scheme)
            var fTone = if (Contrast.ratioOfTones(bgTone, fInitialTone) >= fContrast) {
                fInitialTone
            } else {
                foregroundTone(bgTone, fContrast)
            }

            if ((fTone - nTone) * expansionDir < delta) {
                fTone = MathUtils.clampDouble(0.0, 100.0, nTone + delta * expansionDir)
                if ((fTone - nTone) * expansionDir < delta) {
                    nTone = MathUtils.clampDouble(0.0, 100.0, fTone - delta * expansionDir)
                }
            }

            if (50 <= nTone && nTone < 60) {
                if (expansionDir > 0) {
                    nTone = 60.0
                    fTone = max(fTone, nTone + delta * expansionDir)
                } else {
                    nTone = 49.0
                    fTone = min(fTone, nTone + delta * expansionDir)
                }
            } else if (50 <= fTone && fTone < 60) {
                if (stayTogether) {
                    if (expansionDir > 0) {
                        nTone = 60.0
                        fTone = max(fTone, nTone + delta * expansionDir)
                    } else {
                        nTone = 49.0
                        fTone = min(fTone, nTone + delta * expansionDir)
                    }
                } else {
                    if (expansionDir > 0) {
                        fTone = 60.0
                    } else {
                        fTone = 49.0
                    }
                }
            }

            return if (amNearer) nTone else fTone
        } else {
            var answer = tone(scheme)

            val bgFn = background ?: return answer // No adjustment for colors with no background.

            val bgTone = bgFn(scheme).getTone(scheme)

            val desiredRatio = contrast!!

            if (Contrast.ratioOfTones(bgTone, answer) < desiredRatio) {
                answer = foregroundTone(bgTone, desiredRatio)
            }

            if (isBackground && 50 <= answer && answer < 60) {
                if (Contrast.ratioOfTones(49.0, bgTone) >= desiredRatio) {
                    answer = 49.0
                } else {
                    answer = 60.0
                }
            }

            val secondBgFn = secondBackground
            if (secondBgFn != null) {
                val bgTone1 = bgFn(scheme).getTone(scheme)
                val bgTone2 = secondBgFn(scheme).getTone(scheme)

                val upper = max(bgTone1, bgTone2)
                val lower = min(bgTone1, bgTone2)

                if (Contrast.ratioOfTones(upper, answer) >= desiredRatio &&
                    Contrast.ratioOfTones(lower, answer) >= desiredRatio
                ) {
                    return answer
                }

                val lightOption = Contrast.lighter(upper, desiredRatio)

                val darkOption = Contrast.darker(lower, desiredRatio)

                val availables = ArrayList<Double>(2)
                if (lightOption != -1.0) availables.add(lightOption)
                if (darkOption != -1.0) availables.add(darkOption)

                val prefersLight =
                    tonePrefersLightForeground(bgTone1) ||
                        tonePrefersLightForeground(bgTone2)
                if (prefersLight) {
                    return if (lightOption < 0.0) 100.0 else lightOption
                }
                if (availables.size == 1) {
                    return availables[0]
                }
                return if (darkOption < 0.0) 0.0 else darkOption
            }

            return answer
        }
    }

    companion object {
        fun foregroundTone(bgTone: Double, ratio: Double): Double {
            val lighterTone = Contrast.lighterUnsafe(bgTone, ratio)
            val darkerTone = Contrast.darkerUnsafe(bgTone, ratio)
            val lighterRatio = Contrast.ratioOfTones(lighterTone, bgTone)
            val darkerRatio = Contrast.ratioOfTones(darkerTone, bgTone)
            val preferLighter = tonePrefersLightForeground(bgTone)

            return if (preferLighter) {
                val negligibleDifference =
                    abs(lighterRatio - darkerRatio) < 0.1 &&
                        lighterRatio < ratio &&
                        darkerRatio < ratio
                if (lighterRatio >= ratio ||
                    lighterRatio >= darkerRatio ||
                    negligibleDifference
                ) {
                    lighterTone
                } else {
                    darkerTone
                }
            } else {
                if (darkerRatio >= ratio || darkerRatio >= lighterRatio) darkerTone else lighterTone
            }
        }

        fun enableLightForeground(tone: Double): Double {
            if (tonePrefersLightForeground(tone) && !toneAllowsLightForeground(tone)) {
                return 49.0
            }
            return tone
        }

        fun tonePrefersLightForeground(tone: Double): Boolean = round(tone) < 60.0

        fun toneAllowsLightForeground(tone: Double): Boolean = round(tone) <= 49.0
    }
}

/** Port of prism_ui's `Contrast`. */
internal object Contrast {
    fun ratioOfTones(toneAIn: Double, toneBIn: Double): Double {
        val toneA = MathUtils.clampDouble(0.0, 100.0, toneAIn)
        val toneB = MathUtils.clampDouble(0.0, 100.0, toneBIn)
        return ratioOfYs(ColorUtils.yFromLstar(toneA), ColorUtils.yFromLstar(toneB))
    }

    private fun ratioOfYs(y1: Double, y2: Double): Double {
        val lighter = if (y1 > y2) y1 else y2
        val darker = if (lighter == y2) y1 else y2
        return (lighter + 5.0) / (darker + 5.0)
    }

    fun lighter(tone: Double, ratio: Double): Double {
        if (tone < 0.0 || tone > 100.0) {
            return -1.0
        }

        val darkY = ColorUtils.yFromLstar(tone)
        val lightY = ratio * (darkY + 5.0) - 5.0
        val realContrast = ratioOfYs(lightY, darkY)
        val delta = abs(realContrast - ratio)
        if (realContrast < ratio && delta > 0.04) {
            return -1.0
        }

        val returnValue = ColorUtils.lstarFromY(lightY) + 0.4
        if (returnValue < 0.0 || returnValue > 100.0) {
            return -1.0
        }
        return returnValue
    }

    fun darker(tone: Double, ratio: Double): Double {
        if (tone < 0.0 || tone > 100.0) {
            return -1.0
        }

        val lightY = ColorUtils.yFromLstar(tone)
        val darkY = ((lightY + 5.0) / ratio) - 5.0
        val realContrast = ratioOfYs(lightY, darkY)

        val delta = abs(realContrast - ratio)
        if (realContrast < ratio && delta > 0.04) {
            return -1.0
        }

        val returnValue = ColorUtils.lstarFromY(darkY) - 0.4
        if (returnValue < 0.0 || returnValue > 100.0) {
            return -1.0
        }
        return returnValue
    }

    fun lighterUnsafe(tone: Double, ratio: Double): Double {
        val lighterSafe = lighter(tone, ratio)
        return if (lighterSafe < 0.0) 100.0 else lighterSafe
    }

    fun darkerUnsafe(tone: Double, ratio: Double): Double {
        val darkerSafe = darker(tone, ratio)
        return if (darkerSafe < 0.0) 0.0 else darkerSafe
    }
}

// ===========================================================================
// MaterialDynamicColors (hct/material_dynamic_colors.dart)
// ===========================================================================

/** Port of prism_ui's `MaterialDynamicColors` role table. */
internal object MaterialDynamicColors {
    private fun isContent(s: DynamicScheme): Boolean = s.variant == Variant.content

    private fun isMonochrome(s: DynamicScheme): Boolean = s.variant == Variant.monochrome

    fun highestSurface(s: DynamicScheme): DynamicColor = if (s.isDark) surfaceBright else surfaceDim

    val surface: DynamicColor = DynamicColor(
        palette = { s -> s.neutralPalette },
        tone = { s -> if (s.isDark) 6.0 else 98.0 },
        isBackground = true,
    )

    val surfaceDim: DynamicColor = DynamicColor(
        palette = { s -> s.neutralPalette },
        tone = { s -> if (s.isDark) 6.0 else 87.0 },
        isBackground = true,
    )

    val surfaceBright: DynamicColor = DynamicColor(
        palette = { s -> s.neutralPalette },
        tone = { s -> if (s.isDark) 24.0 else 98.0 },
        isBackground = true,
    )

    val surfaceContainerLowest: DynamicColor = DynamicColor(
        palette = { s -> s.neutralPalette },
        tone = { s -> if (s.isDark) 4.0 else 100.0 },
        isBackground = true,
    )

    val surfaceContainerLow: DynamicColor = DynamicColor(
        palette = { s -> s.neutralPalette },
        tone = { s -> if (s.isDark) 10.0 else 96.0 },
        isBackground = true,
    )

    val surfaceContainer: DynamicColor = DynamicColor(
        palette = { s -> s.neutralPalette },
        tone = { s -> if (s.isDark) 12.0 else 94.0 },
        isBackground = true,
    )

    val surfaceContainerHigh: DynamicColor = DynamicColor(
        palette = { s -> s.neutralPalette },
        tone = { s -> if (s.isDark) 17.0 else 92.0 },
        isBackground = true,
    )

    val surfaceContainerHighest: DynamicColor = DynamicColor(
        palette = { s -> s.neutralPalette },
        tone = { s -> if (s.isDark) 22.0 else 90.0 },
        isBackground = true,
    )

    val onSurface: DynamicColor = DynamicColor(
        palette = { s -> s.neutralPalette },
        tone = { s -> if (s.isDark) 90.0 else 10.0 },
        background = { highestSurface(it) },
        contrast = 7.0,
    )

    val onSurfaceVariant: DynamicColor = DynamicColor(
        palette = { s -> s.neutralVariantPalette },
        tone = { s -> if (s.isDark) 80.0 else 30.0 },
        background = { highestSurface(it) },
        contrast = 4.5,
    )

    val inverseSurface: DynamicColor = DynamicColor(
        palette = { s -> s.neutralPalette },
        tone = { s -> if (s.isDark) 90.0 else 20.0 },
    )

    val inverseOnSurface: DynamicColor = DynamicColor(
        palette = { s -> s.neutralPalette },
        tone = { s -> if (s.isDark) 20.0 else 95.0 },
        background = { inverseSurface },
        contrast = 7.0,
    )

    val outline: DynamicColor = DynamicColor(
        palette = { s -> s.neutralVariantPalette },
        tone = { s -> if (s.isDark) 60.0 else 50.0 },
        background = { highestSurface(it) },
        contrast = 3.0,
    )

    val outlineVariant: DynamicColor = DynamicColor(
        palette = { s -> s.neutralVariantPalette },
        tone = { s -> if (s.isDark) 30.0 else 80.0 },
        background = { highestSurface(it) },
        contrast = 1.0,
    )

    val shadow: DynamicColor = DynamicColor(
        palette = { s -> s.neutralPalette },
        tone = { _ -> 0.0 },
    )

    val scrim: DynamicColor = DynamicColor(
        palette = { s -> s.neutralPalette },
        tone = { _ -> 0.0 },
    )

    val primary: DynamicColor = DynamicColor(
        palette = { s -> s.primaryPalette },
        tone = { s ->
            if (isMonochrome(s)) {
                if (s.isDark) 100.0 else 0.0
            } else {
                if (s.isDark) 80.0 else 40.0
            }
        },
        isBackground = true,
        background = { highestSurface(it) },
        contrast = 4.5,
        toneDeltaPair = { _ ->
            ToneDeltaPair(primaryContainer, primary, 10.0, TonePolarity.nearer, false)
        },
    )

    val onPrimary: DynamicColor = DynamicColor(
        palette = { s -> s.primaryPalette },
        tone = { s ->
            if (isMonochrome(s)) {
                if (s.isDark) 10.0 else 90.0
            } else {
                if (s.isDark) 20.0 else 100.0
            }
        },
        background = { primary },
        contrast = 7.0,
    )

    val primaryContainer: DynamicColor = DynamicColor(
        palette = { s -> s.primaryPalette },
        tone = { s ->
            when {
                isContent(s) -> s.sourceColorHct.tone
                isMonochrome(s) -> if (s.isDark) 85.0 else 25.0
                else -> if (s.isDark) 30.0 else 90.0
            }
        },
        isBackground = true,
        background = { highestSurface(it) },
        contrast = 1.0,
        toneDeltaPair = { _ ->
            ToneDeltaPair(primaryContainer, primary, 10.0, TonePolarity.nearer, false)
        },
    )

    val onPrimaryContainer: DynamicColor = DynamicColor(
        palette = { s -> s.primaryPalette },
        tone = { s ->
            when {
                isContent(s) -> DynamicColor.foregroundTone(primaryContainer.tone(s), 4.5)
                isMonochrome(s) -> if (s.isDark) 0.0 else 100.0
                else -> if (s.isDark) 90.0 else 30.0
            }
        },
        background = { primaryContainer },
        contrast = 4.5,
    )

    val inversePrimary: DynamicColor = DynamicColor(
        palette = { s -> s.primaryPalette },
        tone = { s -> if (s.isDark) 40.0 else 80.0 },
        background = { inverseSurface },
        contrast = 4.5,
    )

    val secondary: DynamicColor = DynamicColor(
        palette = { s -> s.secondaryPalette },
        tone = { s -> if (s.isDark) 80.0 else 40.0 },
        isBackground = true,
        background = { highestSurface(it) },
        contrast = 4.5,
        toneDeltaPair = { _ ->
            ToneDeltaPair(secondaryContainer, secondary, 10.0, TonePolarity.nearer, false)
        },
    )

    val onSecondary: DynamicColor = DynamicColor(
        palette = { s -> s.secondaryPalette },
        tone = { s ->
            if (isMonochrome(s)) {
                if (s.isDark) 10.0 else 100.0
            } else {
                if (s.isDark) 20.0 else 100.0
            }
        },
        background = { secondary },
        contrast = 7.0,
    )

    val secondaryContainer: DynamicColor = DynamicColor(
        palette = { s -> s.secondaryPalette },
        tone = { s ->
            val initialTone = if (s.isDark) 30.0 else 90.0
            if (isMonochrome(s)) {
                if (s.isDark) 30.0 else 85.0
            } else if (!isContent(s)) {
                initialTone
            } else {
                findDesiredChromaByTone(
                    s.secondaryPalette.hue,
                    s.secondaryPalette.chroma,
                    initialTone,
                    !s.isDark,
                )
            }
        },
        isBackground = true,
        background = { highestSurface(it) },
        contrast = 1.0,
        toneDeltaPair = { _ ->
            ToneDeltaPair(secondaryContainer, secondary, 10.0, TonePolarity.nearer, false)
        },
    )

    val onSecondaryContainer: DynamicColor = DynamicColor(
        palette = { s -> s.secondaryPalette },
        tone = { s ->
            when {
                isMonochrome(s) -> if (s.isDark) 90.0 else 10.0
                !isContent(s) -> if (s.isDark) 90.0 else 30.0
                else -> DynamicColor.foregroundTone(secondaryContainer.tone(s), 4.5)
            }
        },
        background = { secondaryContainer },
        contrast = 4.5,
    )

    val tertiary: DynamicColor = DynamicColor(
        palette = { s -> s.tertiaryPalette },
        tone = { s ->
            if (isMonochrome(s)) {
                if (s.isDark) 90.0 else 25.0
            } else {
                if (s.isDark) 80.0 else 40.0
            }
        },
        isBackground = true,
        background = { highestSurface(it) },
        contrast = 4.5,
        toneDeltaPair = { _ ->
            ToneDeltaPair(tertiaryContainer, tertiary, 10.0, TonePolarity.nearer, false)
        },
    )

    val onTertiary: DynamicColor = DynamicColor(
        palette = { s -> s.tertiaryPalette },
        tone = { s ->
            if (isMonochrome(s)) {
                if (s.isDark) 10.0 else 90.0
            } else {
                if (s.isDark) 20.0 else 100.0
            }
        },
        background = { tertiary },
        contrast = 7.0,
    )

    val tertiaryContainer: DynamicColor = DynamicColor(
        palette = { s -> s.tertiaryPalette },
        tone = { s ->
            when {
                isMonochrome(s) -> if (s.isDark) 60.0 else 49.0
                !isContent(s) -> if (s.isDark) 30.0 else 90.0
                else -> {
                    val proposedHct = s.tertiaryPalette.getHct(s.sourceColorHct.tone)
                    DynamicScheme.fixIfDisliked(proposedHct).tone
                }
            }
        },
        isBackground = true,
        background = { highestSurface(it) },
        contrast = 1.0,
        toneDeltaPair = { _ ->
            ToneDeltaPair(tertiaryContainer, tertiary, 10.0, TonePolarity.nearer, false)
        },
    )

    val onTertiaryContainer: DynamicColor = DynamicColor(
        palette = { s -> s.tertiaryPalette },
        tone = { s ->
            when {
                isMonochrome(s) -> if (s.isDark) 0.0 else 100.0
                !isContent(s) -> if (s.isDark) 90.0 else 30.0
                else -> DynamicColor.foregroundTone(tertiaryContainer.tone(s), 4.5)
            }
        },
        background = { tertiaryContainer },
        contrast = 4.5,
    )

    val error: DynamicColor = DynamicColor(
        palette = { s -> s.errorPalette },
        tone = { s -> if (s.isDark) 80.0 else 40.0 },
        isBackground = true,
        background = { highestSurface(it) },
        contrast = 4.5,
        toneDeltaPair = { _ ->
            ToneDeltaPair(errorContainer, error, 10.0, TonePolarity.nearer, false)
        },
    )

    val onError: DynamicColor = DynamicColor(
        palette = { s -> s.errorPalette },
        tone = { s -> if (s.isDark) 20.0 else 100.0 },
        background = { error },
        contrast = 7.0,
    )

    val errorContainer: DynamicColor = DynamicColor(
        palette = { s -> s.errorPalette },
        tone = { s -> if (s.isDark) 30.0 else 90.0 },
        isBackground = true,
        background = { highestSurface(it) },
        contrast = 1.0,
        toneDeltaPair = { _ ->
            ToneDeltaPair(errorContainer, error, 10.0, TonePolarity.nearer, false)
        },
    )

    val onErrorContainer: DynamicColor = DynamicColor(
        palette = { s -> s.errorPalette },
        tone = { s ->
            if (isMonochrome(s)) {
                if (s.isDark) 90.0 else 10.0
            } else {
                if (s.isDark) 90.0 else 30.0
            }
        },
        background = { errorContainer },
        contrast = 4.5,
    )

    val primaryFixed: DynamicColor = DynamicColor(
        palette = { s -> s.primaryPalette },
        tone = { s -> if (isMonochrome(s)) 40.0 else 90.0 },
        isBackground = true,
        background = { highestSurface(it) },
        contrast = 1.0,
        toneDeltaPair = { _ ->
            ToneDeltaPair(primaryFixed, primaryFixedDim, 10.0, TonePolarity.lighter, true)
        },
    )

    val primaryFixedDim: DynamicColor = DynamicColor(
        palette = { s -> s.primaryPalette },
        tone = { s -> if (isMonochrome(s)) 30.0 else 80.0 },
        isBackground = true,
        background = { highestSurface(it) },
        contrast = 1.0,
        toneDeltaPair = { _ ->
            ToneDeltaPair(primaryFixed, primaryFixedDim, 10.0, TonePolarity.lighter, true)
        },
    )

    val onPrimaryFixed: DynamicColor = DynamicColor(
        palette = { s -> s.primaryPalette },
        tone = { s -> if (isMonochrome(s)) 100.0 else 10.0 },
        background = { primaryFixedDim },
        secondBackground = { primaryFixed },
        contrast = 7.0,
    )

    val onPrimaryFixedVariant: DynamicColor = DynamicColor(
        palette = { s -> s.primaryPalette },
        tone = { s -> if (isMonochrome(s)) 90.0 else 30.0 },
        background = { primaryFixedDim },
        secondBackground = { primaryFixed },
        contrast = 4.5,
    )

    val secondaryFixed: DynamicColor = DynamicColor(
        palette = { s -> s.secondaryPalette },
        tone = { s -> if (isMonochrome(s)) 80.0 else 90.0 },
        isBackground = true,
        background = { highestSurface(it) },
        contrast = 1.0,
        toneDeltaPair = { _ ->
            ToneDeltaPair(secondaryFixed, secondaryFixedDim, 10.0, TonePolarity.lighter, true)
        },
    )

    val secondaryFixedDim: DynamicColor = DynamicColor(
        palette = { s -> s.secondaryPalette },
        tone = { s -> if (isMonochrome(s)) 70.0 else 80.0 },
        isBackground = true,
        background = { highestSurface(it) },
        contrast = 1.0,
        toneDeltaPair = { _ ->
            ToneDeltaPair(secondaryFixed, secondaryFixedDim, 10.0, TonePolarity.lighter, true)
        },
    )

    val onSecondaryFixed: DynamicColor = DynamicColor(
        palette = { s -> s.secondaryPalette },
        tone = { _ -> 10.0 },
        background = { secondaryFixedDim },
        secondBackground = { secondaryFixed },
        contrast = 7.0,
    )

    val onSecondaryFixedVariant: DynamicColor = DynamicColor(
        palette = { s -> s.secondaryPalette },
        tone = { s -> if (isMonochrome(s)) 25.0 else 30.0 },
        background = { secondaryFixedDim },
        secondBackground = { secondaryFixed },
        contrast = 4.5,
    )

    val tertiaryFixed: DynamicColor = DynamicColor(
        palette = { s -> s.tertiaryPalette },
        tone = { s -> if (isMonochrome(s)) 40.0 else 90.0 },
        isBackground = true,
        background = { highestSurface(it) },
        contrast = 1.0,
        toneDeltaPair = { _ ->
            ToneDeltaPair(tertiaryFixed, tertiaryFixedDim, 10.0, TonePolarity.lighter, true)
        },
    )

    val tertiaryFixedDim: DynamicColor = DynamicColor(
        palette = { s -> s.tertiaryPalette },
        tone = { s -> if (isMonochrome(s)) 30.0 else 80.0 },
        isBackground = true,
        background = { highestSurface(it) },
        contrast = 1.0,
        toneDeltaPair = { _ ->
            ToneDeltaPair(tertiaryFixed, tertiaryFixedDim, 10.0, TonePolarity.lighter, true)
        },
    )

    val onTertiaryFixed: DynamicColor = DynamicColor(
        palette = { s -> s.tertiaryPalette },
        tone = { s -> if (isMonochrome(s)) 100.0 else 10.0 },
        background = { tertiaryFixedDim },
        secondBackground = { tertiaryFixed },
        contrast = 7.0,
    )

    val onTertiaryFixedVariant: DynamicColor = DynamicColor(
        palette = { s -> s.tertiaryPalette },
        tone = { s -> if (isMonochrome(s)) 90.0 else 30.0 },
        background = { tertiaryFixedDim },
        secondBackground = { tertiaryFixed },
        contrast = 4.5,
    )

    private fun findDesiredChromaByTone(
        hue: Double,
        chroma: Double,
        tone: Double,
        byDecreasingTone: Boolean,
    ): Double {
        var answer = tone

        var closestToChroma = Hct.from(hue, chroma, tone)
        if (closestToChroma.chroma < chroma) {
            var chromaPeak = closestToChroma.chroma
            while (closestToChroma.chroma < chroma) {
                answer += if (byDecreasingTone) -1.0 else 1.0
                val potentialSolution = Hct.from(hue, chroma, answer)
                if (chromaPeak > potentialSolution.chroma) {
                    break
                }
                if (abs(potentialSolution.chroma - chroma) < 0.4) {
                    break
                }

                val potentialDelta = abs(potentialSolution.chroma - chroma)
                val currentDelta = abs(closestToChroma.chroma - chroma)
                if (potentialDelta < currentDelta) {
                    closestToChroma = potentialSolution
                }
                chromaPeak = max(chromaPeak, potentialSolution.chroma)
            }
        }

        return answer
    }
}

// ===========================================================================
// lib/color.dart — styles, scheme, glyph fills, status fills, extensions
// ===========================================================================

/** Port of prism_ui's `enum ColorStyle`. */
enum class ColorStyle {
    vivid,
    tinted,
    soft,
    monochrome;

    internal val variant: Variant
        get() = when (this) {
            vivid, tinted -> Variant.content
            soft -> Variant.tonalSpot
            monochrome -> Variant.monochrome
        }
}

/**
 * The colour role a glyph badge takes its plate from (prism_ui `GlyphTone`,
 * in declaration order: connection, data, settings, system).
 */
enum class GlyphTone { connection, data, settings, system }

/** A plate colour and the ink colour drawn on it, both opaque ARGB. */
typealias GlyphFill = Pair<Int, Int>

/**
 * Port of prism_ui's `GlyphFills`: a plate and the ink on it for each
 * [GlyphTone]. The system pair is `(plate, ink)`.
 */
data class GlyphFills(
    val connection: Pair<Int, Int>,
    val data: Pair<Int, Int>,
    val settings: Pair<Int, Int>,
    val system: Pair<Int, Int>,
) {
    /** `GlyphFills.of(tone)`. */
    fun of(tone: GlyphTone): Pair<Int, Int> = when (tone) {
        GlyphTone.connection -> connection
        GlyphTone.data -> data
        GlyphTone.settings -> settings
        GlyphTone.system -> system
    }
}

/**
 * The solid fill of each status and the content on it (prism_ui
 * `StatusFills`), built as the scheme's [ColorStyle] builds its primary.
 */
data class StatusFills(
    val success: Int,
    val onSuccess: Int,
    val warning: Int,
    val onWarning: Int,
    val error: Int,
    val onError: Int,
)

/**
 * Port of prism_ui's `ColorScheme` (opaque ARGB ints). `dark` replaces
 * Flutter's `brightness`.
 */
data class PrismColorScheme(
    val dark: Boolean,
    val primary: Int,
    val onPrimary: Int,
    val primaryContainer: Int,
    val onPrimaryContainer: Int,
    val primaryFixed: Int,
    val secondary: Int,
    val secondaryContainer: Int,
    val onSecondaryContainer: Int,
    val tertiary: Int,
    val tertiaryContainer: Int,
    val onTertiaryContainer: Int,
    val error: Int,
    val onError: Int,
    val errorContainer: Int,
    val onErrorContainer: Int,
    val surface: Int,
    val onSurface: Int,
    val surfaceBright: Int,
    val surfaceContainerLowest: Int,
    val surfaceContainerLow: Int,
    val surfaceContainer: Int,
    val surfaceContainerHigh: Int,
    val surfaceContainerHighest: Int,
    val onSurfaceVariant: Int,
    val outline: Int,
    val outlineVariant: Int,
    val shadow: Int,
    val scrim: Int,
    val inverseSurface: Int,
    val onInverseSurface: Int,
    val inversePrimary: Int,
    val glyphFills: GlyphFills,
    val statusFills: StatusFills,
)

/**
 * Port of prism_ui's `ColorStyle`-driven [seededColorScheme]. [seedColor] is
 * opaque ARGB (0xFFRRGGBB). Unlike prism_ui, every call builds its own scheme
 * (no cross-call cache): the result is identical, only the cost of the
 * content variant's warmth analysis is paid per call.
 */
fun seededColorScheme(seedColor: Int, dark: Boolean, style: ColorStyle): PrismColorScheme {
    val source = Hct.fromInt(seedColor)
    val scheme = dynamicScheme(source, dark, style)
    val primaryPalette = scheme.primaryPalette
    val container = TonalPalette.of(
        primaryPalette.hue,
        min(primaryPalette.chroma, PRIMARY_CONTAINER_CHROMA),
    )
    val tint: Double? = if (style == ColorStyle.tinted) {
        min(source.chroma / TINT_DIVISOR, MAX_TINT_CHROMA)
    } else {
        null
    }
    fun neutral(role: DynamicColor, maxChroma: Double, darkTone: Double? = null): Int {
        val palette = role.palette(scheme)
        return Hct.from(
            palette.hue,
            tint ?: min(palette.chroma, maxChroma),
            (if (dark) darkTone else null) ?: role.getTone(scheme),
        ).argb
    }
    fun role(color: DynamicColor): Int = color.getArgb(scheme)

    val paperChroma = if (dark) SURFACE_CHROMA else PAPER_CHROMA
    val accent = when (style) {
        ColorStyle.vivid, ColorStyle.tinted -> accent(seedColor, source, dark)
        ColorStyle.soft, ColorStyle.monochrome -> null
    }
    val primaryColor = accent?.primary ?: role(MaterialDynamicColors.primary)
    val onPrimary = accent?.onPrimary ?: role(MaterialDynamicColors.onPrimary)
    return PrismColorScheme(
        dark = dark,
        primary = primaryColor,
        onPrimary = onPrimary,
        primaryContainer = container.get(if (dark) 30 else 90),
        onPrimaryContainer = container.get(if (dark) 90 else 30),
        primaryFixed = role(MaterialDynamicColors.primaryFixed),
        secondary = role(MaterialDynamicColors.secondary),
        secondaryContainer = role(MaterialDynamicColors.secondaryContainer),
        onSecondaryContainer = role(MaterialDynamicColors.onSecondaryContainer),
        tertiary = role(MaterialDynamicColors.tertiary),
        tertiaryContainer = role(MaterialDynamicColors.tertiaryContainer),
        onTertiaryContainer = role(MaterialDynamicColors.onTertiaryContainer),
        error = role(MaterialDynamicColors.error),
        onError = role(MaterialDynamicColors.onError),
        errorContainer = role(MaterialDynamicColors.errorContainer),
        onErrorContainer = role(MaterialDynamicColors.onErrorContainer),
        outline = role(MaterialDynamicColors.outline),
        onSurface = if (dark) {
            MaterialDynamicColors.onSurface.palette(scheme).get(DARK_ON_SURFACE_TONE)
        } else {
            role(MaterialDynamicColors.onSurface)
        },
        onSurfaceVariant = role(MaterialDynamicColors.onSurfaceVariant),
        inverseSurface = role(MaterialDynamicColors.inverseSurface),
        onInverseSurface = role(MaterialDynamicColors.inverseOnSurface),
        inversePrimary = role(MaterialDynamicColors.inversePrimary),
        shadow = role(MaterialDynamicColors.shadow),
        scrim = role(MaterialDynamicColors.scrim),
        surface = neutral(MaterialDynamicColors.surface, paperChroma),
        surfaceBright = neutral(MaterialDynamicColors.surfaceBright, paperChroma),
        surfaceContainerLowest = neutral(MaterialDynamicColors.surfaceContainerLowest, SURFACE_CHROMA),
        surfaceContainerLow = neutral(MaterialDynamicColors.surfaceContainerLow, SURFACE_CHROMA),
        surfaceContainer = neutral(MaterialDynamicColors.surfaceContainer, SURFACE_CHROMA, DARK_CARD_TONE),
        surfaceContainerHigh = neutral(MaterialDynamicColors.surfaceContainerHigh, SURFACE_CHROMA, DARK_BLOCK_TONE),
        surfaceContainerHighest = neutral(MaterialDynamicColors.surfaceContainerHighest, SURFACE_CHROMA, DARK_INSET_TONE),
        outlineVariant = neutral(MaterialDynamicColors.outlineVariant, 4.0),
        glyphFills = glyphFills(source, scheme, primaryColor, onPrimary),
        statusFills = if (accent == null) {
            StatusFills(
                success = STATUS_SUCCESS_PALETTE.get(if (dark) 80 else 40),
                onSuccess = STATUS_SUCCESS_PALETTE.get(if (dark) 20 else 100),
                warning = STATUS_WARNING_PALETTE.get(if (dark) 80 else 40),
                onWarning = STATUS_WARNING_PALETTE.get(if (dark) 20 else 100),
                error = role(MaterialDynamicColors.error),
                onError = role(MaterialDynamicColors.onError),
            )
        } else {
            vividFills(dark)
        },
    )
}

private const val SURFACE_CHROMA = 3.0
private const val PAPER_CHROMA = 1.5
private const val TINT_DIVISOR = 6.0
private const val MAX_TINT_CHROMA = 10.0
private const val PRIMARY_CONTAINER_CHROMA = 48.0

// Green holds a chroma of about 60 at tone 90, which filled a container with
// a vivid slab; error and warning containers sit near 13 to 16 there.
private const val STATUS_CONTAINER_CHROMA = 16.0
private const val DARK_ON_SURFACE_TONE = 97
private const val DARK_CARD_TONE = 15.0
private const val DARK_BLOCK_TONE = 21.0
private const val DARK_INSET_TONE = 27.0
private const val MIN_ACCENT_TONE = 35.0
private const val MAX_ACCENT_TONE = 60.0
private const val DARK_ACCENT_LIFT = 3.0
private const val MIN_DARK_ACCENT_TONE = 50.0
private const val MAX_DARK_ACCENT_TONE = 75.0

private val STATUS_SUCCESS_PALETTE: TonalPalette by lazy {
    TonalPalette.fromHct(Hct.fromInt(0xFF4CAF50.toInt()))
}
private val STATUS_WARNING_PALETTE: TonalPalette by lazy {
    TonalPalette.fromHct(Hct.fromInt(0xFFFF9800.toInt()))
}
private fun containerOf(palette: TonalPalette): TonalPalette =
    TonalPalette.of(palette.hue, min(palette.chroma, STATUS_CONTAINER_CHROMA))

private val STATUS_SUCCESS_CONTAINER_PALETTE: TonalPalette by lazy { containerOf(STATUS_SUCCESS_PALETTE) }
private val STATUS_WARNING_CONTAINER_PALETTE: TonalPalette by lazy { containerOf(STATUS_WARNING_PALETTE) }

private class Accent(val primary: Int, val onPrimary: Int)

private fun accent(seedColor: Int, seed: Hct, dark: Boolean): Accent {
    val tone = if (dark) {
        MathUtils.clampDouble(seed.tone + DARK_ACCENT_LIFT, MIN_DARK_ACCENT_TONE, MAX_DARK_ACCENT_TONE)
    } else {
        MathUtils.clampDouble(seed.tone, MIN_ACCENT_TONE, MAX_ACCENT_TONE)
    }
    return Accent(
        primary = if (tone == seed.tone) seedColor else Hct.from(seed.hue, seed.chroma, tone).argb,
        onPrimary = if (tone <= MAX_ACCENT_TONE) {
            0xFFFFFFFF.toInt()
        } else {
            TonalPalette.of(seed.hue, seed.chroma).get(10)
        },
    )
}

private fun dynamicScheme(source: Hct, dark: Boolean, style: ColorStyle): DynamicScheme =
    when (style) {
        ColorStyle.vivid, ColorStyle.tinted -> DynamicScheme.content(source, dark)
        ColorStyle.soft -> DynamicScheme.tonalSpot(source, dark)
        ColorStyle.monochrome -> DynamicScheme.monochrome(source, dark)
    }

private fun glyphFills(seed: Hct, scheme: DynamicScheme, primary: Int, onPrimary: Int): GlyphFills {
    val black = 0xFF000000.toInt()
    val white = 0xFFFFFFFF.toInt()
    if (scheme.variant == Variant.monochrome) {
        val shift = MathUtils.clampDouble((seed.tone - 50.0) / 10.0, -2.0, 2.0)
        fun shade(light: Double, dark: Double): Pair<Int, Int> =
            Pair(
                Hct.from(seed.hue, 6.0, (if (scheme.isDark) dark else light) + shift).argb,
                if (scheme.isDark) black else white,
            )
        return GlyphFills(
            connection = shade(12.0, 95.0),
            data = shade(29.0, 82.0),
            settings = shade(45.0, 69.0),
            system = shade(58.0, 56.0),
        )
    }

    val main = Hct.fromInt(primary)
    val chroma = MathUtils.clampDouble(main.chroma, 32.0, 100.0)
    val inkTone = if (scheme.variant == Variant.tonalSpot) 20.0 else 10.0
    fun fill(hue: Double, chroma: Double, tone: Double): Pair<Int, Int> =
        Pair(
            Hct.from(hue, chroma, tone).argb,
            if (onPrimary == white) onPrimary else Hct.from(hue, chroma, inkTone).argb,
        )
    fun rotated(offset: Double): Pair<Int, Int> {
        // Dart `%` on doubles, positive divisor: Kotlin `%` can be negative, so wrap it.
        val rawHue = (seed.hue + offset) % 360.0
        val hue = if (rawHue < 0.0) rawHue + 360.0 else rawHue
        val error = scheme.errorPalette.hue
        val rawDistance = (hue - error + 180.0) % 360.0
        val distance = (if (rawDistance < 0.0) rawDistance + 360.0 else rawDistance) - 180.0
        val sign = if (offset > 0.0) 1.0 else if (offset < 0.0) -1.0 else 0.0
        val rawSafe = (error + sign * 45.0) % 360.0
        val safeHue = if (abs(distance) < 35.0) (if (rawSafe < 0.0) rawSafe + 360.0 else rawSafe) else hue
        return fill(safeHue, chroma, main.tone)
    }

    // A near-gray primary needs a tone step to separate it from the neutral.
    val neutralTone = if (main.chroma < 24.0) {
        main.tone + (if (onPrimary == white) -14.0 else 14.0)
    } else {
        main.tone
    }
    return GlyphFills(
        connection = Pair(primary, onPrimary),
        data = rotated(108.0),
        settings = rotated(-60.0),
        system = fill(seed.hue, min(chroma / 4.0, 12.0), neutralTone),
    )
}

private fun vividFills(dark: Boolean): StatusFills {
    fun of(seed: Int): Accent = accent(seed, Hct.fromInt(seed), dark)
    // iOS 27's systemGreen, systemOrange and systemRed.
    val success = of(0xFF34C759.toInt())
    val warning = of(0xFFFF8D28.toInt())
    val error = of(0xFFFF383C.toInt())
    return StatusFills(
        success = success.primary,
        onSuccess = success.onPrimary,
        warning = warning.primary,
        onWarning = warning.onPrimary,
        error = error.primary,
        onError = error.onPrimary,
    )
}

// -- ColorExtension (on every colour) ----------------------------------------

/** `ColorExtension.tone`: the CIE L* of [color]. */
fun tone(color: Int): Double = ColorUtils.lstarFromArgb(color)

/** `ColorExtension.shiftTone(delta)`: re-solve [color]'s HCT at tone + [delta], clamped to 0..100. */
fun shiftTone(color: Int, delta: Double): Int {
    val hct = Hct.fromInt(color)
    return Hct.from(hct.hue, hct.chroma, MathUtils.clampDouble(0.0, 100.0, hct.tone + delta)).argb
}

/** The colour with its alpha replaced (Flutter `withValues(alpha:)`): 0..1 alpha to 0..255. */
fun withAlpha(color: Int, alpha: Double): Int {
    val a = round(MathUtils.clampDouble(0.0, 1.0, alpha) * 255.0).toInt()
    return (a shl 24) or (color and 0x00FFFFFF)
}

/** `#RRGGBB` for an opaque colour (`ColorExtension.hex`); ignores alpha as Flutter's does. */
fun hexOf(color: Int): String {
    val value = color and 0x00FFFFFF
    val red = (value shr 16) and 0xFF
    val green = (value shr 8) and 0xFF
    val blue = value and 0xFF
    return "#%02X%02X%02X".format(red, green, blue)
}

// -- Schedule helpers used by the adapters (accent, chrome, scrims) ----------

/** Tone a fixed status palette takes: light / dark tone. */
private fun scheduleToneOf(palette: TonalPalette, dark: Boolean, light: Int, darkTone: Int): Int =
    palette.get(if (dark) darkTone else light)

/** `ColorExtension.toPureBlack(isPureBlack)` on the dark scheme's surfaces. */
fun PrismColorScheme.toPureBlack(isPureBlack: Boolean): PrismColorScheme {
    if (!isPureBlack || !dark) {
        return this
    }
    val shift = tone(surface)
    fun lower(color: Int): Int = shiftTone(color, -shift)

    return copy(
        surface = 0xFF000000.toInt(),
        surfaceContainerLowest = 0xFF000000.toInt(),
        surfaceContainerLow = lower(surfaceContainerLow),
        surfaceContainer = lower(surfaceContainer),
        surfaceContainerHigh = lower(surfaceContainerHigh),
        surfaceContainerHighest = lower(surfaceContainerHighest),
        surfaceBright = lower(surfaceBright),
    )
}

/** `ColorSchemeExtension.modalScrim`: how far iOS 27 dims behind a sheet, as far as behind an alert. */
val PrismColorScheme.modalScrim: Int get() = alertScrim

/** `ColorSchemeExtension.alertScrim`: scrim black with alpha 0.48 dark / 0.2 light. */
val PrismColorScheme.alertScrim: Int
    get() = withAlpha(scrim, if (dark) 0.48 else 0.2)

/** iOS 27's systemRed, which an alert's destructive action takes. */
val PrismColorScheme.destructive: Int
    get() = if (dark) 0xFFFF4245.toInt() else 0xFFFF383C.toInt()

/** A status tone of the fixed green/orange palettes: light / dark tones. */
private fun PrismColorScheme.toneOf(palette: TonalPalette, light: Int, darkTone: Int): Int =
    scheduleToneOf(palette, dark, light, darkTone)

val PrismColorScheme.success: Int get() = toneOf(STATUS_SUCCESS_PALETTE, 40, 80)
val PrismColorScheme.successFill: Int get() = statusFills.success
val PrismColorScheme.onSuccessFill: Int get() = statusFills.onSuccess
val PrismColorScheme.successContainer: Int get() = toneOf(STATUS_SUCCESS_CONTAINER_PALETTE, 90, 30)
val PrismColorScheme.onSuccessContainer: Int get() = toneOf(STATUS_SUCCESS_PALETTE, 30, 90)

val PrismColorScheme.warning: Int get() = toneOf(STATUS_WARNING_PALETTE, 40, 80)
val PrismColorScheme.warningFill: Int get() = statusFills.warning
val PrismColorScheme.onWarningFill: Int get() = statusFills.onWarning
val PrismColorScheme.warningContainer: Int get() = toneOf(STATUS_WARNING_CONTAINER_PALETTE, 90, 30)
val PrismColorScheme.onWarningContainer: Int get() = toneOf(STATUS_WARNING_PALETTE, 30, 90)

val PrismColorScheme.errorFill: Int get() = statusFills.error
val PrismColorScheme.onErrorFill: Int get() = statusFills.onError

// -- SurfaceExtension / ChromeSurfaceExt / ElevatedSurfaceExt (lib/surface.dart) --

/**
 * Port of prism_ui's `enum SurfaceLevel`: the nesting levels of a screen.
 * Dark mode never steps back down.
 */
enum class SurfaceLevel {
    page,
    card,
    block,
    inset;

    /** `SurfaceLevel.next`. */
    val next: SurfaceLevel
        get() = when (this) {
            page -> card
            card -> block
            block, inset -> inset
        }

    /** `SurfaceLevel.colorOf`. */
    fun colorOf(scheme: PrismColorScheme): Int {
        val dark = scheme.dark
        return when (this) {
            page -> if (dark) scheme.surface else scheme.surfaceContainer
            card -> if (dark) scheme.surfaceContainer else scheme.surfaceBright
            block -> if (dark) scheme.surfaceContainerHigh else scheme.surfaceContainer
            inset -> scheme.surfaceContainerHighest
        }
    }

    companion object {
        /** `SurfaceLevel.floatingOf`: block on dark, card on light. */
        fun floatingOf(scheme: PrismColorScheme): SurfaceLevel = if (scheme.dark) block else card
    }
}

/** `ChromeSurfaceExt.chromeSurface`: what bars and floating chrome paint. */
val PrismColorScheme.chromeSurface: Int
    get() = if (dark) surfaceContainerLow else surfaceContainerHighest

/** `shadowStrengthOf`: what a drop shadow's opacity is multiplied by, as it hardly shows on dark. */
fun shadowStrengthOf(scheme: PrismColorScheme): Double = if (scheme.dark) 3.0 else 1.0

/** `ElevatedSurfaceExt.elevated`: lifts the dark scheme's surfaces one step, as a sheet presents. */
val PrismColorScheme.elevated: PrismColorScheme
    get() {
        if (!dark) {
            return this
        }
        val lift = tone(surfaceContainer) - tone(surface)
        fun raise(color: Int): Int = shiftTone(color, lift)
        return copy(
            surface = surfaceContainer,
            surfaceBright = raise(surfaceBright),
            surfaceContainerLowest = raise(surfaceContainerLowest),
            surfaceContainerLow = raise(surfaceContainerLow),
            surfaceContainer = surfaceContainerHigh,
            surfaceContainerHigh = surfaceContainerHighest,
            surfaceContainerHighest = shiftTone(
                surfaceContainerHighest,
                tone(surfaceContainerHighest) - tone(surfaceContainerHigh),
            ),
        )
    }

// ===========================================================================
// Public colour helpers
// ===========================================================================

/** Small public API over the HCT core. */
object PrismColor {
    /** `Hct.fromInt(argb)`: (hue degrees, chroma, tone/L*). */
    fun hctFrom(argb: Int): Triple<Double, Double, Double> {
        val hct = Hct.fromInt(argb)
        return Triple(hct.hue, hct.chroma, hct.tone)
    }

    /** `Hct.from(hue, chroma, tone).toInt()`: HCT -> opaque ARGB. */
    fun argbFromHct(hue: Double, chroma: Double, tone: Double): Int =
        HctSolver.solveToInt(hue, chroma, tone)

    /** CIE L* (tone) of an ARGB colour. */
    fun lstar(argb: Int): Double = ColorUtils.lstarFromArgb(argb)

    /** Opaque ARGB from 8-bit sRGB components (each clamped to 0..255). */
    fun argbFromRgb(red: Int, green: Int, blue: Int): Int =
        ColorUtils.argbFromRgb(red, green, blue)

    /** sRGB components as floats in 0..1: [r, g, b]. */
    fun rgbComponents(argb: Int): FloatArray = floatArrayOf(
        ColorUtils.redFromArgb(argb) / 255f,
        ColorUtils.greenFromArgb(argb) / 255f,
        ColorUtils.blueFromArgb(argb) / 255f,
    )

    /** The grey sRGB colour whose L* is [tone] (`ColorUtils.argbFromLstar`). */
    fun argbFromLstar(tone: Double): Int = ColorUtils.argbFromLstar(tone)

    // ---- active-scheme role accessors (composable) ----
    @androidx.compose.runtime.Composable @androidx.compose.runtime.ReadOnlyComposable
    fun surfaceLevel(level: SurfaceLevel): androidx.compose.ui.graphics.Color = surfaceLevel(level)

    @androidx.compose.runtime.Composable @androidx.compose.runtime.ReadOnlyComposable
    fun chromeSurface(): androidx.compose.ui.graphics.Color = chromeSurfaceRole()

    @androidx.compose.runtime.Composable @androidx.compose.runtime.ReadOnlyComposable
    fun onSurface(): androidx.compose.ui.graphics.Color = onSurfaceRole()

    @androidx.compose.runtime.Composable @androidx.compose.runtime.ReadOnlyComposable
    fun onSurfaceVariant(): androidx.compose.ui.graphics.Color = onSurfaceVariantRole()

    @androidx.compose.runtime.Composable @androidx.compose.runtime.ReadOnlyComposable
    fun outline(): androidx.compose.ui.graphics.Color = outlineRole()

    @androidx.compose.runtime.Composable @androidx.compose.runtime.ReadOnlyComposable
    fun destructive(): androidx.compose.ui.graphics.Color = destructiveRole()

    @androidx.compose.runtime.Composable @androidx.compose.runtime.ReadOnlyComposable
    fun divider(): androidx.compose.ui.graphics.Color = dividerRole()

    @androidx.compose.runtime.Composable @androidx.compose.runtime.ReadOnlyComposable
    fun glassBorder(): androidx.compose.ui.graphics.Color = glassBorderRole()

    @androidx.compose.runtime.Composable @androidx.compose.runtime.ReadOnlyComposable
    fun glassCard(): androidx.compose.ui.graphics.Color = glassCardRole()

    @androidx.compose.runtime.Composable @androidx.compose.runtime.ReadOnlyComposable
    fun glassRaised(): androidx.compose.ui.graphics.Color = glassRaisedRole()

    @androidx.compose.runtime.Composable @androidx.compose.runtime.ReadOnlyComposable
    fun glassSheet(): androidx.compose.ui.graphics.Color = glassSheetRole()

    @androidx.compose.runtime.Composable @androidx.compose.runtime.ReadOnlyComposable
    fun iconContainer(): androidx.compose.ui.graphics.Color = iconContainerRole()

    @androidx.compose.runtime.Composable @androidx.compose.runtime.ReadOnlyComposable
    fun segmentTrack(): androidx.compose.ui.graphics.Color = segmentTrackRole()

    @androidx.compose.runtime.Composable @androidx.compose.runtime.ReadOnlyComposable
    fun segmentSelected(): androidx.compose.ui.graphics.Color = segmentSelectedRole()

    @androidx.compose.runtime.Composable @androidx.compose.runtime.ReadOnlyComposable
    fun onSegmentSelected(): androidx.compose.ui.graphics.Color = onSegmentSelectedRole()

    @androidx.compose.runtime.Composable @androidx.compose.runtime.ReadOnlyComposable
    fun modalScrim(): androidx.compose.ui.graphics.Color = modalScrimRole()
}

// ---------------------------------------------------------------------------
// Composable-facing roles of the active scheme (the UI reads these)
// ---------------------------------------------------------------------------

/** The resolved prism scheme of the frame (from `LocalPrism`). */
private val activePrism: PrismColorScheme
    @androidx.compose.runtime.Composable
    @androidx.compose.runtime.ReadOnlyComposable
    get() = LocalPrism.current.prism

/** `SurfaceLevel.<level>.colorOf(scheme)` as a Compose colour. */
@androidx.compose.runtime.Composable
@androidx.compose.runtime.ReadOnlyComposable
fun surfaceLevel(level: SurfaceLevel): androidx.compose.ui.graphics.Color =
    androidx.compose.ui.graphics.Color(level.colorOf(LocalPrism.current.prism))

@androidx.compose.runtime.Composable
@androidx.compose.runtime.ReadOnlyComposable
fun chromeSurfaceRole(): androidx.compose.ui.graphics.Color =
    androidx.compose.ui.graphics.Color(LocalPrism.current.prism.chromeSurface)

@androidx.compose.runtime.Composable
@androidx.compose.runtime.ReadOnlyComposable
fun onSurfaceRole(): androidx.compose.ui.graphics.Color =
    androidx.compose.ui.graphics.Color(activePrism.onSurface)

@androidx.compose.runtime.Composable
@androidx.compose.runtime.ReadOnlyComposable
fun onSurfaceVariantRole(): androidx.compose.ui.graphics.Color =
    androidx.compose.ui.graphics.Color(activePrism.onSurfaceVariant)

@androidx.compose.runtime.Composable
@androidx.compose.runtime.ReadOnlyComposable
fun outlineRole(): androidx.compose.ui.graphics.Color =
    androidx.compose.ui.graphics.Color(activePrism.outline)

/** prism_ui `destructive(scrim)`: the alert/destructive role. */
@androidx.compose.runtime.Composable
@androidx.compose.runtime.ReadOnlyComposable
fun destructiveRole(): androidx.compose.ui.graphics.Color =
    androidx.compose.ui.graphics.Color(activePrism.destructive)

/** `SurfaceLevel` divider: outlineVariant, 0.5 dark / 0.35 light (desktop `divider`). */
@androidx.compose.runtime.Composable
@androidx.compose.runtime.ReadOnlyComposable
fun dividerRole(): androidx.compose.ui.graphics.Color {
    val s = activePrism
    return androidx.compose.ui.graphics.Color(s.outlineVariant).copy(alpha = if (s.dark) 0.5f else 0.35f)
}

/** prism_ui glass hairline (`glass_border`): outlineVariant at 0.6. */
@androidx.compose.runtime.Composable
@androidx.compose.runtime.ReadOnlyComposable
fun glassBorderRole(): androidx.compose.ui.graphics.Color =
    androidx.compose.ui.graphics.Color(activePrism.outlineVariant).copy(alpha = 0.6f)

/** prism_ui `glassFillOf`: translucent glass tint for flat (no-shader) glass fills. */
@androidx.compose.runtime.Composable
@androidx.compose.runtime.ReadOnlyComposable
fun glassCardRole(): androidx.compose.ui.graphics.Color {
    val s = activePrism
    val base = if (s.dark) androidx.compose.ui.graphics.Color.White else androidx.compose.ui.graphics.Color.Black
    return base.copy(alpha = 0.13f)
}

/** Raised grouped surface: SurfaceLevel.block. */
@androidx.compose.runtime.Composable
@androidx.compose.runtime.ReadOnlyComposable
fun glassRaisedRole(): androidx.compose.ui.graphics.Color =
    androidx.compose.ui.graphics.Color(SurfaceLevel.block.colorOf(LocalPrism.current.prism))

/** Sheet surface: SurfaceLevel.block tinted toward floating. */
@androidx.compose.runtime.Composable
@androidx.compose.runtime.ReadOnlyComposable
fun glassSheetRole(): androidx.compose.ui.graphics.Color =
    androidx.compose.ui.graphics.Color(SurfaceLevel.floatingOf(LocalPrism.current.prism).colorOf(LocalPrism.current.prism))

/** Icon container fill: inset well (recessed look of a leading glyph). */
@androidx.compose.runtime.Composable
@androidx.compose.runtime.ReadOnlyComposable
fun iconContainerRole(): androidx.compose.ui.graphics.Color =
    androidx.compose.ui.graphics.Color(SurfaceLevel.inset.colorOf(LocalPrism.current.prism))

/** Segmented-control track: the inset level. */
@androidx.compose.runtime.Composable
@androidx.compose.runtime.ReadOnlyComposable
fun segmentTrackRole(): androidx.compose.ui.graphics.Color =
    androidx.compose.ui.graphics.Color(SurfaceLevel.inset.colorOf(LocalPrism.current.prism))

/** Selected segment fill: primary_container (prism_ui segmented control). */
@androidx.compose.runtime.Composable
@androidx.compose.runtime.ReadOnlyComposable
fun segmentSelectedRole(): androidx.compose.ui.graphics.Color =
    androidx.compose.ui.graphics.Color(activePrism.primaryContainer)

/** Ink on the selected segment: on_primary_container. */
@androidx.compose.runtime.Composable
@androidx.compose.runtime.ReadOnlyComposable
fun onSegmentSelectedRole(): androidx.compose.ui.graphics.Color =
    androidx.compose.ui.graphics.Color(activePrism.onPrimaryContainer)

/** Alert modal scrim: 0.48 dark / 0.20 light (`modalScrim`). */
@androidx.compose.runtime.Composable
@androidx.compose.runtime.ReadOnlyComposable
fun modalScrimRole(): androidx.compose.ui.graphics.Color =
    androidx.compose.ui.graphics.Color(activePrism.scrim).copy(alpha = if (activePrism.dark) 0.48f else 0.20f)

// ---------------------------------------------------------------------------
// Accent helpers used by the Android screens (prism_ui roles)
// ---------------------------------------------------------------------------

/** Accent container: primary_container of the scheme (prism_ui tone 30/90). */
@androidx.compose.runtime.Composable
@androidx.compose.runtime.ReadOnlyComposable
fun accentContainer(@Suppress("UNUSED_PARAMETER") accent: androidx.compose.ui.graphics.Color, @Suppress("UNUSED_PARAMETER") on: androidx.compose.ui.graphics.Color): androidx.compose.ui.graphics.Color =
    androidx.compose.ui.graphics.Color(activePrism.primaryContainer)

/** Ink on an accent container: on_primary_container of the scheme. */
@androidx.compose.runtime.Composable
@androidx.compose.runtime.ReadOnlyComposable
fun accentBright(@Suppress("UNUSED_PARAMETER") accent: androidx.compose.ui.graphics.Color): androidx.compose.ui.graphics.Color =
    androidx.compose.ui.graphics.Color(activePrism.onPrimaryContainer)
