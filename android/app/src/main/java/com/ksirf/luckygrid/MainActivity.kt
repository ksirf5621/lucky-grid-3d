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

        val prefs = getSharedPreferences("lucky", Context.MODE_PRIVATE)
        val savedRange = NumberRange.normalized(
            prefs.getInt("min", 1),
            prefs.getInt("max", 36),
        )
        val savedHistory = prefs.getString("history", "")
            ?.split(',')
            ?.mapNotNull { it.trim().toIntOrNull() }
            .orEmpty()
        // Follow the system "Remove animations" accessibility setting.
        val animatorScale = Settings.Global.getFloat(
            contentResolver,
            Settings.Global.ANIMATOR_DURATION_SCALE,
            1f,
        )
        val reducedMotion = animatorScale == 0f

        val state = LuckyState(
            initialRange = savedRange,
            initialHistory = savedHistory,
            reducedMotion = reducedMotion,
        )

        setContent {
            LuckyTheme {
                LuckyScreen(
                    state = state,
                    onRangeChanged = { r ->
                        prefs.edit().putInt("min", r.min).putInt("max", r.max).apply()
                    },
                    onHistoryChanged = { h ->
                        prefs.edit().putString("history", h.joinToString(",")).apply()
                    },
                )
            }
        }
    }
}
