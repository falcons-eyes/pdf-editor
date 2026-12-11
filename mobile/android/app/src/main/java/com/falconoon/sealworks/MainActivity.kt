package com.falconoon.sealworks

import android.os.Bundle
import android.os.SystemClock
import android.view.ViewGroup
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.platform.ComposeView
import com.falconoon.sealworks.frame.Frame
import com.falconoon.sealworks.frame.FrameScreen
import com.falconoon.sealworks.frame.FrameState
import com.falconoon.sealworks.frame.FrameTheme
import com.falconoon.sealworks.plugins.SealworksFramePlugin
import com.falconoon.sealworks.plugins.SealKeys
import com.falconoon.sealworks.plugins.SealworksFilesPlugin
import com.falconoon.sealworks.plugins.SealworksOcrPlugin
import com.falconoon.sealworks.plugins.SealworksSealPlugin
import com.falconoon.sealworks.plugins.SealworksSystemPlugin
import androidx.core.splashscreen.SplashScreen.Companion.installSplashScreen
import com.getcapacitor.BridgeActivity
import com.getcapacitor.BridgeWebViewClient

class MainActivity : BridgeActivity() {
    /** the native frame around the page (debug builds, BuildConfig.NATIVE_FRAME); null while the page draws its own chrome */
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
        if (BuildConfig.NATIVE_FRAME) registerPlugin(SealworksFramePlugin::class.java)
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
    }

    /**
     * The native frame (docs/superpowers/specs/2026-12-07-android-native-frame-design.md): Capacitor's WebView moves
     * out of its layout into Compose, which draws the bars the page hides. Runs before the page's first script, so
     * SealworksSystem.info already reports nativeFrame to the shim.
     */
    private fun hostFrame() {
        val wv = bridge?.webView ?: return
        val f = Frame(run = { js -> wv.post { wv.evaluateJavascript(js, null) } })
        val ui = mutableStateOf(FrameState())
        f.onChange = { ui.value = f.state }
        frame = f
        (wv.parent as? ViewGroup)?.removeView(wv)
        // the activity's context (not the application's): the WebView takes the page's dark mode from it
        setContentView(ComposeView(this).apply {
            // the WebView still gets the window insets, so the page keeps padding itself for the status bar
            consumeWindowInsets = false
            setContent { FrameTheme { FrameScreen(ui.value, wv) { id -> f.setMode(id) } } }
        })
    }
}
