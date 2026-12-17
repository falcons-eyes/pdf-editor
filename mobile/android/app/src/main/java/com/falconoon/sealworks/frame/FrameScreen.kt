package com.falconoon.sealworks.frame

import android.app.Activity
import android.os.Build
import android.view.ViewGroup
import android.webkit.WebView
import android.widget.FrameLayout
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.EnterExitState
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.windowInsetsTopHeight
import androidx.compose.material3.BottomSheetScaffold
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SheetValue
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.material3.rememberBottomSheetScaffoldState
import androidx.compose.material3.rememberStandardBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.view.WindowCompat
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.launch

/** Material 3 with the system's colours (Material You on Android 12+), light or dark with the system. */
@Composable
fun FrameTheme(content: @Composable () -> Unit) {
    val dark = isSystemInDarkTheme()
    val ctx = LocalContext.current
    val scheme = when {
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.S -> if (dark) dynamicDarkColorScheme(ctx) else dynamicLightColorScheme(ctx)
        dark -> darkColorScheme()
        else -> lightColorScheme()
    }
    // the status and navigation bars are transparent (MainActivity.hostFrame): their icons follow the theme
    val view = LocalView.current
    SideEffect {
        (view.context as? Activity)?.window?.let { w ->
            WindowCompat.getInsetsController(w, view).apply { isAppearanceLightStatusBars = !dark; isAppearanceLightNavigationBars = !dark }
        }
    }
    MaterialTheme(colorScheme = scheme, content = content)
}

/**
 * The page (Capacitor's WebView) with the native bars around it, edge to edge. The WebView runs from the top of the
 * screen to the bottom bar; the top bar floats over it and tucks away while reading down. Under it the editor's
 * modes (a bar, or a rail at the side of a wide window) or the Library's bar, painting behind the navigation bar.
 * The page pads its content and its own layers by what the bars cover (Frame.setInsets → android-frame.js).
 */
@OptIn(ExperimentalComposeUiApi::class, ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
@Composable
fun FrameScreen(state: FrameState, barsAway: Boolean, panel: FramePanel, webLayer: Boolean, overlays: FrameOverlays, webView: WebView, frame: Frame) {
    val cs = MaterialTheme.colorScheme
    val density = LocalDensity.current
    val conf = LocalConfiguration.current
    val wide = conf.screenWidthDp >= 600
    val editor = state.view == "editor"
    val rail = state.modeBarShown && wide
    // the keyboard (3b) takes the bottom bar's place and what floats: they go and come back with no transition, since
    // the keyboard covers that spot anyway; the rail stays. The page pads nothing for the bar meanwhile (the keyboard
    // is under it), so the insets don't change and the page resizes only for the keyboard
    val imeUp = WindowInsets.isImeVisible
    val barWanted = (state.modeBarShown && !wide) || state.libBarShown
    val bottomBar = barWanted && !imeUp
    val topShown = state.chromeShown && !barsAway
    LaunchedEffect(conf.screenWidthDp, conf.screenHeightDp, conf.densityDpi) { frame.showBars() }
    // after a density change (display size) the WebView keeps its old viewport while its size in pixels stays the same,
    // as it does with no native bars around it (the page's wide layout): a one-pixel resize makes it lay the page out
    val lastDensity = remember { intArrayOf(conf.densityDpi) }
    LaunchedEffect(conf.densityDpi) {
        if (lastDensity[0] == conf.densityDpi) return@LaunchedEffect
        lastDensity[0] = conf.densityDpi
        webView.layout(webView.left, webView.top, webView.right, webView.bottom - 1)
        webView.requestLayout()
    }

    // what the bars cover, in dp (= CSS px): the top bar (status bar + 56dp), the status bar alone while it is away,
    // and the navigation bar where no bottom bar covers it
    val statusDp = with(density) { WindowInsets.statusBars.getTop(this).toDp().value.roundToInt() }
    val navDp = with(density) { WindowInsets.navigationBars.getBottom(this).toDp().value.roundToInt() }
    LaunchedEffect(state.chromeShown, statusDp, navDp, barWanted || imeUp, topShown) {
        val (top, bottom, bar) = coveredInsets(state.chromeShown, topShown, barWanted || imeUp, statusDp, navDp)
        frame.setInsets(top, bottom, bar)
    }

    // the native sheet follows the page's (panel.open): resting for a mode's panel, open for the selection and the
    // Library. It steps aside (hidden, the page's sheet still open) while a web dialog or menu is up, or while the page
    // draws its own chrome. Only a drag the reader makes closes the page's sheet
    val sheetShown = panel.open && state.chromeShown && !webLayer
    val resting = panel.side == "ed-side" && panel.mode == "lib"
    val floating = editor && state.chromeShown && !webLayer && !imeUp
    val floatingNow by rememberUpdatedState(floating)
    var floatDp by remember { mutableIntStateOf(0) }
    val byFrame = remember { booleanArrayOf(false) }
    val pageOpen by rememberUpdatedState(panel.open)
    val sheetState = rememberStandardBottomSheetState(
        initialValue = SheetValue.Hidden, skipHiddenState = false,
        confirmValueChange = { v -> if (v == SheetValue.Hidden && !byFrame[0] && pageOpen) frame.closeSheet(); true },
    )
    val scaffold = rememberBottomSheetScaffoldState(bottomSheetState = sheetState)
    val scope = rememberCoroutineScope()
    var sheetPx by remember { mutableIntStateOf(0) }
    // a field in the sheet lets go of the keyboard when the sheet steps aside (a web dialog or menu, the page's own
    // chrome): letting go commits what was typed
    val focusManager = LocalFocusManager.current
    LaunchedEffect(sheetShown) { if (!sheetShown) focusManager.clearFocus() }
    // and when the keyboard goes (Back): the field would keep the focus, its value unsent, while the bars come back
    // and 완료 or undo act on the page's old value
    val imeWasUp = remember { booleanArrayOf(false) }
    LaunchedEffect(imeUp) { if (imeWasUp[0] && !imeUp) focusManager.clearFocus(); imeWasUp[0] = imeUp }
    LaunchedEffect(sheetShown, resting) {
        byFrame[0] = true
        try {
            when {
                !sheetShown -> sheetState.hide()
                resting -> sheetState.partialExpand()
                else -> sheetState.expand()
            }
        } finally { byFrame[0] = false }
    }

    // a navigation bar or cutout at the side (landscape) stays clear of the page: the frame's surface shows there.
    // The keyboard pushes everything up (the window is edge to edge, so adjustResize no longer does)
    Row(Modifier.fillMaxSize().background(cs.surfaceContainer).semantics { testTagsAsResourceId = true }
        .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal)).imePadding()) {
        if (rail) ModeRail(state) { frame.setMode(it) }
        Column(Modifier.weight(1f).fillMaxHeight()) {
            BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
                // the space above the bottom bar (Design 6): the sheet rests at two fifths of it, between 240 and
                // 360dp, or at half (at most 260dp) when it is under 480dp tall; it opens up to 88%
                val areaH = maxHeight
                val areaW = maxWidth
                val peek = if (areaH < 480.dp) minOf(260.dp, areaH * 0.5f) else (areaH * 0.4f).coerceIn(240.dp, 360.dp)
                BottomSheetScaffold(
                    scaffoldState = scaffold,
                    sheetPeekHeight = peek,
                    sheetContainerColor = cs.surfaceContainerLow,
                    sheetShadowElevation = 8.dp,
                    sheetDragHandle = null,
                    containerColor = cs.surfaceContainer,
                    sheetContent = {
                        FrameSheet(panel, state.closeLabel, frame, minHeight = peek, maxHeight = areaH * 0.88f,
                            modes = state.modes,
                            // the handle (3b): a tap, or TalkBack's actions, open the sheet all the way and back to rest
                            // a panel no taller than its rest has nothing to open
                            handle = {
                                SheetHandle(expanded = sheetState.currentValue == SheetValue.Expanded, canShrink = resting,
                                    expandLabel = state.expandLabel, shrinkLabel = state.shrinkLabel, closeLabel = state.closeLabel,
                                    onExpand = { scope.launch { sheetState.expand() } }, onShrink = { scope.launch { sheetState.partialExpand() } },
                                    onClose = { frame.closeSheet() }, canExpand = sheetPx > with(density) { peek.roundToPx() } + 2,
                                    modifier = Modifier.fillMaxWidth())
                            },
                            onHeight = { sheetPx = it },
                            // with no bottom bar under it (a rail), the sheet's end clears the navigation bar
                            modifier = if (bottomBar) Modifier else Modifier.windowInsetsPadding(WindowInsets.navigationBars.only(WindowInsetsSides.Bottom)))
                    },
                ) { _ ->
                    Box(Modifier.fillMaxSize()) {
                        // a MATCH_PARENT holder: a wrap-content WebView lays the page out with 100vh = 0
                        AndroidView(
                            factory = { ctx ->
                                (webView.parent as? ViewGroup)?.removeView(webView)
                                FrameLayout(ctx).apply { addView(webView, FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT)) }
                            },
                            modifier = Modifier.fillMaxSize(),
                        )
                        if (state.chromeShown) {
                            // the status bar keeps a scrim while the top bar is away
                            Box(Modifier.align(Alignment.TopCenter).fillMaxWidth().windowInsetsTopHeight(WindowInsets.statusBars)
                                .background(cs.surfaceContainer.copy(alpha = 0.94f)))
                            androidx.compose.animation.AnimatedVisibility(topShown, Modifier.align(Alignment.TopCenter),
                                enter = slideInVertically { -it } + fadeIn(), exit = slideOutVertically { -it } + fadeOut()) {
                                TopBar(state, frame, overlays.menu)
                            }
                        }
                        // the selection bar and undo/redo, zoom and the page number float above the sheet (lifted by
                        // what of it shows, at most 60% of the space); nothing floats over a web dialog or menu
                        val off = runCatching { sheetState.requireOffset() }.getOrNull()
                        val lift = if (off == null) 0.dp else (areaH - with(density) { off.toDp() }).coerceAtLeast(0.dp)
                        val shownLift = lift.coerceAtMost(areaH * 0.6f)
                        // they slide and fade in and out (a web dialog or menu takes them away for a while)
                        if (!imeUp) androidx.compose.animation.AnimatedVisibility(floating, Modifier.align(Alignment.BottomCenter),
                            enter = fadeIn(FrameMotion.effects()) + slideInVertically(FrameMotion.spatial()) { it / 3 },
                            exit = fadeOut(FrameMotion.fastEffects()) + slideOutVertically(FrameMotion.fastSpatial()) { it / 3 }) {
                            LeaveGuard(transition.targetState != EnterExitState.Visible) {
                                FloatingControls(state, barsShown = !barsAway, lift = shownLift,
                                    roomy = areaH - lift > 220.dp, narrow = conf.screenWidthDp < 360, frame = frame,
                                    // what floats over the sheet (its height less the lift): the page's toasts clear it
                                    modifier = Modifier
                                        .onSizeChanged { floatDp = (with(density) { it.height.toDp() } - shownLift).value.roundToInt().coerceAtLeast(0) }
                                        .then(if (bottomBar) Modifier else Modifier.windowInsetsPadding(WindowInsets.navigationBars.only(WindowInsetsSides.Bottom))))
                            }
                        }
                        // the page's menus, dialogs and toasts are native (2c); a dialog sheet draws its own on top
                        if (overlays.dialog == null) {
                            // the page's toasts, above whatever floats (or the sheet), in every view but sign here mode,
                            // whose screen is the page's alone (as on iOS)
                            if (!state.kiosk) FrameToasts(overlays.toasts, frame, Modifier.align(Alignment.BottomCenter).padding(start = 12.dp, end = 12.dp,
                                bottom = shownLift + if (floating) floatDp.dp + 8.dp else 12.dp)
                                .then(if (bottomBar || floating) Modifier else Modifier.windowInsetsPadding(WindowInsets.navigationBars.only(WindowInsetsSides.Bottom))))
                            // a menu the page opened where it is (an item's ⋮, a card): where the page put it, in its CSS
                            // px (= dp) from the WebView's origin. 완료's and ⋮'s drop from the native button (TopBar)
                            val m = overlays.menu
                            val inBar = m?.anchor != null && topShown &&
                                (m.anchor == "btn-done" && editor && !state.doneHidden || m.anchor == "btn-more" && state.view == "home")
                            if (m != null && !inBar) Box(Modifier.offset(m.x.coerceIn(0.0, areaW.value.toDouble()).dp,
                                m.y.coerceIn(0.0, areaH.value.toDouble()).dp).size(1.dp)) { FrameMenuPopup(m, frame) }
                        }
                    }
                }
                // what floats above the sheet, once it settles (none while nothing floats)
                LaunchedEffect(Unit) {
                    snapshotFlow { if (floatingNow) floatDp else 0 }
                        .distinctUntilChanged().collectLatest { delay(SHEET_SETTLE_MS); frame.setFloatInset(it) }
                }
                // what the sheet covers over the page, once it settles: the page pads its pages and toasts by it
                LaunchedEffect(sheetState, areaH) {
                    snapshotFlow {
                        val off = runCatching { sheetState.requireOffset() }.getOrNull()
                        if (off == null || sheetState.currentValue == SheetValue.Hidden && sheetState.targetValue == SheetValue.Hidden) 0
                        else (areaH.value - with(density) { off.toDp() }.value).roundToInt().coerceAtLeast(0)
                    }.distinctUntilChanged().collectLatest { delay(SHEET_SETTLE_MS); frame.setSheetInset(it) }
                }
            }
            // the mode bar and the Library bar fade through each other. Their heights differ (64 and 72dp) and the
            // WebView sits above them: no size animation, so the page resizes at most twice, not once per frame. Both
            // keep to the screen's bottom while the taller one leaves
            val bottomWhich = when { state.modeBarShown && !wide -> "mode"; state.libBarShown -> "lib"; else -> "" }
            if (!imeUp) AnimatedContent(bottomWhich, transitionSpec = { fadeIn(FrameMotion.effects()) togetherWith fadeOut(FrameMotion.fastEffects()) using null },
                contentAlignment = Alignment.BottomCenter, label = "bottom bar") { which ->
                LeaveGuard(transition.targetState != EnterExitState.Visible) {
                    when (which) {
                        "mode" -> ModeBar(state) { frame.setMode(it) }
                        "lib" -> LibraryBar(state, frame, narrow = conf.screenWidthDp < 360)
                    }
                }
            }
        }
    }
    // the page's top-most mirrored dialog, in every view: a sheet over all of it
    overlays.dialog?.let { DialogSheet(it, overlays, frame) }
}

internal const val TOP_BAR_DP = 56

// the sheet's height reaches the page once it stops moving, not on every frame of a drag
private const val SHEET_SETTLE_MS = 120L

/**
 * What the frame covers, in dp (top, bottom, bar): with the bars drawn, the top bar (status bar + 56dp), the navigation
 * bar where no bottom bar covers it, and the status bar alone while the top bar is away. With nothing drawn (the page's
 * own chrome) the system bars alone, so the page's bars still clear them in the edge-to-edge window.
 */
internal fun coveredInsets(chrome: Boolean, topShown: Boolean, bottomBar: Boolean, statusDp: Int, navDp: Int): Triple<Int, Int, Int> {
    if (!chrome) return Triple(statusDp, navDp, statusDp)
    val top = statusDp + TOP_BAR_DP
    return Triple(top, if (bottomBar) 0 else navDp, if (topShown) top else statusDp)
}
