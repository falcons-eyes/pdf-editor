package com.falconoon.sealworks.frame

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.falconoon.sealworks.R

/**
 * The page's open sheet, drawn natively (FrameScreen's bottom sheet): a handle, the title row with the page's close,
 * and the panel's nodes scrolling under it. At least [minHeight] (the resting height, so a short panel still meets the
 * bottom bar), at most [maxHeight].
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun FrameSheet(panel: FramePanel, closeLabel: String, frame: Frame, minHeight: Dp, maxHeight: Dp, modifier: Modifier = Modifier) {
    val cs = MaterialTheme.colorScheme
    // another panel (a mode, the selection, the Library) starts at its top
    val scroll = remember(panel.side, panel.mode, panel.title) { ScrollState(0) }
    Column(modifier.testTag("frame-sheet").fillMaxWidth().heightIn(min = minHeight, max = maxHeight.coerceAtLeast(minHeight))) {
        Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) { BottomSheetDefaults.DragHandle() }
        Row(Modifier.padding(start = 20.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically) {
                Text(panel.title, style = MaterialTheme.typography.titleMedium, modifier = Modifier.weight(1f, fill = false), maxLines = 1, overflow = TextOverflow.Ellipsis)
                // the first section's head repeats the title: its hint (예시, n개) moves up beside it
                panel.nodes.firstOrNull()?.takeIf { it.t == "head" && sameTitle(it.title, panel.title) }?.hint?.let {
                    Text(it, style = MaterialTheme.typography.labelMedium, color = cs.onSurfaceVariant, modifier = Modifier.padding(start = 10.dp))
                }
            }
            IconButton(onClick = { frame.closeSheet() }) { Icon(painterResource(R.drawable.ic_close), closeLabel) }
        }
        Column(Modifier.verticalScroll(scroll).padding(start = 20.dp, end = 20.dp, bottom = 24.dp)) {
            PanelNodes(frame, panel.nodes, panel.title)
        }
    }
}
