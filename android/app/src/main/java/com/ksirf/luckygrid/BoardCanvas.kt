package com.ksirf.luckygrid

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Matrix
import android.graphics.Paint
import android.graphics.PorterDuff
import android.graphics.PorterDuffColorFilter
import android.graphics.PorterDuffXfermode
import android.graphics.RadialGradient
import android.graphics.Rect
import android.graphics.RectF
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
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.hypot
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sin

private const val MOTE_COUNT = 26
private const val TEXT_SPACE = 100f // face-space units across one tile top
private const val DIGIT_COLS = 5
private const val DIGIT_CELL_W = 96
private const val DIGIT_CELL_H = 132
// Indexed drawVertices uses 16-bit indices. Chunks stay within signed 16-bit
// vertex indices too (8191 tiles * 4 verts = 32764 verts, max index 32762).
private const val BATCH_CHUNK = 8191
private const val DIGIT_ASPECT = 352f / 256f
// Face-space width of one digit cell (fraction of the tile face), by digit count.
private val DIGIT_FACE_W = floatArrayOf(0.36f, 0.27f, 0.20f, 0.165f, 0.14f)
// Resting tiles show their number once a tile top is at least this many px wide.
private const val NUMBER_MIN_FACE_PX = 10f
private const val NUMBER_FULL_FACE_PX = 16f
// Clip-space near-plane epsilon: a projected vertex is in front of the camera
// only when its clip-space w (= -z_view) is positive and the point is not
// behind the near plane (z_clip + w_clip >= 0).
private const val NEAR_W_EPS = 1e-4f

/**
 * 3D view of the number board, drawn onto a Compose [Canvas].
 *
 * Geometry is projected with the same perspective camera model as the desktop
 * build (android.opengl.Matrix for the view/projection math) and painted with
 * flat Material color roles, so the board takes its colors from the active
 * Material You scheme.
 *
 * Already-drawn blocks only lose height (top drops by [DRAWN_SINK]) and dim;
 * their footprint is never shrunk.
 *
 * Small boards (up to [SMALL_BOARD_LIMIT] blocks) paint every block as a depth
 * sorted set of faces. Large boards (up to 182 x 181) batch the visible resting
 * block tops into one indexed `drawVertices` mesh — rebuilt only when the
 * camera (or a tile state) changes — and paint the few highlighted / animated
 * blocks on top. Every polygon is clipped against the near plane, and the
 * batch is limited to the tiles inside the view frustum, so flying the camera
 * into a corner or right down onto a block never produces smeared huge
 * polygons or wastefully draws the whole grid.
 *
 * Numbers are composed from a cached digit atlas instead of per-tile text
 * layout, and are hidden when a block is too small to read.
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
    private val invVp = FloatArray(16)
    private val q = FloatArray(8)
    private val matVals = FloatArray(9)
    private var lastW = 0f
    private var lastNearIn = false
    private var wPx = 0f
    private var hPx = 0f
    private val path = Path()

    // Camera eye (world space) for the current frame.
    private var eyeX = 0f
    private var eyeY = 0f
    private var eyeZ = 0f

    // Near-plane clipping scratch
    private val polyPts = FloatArray(12) // 4 corners * xyz
    private val clipIn = FloatArray(16) // 4 vertices * (x, y, z, w)
    private val clipTmp = FloatArray(24) // up to 6 vertices * 4
    private val polyOut = FloatArray(16) // up to 6 vertices * (x, y)

    // Visible region on the board plane, in world XZ (tile-top plane).
    private var visFull = true
    private var visX0 = 0f
    private var visX1 = 0f
    private var visZ0 = 0f
    private var visZ1 = 0f

    // Per-frame scratch for the small renderer / dynamic tiles
    private var order = IntArray(0)
    private var depth = FloatArray(0)

    // ---- backdrop brushes (cached: no per-frame allocation) -----------------
    private var bgBrush: Brush? = null
    private var tintBrush: Brush? = null
    private var bgKeyW = -1f
    private var bgKeyH = -1f
    private var bgKeyPal = Int.MIN_VALUE

    // ---- digit atlas (numbers are composed straight from it) ---------------
    private val digitAtlas: Bitmap = buildDigitAtlas()
    private val digitSrc = Array(10) { d ->
        val cx = (d % DIGIT_COLS) * DIGIT_CELL_W
        val cy = (d / DIGIT_COLS) * DIGIT_CELL_H
        Rect(cx, cy, cx + DIGIT_CELL_W, cy + DIGIT_CELL_H)
    }
    // Four reusable paints, one per ink colour, tinted with a colour filter over
    // the white digit atlas. Composing a number is a handful of drawBitmap
    // calls on the existing atlas bitmap, so no bitmap is ever allocated or
    // cached per value (that allocation burst is what stuttered when the camera
    // flew in to a winner on a large board).
    private val inkEveryday = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
    private val inkDrawn = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
    private val inkSelected = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
    private val inkRolling = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
    private var inkSig = 0
    private val numberDst = RectF()
    private val faceMatrix = Matrix()

    // ---- batched renderer (large boards, compact visible-only mesh) --------
    private var batchCount = -1
    private var batchColorSeed: FloatArray? = null
    private var batchPaletteSig = 0
    private var batchDrawnVersion = -1
    private var batchSelSig = Int.MIN_VALUE
    private var batchTiles = 0 // tiles actually submitted this frame
    private var batchVertsN = 0 // floats used in batchVerts
    private var batchVerts = FloatArray(0) // projected, 4 corners * (x, y) per tile
    // drawVertices' JNI computes the texs pointer as texs + vertsOffset even when
    // texs is null, so a zero-filled texs array of the same shape as verts is
    // passed to keep non-zero vertex offsets safe (no shader -> texs unused).
    private var batchTexs = FloatArray(0)
    private var batchColors = IntArray(0) // 4 ARGB per tile
    private var batchIndices = ShortArray(0) // 6 per tile, chunk-local
    private val batchVp = FloatArray(16)
    private var batchW = -1f
    private var batchH = -1f
    private var batchNeedsRebuild = true
    private var batchDrawnAnimVersion = -1
    // Tiles that straddle the near plane: their visible part is drawn as a
    // clipped path right after the batch instead of as batch triangles.
    private var nearTiles = IntArray(0)
    private var nearColors = IntArray(0)
    private var nearCount = 0
    private var dynamicTiles = IntArray(0)
    private val vertexPaint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.DITHER_FLAG)

    private val glowPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        xfermode = PorterDuffXfermode(PorterDuff.Mode.ADD)
    }
    private val glowColors = IntArray(3)
    private val glowStops = floatArrayOf(0f, 0.45f, 1f)

    private fun buildDigitAtlas(): Bitmap {
        val w = DIGIT_COLS * DIGIT_CELL_W
        val h = 2 * DIGIT_CELL_H
        val bmp = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        val c = Canvas(bmp)
        val p = Paint(Paint.ANTI_ALIAS_FLAG or Paint.SUBPIXEL_TEXT_FLAG).apply {
            color = android.graphics.Color.WHITE
            textAlign = Paint.Align.CENTER
            typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
            textSize = DIGIT_CELL_W / 0.556f // digits advance ~0.556 em
        }
        val baseline = DIGIT_CELL_H * 0.5f + p.textSize * 0.36f
        for (d in 0 until 10) {
            val cx = (d % DIGIT_COLS) * DIGIT_CELL_W + DIGIT_CELL_W * 0.5f
            val cy = (d / DIGIT_COLS) * DIGIT_CELL_H
            c.drawText(d.toString(), cx, cy + baseline, p)
        }
        return bmp
    }

    /** Re-tints the four number paints when the Material palette changes. */
    private fun syncInk(pal: BoardPalette) {
        val sig = pal.number.toArgb() * 31 + pal.numberDrawn.toArgb()
        if (sig == inkSig) return
        inkSig = sig
        val filter = { argb: Int -> PorterDuffColorFilter(argb, PorterDuff.Mode.SRC_IN) }
        inkEveryday.colorFilter = filter(pal.number.toArgb())
        inkDrawn.colorFilter = filter(pal.numberDrawn.toArgb())
        inkSelected.colorFilter = filter(pal.onSelected.toArgb())
        inkRolling.colorFilter = filter(pal.onRolling.toArgb())
    }

    /**
     * Draws [value] on the tile top described by [faceMatrix] (which maps the
     * centred face space [-50, 50] x [-50, 50] onto the projected top face).
     * Composed directly from the shared digit atlas with a colour-filtered
     * paint: no per-value bitmap is allocated.
     */
    private fun drawNumber(native: Canvas, value: Int, ink: Float, alpha: Float, faceMatrix: Matrix) {
        val digits = digitCount(value)
        val gw = DIGIT_FACE_W[digits - 1]
        val totalW = gw * TEXT_SPACE * digits
        val h = gw * DIGIT_ASPECT * TEXT_SPACE
        val paint = when {
            ink >= 2.5f -> inkSelected
            ink >= 1.5f -> inkRolling
            ink >= 0.5f -> inkDrawn
            else -> inkEveryday
        }
        paint.alpha = (alpha.coerceIn(0f, 1f) * 255f).toInt()
        val save = native.save()
        native.concat(faceMatrix)
        val left = -totalW * 0.5f
        val top = -h * 0.5f
        var place = 1
        repeat(digits - 1) { place *= 10 }
        for (dIdx in 0 until digits) {
            val dv = (value / place) % 10
            numberDst.set(left + dIdx * gw * TEXT_SPACE, top, left + (dIdx + 1) * gw * TEXT_SPACE, top + h)
            native.drawBitmap(digitAtlas, digitSrc[dv], numberDst, paint)
            place /= 10
        }
        native.restoreToCount(save)
    }

    /** Sets [faceMatrix] so face space maps TL, TR, BL of the projected top onto it. */
    private fun setFaceMatrix(tlx: Float, tly: Float, ux: Float, uy: Float, vx: Float, vy: Float) {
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
        faceMatrix.setValues(matVals)
    }

    private fun ensureSort(n: Int) {
        if (order.size < n) {
            order = IntArray(n)
            depth = FloatArray(n)
        }
    }

    private fun ensureDynamic(need: Int) {
        if (dynamicTiles.size < need) {
            var cap = maxOf(dynamicTiles.size, 64)
            while (cap < need) cap *= 2
            dynamicTiles = IntArray(cap)
        }
    }

    private fun ensureNear(need: Int) {
        if (nearTiles.size < need) {
            var cap = maxOf(nearTiles.size, 16)
            while (cap < need) cap *= 2
            nearTiles = IntArray(cap)
            nearColors = IntArray(cap)
        }
    }

    private fun ensureBatch(capTiles: Int) {
        if (batchVerts.size < capTiles * 8) {
            batchVerts = FloatArray(capTiles * 8)
            batchTexs = FloatArray(capTiles * 8)
        }
        if (batchColors.size < capTiles * 4) batchColors = IntArray(capTiles * 4)
        if (batchIndices.size < capTiles * 6) batchIndices = ShortArray(capTiles * 6)
    }

    /**
     * Projects a point. Returns clip-space w; sets [lastNearIn] when the point
     * is in front of the near plane. Screen coordinates are only written when
     * the point is safely in front (never huge garbage for points behind the
     * camera).
     */
    private fun project(x: Float, y: Float, z: Float, out: FloatArray, off: Int): Float {
        val m = vp
        val cx = m[0] * x + m[4] * y + m[8] * z + m[12]
        val cy = m[1] * x + m[5] * y + m[9] * z + m[13]
        val cz = m[2] * x + m[6] * y + m[10] * z + m[14]
        val cw = m[3] * x + m[7] * y + m[11] * z + m[15]
        lastW = cw
        val inFront = cw > NEAR_W_EPS && (cz + cw) >= 0f
        lastNearIn = inFront
        if (inFront) {
            val inv = 1f / cw
            out[off] = (cx * inv * 0.5f + 0.5f) * wPx
            out[off + 1] = (0.5f - cy * inv * 0.5f) * hPx
        } else {
            out[off] = 0f
            out[off + 1] = 0f
        }
        return cw
    }

    /**
     * Clips a convex polygon of [count] 3D points (xyz in [pts]) against the
     * near plane in homogeneous clip space, then projects it to screen space.
     * Writes screen x,y pairs into [out] and returns the vertex count (0 when
     * the whole polygon is behind the near plane, or < 3 when nothing visible).
     */
    private fun projectPoly(pts: FloatArray, count: Int, out: FloatArray): Int {
        val m = vp
        for (i in 0 until count) {
            val o = i * 3
            val x = pts[o]
            val y = pts[o + 1]
            val z = pts[o + 2]
            val c = i * 4
            clipIn[c] = m[0] * x + m[4] * y + m[8] * z + m[12]
            clipIn[c + 1] = m[1] * x + m[5] * y + m[9] * z + m[13]
            clipIn[c + 2] = m[2] * x + m[6] * y + m[10] * z + m[14]
            clipIn[c + 3] = m[3] * x + m[7] * y + m[11] * z + m[15]
        }
        // Sutherland-Hodgman against the near plane: z + w >= 0.
        var n = 0
        var prev = count - 1
        for (cur in 0 until count) {
            val pc = prev * 4
            val cc = cur * 4
            val pIn = clipIn[pc + 2] + clipIn[pc + 3] >= 0f && clipIn[pc + 3] > NEAR_W_EPS
            val cIn = clipIn[cc + 2] + clipIn[cc + 3] >= 0f && clipIn[cc + 3] > NEAR_W_EPS
            if (pIn != cIn) {
                val pv = clipIn[pc + 2] + clipIn[pc + 3]
                val cv = clipIn[cc + 2] + clipIn[cc + 3]
                val denom = pv - cv
                val t = if (abs(denom) > 1e-9f) (pv / denom).coerceIn(0f, 1f) else 0f
                val t4 = n * 4
                clipTmp[t4] = clipIn[pc] + (clipIn[cc] - clipIn[pc]) * t
                clipTmp[t4 + 1] = clipIn[pc + 1] + (clipIn[cc + 1] - clipIn[pc + 1]) * t
                clipTmp[t4 + 2] = clipIn[pc + 2] + (clipIn[cc + 2] - clipIn[pc + 2]) * t
                clipTmp[t4 + 3] = clipIn[pc + 3] + (clipIn[cc + 3] - clipIn[pc + 3]) * t
                n++
            }
            if (cIn) {
                val t4 = n * 4
                clipTmp[t4] = clipIn[cc]
                clipTmp[t4 + 1] = clipIn[cc + 1]
                clipTmp[t4 + 2] = clipIn[cc + 2]
                clipTmp[t4 + 3] = clipIn[cc + 3]
                n++
            }
            prev = cur
        }
        if (n < 3) {
            // all vertices were behind the near plane (or degenerate)
            return 0
        }
        for (i in 0 until n) {
            val c = i * 4
            val cw = clipTmp[c + 3]
            if (cw <= NEAR_W_EPS) return 0
            val inv = 1f / cw
            out[i * 2] = (clipTmp[c] * inv * 0.5f + 0.5f) * wPx
            out[i * 2 + 1] = (0.5f - clipTmp[c + 1] * inv * 0.5f) * hPx
        }
        return n
    }

    /**
     * Fills a near-plane-clipped convex quad into [path]. Returns false when
     * the quad is completely behind the near plane.
     */
    private fun quadPath(
        ax: Float, ay: Float, az: Float,
        bx: Float, by: Float, bz: Float,
        cx: Float, cy: Float, cz: Float,
        dx: Float, dy: Float, dz: Float,
    ): Boolean {
        polyPts[0] = ax; polyPts[1] = ay; polyPts[2] = az
        polyPts[3] = bx; polyPts[4] = by; polyPts[5] = bz
        polyPts[6] = cx; polyPts[7] = cy; polyPts[8] = cz
        polyPts[9] = dx; polyPts[10] = dy; polyPts[11] = dz
        val n = projectPoly(polyPts, 4, polyOut)
        path.rewind()
        if (n < 3) return false
        path.moveTo(polyOut[0], polyOut[1])
        for (k in 1 until n) path.lineTo(polyOut[k * 2], polyOut[k * 2 + 1])
        path.close()
        return true
    }

    /** Projects a quad (given clockwise from the viewer) into [path]. */
    private fun quad(
        ax: Float, ay: Float, az: Float,
        bx: Float, by: Float, bz: Float,
        cx: Float, cy: Float, cz: Float,
        dx: Float, dy: Float, dz: Float,
    ) {
        quadPath(ax, ay, az, bx, by, bz, cx, cy, cz, dx, dy, dz)
    }

    private fun paletteSig(pal: BoardPalette): Int {
        var h = 17
        for (c in pal.tileTops) h = h * 31 + c.toArgb()
        h = h * 31 + pal.drawnTile.toArgb()
        return h
    }

    private fun paletteFullSig(pal: BoardPalette): Int {
        var h = paletteSig(pal)
        h = h * 31 + pal.bgTop.toArgb()
        h = h * 31 + pal.bgBottom.toArgb()
        h = h * 31 + pal.stageTint.toArgb()
        return h
    }

    private fun updateBackdrop(w: Float, h: Float, pal: BoardPalette) {
        val key = paletteFullSig(pal)
        if (key == bgKeyPal && w == bgKeyW && h == bgKeyH && bgBrush != null) return
        bgKeyPal = key
        bgKeyW = w
        bgKeyH = h
        bgBrush = Brush.verticalGradient(listOf(pal.bgTop, pal.bgBottom))
        val tint = pal.stageTint
        tintBrush = Brush.radialGradient(
            listOf(tint.copy(alpha = 0.15f), tint.copy(alpha = 0.05f), Color.Transparent),
            center = Offset(w * 0.5f, h * 0.40f),
            radius = maxOf(w, h) * 0.78f,
        )
    }

    // -----------------------------------------------------------------------
    // Frustum-visible tile range (bounds the batch and the per-tile loops)
    // -----------------------------------------------------------------------

    /**
     * Computes the world XZ rectangle of the tile-top plane that can appear on
     * screen, from the four screen-corner rays. Falls back to the whole board
     * when a corner ray does not meet the plane in front of the camera (very
     * low pitch looking toward the horizon).
     */
    private fun computeVisibleRegion(st: LuckyState, bh: Float) {
        visFull = true
        if (!GLMatrix.invertM(invVp, 0, vp, 0)) return
        val planeY = bh + TILE_HEIGHT + 0.02f
        var x0 = Float.MAX_VALUE
        var x1 = -Float.MAX_VALUE
        var z0 = Float.MAX_VALUE
        var z1 = -Float.MAX_VALUE
        for (k in 0 until 4) {
            val nx = if (k and 1 == 0) -1f else 1f
            val ny = if (k and 2 == 0) -1f else 1f
            // unproject the NDC corner at the near plane (z = -1)
            val inv = invVp
            val wx = inv[0] * nx + inv[4] * ny + inv[8] * -1f + inv[12]
            val wy = inv[1] * nx + inv[5] * ny + inv[9] * -1f + inv[13]
            val wz = inv[2] * nx + inv[6] * ny + inv[10] * -1f + inv[14]
            val ww = inv[3] * nx + inv[7] * ny + inv[11] * -1f + inv[15]
            if (abs(ww) < 1e-9f) return
            val invW = 1f / ww
            val px = wx * invW
            val py = wy * invW
            val pz = wz * invW
            val dx = px - eyeX
            val dy = py - eyeY
            val dz = pz - eyeZ
            if (dy >= -1e-3f) return
            val t = (planeY - eyeY) / dy
            if (t <= 0f || t > 1e6f) return
            val hx = eyeX + dx * t
            val hz = eyeZ + dz * t
            if (hx < x0) x0 = hx
            if (hx > x1) x1 = hx
            if (hz < z0) z0 = hz
            if (hz > z1) z1 = hz
        }
        val pad = PITCH * 1.5f
        visX0 = x0 - pad
        visX1 = x1 + pad
        visZ0 = z0 - pad
        visZ1 = z1 + pad
        visFull = false
    }

    private fun visibleRows(st: LuckyState): IntRange {
        val rows = st.rows
        if (rows <= 0) return IntRange.EMPTY
        if (visFull) return 0 until rows
        val half = (rows - 1) * 0.5f
        val r0 = floor(visZ0 / PITCH + half - 1f).toInt().coerceIn(0, rows - 1)
        val r1 = ceil(visZ1 / PITCH + half + 1f).toInt().coerceIn(0, rows - 1)
        return if (r0 <= r1) r0..r1 else IntRange.EMPTY
    }

    private fun visibleCols(st: LuckyState, row: Int): IntRange {
        val cols = st.cols
        val n = st.count
        val rowStart = row * cols
        val rowLen = minOf(cols, n - rowStart)
        if (rowLen <= 0) return IntRange.EMPTY
        if (visFull) return 0 until rowLen
        // the last (possibly partial) row is centred under the rows above it
        val colOff = (cols - rowLen) * 0.5f
        val base = (cols - 1) * 0.5f - colOff
        val c0 = floor(visX0 / PITCH + base - 1f).toInt().coerceIn(0, rowLen - 1)
        val c1 = ceil(visX1 / PITCH + base + 1f).toInt().coerceIn(0, rowLen - 1)
        return if (c0 <= c1) c0..c1 else IntRange.EMPTY
    }

    // -----------------------------------------------------------------------
    // Batched renderer (large boards)
    // -----------------------------------------------------------------------

    private fun rebuildBatch(st: LuckyState, pal: BoardPalette, bh: Float) {
        val n = st.count
        val cols = st.cols
        computeVisibleRegion(st, bh)
        val rowsRange = visibleRows(st)
        // worst-case tiles in the visible range: bound the capacity we need
        var capHint = 0
        for (r in rowsRange) {
            val cr = visibleCols(st, r)
            if (!cr.isEmpty()) capHint += cr.last - cr.first + 1
        }
        if (capHint <= 0) capHint = 1
        ensureBatch(capHint)
        nearCount = 0
        val topArgb = IntArray(pal.tileTops.size) { pal.tileTops[it].toArgb() }
        val dimArgb = pal.drawnTile.toArgb()
        val selIdx = if (!st.rolling && st.selected != null) st.selected!! - st.range.min else -1
        val rollIdx = if (st.rolling) st.rollCurrent else -1
        val half = TILE_SIZE * 0.5f
        val v = batchVerts
        val viewW = wPx
        val viewH = hPx
        var m = 0
        for (r in rowsRange) {
            val rowStart = r * cols
            val cRange = visibleCols(st, r)
            if (cRange.isEmpty()) continue
            for (c in cRange) {
                val i = rowStart + c
                if (i >= n) continue
                val cx = st.tileX[i]
                val cz = st.tileZ[i]
                val y = bh + TILE_HEIGHT + st.extra[i] - DRAWN_SINK * st.drawn[i]
                val x0 = cx - half
                val x1 = cx + half
                val z0 = cz - half
                val z1 = cz + half
                // project the four corners with near-plane classification
                val o = m * 8
                val w0 = project(x0, y, z0, v, o)
                val in0 = lastNearIn
                val w1 = project(x1, y, z0, v, o + 2)
                val in1 = lastNearIn
                val w2 = project(x1, y, z1, v, o + 4)
                val in2 = lastNearIn
                val w3 = project(x0, y, z1, v, o + 6)
                val in3 = lastNearIn
                val allIn = in0 && in1 && in2 && in3
                val anyIn = in0 || in1 || in2 || in3
                if (!anyIn) continue // fully behind the near plane / camera
                val variant = (st.colorSeed[i] * 5f).toInt().coerceIn(0, topArgb.size - 1)
                val col = if (st.drawnFlags[i]) dimArgb else topArgb[variant]
                val highlight = i == selIdx || i == rollIdx
                if (!allIn) {
                    // straddles the near plane: drawn as a clipped path instead
                    if (!highlight) {
                        ensureNear(nearCount + 1)
                        nearTiles[nearCount] = i
                        nearColors[nearCount] = col
                        nearCount++
                    }
                    continue
                }
                if (!highlight) {
                    // screen-space cull: off-screen quads cost nothing
                    val minX = min(min(v[o], v[o + 2]), min(v[o + 4], v[o + 6]))
                    val maxX = max(max(v[o], v[o + 2]), max(v[o + 4], v[o + 6]))
                    val minY = min(min(v[o + 1], v[o + 3]), min(v[o + 5], v[o + 7]))
                    val maxY = max(max(v[o + 1], v[o + 3]), max(v[o + 5], v[o + 7]))
                    if (maxX < -2f || minX > viewW + 2f || maxY < -2f || minY > viewH + 2f) {
                        continue
                    }
                }
                // (suppress unused warnings for w0..w3)
                if (w0.isNaN() || w1.isNaN() || w2.isNaN() || w3.isNaN()) continue
                val cIdx = m * 4
                if (highlight) {
                    batchColors[cIdx] = 0
                    batchColors[cIdx + 1] = 0
                    batchColors[cIdx + 2] = 0
                    batchColors[cIdx + 3] = 0
                } else {
                    batchColors[cIdx] = col
                    batchColors[cIdx + 1] = col
                    batchColors[cIdx + 2] = col
                    batchColors[cIdx + 3] = col
                }
                val iIdx = m * 6
                val base = (m % BATCH_CHUNK) * 4
                batchIndices[iIdx] = base.toShort()
                batchIndices[iIdx + 1] = (base + 1).toShort()
                batchIndices[iIdx + 2] = (base + 2).toShort()
                batchIndices[iIdx + 3] = base.toShort()
                batchIndices[iIdx + 4] = (base + 2).toShort()
                batchIndices[iIdx + 5] = (base + 3).toShort()
                m++
            }
        }
        batchTiles = m
        batchVertsN = m * 8
        batchCount = n
        batchColorSeed = st.colorSeed
        batchPaletteSig = paletteSig(pal)
        batchDrawnVersion = st.drawnVersion
        val selSig = selIdx * 4099 + (rollIdx + 1)
        batchSelSig = selSig
        System.arraycopy(vp, 0, batchVp, 0, 16)
        batchW = wPx
        batchH = hPx
        batchNeedsRebuild = false
    }

    // The float[] drawVertices overload is the only one that accepts 16-bit
    // indices (the API 29+ overload takes int[] indices); it is deprecated but
    // still functional on every supported API level.
    @Suppress("DEPRECATION")
    private fun drawBatch(scope: DrawScope, native: Canvas, st: LuckyState, pal: BoardPalette, bh: Float) {
        val n = st.count
        val selIdxB = if (!st.rolling && st.selected != null) st.selected!! - st.range.min else -1
        val rollIdxB = if (st.rolling) st.rollCurrent else -1
        var rebuild = batchNeedsRebuild ||
            batchCount != n ||
            batchColorSeed !== st.colorSeed ||
            batchPaletteSig != paletteSig(pal) ||
            batchDrawnVersion != st.drawnVersion ||
            batchSelSig != selIdxB * 4099 + (rollIdxB + 1) ||
            batchW != wPx || batchH != hPx ||
            st.drawnAnimVersion != batchDrawnAnimVersion
        if (!rebuild) {
            for (k in 0 until 16) {
                if (batchVp[k] != vp[k]) {
                    rebuild = true
                    break
                }
            }
        }
        if (rebuild) {
            rebuildBatch(st, pal, bh)
            batchDrawnAnimVersion = st.drawnAnimVersion
        }
        if (batchTiles == 0) return
        // large boards fade in as a whole after a range change
        val alpha = smooth01((st.time - st.boardBuiltAt) / 0.35f).coerceIn(0f, 1f)
        if (alpha <= 0.004f) return
        vertexPaint.alpha = (alpha * 255f).toInt()
        val total = batchTiles
        var s = 0
        while (s < total) {
            val e = minOf(s + BATCH_CHUNK, total)
            // Android's drawVertices counts `vertexCount` in floats (two per
            // vertex): (e - s) tiles * 4 corners * 2 floats.
            native.drawVertices(
                Canvas.VertexMode.TRIANGLES,
                (e - s) * 8,
                batchVerts, s * 8,
                batchTexs, s * 8,
                batchColors, s * 4,
                batchIndices, s * 6, (e - s) * 6,
                vertexPaint,
            )
            s = e
        }
        // tiles straddling the near plane: draw their clipped visible part
        if (nearCount > 0) {
            val half = TILE_SIZE * 0.5f
            for (k in 0 until nearCount) {
                val i = nearTiles[k]
                val cx = st.tileX[i]
                val cz = st.tileZ[i]
                val y = bh + TILE_HEIGHT - DRAWN_SINK * st.drawn[i]
                if (quadPath(cx - half, y, cz - half, cx + half, y, cz - half,
                        cx + half, y, cz + half, cx - half, y, cz + half)) {
                    scope.drawPath(path, Color(nearColors[k]))
                }
            }
        }
    }

    /** Numbers on resting tiles, only for the few tiles large enough on screen. */
    private fun drawRestingNumbers(
        native: Canvas, st: LuckyState, pal: BoardPalette, bh: Float, haloIdx: Int,
    ) {
        // Fast path: if even the closest tile of the board projects smaller than
        // the readable minimum there is nothing to draw — skip the whole grid.
        val rowsRange = visibleRows(st)
        if (rowsRange.isEmpty()) return
        val half = TILE_SIZE * 0.5f
        val topY = bh + TILE_HEIGHT
        val cols = st.cols
        for (r in rowsRange) {
            val rowStart = r * cols
            val cRange = visibleCols(st, r)
            if (cRange.isEmpty()) continue
            for (c in cRange) {
                val i = rowStart + c
                if (i >= st.count) continue
                if (st.extra[i] != 0f || st.flash[i] > 0.001f || st.glow[i] > 0.001f || i == haloIdx) continue
                val y = topY + st.extra[i] - DRAWN_SINK * st.drawn[i]
                val cx = st.tileX[i]
                val cz = st.tileZ[i]
                project(cx, y, cz, q, 0)
                if (!lastNearIn) continue
                if (q[0] < -80f || q[0] > wPx + 80f || q[1] < -80f || q[1] > hPx + 80f) continue
                project(cx - half, y, cz - half, q, 2)
                if (!lastNearIn) continue
                project(cx + half, y, cz - half, q, 4)
                if (!lastNearIn) continue
                project(cx - half, y, cz + half, q, 6)
                if (!lastNearIn) continue
                val ux = q[4] - q[2]
                val uy = q[5] - q[3]
                val vx = q[6] - q[2]
                val vy = q[7] - q[3]
                val facePx = hypot(ux, uy)
                if (facePx < NUMBER_MIN_FACE_PX) continue
                val fade = ((facePx - NUMBER_MIN_FACE_PX) / (NUMBER_FULL_FACE_PX - NUMBER_MIN_FACE_PX)).coerceIn(0f, 1f)
                setFaceMatrix(q[2], q[3], ux, uy, vx, vy)
                drawNumber(native, st.range.value(i), if (st.drawn[i] > 0.5f) 1f else 0f, fade, faceMatrix)
            }
        }
    }

    // -----------------------------------------------------------------------
    // Per-tile painter (small boards and dynamic tiles on large boards)
    // -----------------------------------------------------------------------

    private fun drawTileFull(
        scope: DrawScope, native: Canvas, st: LuckyState, pal: BoardPalette,
        i: Int, ex: Float, ez: Float, bh: Float,
        haloIdx: Int, haloColor: Color, haloPulse: Float,
    ) {
        val cxw = st.tileX[i]
        val czw = st.tileZ[i]
        val half = TILE_SIZE * 0.5f
        val x0 = cxw - half
        val x1 = cxw + half
        val z0 = czw - half
        val z1 = czw + half
        val y0 = bh
        val isRoll = st.rolling && i == st.rollCurrent
        val isSel = (!st.rolling && st.selected != null && st.selected == st.range.value(i)) ||
            (isRoll && st.lockingIn)
        val isRolling = isRoll && !st.lockingIn
        // already drawn this round: the block sinks lower and dims; the current
        // highlight keeps full height and brightness until it is released
        val drawn = if (!isSel && !isRoll) st.drawn[i] else 0f
        val y1 = bh + TILE_HEIGHT + st.extra[i] + st.flash[i] * 0.05f - DRAWN_SINK * drawn

        val glowS = smooth01(st.glow[i])
        val fl = st.flash[i]
        val variant = (st.colorSeed[i] * 5f).toInt().coerceIn(0, pal.tileTops.size - 1)
        var top = pal.tileTops[variant]
        var side = pal.tileSides[variant]
        var inkIdx = 0 // 0 everyday, 1 drawn, 2 rolling, 3 selected
        if (isSel) {
            top = lerp(top, pal.selectedTop, glowS)
            side = lerp(side, pal.selectedSide, glowS)
            inkIdx = 3
        } else if (isRolling) {
            top = lerp(top, pal.rollingTop, glowS)
            side = lerp(side, pal.rollingSide, glowS)
            inkIdx = 2
        }
        if (drawn > 0.001f) {
            top = lerp(top, pal.drawnTile, drawn)
            side = lerp(side, pal.drawnTileSide, drawn)
            inkIdx = 1
        }
        if (fl > 0.001f) {
            top = lerp(top, pal.number, fl * 0.20f)
            side = lerp(side, pal.number, fl * 0.10f)
        }
        val inkAlpha = ((st.extra[i] + TILE_HEIGHT) / 0.22f).coerceIn(0f, 1f)

        // Side faces (only those facing the eye); all faces are clipped against
        // the near plane so a tile right next to the camera never smears.
        if (ez > z1) {
            if (quadPath(x0, y0, z1, x1, y0, z1, x1, y1, z1, x0, y1, z1)) {
                scope.drawPath(path, side)
            }
        }
        if (ez < z0) {
            if (quadPath(x1, y0, z0, x0, y0, z0, x0, y1, z0, x1, y1, z0)) {
                scope.drawPath(path, lerp(side, pal.shadow, 0.30f))
            }
        }
        if (ex > x1) {
            if (quadPath(x1, y0, z0, x1, y0, z1, x1, y1, z1, x1, y1, z0)) {
                scope.drawPath(path, lerp(side, pal.shadow, 0.12f))
            }
        }
        if (ex < x0) {
            if (quadPath(x0, y0, z0, x0, y0, z1, x0, y1, z1, x0, y1, z0)) {
                scope.drawPath(path, lerp(side, pal.shadow, 0.22f))
            }
        }
        // Top face projected directly so q holds TL, TR, BR, BL for the sheen
        // and the number (only when all four corners are in front of the near
        // plane; otherwise the clipped path fill is used and text is skipped).
        val w0 = project(x0, y1, z0, q, 0)
        val in0 = lastNearIn
        val w1 = project(x1, y1, z0, q, 2)
        val in1 = lastNearIn
        val w2 = project(x1, y1, z1, q, 4)
        val in2 = lastNearIn
        val w3 = project(x0, y1, z1, q, 6)
        val in3 = lastNearIn
        val topOk = in0 && in1 && in2 && in3 && !w0.isNaN() && !w1.isNaN() && !w2.isNaN() && !w3.isNaN()
        if (topOk) {
            quad(x0, y1, z0, x1, y1, z0, x1, y1, z1, x0, y1, z1)
            scope.drawPath(path, top)
        } else if (quadPath(x0, y1, z0, x1, y1, z0, x1, y1, z1, x0, y1, z1)) {
            scope.drawPath(path, top)
        }

        if (!topOk) return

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

        // Number on the top face, drawn right after this tile so nearer raised
        // tiles painted later occlude it.
        if (inkAlpha >= 0.02f) {
            val tlx = q[0]
            val tly = q[1]
            val ux = q[2] - tlx
            val uy = q[3] - tly
            val vx = q[6] - tlx
            val vy = q[7] - tly
            val facePx = hypot(ux, uy)
            if (facePx >= 9f && facePx < 6000f) {
                setFaceMatrix(tlx, tly, ux, uy, vx, vy)
                drawNumber(native, st.range.value(i), inkIdx.toFloat(), inkAlpha, faceMatrix)
            }
        }
    }

    // -----------------------------------------------------------------------

    fun draw(scope: DrawScope, st: LuckyState, pal: BoardPalette) {
        wPx = scope.size.width
        hPx = scope.size.height
        if (wPx <= 1f || hPx <= 1f) return
        val n = st.count
        if (n <= 0) return
        // Snapshot read: every animation step bumps frame, which invalidates this draw.
        val tick = st.frame
        if (tick < 0) return
        syncInk(pal)
        updateBackdrop(wPx, hPx, pal)

        // ---- Stage backdrop ----------------------------------------------
        bgBrush?.let { scope.drawRect(brush = it) }
        tintBrush?.let { scope.drawRect(brush = it) }

        // ---- Camera --------------------------------------------------------
        val aspect = (wPx / hPx).coerceIn(0.35f, 4f)
        // Portrait stages are width-limited: pull the camera back so the board fits.
        val fitAspect = if (aspect < 1.15f) (1.15f / aspect).pow(0.9f).coerceAtMost(2.4f) else 1f
        val cam = st.camera
        val dist = CAMERA_K * st.fitExtent * cam.zoom * fitAspect
        val tx = cam.targetX()
        val ty = TARGET_Y
        val tz = cam.targetZ()
        val cp = cos(cam.pitch)
        val sp = sin(cam.pitch)
        val ex = tx + dist * cp * sin(cam.yaw)
        val ey = ty + dist * sp
        val ez = tz + dist * cp * cos(cam.yaw)
        eyeX = ex
        eyeY = ey
        eyeZ = ez
        val bw = st.cols * PITCH + BOARD_PAD * 2f
        val bd = st.rows * PITCH + BOARD_PAD * 2f
        // Near / far planes follow the camera distance so a 182 x 181 board
        // (~390 units away at fit, further when zoomed out) is never clipped.
        val boardRadius = hypot(bw, bd) * 0.5f
        val near = (dist * 0.05f).coerceIn(0.1f, 8f)
        val far = dist + boardRadius * 2f + 20f
        GLMatrix.perspectiveM(proj, 0, FOV_Y, aspect, near, far)
        // Stable up vector: world Y while the camera looks across the board,
        // blending to the horizontal "away from the eye" direction as pitch
        // nears straight down (the exact limit of the projected world-Y up
        // vector at the pole), so the image never rolls, snaps or flips.
        val upBlend = smooth01((cam.pitch - PITCH_UP_BLEND_START) / (PITCH_VIEW_MAX - PITCH_UP_BLEND_START))
        val awayX = -sin(cam.yaw)
        val awayZ = -cos(cam.yaw)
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
        st.viewLogicalH = hPx / scope.density
        st.viewFit = fitAspect
        st.viewDist = dist
        st.viewHpx = hPx

        // ---- Ambient dust motes -------------------------------------------
        drawMotes(scope, st, pal)

        // ---- Board slab ----------------------------------------------------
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
            if (quadPath(bx0, 0f, bz1, bx1, 0f, bz1, bx1, bh, bz1, bx0, bh, bz1)) {
                scope.drawPath(path, pal.boardSide)
            }
        }
        if (ez < bz0) {
            if (quadPath(bx1, 0f, bz0, bx0, 0f, bz0, bx0, bh, bz0, bx1, bh, bz0)) {
                scope.drawPath(path, boardDark)
            }
        }
        if (ex > bx1) {
            if (quadPath(bx1, 0f, bz0, bx1, 0f, bz1, bx1, bh, bz1, bx1, bh, bz0)) {
                scope.drawPath(path, boardMid)
            }
        }
        if (ex < bx0) {
            if (quadPath(bx0, 0f, bz0, bx0, 0f, bz1, bx0, bh, bz1, bx0, bh, bz0)) {
                scope.drawPath(path, boardDark)
            }
        }
        quadPath(bx0, bh, bz0, bx1, bh, bz0, bx1, bh, bz1, bx0, bh, bz1)
        scope.drawPath(path, pal.boardTop)
        scope.drawPath(path, pal.boardRim, style = Stroke(1.2f * scope.density))

        val native = scope.drawContext.canvas.nativeCanvas
        val haloColor = lerp(pal.haloPrimary, pal.haloSecondary, st.haloMix)
        val haloPulse = st.haloPulse()
        val large = n > SMALL_BOARD_LIMIT
        // On a huge board the highlight block is only a few pixels wide at the
        // overview, so its pool of light grows with the grid and stays visible.
        val beacon = if (large) maxOf(1f, maxOf(st.cols, st.rows) * 0.03f) else 1f

        // The frustum-visible range used this frame (large boards compute it
        // during the batch rebuild; small boards just cover everything).
        if (!large) {
            visFull = true
        }

        // Pool of light on the board under the highlighted block. Drawn before
        // the tiles so the raised block occludes it like a real light source.
        if (st.haloAmt > 0.004f) {
            val baseY = bh + 0.02f
            project(st.haloX, baseY, st.haloZ, q, 0)
            if (lastNearIn) {
                val px = q[0]
                val py = q[1]
                project(st.haloX + 1f, baseY, st.haloZ, q, 2)
                if (lastNearIn) {
                    val unit = hypot(q[2] - px, q[3] - py).coerceAtLeast(1f)
                    drawGlow(native, px, py, unit * (2.3f + 0.25f * haloPulse) * beacon, haloColor, 0.40f * st.haloAmt)
                    drawGlow(native, px, py, unit * (1.15f + 0.10f * haloPulse) * beacon, haloColor, 0.30f * st.haloAmt)
                    if (beacon > 1.5f && st.haloMix < 0.5f) {
                        // a tall soft pillar over the winner, readable from the overview
                        project(st.haloX, bh + TILE_HEIGHT + 1.5f * beacon, st.haloZ, q, 0)
                        if (lastNearIn) {
                            drawGlow(native, q[0], q[1], unit * 1.3f * beacon, haloColor, 0.16f * st.haloAmt)
                        }
                    }
                }
            }
        }

        val haloIdx = if (st.rolling) st.rollCurrent else st.selected?.let { it - st.range.min } ?: -1

        if (!large) {
            // ---- Small board: depth sort every tile, far to near -----------
            ensureSort(n)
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
            for (k in 0 until n) {
                drawTileFull(scope, native, st, pal, order[k], ex, ez, bh, haloIdx, haloColor, haloPulse)
            }
            return
        }

        // ---- Large board: batched visible tops + dynamic tiles on top ------
        // drawBatch rebuilds the batch (and the visible tile range) whenever
        // anything changed; after it returns the visible range is up to date.
        drawBatch(scope, native, st, pal, bh)
        val rowsRange = visibleRows(st)
        val cols = st.cols
        drawRestingNumbers(native, st, pal, bh, haloIdx)

        var dyn = 0
        for (r in rowsRange) {
            val rowStart = r * cols
            val cRange = visibleCols(st, r)
            if (cRange.isEmpty()) continue
            for (c in cRange) {
                val i = rowStart + c
                if (i >= n) continue
                // tiles currently sinking/rising and the highlighted ones are
                // repainted as full 3D tiles on top of the batch (normally a
                // handful; during the sink/rise animation a few dozen). Only
                // the affected tiles are removed from the batch.
                val animatingDrawn = (st.drawn[i] > 0.001f && st.drawn[i] < 0.999f)
                if (i == haloIdx || animatingDrawn ||
                    st.extra[i] != 0f || st.flash[i] > 0.001f || st.glow[i] > 0.001f
                ) {
                    ensureDynamic(dyn + 1)
                    dynamicTiles[dyn++] = i
                }
            }
        }
        // Sort the dynamic tiles far to near (tiny list; insertion sort).
        for (a in 1 until dyn) {
            val key = dynamicTiles[a]
            val dx = st.tileX[key] - ex
            val dy = bh + TILE_HEIGHT + st.extra[key] - ey
            val dz = st.tileZ[key] - ez
            val dk = dx * dx + dy * dy + dz * dz
            var b = a - 1
            while (b >= 0) {
                val o = dynamicTiles[b]
                val ox = st.tileX[o] - ex
                val oy = bh + TILE_HEIGHT + st.extra[o] - ey
                val oz = st.tileZ[o] - ez
                if (ox * ox + oy * oy + oz * oz >= dk) break
                dynamicTiles[b + 1] = o
                b--
            }
            dynamicTiles[b + 1] = key
        }
        for (k in 0 until dyn) {
            drawTileFull(scope, native, st, pal, dynamicTiles[k], ex, ez, bh, haloIdx, haloColor, haloPulse)
        }
        // straddling near-plane tiles that are sunk are drawn by the batch;
        // already handled inside drawBatch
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
        if (!x.isFinite() || !y.isFinite() || !radius.isFinite() || radius > 1e5f) return
        val a = alpha.coerceIn(0f, 1f)
        glowColors[0] = color.copy(alpha = a).toArgb()
        glowColors[1] = color.copy(alpha = a * 0.32f).toArgb()
        glowColors[2] = color.copy(alpha = 0f).toArgb()
        glowPaint.shader = RadialGradient(x, y, radius, glowColors, glowStops, Shader.TileMode.CLAMP)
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
            if (!lastNearIn || lastW <= 0.1f) continue
            val twinkle = if (st.reducedMotion) 0.5f else 0.5f + 0.5f * sin(t * 1.6f + h6 * 6.283f)
            val a = 0.06f + 0.16f * twinkle
            val r = (0.55f + h4 * 0.75f) * scope.density
            scope.drawCircle(pal.mote.copy(alpha = a), r, Offset(q[0], q[1]))
        }
    }
}
