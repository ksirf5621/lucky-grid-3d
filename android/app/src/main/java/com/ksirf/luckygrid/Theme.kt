package com.ksirf.luckygrid

import android.os.Build
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialExpressiveTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.MotionScheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp

/**
 * Material 3 Expressive theme. With the Monet accent enabled and the "auto"
 * preset on Android 12+ the palette comes from the user's wallpaper (Material
 * You dynamic color); with a specific preset seed the palette is re-toned
 * around that seed; with the accent off it falls back to the classic warm
 * amber scheme. Older versions get the fallback scheme tinted the same way.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun LuckyTheme(
    accentOn: Boolean = true,
    accentPreset: Int = 5,
    reducedMotion: Boolean = false,
    content: @Composable () -> Unit,
) {
    val context = LocalContext.current
    val scheme = remember(accentOn, accentPreset) {
        if (!accentOn) {
            amberDarkScheme()
        } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S && accentPreset >= ACCENT_PRESET_SEEDS.size - 1) {
            dynamicDarkColorScheme(context)
        } else if (accentPreset in ACCENT_PRESET_SEEDS.indices) {
            seedDarkScheme(ACCENT_PRESET_SEEDS[accentPreset])
        } else {
            fallbackDarkScheme()
        }
    }
    val shapes = remember {
        Shapes(
            extraSmall = RoundedCornerShape(DesignTokens.Radius.xs),
            small = RoundedCornerShape(DesignTokens.Radius.sm),
            medium = RoundedCornerShape(DesignTokens.Radius.md),
            large = RoundedCornerShape(DesignTokens.Radius.lg),
            extraLarge = RoundedCornerShape(DesignTokens.Radius.xl),
        )
    }
    MaterialExpressiveTheme(
        colorScheme = scheme,
        // Reduced motion swaps in the standard scheme (shorter, calmer
        // transitions); the layout never jumps.
        motionScheme = if (reducedMotion) MotionScheme.standard() else MotionScheme.expressive(),
        shapes = shapes,
        typography = luckyTypography(),
    ) {
        val palette = remember(scheme) { BoardPalette(scheme) }
        CompositionLocalProvider(LocalBoardPalette provides palette, content = content)
    }
}

/**
 * Type ladder (DESIGN.md §4): Display 44 · Title 21 · Subtitle 15 · Body 13.5
 * · Label 12.5 · Caption 11.5 · Micro 10.5. The Material type roles are
 * re-toned to the ladder so every component that reads MaterialTheme.typography
 * lands on the same steps as the desktop build.
 */
@Composable
fun luckyTypography(): Typography {
    val base = Typography()
    return remember {
        base.copy(
            displayLarge = base.displayLarge.copy(fontSize = DesignTokens.Type.result.sp, lineHeight = 96.sp, letterSpacing = emSp(-0.02f)),
            headlineLarge = TextStyle(fontSize = DesignTokens.Type.display.sp, lineHeight = 52.sp, fontWeight = FontWeight.Bold, letterSpacing = emSp(-0.022f)),
            headlineMedium = base.headlineMedium.copy(fontSize = DesignTokens.Type.display.sp, lineHeight = 52.sp, fontWeight = FontWeight.Bold, letterSpacing = emSp(-0.022f)),
            headlineSmall = base.headlineSmall.copy(fontSize = DesignTokens.Type.title.sp, lineHeight = 28.sp, fontWeight = FontWeight.Bold, letterSpacing = emSp(0f)),
            titleLarge = base.titleLarge.copy(fontSize = DesignTokens.Type.title.sp, lineHeight = 28.sp, fontWeight = FontWeight.Bold, letterSpacing = emSp(0f)),
            titleMedium = base.titleMedium.copy(fontSize = DesignTokens.Type.subtitle.sp, lineHeight = 22.sp, fontWeight = FontWeight.SemiBold, letterSpacing = emSp(0f)),
            titleSmall = base.titleSmall.copy(fontSize = DesignTokens.Type.subtitle.sp, lineHeight = 20.sp, fontWeight = FontWeight.SemiBold, letterSpacing = emSp(0f)),
            bodyLarge = base.bodyLarge.copy(fontSize = DesignTokens.Type.body.sp, lineHeight = 22.sp, letterSpacing = emSp(0f)),
            bodyMedium = base.bodyMedium.copy(fontSize = DesignTokens.Type.body.sp, lineHeight = 20.sp, letterSpacing = emSp(0f)),
            bodySmall = base.bodySmall.copy(fontSize = DesignTokens.Type.caption.sp, lineHeight = 16.sp, letterSpacing = emSp(0f)),
            labelLarge = base.labelLarge.copy(fontSize = DesignTokens.Type.label.sp, lineHeight = 18.sp, fontWeight = FontWeight.Bold, letterSpacing = emSp(0.02f)),
            labelMedium = base.labelMedium.copy(fontSize = DesignTokens.Type.caption.sp, lineHeight = 16.sp, fontWeight = FontWeight.SemiBold, letterSpacing = emSp(0.02f)),
            labelSmall = base.labelSmall.copy(fontSize = DesignTokens.Type.micro.sp, lineHeight = 14.sp, fontWeight = FontWeight.Bold, letterSpacing = emSp(0.085f)),
        )
    }
}

private fun emSp(v: Float): androidx.compose.ui.unit.TextUnit = (v * DesignTokens.Type.em).sp

/**
 * Design tokens shared with the desktop build (DESIGN.md, `src/design.rs`).
 * The tonal surface ladder is the same neutral ramp in every scheme; only the
 * accent-derived roles (primary, containers, on* colors) change with the
 * seed or the wallpaper, exactly like Material You in the desktop shell.
 */
object DesignTokens {
    object Space {
        val xs = 4.dp
        val sm = 8.dp
        val md = 12.dp
        val lg = 16.dp
        val xl = 24.dp
    }

    object Radius {
        val xs = 8.dp
        val sm = 12.dp
        val md = 20.dp
        val lg = 28.dp
        val xl = 34.dp
    }

    /** Tonal surfaces (DESIGN.md §3): lowest · low · container · high · highest. */
    object Surface {
        val lowest = Color(0xFF0F0E0F)
        val low = Color(0xFF151414)
        val container = Color(0xFF1A1919)
        val high = Color(0xFF201F1F)
        val highest = Color(0xFF292728)
    }

    /** Ink roles on tonal surfaces. */
    object Ink {
        val primary = Color(0xFFF1F0EC)
        val secondary = Color(0xFFC2C1BC)
        val muted = Color(0xFF93918D)
        val danger = Color(0xFFFA8F8A)
    }

    /** Type ladder, in sp. Result is the base size for one-digit numbers. */
    object Type {
        const val display = 44f
        const val result = 88f
        const val title = 21f
        const val subtitle = 15f
        const val body = 13.5f
        const val label = 12.5f
        const val caption = 11.5f
        const val micro = 10.5f
        const val em = 12f
    }

    object Size {
        val primaryHeight = 56.dp
        val secondaryHeight = 48.dp
        val chipHeight = 36.dp
        val colourChip = 36.dp
        val iconContainer = 36.dp
        val switchWidth = 52.dp
        val switchHeight = 32.dp
        val row = 64.dp
    }

    object Scrim {
        const val sheet = 0.36f
    }

    object Motion {
        /** Expressive spring (response 0.42, damping 0.55) for pops. */
        const val popStiffness = 380f
        const val popDamping = 0.55f
    }
}

/** Classic warm amber scheme: the original look when the accent feature is off. */
private fun amberDarkScheme(): ColorScheme = darkColorScheme(
    primary = Color(0xFFF4B45F),
    onPrimary = Color(0xFF2B1B05),
    primaryContainer = Color(0xFF5C4218),
    onPrimaryContainer = Color(0xFFFFE2C0),
    secondary = Color(0xFFD8C2A0),
    onSecondary = Color(0xFF3A2E1B),
    secondaryContainer = Color(0xFF514332),
    onSecondaryContainer = Color(0xFFF5E2C8),
    tertiary = Color(0xFFC9C2B0),
    onTertiary = Color(0xFF322F25),
    tertiaryContainer = Color(0xFF494638),
    onTertiaryContainer = Color(0xFFE6E0CE),
    background = DesignTokens.Surface.low,
    onBackground = DesignTokens.Ink.primary,
    surface = DesignTokens.Surface.low,
    onSurface = DesignTokens.Ink.primary,
    surfaceVariant = DesignTokens.Surface.highest,
    onSurfaceVariant = DesignTokens.Ink.secondary,
    outline = DesignTokens.Ink.muted,
    outlineVariant = DesignTokens.Surface.highest,
    surfaceContainerLowest = DesignTokens.Surface.lowest,
    surfaceContainerLow = DesignTokens.Surface.low,
    surfaceContainer = DesignTokens.Surface.container,
    surfaceContainerHigh = DesignTokens.Surface.high,
    surfaceContainerHighest = DesignTokens.Surface.highest,
    surfaceDim = DesignTokens.Surface.lowest,
    surfaceBright = DesignTokens.Surface.highest,
    error = DesignTokens.Ink.danger,
    inverseSurface = DesignTokens.Ink.primary,
    inverseOnSurface = DesignTokens.Surface.low,
)

/** Scheme re-toned around a Monet-derived seed colour. */
private fun seedDarkScheme(seed: Long): ColorScheme {
    val p = monetAccentFromSeed(seed)
    val hsl = rgbToHsl(floatArrayOf(p.red, p.green, p.blue))
    val h = hsl[0]
    val onP = hslToRgb(h, 0.35f, 0.14f)
    val pContainer = accentContainer(p, DesignTokens.Surface.high)
    val onPContainer = accentBright(p)
    val sec = hslToRgb(h + 0.04f, 0.30f, 0.74f)
    val onSec = hslToRgb(h, 0.30f, 0.22f)
    val secCont = hslToRgb(h, 0.28f, 0.32f)
    val onSecCont = hslToRgb(h, 0.35f, 0.90f)
    val ter = hslToRgb(h + 0.10f, 0.30f, 0.70f)
    val onTer = hslToRgb(h + 0.10f, 0.30f, 0.20f)
    val terCont = hslToRgb(h + 0.10f, 0.28f, 0.32f)
    val onTerCont = hslToRgb(h + 0.10f, 0.35f, 0.88f)
    fun c(a: FloatArray, alpha: Float = 1f) = Color(a[0], a[1], a[2], alpha)
    return fallbackDarkScheme().copy(
        primary = p,
        onPrimary = c(onP),
        primaryContainer = pContainer,
        onPrimaryContainer = onPContainer,
        secondary = c(sec),
        onSecondary = c(onSec),
        secondaryContainer = c(secCont),
        onSecondaryContainer = c(onSecCont),
        tertiary = c(ter),
        onTertiary = c(onTer),
        tertiaryContainer = c(terCont),
        onTertiaryContainer = c(onTerCont),
        error = DesignTokens.Ink.danger,
    )
}

/** Accent container: the accent mixed 42 % into the raised surface (DESIGN.md §8). */
fun accentContainer(accent: Color, on: Color): Color = lerp(on, accent, 0.42f)

/** Accent ink: the accent brightened by 6 % for text on accent containers. */
fun accentBright(accent: Color): Color {
    fun up(c: Float) = (c + (1f - c) * 0.06f).coerceAtMost(1f)
    return Color(up(accent.red), up(accent.green), up(accent.blue), accent.alpha)
}

private fun fallbackDarkScheme(): ColorScheme = darkColorScheme(
    primary = Color(0xFFD0BCFF),
    onPrimary = Color(0xFF381E72),
    primaryContainer = Color(0xFF4F378B),
    onPrimaryContainer = Color(0xFFEADDFF),
    secondary = Color(0xFFCCC2DC),
    onSecondary = Color(0xFF332D41),
    secondaryContainer = Color(0xFF4A4458),
    onSecondaryContainer = Color(0xFFE8DEF8),
    tertiary = Color(0xFFEFB8C8),
    onTertiary = Color(0xFF492532),
    tertiaryContainer = Color(0xFF633B48),
    onTertiaryContainer = Color(0xFFFFD8E4),
    background = DesignTokens.Surface.low,
    onBackground = DesignTokens.Ink.primary,
    surface = DesignTokens.Surface.low,
    onSurface = DesignTokens.Ink.primary,
    surfaceVariant = DesignTokens.Surface.highest,
    onSurfaceVariant = DesignTokens.Ink.secondary,
    outline = DesignTokens.Ink.muted,
    outlineVariant = DesignTokens.Surface.highest,
    surfaceContainerLowest = DesignTokens.Surface.lowest,
    surfaceContainerLow = DesignTokens.Surface.low,
    surfaceContainer = DesignTokens.Surface.container,
    surfaceContainerHigh = DesignTokens.Surface.high,
    surfaceContainerHighest = DesignTokens.Surface.highest,
    surfaceDim = DesignTokens.Surface.lowest,
    surfaceBright = DesignTokens.Surface.highest,
    error = DesignTokens.Ink.danger,
    inverseSurface = DesignTokens.Ink.primary,
    inverseOnSurface = DesignTokens.Surface.low,
)

/**
 * Board colors derived from the Material color roles so the 3D board follows
 * the wallpaper palette on Android 12+ without any hard-coded hues.
 */
data class BoardPalette(
    val bgTop: Color,
    val bgBottom: Color,
    val stageTint: Color,
    val boardTop: Color,
    val boardSide: Color,
    val boardRim: Color,
    val shadow: Color,
    val tileTops: List<Color>,
    val tileSides: List<Color>,
    val number: Color,
    val numberDrawn: Color,
    val drawnTile: Color,
    val drawnTileSide: Color,
    val selectedTop: Color,
    val selectedSide: Color,
    val onSelected: Color,
    val rollingTop: Color,
    val rollingSide: Color,
    val onRolling: Color,
    val haloPrimary: Color,
    val haloSecondary: Color,
    val mote: Color,
) {
    constructor(s: ColorScheme) : this(
        bgTop = s.surfaceContainerLow,
        bgBottom = s.surfaceContainerLowest,
        stageTint = s.primary,
        boardTop = lerp(s.surfaceContainerHigh, s.surfaceContainerHighest, 0.45f),
        boardSide = lerp(s.surfaceContainerLow, s.surfaceContainer, 0.6f),
        boardRim = lerp(s.outlineVariant, s.surfaceContainerHighest, 0.45f),
        shadow = s.surfaceContainerLowest,
        tileTops = listOf(
            lerp(s.surfaceContainerHighest, s.primary, 0.06f),
            lerp(s.surfaceContainerHighest, s.secondary, 0.08f),
            lerp(s.surfaceContainerHighest, s.tertiary, 0.07f),
            lerp(s.surfaceContainerHighest, s.primary, 0.11f),
            lerp(s.surfaceContainerHighest, s.secondary, 0.12f),
        ),
        tileSides = listOf(0.06f, 0.08f, 0.07f, 0.11f, 0.12f).map { a ->
            val top = when (a) {
                0.06f -> lerp(s.surfaceContainerHighest, s.primary, 0.06f)
                0.08f -> lerp(s.surfaceContainerHighest, s.secondary, 0.08f)
                0.07f -> lerp(s.surfaceContainerHighest, s.tertiary, 0.07f)
                0.11f -> lerp(s.surfaceContainerHighest, s.primary, 0.11f)
                else -> lerp(s.surfaceContainerHighest, s.secondary, 0.12f)
            }
            lerp(top, s.surfaceContainerLowest, 0.42f)
        },
        number = s.onSurface,
        // already-drawn numbers: a muted neutral so the free numbers pop
        numberDrawn = lerp(s.onSurfaceVariant, s.surfaceContainerHighest, 0.35f),
        drawnTile = lerp(s.surfaceContainerHighest, s.surfaceContainerLowest, 0.55f),
        drawnTileSide = lerp(s.surfaceContainerLow, s.surfaceContainerLowest, 0.52f),
        selectedTop = s.primary,
        selectedSide = lerp(s.primary, s.surfaceContainerLowest, 0.32f),
        onSelected = s.onPrimary,
        rollingTop = s.tertiary,
        rollingSide = lerp(s.tertiary, s.surfaceContainerLowest, 0.32f),
        onRolling = s.onTertiary,
        haloPrimary = s.primary,
        haloSecondary = s.tertiary,
        mote = lerp(s.primary, s.onSurface, 0.2f),
    )
}

val LocalBoardPalette = staticCompositionLocalOf<BoardPalette> {
    BoardPalette(fallbackDarkScheme())
}

/** Convenience accessor mirroring MaterialTheme.colorScheme. */
val MaterialTheme.boardPalette: BoardPalette
    @Composable get() = LocalBoardPalette.current


/**
 * Accent presets (same seeds as the desktop build). Index 5 is "auto / Monet":
 * on Android 12+ the palette follows the wallpaper through Material You, and
 * on older versions it rotates from a small set of hues. Derived accents use
 * the same Monet-style tonal rules as the desktop build: keep the hue, clamp
 * the saturation into the soft Material 3 range and lift the tone so the
 * colour works as a dark-theme primary.
 */
val ACCENT_PRESET_SEEDS: List<Long> = listOf(
    0xf4b45fL, // amber (classic)
    0x4f8cffL, // blue
    0x3fbf8aL, // green
    0x9b78ffL, // violet
    0xf25f8cL, // rose
    -1L,       // auto / Monet
)

val ACCENT_PRESET_NAMES: List<String> = listOf("琥珀", "湛蓝", "翠绿", "紫罗兰", "玫瑰", "自动 / Monet")

fun rgbToHsl(c: FloatArray): FloatArray {
    val r = c[0]; val g = c[1]; val b = c[2]
    val mx = maxOf(r, g, b); val mn = minOf(r, g, b)
    val l = (mx + mn) * 0.5f
    val d = mx - mn
    if (d < 1e-6f) return floatArrayOf(0f, 0f, l)
    val s = if (l < 0.5f) d / (mx + mn).coerceAtLeast(1e-6f) else d / (2f - mx - mn).coerceAtLeast(1e-6f)
    val h = when (mx) {
        r -> ((g - b) / d).mod(6f)
        g -> (b - r) / d + 2f
        else -> (r - g) / d + 4f
    } / 6f
    return floatArrayOf(h.mod(1f), s, l)
}

fun hslToRgb(h: Float, s: Float, l: Float): FloatArray {
    val hh = h.mod(1f) * 6f
    val c = (1f - kotlin.math.abs(2f * l - 1f)) * s
    val x = c * (1f - kotlin.math.abs(hh % 2f - 1f))
    val m = l - c * 0.5f
    val (r, g, b) = when (hh.toInt()) {
        0 -> Triple(c, x, 0f)
        1 -> Triple(x, c, 0f)
        2 -> Triple(0f, c, x)
        3 -> Triple(0f, x, c)
        4 -> Triple(x, 0f, c)
        else -> Triple(c, 0f, x)
    }
    return floatArrayOf((r + m).coerceIn(0f, 1f), (g + m).coerceIn(0f, 1f), (b + m).coerceIn(0f, 1f))
}

/** Monet-style accent derivation from a 24-bit seed (mirrors the desktop build). */
fun monetAccentFromSeed(seed: Long): Color {
    val r = ((seed shr 16) and 0xff) / 255f
    val g = ((seed shr 8) and 0xff) / 255f
    val b = (seed and 0xff) / 255f
    val hsl = rgbToHsl(floatArrayOf(r, g, b))
    val h = hsl[0]; val s = hsl[1]; val l = hsl[2]
    val sat = s.coerceIn(0.42f, 0.72f) * 0.92f
    val light = if (l < 0.5f) 0.66f else 0.74f
    var out = hslToRgb(h + 0.012f, sat, light)
    val hsl2 = rgbToHsl(out)
    if (hsl2[2] < 0.50f || hsl2[2] > 0.86f) {
        out = hslToRgb(h, maxOf(hsl2[1], 0.4f), light.coerceIn(0.60f, 0.78f))
    }
    return Color(out[0], out[1], out[2])
}
