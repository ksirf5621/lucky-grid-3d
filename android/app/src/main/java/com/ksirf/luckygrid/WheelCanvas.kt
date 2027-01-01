package com.ksirf.luckygrid

import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path as APath
import android.graphics.Typeface
import android.opengl.Matrix as GLMatrix
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.input.pointer.PointerInputScope
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChanged
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sin

private const val WHEEL_MOTE_COUNT = 26
private const val WHEEL_TURN_SLOP_PX = 6f
private const val WHEEL_SEG = 64

/**
 * 3D view of the decision wheel drawn onto a Compose [Canvas] with the same
 * perspective camera model as the desktop wheel: a round plinth with a bevel,
 * equal sectors in the fixed six-colour palette, a dark rim ring, the hub cap,
 * a fixed pointer (a radial fade wedge ending in a bead on the rim), a landing
 * pulse, and a spinning hub ring. Labels and icon discs are laid out in the
 * disc's own plane so they turn with the wheel.
 */
@Composable
fun WheelStage(
    state: LuckyState,
    modifier: Modifier = Modifier,
    rolling: Boolean = false,
    reducedMotion: Boolean = false,
    pulse: Float = 0f,
) {
    val pal = MaterialTheme.boardPalette
    val colors = MaterialTheme.colorScheme
    val renderer = remember { WheelRenderer() }
    Canvas(modifier) {
        renderer.draw(this, state, pal, colors, rolling, reducedMotion, pulse)
    }
}

/** Touch handling for the wheel stage: one finger turns the wheel (tap = spin
 * / catch, fling = spin with momentum, slow turn = stays); two fingers pinch
 * and pan the shared camera like the board stage. */
suspend fun PointerInputScope.wheelGestures(state: LuckyState) {
    val ws = state.wheel
    val slop = WHEEL_TURN_SLOP_PX
    awaitEachGesture {
        val down = awaitFirstDown(requireUnconsumed = false)
        val cx = ws.viewCx
        val cy = ws.viewCy
        val r = max(ws.viewR, 1f)
        val inside = hypot(down.position.x - cx, down.position.y - cy) <= r * 1.06f
        val turning = inside
        var lastT = down.uptimeMillis
        if (inside) ws.beginTurn(down.position.x, down.position.y, cx, cy, down.uptimeMillis)
        var multi = false
        var dragging = false
        var totalDx = 0f
        var totalDy = 0f
        var velX = 0f
        var velY = 0f
        var lastX = down.position.x
        var lastY = down.position.y
        while (true) {
            val event = awaitPointerEvent()
            val pressed = event.changes.filter { it.pressed }
            if (pressed.isEmpty()) break
            if (pressed.size >= 2) {
                if (!multi) {
                    multi = true
                    if (turning) ws.cancelTurn()
                    if (dragging) {
                        state.camera.endDrag(0f, 0f, false, state.reducedMotion)
                        dragging = false
                    }
                    state.camera.beginPan()
                }
                val zoom = event.calculateZoom()
                if (zoom != 1f) {
                    state.camera.zoomBy(zoom)
                    state.frame++
                }
                val pan = event.calculatePan()
                if (pan != Offset.Zero) {
                    state.camera.panBy(pan.x, pan.y, state.worldPerPx())
                    state.frame++
                }
                event.changes.forEach { if (it.positionChanged()) it.consume() }
                continue
            }
            val c = pressed.first()
            if (multi) {
                // one finger lifted from a pinch: end the pan and re-anchor
                state.camera.endPan()
                lastX = c.position.x
                lastY = c.position.y
                lastT = c.uptimeMillis
                event.changes.forEach { if (it.positionChanged()) it.consume() }
                continue
            }
            if (turning) {
                ws.followTurn(c.position.x, c.position.y, cx, cy, c.uptimeMillis, slop)
                state.frame++
                c.consume()
            } else {
                // outside the disc: orbit the camera 1:1 with a flick handoff
                val dx = c.position.x - lastX
                val dy = c.position.y - lastY
                val dt = ((c.uptimeMillis - lastT).coerceAtLeast(1L)) / 1000f
                if (!dragging) {
                    totalDx += dx
                    totalDy += dy
                    if (hypot(totalDx, totalDy) > slop) {
                        dragging = true
                        state.camera.beginDrag()
                        state.camera.dragBy(totalDx, totalDy)
                        state.frame++
                    }
                } else {
                    state.camera.dragBy(dx, dy)
                    val a = 1f - exp(-dt * 22f)
                    velX += (dx / dt - velX) * a
                    velY += (dy / dt - velY) * a
                    state.frame++
                }
                if (dragging) c.consume()
            }
            lastX = c.position.x
            lastY = c.position.y
            lastT = c.uptimeMillis
        }
        if (multi) state.camera.endPan()
        if (dragging) {
            val fresh = true
            state.camera.endDrag(velX, velY, fresh, state.reducedMotion)
            state.frame++
        }
        if (turning) {
            ws.endTurn(true, state.reducedMotion)
            state.frame++
        }
    }
}

private class WheelRenderer {
    private val proj = FloatArray(16)
    private val view = FloatArray(16)
    private val vp = FloatArray(16)
    private val o = FloatArray(2)
    private val p0 = FloatArray(2)
    private val p1 = FloatArray(2)
    private val p2 = FloatArray(2)
    private val p3 = FloatArray(2)

    private var wPx = 0f
    private var hPx = 0f
    private var density = 1f
    private var pxPerUnit = 1f
    private var camYaw = DEFAULT_YAW
    private var camPitch = WHEEL_PITCH_REST
    private var camZoom = 1f

    // Backdrop cache (same look as the board stage: tonal gradient + accent tint)
    private var bgBrush: Brush? = null
    private var tintBrush: Brush? = null
    private var bgKeyPal = Int.MIN_VALUE
    private var bgKeyW = -1f
    private var bgKeyH = -1f

    private val aPath = APath()
    private val aWedge = APath()
    private val aTick = APath()
    private val fillPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
    private val strokePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
    }
    private val labelPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = Typeface.create(Typeface.DEFAULT, Typeface.BOLD)
        textAlign = Paint.Align.CENTER
    }
    private val tickPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeCap = Paint.Cap.ROUND
        strokeJoin = Paint.Join.ROUND
    }

    /** Projects a world point to screen px; returns false behind the near plane. */
    private fun project(x: Float, y: Float, z: Float, out: FloatArray, off: Int): Boolean {
        val m = vp
        val cw = m[3] * x + m[7] * y + m[11] * z + m[15]
        if (cw <= 1e-4f) {
            out[off] = 0f
            out[off + 1] = 0f
            return false
        }
        val cx = m[0] * x + m[4] * y + m[8] * z + m[12]
        val cy = m[1] * x + m[5] * y + m[9] * z + m[13]
        val inv = 1f / cw
        out[off] = (cx * inv * 0.5f + 0.5f) * wPx
        out[off + 1] = (0.5f - cy * inv * 0.5f) * hPx
        return true
    }

    private fun proj(x: Float, y: Float, z: Float): FloatArray {
        project(x, y, z, o, 0)
        return o.copyOf(2)
    }

    private fun updateBackdrop(w: Float, h: Float, pal: BoardPalette) {
        val key = pal.hashCode()
        if (key == bgKeyPal && w == bgKeyW && h == bgKeyH && bgBrush != null) return
        bgKeyPal = key
        bgKeyW = w
        bgKeyH = h
        bgBrush = Brush.verticalGradient(listOf(pal.bgTop, pal.bgBottom))
        val tint = pal.stageTint
        tintBrush = Brush.radialGradient(
            listOf(tint.copy(alpha = 0.15f), tint.copy(alpha = 0.05f), Color.Transparent),
            center = Offset(w * 0.5f, h * 0.40f),
            radius = max(w, h) * 0.78f,
        )
    }

    /** Sets the wheel camera from the shared board camera (wheel rest pitch, wheel zoom floor). */
    private fun setCamera(state: LuckyState) {
        val cam = state.camera
        camYaw = cam.yaw
        camPitch = cam.pitch.coerceIn(WHEEL_PITCH_MIN, PITCH_VIEW_MAX)
        camZoom = cam.zoom.coerceAtLeast(WHEEL_ZOOM_MIN)
        val aspect = (wPx / hPx).coerceIn(0.35f, 4f)
        // portrait stages are width-limited: pull back so the disc fits
        val fitAspect = if (aspect < 1.15f) (1.15f / aspect).pow(0.9f).coerceAtMost(2.6f) else 1f
        val dist = WHEEL_CAMERA_DIST * camZoom * fitAspect
        val tx = cam.targetX()
        val ty = 0.16f
        val tz = cam.targetZ()
        val cp = cos(camPitch)
        val sp = sin(camPitch)
        val ex = tx + dist * cp * sin(camYaw)
        val ey = ty + dist * sp
        val ez = tz + dist * cp * cos(camYaw)
        val near = (dist * 0.05f).coerceIn(0.1f, 8f)
        val far = dist + 40f
        GLMatrix.perspectiveM(proj, 0, FOV_Y, aspect, near, far)
        val upBlend = smooth01((camPitch - PITCH_UP_BLEND_START) / (PITCH_VIEW_MAX - PITCH_UP_BLEND_START))
        val awayX = -sin(camYaw)
        val awayZ = -cos(camYaw)
        var ux = awayX * upBlend
        var uy = 1f - upBlend
        var uz = awayZ * upBlend
        val ulen = hypot(ux, hypot(uy, uz))
        if (ulen > 1e-4f) {
            ux /= ulen
            uy /= ulen
            uz /= ulen
        } else {
            ux = awayX
            uy = 0f
            uz = awayZ
        }
        GLMatrix.setLookAtM(view, 0, ex, ey, ez, tx, ty, tz, ux, uy, uz)
        GLMatrix.multiplyMM(vp, 0, proj, 0, view, 0)
        val c = proj(0f, WHEEL_TOP_Y, 0f)
        val rx = proj(WHEEL_RADIUS, WHEEL_TOP_Y, 0f)
        pxPerUnit = hypot(rx[0] - c[0], rx[1] - c[1]) / WHEEL_RADIUS
    }

    /** Radius on screen of the circle at world radius [r] (average of the X and Z axes). */
    private fun radiusPx(r: Float): Float {
        val ox = proj(0f, WHEEL_TOP_Y, 0f)
        val ax = proj(r, WHEEL_TOP_Y, 0f)
        val az = proj(0f, WHEEL_TOP_Y, r)
        return (hypot(ax[0] - ox[0], ax[1] - ox[1]) + hypot(az[0] - ox[0], az[1] - ox[1])) * 0.5f
    }

    /** Screen-space angle (image coords) of the world direction (dx, dz) on the wheel plane. */
    private fun screenAngle(dx: Float, dz: Float): Float {
        val o0 = proj(0f, WHEEL_TOP_Y, 0f)
        val d0 = proj(dx, WHEEL_TOP_Y, dz)
        return atan2(d0[1] - o0[1], d0[0] - o0[0])
    }

    /** Builds a projected circle ring into [p] (rewound first). */
    private fun pathRing(p: APath, rad: Float, y: Float, segs: Int = WHEEL_SEG) {
        p.rewind()
        for (i in 0 until segs) {
            val a = i.toFloat() / segs * 2f * PI.toFloat()
            val s = proj(cos(a) * rad, y, sin(a) * rad)
            if (i == 0) p.moveTo(s[0], s[1]) else p.lineTo(s[0], s[1])
        }
        p.close()
    }

    private fun argb(c: Color): Int {
        val a = (c.alpha.coerceIn(0f, 1f) * 255f).toInt()
        return android.graphics.Color.argb(
            a,
            (c.red.coerceIn(0f, 1f) * 255f).toInt(),
            (c.green.coerceIn(0f, 1f) * 255f).toInt(),
            (c.blue.coerceIn(0f, 1f) * 255f).toInt(),
        )
    }

    private fun fillPath(native: Canvas, p: APath, c: Color) {
        fillPaint.color = argb(c)
        fillPaint.shader = null
        native.drawPath(p, fillPaint)
    }

    private fun strokePath(native: Canvas, p: APath, c: Color, width: Float) {
        strokePaint.color = argb(c)
        strokePaint.strokeWidth = width
        strokePaint.shader = null
        native.drawPath(p, strokePaint)
    }

    fun draw(
        scope: DrawScope,
        state: LuckyState,
        pal: BoardPalette,
        colors: ColorScheme,
        rolling: Boolean,
        reducedMotion: Boolean,
        pulse: Float,
    ) {
        wPx = scope.size.width
        hPx = scope.size.height
        density = scope.density
        if (wPx <= 1f || hPx <= 1f) return
        val ws = state.wheel
        updateBackdrop(wPx, hPx, pal)
        bgBrush?.let { scope.drawRect(brush = it) }
        tintBrush?.let { scope.drawRect(brush = it) }

        setCamera(state)
        val native = scope.drawContext.canvas.nativeCanvas
        val r = WHEEL_RADIUS
        val top = WHEEL_TOP_Y
        val hgt = WHEEL_BODY_HEIGHT
        val hl = ws.settleHighlight()
        val land = ws.landPulse()
        val centre = proj(0f, top, 0f)
        val ox = centre[0]
        val oy = centre[1]
        val rPx = radiusPx(r)
        ws.viewCx = ox
        ws.viewCy = oy
        ws.viewR = rPx

        // ---- shadows under the plinth --------------------------------------
        pathRing(aPath, r + 0.55f, -0.01f, 40)
        fillPath(native, aPath, Color.Black.copy(alpha = 0.16f))
        pathRing(aPath, r + 0.22f, -0.01f, 40)
        fillPath(native, aPath, Color.Black.copy(alpha = 0.26f))

        // ---- plinth wall: only the front-facing facets of the cylinder -----
        val wallDark = lerp(pal.boardSide, pal.shadow, 0.34f)
        val wallLight = lerp(pal.boardSide, pal.shadow, 0.10f)
        val topRing = FloatArray(WHEEL_SEG * 2)
        val baseRing = FloatArray(WHEEL_SEG * 2)
        for (i in 0 until WHEEL_SEG) {
            val a = i.toFloat() / WHEEL_SEG * 2f * PI.toFloat()
            val (sa, ca) = sin(a) to cos(a)
            project(ca * r, top, sa * r, topRing, i * 2)
            project(ca * r, top - hgt, sa * r, baseRing, i * 2)
        }
        for (i in 0 until WHEEL_SEG) {
            val j = (i + 1) % WHEEL_SEG
            val ax = baseRing[i * 2]; val ay = baseRing[i * 2 + 1]
            val bx = baseRing[j * 2]; val by = baseRing[j * 2 + 1]
            val tx0 = topRing[i * 2]; val ty0 = topRing[i * 2 + 1]
            val tx1 = topRing[j * 2]; val ty1 = topRing[j * 2 + 1]
            val cross = (tx1 - tx0) * (by - ty0) - (ty1 - ty0) * (bx - tx0)
            if (cross <= 0f) continue
            val a = (i + 0.5f) / WHEEL_SEG * 2f * PI.toFloat()
            val worldX = cos(a)
            val worldZ = sin(a)
            val ndl = (worldX * -0.42f + worldZ * 0.52f + 0.35f).coerceIn(0f, 1f)
            aPath.rewind()
            aPath.moveTo(ax, ay)
            aPath.lineTo(bx, by)
            aPath.lineTo(tx1, ty1)
            aPath.lineTo(tx0, ty0)
            aPath.close()
            fillPath(native, aPath, lerp(wallDark, wallLight, ndl))
        }

        // ---- rim base + sectors --------------------------------------------
        pathRing(aPath, r, top, WHEEL_SEG)
        fillPath(native, aPath, Color(0xFF2B2A2C))

        val n = ws.options.size.coerceAtLeast(1)
        val step = 2f * PI.toFloat() / n
        val rot = ws.rot
        val inner = r * 0.92f
        for (i in 0 until n) {
            val option = ws.options[i]
            val drawn = ws.drawnCount > 0 && ws.drawn.getOrElse(i) { false }
            val base = wheelSectorColor(option, i)
            val col = if (drawn) lerp(base, Color(0.235f, 0.235f, 0.250f, 1f), 0.54f) else base
            val start = i * step + rot
            val arcN = max(4, (step / (2f * PI.toFloat()) * 96f).toInt().coerceAtLeast(4))
            aWedge.rewind()
            aWedge.moveTo(ox, oy)
            for (k in 0..arcN) {
                val a = start + step * k / arcN
                project(cos(a) * inner, top, sin(a) * inner, o, 0)
                aWedge.lineTo(o[0], o[1])
            }
            aWedge.close()
            // radial shading: a little lighter toward the middle, grounded at the rim
            val mid = proj(cos(start + step * 0.5f) * inner * 0.62f, top, sin(start + step * 0.5f) * inner * 0.62f)
            val tip = proj(cos(start + step * 0.5f) * inner, top, sin(start + step * 0.5f) * inner)
            val gain = if (ws.winner == i && !ws.spinning) 1f + 0.06f * land else 1f
            val cMid = Color((col.red * 1.05f * gain).coerceAtMost(1f), (col.green * 1.05f * gain).coerceAtMost(1f), (col.blue * 1.05f * gain).coerceAtMost(1f), 1f)
            val cTip = Color((col.red * 0.88f * gain).coerceAtMost(1f), (col.green * 0.88f * gain).coerceAtMost(1f), (col.blue * 0.88f * gain).coerceAtMost(1f), 1f)
            val lit = ws.winner == i && !ws.spinning && hl > 0.001f
            val finalMid = if (lit) lerp(cMid, Color.White, 0.16f * hl) else cMid
            val finalTip = if (lit) lerp(cTip, Color.White, 0.16f * hl) else cTip
            val radG = max(1f, hypot(tip[0] - mid[0], tip[1] - mid[1]) + rPx * 0.3f)
            val shader = android.graphics.RadialGradient(
                mid[0], mid[1], radG,
                intArrayOf(argb(finalMid), argb(finalMid), argb(finalTip)),
                floatArrayOf(0f, 0.55f, 1f),
                android.graphics.Shader.TileMode.CLAMP,
            )
            fillPaint.shader = shader
            fillPaint.color = argb(finalMid)
            native.drawPath(aWedge, fillPaint)
            fillPaint.shader = null
            // separators between sectors (from the hub ring out to the rim)
            for (edge in 0..1) {
                val a = if (edge == 0) start else start + step
                val pIn = proj(cos(a) * r * 0.305f, top, sin(a) * r * 0.305f)
                val pOut = proj(cos(a) * inner, top, sin(a) * inner)
                aPath.rewind()
                aPath.moveTo(pIn[0], pIn[1])
                aPath.lineTo(pOut[0], pOut[1])
                strokePath(native, aPath, Color(0.100f, 0.098f, 0.105f, 0.72f), max(1.2f * density, rPx * 0.012f))
            }
        }

        // ---- rim ring: dark band, bevel line, inner groove ------------------
        pathRing(aPath, r, top, WHEEL_SEG)
        strokePath(native, aPath, Color(1f, 1f, 1f, 0.30f), max(1.2f * density, rPx * 0.014f))
        pathRing(aPath, r * 0.905f, top, WHEEL_SEG)
        fillPath(native, aPath, Color(0.135f, 0.130f, 0.137f, 1f))
        strokePath(native, aPath, Color(1f, 1f, 1f, 0.12f), max(1f * density, rPx * 0.010f))

        // ---- hub: outer dark ring, cap, core ---------------------------------
        pathRing(aPath, r * 0.304f, top, 48)
        fillPath(native, aPath, Color(0.150f, 0.146f, 0.152f, 1f))
        pathRing(aPath, r * 0.292f, top, 48)
        strokePath(native, aPath, Color(0f, 0f, 0f, 0.45f), max(1.2f * density, rPx * 0.012f))
        pathRing(aPath, r * 0.224f, top, 48)
        fillPath(native, aPath, Color(0.205f, 0.198f, 0.196f, 1f))
        pathRing(aPath, r * 0.158f, top, 48)
        fillPath(native, aPath, Color(0.135f, 0.132f, 0.138f, 1f))

        // ---- sector labels + icon discs (disc-plane layout) -----------------
        drawLabels(scope, native, ws, ox, oy, rPx, step, rot)

        // ---- pointer -----------------------------------------------------------
        drawPointer(scope, native, ws, rPx, 1f + 0.10f * land)

        // ---- hub ring while spinning (dots chasing the ring) ------------------
        if (rolling) {
            val ringR = radiusPx(r * 0.222f * 0.52f)
            val acc = colors.primary
            strokePaint.color = argb(acc.copy(alpha = 0.85f))
            strokePaint.strokeWidth = max(1.6f * density, 2.5f * density)
            strokePaint.shader = null
            native.drawCircle(ox, oy, ringR, strokePaint)
            if (!reducedMotion) {
                val t = ws.rot * 2.2f + 3.0f
                for (k in 0..2) {
                    val a = t + k * 2f * PI.toFloat() / 3f
                    val fa = 0.25f + 0.65f * (0.5f + 0.5f * sin(t - k * 2f))
                    fillPaint.color = argb(Color(0.95f, 0.90f, 0.80f, fa))
                    fillPaint.shader = null
                    native.drawCircle(ox + cos(a) * ringR, oy + sin(a) * ringR, 2.6f * density, fillPaint)
                }
            }
        } else {
            // pivot core (the fade pointer is anchored on it)
            fillPaint.color = argb(Color(0.16f, 0.12f, 0.06f, 0.55f))
            fillPaint.shader = null
            native.drawCircle(ox, oy, radiusPx(r * 0.222f * 0.30f), fillPaint)
        }

        // ---- landing pulse: a soft ring growing off the rim ---------------------
        if (land > 0.01f) {
            val pr = 1.03f + 0.09f * (1f - land)
            pathRing(aPath, r * pr, top, WHEEL_SEG)
            strokePath(native, aPath, Color(1f, 0.88f, 0.72f, 0.30f * land), 5f * density)
        }

        // ---- dust motes -----------------------------------------------------------
        drawMotes(scope, state, pal, reducedMotion)
    }

    /**
     * Sector labels + icon discs in the disc's own plane (same constants as the
     * desktop): icon discs at 0.76 R, labels at 0.49 R, oriented so their tops
     * point away from the hub; the far half is turned around so it reads from
     * the near edge.
     */
    private fun drawLabels(
        scope: DrawScope,
        native: Canvas,
        ws: WheelState,
        ox: Float,
        oy: Float,
        rPx: Float,
        step: Float,
        rot: Float,
    ) {
        val options = ws.options
        val cvt = scope.drawContext.canvas
        for ((i, o) in options.withIndex()) {
            val a = (i + 0.5f) * step + rot
            val drawn = ws.drawnCount > 0 && ws.drawn.getOrElse(i) { false }
            val selected = ws.winner == i && !ws.spinning
            val cursor = ws.spinning && ws.current == i
            val sa = sin(a)
            val axis = screenAngle(cos(a), sin(a))
            val ang = if (sa >= 0f) -axis else PI.toFloat() - axis

            // icon disc at 0.76 R, kept round (reads as a button on the surface)
            val ir = (rPx * 0.095f).coerceIn(7f * density, 17f * density)
            val ip = proj(cos(a) * WHEEL_RADIUS * 0.76f, WHEEL_TOP_Y, sin(a) * WHEEL_RADIUS * 0.76f)
            val discCol = when {
                selected -> Color(0.99f, 0.95f, 0.86f, 1f)
                cursor -> Color(0.99f, 0.95f, 0.86f, 0.98f)
                drawn -> Color(0.62f, 0.60f, 0.58f, 0.50f)
                else -> Color(0.99f, 0.975f, 0.94f, 0.86f)
            }
            cvt.save()
            cvt.translate(ip[0], ip[1])
            cvt.rotate(ang * 180f / PI.toFloat())
            fillPaint.color = argb(discCol)
            fillPaint.shader = null
            native.drawCircle(0f, 0f, ir, fillPaint)
            tickPaint.color = argb(if (selected || cursor) Color(0.17f, 0.12f, 0.05f, 0.95f) else Color(0.25f, 0.19f, 0.12f, 0.80f))
            tickPaint.strokeWidth = max(1.6f * density, ir * 0.24f)
            aTick.rewind()
            aTick.moveTo(-ir * 0.34f, 0.02f * ir)
            aTick.lineTo(-ir * 0.08f, ir * 0.28f)
            aTick.lineTo(ir * 0.38f, -ir * 0.26f)
            native.drawPath(aTick, tickPaint)
            cvt.restore()

            // label at 0.49 R
            val lp = proj(cos(a) * WHEEL_RADIUS * 0.49f, WHEEL_TOP_Y, sin(a) * WHEEL_RADIUS * 0.49f)
            val avail = min(rPx * 0.30f, rPx * 0.60f * step / 0.55f)
            var px = (0.185f * rPx).coerceIn(13f * density, 23f * density)
            labelPaint.textSize = px
            val wm = labelPaint.measureText(o.label)
            if (wm > avail) {
                px = (px * avail / wm).coerceAtLeast(9f * density)
                labelPaint.textSize = px
            }
            labelPaint.color = argb(if (drawn) Color(0.24f, 0.19f, 0.12f, 0.62f) else Color(0.16f, 0.12f, 0.06f, 1f))
            cvt.save()
            cvt.translate(lp[0], lp[1])
            cvt.rotate(ang * 180f / PI.toFloat())
            val fm = labelPaint.fontMetrics
            native.drawText(o.label, 0f, -(fm.ascent + fm.descent) * 0.5f, labelPaint)
            cvt.restore()
        }
    }

    /** The fixed pointer: a radial fade wedge from 0.30 R out to the rim, in
     * the disc plane along POINTER_ANGLE, ending in a bead; the landing pulse
     * scales it. */
    private fun drawPointer(scope: DrawScope, native: Canvas, ws: WheelState, rPx: Float, pulseScale: Float) {
        val r = WHEEL_RADIUS
        val pa = POINTER_ANGLE
        val ux = cos(pa)
        val uz = sin(pa)
        val pxv = -uz
        val pzv = ux
        val r0 = r * 0.30f
        val r1 = r * pulseScale
        val halfHub = r * 0.30f * 0.30f
        val halfRim = min(r * 0.30f, r * 0.50f) * pulseScale
        project(ux * r0 + pxv * halfHub, WHEEL_TOP_Y, uz * r0 + pzv * halfHub, p0, 0)
        project(ux * r0 - pxv * halfHub, WHEEL_TOP_Y, uz * r0 - pzv * halfHub, p1, 0)
        project(ux * r1 - pxv * halfRim, WHEEL_TOP_Y, uz * r1 - pzv * halfRim, p2, 0)
        project(ux * r1 + pxv * halfRim, WHEEL_TOP_Y, uz * r1 + pzv * halfRim, p3, 0)
        aWedge.rewind()
        aWedge.moveTo(p0[0], p0[1])
        aWedge.lineTo(p1[0], p1[1])
        aWedge.lineTo(p2[0], p2[1])
        aWedge.lineTo(p3[0], p3[1])
        aWedge.close()
        val base = proj(ux * r0, WHEEL_TOP_Y, uz * r0)
        val tip = proj(ux * r1, WHEEL_TOP_Y, uz * r1)
        val a0 = 0.46f * pulseScale.coerceAtMost(1f)
        val shader = android.graphics.LinearGradient(
            base[0], base[1], tip[0], tip[1],
            intArrayOf(argb(Color(0.96f, 0.92f, 0.82f, a0 * 0.15f)), argb(Color(0.96f, 0.92f, 0.82f, a0))),
            floatArrayOf(0f, 1f),
            android.graphics.Shader.TileMode.CLAMP,
        )
        fillPaint.shader = shader
        fillPaint.color = argb(Color(0.96f, 0.92f, 0.82f, a0))
        native.drawPath(aWedge, fillPaint)
        fillPaint.shader = null
        // bead on the rim
        val b = proj(ux * r * 0.975f * pulseScale, WHEEL_TOP_Y, uz * r * 0.975f * pulseScale)
        val dr = rPx * 0.048f * pulseScale
        fillPaint.color = argb(Color(0.98f, 0.95f, 0.88f, 0.96f))
        native.drawCircle(b[0], b[1], dr, fillPaint)
        fillPaint.color = argb(Color(0.16f, 0.12f, 0.06f, 1f))
        native.drawCircle(b[0], b[1], dr * 0.46f, fillPaint)
    }

    private fun drawMotes(scope: DrawScope, state: LuckyState, pal: BoardPalette, reducedMotion: Boolean) {
        val ext = WHEEL_RADIUS + 2.4f
        val t = if (reducedMotion) 0f else state.time
        val native = scope.drawContext.canvas.nativeCanvas
        for (k in 0 until WHEEL_MOTE_COUNT) {
            val h1 = hash01(k * 1.37f + 0.1f)
            val h2 = hash01(k * 2.11f + 5.7f)
            val h3 = hash01(k * 3.71f + 9.2f)
            val x = (h1 - 0.5f) * 2f * ext + sin(t * 0.12f + h1 * 6.28f) * 0.35f
            val y = 1.3f + h3 * 4.3f + sin(t * 0.22f + h2 * 6.28f) * 0.30f
            val z = (h2 - 0.5f) * 2f * ext + cos(t * 0.10f + h3 * 6.28f) * 0.35f
            if (!project(x, y, z, o, 0)) continue
            val twinkle = if (reducedMotion) 0.55f else 0.5f + 0.5f * sin(t * (0.6f + h1 * 1.3f) + h2 * 6.28f)
            val rad = ((0.018f + h3 * 0.026f) * pxPerUnit * 2.2f * 1.4f).coerceAtLeast(1.2f * density)
            fillPaint.color = argb(pal.mote.copy(alpha = 0.55f * (0.55f + 0.45f * twinkle) * 0.9f))
            fillPaint.shader = null
            native.drawCircle(o[0], o[1], rad, fillPaint)
        }
    }
}
