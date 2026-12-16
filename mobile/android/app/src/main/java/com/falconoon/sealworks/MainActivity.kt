package com.falconoon.sealworks

import android.content.res.Configuration
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import android.view.ViewGroup
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import androidx.compose.runtime.mutableStateOf
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.ui.platform.ComposeView
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import com.falconoon.sealworks.frame.Frame
import com.falconoon.sealworks.frame.FrameOverlays
import com.falconoon.sealworks.frame.FramePanel
import com.falconoon.sealworks.frame.FrameScreen
import com.falconoon.sealworks.frame.FrameState
import com.falconoon.sealworks.frame.FrameTheme
import com.falconoon.sealworks.plugins.SealworksFramePlugin
import com.falconoon.sealworks.plugins.SealKeys
import com.falconoon.sealworks.plugins.SealworksFilesPlugin
import com.falconoon.sealworks.plugins.SealworksOcrPlugin
import com.falconoon.sealworks.plugins.SealworksScanPlugin
import com.falconoon.sealworks.plugins.SealworksSealPlugin
import com.falconoon.sealworks.plugins.SealworksSystemPlugin
import androidx.core.splashscreen.SplashScreen.Companion.installSplashScreen
import com.getcapacitor.BridgeActivity
import com.getcapacitor.BridgeWebViewClient
import kotlin.math.roundToInt

class MainActivity : BridgeActivity() {
    /** the native frame around the page (BuildConfig.NATIVE_FRAME, on unless built with -PsealworksFrame=false); null while the page draws its own chrome */
    var frame: Frame? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        // splash until the page has loaded (at most 3 s)
        val started = SystemClock.uptimeMillis()
        installSplashScreen().setKeepOnScreenCondition {
            (bridge?.webView?.progress ?: 0) < 100 && SystemClock.uptimeMillis() - started < 3000
        }
        registerPlugin(SealworksFilesPlugin::class.java)
        registerPlugin(SealworksSealPlugin::class.java)
        registerPlugin(SealworksSystemPlugin::class.java)
        registerPlugin(SealworksOcrPlugin::class.java)
        registerPlugin(SealworksScanPlugin::class.java)
        if (BuildConfig.NATIVE_FRAME) registerPlugin(SealworksFramePlugin::class.java)
        // recreated (the activity or its process was dropped in the background): the intent it was created with was
        // handled then, so a PDF sent to the app doesn't open again; a new one comes through onNewIntent. With the
        // frame, always: it brings back what was open. Without it (release builds), handling the intent again is how
        // the page gets a sent document back, unless a file panel was up: its answer, arriving now, is what the user did
        if (savedInstanceState != null && (BuildConfig.NATIVE_FRAME || SealworksFilesPlugin.panelWasUp(savedInstanceState)))
            intent?.putExtra(SealworksFilesPlugin.HANDLED, true)
        super.onCreate(savedInstanceState)
        // remote debugging (chrome://inspect, the CDP test) only in debug builds
        WebView.setWebContentsDebuggingEnabled(BuildConfig.DEBUG)
        // the seal worker's synchronous requests to the native key store (SealKeys) are answered here,
        // in-process, before Capacitor's local server
        bridge?.let { b ->
            b.setWebViewClient(object : BridgeWebViewClient(b) {
                override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? =
                    if (SealKeys.handles(request.url)) SealKeys.handle(applicationContext, request) else super.shouldInterceptRequest(view, request)
            })
        }
        // the page reads documents only through SealworksFiles, never by file:// or content:// URLs
        bridge?.webView?.settings?.apply {
            allowFileAccess = false
            allowContentAccess = false
            setGeolocationEnabled(false)
            javaScriptCanOpenWindowsAutomatically = false
        }
        if (BuildConfig.NATIVE_FRAME) hostFrame()
        // recreated after Android dropped the app with a document open: the page starts at the Library, the frame opens
        // the document again in its mode (only those two come back, not the scroll, zoom or a dialog)
        val doc = savedInstanceState?.getString(SAVED_DOC)
        if (doc != null && !fileComing) frame?.restoreOnHome(doc, savedInstanceState.getString(SAVED_MODE) ?: "sign")
    }

    // a file sent to the app, or picked in a panel answered after the process died, is opening: it wins over a restore
    private var fileComing = false

    /** SealworksFiles, as it opens a file the page didn't ask for (a sent PDF, a late pick); on the main thread. */
    internal fun fileOnItsWay() {
        fileComing = true
        frame?.dropRestore()
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        val s = frame?.state ?: return
        if (s.view == "editor" && s.doc != null) {
            outState.putString(SAVED_DOC, s.doc)
            outState.putString(SAVED_MODE, s.mode)
        }
    }

    /**
     * A font size change is handled in place (configChanges has fontScale): recreating the activity reloaded the page and
     * closed the open document. The WebView takes the text size only when it is made, so it gets the new one here.
     */
    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        bridge?.webView?.settings?.textZoom = textZoomFor(newConfig.fontScale)
    }

    /**
     * The native frame (docs/superpowers/specs/2026-12-07-android-native-frame-design.md): Capacitor's WebView moves
     * out of its layout into Compose, which draws the bars the page hides. Runs before the page's first script, so
     * SealworksSystem.info already reports nativeFrame to the shim. The frame owns the system bars (Design 5): the
     * window is edge to edge with transparent bars, and Capacitor's SystemBars no longer pads the window or the page.
     */
    private fun hostFrame() {
        val wv = bridge?.webView ?: return
        val f = Frame(run = { js -> wv.post { wv.evaluateJavascript(js, null) } })
        val ui = mutableStateOf(FrameState())
        val away = mutableStateOf(false)
        val panel = mutableStateOf(FramePanel())
        val layer = mutableStateOf(false)
        val overlays = mutableStateOf(FrameOverlays())
        f.onChange = { ui.value = f.state; away.value = f.barsAway; panel.value = f.panel; layer.value = f.webLayer; overlays.value = f.overlays }
        frame = f
        // edge to edge, no contrast scrim under the navigation bar: the frame's bars paint behind both system bars
        WindowCompat.setDecorFitsSystemWindows(window, false)
        @Suppress("DEPRECATION") window.statusBarColor = Color.TRANSPARENT
        @Suppress("DEPRECATION") window.navigationBarColor = Color.TRANSPARENT
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            window.isNavigationBarContrastEnforced = false
            window.isStatusBarContrastEnforced = false
        }
        // SystemBars (installed in super.onCreate) pads the window or hands the page its insets: the frame does both now
        ViewCompat.setOnApplyWindowInsetsListener(window.decorView, null)
        window.decorView.setPadding(0, 0, 0, 0)
        (wv.parent as? ViewGroup)?.removeView(wv)
        // the activity's context (not the application's): the WebView takes the page's dark mode from it
        setContentView(ComposeView(this).apply {
            // the WebView still gets the window insets (the page's safe areas outside the frame's views, like loading)
            consumeWindowInsets = false
            setContent { FrameTheme { FrameScreen(ui.value, away.value, panel.value, layer.value, overlays.value, wv, f) } }
        })
        ViewCompat.requestApplyInsets(window.decorView)
    }
}

private const val SAVED_DOC = "sealworks.frame.doc"
private const val SAVED_MODE = "sealworks.frame.mode"

/** The WebView's text zoom for the system's font scale, as it sets it itself when it is made (13px text at 2.0 is 26px). */
internal fun textZoomFor(fontScale: Float): Int = (fontScale * 100).roundToInt()
