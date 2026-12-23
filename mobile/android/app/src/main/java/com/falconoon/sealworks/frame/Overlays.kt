package com.falconoon.sealworks.frame

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.MutableTransitionState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.MenuDefaults
import androidx.compose.material3.Snackbar
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.dp
import com.falconoon.sealworks.R
import kotlinx.coroutines.flow.first

/**
 * A page menu (openMenu) as a Material menu: separators, group heads, checked and red items, with the page's words.
 * Picking an item runs the page's own (Frame.pickMenu); dismissing it (a tap outside, Back) dismisses the page's.
 * The menu is a window of its own, so it carries the test tags as resource ids itself.
 */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
internal fun FrameMenuPopup(menu: FrameMenu, frame: Frame, offset: DpOffset = DpOffset.Zero) {
    val cs = MaterialTheme.colorScheme
    DropdownMenu(expanded = true, onDismissRequest = { frame.pickMenu(null) }, offset = offset,
        modifier = Modifier.semantics { testTagsAsResourceId = true }.testTag("frame-menu")) {
        for (n in menu.items) when (n.t) {
            "sep" -> HorizontalDivider(Modifier.padding(vertical = 4.dp))
            "head" -> Text(n.title ?: "", style = MaterialTheme.typography.labelMedium, color = cs.primary,
                modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp))
            "item" -> DropdownMenuItem(
                text = { Text(n.label ?: "") },
                onClick = { n.ref?.let { frame.pickMenu(it) } },
                enabled = n.disabled != true,
                trailingIcon = if (n.on == true) ({ Icon(painterResource(R.drawable.ic_check), null) }) else null,
                colors = if (n.danger == true) MenuDefaults.itemColors(textColor = cs.error) else MenuDefaults.itemColors(),
            )
        }
    }
}

/**
 * The page's toasts as snackbars, in its order. The page still decides when each goes; its buttons run its own
 * actions. A snackbar slides and fades in, and fades out where it was when the page takes its toast away. A finger
 * resting on a snackbar holds its timer, as the pointer does on the page's (seen on the initial pass, so the action
 * still gets its tap).
 */
@Composable
internal fun FrameToasts(toasts: List<FrameToast>, frame: Frame, modifier: Modifier = Modifier) {
    var shown by remember { mutableStateOf(emptyList<ShownToast>()) }
    val list = mergeLeaving(shown, toasts)
    SideEffect { shown = list }
    if (list.isEmpty()) return
    val cs = MaterialTheme.colorScheme
    Column(modifier.widthIn(max = 560.dp).testTag("frame-toasts"), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        for (s in list) key(s.toast.id) {
            val t = s.toast
            val vis = remember { MutableTransitionState(false) }
            SideEffect { vis.targetState = !s.leaving }
            // a snackbar that has faded out goes from the list
            if (s.leaving) LaunchedEffect(Unit) {
                snapshotFlow { vis.isIdle && !vis.currentState }.first { it }
                shown = shown.filterNot { it.toast.id == t.id }
            }
            AnimatedVisibility(vis, enter = fadeIn(FrameMotion.effects()) + slideInVertically(FrameMotion.spatial()) { it / 2 },
                exit = fadeOut(FrameMotion.fastEffects())) {
                LeaveGuard(s.leaving) {
                    Snackbar(
                        // the page's toasts are a live region (errors an alert): TalkBack reads a snackbar as it comes
                        modifier = Modifier.semantics { liveRegion = toastLiveRegion(t.err) }.then(if (s.leaving) Modifier else Modifier.pointerInput(t.id) {
                            awaitEachGesture {
                                awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
                                frame.holdToast(t.id, true)
                                waitForUpOrCancellation(PointerEventPass.Initial)
                                frame.holdToast(t.id, false)
                            }
                        }),
                        containerColor = if (t.err) cs.errorContainer else cs.inverseSurface,
                        contentColor = if (t.err) cs.onErrorContainer else cs.inverseOnSurface,
                        action = if (t.actions.isEmpty()) null else ({
                            Row {
                                for (a in t.actions) TextButton(onClick = { frame.act(a.ref, "click") },
                                    colors = ButtonDefaults.textButtonColors(contentColor = if (t.err) cs.error else cs.inversePrimary)) { Text(a.label) }
                            }
                        }),
                    ) {
                        if (t.progress == null) Text(t.text)
                        else Column(verticalArrangement = Arrangement.spacedBy(10.dp)) { Text(t.text); WorkBar(t.progress, LocalContentColor.current) }
                    }
                }
            }
        }
    }
}

/** how TalkBack reads a toast as it comes: an error interrupts, anything else waits its turn */
internal fun toastLiveRegion(err: Boolean) = if (err) LiveRegionMode.Assertive else LiveRegionMode.Polite
