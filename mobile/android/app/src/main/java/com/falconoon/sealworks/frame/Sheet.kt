package com.falconoon.sealworks.frame

import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.ContentTransform
import androidx.compose.animation.EnterExitState
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.ExitTransition
import androidx.compose.animation.SizeTransform
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.collapse
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.dismiss
import androidx.compose.ui.semantics.expand
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.falconoon.sealworks.R

/**
 * The page's open sheet, drawn natively (FrameScreen's bottom sheet): a handle, the title row with the page's close,
 * and the panel's nodes scrolling under it. At least [minHeight] (the resting height, so a short panel still meets the
 * bottom bar), at most [maxHeight]. Another panel moves in (Design 9): a mode's panel slides the way of the mode bar
 * ([modes]), the selection's rises and sinks back, anything else fades through.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun FrameSheet(panel: FramePanel, closeLabel: String, frame: Frame, minHeight: Dp, maxHeight: Dp,
                        modes: List<FrameState.Mode> = emptyList(), handle: @Composable () -> Unit = { BottomSheetDefaults.DragHandle() },
                        onHeight: (Int) -> Unit = {}, modifier: Modifier = Modifier) {
    val cs = MaterialTheme.colorScheme
    val axis = with(LocalDensity.current) { FrameMotion.axis.roundToPx() }
    Column(modifier.testTag("frame-sheet").fillMaxWidth().heightIn(min = minHeight, max = maxHeight.coerceAtLeast(minHeight))
        .onSizeChanged { onHeight(it.height) }) {
        Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) { handle() }
        // the same panel (its key) updates in place: typing in a field moves nothing
        AnimatedContent(
            targetState = panel,
            contentKey = { it.key() },
            transitionSpec = {
                val m = panelMotion(initialState.key(), targetState.key(), modes)
                sheetMotion(m, axis) using SizeTransform { _, _ -> FrameMotion.spatial() }
            },
            label = "sheet content",
        ) { p ->
            // another panel starts at its top
            val scroll = rememberScrollState()
            // the panel the page has already replaced takes no tap and says nothing to TalkBack while it leaves
            val leaving = transition.targetState != EnterExitState.Visible
            LeaveGuard(leaving) {
                Column {
                    Row(Modifier.padding(start = 20.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                        Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically) {
                            PanelTitle(p.title, MaterialTheme.typography.titleMedium, Modifier.weight(1f, fill = false).testTag("frame-sheet-title"))
                            // the first section's head repeats the title: its hint (예시, n개) moves up beside it
                            p.nodes.firstOrNull()?.takeIf { it.t == "head" && sameTitle(it.title, p.title) }?.hint?.let {
                                Text(it, style = MaterialTheme.typography.labelMedium, color = cs.onSurfaceVariant, modifier = Modifier.padding(start = 10.dp))
                            }
                        }
                        IconButton(onClick = { frame.closeSheet() }) { Icon(painterResource(R.drawable.ic_close), closeLabel) }
                    }
                    Column(Modifier.verticalScroll(scroll).padding(start = 20.dp, end = 20.dp, bottom = 24.dp)) {
                        PanelNodes(frame, p.nodes, p.title)
                    }
                }
            }
        }
    }
}

/** The enter and exit of one sheet content change: shared axis X or Y ([axis] px), fade through, or none. */
private fun sheetMotion(m: PanelMotion, axis: Int): ContentTransform {
    val inFade = fadeIn(FrameMotion.effects()); val outFade = fadeOut(FrameMotion.fastEffects())
    return when (m) {
        PanelMotion.None -> EnterTransition.None togetherWith ExitTransition.None
        PanelMotion.Forward -> (slideInHorizontally(FrameMotion.spatial()) { axis } + inFade) togetherWith (slideOutHorizontally(FrameMotion.spatial()) { -axis } + outFade)
        PanelMotion.Backward -> (slideInHorizontally(FrameMotion.spatial()) { -axis } + inFade) togetherWith (slideOutHorizontally(FrameMotion.spatial()) { axis } + outFade)
        PanelMotion.Up -> (slideInVertically(FrameMotion.spatial()) { axis } + inFade) togetherWith (slideOutVertically(FrameMotion.spatial()) { -axis } + outFade)
        PanelMotion.Down -> (slideInVertically(FrameMotion.spatial()) { -axis } + inFade) togetherWith (slideOutVertically(FrameMotion.spatial()) { axis } + outFade)
        PanelMotion.Fade -> (inFade + scaleIn(FrameMotion.effects(), initialScale = 0.92f)) togetherWith outFade
    }
}

/**
 * The sheet's handle (3b), for TalkBack as for a finger: tapping it opens a resting sheet all the way and brings an open
 * one back to rest ([canShrink]: a mode's panel rests, the selection's doesn't). It names what a tap does, and offers
 * expand, collapse and dismiss (the page's close) as actions. A panel no taller than its rest ([canExpand] false) has
 * nothing to open: its handle takes no tap and offers only dismiss.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun SheetHandle(expanded: Boolean, canShrink: Boolean, expandLabel: String, shrinkLabel: String, closeLabel: String,
                         onExpand: () -> Unit, onShrink: () -> Unit, onClose: () -> Unit, canExpand: Boolean = true,
                         modifier: Modifier = Modifier) {
    val shrinks = expanded && canShrink
    val expands = !expanded && canExpand
    // one semantics node: the clickable's own (a second merging node would hold the words apart from the tap)
    val tap = if (shrinks || expands) Modifier.clickable(onClickLabel = if (shrinks) shrinkLabel else expandLabel) {
        if (expands) onExpand() else onShrink()
    } else Modifier
    Box(modifier.testTag("frame-sheet-handle").then(tap)
        .semantics {
            if (shrinks || expands) contentDescription = if (shrinks) shrinkLabel else expandLabel
            if (expands) expand(expandLabel) { onExpand(); true }
            if (shrinks) collapse(shrinkLabel) { onShrink(); true }
            dismiss(closeLabel) { onClose(); true }
        }, contentAlignment = Alignment.Center) {
        // the handle's own words (a drag handle) would read beside ours
        Box(Modifier.clearAndSetSemantics { }) { BottomSheetDefaults.DragHandle() }
    }
}

/** A sheet's or dialog's title (3b): one line, ending in an ellipsis, and a heading for TalkBack to jump to. */
@Composable
internal fun PanelTitle(title: String, style: TextStyle, modifier: Modifier = Modifier) {
    Text(title, style = style, modifier = modifier.semantics { heading() }, maxLines = 1, overflow = TextOverflow.Ellipsis)
}
