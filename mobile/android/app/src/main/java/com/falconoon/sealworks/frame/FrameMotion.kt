package com.falconoon.sealworks.frame

import androidx.compose.animation.core.SpringSpec
import androidx.compose.animation.core.spring
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

/**
 * The frame's motion (Design 9): one set of springs, Material 3's standard motion scheme, and the pure choices of which
 * way a thing moves. No durations of our own: Compose scales springs by the system's animator duration scale, so
 * "Remove animations" lands everything at once.
 */
internal object FrameMotion {
    /** things that move across the screen: a panel, a sheet, a snackbar */
    fun <T> spatial(): SpringSpec<T> = spring(dampingRatio = 0.9f, stiffness = 700f)
    fun <T> fastSpatial(): SpringSpec<T> = spring(dampingRatio = 0.9f, stiffness = 1400f)
    /** things that change in place: opacity, colour */
    fun <T> effects(): SpringSpec<T> = spring(dampingRatio = 1f, stiffness = 1600f)
    fun <T> fastEffects(): SpringSpec<T> = spring(dampingRatio = 1f, stiffness = 3800f)
    /** how far a shared axis motion travels */
    val axis: Dp = 30.dp
}

/** What makes the sheet's content another panel: typing in a field changes the nodes, not the key. */
internal data class PanelKey(val side: String, val mode: String, val title: String)

internal fun FramePanel.key(): PanelKey = PanelKey(side, mode, title)

internal enum class PanelMotion { None, Forward, Backward, Up, Down, Fade }

/**
 * How the sheet's content moves from [from] to [to]: a mode's panel slides the way of the mode bar ([order], the page's
 * modes from [fromMode] to [toMode]), the selection's panel rises over it and sinks back, anything else fades through.
 * The same panel, or the sheet's first panel, doesn't move.
 */
internal fun panelMotion(from: PanelKey?, to: PanelKey, fromMode: String?, toMode: String, order: List<String>): PanelMotion {
    if (from == null || from == to) return PanelMotion.None
    if (from.side != to.side) return PanelMotion.Fade
    return when {
        from.mode == "lib" && to.mode == "lib" -> {
            val a = order.indexOf(fromMode); val b = order.indexOf(toMode)
            when {
                a < 0 || b < 0 || a == b -> PanelMotion.Fade
                b > a -> PanelMotion.Forward
                else -> PanelMotion.Backward
            }
        }
        from.mode == "lib" && to.mode == "insp" -> PanelMotion.Up
        from.mode == "insp" && to.mode == "lib" -> PanelMotion.Down
        else -> PanelMotion.Fade
    }
}
