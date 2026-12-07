package com.falconoon.sealworks.frame

import android.app.Activity
import android.os.Build
import android.view.ViewGroup
import android.webkit.WebView
import android.widget.FrameLayout
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.windowInsetsTopHeight
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.runtime.SideEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.view.WindowCompat
import kotlin.math.roundToInt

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
@OptIn(ExperimentalComposeUiApi::class)
@Composable
fun FrameScreen(state: FrameState, barsAway: Boolean, webView: WebView, frame: Frame) {
    val cs = MaterialTheme.colorScheme
    val density = LocalDensity.current
    val conf = LocalConfiguration.current
    val wide = conf.screenWidthDp >= 600
    val editor = state.view == "editor"
    val rail = state.modeBarShown && wide
    val bottomBar = (state.modeBarShown && !wide) || state.view == "home"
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
    LaunchedEffect(state.chromeShown, statusDp, navDp, bottomBar, topShown) {
        val (top, bottom, bar) = coveredInsets(state.chromeShown, topShown, bottomBar, statusDp, navDp)
        frame.setInsets(top, bottom, bar)
    }

    // a navigation bar or cutout at the side (landscape) stays clear of the page: the frame's surface shows there.
    // The keyboard pushes everything up (the window is edge to edge, so adjustResize no longer does)
    Row(Modifier.fillMaxSize().background(cs.surfaceContainer).semantics { testTagsAsResourceId = true }
        .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal)).imePadding()) {
        if (rail) ModeRail(state) { frame.setMode(it) }
        Column(Modifier.weight(1f).fillMaxHeight()) {
            Box(Modifier.weight(1f).fillMaxWidth()) {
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
                        TopBar(state, frame)
                    }
                }
            }
            if (state.modeBarShown && !wide) ModeBar(state) { frame.setMode(it) }
            else if (state.view == "home") LibraryBar(state, frame, narrow = conf.screenWidthDp < 360)
        }
    }
}

internal const val TOP_BAR_DP = 56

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
