package com.ksirf.luckygrid

import android.graphics.Canvas
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.PorterDuff
import android.graphics.PorterDuffXfermode
import android.graphics.RadialGradient
import android.graphics.Shader
import android.graphics.Typeface
import android.opengl.Matrix as GLMatrix
import androidx.compose.foundation.Canvas
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import kotlin.math.cos
import kotlin.math.hypot
import kotlin.math.pow
import kotlin.math.sin

private const val FOV_Y = 34f
private const val TARGET_X = 0f
private const val TARGET_Y = 0.16f
private const val TARGET_Z = 0.08f
private const val MOTE_COUNT = 26
private const val FAR_PLANE = 260f
private const val TEXT_SPACE = 100f // local text-layout units per tile face

/**
 * Software 3D view of the number board, drawn straight onto a Compose [Canvas].
 *
 * Geometry is projected with the same perspective camera model as the desktop
 * build (android.opengl.Matrix for the view/projection math) and painted back
 * to front with flat Material color roles, so the board takes its colors from
 * the active Material You scheme without any GPU pipeline.
 */
@Composable
fun BoardStage(state: LuckyState, modifier: Modifier = Modifier) {
    val palette = MaterialTheme.boardPalette
    val renderer = remember { BoardRenderer() }
    Canvas(modifier) { renderer.draw(this, state, palette) }
}

private class BoardRenderer {
    private val proj = FloatArray(16)
    private val view = FloatArray(16)
    private val vp = FloatArray(16)
    private val q = FloatArray(8)
    private val matVals = FloatArray(9)
    private var lastW = 0f
    private var wPx = 0f
    private var hPx = 0f
    private val path = Path()

    // Per-frame scratch, grown to the tile count
    private var order = IntArray(0)
    private var depth = FloatArray(0)

    private val textPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        textAlign = Paint.Align.CENTER
        typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
        // Glyph positions must stay fractional when the face matrix rescales text.
        isSubpixelText = true
        hinting = Paint.HINTING_OFF
    }
    private val textMatrix = Matrix()
    private val glowPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        xfermode = PorterDuffXfermode(PorterDuff.Mode.ADD)
    }

    private fun ensure(n: Int) {
        if (order.size < n) {
            order = IntArray(n)
            depth = FloatArray(n)
        }
    }

    private fun project(x: Float, y: Float, z: Float, out: FloatArray, off: Int) {
        val m = vp
        val cx = m[0] * x + m[4] * y + m[8] * z + m[12]
        val cy = m[1] * x + m[5] * y + m[9] * z + m[13]
        val cw = m[3] * x + m[7] * y + m[11] * z + m[15]
        lastW = cw
        val inv = if (cw != 0f) 1f / cw else 0f
        out[off] = (cx * inv * 0.5f + 0.5f) * wPx
        out[off + 1] = (0.5f - cy * inv * 0.5f) * hPx
    }

    /** Projects a quad (given clockwise from the viewer) into [path]. */
    private fun quad(
        ax: Float, ay: Float, az: Float,
        bx: Float, by: Float, bz: Float,
        cx: Float, cy: Float, cz: Float,
        dx: Float, dy: Float, dz: Float,
    ) {
        project(ax, ay, az, q, 0)
        project(bx, by, bz, q, 2)
        project(cx, cy, cz, q, 4)
        project(dx, dy, dz, q, 6)
        path.rewind()
        path.moveTo(q[0], q[1])
        path.lineTo(q[2], q[3])
        path.lineTo(q[4], q[5])
        path.lineTo(q[6], q[7])
        path.close()
    }

    fun draw(scope: DrawScope, st: LuckyState, pal: BoardPalette) {
        wPx = scope.size.width
        hPx = scope.size.height
        if (wPx <= 1f || hPx <= 1f) return
        val n = st.count
        if (n <= 0) return
        // Snapshot read: every animation step bumps frame, which invalidates this draw.
        val tick = st.frame
        if (tick < 0) return

        // ---- Stage backdrop ----------------------------------------------
        scope.drawRect(brush = Brush.verticalGradient(listOf(pal.bgTop, pal.bgBottom)))
        val tint = pal.stageTint
        scope.drawRect(
            brush = Brush.radialGradient(
                colors = listOf(tint.copy(alpha = 0.15f), tint.copy(alpha = 0.05f), Color.Transparent),
                center = Offset(wPx * 0.5f, hPx * 0.40f),
                radius = maxOf(wPx, hPx) * 0.78f,
            ),
        )

        ensure(n)

        // ---- Camera --------------------------------------------------------
        val aspect = (wPx / hPx).coerceIn(0.35f, 4f)
        // Portrait stages are width-limited: pull the camera back so the board fits.
        val fitAspect = if (aspect < 1.15f) (1.15f / aspect).pow(0.9f).coerceAtMost(2.4f) else 1f
        val cam = st.camera
        val dist = CAMERA_K * st.fitExtent * cam.zoom * fitAspect
        val cp = cos(cam.pitch)
        val sp = sin(cam.pitch)
        val ex = TARGET_X + dist * cp * sin(cam.yaw)
        val ey = TARGET_Y + dist * sp
        val ez = TARGET_Z + dist * cp * cos(cam.yaw)
        GLMatrix.perspectiveM(proj, 0, FOV_Y, aspect, 0.1f, FAR_PLANE)
        GLMatrix.setLookAtM(view, 0, ex, ey, ez, TARGET_X, TARGET_Y, TARGET_Z, 0f, 1f, 0f)
        GLMatrix.multiplyMM(vp, 0, proj, 0, view, 0)

        // ---- Ambient dust motes -------------------------------------------
        drawMotes(scope, st, pal)

        // ---- Board slab ----------------------------------------------------
        val bw = st.cols * PITCH + BOARD_PAD * 2f
        val bd = st.rows * PITCH + BOARD_PAD * 2f
        val bx0 = -bw * 0.5f
        val bx1 = bw * 0.5f
        val bz0 = -bd * 0.5f
        val bz1 = bd * 0.5f
        val bh = BOARD_HEIGHT

        drawShadow(scope, pal, bx0, bx1, bz0, bz1, 0.75f, 0.18f)
        drawShadow(scope, pal, bx0, bx1, bz0, bz1, 0.40f, 0.30f)

        val boardDark = lerp(pal.boardSide, pal.shadow, 0.26f)
        val boardMid = lerp(pal.boardSide, pal.shadow, 0.12f)
        if (ez > bz1) {
            quad(bx0, 0f, bz1, bx1, 0f, bz1, bx1, bh, bz1, bx0, bh, bz1)
            scope.drawPath(path, pal.boardSide)
        }
        if (ez < bz0) {
            quad(bx1, 0f, bz0, bx0, 0f, bz0, bx0, bh, bz0, bx1, bh, bz0)
            scope.drawPath(path, boardDark)
        }
        if (ex > bx1) {
            quad(bx1, 0f, bz0, bx1, 0f, bz1, bx1, bh, bz1, bx1, bh, bz0)
            scope.drawPath(path, boardMid)
        }
        if (ex < bx0) {
            quad(bx0, 0f, bz0, bx0, 0f, bz1, bx0, bh, bz1, bx0, bh, bz0)
            scope.drawPath(path, boardDark)
        }
        quad(bx0, bh, bz0, bx1, bh, bz0, bx1, bh, bz1, bx0, bh, bz1)
        scope.drawPath(path, pal.boardTop)
        scope.drawPath(path, pal.boardRim, style = Stroke(1.2f * scope.density))

        val native = scope.drawContext.canvas.nativeCanvas
        val haloColor = lerp(pal.haloPrimary, pal.haloSecondary, st.haloMix)
        val haloPulse = st.haloPulse()

        // Pool of light on the board under the highlighted block. Drawn before
        // the tiles so the raised block occludes it like a real light source.
        if (st.haloAmt > 0.004f) {
            val baseY = bh + 0.02f
            project(st.haloX, baseY, st.haloZ, q, 0)
            val px = q[0]
            val py = q[1]
            project(st.haloX + 1f, baseY, st.haloZ, q, 2)
            val unit = hypot(q[2] - px, q[3] - py).coerceAtLeast(1f)
            drawGlow(native, px, py, unit * (2.3f + 0.25f * haloPulse), haloColor, 0.40f * st.haloAmt)
            drawGlow(native, px, py, unit * (1.15f + 0.10f * haloPulse), haloColor, 0.30f * st.haloAmt)
        }

        // ---- Depth sort tiles, far to near ---------------------------------
        for (i in 0 until n) {
            val dx = st.tileX[i] - ex
            val dy = bh + TILE_HEIGHT + st.extra[i] - ey
            val dz = st.tileZ[i] - ez
            depth[i] = dx * dx + dy * dy + dz * dz
            order[i] = i
        }
        for (a in 1 until n) {
            val key = order[a]
            val dk = depth[key]
            var b = a - 1
            while (b >= 0 && depth[order[b]] < dk) {
                order[b + 1] = order[b]
                b--
            }
            order[b + 1] = key
        }

        // ---- Tiles: faces, then sheen and number, painted far to near ------
        val haloIdx = if (st.rolling) st.rollCurrent else st.selected?.let { it - st.range.min } ?: -1
        val half = TILE_SIZE * 0.5f
        for (k in 0 until n) {
            val i = order[k]
            val cxw = st.tileX[i]
            val czw = st.tileZ[i]
            val x0 = cxw - half
            val x1 = cxw + half
            val z0 = czw - half
            val z1 = czw + half
            val y0 = bh
            val y1 = bh + TILE_HEIGHT + st.extra[i] + st.flash[i] * 0.05f

            val glowS = smooth01(st.glow[i])
            val fl = st.flash[i]
            val isRoll = st.rolling && i == st.rollCurrent
            val isSel = (!st.rolling && st.selected != null && st.selected == st.range.value(i)) ||
                (isRoll && st.lockingIn)
            val isRolling = isRoll && !st.lockingIn
            val variant = (st.colorSeed[i] * 5f).toInt().coerceIn(0, 4)
            var top = pal.tileTops[variant]
            var side = pal.tileSides[variant]
            var ink = pal.number
            if (isSel) {
                top = lerp(top, pal.selectedTop, glowS)
                side = lerp(side, pal.selectedSide, glowS)
                ink = lerp(ink, pal.onSelected, glowS)
            } else if (isRolling) {
                top = lerp(top, pal.rollingTop, glowS)
                side = lerp(side, pal.rollingSide, glowS)
                ink = lerp(ink, pal.onRolling, glowS)
            }
            if (fl > 0.001f) {
                top = lerp(top, pal.number, fl * 0.20f)
                side = lerp(side, pal.number, fl * 0.10f)
            }
            val inkAlpha = ((st.extra[i] + TILE_HEIGHT) / 0.22f).coerceIn(0f, 1f)

            // Side faces (only those facing the eye)
            if (ez > z1) {
                quad(x0, y0, z1, x1, y0, z1, x1, y1, z1, x0, y1, z1)
                scope.drawPath(path, side)
            }
            if (ez < z0) {
                quad(x1, y0, z0, x0, y0, z0, x0, y1, z0, x1, y1, z0)
                scope.drawPath(path, lerp(side, pal.shadow, 0.30f))
            }
            if (ex > x1) {
                quad(x1, y0, z0, x1, y0, z1, x1, y1, z1, x1, y1, z0)
                scope.drawPath(path, lerp(side, pal.shadow, 0.12f))
            }
            if (ex < x0) {
                quad(x0, y0, z0, x0, y0, z1, x0, y1, z1, x0, y1, z0)
                scope.drawPath(path, lerp(side, pal.shadow, 0.22f))
            }
            // Top face; q now holds TL, TR, BR, BL of the projected top.
            quad(x0, y1, z0, x1, y1, z0, x1, y1, z1, x0, y1, z1)
            scope.drawPath(path, top)

            // Soft sheen on the highlighted block's top face, under its number.
            if (i == haloIdx && st.haloAmt > 0.004f) {
                val hx = 0.5f * (q[2] + q[6])
                val hy = 0.5f * (q[3] + q[7])
                val unit = hypot(q[2] - q[0], q[3] - q[1]).coerceAtLeast(1f)
                val amt = st.haloAmt
                drawGlow(
                    native, hx, hy,
                    unit * (1.0f + 0.25f * amt + 0.06f * haloPulse),
                    haloColor,
                    (0.20f + 0.06f * haloPulse) * amt,
                )
            }

            // Number, laid onto the top face plane. Drawn right after this tile
            // so nearer raised tiles painted later occlude it.
            if (inkAlpha >= 0.02f) {
                val tlx = q[0]
                val tly = q[1]
                val ux = q[2] - tlx
                val uy = q[3] - tly
                val vx = q[6] - tlx
                val vy = q[7] - tly
                if (hypot(ux, uy) >= 9f) {
                    // Text is laid out in a 100-unit face space (one tile top =
                    // 100 x 100) and the matrix scales that space onto the
                    // projected face. Layout at ~50px instead of ~0.5 units
                    // keeps Skia's glyph advances accurate.
                    val inv = 1f / TEXT_SPACE
                    matVals[0] = ux * inv
                    matVals[1] = vx * inv
                    matVals[2] = tlx + 0.5f * (ux + vx)
                    matVals[3] = uy * inv
                    matVals[4] = vy * inv
                    matVals[5] = tly + 0.5f * (uy + vy)
                    matVals[6] = 0f
                    matVals[7] = 0f
                    matVals[8] = 1f
                    textMatrix.setValues(matVals)
                    val label = st.range.value(i).toString()
                    val size = when (label.length) {
                        1 -> 64f
                        2 -> 52f
                        else -> 38.5f
                    }
                    textPaint.textSize = size
                    textPaint.color = ink.copy(alpha = inkAlpha).toArgb()
                    val save = native.save()
                    native.concat(textMatrix)
                    native.drawText(label, 0f, size * 0.36f, textPaint)
                    native.restoreToCount(save)
                }
            }
        }
    }

    private fun drawShadow(
        scope: DrawScope,
        pal: BoardPalette,
        bx0: Float, bx1: Float, bz0: Float, bz1: Float,
        grow: Float,
        alpha: Float,
    ) {
        quad(
            bx0 - grow, -0.01f, bz0 - grow,
            bx1 + grow, -0.01f, bz0 - grow,
            bx1 + grow, -0.01f, bz1 + grow,
            bx0 - grow, -0.01f, bz1 + grow,
        )
        scope.drawPath(path, Color.Black.copy(alpha = alpha))
    }

    private fun drawGlow(canvas: Canvas, x: Float, y: Float, radius: Float, color: Color, alpha: Float) {
        if (alpha <= 0.003f || radius <= 0.5f) return
        val a = alpha.coerceIn(0f, 1f)
        glowPaint.shader = RadialGradient(
            x, y, radius,
            intArrayOf(
                color.copy(alpha = a).toArgb(),
                color.copy(alpha = a * 0.32f).toArgb(),
                color.copy(alpha = 0f).toArgb(),
            ),
            floatArrayOf(0f, 0.45f, 1f),
            Shader.TileMode.CLAMP,
        )
        canvas.drawCircle(x, y, radius, glowPaint)
        glowPaint.shader = null
    }

    private fun drawMotes(scope: DrawScope, st: LuckyState, pal: BoardPalette) {
        val bw = st.cols * PITCH + BOARD_PAD * 2f
        val bd = st.rows * PITCH + BOARD_PAD * 2f
        val t = if (st.reducedMotion) 0f else st.time
        for (k in 0 until MOTE_COUNT) {
            val h1 = hash01(k * 3.17f + 0.5f)
            val h2 = hash01(k * 5.31f + 1.7f)
            val h3 = hash01(k * 7.73f + 2.9f)
            val h4 = hash01(k * 11.1f + 4.3f)
            val h5 = hash01(k * 13.7f + 6.1f)
            val h6 = hash01(k * 17.3f + 8.7f)
            val x = (h1 - 0.5f) * (bw + 5f) + sin(t * 0.31f + h4 * 6.283f) * 0.4f
            val y = 0.5f + h2 * 4.2f + sin(t * 0.47f + h5 * 6.283f) * 0.3f
            val z = (h3 - 0.5f) * (bd + 5f) + cos(t * 0.27f + h6 * 6.283f) * 0.4f
            project(x, y, z, q, 0)
            if (lastW <= 0.1f) continue
            val twinkle = if (st.reducedMotion) 0.5f else 0.5f + 0.5f * sin(t * 1.6f + h6 * 6.283f)
            val a = 0.06f + 0.16f * twinkle
            val r = (0.55f + h4 * 0.75f) * scope.density
            scope.drawCircle(pal.mote.copy(alpha = a), r, Offset(q[0], q[1]))
        }
    }
}
