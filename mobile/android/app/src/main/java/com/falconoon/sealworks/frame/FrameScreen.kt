package com.falconoon.sealworks.frame

import android.os.Build
import android.view.ViewGroup
import android.webkit.WebView
import android.widget.FrameLayout
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.viewinterop.AndroidView
import com.falconoon.sealworks.R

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
    MaterialTheme(colorScheme = scheme, content = content)
}

/**
 * The page (Capacitor's WebView) with the native bars around it. Phase 1: the editor's mode bar under the page, in
 * the phone layout, in place of the page's own #mode-bar; the page keeps everything else.
 */
@Composable
fun FrameScreen(state: FrameState, webView: WebView, onMode: (String) -> Unit) {
    Column(Modifier.fillMaxSize()) {
        // a MATCH_PARENT holder: a wrap-content WebView lays the page out with 100vh = 0
        AndroidView(
            factory = { ctx ->
                (webView.parent as? ViewGroup)?.removeView(webView)
                FrameLayout(ctx).apply { addView(webView, FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT)) }
            },
            modifier = Modifier.weight(1f).fillMaxWidth(),
        )
        if (state.modeBarShown) ModeBar(state, onMode)
    }
}

private fun modeIcon(id: String): Int = when (id) {
    "cover" -> R.drawable.ic_mode_cover
    "pages" -> R.drawable.ic_mode_pages
    "check" -> R.drawable.ic_mode_check
    else -> R.drawable.ic_mode_sign
}

@OptIn(ExperimentalComposeUiApi::class)
@Composable
private fun ModeBar(state: FrameState, onMode: (String) -> Unit) {
    // the bar pads itself for the navigation bar (NavigationBar's own window insets)
    NavigationBar(Modifier.semantics { testTagsAsResourceId = true; contentDescription = state.modeLabel }.testTag("frame-modebar")) {
        for (m in state.modes) {
            NavigationBarItem(
                selected = state.mode == m.id,
                onClick = { onMode(m.id) },
                icon = { Icon(painterResource(modeIcon(m.id)), contentDescription = null) },
                label = { Text(m.label, maxLines = 1, overflow = TextOverflow.Ellipsis) },
            )
        }
    }
}
