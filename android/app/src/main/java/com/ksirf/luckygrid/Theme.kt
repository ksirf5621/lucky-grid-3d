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
 * Material 3 Expressive theme with Material You dynamic color: on Android 12+
 * the palette comes from the user's wallpaper; older versions get a tonal
 * fallback built around the same roles.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun LuckyTheme(content: @Composable () -> Unit) {
    val context = LocalContext.current
    val scheme = remember {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            dynamicDarkColorScheme(context)
        } else {
            fallbackDarkScheme()
        }
    }
    val shapes = remember {
        Shapes(
            extraSmall = RoundedCornerShape(10.dp),
            small = RoundedCornerShape(14.dp),
            medium = RoundedCornerShape(18.dp),
            large = RoundedCornerShape(24.dp),
            extraLarge = RoundedCornerShape(30.dp),
        )
    }
    MaterialExpressiveTheme(
        colorScheme = scheme,
        motionScheme = MotionScheme.expressive(),
        shapes = shapes,
        typography = Typography(),
    ) {
        val palette = remember(scheme) { BoardPalette(scheme) }
        CompositionLocalProvider(LocalBoardPalette provides palette, content = content)
    }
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
    background = Color(0xFF141218),
    onBackground = Color(0xFFE6E0E9),
    surface = Color(0xFF141218),
    onSurface = Color(0xFFE6E0E9),
    surfaceVariant = Color(0xFF49454F),
    onSurfaceVariant = Color(0xFFCAC4D0),
    outline = Color(0xFF938F99),
    outlineVariant = Color(0xFF49454F),
    surfaceContainerLowest = Color(0xFF0F0D13),
    surfaceContainerLow = Color(0xFF1D1B20),
    surfaceContainer = Color(0xFF211F26),
    surfaceContainerHigh = Color(0xFF2B2930),
    surfaceContainerHighest = Color(0xFF36343B),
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
