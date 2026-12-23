package com.falconoon.sealworks.frame

import android.os.SystemClock
import androidx.activity.compose.PredictiveBackHandler
import androidx.compose.animation.core.Animatable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.ModalBottomSheetProperties
import androidx.compose.material3.SheetValue
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/**
 * The page's top-most mirrored dialog as a modal bottom sheet: its title, its body as panel controls, and its footer's
 * buttons, each acting on the page's own (the page validates, saves and closes). Back is the page's Back (the sheet
 * follows a back swipe, Design 9); a swipe down
 * or a tap on the scrim asks the page to cancel its dialog; the sheet goes when the page's dialog does, and
 * stays when the page refuses (a dialog busy with its work). A dialog opened over another is a new sheet.
 * The sheet is a window above the activity's, so the page's toasts and menus show inside it while it is up.
 */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class, ExperimentalComposeUiApi::class)
@Composable
internal fun DialogSheet(dialog: FrameDialog, overlays: FrameOverlays, frame: Frame) = key(dialog.id) {
    val id = dialog.id
    val cs = MaterialTheme.colorScheme
    // one gesture can reach both the state's confirmation and onDismissRequest: the page is asked once (a second cancel
    // would close a dialog that refused the first)
    val asked = remember { longArrayOf(0L) }
    val ask = { val now = SystemClock.uptimeMillis(); if (now - asked[0] > ASK_AGAIN_MS) { asked[0] = now; frame.cancelDialog(id) } }
    val state = rememberModalBottomSheetState(skipPartiallyExpanded = true,
        confirmValueChange = { v -> if (v == SheetValue.Hidden) { ask(); false } else true })
    val scope = rememberCoroutineScope()
    // a back swipe's progress: the sheet shrinks about its bottom centre as the finger moves (predictive back)
    val back = remember { Animatable(0f) }
    // the sheet leaves when the page's dialog does (this composable goes); a dialog that refused gets its sheet back
    // Back is the page's Back (handleBack), not the dialog's cancel: the sheet doesn't take it itself
    // a stroke on the signature pad is a drag the sheet must not take (a downward one would pull it down)
    val drawing = remember(dialog.body) { hasPad(dialog.body) }
    // ... and nor does a page card's drag in 쪽 정리, while one is lifted
    val hold = remember { mutableStateOf(false) }
    ModalBottomSheet(onDismissRequest = { ask(); scope.launch { state.show() } }, sheetState = state, containerColor = cs.surfaceContainerLow,
        sheetGesturesEnabled = !drawing && !hold.value,
        properties = ModalBottomSheetProperties(shouldDismissOnBackPress = false),
        modifier = Modifier.graphicsLayer {
            val (sx, sy) = predictiveBackScale(back.value, size.width, size.height, 48.dp.toPx(), 24.dp.toPx())
            scaleX = sx; scaleY = sy; transformOrigin = TransformOrigin(0.5f, 1f)
        }) {
        // a finished swipe (or Back as a key, with no progress) is the page's Back; the sheet is whole again after it,
        // since the page may refuse (여러 개 running). A cancelled swipe springs back and runs nothing
        PredictiveBackHandler { events ->
            try {
                events.collect { back.snapTo(it.progress) }
                frame.backDialog(id)
                scope.launch { back.animateTo(0f, FrameMotion.spatial()) }
            } catch (e: CancellationException) {
                scope.launch { back.animateTo(0f, FrameMotion.spatial()) }
                throw e
            }
        }
        CompositionLocalProvider(LocalInDialog provides true, LocalDialogTitle provides dialog.title, LocalSheetHold provides hold) {
            Column(Modifier.fillMaxWidth().semantics { testTagsAsResourceId = true }.testTag("frame-dialog").dialogPane(dialog.title)) {
                PanelTitle(dialog.title, MaterialTheme.typography.titleLarge, Modifier.padding(start = 24.dp, end = 24.dp, bottom = 12.dp))
                // a menu the page opens from inside its dialog drops from the top of the body
                overlays.menu?.let { m -> Box(Modifier.padding(start = 24.dp).size(1.dp)) { FrameMenuPopup(m, frame) } }
                PanelNodes(frame, dialog.body, dialog.title,
                    Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()).padding(horizontal = 24.dp).padding(bottom = 12.dp))
                FrameToasts(overlays.toasts, frame, Modifier.align(Alignment.CenterHorizontally).padding(horizontal = 12.dp, vertical = 8.dp))
                HorizontalDivider()
                // the main button as in the steps: the whole width, over the quiet ones
                val main = dialog.foot.singleOrNull { it.t == "button" && it.primary == true }
                if (main != null) Button(onClick = { frame.act(main.ref ?: "", "click") }, enabled = main.disabled != true && main.ref != null, shape = RoundedCornerShape(14.dp),
                    modifier = Modifier.fillMaxWidth().then(if (dialog.foot.size == 1) Modifier.imePadding() else Modifier).padding(start = 16.dp, end = 16.dp, top = 12.dp, bottom = if (dialog.foot.size == 1) 12.dp else 0.dp).heightIn(min = 52.dp)) {
                    Text(main.label ?: "", style = MaterialTheme.typography.titleMedium)
                }
                if (main == null || dialog.foot.size > 1) FlowRow(Modifier.fillMaxWidth().imePadding().padding(horizontal = 16.dp, vertical = 12.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    for (n in dialog.foot) if (n !== main) when {
                        n.t == "spacer" -> Spacer(Modifier.weight(1f))
                        n.t == "button" -> {
                            val click = { frame.act(n.ref ?: "", "click"); Unit }
                            val enabled = n.disabled != true && n.ref != null
                            when {
                                n.primary == true -> Button(onClick = click, enabled = enabled) { Text(n.label ?: "") }
                                n.danger == true -> TextButton(onClick = click, enabled = enabled,
                                    colors = ButtonDefaults.textButtonColors(contentColor = cs.error)) { Text(n.label ?: "") }
                                else -> TextButton(onClick = click, enabled = enabled) { Text(n.label ?: "") }
                            }
                        }
                        else -> NodeView(frame, n)
                    }
                }
            }
        }
    }
}

// gestures closer together than this are one ask
private const val ASK_AGAIN_MS = 400L

/** The dialog sheet's pane (3b): TalkBack announces its title when it opens. */
internal fun Modifier.dialogPane(title: String): Modifier = semantics { paneTitle = title }
