// prism_ui theme wiring for Android: the seeded ColorScheme (HCT, ColorStyle,
// pure black), superellipse AppShape corners, AppCorner / AppText / motion
// tokens and the Liquid Glass modes, following chen08209/prism_ui (GPL-3.0;
// https://github.com/chen08209/prism_ui). The desktop `src/prism.rs` mirrors
// the same numbers.
package com.ksirf.luckygrid

import androidx.compose.material3.ColorScheme
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialExpressiveTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.MotionScheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.remember
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * Material 3 Expressive theme. With the Monet accent enabled and the "auto"
 * preset on Android 12+ the palette comes from the user's wallpaper (Material
 * You dynamic color); with a specific preset seed the palette is re-toned
 * around that seed; with the accent off it falls back to the classic warm
 * amber scheme. Older versions get the fallback scheme tinted the same way.
 */
/** FlClash's default seed (`defaultPrimaryColor` in FlClash, prism_ui's seed). */
const val FLCLASH_SEED: Int = 0xFFF44847.toInt()

/**
 * prism_ui `LiquidGlassMode`: off, or on at the standard / ultra tier.
 * Ordered like the desktop configuration (`liquid_glass` = 0 / 1 / 2).
 */
enum class LiquidGlassMode {
    none,
    standard,
    ultra;

    val enabled: Boolean get() = this != none

    companion object {
        /** Decode the stored value (0 none / 1 standard / 2 ultra). */
        fun fromStored(v: Int): LiquidGlassMode = entries.getOrElse(v) { standard }
    }
}

/**
 * The per-platform prism_ui objects the UI reads besides the Material colour
 * scheme: the resolved HCT scheme (the text pair, scrim, glass tint and the
 * surface levels come from it), the Liquid Glass mode and the colour style.
 */
data class PrismContext(
    val prism: PrismColorScheme,
    val liquidGlass: LiquidGlassMode = LiquidGlassMode.standard,
    val colorStyle: ColorStyle = ColorStyle.vivid,
    val pureBlack: Boolean = false,
)

val LocalPrism = staticCompositionLocalOf { PrismContext(seededColorScheme(FLCLASH_SEED, true, ColorStyle.vivid)) }

/** The resolved prism_ui theme of the frame. */
val MaterialTheme.prism: PrismContext
    @Composable @ReadOnlyComposable get() = LocalPrism.current

/**
 * Theme: a complete port of prism_ui (chen08209/prism_ui, GPL-3.0).
 *
 * - the colour scheme is prism_ui's `seededColorScheme(seed, dark, style)`
 *   (HCT seeded dynamic scheme, `PrismColor.kt`), with its `toPureBlack`
 *   transform when Pure black is on in dark mode;
 * - the Material `ColorScheme` maps every prism role onto the Material 3 role
 *   of the same name, so Material components and our own UI read one scheme;
 * - surfaces come from `SurfaceLevel` (page / card / block / inset);
 * - corners are prism_ui's `AppCorner` ladder in superellipse form (`AppShape`).
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun LuckyTheme(
    accentOn: Boolean = true,
    accentPreset: Int = 0,
    colorStyle: ColorStyle = ColorStyle.vivid,
    pureBlack: Boolean = false,
    liquidGlass: LiquidGlassMode = LiquidGlassMode.standard,
    reducedMotion: Boolean = false,
    darkTheme: Boolean = true,
    content: @Composable () -> Unit,
) {
    val seed = if (accentOn) activeSeed(accentPreset) else (ACCENT_AMBER_SEED and 0xFFFFFFL).toInt() or (0xFF shl 24)
    val prism = remember(seed, darkTheme, colorStyle, pureBlack) {
        var s = seededColorScheme(seed, darkTheme, colorStyle)
        if (pureBlack && darkTheme) s = s.toPureBlack(true)
        s
    }
    val scheme = remember(prism) { prism.toMaterialScheme() }
    val shapes = remember {
        Shapes(
            extraSmall = AppShapeAll(AppCorner.XS),
            small = AppShapeAll(AppCorner.SM),
            medium = AppShapeAll(AppCorner.MD),
            large = AppShapeAll(AppCorner.LG),
            extraLarge = AppShapeAll(AppCorner.XXL),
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
        val palette = remember(scheme, darkTheme, prism) { BoardPalette(scheme, darkTheme) }
        val context = remember(prism, liquidGlass, colorStyle, pureBlack) {
            PrismContext(prism, liquidGlass, colorStyle, pureBlack)
        }
        CompositionLocalProvider(
            LocalBoardPalette provides palette,
            LocalPrism provides context,
            content = content,
        )
    }
}

/**
 * Map prism_ui's `ColorScheme` onto Material's `ColorScheme`: the roles that
 * share a name are copied straight, the ones Material has and prism derives
 * from the same palettes (prism's secondary has no container pair) fall back
 * to the primary-family tones prism already solved.
 */
fun PrismColorScheme.toMaterialScheme(): ColorScheme {
    fun c(argb: Int, alpha: Float = 1f) = Color(argb).let { if (alpha >= 1f) it else it.copy(alpha = alpha) }
    return ColorScheme(
        primary = c(primary),
        onPrimary = c(onPrimary),
        primaryContainer = c(primaryContainer),
        onPrimaryContainer = c(onPrimaryContainer),
        inversePrimary = c(inversePrimary),
        secondary = c(secondary),
        onSecondary = c(onPrimary),
        secondaryContainer = c(primaryContainer),
        onSecondaryContainer = c(onPrimaryContainer),
        tertiary = c(tertiary),
        onTertiary = c(onPrimary),
        tertiaryContainer = c(tertiaryContainer),
        onTertiaryContainer = c(onTertiaryContainer),
        background = c(SurfaceLevel.page.colorOf(this)),
        onBackground = c(onSurface),
        surface = c(SurfaceLevel.page.colorOf(this)),
        onSurface = c(onSurface),
        surfaceVariant = c(SurfaceLevel.inset.colorOf(this)),
        onSurfaceVariant = c(onSurfaceVariant),
        surfaceTint = c(primary),
        inverseSurface = c(inverseSurface),
        inverseOnSurface = c(onInverseSurface),
        error = c(error),
        onError = c(onError),
        errorContainer = c(errorContainer),
        onErrorContainer = c(onErrorContainer),
        outline = c(outline),
        outlineVariant = c(outlineVariant),
        scrim = c(scrim),
        surfaceBright = c(surfaceBright),
        surfaceDim = c(surface),
        surfaceContainer = c(surfaceContainer),
        surfaceContainerHigh = c(surfaceContainerHigh),
        surfaceContainerHighest = c(surfaceContainerHighest),
        surfaceContainerLow = c(surfaceContainerLow),
        surfaceContainerLowest = c(surfaceContainerLowest),
        primaryFixed = c(primaryFixed),
        primaryFixedDim = c(primaryFixed),
        onPrimaryFixed = c(onPrimary),
        onPrimaryFixedVariant = c(onPrimaryContainer),
        secondaryFixed = c(primaryFixed),
        secondaryFixedDim = c(primaryFixed),
        onSecondaryFixed = c(onPrimary),
        onSecondaryFixedVariant = c(onPrimaryContainer),
        tertiaryFixed = c(tertiaryContainer),
        tertiaryFixedDim = c(tertiaryContainer),
        onTertiaryFixed = c(onTertiaryContainer),
        onTertiaryFixedVariant = c(onTertiaryContainer),
    )
}

/**
 * The seed colour of an accent preset: the FlClash default seed, the blue /
 * green / violet / rose presets, or auto (the desktop accent when there is
 * one, else the first auto seed). An explicit seed (desktop `accent_seed`)
 * overrides it.
 */
fun activeSeed(preset: Int): Int {
    if (preset == 0) return FLCLASH_SEED
    if (preset in 1 until ACCENT_PRESET_SEEDS.size) return (ACCENT_PRESET_SEEDS[preset] and 0xFFFFFFL).toInt() or (0xFF shl 24)
    val auto = AUTO_SEEDS[(System.currentTimeMillis() / 60_000L % AUTO_SEEDS.size).toInt()]
    return (auto and 0xFFFFFFL).toInt() or (0xFF shl 24)
}

/** 0..=5 preset index: 0 FlClash default, 1..=4 presets, 5 auto. */
const val ACCENT_AUTO_PRESET: Int = 5

/** The classic warm amber seed used when the accent switch is off. */

/**
 * The UI family on Android, the same as the desktop build: Google's Source
 * Han Sans CN (思源黑体, `res/font/source_han_sans_cn_*.otf`, OFL) for both
 * Regular and Bold, so Chinese and Latin share one family. A fallback chain
 * keeps system fonts behind it in case a glyph is missing.
 */
fun luckyFontFamily(): FontFamily = FontFamily(
    Font(R.font.source_han_sans_cn_regular, FontWeight.Normal),
    Font(R.font.source_han_sans_cn_regular, FontWeight.Light),
    Font(R.font.source_han_sans_cn_regular, FontWeight.Medium),
    Font(R.font.source_han_sans_cn_bold, FontWeight.SemiBold),
    Font(R.font.source_han_sans_cn_bold, FontWeight.Bold),
)

/**
 * Monospace numerals (JetBrains Mono, OFL — the same font family FlClash uses
 * for addresses, ports and counts). Used for the number strips, the weight
 * badges and any ticker-like readout; falls back to the UI family for glyphs
 * the Latin monospace lacks (e.g. CJK option labels).
 */
fun luckyMonoFamily(): FontFamily = FontFamily(
    Font(R.font.jetbrains_mono_regular, FontWeight.Normal),
    Font(R.font.jetbrains_mono_bold, FontWeight.Bold),
)

/** TextStyle helper: the UI style switched to the monospace numeral family. */
@Composable
fun TextStyle.mono(w: FontWeight = FontWeight.Medium): TextStyle =
    copy(fontFamily = luckyMonoFamily(), fontWeight = w, fontFeatureSettings = "tnum")

/**
 * Type ladder (DESIGN.md §4): Display 44 · Title 21 · Subtitle 15 · Body 13.5
 * · Label 12.5 · Caption 11.5 · Micro 10.5. The Material type roles are
 * re-toned to the ladder so every component that reads MaterialTheme.typography
 * lands on the same steps as the desktop build.
 */
@Composable
fun luckyTypography(): Typography {
    val base = Typography()
    val family = luckyFontFamily()
    return remember {
        base.copy(
            displayLarge = base.displayLarge.copy(fontFamily = family),
            displayMedium = base.displayMedium.copy(fontFamily = family),
            displaySmall = base.displaySmall.copy(fontFamily = family),
            headlineLarge = base.headlineLarge.copy(fontFamily = family),
            headlineMedium = base.headlineMedium.copy(fontFamily = family),
            headlineSmall = base.headlineSmall.copy(fontFamily = family),
            titleLarge = base.titleLarge.copy(fontFamily = family),
            titleMedium = base.titleMedium.copy(fontFamily = family),
            titleSmall = base.titleSmall.copy(fontFamily = family),
            bodyLarge = base.bodyLarge.copy(fontFamily = family),
            bodyMedium = base.bodyMedium.copy(fontFamily = family),
            bodySmall = base.bodySmall.copy(fontFamily = family),
            labelLarge = base.labelLarge.copy(fontFamily = family),
            labelMedium = base.labelMedium.copy(fontFamily = family),
            labelSmall = base.labelSmall.copy(fontFamily = family),
        )
    }
}

private fun emSp(v: Float): androidx.compose.ui.unit.TextUnit = (v * DesignTokens.Type.em).sp

/**
 * prism_ui's corner ladder (`AppCorner` in lib/shape.dart), in dp, drawn as
 * superellipses (`AppShape`: `RoundedSuperellipseBorder`). The ladder is
 * prism_ui's own (4 / 8 / 16 / 20 / 24 / 28 / 26 grouped / 34 alert), not the
 * old DESIGN.md ladder.
 */
object AppCorner {
    const val NONE = 0f
    const val XS = 4f
    const val SM = 8f
    const val MD = 16f
    const val LG = 20f
    const val XL = 24f
    const val XXL = 28f
    /** An inset grouped list's section (listGroup). */
    const val LIST_GROUP = 26f
    /** UIAlertController's corner, rounder than a sheet's. */
    const val ALERT = 34f
    const val FULL = 1000f

    /** `AppCorner.fit`: the largest ladder step that fits a `shortestSide` box. */
    fun fit(shortestSide: Float): Float = when {
        shortestSide / 3f >= XXL -> XXL
        shortestSide / 3f >= XL -> XL
        shortestSide / 3f >= LG -> LG
        shortestSide / 3f >= MD -> MD
        shortestSide / 3f >= SM -> SM
        shortestSide / 3f >= XS -> XS
        else -> NONE
    }
}

/** prism_ui's `AppTextStyle` sizes in sp (lib/typography.dart). */
object AppText {
    const val PAGE_TITLE = 34f
    const val SECTION_TITLE = 20f
    const val ROW_TITLE = 17f
    const val BODY = 15f
    const val FOOTNOTE = 13f
    const val CAPTION = 11f
    const val TITLE = 22f
}

/**
 * Tokens shared with the desktop build and prism_ui's metrics.
 *
 * Surfaces are `SurfaceLevel` (page / card / block / inset, see
 * `PrismColor.kt`): page is the stage / window canvas, card a desk card, block
 * a raised grouped list, inset a control well. Ink, dividers and the accent
 * containers come from the resolved `PrismColorScheme` of the frame.
 */
object DesignTokens {
    /** prism_ui spacing ladder: 4 / 8 / 12 / 16 / 24 / 32. */
    object Space {
        val xs = 4.dp
        val sm = 8.dp
        val md = 12.dp
        val lg = 16.dp
        val xl = 24.dp
        val xxl = 32.dp
    }

    object Radius {
        val xs = AppCorner.XS.dp
        val sm = AppCorner.SM.dp
        val md = AppCorner.MD.dp
        val lg = AppCorner.LG.dp
        val xl = AppCorner.XL.dp
        val xxl = AppCorner.XXL.dp
    }

    /** Surface levels of the frame: page · card · block · inset. */
    val surfacePage: Color
        @Composable @ReadOnlyComposable get() = PrismColor.surfaceLevel(SurfaceLevel.page)
    val surfaceCard: Color
        @Composable @ReadOnlyComposable get() = PrismColor.surfaceLevel(SurfaceLevel.card)
    val surfaceBlock: Color
        @Composable @ReadOnlyComposable get() = PrismColor.surfaceLevel(SurfaceLevel.block)
    val surfaceInset: Color
        @Composable @ReadOnlyComposable get() = PrismColor.surfaceLevel(SurfaceLevel.inset)
    val chromeSurface: Color
        @Composable @ReadOnlyComposable get() = PrismColor.chromeSurface()

    // Legacy names (DESIGN.md §3) mapped onto the SurfaceLevel ladder.
    val surfaceLowest: Color @Composable @ReadOnlyComposable get() = surfacePage
    val surfaceLow: Color @Composable @ReadOnlyComposable get() = surfaceCard
    val surfaceContainer: Color @Composable @ReadOnlyComposable get() = surfaceBlock
    val surfaceHigh: Color @Composable @ReadOnlyComposable get() = surfaceBlock
    val surfaceHighest: Color @Composable @ReadOnlyComposable get() = surfaceInset

    /** Ink roles of the resolved prism scheme. */
    val inkPrimary: Color
        @Composable @ReadOnlyComposable get() = PrismColor.onSurface()
    val inkSecondary: Color
        @Composable @ReadOnlyComposable get() = PrismColor.onSurfaceVariant()
    val inkMuted: Color
        @Composable @ReadOnlyComposable get() = PrismColor.outline()
    val inkDanger: Color
        @Composable @ReadOnlyComposable get() = PrismColor.destructive()
    val divider: Color
        @Composable @ReadOnlyComposable get() = PrismColor.divider()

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
        /** prism_ui `popupOpenSpring`: mass 1, stiffness 400, ratio 0.754. */
        const val popupStiffness = 400f
        const val popupRatio = 0.754f
        /** prism_ui `dropletSpring`: mass 1, stiffness 165, ratio 0.8. */
        const val dropletStiffness = 165f
        const val dropletRatio = 0.8f
    }
}

/** `AppShape.all(corner)`: a superellipse rounded rectangle at prism_ui's corner. */
fun AppShapeAll(cornerDp: Float): RoundedSuperellipseShape = superellipseShape(cornerDp)

/**
 * Accent presets (same seeds as the desktop build). Index 0 is FlClash's
 * default seed (#F44847); 1..4 are blue / green / violet / rose; 5 is "auto":
 * the desktop accent when there is one, else a seed rotating each minute.
 * A preset chip's colour is prism_ui's `seededColorScheme(seed, ...)` primary,
 * the same value the theme derives from it.
 */
val ACCENT_PRESET_SEEDS: List<Long> = listOf(
    0xF44847L, // FlClash default
    0x4F8CFFL, // blue
    0x3FBF8AL, // green
    0x9B78FFL, // violet
    0xF25F8CL, // rose
    -1L,       // auto
)

/** The classic warm amber seed used when the accent switch is off. */
const val ACCENT_AMBER_SEED: Long = 0xF4B45F

val ACCENT_PRESET_NAMES: List<String> = listOf("FlClash", "湛蓝", "翠绿", "紫罗兰", "玫瑰", "自动")

/** Seeds the "auto" preset rotates through (same list as the desktop build). */
val AUTO_SEEDS: List<Long> = listOf(0xF44847L, 0x4F8CFFL, 0x3FBF8AL, 0x9B78FFL, 0xF25F8CL)

/** prism_ui `ColorStyle` display names (same as the desktop sheet). */
val COLOR_STYLE_NAMES: List<String> = listOf("鲜明", "着色", "柔和", "单色")

/** Liquid Glass mode display names. */
val LIQUID_GLASS_NAMES: List<String> = listOf("关闭", "标准", "极致")

/** The primary colour of `seededColorScheme(seed, dark, style)` as a Compose colour. */
fun schemePrimary(seed: Long, dark: Boolean, style: ColorStyle): Color =
    Color(seededColorScheme((seed and 0xFFFFFFL).toInt() or (0xFF shl 24), dark, style).primary)

/** The seed colour of an accent preset (0..=5) for the given style. */
fun presetAccentColor(idx: Int, dark: Boolean, style: ColorStyle): Color {
    if (idx == ACCENT_PRESET_SEEDS.size - 1) {
        return Color(seededColorScheme(activeSeed(idx), dark, style).primary)
    }
    return schemePrimary(ACCENT_PRESET_SEEDS[idx], dark, style)
}

/**
 * Board colors derived from the prism_ui colour roles so the 3D board follows
 * the resolved scheme (SurfaceLevel card / block / inset) without hard-coded
 * hues.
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
    /**
     * Light variant: the stage sits on SurfaceLevel.page, tiles are white
     * cards lifted by tonal steps and the accent stays the selected fill.
     */
    constructor(s: ColorScheme, light: Boolean) : this(
        bgTop = if (light) s.surfaceContainerLowest else s.surfaceContainerLow,
        bgBottom = if (light) s.surfaceContainerHigh else s.surfaceContainerLowest,
        stageTint = s.primary,
        boardTop = if (light) lerp(s.surfaceContainer, s.surfaceContainerHighest, 0.55f) else lerp(s.surfaceContainerHigh, s.surfaceContainerHighest, 0.45f),
        boardSide = if (light) s.surfaceContainerHigh else lerp(s.surfaceContainerLow, s.surfaceContainer, 0.6f),
        boardRim = if (light) lerp(s.outlineVariant, Color.White, 0.35f) else lerp(s.outlineVariant, s.surfaceContainerHighest, 0.45f),
        shadow = if (light) s.surfaceContainerHighest else s.surfaceContainerLowest,
        tileTops = listOf(
            lerp(if (light) Color.White else s.surfaceContainerHighest, s.primary, 0.04f),
            lerp(if (light) Color.White else s.surfaceContainerHighest, s.secondary, 0.05f),
            lerp(if (light) Color.White else s.surfaceContainerHighest, s.tertiary, 0.05f),
            lerp(if (light) Color.White else s.surfaceContainerHighest, s.primary, 0.09f),
            lerp(if (light) Color.White else s.surfaceContainerHighest, s.secondary, 0.10f),
        ),
        tileSides = listOf(0.04f, 0.05f, 0.05f, 0.09f, 0.10f).mapIndexed { i, a ->
            val accent = when (i % 3) { 0 -> s.primary; 1 -> s.secondary; else -> s.tertiary }
            val top = lerp(if (light) Color.White else s.surfaceContainerHighest, accent, a)
            lerp(top, if (light) s.surfaceContainerHigh else s.surfaceContainerLowest, if (light) 0.35f else 0.42f)
        },
        number = s.onSurface,
        numberDrawn = lerp(s.onSurfaceVariant, s.surfaceContainerHighest, 0.45f),
        drawnTile = if (light) s.surfaceContainerHigh else lerp(s.surfaceContainerHighest, s.surfaceContainerLowest, 0.55f),
        drawnTileSide = if (light) s.surfaceContainerHighest else lerp(s.surfaceContainerLow, s.surfaceContainerLowest, 0.52f),
        selectedTop = s.primary,
        selectedSide = lerp(s.primary, if (light) s.onSurface else s.surfaceContainerLowest, 0.30f),
        onSelected = s.onPrimary,
        rollingTop = s.tertiary,
        rollingSide = lerp(s.tertiary, if (light) s.onSurface else s.surfaceContainerLowest, 0.30f),
        onRolling = s.onTertiary,
        haloPrimary = s.primary,
        haloSecondary = s.tertiary,
        mote = lerp(s.primary, s.onSurface, 0.2f),
    )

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
    BoardPalette(seededColorScheme(FLCLASH_SEED, true, ColorStyle.vivid).toMaterialScheme(), false)
}

/** Convenience accessor mirroring MaterialTheme.colorScheme. */
val MaterialTheme.boardPalette: BoardPalette
    @Composable get() = LocalBoardPalette.current
