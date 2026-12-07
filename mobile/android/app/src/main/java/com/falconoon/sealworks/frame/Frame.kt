package com.falconoon.sealworks.frame

import org.json.JSONObject

/**
 * The native frame's side of the shared mirror (web/native-frame/README.md): it keeps the page's
 * latest state and turns native taps into presses of the page's own controls, so the page's logic,
 * undo and validation still run. [run] evaluates JavaScript in the page (on the WebView's thread).
 */
class Frame(
    private val run: (String) -> Unit,
    private val log: (String) -> Unit = { android.util.Log.i("SealworksFrame", it) },
) {
    var state: FrameState = FrameState()
        private set
    var onChange: (() -> Unit)? = null

    // the native-modebar class last set on the page; null when the page may have lost it (a fresh document)
    private var barOn: Boolean? = null

    /** a message the page posted through SealworksFrame.post (window.__nativePost) */
    fun receive(name: String, value: String) {
        when (name) {
            "state" -> {
                val s = FrameState.parse(value) ?: return
                state = s
                syncBar()
                onChange?.invoke()
            }
            "frame" -> if (value == "ready") barOn = null
            "log" -> log(value)
            else -> {} // panel, scroll, …: drawn natively from phase 2 on
        }
    }

    /** the page's phone mode bar button for [id]: false (and nothing run) outside the editor or for an unknown mode */
    fun setMode(id: String): Boolean {
        if (state.view != "editor" || state.modes.none { it.id == id }) return false
        run("document.querySelector(${JSONObject.quote("#mode-bar [data-mode-btn=\"$id\"]")})?.click(); void 0")
        return true
    }

    // while the native bar shows, the page's bottom safe area belongs to it (android-frame.js: html.native-modebar)
    private fun syncBar() {
        val on = state.modeBarShown
        if (on == barOn) return
        barOn = on
        run("document.documentElement.classList.toggle(\"native-modebar\", $on); void 0")
    }
}
