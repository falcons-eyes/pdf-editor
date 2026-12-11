package com.falconoon.sealworks.frame

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.systemBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExtendedFloatingActionButton
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.FloatingActionButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationRail
import androidx.compose.material3.NavigationRailItem
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.dp
import com.falconoon.sealworks.R

private fun modeIcon(id: String): Int = when (id) {
    "cover" -> R.drawable.ic_mode_cover
    "pages" -> R.drawable.ic_mode_pages
    "check" -> R.drawable.ic_mode_check
    else -> R.drawable.ic_mode_sign
}

/** The top bar (the page's titlebar): back, the document and 열기 / 완료 in the editor; "Sealworks" and ⋮ at home. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun TopBar(state: FrameState, frame: Frame, menu: FrameMenu? = null) {
    val cs = MaterialTheme.colorScheme
    val editor = state.view == "editor"
    TopAppBar(
        modifier = Modifier.testTag("frame-topbar"),
        expandedHeight = TOP_BAR_DP.dp,
        windowInsets = WindowInsets.statusBars,
        colors = TopAppBarDefaults.topAppBarColors(containerColor = cs.surfaceContainer.copy(alpha = 0.94f)),
        navigationIcon = {
            if (editor) IconButton(onClick = { frame.goHome() }) { Icon(painterResource(R.drawable.ic_back), state.backLabel) }
        },
        title = {
            // at large text sizes (130% and up) the subtitle would push the title out of the 56dp bar: the title alone
            val roomy = LocalDensity.current.fontScale < 1.3f
            Column {
                // the page heads its Library itself (보관함)
                Text(if (editor) state.title else "Sealworks", maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleMedium)
                if (editor && roomy && state.subtitle.isNotEmpty()) Text(state.subtitle, maxLines = 1, overflow = TextOverflow.Ellipsis,
                    style = MaterialTheme.typography.bodySmall, color = cs.onSurfaceVariant)
            }
        },
        actions = {
            if (editor) {
                IconButton(onClick = { frame.press("btn-open") }) { Icon(painterResource(R.drawable.ic_open), state.openLabel) }
                // 완료 is one press of the page's #btn-done: the page opens what comes next itself
                // (the menu it opens drops from here)
                if (!state.doneHidden) Box {
                    Button(onClick = { frame.press("btn-done") }, enabled = !state.doneDisabled, modifier = Modifier.padding(end = 8.dp)) {
                        Text(state.doneLabel, maxLines = 1)
                    }
                    if (menu?.anchor == "btn-done") FrameMenuPopup(menu, frame, DpOffset(0.dp, 4.dp))
                }
            } else Box {
                IconButton(onClick = { frame.press("btn-more") }) { Icon(painterResource(R.drawable.ic_more), state.moreLabel) }
                if (menu?.anchor == "btn-more") FrameMenuPopup(menu, frame)
            }
        },
    )
}

/** The editor's four modes (#mode-bar) as a 64dp bar: Material's NavigationBar is fixed at 80dp. */
@Composable
internal fun ModeBar(state: FrameState, onMode: (String) -> Unit) {
    Surface(Modifier.semantics { contentDescription = state.modeLabel }.testTag("frame-modebar"), color = MaterialTheme.colorScheme.surfaceContainer) {
        Row(Modifier.fillMaxWidth().navigationBarsPadding().heightIn(min = 64.dp).selectableGroup(), verticalAlignment = Alignment.CenterVertically) {
            for (m in state.modes) {
                NavigationBarItem(
                    selected = state.mode == m.id,
                    onClick = { onMode(m.id) },
                    icon = { Icon(painterResource(modeIcon(m.id)), contentDescription = null) },
                    label = { Text(m.label, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.labelSmall) },
                )
            }
        }
    }
}

/** The modes at the side of a wide window (600dp and wider: landscape, an unfolded or large screen). */
@Composable
internal fun ModeRail(state: FrameState, onMode: (String) -> Unit) {
    NavigationRail(
        Modifier.semantics { contentDescription = state.modeLabel }.testTag("frame-moderail"),
        containerColor = MaterialTheme.colorScheme.surfaceContainer,
        windowInsets = WindowInsets.systemBars.only(WindowInsetsSides.Vertical),
    ) {
        Spacer(Modifier.weight(1f))
        for (m in state.modes) {
            NavigationRailItem(
                selected = state.mode == m.id,
                onClick = { onMode(m.id) },
                icon = { Icon(painterResource(modeIcon(m.id)), contentDescription = null) },
                label = { Text(m.label, maxLines = 1, style = MaterialTheme.typography.labelSmall) },
            )
        }
        Spacer(Modifier.weight(1f))
    }
}

/** The Library's bar (#bottombar): 서명·도장, 봉인 확인 and 열기, 72dp instead of BottomAppBar's 80. */
@Composable
internal fun LibraryBar(state: FrameState, frame: Frame, narrow: Boolean) {
    Surface(Modifier.testTag("frame-librarybar"), color = MaterialTheme.colorScheme.surfaceContainer) {
        Row(Modifier.fillMaxWidth().navigationBarsPadding().heightIn(min = 72.dp).padding(horizontal = 12.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            // 서명·도장 and 봉인 확인 at the start; the open button keeps its whole label, so a long 서명·도장 label gives way
            Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                // a cover screen or a narrow window has room for the icon only
                if (narrow) FilledTonalIconButton(onClick = { frame.press("bb-lib") }) { Icon(painterResource(R.drawable.ic_lib), state.libLabel) }
                else FilledTonalButton(onClick = { frame.press("bb-lib") }, Modifier.weight(1f, fill = false)) {
                    Icon(painterResource(R.drawable.ic_lib), null, Modifier.size(18.dp)); Spacer(Modifier.width(8.dp))
                    Text(state.libLabel, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                // 봉인 확인 is also on the Library page itself: a narrow window keeps the bar to two buttons
                if (state.verifyShown && !narrow) IconButton(onClick = { frame.press("bb-verify") }) { Icon(painterResource(R.drawable.ic_verify), state.verifyLabel) }
            }
            // the content-slot form: the icon-and-text form leaves the label out of the accessibility tree
            ExtendedFloatingActionButton(onClick = { frame.press("bb-open") }, elevation = FloatingActionButtonDefaults.bottomAppBarFabElevation()) {
                Icon(painterResource(R.drawable.ic_open), null)
                Spacer(Modifier.width(12.dp))
                Text(state.openLabel, maxLines = 1, softWrap = false)
            }
        }
    }
}
