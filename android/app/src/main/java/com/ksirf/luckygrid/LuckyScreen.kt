@file:OptIn(ExperimentalMaterial3ExpressiveApi::class, ExperimentalLayoutApi::class)

package com.ksirf.luckygrid

import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.materialIcon
import androidx.compose.material.icons.materialPath
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialShapes
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.ToggleButton
import androidx.compose.material3.ToggleButtonDefaults
import androidx.compose.material3.toShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.PointerInputScope
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChanged
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.exp
import kotlin.math.hypot

/** A rounded minus glyph for the range steppers (not part of material-icons-core). */
private val MinusIcon: ImageVector by lazy {
    materialIcon(name = "Rounded.Minus") {
        materialPath {
            moveTo(19f, 13f)
            horizontalLineTo(5f)
            verticalLineTo(11f)
            horizontalLineTo(19f)
            close()
        }
    }
}

/**
 * Main screen: header, 3D board stage with the result badge, range editor,
 * draw / reset actions and the recent-winners strip. Everything is reachable
 * with one finger; the board itself also responds to drag, pinch and tap.
 */
@Suppress("DEPRECATION") // legacy Material3 shapes/width APIs used by the expressive buttons
@Composable
fun LuckyScreen(
    state: LuckyState,
    onRangeChanged: (NumberRange) -> Unit = {},
    onHistoryChanged: (List<Int>) -> Unit = {},
) {
    val colors = MaterialTheme.colorScheme
    val shapes = MaterialTheme.shapes
    val haptics = LocalHapticFeedback.current
    var showEdit by remember { mutableStateOf(false) }
    val drawInteraction = remember { MutableInteractionSource() }
    val resetInteraction = remember { MutableInteractionSource() }

    // Animation clock: advances the board state once per frame.
    LaunchedEffect(state) {
        var last = 0L
        while (true) {
            withFrameNanos { nanos ->
                if (last != 0L) {
                    state.step(((nanos - last) / 1_000_000_000f).coerceIn(0f, 0.1f))
                }
                last = nanos
            }
        }
    }
    LaunchedEffect(state.selected) {
        if (state.selected != null) haptics.performHapticFeedback(HapticFeedbackType.Confirm)
    }
    LaunchedEffect(state.range) { onRangeChanged(state.range) }
    LaunchedEffect(state.history) { onHistoryChanged(state.history) }

    BoxWithConstraints(
        modifier = Modifier
            .fillMaxSize()
            .background(colors.surfaceContainerLowest)
            .windowInsetsPadding(WindowInsets.systemBars),
    ) {
        val compact = maxHeight < 560.dp
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(horizontal = 16.dp)
                .padding(top = 8.dp, bottom = 10.dp),
        ) {
            Header(state)
            Spacer(Modifier.height(if (compact) 6.dp else 10.dp))

            // ---- 3D stage -------------------------------------------------
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .weight(1f)
                    .heightIn(min = 120.dp)
                    .clip(shapes.extraLarge)
                    .pointerInput(state) { boardGestures(state) },
            ) {
                BoardStage(state, Modifier.fillMaxSize())
                ResultBadge(
                    state = state,
                    modifier = Modifier.align(Alignment.TopEnd).padding(12.dp),
                )
                if (!compact) {
                    Text(
                        "拖动旋转 · 双指缩放平移 · 点按抽取",
                        style = MaterialTheme.typography.labelSmall,
                        color = colors.onSurfaceVariant.copy(alpha = 0.72f),
                        modifier = Modifier.align(Alignment.BottomStart).padding(14.dp),
                    )
                }
            }

            Spacer(Modifier.height(if (compact) 6.dp else 10.dp))
            RangePanel(state = state, compact = compact, onEdit = { showEdit = true })
            Spacer(Modifier.height(if (compact) 6.dp else 10.dp))

            // ---- Actions --------------------------------------------------
            // A plain Row rather than Material3's ButtonGroup: the alpha
            // ButtonGroup measure policy throws IllegalArgumentException when a
            // weighted button's content changes width (start -> rolling label)
            // on very wide screens.
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Button(
                    onClick = {
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        state.requestDraw()
                    },
                    shapes = ButtonDefaults.shapes(),
                    interactionSource = drawInteraction,
                    contentPadding = PaddingValues(horizontal = 16.dp),
                    modifier = Modifier
                        .weight(1f)
                        .height(56.dp),
                ) {
                    if (state.rolling) {
                        LoadingIndicator(
                            modifier = Modifier.size(22.dp),
                            color = colors.onPrimary,
                        )
                        Spacer(Modifier.width(8.dp))
                        Text(
                            if (state.lockingIn) "即将揭晓…" else "正在抽取…",
                            style = MaterialTheme.typography.titleMedium,
                            maxLines = 1,
                        )
                    } else {
                        Icon(
                            Icons.Rounded.PlayArrow,
                            contentDescription = null,
                            modifier = Modifier.size(24.dp),
                        )
                        Spacer(Modifier.width(6.dp))
                        Text(
                            if (state.selected != null) "再抽一次" else "开始抽取",
                            style = MaterialTheme.typography.titleMedium,
                            maxLines = 1,
                        )
                    }
                }
                FilledTonalButton(
                    onClick = {
                        state.camera.reset()
                        state.frame++
                    },
                    shapes = ButtonDefaults.shapes(),
                    interactionSource = resetInteraction,
                    contentPadding = PaddingValues(horizontal = 14.dp),
                    modifier = Modifier
                        .height(56.dp),
                ) {
                    Icon(
                        Icons.Rounded.Refresh,
                        contentDescription = null,
                        modifier = Modifier.size(20.dp),
                    )
                    Spacer(Modifier.width(6.dp))
                    Text("复位", style = MaterialTheme.typography.titleMedium, maxLines = 1)
                }
            }

            Spacer(Modifier.height(8.dp))
            HistoryRow(state.history)
        }
    }

    if (showEdit) {
        EditRangeDialog(
            initial = state.range,
            onDismiss = { showEdit = false },
            onConfirm = { a, b ->
                state.setRange(a, b)
                showEdit = false
            },
        )
    }
}

@Composable
private fun Header(state: LuckyState) {
    val colors = MaterialTheme.colorScheme
    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text(
                "幸运抽号",
                style = MaterialTheme.typography.headlineMedium,
                fontWeight = FontWeight.Bold,
                color = colors.onSurface,
            )
            Text(
                "${state.range.min} – ${state.range.max} · 共 ${state.range.count} 个号码",
                style = MaterialTheme.typography.bodyMedium.copy(fontFeatureSettings = "tnum"),
                color = colors.onSurfaceVariant,
            )
        }
        val badgeShape = MaterialShapes.Cookie12Sided.toShape()
        Surface(
            shape = badgeShape,
            color = colors.primaryContainer,
            contentColor = colors.onPrimaryContainer,
            modifier = Modifier.size(54.dp),
        ) {
            Box(contentAlignment = Alignment.Center) {
                Text(
                    "${state.range.count}",
                    style = MaterialTheme.typography.titleMedium.copy(
                        fontSize = if (state.range.count >= 100) 15.sp else 18.sp,
                        fontFeatureSettings = "tnum",
                    ),
                    fontWeight = FontWeight.Bold,
                )
            }
        }
    }
}

@Composable
private fun ResultBadge(state: LuckyState, modifier: Modifier = Modifier) {
    val colors = MaterialTheme.colorScheme
    val rollingOnly = state.rolling && !state.lockingIn
    val title = when {
        rollingOnly -> "正在抽取"
        state.lockingIn -> "即将揭晓"
        state.selected != null -> "本次抽中"
        else -> "准备就绪"
    }
    val shown: Int? = when {
        state.selected != null -> state.selected
        state.rolling && state.rollCurrent in 0 until state.count -> state.range.value(state.rollCurrent)
        else -> null
    }
    val numberColor = when {
        rollingOnly -> colors.tertiary
        state.rolling || state.selected != null -> colors.primary
        else -> colors.onSurfaceVariant.copy(alpha = 0.45f)
    }
    Column(
        modifier = modifier
            .clip(MaterialTheme.shapes.large)
            .background(colors.surfaceContainerHigh.copy(alpha = 0.90f))
            .padding(horizontal = 16.dp, vertical = 10.dp),
        horizontalAlignment = Alignment.End,
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            if (rollingOnly) {
                LoadingIndicator(modifier = Modifier.size(16.dp), color = colors.tertiary)
            }
            Text(title, style = MaterialTheme.typography.labelMedium, color = colors.onSurfaceVariant)
        }
        Spacer(Modifier.height(2.dp))
        val numberStyle = MaterialTheme.typography.headlineLarge.copy(
            fontWeight = FontWeight.Bold,
            fontFeatureSettings = "tnum",
        )
        if (shown != null) {
            Text(
                shown.toString(),
                style = numberStyle,
                color = numberColor,
                modifier = Modifier.graphicsLayer {
                    val s = if (state.rolling) 1f else state.popScale
                    scaleX = s
                    scaleY = s
                    transformOrigin = TransformOrigin(0.5f, 0.5f)
                },
            )
        } else {
            Text("?", style = numberStyle, color = numberColor)
        }
    }
}

@Composable
private fun RangePanel(state: LuckyState, compact: Boolean, onEdit: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    Surface(
        shape = MaterialTheme.shapes.large,
        color = colors.surfaceContainer,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Column(modifier = Modifier.padding(horizontal = 14.dp, vertical = if (compact) 8.dp else 12.dp)) {
            if (!compact) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        "抽取范围",
                        style = MaterialTheme.typography.titleSmall,
                        color = colors.onSurfaceVariant,
                        modifier = Modifier.weight(1f),
                    )
                    Text(
                        "点按数字可编辑",
                        style = MaterialTheme.typography.labelSmall,
                        color = colors.onSurfaceVariant.copy(alpha = 0.72f),
                    )
                }
                Spacer(Modifier.height(10.dp))
            }
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                RangeStepper(
                    value = state.range.min,
                    enabledDec = stepperEnabled(state.range, StepAction.MinDec),
                    enabledInc = stepperEnabled(state.range, StepAction.MinInc),
                    onDec = { state.applyStep(StepAction.MinDec) },
                    onInc = { state.applyStep(StepAction.MinInc) },
                    onEdit = onEdit,
                    modifier = Modifier.weight(1f),
                )
                Text("至", style = MaterialTheme.typography.titleMedium, color = colors.onSurfaceVariant)
                RangeStepper(
                    value = state.range.max,
                    enabledDec = stepperEnabled(state.range, StepAction.MaxDec),
                    enabledInc = stepperEnabled(state.range, StepAction.MaxInc),
                    onDec = { state.applyStep(StepAction.MaxDec) },
                    onInc = { state.applyStep(StepAction.MaxInc) },
                    onEdit = onEdit,
                    modifier = Modifier.weight(1f),
                )
            }
            if (!compact) {
                Spacer(Modifier.height(10.dp))
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    PRESETS.forEach { (a, b) ->
                        val checked = state.range.min == a && state.range.max == b
                        ToggleButton(
                            checked = checked,
                            onCheckedChange = { if (it) state.setRange(a, b) },
                            shapes = ToggleButtonDefaults.shapes(),
                            colors = ToggleButtonDefaults.toggleButtonColors(
                                containerColor = colors.surfaceContainerHigh,
                                contentColor = colors.onSurfaceVariant,
                                checkedContainerColor = colors.secondaryContainer,
                                checkedContentColor = colors.onSecondaryContainer,
                            ),
                            contentPadding = PaddingValues(horizontal = 14.dp, vertical = 6.dp),
                        ) {
                            Text(
                                "$a–$b",
                                style = MaterialTheme.typography.labelLarge.copy(fontFeatureSettings = "tnum"),
                                fontWeight = if (checked) FontWeight.Bold else FontWeight.Medium,
                                maxLines = 1,
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun RangeStepper(
    value: Int,
    enabledDec: Boolean,
    enabledInc: Boolean,
    onDec: () -> Unit,
    onInc: () -> Unit,
    onEdit: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = MaterialTheme.colorScheme
    Row(
        modifier = modifier,
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        FilledTonalIconButton(
            onClick = onDec,
            enabled = enabledDec,
            modifier = Modifier.size(40.dp),
        ) {
            Icon(MinusIcon, contentDescription = "减小", modifier = Modifier.size(20.dp))
        }
        Surface(
            onClick = onEdit,
            shape = MaterialTheme.shapes.medium,
            color = colors.surfaceContainerHighest,
            contentColor = colors.onSurface,
            modifier = Modifier
                .weight(1f)
                .height(40.dp),
        ) {
            Box(contentAlignment = Alignment.Center) {
                Text(
                    value.toString(),
                    style = MaterialTheme.typography.titleMedium.copy(fontFeatureSettings = "tnum"),
                    fontWeight = FontWeight.Bold,
                )
            }
        }
        FilledTonalIconButton(
            onClick = onInc,
            enabled = enabledInc,
            modifier = Modifier.size(40.dp),
        ) {
            Icon(Icons.Rounded.Add, contentDescription = "增大", modifier = Modifier.size(20.dp))
        }
    }
}

@Composable
private fun HistoryRow(history: List<Int>) {
    val colors = MaterialTheme.colorScheme
    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            "最近抽中",
            style = MaterialTheme.typography.labelLarge,
            color = colors.onSurfaceVariant,
            modifier = Modifier.padding(end = 10.dp),
        )
        if (history.isEmpty()) {
            Text(
                "还没有记录",
                style = MaterialTheme.typography.labelMedium,
                color = colors.onSurfaceVariant.copy(alpha = 0.6f),
            )
        } else {
            Row(
                modifier = Modifier.horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                history.forEachIndexed { idx, v ->
                    val newest = idx == 0
                    Surface(
                        shape = CircleShape,
                        color = if (newest) colors.primaryContainer else colors.surfaceContainerHigh,
                        contentColor = if (newest) colors.onPrimaryContainer else colors.onSurface,
                    ) {
                        Text(
                            v.toString(),
                            style = MaterialTheme.typography.labelLarge.copy(fontFeatureSettings = "tnum"),
                            fontWeight = if (newest) FontWeight.Bold else FontWeight.Medium,
                            modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun EditRangeDialog(
    initial: NumberRange,
    onDismiss: () -> Unit,
    onConfirm: (Int, Int) -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    var minText by remember { mutableStateOf(initial.min.toString()) }
    var maxText by remember { mutableStateOf(initial.max.toString()) }
    val focus = remember { FocusRequester() }
    val preview = rangeFromInput(minText, maxText)
    val fieldStyle = MaterialTheme.typography.titleMedium.copy(fontFeatureSettings = "tnum")
    AlertDialog(
        onDismissRequest = onDismiss,
        shape = MaterialTheme.shapes.extraLarge,
        containerColor = colors.surfaceContainerHigh,
        title = { Text("编辑抽取范围", style = MaterialTheme.typography.headlineSmall) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    OutlinedTextField(
                        value = minText,
                        onValueChange = { minText = sanitizeDigits(it) },
                        label = { Text("最小") },
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                        textStyle = fieldStyle,
                        modifier = Modifier
                            .weight(1f)
                            .focusRequester(focus),
                    )
                    Text("至", color = colors.onSurfaceVariant)
                    OutlinedTextField(
                        value = maxText,
                        onValueChange = { maxText = sanitizeDigits(it) },
                        label = { Text("最大") },
                        singleLine = true,
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
                        textStyle = fieldStyle,
                        modifier = Modifier.weight(1f),
                    )
                }
                Text(
                    "将抽取 ${preview.min} – ${preview.max}，共 ${preview.count} 个号码。\n范围 1–32768，数量 2–32768，超出时会自动调整。",
                    style = MaterialTheme.typography.bodySmall,
                    color = colors.onSurfaceVariant,
                )
            }
        },
        confirmButton = {
            Button(
                onClick = {
                    val r = rangeFromInput(minText, maxText)
                    onConfirm(r.min, r.max)
                },
                shapes = ButtonDefaults.shapes(),
            ) {
                Text("确定")
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text("取消")
            }
        },
    )
    LaunchedEffect(Unit) {
        runCatching { focus.requestFocus() }
    }
}

/**
 * Touch handling for the board stage:
 *  - tap (no movement) starts a draw, or catches a running roll;
 *  - one-finger drag orbits the camera 1:1 with a flick handoff on release;
 *  - two fingers pinch-zoom and pan the camera.
 */
private suspend fun PointerInputScope.boardGestures(state: LuckyState) {
    val slop = viewConfiguration.touchSlop
    awaitEachGesture {
        val down = awaitFirstDown(requireUnconsumed = false)
        var lastTime = down.uptimeMillis
        var lastX = down.position.x
        var lastY = down.position.y
        var dragging = false
        var multi = false
        var totalDx = 0f
        var totalDy = 0f
        var velX = 0f
        var velY = 0f
        var upTime = lastTime
        while (true) {
            val event = awaitPointerEvent()
            val pressed = event.changes.filter { it.pressed }
            if (pressed.isEmpty()) {
                upTime = event.changes.firstOrNull()?.uptimeMillis ?: lastTime
                break
            }
            if (pressed.size >= 2) {
                if (!multi) {
                    multi = true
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
                // One finger lifted from a pinch: end the pan and re-anchor so the
                // camera does not jump.
                state.camera.endPan()
                lastX = c.position.x
                lastY = c.position.y
                lastTime = c.uptimeMillis
                event.changes.forEach { if (it.positionChanged()) it.consume() }
                continue
            }
            val dx = c.position.x - lastX
            val dy = c.position.y - lastY
            val dt = ((c.uptimeMillis - lastTime).coerceAtLeast(1L)) / 1000f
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
            lastX = c.position.x
            lastY = c.position.y
            lastTime = c.uptimeMillis
        }
        if (multi) {
            state.camera.endPan()
        }
        if (dragging) {
            val fresh = (upTime - lastTime) < 90L
            state.camera.endDrag(velX, velY, fresh, state.reducedMotion)
            state.frame++
        } else if (!multi) {
            state.requestDraw()
        }
    }
}
