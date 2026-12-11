package com.falconoon.sealworks.frame

import androidx.compose.animation.core.SpringSpec
import androidx.compose.animation.core.spring
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.clearAndSetSemantics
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
 * How the sheet's content moves from [from] to [to]: a mode's panel slides the way of the mode bar ([modes], the page's
 * modes in order), the selection's panel rises over it and sinks back, anything else fades through. The same panel, or
 * the sheet's first panel, doesn't move. A mode's panel is known by its title, the mode's label (the page titles it so):
 * the page's state and its panel reach the frame in separate posts, so the state's mode can't say which panel was which.
 */
internal fun panelMotion(from: PanelKey?, to: PanelKey, modes: List<FrameState.Mode>): PanelMotion {
    if (from == null || from == to) return PanelMotion.None
    if (from.side != to.side) return PanelMotion.Fade
    return when {
        from.mode == "lib" && to.mode == "lib" -> {
            val a = modes.indexOfFirst { sameTitle(it.label, from.title) }
            val b = modes.indexOfFirst { sameTitle(it.label, to.title) }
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

/**
 * Content on its way out (a panel, a bar, a snackbar, the floating controls): what the page has already replaced takes
 * no tap and says nothing to TalkBack while it leaves.
 */
@Composable
internal fun LeaveGuard(leaving: Boolean, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    Box(modifier.then(if (leaving) Modifier.clearAndSetSemantics {} else Modifier)) {
        content()
        if (leaving) Box(Modifier.matchParentSize().pointerInput(Unit) {
            awaitPointerEventScope { while (true) awaitPointerEvent().changes.forEach { it.consume() } }
        })
    }
}

/** Which way a number rolls from [old] to [new] (the first whole number in each): 1 up, -1 down, 0 when equal or either has none. */
internal fun countDirection(old: String, new: String): Int {
    val first = Regex("\\d+")
    val a = first.find(old)?.value?.toLongOrNull() ?: return 0
    val b = first.find(new)?.value?.toLongOrNull() ?: return 0
    return b.compareTo(a).coerceIn(-1, 1)
}

/** A snackbar on screen: one of the page's toasts, or one the page took away that is still fading out. */
internal data class ShownToast(val toast: FrameToast, val leaving: Boolean)

/**
 * The snackbars to show for the page's [now] toasts, given what [shown] had: [now]'s in its order with its values, and
 * each toast of [shown] that [now] lacks kept at its old place, leaving. A leaving toast that comes back isn't leaving.
 */
internal fun mergeLeaving(shown: List<ShownToast>, now: List<FrameToast>): List<ShownToast> {
    val ids = now.mapTo(HashSet()) { it.id }
    val out = now.mapTo(ArrayList()) { ShownToast(it, false) }
    shown.forEachIndexed { i, s -> if (s.toast.id !in ids) out.add(minOf(i, out.size), ShownToast(s.toast, true)) }
    return out
}

/**
 * How far a dialog sheet shrinks under a back swipe at [progress] (0..1): at most [maxXPx] off its width and [maxYPx]
 * off its height (Material 3's bottom sheet: 48dp and 24dp), as scale factors (x, y). A side with no size stays 1.
 */
internal fun predictiveBackScale(progress: Float, widthPx: Float, heightPx: Float, maxXPx: Float, maxYPx: Float): Pair<Float, Float> {
    val p = progress.coerceIn(0f, 1f)
    val x = if (widthPx <= 0f) 1f else 1f - p * minOf(maxXPx, widthPx) / widthPx
    val y = if (heightPx <= 0f) 1f else 1f - p * minOf(maxYPx, heightPx) / heightPx
    return x to y
}
