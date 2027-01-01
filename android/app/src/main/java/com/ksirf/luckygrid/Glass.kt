package com.ksirf.luckygrid

import android.graphics.RenderEffect
import android.graphics.Shader
import android.os.Build
import androidx.annotation.RequiresApi
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asComposeRenderEffect
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.ContentDrawScope
import androidx.compose.ui.unit.toSize
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.layer.GraphicsLayer
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.graphics.rememberGraphicsLayer
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.Measurable
import androidx.compose.ui.layout.MeasurePolicy
import androidx.compose.ui.layout.MeasureResult
import androidx.compose.ui.layout.MeasureScope
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.node.LayoutAwareModifierNode
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.node.DrawModifierNode
import androidx.compose.ui.node.ModifierNodeElement
import androidx.compose.ui.node.invalidateDraw
import androidx.compose.ui.node.requireGraphicsContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import kotlin.math.min

/**
 * Liquid Glass on Android: a port of prism_ui's Liquid Glass
 * (`lib/liquid_glass.dart`, `lib/liquid_glass_capture.dart`,
 * `shaders/liquid_glass.frag`; chen08209/prism_ui, GPL-3.0).
 *
 * prism_ui captures the backdrop behind its glass panes into a layer, blurs
 * it once and runs its shader per pane to refract, tint and light it. The
 * Android port uses the platform's own building blocks, arranged the way
 * prism_ui arranges its own:
 *
 * - the backdrop is captured with a [GraphicsLayer]: the composition is
 *   recorded into it with the panes skipped, so what a pane reads as its
 *   backdrop is the screen behind it;
 * - the preset ([LiquidGlassStyle] — the same values as the desktop
 *   `src/glass.rs`: `regular`, `menu`, `tinted`, trimmed by the standard /
 *   ultra tier) drives a `RenderEffect` chain on the captured layer: blur
 *   (sigma = `blur` × density, like prism_ui's frost), saturation and
 *   brightness; the straight-alpha tint is laid over it and the pane is
 *   clipped to its superellipse corners (`AppShape`);
 * - a hairline is drawn around the rim (`hairline` × `hairlineSide`).
 *
 * `GlassHost` mirrors prism_ui's `LiquidGlassHost`: it owns the capture
 * layer and the panes of the frame. Without a host, when Liquid Glass is off
 * or on Android < 12 (no RenderEffect), panes paint their flat tonal fill.
 */
@Immutable
data class LiquidGlassStyle(
    /** straight sRGB RGBA tint (0..1), like the desktop `GlassStyle::tint`. */
    val tint: FloatArray,
    /** pt (dp) of the backdrop blur, as prism_ui's `blur`; 0 = no blur. */
    val blur: Float = 20f,
    val saturation: Float = 1.5f,
    val brightness: Float = 1f,
    /** the rim's extra blur at the edge (the ultra tier only), dp; 0 = none. */
    val rimBlur: Float = 0f,
    /** 0..1 strength of the hairline around the pane. */
    val hairline: Float = 0f,
    /** the hairline's share at the sides (`hairlineSide`). */
    val hairlineSide: Float = 0f,
) {
    override fun equals(other: Any?): Boolean =
        other is LiquidGlassStyle && tint.contentEquals(other.tint) && blur == other.blur &&
            saturation == other.saturation && brightness == other.brightness &&
            rimBlur == other.rimBlur && hairline == other.hairline && hairlineSide == other.hairlineSide

    override fun hashCode(): Int {
        var r = tint.contentHashCode()
        r = 31 * r + blur.hashCode()
        r = 31 * r + saturation.hashCode()
        r = 31 * r + brightness.hashCode()
        r = 31 * r + rimBlur.hashCode()
        r = 31 * r + hairline.hashCode()
        r = 31 * r + hairlineSide.hashCode()
        return r
    }

    /** `LiquidGlassQuality.standard`: no rim blur; ultra keeps prism_ui's preset as written. */
    fun standardTier(): LiquidGlassStyle = copy(rimBlur = 0f)

    val tintColor: Color get() = Color(tint[0], tint[1], tint[2], tint[3])

    companion object {
        /** prism_ui `_darkGlassTint`: the dark glass base is the card surface lifted 7 tones. */
        fun darkGlassTint(prism: PrismColorScheme): Int =
            shiftTone(SurfaceLevel.card.colorOf(prism), 7.0)

        /** `LiquidGlassStyle.regular(colorScheme)`: cards over content. */
        fun regular(prism: PrismColorScheme): LiquidGlassStyle {
            return if (prism.dark) {
                LiquidGlassStyle(
                    tint = rgba(darkGlassTint(prism), 0.62f),
                    blur = 20f,
                    saturation = 2.84f,
                    brightness = 1f,
                    rimBlur = 1.5f,
                    hairline = 0.32f,
                    hairlineSide = 0.75f,
                )
            } else {
                LiquidGlassStyle(
                    tint = floatArrayOf(0.992f, 0.992f, 0.992f, 0.541f),
                    blur = 20f,
                    saturation = 2.08f,
                    brightness = 1f,
                    rimBlur = 1.5f,
                    hairline = 0.25f,
                    hairlineSide = 0.75f,
                )
            }
        }

        /** `LiquidGlassStyle.menu(colorScheme)`: thicker, for sheets and menus. */
        fun menu(prism: PrismColorScheme): LiquidGlassStyle {
            return if (prism.dark) {
                LiquidGlassStyle(
                    tint = rgba(darkGlassTint(prism), 0.63f),
                    blur = 32f,
                    saturation = 1.75f,
                    brightness = 1.8f,
                    rimBlur = 0f,
                    hairline = 0.32f,
                    hairlineSide = 0.75f,
                )
            } else {
                LiquidGlassStyle(
                    tint = rgba(prism.surfaceBright, 0.55f),
                    blur = 32f,
                    saturation = 2f,
                    brightness = 1.1f,
                    rimBlur = 0f,
                    hairline = 0.25f,
                    hairlineSide = 0.75f,
                )
            }
        }

        /** `LiquidGlassStyle.tinted(colorScheme, color)`: a result card tinted by the accent. */
        fun tinted(prism: PrismColorScheme, argb: Int): LiquidGlassStyle = LiquidGlassStyle(
            tint = rgba(argb, 0.82f),
            blur = 20f,
            saturation = 1.2f,
            brightness = 1f,
            rimBlur = 1.5f,
            hairline = if (prism.dark) 0f else 0.34f,
            hairlineSide = if (prism.dark) 0.73f else 0.5f,
        )

        fun rgba(argb: Int, alpha: Float): FloatArray = floatArrayOf(
            ((argb shr 16) and 0xFF) / 255f,
            ((argb shr 8) and 0xFF) / 255f,
            (argb and 0xFF) / 255f,
            alpha,
        )
    }
}

/** Which prism_ui glass preset a pane uses. */
enum class GlassKind { regular, menu, tinted }

/**
 * The Liquid Glass style of a floating surface under the active scheme, or
 * null when Liquid Glass is off (mode `none`) — the caller then paints a flat
 * tonal fill. Tiers follow the desktop: standard hides the rim blur, ultra
 * keeps prism_ui's preset as written.
 */
@Composable
fun liquidGlassStyleFor(kind: GlassKind, tintArgb: Int = 0): LiquidGlassStyle? {
    val ctx = LocalPrism.current
    if (!ctx.liquidGlass.enabled) return null
    val prism = ctx.prism
    val base = when (kind) {
        GlassKind.regular -> LiquidGlassStyle.regular(prism)
        GlassKind.menu -> LiquidGlassStyle.menu(prism)
        GlassKind.tinted -> LiquidGlassStyle.tinted(prism, tintArgb)
    }
    return if (ctx.liquidGlass == LiquidGlassMode.standard) base.standardTier() else base
}

// ---------------------------------------------------------------------------
// Host
// ---------------------------------------------------------------------------

/**
 * `LiquidGlassHost`: the capture layer the backdrop is recorded into and the
 * panes drawn over it. [bump] tells the layer content changed.
 */
class GlassHost {
    internal var layer: GraphicsLayer? = null
    /** The host's own layout coordinates (root frame: the capture's origin). */
    internal var coords: LayoutCoordinates? = null
    var version by mutableIntStateOf(0)
        private set

    fun bump() {
        version++
    }
}

internal val LocalGlassHost = staticCompositionLocalOf<GlassHost?> { null }

/** Remember the host shared by every Liquid Glass pane of the screen. */
@Composable
fun rememberGlassHost(): GlassHost = remember { GlassHost() }

@Composable
private fun glassActive(): Boolean {
    val ctx = LocalPrism.current
    return ctx.liquidGlass.enabled && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S
}

private val FillPolicy = object : MeasurePolicy {
    override fun MeasureScope.measure(measurables: List<Measurable>, constraints: Constraints): MeasureResult {
        val placeables = measurables.map { it.measure(constraints) }
        val w = placeables.maxOfOrNull { it.width } ?: constraints.minWidth
        val h = placeables.maxOfOrNull { it.height } ?: constraints.minHeight
        return layout(w, h) { placeables.forEach { it.place(0, 0) } }
    }
}

/**
 * Hosts the screen and its Liquid Glass panes: every pane inside [content]
 * draws the backdrop captured from what is behind it, blurred and tinted.
 * When Liquid Glass is off or RenderEffect is unavailable (Android < 12) the
 * content is drawn directly and the panes paint their flat tonal fallback.
 */
@Composable
fun LiquidGlassHost(
    host: GlassHost,
    modifier: Modifier = Modifier,
    content: @Composable () -> Unit,
) {
    CompositionLocalProvider(LocalGlassHost provides host) {
        if (!glassActive()) {
            Box(modifier = modifier) { content() }
            return@CompositionLocalProvider
        }
        // reading the version re-runs this composition when the content bumps
        val v = host.version
        Layout(
            content = { content() },
            modifier = modifier.glassHostLayer(host, v),
            measurePolicy = FillPolicy,
        )
    }
}

private fun Modifier.glassHostLayer(host: GlassHost, version: Int): Modifier =
    this.then(GlassHostElement(host, version))

private data class GlassHostElement(val host: GlassHost, val version: Int) :
    ModifierNodeElement<GlassHostNode>() {
    override fun create() = GlassHostNode(host)
    override fun update(node: GlassHostNode) {
        node.host = host
        node.invalidateDraw()
    }
    override fun equals(other: Any?): Boolean =
        other is GlassHostElement && host === other.host && version == other.version
    override fun hashCode(): Int = version
}

/**
 * The host node. One draw pass, the way prism_ui's Flutter host does it:
 *
 * 1. Record the content into the capture layer, panes hidden.
 * 2. `drawLayer` the capture.
 * 3. Run the content again: every pane now draws its glass (the capture
 *    through the pane's RenderEffect, clipped to the superellipse, tinted,
 *    hairline) and then its own children sharply on top.
 *
 * The pane positions are measured (LayoutAwareModifierNode.onPlaced), so the
 * capture is offset by the host's own root position: the layer's origin is
 * the host's top-left, not the root's.
 */
private class GlassHostNode(var host: GlassHost) : Modifier.Node(), DrawModifierNode, LayoutAwareModifierNode {
    private var layer: GraphicsLayer? = null

    override fun onAttach() {
        layer = requireGraphicsContext().createGraphicsLayer()
        host.layer = layer
    }

    override fun onDetach() {
        host.coords = null
        host.layer = null
        layer = null
    }

    override fun onPlaced(coordinates: LayoutCoordinates) {
        host.coords = coordinates
    }

    override fun ContentDrawScope.draw() {
        val l = layer ?: return drawContent()
        val content = { drawContent() }
        // 1st pass: the content into the capture, panes hidden
        recording = true
        glassPass = false
        try {
            l.record { content() }
        } finally {
            recording = false
        }
        // the capture in place (offset by the host's own position in the root)
        val origin = host.coords?.positionInRoot() ?: Offset.Zero
        clipRect(origin.x, origin.y, origin.x + size.width, origin.y + size.height) {
            translate(left = origin.x, top = origin.y) { drawLayer(l) }
        }
        // 2nd pass: panes draw glass + content over the capture
        glassPass = true
        try {
            content()
        } finally {
            glassPass = false
        }
    }
}

@RequiresApi(Build.VERSION_CODES.S)
private fun composeRenderEffect(effect: android.graphics.RenderEffect): androidx.compose.ui.graphics.RenderEffect =
    effect.asComposeRenderEffect()

@RequiresApi(Build.VERSION_CODES.S)
private fun paneEffect(style: LiquidGlassStyle, density: Density): android.graphics.RenderEffect {
    val sigma = style.blur * density.density
    var effect: android.graphics.RenderEffect =
        android.graphics.RenderEffect.createColorFilterEffect(
            android.graphics.ColorMatrixColorFilter(saturationBrightnessMatrix(style.saturation, style.brightness)),
        )
    if (sigma > 0.01f) {
        effect = android.graphics.RenderEffect.createBlurEffect(sigma, sigma, Shader.TileMode.CLAMP)
    }
    return effect
}

/** Saturation × brightness colour matrix, as prism_ui's look multiplies the backdrop. */
internal fun saturationBrightnessMatrix(saturation: Float, brightness: Float): FloatArray {
    val s = saturation
    val b = brightness
    val lr = 0.213f * (1f - s)
    val lg = 0.715f * (1f - s)
    val lb = 0.072f * (1f - s)
    return floatArrayOf(
        (lr + s) * b, lg * b, lb * b, 0f, 0f,
        lr * b, (lg + s) * b, lb * b, 0f, 0f,
        lr * b, lg * b, (lb + s) * b, 0f, 0f,
        0f, 0f, 0f, 1f, 0f,
    )
}

/** True while the host records the content into the capture layer (panes draw nothing). */
internal var recording: Boolean = false

/** True while the host's second pass draws; panes draw their glass then their content. */
internal var glassPass: Boolean = false

internal class GlassPaneNode(
    var style: LiquidGlassStyle,
    var corner: Dp,
    var fallback: Color?,
    var hairlineAlpha: Double,
    var hairlineColor: Color,
    var density: Density,
) : Modifier.Node(), DrawModifierNode, LayoutAwareModifierNode {
    /** The pane's top-left in the root frame, measured on placement. */
    private var topLeftInRoot: Offset = Offset.Zero
    private var paneCoords: LayoutCoordinates? = null
    /** The host, captured in the composable that built this element (no CompositionLocal read in draw). */
    internal var host: GlassHost? = null

    override fun onDetach() {
        paneCoords = null
    }

    override fun onPlaced(coordinates: LayoutCoordinates) {
        paneCoords = coordinates
        topLeftInRoot = coordinates.positionInRoot()
    }

    private fun paneTopLeftInHost(): Offset {
        val c = paneCoords ?: return Offset.Zero
        val hc = host?.coords
        return if (hc != null && hc.isAttached && c.isAttached) hc.localPositionOf(c, Offset.Zero) else topLeftInRoot
    }

    override fun ContentDrawScope.draw() {
        val h = host
        when {
            recording -> Unit // the capture holds everything behind the glass
            glassPass && h != null && h.layer != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S -> {
                drawGlass(this, h.layer!!, paneTopLeftInHost())
                drawContent()
            }
            else -> {
                // no host layer (glass off, Android < 12, or outside a host):
                // flat tonal fallback fill, hairline, then the content
                val r = corner.toPx().coerceAtMost(min(size.width, size.height) * 0.5f)
                drawPath(superellipsePath(size, r), fallback ?: style.tintColor)
                drawHairline(r)
                drawContent()
            }
        }
    }

    private fun DrawScope.drawHairline(r: Float) {
        if (hairlineAlpha <= 0.0) return
        val rr = r.coerceAtMost(min(size.width, size.height) * 0.5f)
        drawRoundRect(
            color = hairlineColor.copy(alpha = hairlineAlpha.toFloat()),
            topLeft = Offset(0.5f, 0.5f),
            size = Size(size.width - 1f, size.height - 1f),
            cornerRadius = CornerRadius(rr),
            style = Stroke(1f),
        )
    }

    /**
     * The glass of the pane on the capture layer: the layer is drawn offset
     * by -paneTopLeft (the layer's origin is the host's top-left, the pane's
     * local origin is the pane's top-left), through the pane's RenderEffect,
     * clipped to the superellipse; then the straight-alpha tint on top.
     */
    @RequiresApi(Build.VERSION_CODES.S)
    private fun drawGlass(scope: ContentDrawScope, layer: GraphicsLayer, paneTopLeftInHost: Offset) {
        val w = scope.size.width
        val h = scope.size.height
        if (w <= 0f || h <= 0f) return
        val r = with(density) { corner.toPx() }.coerceAtMost(min(w, h) * 0.5f)
        val clip = superellipsePath(Size(w, h), r)
        scope.clipPath(clip) {
            scope.translate(left = -paneTopLeftInHost.x, top = -paneTopLeftInHost.y) {
                val prevEffect = layer.renderEffect
                layer.renderEffect = composeRenderEffect(paneEffect(style, this@GlassPaneNode.density))
                try {
                    scope.drawLayer(layer)
                } finally {
                    layer.renderEffect = prevEffect
                }
            }
            scope.drawRect(style.tintColor)
        }
        scope.drawHairline(r)
    }
}

internal class GlassPairElement(
    val style: LiquidGlassStyle,
    val corner: Dp,
    val fallback: Color?,
    val hairlineAlpha: Double,
    val hairlineColor: Color,
    val density: Density,
    val host: GlassHost? = null,
) : ModifierNodeElement<GlassPaneNode>() {
    override fun create() = GlassPaneNode(style, corner, fallback, hairlineAlpha, hairlineColor, density)
    override fun update(node: GlassPaneNode) {
        node.style = style
        node.corner = corner
        node.fallback = fallback
        node.hairlineAlpha = hairlineAlpha
        node.hairlineColor = hairlineColor
        node.density = density
        node.host = host
        node.invalidateDraw()
    }
    override fun equals(other: Any?): Boolean =
        other is GlassPairElement && style == other.style && corner == other.corner &&
            fallback == other.fallback && hairlineAlpha == other.hairlineAlpha &&
            hairlineColor == other.hairlineColor && density == other.density && host === other.host
    override fun hashCode(): Int = style.hashCode()
}

/**
 * A prism_ui Liquid Glass pane behind [content]. Inside a [LiquidGlassHost]
 * the screen behind the pane is captured, frosted and tinted by [style]
 * (clipped to the superellipse `corner`, hairline on the rim) and [content]
 * is drawn on top. With Liquid Glass off, outside a host, or without
 * RenderEffect the pane paints [fallback] (a flat tonal fill) instead.
 */
@Composable
fun LiquidGlassPane(
    style: LiquidGlassStyle?,
    host: GlassHost?,
    modifier: Modifier = Modifier,
    corner: Dp = AppCorner.XXL.dp,
    fallback: Color? = null,
    content: @Composable () -> Unit,
) {
    val ctx = LocalPrism.current
    val density = LocalDensity.current
    val prism = ctx.prism
    val active = style != null && host != null && ctx.liquidGlass.enabled && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S
    if (!active) {
        val c = fallback ?: style?.tintColor
        val hair = (style?.hairline ?: 0f) * (if (prism.dark) 0.55f else 0.45f)
        val line = Color(prism.outlineVariant)
        Box(
            modifier = modifier.drawBehind {
                val r = corner.toPx().coerceAtMost(min(size.width, size.height) * 0.5f)
                if (c != null) drawPath(superellipsePath(size, r), c)
                if (hair > 0f) {
                    drawRoundRect(
                        color = line.copy(alpha = hair),
                        topLeft = Offset(0.5f, 0.5f),
                        size = Size(size.width - 1f, size.height - 1f),
                        cornerRadius = CornerRadius(r),
                        style = Stroke(1f),
                    )
                }
            },
        ) { content() }
        return
    }
    val st = style!!
    val hairlineAlpha = st.hairline * (if (prism.dark) 0.55 else 0.45)
    CompositionLocalProvider(LocalGlassHost provides host) {
        Box(
            modifier = modifier.then(GlassPairElement(st, corner, fallback, hairlineAlpha, Color(prism.outlineVariant), density, host)),
            propagateMinConstraints = true,
        ) {
            content()
        }
    }
}

/**
 * The same pane as a [Modifier] for a card whose content is not a composable
 * lambda (ResultCard): the glass sits behind the modified node's own content.
 */
@Composable
internal fun Modifier.liquidGlassFallback(
    style: LiquidGlassStyle?,
    corner: Dp,
    fallback: Color?,
): Modifier {
    val ctx = LocalPrism.current
    val prism = ctx.prism
    val density = LocalDensity.current
    val host = LocalGlassHost.current
    if (style != null && host != null && ctx.liquidGlass.enabled && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
        val hairlineAlpha = style.hairline * (if (prism.dark) 0.55 else 0.45)
        return this.then(GlassPairElement(style, corner, fallback, hairlineAlpha, Color(prism.outlineVariant), density, host))
    }
    val c = fallback ?: style?.tintColor
    val hair = (style?.hairline ?: 0f) * (if (prism.dark) 0.55f else 0.45f)
    val line = Color(prism.outlineVariant)
    return this.drawBehind {
        val r = corner.toPx().coerceAtMost(min(size.width, size.height) * 0.5f)
        if (c != null) drawPath(superellipsePath(size, r), c)
        if (hair > 0f) {
            drawRoundRect(
                color = line.copy(alpha = hair),
                topLeft = Offset(0.5f, 0.5f),
                size = Size(size.width - 1f, size.height - 1f),
                cornerRadius = CornerRadius(r),
                style = Stroke(1f),
            )
        }
    }
}

/** The composable style of a [GlassKind] pane for the current scheme, as the screens use it. */
@Composable
fun rememberGlassStyle(kind: GlassKind, tintArgb: Int = 0): LiquidGlassStyle? =
    liquidGlassStyleFor(kind, tintArgb)

/** The ARGB of a Compose colour, for pane tint styles. */
internal fun accentToArgb(c: Color): Int {
    val argb = c.toArgb()
    return argb
}

/**
 * Superellipse path (iOS continuous corner, exponent 5 — prism_ui's
 * `AppShape`) of `size` with corner radius `r`, px.
 */
internal fun superellipsePath(size: Size, r: Float): Path {
    val w = size.width
    val h = size.height
    val rx = r.coerceAtMost(min(w, h) * 0.5f)
    val path = Path()
    if (rx <= 0f) {
        path.addRect(Rect(0f, 0f, w, h))
        return path
    }
    val k = 5.0
    val pts = 24
    fun quarter(x0: Float, y0: Float, sx: Float, sy: Float) {
        for (i in 1..pts) {
            val t = (i.toDouble() / pts) * (Math.PI * 0.5)
            val c = kotlin.math.cos(t)
            val s = kotlin.math.sin(t)
            val x = x0 + sx * rx * (1.0 - Math.pow(1.0 - c * c, 1.0 / k)).toFloat()
            val y = y0 + sy * rx * (1.0 - Math.pow(1.0 - s * s, 1.0 / k)).toFloat()
            path.lineTo(x, y)
        }
    }
    // clockwise from the top edge: TR, BR, BL, TL
    path.moveTo(rx, 0f)
    path.lineTo(w - rx, 0f)
    quarter(w - rx, rx, 1f, -1f)
    path.lineTo(w, h - rx)
    quarter(w - rx, h - rx, 1f, 1f)
    path.lineTo(rx, h)
    quarter(rx, h - rx, -1f, 1f)
    path.lineTo(0f, rx)
    quarter(rx, rx, -1f, -1f)
    path.close()
    return path
}

/**
 * `RoundedSuperellipseShape`: a rounded rectangle with continuous (iOS-like)
 * superellipse corners, prism_ui's `AppShape` on Android (Compose has no
 * superellipse shape before 1.9).
 */
class RoundedSuperellipseShape(
    topStart: androidx.compose.foundation.shape.CornerSize = androidx.compose.foundation.shape.CornerSize(AppCorner.XXL.dp),
    topEnd: androidx.compose.foundation.shape.CornerSize = topStart,
    bottomEnd: androidx.compose.foundation.shape.CornerSize = topStart,
    bottomStart: androidx.compose.foundation.shape.CornerSize = topStart,
) : androidx.compose.foundation.shape.CornerBasedShape(topStart, topEnd, bottomEnd, bottomStart) {
    override fun createOutline(
        size: Size,
        topStart: Float,
        topEnd: Float,
        bottomEnd: Float,
        bottomStart: Float,
        layoutDirection: androidx.compose.ui.unit.LayoutDirection,
    ): androidx.compose.ui.graphics.Outline {
        val r = topStart
        return androidx.compose.ui.graphics.Outline.Generic(superellipsePath(size, r))
    }

    override fun copy(
        topStart: androidx.compose.foundation.shape.CornerSize,
        topEnd: androidx.compose.foundation.shape.CornerSize,
        bottomEnd: androidx.compose.foundation.shape.CornerSize,
        bottomStart: androidx.compose.foundation.shape.CornerSize,
    ): androidx.compose.foundation.shape.CornerBasedShape = RoundedSuperellipseShape(topStart, topEnd, bottomEnd, bottomStart)
}

/** `AppShape.all(corner)`: the superellipse shape at a prism_ui corner (dp). */
fun superellipseShape(cornerDp: Float): RoundedSuperellipseShape = RoundedSuperellipseShape(androidx.compose.foundation.shape.CornerSize(cornerDp.dp))

/**
 * prism_ui glass presets with their flat fallbacks: `regular` (raised card),
 * `menu` (menu pane / sheet) and `tinted` (result card tinted by the accent,
 * `regular` when no accent is active). `tintArgb == 0` with [GlassKind.tinted]
 * picks `regular`. Returns null when Liquid Glass is off.
 */
@Composable
fun rememberGlassPreset(kind: GlassKind, tintArgb: Int = 0): Pair<LiquidGlassStyle?, Color> {
    val ctx = LocalPrism.current
    val prism = ctx.prism
    if (!ctx.liquidGlass.enabled) {
        val flat = when (kind) {
            GlassKind.regular -> flatRegular(prism)
            GlassKind.menu -> flatMenu(prism)
            GlassKind.tinted -> if (tintArgb != 0) Color(withAlpha(tintArgb, 0.16)) else flatRegular(prism)
        }
        return null to flat
    }
    val actual = if (kind == GlassKind.tinted && tintArgb == 0) GlassKind.regular else kind
    val style = liquidGlassStyleFor(actual, tintArgb)
    val flat = when (actual) {
        GlassKind.regular -> flatRegular(prism)
        GlassKind.menu -> flatMenu(prism)
        else -> Color(withAlpha(tintArgb, 0.82))
    }
    return style to flat
}

/** Flat tonal fallbacks when Liquid Glass is off (`SurfaceLevel` card / floating). */
private fun flatRegular(prism: PrismColorScheme): Color = Color(SurfaceLevel.card.colorOf(prism))

private fun flatMenu(prism: PrismColorScheme): Color = Color(SurfaceLevel.floatingOf(prism).colorOf(prism))
