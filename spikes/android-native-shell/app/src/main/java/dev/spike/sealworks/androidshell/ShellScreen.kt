package dev.spike.sealworks.androidshell

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.ArrowBack
import androidx.compose.material.icons.automirrored.outlined.DriveFileMove
import androidx.compose.material.icons.automirrored.outlined.Redo
import androidx.compose.material.icons.automirrored.outlined.Undo
import androidx.compose.material.icons.outlined.*
import androidx.compose.material.icons.filled.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import kotlinx.coroutines.launch

private fun modeIcon(id: String, on: Boolean): ImageVector = when (id) {
    "sign" -> if (on) Icons.Filled.Draw else Icons.Outlined.Draw
    "cover" -> if (on) Icons.Filled.VisibilityOff else Icons.Outlined.VisibilityOff
    "pages" -> if (on) Icons.Filled.FileCopy else Icons.Outlined.FileCopy
    else -> if (on) Icons.Filled.VerifiedUser else Icons.Outlined.VerifiedUser
}

private fun selIcon(id: String): ImageVector = when (id) {
    "sb-adjust" -> Icons.Outlined.Tune
    "sb-dup" -> Icons.Outlined.ContentCopy
    "sb-move" -> Icons.AutoMirrored.Outlined.DriveFileMove
    "sb-gan" -> Icons.Outlined.Approval
    "sb-del" -> Icons.Outlined.Delete
    else -> Icons.Outlined.MoreHoriz
}

/**
 * The native frame (ContentView.swift on macOS): a Material top app bar, the page's modes as a navigation bar, the
 * page's side panel as a standard bottom sheet resting on that bar, floating undo/redo and zoom, the selected item's
 * quick actions, snackbars, menus and dialog sheets. The WebView runs under the top bar.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ShellScreen(shell: Shell, onOpen: () -> Unit) {
    val s = shell.state
    val panel = shell.panel
    val editor = s.view == "editor"
    val density = LocalDensity.current
    val cs = MaterialTheme.colorScheme

    // the page's sheet (SHEET.side) drives the native one; dragging the native one away closes the page's
    val sheetState = rememberStandardBottomSheetState(
        initialValue = SheetValue.Hidden, skipHiddenState = false,
        confirmValueChange = { v -> if (v == SheetValue.Hidden && shell.panel.open) shell.closeSheet(); true },
    )
    val scaffold = rememberBottomSheetScaffoldState(bottomSheetState = sheetState)
    LaunchedEffect(panel.open, panel.mode, panel.side) {
        when {
            !panel.open -> sheetState.hide()
            panel.side == "ed-side" && panel.mode == "lib" -> sheetState.partialExpand()
            else -> sheetState.expand()
        }
    }

    // the page's own background under the document and the Library: the frame's Material surface, light or dark
    val under = cs.surfaceContainer
    LaunchedEffect(under) { shell.setUnder(String.format("#%06X", under.toArgb() and 0xFFFFFF)) }

    Column(Modifier.fillMaxSize()) {
        BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
            val areaH = maxHeight
            // the Flip's cover screen (260 × 512dp) and other narrow or short windows
            val narrow = maxWidth < 360.dp
            val short = areaH < 480.dp
            BottomSheetScaffold(
                scaffoldState = scaffold,
                sheetPeekHeight = if (short) minOf(260.dp, areaH * 0.5f) else 260.dp,
                sheetContainerColor = cs.surfaceContainerLow,
                sheetShadowElevation = 8.dp,
                containerColor = cs.surfaceContainer,
                sheetContent = {
                    Column(Modifier.fillMaxWidth().heightIn(max = areaH * 0.88f).padding(horizontal = 20.dp)) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically) {
                                Text(panel.title, style = MaterialTheme.typography.titleMedium, modifier = Modifier.weight(1f, fill = false), maxLines = 1, overflow = TextOverflow.Ellipsis)
                                // the first section's head repeats the title; its hint (예시, n개) moves up beside it
                                panel.nodes.firstOrNull()?.takeIf { it.t == "head" && sameTitle(it.title, panel.title) }?.hint?.let {
                                    Text(it, style = MaterialTheme.typography.labelMedium, color = cs.onSurfaceVariant, modifier = Modifier.padding(start = 10.dp))
                                }
                            }
                            IconButton(onClick = { shell.closeSheet() }) { Icon(Icons.Outlined.Close, "닫기") }
                        }
                        Column(Modifier.verticalScroll(rememberScrollState()).padding(bottom = 24.dp)) {
                            PanelNodes(shell, panel.nodes, sheetTitle = panel.title)
                        }
                    }
                },
            ) { _ ->
                Box(Modifier.fillMaxSize()) {
                    // wrapped in a FrameLayout with MATCH_PARENT: Compose gives an AndroidView WRAP_CONTENT, and a wrap-content
                    // WebView lays the page out with 100vh (and html { height: 100% }) = 0
                    AndroidView(factory = { c -> android.widget.FrameLayout(c).apply {
                        val wv = shell.makeWebView(); (wv.parent as? android.view.ViewGroup)?.removeView(wv)
                        addView(wv, android.widget.FrameLayout.LayoutParams(android.view.ViewGroup.LayoutParams.MATCH_PARENT, android.view.ViewGroup.LayoutParams.MATCH_PARENT))
                    } }, modifier = Modifier.fillMaxSize())

                    // the top bar floats over the page; the page starts below it (--native-top)
                    TopBar(shell, s, onOpen, Modifier.align(Alignment.TopCenter).onSizeChanged { sz ->
                        shell.setInsets(with(density) { sz.height.toDp().value.toInt() }, 0)
                    })

                    // what floats over the page above the sheet: snackbars, quick actions, undo/redo, zoom
                    val sheetTop = runCatching { sheetState.requireOffset() }.getOrNull()
                    val lift = if (sheetTop != null && sheetState.currentValue != SheetValue.Hidden) with(density) { (areaH.toPx() - sheetTop).toDp() } else 0.dp
                    // too little page left above the sheet: the floating controls would sit under the top bar
                    val roomy = areaH - lift > 220.dp
                    Column(Modifier.align(Alignment.BottomCenter).fillMaxWidth().padding(bottom = lift.coerceIn(0.dp, areaH * 0.6f) + 12.dp, start = 12.dp, end = 12.dp),
                        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        Toasts(shell, shell.toasts)
                        // the selected item's quick actions (#sel-bar), above the floating controls
                        AnimatedVisibility(editor && s.selBar.isNotEmpty(), enter = fadeIn() + slideInVertically { it / 2 }, exit = fadeOut() + slideOutVertically { it / 2 }) {
                            SelBar(shell, s, narrow)
                        }
                        if (editor && roomy) Box(Modifier.fillMaxWidth()) {
                            // undo / redo (the page's #fab-hist), bottom left
                            Row(Modifier.align(Alignment.BottomStart), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                SmallFloatingActionButton(onClick = { if (s.canUndo) shell.undo() }, containerColor = cs.surfaceContainerHigh,
                                    contentColor = if (s.canUndo) cs.onSurface else cs.onSurface.copy(alpha = 0.38f)) { Icon(Icons.AutoMirrored.Outlined.Undo, s.undoLabel) }
                                SmallFloatingActionButton(onClick = { if (s.canRedo) shell.redo() }, containerColor = cs.surfaceContainerHigh,
                                    contentColor = if (s.canRedo) cs.onSurface else cs.onSurface.copy(alpha = 0.38f)) { Icon(Icons.AutoMirrored.Outlined.Redo, s.redoLabel) }
                            }
                            // the page number (#page-pill), bottom centre
                            if (s.pill.isNotEmpty() && s.selBar.isEmpty() && !narrow) Surface(Modifier.align(Alignment.Center), shape = RoundedCornerShape(50), color = cs.inverseSurface.copy(alpha = 0.8f)) {
                                Text(s.pill, color = cs.inverseOnSurface, style = MaterialTheme.typography.labelMedium, modifier = Modifier.padding(horizontal = 10.dp, vertical = 4.dp))
                            }
                            // zoom, bottom right
                            Surface(Modifier.align(Alignment.BottomEnd), shape = RoundedCornerShape(50), color = cs.surfaceContainerHigh, shadowElevation = 3.dp) {
                                Row(verticalAlignment = Alignment.CenterVertically) {
                                    val zb = if (narrow) Modifier.size(40.dp) else Modifier
                                    IconButton(onClick = { shell.zoomOut() }, zb) { Icon(Icons.Outlined.ZoomOut, s.zoomOut) }
                                    TextButton(onClick = { shell.fitWidth() }, contentPadding = PaddingValues(horizontal = 2.dp)) { Text(s.zoom, style = MaterialTheme.typography.labelLarge) }
                                    IconButton(onClick = { shell.zoomIn() }, zb) { Icon(Icons.Outlined.ZoomIn, s.zoomIn) }
                                }
                            }
                        }
                    }
                    // a page menu opened from inside the page (an item's ⋮, a thumbnail): where the page put it
                    shell.menu?.takeIf { !shell.menuFromDone }?.let { m ->
                        Box(Modifier.offset(m.x.dp, m.y.dp).size(1.dp)) { MirroredMenu(shell, m, true) }
                    }
                    shell.loadError?.let { e ->
                        Card(Modifier.align(Alignment.Center).padding(24.dp)) { Text(e, Modifier.padding(20.dp)) }
                    }
                }
            }
        }
        // the bottom bar: the four modes in the editor (#mode-bar), the Library's bar at home (#bottombar)
        if (editor) NavigationBar {
            for ((id, label) in s.modes) {
                val on = s.mode == id
                NavigationBarItem(selected = on, onClick = { shell.setMode(id) }, icon = { Icon(modeIcon(id, on), null) },
                    label = { Text(label, maxLines = 1, overflow = TextOverflow.Ellipsis) })
            }
        } else if (s.view == "home") BottomAppBar(
            actions = {
                // the cover screen has room for the icon only
                if (LocalConfiguration.current.screenWidthDp < 360) FilledTonalIconButton(onClick = { shell.openLibrarySheet() }, modifier = Modifier.padding(start = 8.dp)) {
                    Icon(Icons.Outlined.Draw, s.libLabel)
                } else FilledTonalButton(onClick = { shell.openLibrarySheet() }, modifier = Modifier.padding(start = 8.dp)) {
                    Icon(Icons.Outlined.Draw, null, Modifier.size(18.dp)); Spacer(Modifier.width(8.dp))
                    Text(s.libLabel, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
                if (s.verifyShown) IconButton(onClick = { shell.verify() }) { Icon(Icons.Outlined.Verified, s.verifyLabel) }
            },
            floatingActionButton = {
                ExtendedFloatingActionButton(onClick = onOpen, icon = { Icon(Icons.Outlined.FileOpen, null) }, text = { Text(s.openLabel) },
                    elevation = FloatingActionButtonDefaults.bottomAppBarFabElevation())
            },
        )
    }

    // a page dialog as a sheet
    shell.dialog?.let { d -> key(d.id) { DialogSheet(shell, d) } }
    // a folder from the page (저장 위치 바꾸기): the dev server's temp home has three
    shell.folderAsk?.let { id ->
        AlertDialog(onDismissRequest = { shell.folderAsk = null; shell.answer(id, "null") },
            title = { Text("저장할 폴더") },
            text = {
                Column {
                    Text("스파이크는 Mac의 dev server 임시 홈에 저장합니다.", style = MaterialTheme.typography.bodySmall, color = cs.onSurfaceVariant)
                    for (f in listOf("~/Downloads", "~/Documents", "~/Desktop")) ListItem(headlineContent = { Text(f) }, leadingContent = { Icon(Icons.Outlined.Folder, null) },
                        modifier = Modifier.padding(top = 4.dp).then(Modifier), colors = ListItemDefaults.colors(containerColor = cs.surfaceContainerHigh),
                        tonalElevation = 0.dp, shadowElevation = 0.dp,
                        trailingContent = { TextButton(onClick = { shell.folderAsk = null; shell.answer(id, "{\"folder\":${Shell.q(f)}}") }) { Text("선택") } })
                }
            },
            confirmButton = {}, dismissButton = { TextButton(onClick = { shell.folderAsk = null; shell.answer(id, "null") }) { Text("취소") } })
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun TopBar(shell: Shell, s: PageState, onOpen: () -> Unit, modifier: Modifier) {
    val cs = MaterialTheme.colorScheme
    val editor = s.view == "editor"
    TopAppBar(
        modifier = modifier,
        colors = TopAppBarDefaults.topAppBarColors(containerColor = cs.surfaceContainer.copy(alpha = 0.94f)),
        navigationIcon = {
            if (editor) IconButton(onClick = { shell.goHome() }) { Icon(Icons.AutoMirrored.Outlined.ArrowBack, s.backLabel) }
        },
        title = {
            Column {
                Text(if (editor) s.title else "Sealworks", // the page heads its Library itself (보관함)
                     maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleMedium)
                if (editor && s.subtitle.isNotEmpty()) Text(s.subtitle, maxLines = 1, overflow = TextOverflow.Ellipsis,
                    style = MaterialTheme.typography.bodySmall, color = cs.onSurfaceVariant)
            }
        },
        actions = {
            if (editor) {
                IconButton(onClick = onOpen) { Icon(Icons.Outlined.FileOpen, s.openLabel) }
                Box {
                    Button(onClick = { shell.showDoneMenu() }, enabled = !s.doneDisabled, modifier = Modifier.padding(end = 8.dp)) { Text(s.doneLabel) }
                    // 완료's menu (the page's own, mirrored) drops from this button
                    val m = shell.menu
                    if (m != null && shell.menuFromDone) MirroredMenu(shell, m, true, DpOffset(0.dp, 4.dp))
                }
            } else {
                Box {
                    IconButton(onClick = { shell.showMoreMenu() }) { Icon(Icons.Outlined.MoreVert, s.moreLabel) }
                    val m = shell.menu
                    if (m != null && shell.menuFromDone) MirroredMenu(shell, m, true)
                }
            }
        },
    )
}

@Composable
private fun SelBar(shell: Shell, s: PageState, narrow: Boolean) {
    val cs = MaterialTheme.colorScheme
    Surface(shape = RoundedCornerShape(28.dp), color = cs.surfaceContainerHighest, shadowElevation = 6.dp) {
        Row(Modifier.padding(horizontal = 6.dp, vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            val tight = s.selBar.size >= 4
            for (b in s.selBar) {
                val color = if (b.danger) cs.error else cs.onSurface
                // narrow: every action as a 40dp icon (five fit in 260dp)
                if (narrow) IconButton(onClick = { shell.press("#${b.id}") }, Modifier.size(40.dp)) { Icon(selIcon(b.id), b.label, tint = color) }
                else if (tight && b.id != "sb-adjust" && b.id != "sb-gan") IconButton(onClick = { shell.press("#${b.id}") }) { Icon(selIcon(b.id), b.label, tint = color) }
                else TextButton(onClick = { shell.press("#${b.id}") }, colors = ButtonDefaults.textButtonColors(contentColor = color)) {
                    Icon(selIcon(b.id), null, Modifier.size(18.dp)); Spacer(Modifier.width(6.dp)); Text(b.label, maxLines = 1)
                }
            }
        }
    }
}
