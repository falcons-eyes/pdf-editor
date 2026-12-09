package com.falconoon.sealworks.frame

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SmallFloatingActionButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.falconoon.sealworks.R

private fun selIcon(id: String): Int = when (id) {
    "sb-adjust" -> R.drawable.ic_sb_adjust
    "sb-dup" -> R.drawable.ic_sb_dup
    "sb-move" -> R.drawable.ic_sb_move
    "sb-gan" -> R.drawable.ic_sb_gan
    else -> R.drawable.ic_sb_del
}

/**
 * What floats over the editor's page, above the sheet (lifted by the sheet's visible height): the selected item's quick
 * actions (#sel-bar) and, while the bars show and there is room, undo/redo (#fab-hist), the page number (#page-pill)
 * and zoom. Each presses the page's own control (Frame.press).
 */
@Composable
internal fun FloatingControls(state: FrameState, barsShown: Boolean, lift: Dp, roomy: Boolean, narrow: Boolean, frame: Frame, modifier: Modifier = Modifier) {
    val cs = MaterialTheme.colorScheme
    Column(modifier.testTag("frame-floating").fillMaxWidth().padding(start = 12.dp, end = 12.dp, bottom = lift + 12.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(10.dp)) {
        AnimatedVisibility(state.selBar.isNotEmpty(), enter = fadeIn() + slideInVertically { it / 2 }, exit = fadeOut() + slideOutVertically { it / 2 }) {
            SelBar(state.selBar, narrow, frame)
        }
        if (barsShown && roomy) Box(Modifier.fillMaxWidth()) {
            if (state.canUndo || state.canRedo) Box(Modifier.align(Alignment.BottomStart)) {
                HistoryButtons(state.canUndo, state.canRedo, state.undoLabel, state.redoLabel,
                    onUndo = { frame.press("btn-undo") }, onRedo = { frame.press("btn-redo") })
            }
            if (state.pill.isNotEmpty() && state.selBar.isEmpty() && !narrow) Surface(Modifier.align(Alignment.Center), shape = RoundedCornerShape(50), color = cs.inverseSurface.copy(alpha = 0.8f)) {
                Rolling(state.pill) { Text(it, color = cs.inverseOnSurface, style = MaterialTheme.typography.labelMedium, modifier = Modifier.padding(horizontal = 10.dp, vertical = 4.dp)) }
            }
            Surface(Modifier.align(Alignment.BottomEnd), shape = RoundedCornerShape(50), color = cs.surfaceContainerHigh, shadowElevation = 3.dp) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    val zb = if (narrow) Modifier.size(40.dp) else Modifier
                    IconButton(onClick = { frame.press("btn-zoom-out") }, zb) { Icon(painterResource(R.drawable.ic_zoom_out), state.zoomOut) }
                    TextButton(onClick = { frame.press("btn-fit-w") }, contentPadding = PaddingValues(horizontal = 2.dp)) { Rolling(state.zoom) { Text(it, style = MaterialTheme.typography.labelLarge) } }
                    IconButton(onClick = { frame.press("btn-zoom-in") }, zb) { Icon(painterResource(R.drawable.ic_zoom_in), state.zoomIn) }
                }
            }
        }
    }
}

/** A number that rolls the way it changes (the zoom, the page number): up when it grows, down when it shrinks; other text fades. */
@Composable
private fun Rolling(text: String, content: @Composable (String) -> Unit) {
    AnimatedContent(text, transitionSpec = {
        val d = countDirection(initialState, targetState)
        (if (d == 0) fadeIn(FrameMotion.effects()) togetherWith fadeOut(FrameMotion.fastEffects())
        else (slideInVertically(FrameMotion.spatial()) { it * d } + fadeIn(FrameMotion.effects())) togetherWith
            (slideOutVertically(FrameMotion.spatial()) { -it * d } + fadeOut(FrameMotion.fastEffects())))
            .using(SizeTransform(clip = false))
    }, label = "rolling number") { content(it) }
}

/** the selected item's quick actions: icons alone under 360dp, and for all but 조정 and 간인 when there are four or more */
@Composable
private fun SelBar(items: List<FrameState.Button>, narrow: Boolean, frame: Frame) {
    val cs = MaterialTheme.colorScheme
    Surface(Modifier.testTag("frame-selbar"), shape = RoundedCornerShape(28.dp), color = cs.surfaceContainerHighest, shadowElevation = 6.dp) {
        Row(Modifier.padding(horizontal = 6.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            val tight = items.size >= 4
            for (b in items) {
                val color = if (b.danger) cs.error else cs.onSurface
                val press = { frame.press(b.id); Unit }
                when {
                    narrow -> IconButton(onClick = press, Modifier.size(40.dp), enabled = !b.disabled) { Icon(painterResource(selIcon(b.id)), b.label, tint = color) }
                    tight && b.id != "sb-adjust" && b.id != "sb-gan" -> IconButton(onClick = press, enabled = !b.disabled) { Icon(painterResource(selIcon(b.id)), b.label, tint = color) }
                    else -> TextButton(onClick = press, enabled = !b.disabled, colors = ButtonDefaults.textButtonColors(contentColor = color)) {
                        Icon(painterResource(selIcon(b.id)), null, Modifier.size(18.dp)); Spacer(Modifier.width(6.dp)); Text(b.label, maxLines = 1)
                    }
                }
            }
        }
    }
}

/**
 * Undo and redo (#fab-hist): dimmed when there is nothing to undo or redo, and then disabled for TalkBack too (3b); a tap
 * on a dimmed one does nothing.
 */
@Composable
internal fun HistoryButtons(canUndo: Boolean, canRedo: Boolean, undoLabel: String, redoLabel: String, onUndo: () -> Unit, onRedo: () -> Unit) {
    val cs = MaterialTheme.colorScheme
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        for ((can, label, icon, on) in listOf(Quad(canUndo, undoLabel, R.drawable.ic_undo, onUndo), Quad(canRedo, redoLabel, R.drawable.ic_redo, onRedo))) {
            SmallFloatingActionButton(onClick = { if (can) on() }, containerColor = cs.surfaceContainerHigh,
                contentColor = if (can) cs.onSurface else cs.onSurface.copy(alpha = 0.38f),
                modifier = Modifier.semantics { if (!can) disabled() }) { Icon(painterResource(icon), label) }
        }
    }
}

private data class Quad(val can: Boolean, val label: String, val icon: Int, val on: () -> Unit)
