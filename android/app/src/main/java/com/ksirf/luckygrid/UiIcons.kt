package com.ksirf.luckygrid

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.unit.dp

/**
 * The project's single icon set (DESIGN.md §10): filled Material Rounded forms
 * on a 24 px grid, the same glyphs the desktop build rasterises from
 * `src/icons/icons_data.rs`. Only the glyphs this app actually uses live here
 * so the build does not depend on the full material-icons-extended artifact;
 * the range stepper's minus is written as a geometry glyph below rather than
 * an icon.
 */
object UiIcons {
    private fun icon(name: String, path: String): ImageVector = ImageVector.Builder(
        name = name,
        defaultWidth = 24.dp,
        defaultHeight = 24.dp,
        viewportWidth = 24f,
        viewportHeight = 24f,
    ).addPath(
        pathData = addPathNodes(path),
        fill = SolidColor(Color.Black),
    ).build()

    /** Play: draw, new round. */
    val Play: ImageVector by lazy {
        icon(
            "Rounded.Play",
            "M7,5.6v12.8c0,0.79 0.87,1.27 1.54,0.84l9.8,-6.4c0.61,-0.4 0.61,-1.28 0,-1.68L8.54,4.76C7.87,4.33 7,4.81 7,5.6z",
        )
    }

    /** Tune: preferences, range label. */
    val Tune: ImageVector by lazy {
        icon(
            "Rounded.Tune",
            // three tracks with a thick round knob on each (matches the desktop tune glyph)
            "M3,5h18a1,1 0 0 1 0,2H3a1,1 0 0 1 0,-2z " +
                "M3,11h18a1,1 0 0 1 0,2H3a1,1 0 0 1 0,-2z " +
                "M3,17h18a1,1 0 0 1 0,2H3a1,1 0 0 1 0,-2z " +
                "M16.2,3.2a2.8,2.8 0 1 0 0,5.6a2.8,2.8 0 1 0 0,-5.6z " +
                "M8.2,9.2a2.8,2.8 0 1 0 0,5.6a2.8,2.8 0 1 0 0,-5.6z " +
                "M16.2,15.2a2.8,2.8 0 1 0 0,5.6a2.8,2.8 0 1 0 0,-5.6z",
        )
    }

    /** Refresh: reset the camera view. */
    val Refresh: ImageVector by lazy {
        icon(
            "Rounded.Refresh",
            "M17.65,6.35C16.2,4.9 14.21,4 12,4c-4.09,0 -7.19,3.72 -6.39,7.69l1.94,-0.39C7,9.15 9.26,6 12,6c1.66,0 " +
                "3.14,0.69 4.22,1.78L13,11h7V4l-2.35,2.35z " +
                "M12,18c-1.66,0 -3.14,-0.69 -4.22,-1.78L11,13H4v7l2.35,-2.35C7.8,19.1 9.79,20 12,20c4.08,0 7.19,-3.72 " +
                "6.39,-7.69l-1.94,0.39C17,16.85 14.74,20 12,20z",
        )
    }

    /** Plus: stepper increase. */
    val Plus: ImageVector by lazy {
        icon(
            "Rounded.Add",
            "M18,13h-5v5c0,0.55 -0.45,1 -1,1s-1,-0.45 -1,-1v-5H6c-0.55,0 -1,-0.45 -1,-1s0.45,-1 1,-1h5V6c0,-0.55 0.45,-1 " +
                "1,-1s1,0.45 1,1v5h5c0.55,0 1,0.45 1,1s-0.45,1 -1,1z",
        )
    }

    /** Undo: restore this round. */
    val Undo: ImageVector by lazy {
        icon(
            "Rounded.Undo",
            "M12.5,8c-2.65,0 -5.05,0.99 -6.9,2.6L2,7v9h9l-3.62,-3.62c1.39,-1.16 3.16,-1.88 5.12,-1.88c3.54,0 6.55,2.31 " +
                "7.6,5.5l2.37,-0.78C21.08,11.03 17.15,8 12.5,8z",
        )
    }

    /** Toggle (checklist): the leading icon of each switch row. */
    val Switch: ImageVector by lazy {
        icon(
            "Rounded.Toggle",
            "M17,7H7c-2.76,0 -5,2.24 -5,5s2.24,5 5,5h10c2.76,0 5,-2.24 5,-5s-2.24,-5 -5,-5z " +
                "M9.3,7a1.7,1.7 0 1 0 0,3.4a1.7,1.7 0 1 0 0,-3.4z " +
                "M12.6,10.4a1.7,1.7 0 1 0 0,3.4a1.7,1.7 0 1 0 0,-3.4z " +
                "M9.3,13.8a1.7,1.7 0 1 0 0,3.4a1.7,1.7 0 1 0 0,-3.4z",
        )
    }

    /** Close: the collapsing bar's collapse toggle. */
    val Close: ImageVector by lazy {
        icon(
            "Rounded.Close",
            "M18.3,5.71c-0.39,-0.39 -1.02,-0.39 -1.41,0L12,10.59 7.11,5.7c-0.39,-0.39 -1.02,-0.39 -1.41,0" +
                "s-0.39,1.02 0,1.41L10.59,12 5.7,16.89c-0.39,0.39 -0.39,1.02 0,1.41s1.02,0.39 1.41,0L12,13.41" +
                "l4.89,4.89c0.39,0.39 1.02,0.39 1.41,0s0.39,-1.02 0,-1.41L13.41,12l4.89,-4.89C18.68,6.73 18.68,6.1 18.3,5.71z",
        )
    }

    /** Check: selected accent chip, history label. */
    val Check: ImageVector by lazy {
        icon(
            "Rounded.Check",
            "M9,16.17L4.83,12l-1.42,1.41L9,19 21,7l-1.41,-1.41z",
        )
    }
}
