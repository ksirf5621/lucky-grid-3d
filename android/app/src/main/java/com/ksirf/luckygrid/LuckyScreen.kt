package com.ksirf.luckygrid

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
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
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.PointerInputScope
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChanged
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.atan2
import kotlin.math.exp
import kotlin.math.hypot

/** Letter spacing in em for the DESIGN.md tracking values. */
private fun emSp(v: Float) = (v * DesignTokens.Type.em).sp

// Shapes from the DESIGN.md §5 ladder: capsule for actions, large radius for
// grouping, the 8 dp rung for tonal fields.
private val Capsule: Shape = RoundedCornerShape(percent = 50)
// prism_ui `AppShape` (superellipse) at the prism_ui corner ladder: lg = 20 dp
// cards / stage / sheet, md = 16 dp compact chips, sm = 8 dp range fields.
private val ShapeLg: Shape = superellipseShape(AppCorner.LG)
private val ShapeMd: Shape = superellipseShape(AppCorner.MD)
private val ShapeSm: Shape = superellipseShape(AppCorner.SM)
private val ShapeXs: Shape = superellipseShape(AppCorner.SM)
private val AutoGradient = Brush.sweepGradient(
    listOf(
        Color(0xFF5B8CFF),
        Color(0xFFC777FF),
        Color(0xFFE9B44C),
        Color(0xFF38B6A0),
        Color(0xFF5B8CFF),
    ),
)

/**
 * Main screen: header, 3D stage with the result card, range panel,
 * draw / restore / reset actions and the recent-winners strip. Everything is
 * reachable with one finger; the board itself also responds to drag, pinch
 * and tap. Layout and tokens follow DESIGN.md (DMS-inspired shell language).
 */
@Composable
fun LuckyScreen(
    state: LuckyState,
    onRangeChanged: (NumberRange) -> Unit = {},
    onHistoryChanged: (List<Int>) -> Unit = {},
    onNoRepeatChanged: (Boolean) -> Unit = {},
    onReducedMotionChanged: (Boolean) -> Unit = {},
    onAccentChanged: (Boolean, Int) -> Unit = { _, _ -> },
    onThemeModeChanged: (Int) -> Unit = {},
    onColorStyleChanged: (Int) -> Unit = {},
    onPureBlackChanged: (Boolean) -> Unit = {},
    onLiquidGlassChanged: (Int) -> Unit = {},
    onModeChanged: (Boolean) -> Unit = {},
    onWheelPersist: () -> Unit = {},
) {
    // One frame clock drives both stages (board roll and wheel spin).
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
    LaunchedEffect(state.modeWheel) { onModeChanged(state.modeWheel) }
    LaunchedEffect(state.colorStyle) { onColorStyleChanged(state.colorStyle) }
    LaunchedEffect(state.pureBlack) { onPureBlackChanged(state.pureBlack) }
    LaunchedEffect(state.liquidGlass) { onLiquidGlassChanged(state.liquidGlass) }
    // Liquid Glass host: the stage and the floating panes inside it capture
    // the screen behind them and draw the frosted, tinted backdrop
    val glassHost = rememberGlassHost()
    LiquidGlassHost(glassHost) {
        if (state.modeWheel) {
            WheelScreen(
                state = state,
                onNoRepeatChanged = onNoRepeatChanged,
                onReducedMotionChanged = onReducedMotionChanged,
                onAccentChanged = onAccentChanged,
                onThemeModeChanged = onThemeModeChanged,
                onWheelPersist = onWheelPersist,
            )
        } else {
            BoardScreen(
                state = state,
                onRangeChanged = onRangeChanged,
                onHistoryChanged = onHistoryChanged,
                onNoRepeatChanged = onNoRepeatChanged,
                onReducedMotionChanged = onReducedMotionChanged,
                onAccentChanged = onAccentChanged,
                onThemeModeChanged = onThemeModeChanged,
            )
        }
    }
}

/** 3D number board screen: header, stage with the result card, range panel,
 * draw / restore / reset actions and the recent-winners strip. */
@Suppress("DEPRECATION") // legacy Material3 shapes/width APIs used by the expressive buttons
@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun BoardScreen(
    state: LuckyState,
    onRangeChanged: (NumberRange) -> Unit = {},
    onHistoryChanged: (List<Int>) -> Unit = {},
    onNoRepeatChanged: (Boolean) -> Unit = {},
    onReducedMotionChanged: (Boolean) -> Unit = {},
    onAccentChanged: (Boolean, Int) -> Unit = { _, _ -> },
    onThemeModeChanged: (Int) -> Unit = {},
) {
    val colors = MaterialTheme.colorScheme
    val haptics = LocalHapticFeedback.current
    var showEdit by remember { mutableStateOf(false) }
    var prefsOpen by remember { mutableStateOf(false) }
    // FlClash-style collapsing top bar: title shrinks as the screen scrolls.
    val topBarState = rememberCollapsingBarState()
    // first-run gesture hint: shown until the first draw starts, then stays away
    var hintSeen by remember { mutableStateOf(false) }

    LaunchedEffect(state.selected) {
        if (state.selected != null) haptics.performHapticFeedback(HapticFeedbackType.Confirm)
    }
    LaunchedEffect(state.rolling) {
        if (state.rolling) hintSeen = true
    }
    LaunchedEffect(state.range) { onRangeChanged(state.range) }
    LaunchedEffect(state.history) { onHistoryChanged(state.history) }
    LaunchedEffect(state.noRepeat) { onNoRepeatChanged(state.noRepeat) }
    LaunchedEffect(state.reducedMotionPref) { onReducedMotionChanged(state.reducedMotionPref) }
    LaunchedEffect(state.accentOn, state.accentPreset) {
        onAccentChanged(state.accentOn, state.accentPreset)
    }
    LaunchedEffect(state.themeMode) { onThemeModeChanged(state.themeMode) }
    LaunchedEffect(prefsOpen) { topBarState.update(prefsOpen) }

    BoxWithConstraints(
        modifier = Modifier
            .fillMaxSize()
            .background(DesignTokens.surfaceLowest)
            .windowInsetsPadding(WindowInsets.systemBars),
    ) {
        val compact = maxHeight < 640.dp
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(horizontal = DesignTokens.Space.lg),
        ) {
            CollapsingTopBar(
                title = "幸运抽号",
                subtitle = "${state.range.min} – ${state.range.max} · 共 ${state.range.count} 个号码",
                collapsed = topBarState.collapsed,
                onToggle = { prefsOpen = !prefsOpen },
            ) {
                StageSwitch(wheel = false, onSwitch = { state.switchStage(true) })
            }
            if (prefsOpen) {
                Spacer(Modifier.height(DesignTokens.Space.sm))
                InlinePrefsPanel(
                    state = state,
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
                    onThemeMode = { mode ->
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        state.applyThemeMode(mode)
                    },
                    onColorStyle = { idx ->
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        state.applyColorStyle(idx)
                    },
                    onPureBlack = { on ->
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        state.applyPureBlack(on)
                    },
                    onLiquidGlass = { idx ->
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        state.applyLiquidGlass(idx)
                    },
                )
            }
            Spacer(Modifier.height(if (compact) 8.dp else DesignTokens.Space.md))

            // ---- 3D stage -------------------------------------------------
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .weight(1f)
                    .heightIn(min = 120.dp)
                    .clip(ShapeLg)
                    .pointerInput(state) { boardGestures(state) },
            ) {
                BoardStage(state, Modifier.fillMaxSize())
                ResultCard(
                    state = state,
                    modifier = Modifier.align(Alignment.TopEnd).padding(DesignTokens.Space.md),
                )
                if (!compact && !hintSeen && state.history.isEmpty()) {
                    // first-run gesture hint: one quiet line in its own opaque tonal
                    // capsule (DESIGN.md §3: containers are opaque), retracts after the first draw
                    Surface(
                        shape = Capsule,
                        color = DesignTokens.surfaceLow,
                        contentColor = DesignTokens.inkSecondary,
                        modifier = Modifier
                            .align(Alignment.TopStart)
                            .padding(DesignTokens.Space.sm),
                    ) {
                        Row(
                            modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(5.dp),
                        ) {
                            Icon(
                                UiIcons.Tune,
                                contentDescription = null,
                                tint = DesignTokens.inkMuted,
                                modifier = Modifier.size(13.dp),
                            )
                            Text(
                                "拖拽旋转 · 双指缩放 · 点按抽取",
                                style = MaterialTheme.typography.labelMedium,
                                color = DesignTokens.inkSecondary,
                                maxLines = 1,
                            )
                        }
                    }
                }
            }

            Spacer(Modifier.height(if (compact) 8.dp else DesignTokens.Space.md))
            RangePanel(state = state, compact = compact, onEdit = { showEdit = true })
            Spacer(Modifier.height(if (compact) 8.dp else DesignTokens.Space.md))

            // ---- Actions --------------------------------------------------
            // A plain Row rather than Material3's ButtonGroup: the alpha
            // ButtonGroup measure policy throws IllegalArgumentException when a
            // weighted button's content changes width (start -> rolling label)
            // on very wide screens.
            val canRestore = state.noRepeat &&
                (state.remaining < state.count || state.roundComplete)
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(DesignTokens.Space.sm),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Button(
                    onClick = {
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        state.requestDraw()
                    },
                    shapes = ButtonDefaults.shapes(),
                    interactionSource = remember { androidx.compose.foundation.interaction.MutableInteractionSource() },
                    contentPadding = PaddingValues(horizontal = 16.dp),
                    modifier = Modifier
                        .weight(1f)
                        .height(DesignTokens.Size.primaryHeight),
                ) {
                    if (state.rolling) {
                        LoadingIndicator(
                            modifier = Modifier.size(22.dp),
                            color = colors.onPrimary,
                        )
                        Spacer(Modifier.width(DesignTokens.Space.sm))
                        Text(
                            if (state.lockingIn) "即将揭晓…" else "正在抽取…",
                            style = MaterialTheme.typography.labelLarge,
                            maxLines = 1,
                        )
                    } else {
                        Icon(
                            UiIcons.Play,
                            contentDescription = null,
                            modifier = Modifier.size(22.dp),
                        )
                        Spacer(Modifier.width(6.dp))
                        Text(
                            when {
                                state.roundComplete && state.noRepeat -> "新一轮"
                                state.selected != null -> "再抽一次"
                                else -> "开始抽取"
                            },
                            style = MaterialTheme.typography.labelLarge,
                            maxLines = 1,
                        )
                    }
                }
                // Restore this round: release every drawn number so the blocks
                // spring back up. The history strip is kept as a log.
                FilledTonalButton(
                    onClick = {
                        haptics.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        state.newRound()
                        state.frame++
                    },
                    enabled = canRestore,
                    shapes = ButtonDefaults.shapes(),
                    colors = ButtonDefaults.filledTonalButtonColors(
                        containerColor = DesignTokens.surfaceHighest,
                        contentColor = DesignTokens.inkPrimary,
                    ),
                    contentPadding = PaddingValues(horizontal = 12.dp),
                    modifier = Modifier
                        .height(DesignTokens.Size.secondaryHeight)
                        .widthIn(min = DesignTokens.Size.secondaryHeight),
                ) {
                    Icon(
                        UiIcons.Undo,
                        contentDescription = null,
                        modifier = Modifier.size(20.dp),
                    )
                    Spacer(Modifier.width(4.dp))
                    Text("还原", style = MaterialTheme.typography.labelLarge, maxLines = 1)
                }
                FilledTonalButton(
                    onClick = {
                        state.camera.reset()
                        state.frame++
                    },
                    shapes = ButtonDefaults.shapes(),
                    colors = ButtonDefaults.filledTonalButtonColors(
                        containerColor = DesignTokens.surfaceHighest,
                        contentColor = DesignTokens.inkPrimary,
                    ),
                    contentPadding = PaddingValues(horizontal = 12.dp),
                    modifier = Modifier
                        .height(DesignTokens.Size.secondaryHeight)
                        .widthIn(min = DesignTokens.Size.secondaryHeight),
                ) {
                    Icon(
                        UiIcons.Refresh,
                        contentDescription = null,
                        modifier = Modifier.size(20.dp),
                    )
                    Spacer(Modifier.width(4.dp))
                    Text("复位", style = MaterialTheme.typography.labelLarge, maxLines = 1)
                }
            }

            Spacer(Modifier.height(DesignTokens.Space.sm))
            HistoryStrip(state.history)
            Spacer(Modifier.height(DesignTokens.Space.xs))
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .navigationBarsPadding()
                    .height(DesignTokens.Space.xs),
            ) {}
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

/**
 * FlClash-style collapsing top bar: a compact row (title + segmented stage
 * switch + prefs toggle) that expands to the full headline when tall and
 * shrinks to a single 56 dp bar when the screen scrolls or prefs are open.
 */
@Composable
internal fun CollapsingTopBar(
    title: String,
    subtitle: String,
    collapsed: Boolean,
    onToggle: () -> Unit,
    trailing: @Composable () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    Column(modifier = Modifier.fillMaxWidth().padding(top = DesignTokens.Space.sm)) {
        Row(
            modifier = Modifier.fillMaxWidth().heightIn(min = 52.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    title,
                    style = if (collapsed) MaterialTheme.typography.titleLarge
                    else MaterialTheme.typography.headlineLarge,
                    color = DesignTokens.inkPrimary,
                    maxLines = 1,
                )
                if (!collapsed) {
                    Text(
                        subtitle,
                        style = MaterialTheme.typography.bodyMedium.copy(fontFeatureSettings = "tnum"),
                        color = DesignTokens.inkSecondary,
                        maxLines = 1,
                    )
                }
            }
            Spacer(Modifier.width(DesignTokens.Space.sm))
            trailing()
            Spacer(Modifier.width(DesignTokens.Space.sm))
            // prefs toggle: tonal capsule with Tune + collapsed chevron/close
            Surface(
                onClick = onToggle,
                shape = Capsule,
                color = PrismColor.iconContainer(),
                contentColor = DesignTokens.inkPrimary,
                modifier = Modifier
                    .height(DesignTokens.Size.secondaryHeight)
                    .semantics {
                        contentDescription = if (collapsed) "收起偏好设置" else "展开偏好设置"
                    },
            ) {
                Row(
                    modifier = Modifier.padding(horizontal = DesignTokens.Space.md),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Icon(
                        if (collapsed) UiIcons.Close else UiIcons.Tune,
                        contentDescription = null,
                        modifier = Modifier.size(18.dp),
                    )
                    Text(
                        if (collapsed) "关闭" else "偏好",
                        style = MaterialTheme.typography.labelLarge,
                        maxLines = 1,
                    )
                }
            }
        }
        // hairline divider that appears only when collapsed (FlClash top bar)
        if (collapsed) {
            Box(
                modifier = Modifier
                    .padding(top = 6.dp)
                    .fillMaxWidth()
                    .height(1.dp)
                    .background(PrismColor.divider()),
            )
        }
    }
}

/**
 * Pill segmented control for the two stages (数字格 / 轮盘), FlClash style:
 * a tonal track with the active segment filled by the accent container.
 */
@Composable
internal fun StageSwitch(wheel: Boolean, onSwitch: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    Surface(
        onClick = onSwitch,
        shape = Capsule,
        color = PrismColor.segmentTrack(),
        contentColor = DesignTokens.inkPrimary,
        modifier = Modifier.semantics {
            contentDescription = if (wheel) "切换到数字格" else "切换到轮盘"
        },
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 5.dp, vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(2.dp),
        ) {
            SegmentLabel("数字格", selected = !wheel)
            SegmentLabel("轮盘", selected = wheel)
        }
    }
}

@Composable
private fun SegmentLabel(text: String, selected: Boolean) {
    val colors = MaterialTheme.colorScheme
    Surface(
        shape = Capsule,
        color = if (selected) PrismColor.segmentSelected() else Color.Transparent,
        contentColor = if (selected) PrismColor.onSegmentSelected() else DesignTokens.inkSecondary,
        modifier = Modifier.semantics { stateDescription = if (selected) "已选中" else "未选中" },
    ) {
        Text(
            text,
            style = MaterialTheme.typography.labelLarge,
            modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
            maxLines = 1,
        )
    }
}

/**
 * FlClash-style inline preferences panel: opens under the collapsing top bar
 * as a glass card whose content morphs in place. Same toggles and accent
 * chips as the bottom-sheet version, plus the new system/dark/light selector.
 */
@Composable
internal fun InlinePrefsPanel(
    state: LuckyState,
    onNoRepeat: (Boolean) -> Unit,
    onReducedMotion: (Boolean) -> Unit,
    onAccentOn: (Boolean) -> Unit,
    onAccentPreset: (Int) -> Unit,
    onThemeMode: (Int) -> Unit,
    onColorStyle: (Int) -> Unit,
    onPureBlack: (Boolean) -> Unit,
    onLiquidGlass: (Int) -> Unit,
) {
    val prismPane = rememberGlassPreset(GlassKind.menu)
    // the inline panel is a prism_ui glass menu pane over the stage
    LiquidGlassPane(
        style = prismPane.first,
        host = LocalGlassHost.current,
        modifier = Modifier.fillMaxWidth(),
        corner = AppCorner.XXL.dp,
        fallback = prismPane.second,
    ) {
        Column(modifier = Modifier.padding(DesignTokens.Space.md)) {
            // theme mode: system / dark / light (prism_ui theme picker)
            PrefSectionLabel("外观主题")
            Spacer(Modifier.height(6.dp))
            SegmentedPill(
                options = listOf("跟随系统", "深色", "浅色"),
                selected = state.themeMode,
                onSelect = onThemeMode,
            )
            Spacer(Modifier.height(DesignTokens.Space.sm))
            // colour style: prism_ui ColorStyle (vivid / tinted / soft / monochrome)
            PrefSectionLabel("色彩风格 · ColorStyle")
            Spacer(Modifier.height(6.dp))
            SegmentedPill(
                options = COLOR_STYLE_NAMES,
                selected = state.colorStyle,
                onSelect = onColorStyle,
            )
            Spacer(Modifier.height(DesignTokens.Space.sm))
            PrefSectionLabel("液态玻璃 · Liquid Glass")
            Spacer(Modifier.height(6.dp))
            SegmentedPill(
                options = LIQUID_GLASS_NAMES,
                selected = state.liquidGlass,
                onSelect = onLiquidGlass,
            )
            Spacer(Modifier.height(DesignTokens.Space.sm))
            // grouped toggles card (opaque inner rows on the glass panel)
            Surface(
                shape = ShapeMd,
                color = PrismColor.glassRaised(),
                contentColor = DesignTokens.inkPrimary,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Column(modifier = Modifier.padding(horizontal = 6.dp, vertical = 2.dp)) {
                    PrefSwitchRow(
                        title = "不重复抽取",
                        subtitle = if (state.noRepeat) "每轮号码不重复，抽过的下沉变暗" else "号码可重复抽中",
                        checked = state.noRepeat,
                        onCheckedChange = onNoRepeat,
                    )
                    ThinDivider()
                    PrefSwitchRow(
                        title = "减弱动效",
                        subtitle = if (state.reducedMotion) "更短的抽取，无闪烁与弹跳" else "完整体验抽取与弹跳动效",
                        checked = state.reducedMotionPref,
                        onCheckedChange = onReducedMotion,
                    )
                    ThinDivider()
                    PrefSwitchRow(
                        title = "强调色 · 种子色板",
                        subtitle = "由 HCT 种子色推导整套色板（prism_ui）",
                        checked = state.accentOn,
                        onCheckedChange = onAccentOn,
                    )
                    ThinDivider()
                    PrefSwitchRow(
                        title = "纯黑 · Pure black",
                        subtitle = "深色模式下把低层级表面压成纯黑",
                        checked = state.pureBlack,
                        onCheckedChange = onPureBlack,
                    )
                }
            }
            Spacer(Modifier.height(DesignTokens.Space.md))
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    "强调色种子",
                    style = MaterialTheme.typography.labelMedium,
                    color = DesignTokens.inkSecondary,
                    modifier = Modifier.weight(1f),
                )
                Text(
                    if (state.accentPreset == ACCENT_PRESET_SEEDS.size - 1) "自动" else ACCENT_PRESET_NAMES[state.accentPreset],
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.primary,
                )
            }
            Spacer(Modifier.height(6.dp))
            PresetChipsRow(
                selected = state.accentPreset,
                onSelect = onAccentPreset,
                accent = MaterialTheme.colorScheme.primary,
            )
            Spacer(Modifier.height(DesignTokens.Space.sm))
        }
    }
}

@Composable
private fun PrefSectionLabel(text: String) {
    Text(
        text,
        style = MaterialTheme.typography.labelMedium,
        color = DesignTokens.inkSecondary,
    )
}

/** prism_ui segmented control: a capsule track with an accent capsule thumb. */
@Composable
internal fun SegmentedPill(
    options: List<String>,
    selected: Int,
    onSelect: (Int) -> Unit,
    modifier: Modifier = Modifier,
) {
    Surface(
        shape = Capsule,
        color = PrismColor.segmentTrack(),
        contentColor = DesignTokens.inkPrimary,
        modifier = modifier.fillMaxWidth(),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(4.dp),
            horizontalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            options.forEachIndexed { idx, label ->
                val sel = selected == idx
                Surface(
                    onClick = { onSelect(idx) },
                    shape = Capsule,
                    color = if (sel) PrismColor.segmentSelected() else Color.Transparent,
                    contentColor = if (sel) PrismColor.onSegmentSelected() else DesignTokens.inkSecondary,
                    modifier = Modifier
                        .weight(1f)
                        .semantics {
                            contentDescription = label
                            stateDescription = if (sel) "已选中" else "未选中"
                        },
                ) {
                    Box(
                        modifier = Modifier.padding(vertical = 8.dp, horizontal = 4.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(label, style = MaterialTheme.typography.labelLarge, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
            }
        }
    }
}

/** Theme mode pill: 跟随系统 / 深色 / 浅色. */
@Composable
private fun ThemeModeSwitch(selected: Int, onSelect: (Int) -> Unit) {
    SegmentedPill(
        options = listOf("跟随系统", "深色", "浅色"),
        selected = selected,
        onSelect = onSelect,
    )
}

/**
 * FlClash-style collapsing top bar state: a tiny holder that flips `collapsed`
 * when the prefs panel opens (or a list scrolls). Shared by both screens.
 */
@Composable
internal fun rememberCollapsingBarState(): CollapsingBarState = remember { CollapsingBarState() }

internal class CollapsingBarState {
    var collapsed by mutableStateOf(false)
    fun update(v: Boolean) { collapsed = v }
}

/** 1 px glass hairline around a shape (prism_ui `glass_border`: outlineVariant at 0.6). */
@Composable
internal fun Modifier.glassBorder(shape: Shape): Modifier {
    val border = PrismColor.glassBorder()
    return this.then(Modifier.border(1.dp, border, shape))
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun ResultCard(state: LuckyState, modifier: Modifier = Modifier) {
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
    val active = state.rolling || state.selected != null
    val accent = colors.primary
    // raised material; gains a 6 % accent tint while a result is active.
    // Elevation is tonal only — no shadowElevation (DESIGN.md §6, §9)
    val numberColor = when {
        rollingOnly -> colors.tertiary
        active -> accent
        else -> DesignTokens.inkMuted.copy(alpha = 0.45f)
    }
    val digits = shown?.toString()?.length ?: 1
    val baseSp = when {
        digits <= 1 -> DesignTokens.Type.result
        digits == 2 -> DesignTokens.Type.result - 8f
        else -> DesignTokens.Type.result - 12f
    }
    val status = when {
        rollingOnly -> "正在抽取"
        state.lockingIn -> "即将揭晓"
        state.selected != null -> "本次抽中 ${state.selected}"
        else -> "准备就绪"
    }
    // prism_ui glass result card: `LiquidGlassStyle.tinted` by the accent
    // while a result is active, `regular` otherwise; flat fill when off.
    val pane = rememberGlassPreset(GlassKind.tinted, if (active) accentToArgb(accent) else 0)
    Column(
        modifier = modifier
            .width(150.dp)
            .semantics(mergeDescendants = true) { contentDescription = status }
            .then(Modifier.liquidGlassFallback(pane.first, AppCorner.LG.dp, pane.second))
            .padding(horizontal = DesignTokens.Space.lg, vertical = DesignTokens.Space.md),
        horizontalAlignment = Alignment.End,
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            if (rollingOnly) {
                LoadingIndicator(modifier = Modifier.size(16.dp), color = colors.tertiary)
            } else {
                Box(
                    modifier = Modifier
                        .size(8.dp)
                        .clip(CircleShape)
                        .background(if (active) accent else DesignTokens.inkMuted.copy(alpha = 0.6f)),
                )
            }
            Text(title, style = MaterialTheme.typography.labelMedium, color = DesignTokens.inkSecondary)
        }
        Spacer(Modifier.height(2.dp))
        val numberStyle = MaterialTheme.typography.displayLarge.mono(FontWeight.Bold).copy(
            fontSize = baseSp.sp,
            lineHeight = (baseSp * 1.08f).sp,
            letterSpacing = emSp(-0.02f),
        )
        Text(
            shown?.toString() ?: "?",
            style = numberStyle,
            color = numberColor,
            maxLines = 1,
            modifier = Modifier.graphicsLayer {
                val s = if (state.rolling || shown == null) 1f else state.popScale
                scaleX = s
                scaleY = s
                transformOrigin = TransformOrigin(0.5f, 0.5f)
            },
        )
        Spacer(Modifier.height(2.dp))
        Text(
            when {
                rollingOnly -> "点击立即揭晓"
                state.lockingIn -> "即将揭晓结果"
                state.selected != null -> "已记入最近抽中"
                else -> "点击下方按钮开始"
            },
            style = MaterialTheme.typography.labelMedium,
            color = DesignTokens.inkSecondary,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun RangePanel(state: LuckyState, compact: Boolean, onEdit: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val rounded = state.noRepeat && state.roundComplete
    Surface(
        shape = ShapeLg,
        color = PrismColor.glassCard(),
        modifier = Modifier.fillMaxWidth().glassBorder(ShapeLg),
    ) {
        Column(modifier = Modifier.padding(DesignTokens.Space.md)) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(DesignTokens.Space.sm),
            ) {
                // round status chip: raised pill, or the accent container when the round is done
                Surface(
                    shape = Capsule,
                    color = if (rounded) accentContainer(colors.primary, PrismColor.iconContainer())
                    else PrismColor.iconContainer(),
                    contentColor = if (rounded) accentBright(colors.primary) else DesignTokens.inkPrimary,
                    modifier = Modifier.semantics { stateDescription = roundStateText(state) },
                ) {
                    Text(
                        when {
                            !state.noRepeat -> "可重复抽取"
                            rounded -> "本轮已抽完"
                            else -> "本轮剩余 ${state.remaining} / ${state.count}"
                        },
                        style = MaterialTheme.typography.labelMedium.mono(),
                        modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp),
                        maxLines = 1,
                    )
                }
                Spacer(Modifier.weight(1f))
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Icon(
                        UiIcons.Tune,
                        contentDescription = null,
                        tint = DesignTokens.inkMuted,
                        modifier = Modifier.size(13.dp),
                    )
                    Text(
                        "抽取范围",
                        style = MaterialTheme.typography.labelMedium,
                        color = DesignTokens.inkSecondary,
                    )
                }
            }
            Spacer(Modifier.height(DesignTokens.Space.sm))
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(DesignTokens.Space.sm),
            ) {
                RangeStepper(
                    value = state.range.min,
                    label = "最小",
                    enabledDec = stepperEnabled(state.range, StepAction.MinDec),
                    enabledInc = stepperEnabled(state.range, StepAction.MinInc),
                    onDec = { state.applyStep(StepAction.MinDec) },
                    onInc = { state.applyStep(StepAction.MinInc) },
                    onEdit = onEdit,
                    modifier = Modifier.weight(1f),
                )
                Text("至", style = MaterialTheme.typography.labelLarge, color = DesignTokens.inkSecondary)
                RangeStepper(
                    value = state.range.max,
                    label = "最大",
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
                    horizontalArrangement = Arrangement.spacedBy(DesignTokens.Space.sm),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    PRESETS.forEach { (a, b) ->
                        val checked = state.range.min == a && state.range.max == b
                        PresetChip(
                            label = "$a–$b",
                            checked = checked,
                            onClick = { state.setRange(a, b) },
                        )
                    }
                }
            }
        }
    }
}

/**
 * `[-] value [+]` inside one recessed capsule: the well is the lowest
 * surface, each button is a tonal capsule with a Minus / Plus glyph, the
 * value field is the tap target that opens the range dialog.
 */
@Composable
private fun RangeStepper(
    value: Int,
    label: String,
    enabledDec: Boolean,
    enabledInc: Boolean,
    onDec: () -> Unit,
    onInc: () -> Unit,
    onEdit: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val colors = MaterialTheme.colorScheme
    Surface(
        shape = Capsule,
        color = DesignTokens.surfaceLowest,
        contentColor = DesignTokens.inkPrimary,
        modifier = modifier.height(DesignTokens.Size.secondaryHeight),
    ) {
        Row(
            modifier = Modifier
                .padding(2.dp)
                .height(DesignTokens.Size.secondaryHeight - 4.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            StepperButton(enabled = enabledDec, description = "减小", onTap = onDec) {
                StepperGlyph(plus = false, color = if (enabledDec) DesignTokens.inkPrimary else DesignTokens.inkPrimary.copy(alpha = 0.42f))
            }
            Surface(
                onClick = onEdit,
                shape = RoundedCornerShape(DesignTokens.Radius.sm),
                color = DesignTokens.surfaceHighest,
                contentColor = DesignTokens.inkPrimary,
                modifier = Modifier
                    .weight(1f)
                    .height(DesignTokens.Size.secondaryHeight - 16.dp)
                    .minimumInteractiveComponentSize()
                    .semantics(mergeDescendants = true) { contentDescription = "$label $value" },
            ) {
                Box(contentAlignment = Alignment.Center) {
                    Text(
                        value.toString(),
                        style = MaterialTheme.typography.titleMedium.mono(FontWeight.Bold),
                        maxLines = 1,
                    )
                }
            }
            StepperButton(enabled = enabledInc, description = "增大", onTap = onInc) {
                StepperGlyph(plus = true, color = if (enabledInc) DesignTokens.inkPrimary else DesignTokens.inkPrimary.copy(alpha = 0.42f))
            }
        }
    }
}

@Composable
private fun StepperButton(enabled: Boolean, description: String, onTap: () -> Unit, glyph: @Composable () -> Unit) {
    Surface(
        onClick = onTap,
        enabled = enabled,
        shape = Capsule,
        color = DesignTokens.surfaceHighest,
        contentColor = DesignTokens.inkPrimary,
        modifier = Modifier
            .size(40.dp)
            // 48 dp minimum touch target (DESIGN.md §7); the 40 dp capsule keeps the visual size
            .minimumInteractiveComponentSize()
            .semantics { contentDescription = description },
    ) {
        Box(contentAlignment = Alignment.Center) { glyph() }
    }
}

/** Geometric Minus / Plus glyphs in the 24-unit grid (same form as the desktop set). */
@Composable
private fun StepperGlyph(plus: Boolean, color: Color) {
    androidx.compose.foundation.Canvas(modifier = Modifier.size(20.dp)) {
        val w = size.minDimension
        val s = w / 24f
        val bar = 2.2f * s
        val half = 6f * s
        val cx = size.width / 2f
        val cy = size.height / 2f
        drawRoundRect(
            color = color,
            topLeft = Offset(cx - half, cy - bar / 2f),
            size = androidx.compose.ui.geometry.Size(half * 2f, bar),
            cornerRadius = androidx.compose.ui.geometry.CornerRadius(bar / 2f, bar / 2f),
        )
        if (plus) {
            drawRoundRect(
                color = color,
                topLeft = Offset(cx - bar / 2f, cy - half),
                size = androidx.compose.ui.geometry.Size(bar, half * 2f),
                cornerRadius = androidx.compose.ui.geometry.CornerRadius(bar / 2f, bar / 2f),
            )
        }
    }
}

@Composable
private fun HistoryStrip(history: List<Int>) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(
            UiIcons.Check,
            contentDescription = null,
            tint = DesignTokens.inkMuted,
            modifier = Modifier.size(16.dp),
        )
        Spacer(Modifier.width(6.dp))
        Text(
            "最近抽中",
            style = MaterialTheme.typography.labelLarge,
            color = DesignTokens.inkSecondary,
            modifier = Modifier
                .padding(end = 10.dp)
                .semantics(mergeDescendants = true) { contentDescription = "最近抽中" },
            maxLines = 1,
        )
        if (history.isEmpty()) {
            Text(
                "还没有记录",
                style = MaterialTheme.typography.labelMedium,
                color = DesignTokens.inkMuted,
                maxLines = 1,
            )
        } else {
            Row(
                modifier = Modifier.horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(7.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                history.forEachIndexed { idx, v ->
                    val newest = idx == 0
                    val shape = if (v >= 1000) ShapeMd else Capsule
                    Surface(
                        shape = shape,
                        color = if (newest) accentContainer(MaterialTheme.colorScheme.primary, DesignTokens.surfaceHighest)
                        else DesignTokens.surfaceHighest,
                        contentColor = if (newest) accentBright(MaterialTheme.colorScheme.primary) else DesignTokens.inkPrimary,
                        modifier = Modifier.semantics {
                            contentDescription = if (newest) "最近抽中 $v，最新" else "最近抽中 $v"
                        },
                    ) {
                        Text(
                            v.toString(),
                            style = MaterialTheme.typography.labelLarge.mono(if (newest) FontWeight.Bold else FontWeight.Medium),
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
 * Capsule chip (DESIGN.md §9): `surface` when idle, `container` when selected.
 * A plain Surface keeps the reading order and placement stable; selection is
 * carried by fill, ink and the bold weight, not by a morph.
 */
@Composable
private fun PresetChip(label: String, checked: Boolean, onClick: () -> Unit) {
    val accent = MaterialTheme.colorScheme.primary
    Surface(
        onClick = onClick,
        shape = Capsule,
        color = if (checked) accentContainer(accent, DesignTokens.surfaceHighest) else DesignTokens.surfaceHighest,
        contentColor = if (checked) accentBright(accent) else DesignTokens.inkPrimary,
        modifier = Modifier
            .height(DesignTokens.Size.chipHeight)
            .minimumInteractiveComponentSize()
            .semantics { stateDescription = if (checked) "已选中" else "未选中" },
    ) {
        Box(contentAlignment = Alignment.Center, modifier = Modifier.padding(horizontal = 14.dp)) {
            Text(
                label,
                style = MaterialTheme.typography.labelLarge.mono(if (checked) FontWeight.Bold else FontWeight.Medium),
                maxLines = 1,
            )
        }
    }
}

/** Spoken state of the round pill: the same wording as the desktop status line. */
private fun roundStateText(state: LuckyState): String = when {
    !state.noRepeat -> "可重复抽取"
    state.roundComplete -> "本轮已抽完，下一抽开始新一轮"
    else -> "本轮剩余 ${state.remaining} / ${state.count} · 已抽 ${state.count - state.remaining}"
}

/** Dialog action: 48 dp capsule, accent for the confirm action and surface for cancel. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun DialogButton(label: String, primary: Boolean, onClick: () -> Unit, modifier: Modifier = Modifier) {
    val colors = MaterialTheme.colorScheme
    val interaction = remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
    if (primary) {
        Button(
            onClick = onClick,
            shapes = ButtonDefaults.shapes(),
            interactionSource = interaction,
            modifier = modifier.height(DesignTokens.Size.secondaryHeight),
        ) {
            Text(label, style = MaterialTheme.typography.labelLarge, maxLines = 1)
        }
    } else {
        FilledTonalButton(
            onClick = onClick,
            shapes = ButtonDefaults.shapes(),
            colors = ButtonDefaults.filledTonalButtonColors(
                containerColor = DesignTokens.surfaceHighest,
                contentColor = DesignTokens.inkPrimary,
            ),
            interactionSource = interaction,
            modifier = modifier.height(DesignTokens.Size.secondaryHeight),
        ) {
            Text(label, style = MaterialTheme.typography.labelLarge, maxLines = 1)
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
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
    val fieldStyle = MaterialTheme.typography.titleMedium.mono().copy(textAlign = TextAlign.Center)
    androidx.compose.material3.BasicAlertDialog(
        onDismissRequest = onDismiss,
        properties = androidx.compose.ui.window.DialogProperties(usePlatformDefaultWidth = false),
    ) {
        Surface(
            shape = ShapeLg,
            color = PrismColor.glassSheet(),
            contentColor = DesignTokens.inkPrimary,
            modifier = Modifier.padding(horizontal = DesignTokens.Space.xl).fillMaxWidth().glassBorder(ShapeLg),
        ) {
            Column(modifier = Modifier.padding(DesignTokens.Space.xl)) {
                Text(
                    "编辑抽取范围",
                    style = MaterialTheme.typography.headlineSmall,
                    color = DesignTokens.inkPrimary,
                )
                Spacer(Modifier.height(4.dp))
                Text(
                    "范围 1–32768，数量 2–32768，超出时会自动调整。",
                    style = MaterialTheme.typography.bodyMedium,
                    color = DesignTokens.inkSecondary,
                )
                Spacer(Modifier.height(DesignTokens.Space.lg))
                Row(
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    DialogField(
                        value = minText,
                        label = "最小",
                        onValue = { minText = sanitizeDigits(it) },
                        modifier = Modifier.weight(1f).focusRequester(focus),
                    )
                    Text("至", style = MaterialTheme.typography.labelLarge, color = DesignTokens.inkSecondary)
                    DialogField(
                        value = maxText,
                        label = "最大",
                        onValue = { maxText = sanitizeDigits(it) },
                        modifier = Modifier.weight(1f),
                        imeAction = ImeAction.Done,
                        onDone = {
                            val r = rangeFromInput(minText, maxText)
                            onConfirm(r.min, r.max)
                        },
                    )
                }
                Spacer(Modifier.height(DesignTokens.Space.md))
                // preview pill: accented container when the draft is valid
                Surface(
                    shape = Capsule,
                    color = accentContainer(colors.primary, DesignTokens.surfaceHigh),
                    contentColor = accentBright(colors.primary),
                    modifier = Modifier.align(Alignment.CenterHorizontally),
                ) {
                    Text(
                        "将抽取 ${preview.min} – ${preview.max} · 共 ${preview.count} 个",
                        style = MaterialTheme.typography.labelLarge.mono(),
                        modifier = Modifier.padding(horizontal = 16.dp, vertical = 10.dp),
                        maxLines = 1,
                    )
                }
                Spacer(Modifier.height(DesignTokens.Space.xl))
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(DesignTokens.Space.sm),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    DialogButton(
                        label = "取消",
                        primary = false,
                        onClick = onDismiss,
                        modifier = Modifier.weight(1f),
                    )
                    DialogButton(
                        label = "确定",
                        primary = true,
                        onClick = {
                            val r = rangeFromInput(minText, maxText)
                            onConfirm(r.min, r.max)
                        },
                        modifier = Modifier.weight(1f),
                    )
                }
            }
        }
    }
    LaunchedEffect(Unit) {
        runCatching { focus.requestFocus() }
    }
}

/** Tonal text field (recessed material) with a floating label pill. */
@Composable
private fun DialogField(
    value: String,
    label: String,
    onValue: (String) -> Unit,
    modifier: Modifier = Modifier,
    imeAction: ImeAction = ImeAction.Next,
    onDone: (() -> Unit)? = null,
) {
    val colors = MaterialTheme.colorScheme
    val fieldStyle = MaterialTheme.typography.titleMedium.mono().copy(textAlign = TextAlign.Center)
    Column(modifier = modifier) {
        Text(
            label,
            style = MaterialTheme.typography.labelMedium,
            color = DesignTokens.inkSecondary,
            modifier = Modifier.padding(start = 4.dp),
        )
        Spacer(Modifier.height(4.dp))
        val fieldModifier = Modifier
            .fillMaxWidth()
            .height(48.dp)
            .clip(ShapeXs)
            .background(DesignTokens.surfaceLowest)
            .semantics { contentDescription = label }
            .padding(horizontal = DesignTokens.Space.sm)
        val fieldTextStyle = fieldStyle.copy(color = colors.primary)
        val cursorBrush = SolidColor(colors.primary)
        val keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number, imeAction = imeAction)
        val keyboardActions = KeyboardActions(onDone = { onDone?.invoke() })
        val placeholderText: @Composable () -> Unit = {
            Text(
                "0",
                style = fieldStyle,
                color = DesignTokens.inkSecondary,
            )
        }
        androidx.compose.foundation.text.BasicTextField(
            value = value,
            onValueChange = onValue,
            modifier = fieldModifier,
            singleLine = true,
            textStyle = fieldTextStyle,
            cursorBrush = cursorBrush,
            keyboardOptions = keyboardOptions,
            keyboardActions = keyboardActions,
            decorationBox = { inner ->
                Box(
                    modifier = Modifier.fillMaxWidth(),
                    contentAlignment = Alignment.Center,
                ) {
                    if (value.isEmpty()) placeholderText()
                    inner()
                }
            },
        )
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


/**
 * Preferences sheet (DESIGN.md §9): raised surface at radius 28, scrim 0.36,
 * a capsule "完成" button, the grouped toggles card and the accent seeds.
 * Changes apply to the board immediately and are persisted by MainActivity
 * through SharedPreferences.
 */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun PreferencesSheet(
    state: LuckyState,
    onDismiss: () -> Unit,
    onNoRepeat: (Boolean) -> Unit,
    onReducedMotion: (Boolean) -> Unit,
    onAccentOn: (Boolean) -> Unit,
    onAccentPreset: (Int) -> Unit,
    onThemeMode: (Int) -> Unit = {},
) {
    val colors = MaterialTheme.colorScheme
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val accent = colors.primary
    val doneInteraction = remember { androidx.compose.foundation.interaction.MutableInteractionSource() }
    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        containerColor = PrismColor.glassSheet(),
        shape = ShapeLg,
        scrimColor = Color.Black.copy(alpha = DesignTokens.Scrim.sheet),
        dragHandle = {
            Box(
                modifier = Modifier
                    .padding(top = 10.dp)
                    .size(width = 40.dp, height = 4.dp)
                    .clip(CircleShape)
                    .background(DesignTokens.inkMuted.copy(alpha = 0.45f)),
            )
        },
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = DesignTokens.Space.lg)
                .padding(bottom = DesignTokens.Space.xl),
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(DesignTokens.Space.sm),
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        "偏好设置",
                        style = MaterialTheme.typography.headlineSmall,
                        color = DesignTokens.inkPrimary,
                        maxLines = 1,
                    )
                    Text(
                        "抽号规则与外观",
                        style = MaterialTheme.typography.bodyMedium,
                        color = DesignTokens.inkSecondary,
                        maxLines = 1,
                    )
                }
                // capsule "完成" in the accent container — the sheet's only tinted action
                FilledTonalButton(
                    onClick = onDismiss,
                    shapes = ButtonDefaults.shapes(),
                    colors = ButtonDefaults.filledTonalButtonColors(
                        containerColor = accentContainer(accent, DesignTokens.surfaceHigh),
                        contentColor = accentBright(accent),
                    ),
                    interactionSource = doneInteraction,
                    contentPadding = PaddingValues(horizontal = DesignTokens.Space.lg),
                    modifier = Modifier.height(DesignTokens.Size.secondaryHeight),
                ) {
                    Text("完成", style = MaterialTheme.typography.labelLarge, maxLines = 1)
                }
            }
            Spacer(Modifier.height(DesignTokens.Space.md))
            Text(
                "外观主题",
                style = MaterialTheme.typography.labelMedium,
                color = DesignTokens.inkSecondary,
            )
            Spacer(Modifier.height(6.dp))
            ThemeModeSwitch(selected = state.themeMode, onSelect = onThemeMode)
            Spacer(Modifier.height(DesignTokens.Space.lg))
            // grouped card: surface material, 28 dp radius, 64 dp rows
            Surface(
                shape = ShapeLg,
                color = PrismColor.iconContainer(),
                contentColor = DesignTokens.inkPrimary,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Column(modifier = Modifier.padding(horizontal = DesignTokens.Space.sm, vertical = 4.dp)) {
                    PrefSwitchRow(
                        title = "不重复抽取",
                        subtitle = if (state.noRepeat) "每轮号码不重复，抽过的下沉变暗" else "号码可重复抽中",
                        checked = state.noRepeat,
                        onCheckedChange = onNoRepeat,
                    )
                    ThinDivider()
                    PrefSwitchRow(
                        title = "减弱动效",
                        subtitle = if (state.reducedMotion) "更短的抽取，无闪烁与弹跳" else "完整体验抽取与弹跳动效",
                        checked = state.reducedMotionPref,
                        onCheckedChange = onReducedMotion,
                    )
                    ThinDivider()
                    PrefSwitchRow(
                        title = "强调色 · Material You",
                        subtitle = "由种子色推导强调色与棋盘氛围",
                        checked = state.accentOn,
                        onCheckedChange = onAccentOn,
                    )
                }
            }
            Spacer(Modifier.height(DesignTokens.Space.xl))
            Text(
                "强调色种子",
                style = MaterialTheme.typography.labelMedium,
                color = DesignTokens.inkSecondary,
            )
            Spacer(Modifier.height(2.dp))
            Text(
                if (state.accentPreset == ACCENT_PRESET_SEEDS.size - 1) {
                    "自动取色 · 跟随壁纸 / 每分钟轮换"
                } else {
                    "当前：${ACCENT_PRESET_NAMES[state.accentPreset]}"
                },
                style = MaterialTheme.typography.bodyMedium,
                color = DesignTokens.inkSecondary,
            )
            Spacer(Modifier.height(DesignTokens.Space.md))
            // colour chips: 5 seeds + auto (wallpaper / Monet)
            PresetChipsRow(
                selected = state.accentPreset,
                onSelect = onAccentPreset,
                accent = accent,
            )
            Spacer(Modifier.height(DesignTokens.Space.md))
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                Icon(
                    UiIcons.Tune,
                    contentDescription = null,
                    tint = DesignTokens.inkMuted,
                    modifier = Modifier.size(13.dp),
                )
                Text(
                    "偏好在本地保存；卸载后清除。",
                    style = MaterialTheme.typography.labelMedium,
                    color = DesignTokens.inkMuted,
                )
            }
        }
    }
}

@Composable
private fun ThinDivider() {
    Box(
        modifier = Modifier
            .padding(start = 8.dp + DesignTokens.Size.iconContainer + DesignTokens.Space.md)
            .fillMaxWidth()
            .height(1.dp)
            .background(PrismColor.divider()),
    )
}

@Composable
private fun PrefSwitchRow(
    title: String,
    subtitle: String,
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
) {
    val accent = MaterialTheme.colorScheme.primary
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = DesignTokens.Size.row)
            .clip(RoundedCornerShape(DesignTokens.Radius.sm))
            .toggleable(value = checked, role = Role.Switch, onValueChange = onCheckedChange)
            .semantics { stateDescription = if (checked) "已开启" else "已关闭" }
            .padding(horizontal = DesignTokens.Space.sm, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        // 36 dp icon container: accent container when on, recessed when off
        Box(
            modifier = Modifier
                .size(DesignTokens.Size.iconContainer)
                .clip(RoundedCornerShape(DesignTokens.Radius.sm))
                .background(
                    if (checked) accentContainer(accent, DesignTokens.surfaceHighest)
                    else DesignTokens.surfaceLowest,
                ),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                UiIcons.Switch,
                contentDescription = null,
                tint = if (checked) accentBright(accent) else DesignTokens.inkMuted,
                modifier = Modifier.size(20.dp),
            )
        }
        Spacer(Modifier.width(DesignTokens.Space.md))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                title,
                style = MaterialTheme.typography.titleMedium,
                color = DesignTokens.inkPrimary,
                maxLines = 1,
            )
            Text(
                subtitle,
                style = MaterialTheme.typography.bodyMedium,
                color = DesignTokens.inkSecondary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        Spacer(Modifier.width(DesignTokens.Space.md))
        Switch(
            checked = checked,
            onCheckedChange = null,
            modifier = Modifier.size(DesignTokens.Size.switchWidth, DesignTokens.Size.switchHeight),
            thumbContent = {
                if (checked) {
                    Box(
                        modifier = Modifier
                            .size(16.dp)
                            .clip(CircleShape)
                            .background(MaterialTheme.colorScheme.onPrimary),
                    )
                }
            },
        )
    }
}

@Composable
private fun PresetChipsRow(
    selected: Int,
    onSelect: (Int) -> Unit,
    accent: Color,
) {
    val colors = MaterialTheme.colorScheme
    // halo: surface.highest lifted by +0.10 (DESIGN.md §9 accent chip)
    val halo = androidx.compose.ui.graphics.lerp(DesignTokens.surfaceHighest, Color.White, 0.10f)
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.Top,
    ) {
        for (i in ACCENT_PRESET_SEEDS.indices) {
            val sel = selected == i
            val isAuto = i == ACCENT_PRESET_SEEDS.size - 1
            // prism_ui seeds: the chip shows the primary the seed solves to
            // under the current brightness, vivid style
            val chipColor = if (isAuto) accent else presetAccentColor(i, !LocalPrism.current.prism.dark, ColorStyle.vivid)
            Column(
                horizontalAlignment = Alignment.CenterHorizontally,
                modifier = Modifier
                    .clip(RoundedCornerShape(DesignTokens.Radius.md))
                    .clickable(role = Role.RadioButton) { onSelect(i) }
                    .semantics {
                        contentDescription = ACCENT_PRESET_NAMES[i]
                        stateDescription = if (sel) "已选中" else "未选中"
                    }
                    .padding(horizontal = 2.dp, vertical = 4.dp),
            ) {
                // 36 dp disc inside a 48 dp touch cell; selected draws the
                // opaque halo plus a dark check disc with the Check icon
                Box(
                    modifier = Modifier
                        .size(44.dp)
                        .clip(CircleShape)
                        .then(if (sel) Modifier.background(halo) else Modifier),
                    contentAlignment = Alignment.Center,
                ) {
                    Box(
                        modifier = Modifier
                            .size(DesignTokens.Size.colourChip)
                            .clip(CircleShape)
                            .then(
                                if (isAuto) Modifier.background(AutoGradient)
                                else Modifier.background(chipColor),
                            ),
                        contentAlignment = Alignment.Center,
                    ) {
                        if (sel) {
                            Box(
                                modifier = Modifier
                                    .size(22.dp)
                                    .clip(CircleShape)
                                    .background(DesignTokens.surfaceHigh),
                                contentAlignment = Alignment.Center,
                            ) {
                                Icon(
                                    UiIcons.Check,
                                    contentDescription = null,
                                    tint = DesignTokens.inkPrimary,
                                    modifier = Modifier.size(14.dp),
                                )
                            }
                        }
                    }
                }
                Spacer(Modifier.height(4.dp))
                Text(
                    ACCENT_PRESET_NAMES[i],
                    style = MaterialTheme.typography.labelMedium,
                    color = if (sel) DesignTokens.inkPrimary else DesignTokens.inkMuted,
                    maxLines = 1,
                )
            }
        }
    }
}
