package com.ksirf.luckygrid

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

private val WCapsule: Shape = RoundedCornerShape(percent = 50)
private val WShapeLg: Shape = RoundedCornerShape(DesignTokens.Radius.lg)
private val WShapeMd: Shape = RoundedCornerShape(DesignTokens.Radius.md)
private val WShapeXs: Shape = RoundedCornerShape(DesignTokens.Radius.xs)

/**
 * Wheel (轮盘) screen: header with the board/wheel switch, the 3D wheel stage
 * with the result card, the options card (edit chip, pointer chip, option
 * chips with weight badges), the round status row with the prefs launcher,
 * the action row (draw / restore / reset) and the recent-winners strip.
 * Mirrors the desktop wheel screen and DESIGN.md.
 */
@Suppress("DEPRECATION")
@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun WheelScreen(
    state: LuckyState,
    onNoRepeatChanged: (Boolean) -> Unit = {},
    onReducedMotionChanged: (Boolean) -> Unit = {},
    onAccentChanged: (Boolean, Int) -> Unit = { _, _ -> },
    onWheelPersist: () -> Unit = {},
) {
    val colors = MaterialTheme.colorScheme
    val haptics = LocalHapticFeedback.current
    val ws = state.wheel
    var showEditor by remember { mutableStateOf(false) }
    var showPrefs by remember { mutableStateOf(false) }
    LaunchedEffect(ws.winner) {
        if (ws.winner >= 0 && !ws.spinning) haptics.performHapticFeedback(HapticFeedbackType.Confirm)
    }
    LaunchedEffect(ws.spinning) {
        if (ws.spinning) haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
    }
    LaunchedEffect(state.noRepeat) { onNoRepeatChanged(state.noRepeat) }
    LaunchedEffect(state.reducedMotionPref) { onReducedMotionChanged(state.reducedMotionPref) }
    LaunchedEffect(state.accentOn, state.accentPreset) { onAccentChanged(state.accentOn, state.accentPreset) }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(DesignTokens.Surface.lowest),
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(horizontal = DesignTokens.Space.lg)
                .padding(top = DesignTokens.Space.sm, bottom = DesignTokens.Space.md),
        ) {
            // ---- header row: title + switch + prefs launcher ---------------
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        "幸运轮盘",
                        style = MaterialTheme.typography.headlineLarge,
                        color = DesignTokens.Ink.primary,
                        maxLines = 1,
                    )
                    Text(
                        "共 ${ws.count} 个选项 · 等分扇区，权重决定概率",
                        style = MaterialTheme.typography.bodyMedium,
                        color = DesignTokens.Ink.secondary,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                Surface(
                    onClick = { state.switchStage(false) },
                    shape = WCapsule,
                    color = DesignTokens.Surface.high,
                    contentColor = DesignTokens.Ink.primary,
                    modifier = Modifier.semantics { contentDescription = "切换到数字格" },
                ) {
                    Row(
                        modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        // numbers segment (tonal here: the wheel is the active table)
                        Text(
                            "数字格",
                            style = MaterialTheme.typography.labelLarge,
                            color = DesignTokens.Ink.secondary,
                            maxLines = 1,
                            modifier = Modifier.padding(start = 4.dp, end = 4.dp),
                        )
                        // wheel segment (active): accent container capsule
                        Surface(
                            shape = WCapsule,
                            color = colors.primary,
                            contentColor = colors.onPrimary,
                        ) {
                            Text(
                                "轮盘",
                                style = MaterialTheme.typography.labelLarge,
                                modifier = Modifier.padding(horizontal = 12.dp, vertical = 4.dp),
                                maxLines = 1,
                            )
                        }
                    }
                }
            }
            Spacer(Modifier.height(DesignTokens.Space.md))

            // ---- 3D stage with the result card -----------------------------
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .weight(1f)
                    .heightIn(min = 160.dp),
            ) {
                WheelStage(
                    state = state,
                    modifier = Modifier.fillMaxSize(),
                    rolling = ws.spinning,
                    reducedMotion = state.reducedMotion,
                    pulse = ws.landPulse(),
                )
                WheelResultCard(state, modifier = Modifier.align(Alignment.TopEnd).padding(DesignTokens.Space.md))
            }
            Spacer(Modifier.height(DesignTokens.Space.md))

            // ---- options card -----------------------------------------------
            Surface(
                shape = WShapeLg,
                color = MaterialTheme.colorScheme.surfaceContainerHigh,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Column(modifier = Modifier.padding(horizontal = DesignTokens.Space.lg, vertical = 12.dp)) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(DesignTokens.Space.sm),
                    ) {
                        Icon(UiIcons.Tune, contentDescription = null, tint = DesignTokens.Ink.muted, modifier = Modifier.size(18.dp))
                        Text(
                            "选项",
                            style = MaterialTheme.typography.labelMedium,
                            color = DesignTokens.Ink.muted,
                            modifier = Modifier.weight(1f),
                        )
                        Surface(
                            onClick = {
                                haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                showEditor = true
                            },
                            shape = WCapsule,
                            color = DesignTokens.Surface.highest,
                            contentColor = DesignTokens.Ink.primary,
                            modifier = Modifier.semantics { contentDescription = "编辑选项" },
                        ) {
                            Row(
                                modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(4.dp),
                            ) {
                                Icon(UiIcons.Plus, contentDescription = null, modifier = Modifier.size(16.dp))
                                Text("编辑选项", style = MaterialTheme.typography.labelLarge, maxLines = 1)
                            }
                        }
                        Surface(
                            onClick = {
                                haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                ws.cyclePointerStyle()
                                onWheelPersist()
                            },
                            shape = WCapsule,
                            color = DesignTokens.Surface.highest,
                            contentColor = DesignTokens.Ink.primary,
                            modifier = Modifier.semantics {
                                contentDescription = if (ws.pointerStyle == 0) "指示样式：渐变指针，点按切换" else "指示样式：锥形指针，点按切换"
                            },
                        ) {
                            Text(
                                if (ws.pointerStyle == 0) "渐变指针" else "锥形指针",
                                style = MaterialTheme.typography.labelLarge,
                                modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
                                maxLines = 1,
                            )
                        }
                    }
                    Spacer(Modifier.height(DesignTokens.Space.sm))
                    WheelOptionChips(ws)
                }
            }
            Spacer(Modifier.height(DesignTokens.Space.sm))

            // ---- status row + prefs launcher ----------------------------------
            WheelStatusRow(state, onPrefs = { showPrefs = true })
            Spacer(Modifier.height(DesignTokens.Space.sm))

            // ---- actions --------------------------------------------------------
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(DesignTokens.Space.sm),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Button(
                    onClick = {
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        ws.startSpin(0f, state.reducedMotion, state.time)
                    },
                    shapes = ButtonDefaults.shapes(),
                    contentPadding = PaddingValues(horizontal = 16.dp),
                    modifier = Modifier
                        .weight(1f)
                        .height(DesignTokens.Size.primaryHeight),
                ) {
                    if (ws.spinning) {
                        LoadingIndicator(modifier = Modifier.size(22.dp), color = colors.onPrimary)
                        Spacer(Modifier.width(DesignTokens.Space.sm))
                        Text(if (ws.lockingIn) "即将揭晓…" else "正在抽取…", style = MaterialTheme.typography.labelLarge, maxLines = 1)
                    } else {
                        Icon(UiIcons.Play, contentDescription = null, modifier = Modifier.size(22.dp))
                        Spacer(Modifier.width(6.dp))
                        Text(
                            when {
                                ws.winner >= 0 -> "再抽一次"
                                else -> "开始抽取"
                            },
                            style = MaterialTheme.typography.labelLarge,
                            maxLines = 1,
                        )
                    }
                }
                FilledTonalButton(
                    onClick = {
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        ws.newRound()
                        state.frame++
                        onWheelPersist()
                    },
                    enabled = ws.canRestoreRound,
                    shapes = ButtonDefaults.shapes(),
                    colors = ButtonDefaults.filledTonalButtonColors(
                        containerColor = DesignTokens.Surface.highest,
                        contentColor = DesignTokens.Ink.primary,
                    ),
                    contentPadding = PaddingValues(horizontal = 12.dp),
                    modifier = Modifier
                        .height(DesignTokens.Size.secondaryHeight)
                        .widthIn(min = DesignTokens.Size.secondaryHeight),
                ) {
                    Icon(UiIcons.Undo, contentDescription = null, modifier = Modifier.size(20.dp))
                    Spacer(Modifier.width(4.dp))
                    Text("还原", style = MaterialTheme.typography.labelLarge, maxLines = 1)
                }
                FilledTonalButton(
                    onClick = { state.resetCamera() },
                    shapes = ButtonDefaults.shapes(),
                    colors = ButtonDefaults.filledTonalButtonColors(
                        containerColor = DesignTokens.Surface.highest,
                        contentColor = DesignTokens.Ink.primary,
                    ),
                    contentPadding = PaddingValues(horizontal = 12.dp),
                    modifier = Modifier
                        .height(DesignTokens.Size.secondaryHeight)
                        .widthIn(min = DesignTokens.Size.secondaryHeight),
                ) {
                    Icon(UiIcons.Refresh, contentDescription = null, modifier = Modifier.size(20.dp))
                    Spacer(Modifier.width(4.dp))
                    Text("复位", style = MaterialTheme.typography.labelLarge, maxLines = 1)
                }
            }
            Spacer(Modifier.height(DesignTokens.Space.sm))
            WheelHistoryStrip(ws.history)
        }

        if (showEditor) {
            WheelEditorSheet(
                state = state,
                onDismiss = { showEditor = false },
                onChanged = {
                    onWheelPersist()
                },
            )
        }
        if (showPrefs) {
            PreferencesSheet(
                state = state,
                onDismiss = { showPrefs = false },
                onNoRepeat = { on ->
                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                    state.applyNoRepeat(on)
                },
                onReducedMotion = { on ->
                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                    state.toggleReducedMotionPref(on)
                },
                onAccentOn = { on ->
                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                    state.applyAccentOn(on)
                },
                onAccentPreset = { idx ->
                    haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                    state.applyAccentPreset(idx)
                },
            )
        }
    }
}

/** Result card: the sector under the pointer while spinning, else the winner. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun WheelResultCard(state: LuckyState, modifier: Modifier = Modifier) {
    val ws = state.wheel
    val colors = MaterialTheme.colorScheme
    val rollingOnly = ws.spinning && !ws.lockingIn
    val active = ws.spinning || ws.winner >= 0
    val label = when {
        ws.spinning && ws.current in ws.options.indices -> ws.options[ws.current].label
        !ws.spinning && ws.winner in ws.options.indices -> ws.options[ws.winner].label
        else -> null
    }
    val sectorCol = when {
        label == null -> null
        ws.spinning -> wheelSectorColor(ws.options[ws.current], ws.current)
        else -> wheelSectorColor(ws.options[ws.winner], ws.winner)
    }
    val title = when {
        rollingOnly -> "正在抽取"
        ws.lockingIn -> "即将揭晓"
        ws.winner >= 0 -> "本次抽中"
        else -> "准备就绪"
    }
    val fill = if (active) androidx.compose.ui.graphics.lerp(colors.surfaceContainerHigh, colors.primary, 0.06f)
    else colors.surfaceContainerHigh
    val bigColor = when {
        sectorCol == null -> DesignTokens.Ink.muted.copy(alpha = 0.5f)
        else -> sectorCol
    }
    val digits = label?.length ?: 0
    val baseSp = when {
        digits == 0 -> DesignTokens.Type.result
        digits <= 3 -> DesignTokens.Type.result - 14f
        else -> DesignTokens.Type.result - 24f
    }
    val status = when {
        rollingOnly -> "正在抽取"
        ws.lockingIn -> "即将揭晓"
        ws.winner >= 0 -> "本次抽中 ${ws.options[ws.winner].label}"
        else -> "准备就绪"
    }
    Column(
        modifier = modifier
            .width(150.dp)
            .semantics(mergeDescendants = true) { contentDescription = status }
            .background(fill, WShapeLg)
            .padding(horizontal = DesignTokens.Space.lg, vertical = DesignTokens.Space.md),
        horizontalAlignment = Alignment.End,
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            if (rollingOnly) {
                LoadingIndicator(modifier = Modifier.size(16.dp), color = colors.tertiary)
            } else {
                Box(
                    modifier = Modifier
                        .size(8.dp)
                        .background(if (active) colors.primary else DesignTokens.Ink.muted.copy(alpha = 0.6f), WCapsule),
                )
            }
            Text(title, style = MaterialTheme.typography.labelMedium, color = DesignTokens.Ink.secondary)
        }
        Spacer(Modifier.height(2.dp))
        Text(
            label ?: "?",
            style = MaterialTheme.typography.displayLarge.copy(
                fontSize = baseSp.sp,
                lineHeight = (baseSp * 1.08f).sp,
                letterSpacing = (-0.02f * DesignTokens.Type.em).sp,
            ),
            color = bigColor,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.graphicsLayer {
                val s = if (ws.spinning || label == null) 1f else (0.90f + 0.10f * ws.landPulse())
                scaleX = s
                scaleY = s
                transformOrigin = TransformOrigin(0.5f, 0.5f)
            },
        )
        Spacer(Modifier.height(2.dp))
        Text(
            when {
                rollingOnly -> "点击可立即揭晓"
                ws.lockingIn -> "即将揭晓结果"
                ws.winner >= 0 -> "已记入最近抽中"
                else -> "点击开始按钮开始"
            },
            style = MaterialTheme.typography.labelMedium,
            color = DesignTokens.Ink.secondary,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

/** Option chips: colour swatch + label (+ weight badge when > 1). */
@Composable
private fun WheelOptionChips(ws: WheelState) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .horizontalScroll(rememberScrollState()),
        horizontalArrangement = Arrangement.spacedBy(6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        ws.options.forEachIndexed { i, o ->
            val col = wheelSectorColor(o, i)
            val drawn = ws.drawnCount > 0 && ws.drawn.getOrElse(i) { false }
            Surface(
                shape = WCapsule,
                color = DesignTokens.Surface.highest,
                contentColor = DesignTokens.Ink.primary.copy(alpha = if (drawn) 0.45f else 1f),
            ) {
                Row(
                    modifier = Modifier.padding(horizontal = 10.dp, vertical = 7.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(5.dp),
                ) {
                    Box(
                        modifier = Modifier
                            .size(10.dp)
                            .background(if (drawn) col.copy(alpha = 0.45f) else col, WCapsule),
                    )
                    Text(
                        o.label,
                        style = MaterialTheme.typography.labelLarge,
                        maxLines = 1,
                        modifier = Modifier.semantics {
                            contentDescription = if (o.weight > 1) "${o.label}，权重 ${o.weight}" else o.label
                        },
                    )
                    if (o.weight > 1) {
                        Text(
                            "×${o.weight}",
                            style = MaterialTheme.typography.labelMedium.copy(fontFeatureSettings = "tnum"),
                            color = accentBright(MaterialTheme.colorScheme.primary),
                            maxLines = 1,
                        )
                    }
                }
            }
        }
    }
}

/** Round status line ("本轮剩余 … · 已抽 …") with the prefs launcher capsule. */
@Composable
private fun WheelStatusRow(state: LuckyState, onPrefs: () -> Unit) {
    val ws = state.wheel
    val colors = MaterialTheme.colorScheme
    val roundComplete = state.noRepeat && ws.roundComplete
    val text = when {
        !state.noRepeat -> "不重复已关闭，可重复抽中"
        roundComplete -> "本轮已抽完，下一抽开始新一轮"
        else -> "本轮剩余 ${ws.remaining} / ${ws.count} · 已抽 ${ws.drawnCount}"
    }
    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(DesignTokens.Space.sm),
    ) {
        Surface(
            shape = WCapsule,
            color = if (roundComplete) accentContainer(colors.primary, DesignTokens.Surface.highest) else DesignTokens.Surface.highest,
            contentColor = if (roundComplete) accentBright(colors.primary) else DesignTokens.Ink.secondary,
            modifier = Modifier.weight(1f, fill = false),
        ) {
            Text(
                text,
                style = MaterialTheme.typography.labelLarge,
                modifier = Modifier.padding(horizontal = 14.dp, vertical = 10.dp),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        Surface(
            onClick = onPrefs,
            shape = WCapsule,
            color = DesignTokens.Surface.highest,
            contentColor = DesignTokens.Ink.primary,
            modifier = Modifier
                .height(DesignTokens.Size.secondaryHeight)
                .semantics { contentDescription = "偏好设置" },
        ) {
            Row(
                modifier = Modifier.padding(horizontal = DesignTokens.Space.md, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Icon(UiIcons.Tune, contentDescription = null, modifier = Modifier.size(20.dp))
                Text(
                    "${(if (state.noRepeat) 1 else 0) + (if (state.reducedMotion) 1 else 0) + (if (state.accentOn) 1 else 0)}/3",
                    style = MaterialTheme.typography.labelLarge.copy(fontFeatureSettings = "tnum"),
                    color = colors.primary,
                    maxLines = 1,
                )
            }
        }
    }
}

/** Recent wheel winners (labels, newest first). */
@Composable
private fun WheelHistoryStrip(history: List<String>) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(UiIcons.Check, contentDescription = null, tint = DesignTokens.Ink.muted, modifier = Modifier.size(16.dp))
        Spacer(Modifier.width(6.dp))
        Text(
            "最近抽中",
            style = MaterialTheme.typography.labelLarge,
            color = DesignTokens.Ink.secondary,
            modifier = Modifier
                .padding(end = 10.dp)
                .semantics(mergeDescendants = true) { contentDescription = "最近抽中" },
            maxLines = 1,
        )
        if (history.isEmpty()) {
            Text("还没有记录", style = MaterialTheme.typography.labelMedium, color = DesignTokens.Ink.muted, maxLines = 1)
        } else {
            Row(
                modifier = Modifier.horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(7.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                history.forEachIndexed { idx, v ->
                    val newest = idx == 0
                    Surface(
                        shape = WCapsule,
                        color = if (newest) accentContainer(MaterialTheme.colorScheme.primary, DesignTokens.Surface.highest)
                        else DesignTokens.Surface.highest,
                        contentColor = if (newest) accentBright(MaterialTheme.colorScheme.primary) else DesignTokens.Ink.primary,
                        modifier = Modifier.semantics {
                            contentDescription = if (newest) "最近抽中 $v，最新" else "最近抽中 $v"
                        },
                    ) {
                        Text(
                            v,
                            style = MaterialTheme.typography.labelLarge,
                            fontWeight = if (newest) FontWeight.Bold else FontWeight.Medium,
                            modifier = Modifier.padding(horizontal = 12.dp, vertical = 9.dp),
                            maxLines = 1,
                        )
                    }
                }
            }
        }
    }
}

/**
 * Wheel editor sheet (DESIGN.md §9): raised surface at radius 28 over a scrim;
 * one row per option with a colour swatch, an editable label field, weight
 * stepper (- / ×n / +) and a delete button; "添加选项" adds a row up to 12.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun WheelEditorSheet(
    state: LuckyState,
    onDismiss: () -> Unit,
    onChanged: () -> Unit,
) {
    val ws = state.wheel
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        containerColor = MaterialTheme.colorScheme.surfaceContainerHigh,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = DesignTokens.Space.lg)
                .padding(bottom = DesignTokens.Space.xl),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    "编辑选项",
                    style = MaterialTheme.typography.titleLarge,
                    color = DesignTokens.Ink.primary,
                    modifier = Modifier.weight(1f),
                )
                Surface(
                    onClick = onDismiss,
                    shape = WCapsule,
                    color = accentContainer(MaterialTheme.colorScheme.primary, DesignTokens.Surface.highest),
                    contentColor = accentBright(MaterialTheme.colorScheme.primary),
                ) {
                    Text(
                        "完成",
                        style = MaterialTheme.typography.labelLarge,
                        modifier = Modifier.padding(horizontal = 18.dp, vertical = 10.dp),
                    )
                }
            }
            Spacer(Modifier.height(4.dp))
            Text(
                "扇区等分；权重 1–${WHEEL_MAX_WEIGHT} 只改变命中概率",
                style = MaterialTheme.typography.bodySmall,
                color = DesignTokens.Ink.secondary,
            )
            Spacer(Modifier.height(DesignTokens.Space.sm))
            LazyColumn(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(max = 420.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                items(ws.options.size, key = { it }) { i ->
                        WheelEditorRow(
                            index = i,
                            option = ws.options[i],
                            canDelete = ws.options.size > WHEEL_MIN_OPTIONS,
                            onLabel = { text ->
                                ws.updateOption(i) { it.copy(label = text) }
                                onChanged()
                            },
                            onWeight = { delta ->
                                ws.updateOption(i) { it.copy(weight = (it.weight + delta).coerceIn(1, WHEEL_MAX_WEIGHT)) }
                                onChanged()
                            },
                            onDelete = {
                                ws.deleteOption(i)
                                onChanged()
                            },
                        )
                    }
                item(key = "add") {
                    Spacer(Modifier.height(2.dp))
                        Surface(
                            onClick = {
                            if (ws.addOption() >= 0) onChanged()
                        },
                        enabled = ws.count < WHEEL_MAX_OPTIONS,
                        shape = WCapsule,
                        color = DesignTokens.Surface.highest,
                        contentColor = if (ws.count < WHEEL_MAX_OPTIONS) DesignTokens.Ink.primary else DesignTokens.Ink.muted,
                        modifier = Modifier
                            .fillMaxWidth()
                            .semantics { contentDescription = "添加选项" },
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = 14.dp, vertical = 12.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.Center,
                        ) {
                            Icon(UiIcons.Plus, contentDescription = null, modifier = Modifier.size(20.dp))
                            Spacer(Modifier.width(6.dp))
                            Text(
                                if (ws.count < WHEEL_MAX_OPTIONS) "添加选项" else "已达上限（${WHEEL_MAX_OPTIONS} 项）",
                                style = MaterialTheme.typography.labelLarge,
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun WheelEditorRow(
    index: Int,
    option: WheelOption,
    canDelete: Boolean,
    onLabel: (String) -> Unit,
    onWeight: (Int) -> Unit,
    onDelete: () -> Unit,
) {
    var text by remember(index) { mutableStateOf(option.label) }
    LaunchedEffect(option.label) {
        if (option.label != text.trim()) text = option.label
    }
    val col = wheelSectorColor(option, index)
    val focus = remember { FocusRequester() }
    Surface(
        shape = WShapeMd,
        color = DesignTokens.Surface.highest,
        modifier = Modifier.fillMaxWidth(),
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 10.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Box(
                modifier = Modifier
                    .size(14.dp)
                    .background(col, WCapsule),
            )
            OutlinedTextField(
                value = text,
                onValueChange = { raw ->
                    // at most MAX_LABEL_CHARS characters; the model trims and collapses
                    val next = raw.take(WHEEL_MAX_LABEL_CHARS)
                    text = next
                    onLabel(next)
                },
                singleLine = true,
                isError = text.isNotBlank() && normalizeWheelLabel(text).isEmpty(),
                placeholder = { Text("选项 ${index + 1}", style = MaterialTheme.typography.bodyMedium, color = DesignTokens.Ink.muted) },
                textStyle = MaterialTheme.typography.bodyMedium,
                shape = WShapeXs,
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                keyboardActions = KeyboardActions(onDone = { focus.freeFocus() }),
                modifier = Modifier
                    .weight(1f)
                    .focusRequester(focus)
                    .semantics { contentDescription = "第 ${index + 1} 项名称" },
            )
            // weight stepper: - / xN / +
            IconButton(onClick = { onWeight(-1) }, enabled = option.weight > 1, modifier = Modifier.size(34.dp)) {
                Text("−", style = MaterialTheme.typography.titleMedium, color = DesignTokens.Ink.primary)
            }
            Text(
                "×${option.weight}",
                style = MaterialTheme.typography.labelLarge.copy(fontFeatureSettings = "tnum"),
                color = if (option.weight > 1) accentBright(MaterialTheme.colorScheme.primary) else DesignTokens.Ink.secondary,
                textAlign = TextAlign.Center,
                modifier = Modifier.width(32.dp),
            )
            IconButton(onClick = { onWeight(1) }, enabled = option.weight < WHEEL_MAX_WEIGHT, modifier = Modifier.size(34.dp)) {
                Icon(UiIcons.Plus, contentDescription = "权重加一", modifier = Modifier.size(18.dp))
            }
            IconButton(
                onClick = onDelete,
                enabled = canDelete,
                modifier = Modifier
                    .size(34.dp)
                    .semantics { contentDescription = "删除第 ${index + 1} 项" },
            ) {
                Text("×", style = MaterialTheme.typography.titleMedium, color = if (canDelete) DesignTokens.Ink.primary else DesignTokens.Ink.muted.copy(alpha = 0.4f))
            }
        }
    }
}
