package com.ksirf.luckygrid

import android.content.Context
import android.graphics.Color
import android.os.Bundle
import android.provider.Settings
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
        )

        // All Android preferences live in one private SharedPreferences file.
        // Uninstalling the app clears it (expected on Android).
        val prefs = getSharedPreferences("lucky", Context.MODE_PRIVATE)
        val savedRange = NumberRange.normalized(
            prefs.getInt("min", 1),
            prefs.getInt("max", 36),
        )
        val savedHistory = prefs.getString("history", "")
            ?.split(',')
            ?.mapNotNull { it.trim().toIntOrNull() }
            .orEmpty()
        val savedNoRepeat = prefs.getBoolean("no_repeat", true)
        // Follow the system "Remove animations" accessibility setting (a
        // reduced-motion preference in the app can only add to it).
        val animatorScale = Settings.Global.getFloat(
            contentResolver,
            Settings.Global.ANIMATOR_DURATION_SCALE,
            1f,
        )
        val systemReducedMotion = animatorScale == 0f
        val reducedMotionPref = prefs.getBoolean("reduced_motion", false)
        val accentOn = prefs.getBoolean("accent_on", true)
        val accentPreset = prefs.getInt("accent_preset", 5)
        // Wheel mode: options ("label|weight|color" per entry, ';' separated; color
        // empty = coloured by position), history, pointer style and the active stage.
        val savedWheelOptions = decodeWheelOptions(prefs.getString("wheel_options", null))
        val savedWheelHistory = prefs.getString("wheel_history", "")
            ?.split(';')
            ?.map { it.trim() }
            ?.filter { it.isNotEmpty() }
            .orEmpty()
        val savedPointerStyle = prefs.getInt("pointer_style", 0)
        val savedModeWheel = prefs.getString("mode", "board") == "wheel"

        val state = LuckyState(
            initialRange = savedRange,
            initialHistory = savedHistory,
            initialNoRepeat = savedNoRepeat,
            systemReducedMotion = systemReducedMotion,
            initialReducedMotionPref = reducedMotionPref,
            initialAccentOn = accentOn,
            initialAccentPreset = accentPreset,
            initialOptions = savedWheelOptions,
            initialWheelHistory = savedWheelHistory,
            initialPointerStyle = savedPointerStyle,
            initialModeWheel = savedModeWheel,
        )

        fun persistWheel() {
            val edit = prefs.edit()
            edit.putString("wheel_options", encodeWheelOptions(state.wheel.options))
            edit.putString("wheel_history", state.wheel.history.joinToString(";"))
            edit.putInt("pointer_style", state.wheel.pointerStyle)
            edit.apply()
        }

        setContent {
            // Theme follows the accent switches (Monet / preset seed / amber)
            LuckyTheme(
                accentOn = state.accentOn,
                accentPreset = state.accentPreset,
                reducedMotion = state.reducedMotion,
            ) {
                LuckyScreen(
                    state = state,
                    onRangeChanged = { r ->
                        prefs.edit().putInt("min", r.min).putInt("max", r.max).apply()
                    },
                    onHistoryChanged = { h ->
                        prefs.edit().putString("history", h.joinToString(",")).apply()
                    },
                    onNoRepeatChanged = { on ->
                        prefs.edit().putBoolean("no_repeat", on).apply()
                    },
                    onReducedMotionChanged = { on ->
                        prefs.edit().putBoolean("reduced_motion", on).apply()
                    },
                    onAccentChanged = { on, preset ->
                        prefs.edit().putBoolean("accent_on", on).putInt("accent_preset", preset).apply()
                    },
                    onModeChanged = { wheel ->
                        prefs.edit().putString("mode", if (wheel) "wheel" else "board").apply()
                    },
                    onWheelPersist = { persistWheel() },
                )
            }
        }
    }
}

/** Pure codec for the wheel option list (unit tested without Android). */
fun encodeWheelOptions(options: List<WheelOption>): String =
    options.joinToString(";") { o ->
        val label = o.label.replace("|", "｜").replace(";", "；")
        "$label|${o.weight}|${o.color ?: ""}"
    }

fun decodeWheelOptions(raw: String?): List<WheelOption>? {
    if (raw.isNullOrBlank()) return null
    val list = raw.split(';').mapNotNull { entry ->
        if (entry.isEmpty()) return@mapNotNull null
        val parts = entry.split('|')
        val label = parts.getOrNull(0)?.trim().orEmpty()
        if (label.isEmpty()) return@mapNotNull null
        val weight = parts.getOrNull(1)?.trim()?.toIntOrNull() ?: 1
        val color = parts.getOrNull(2)?.trim()?.toIntOrNull()
        normalizeWheelOption(label, weight, color)
    }.take(WHEEL_MAX_OPTIONS)
    return list.takeIf { it.size >= WHEEL_MIN_OPTIONS }
}
