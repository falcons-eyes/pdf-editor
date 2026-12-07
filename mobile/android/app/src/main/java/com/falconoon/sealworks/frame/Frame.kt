package com.falconoon.sealworks.frame

import org.json.JSONException
import org.json.JSONObject

/**
 * The native frame's side of the shared mirror (web/native-frame/README.md): it keeps the page's
 * latest state and turns native taps into presses of the page's own controls, so the page's logic,
 * undo and validation still run. [run] evaluates JavaScript in the page (on the WebView's thread).
 */
class Frame(
    private val run: (String) -> Unit,
    private val log: (String) -> Unit = { android.util.Log.i("SealworksFrame", it) },
    private val now: () -> Long = { System.nanoTime() / 1_000_000 },
) {
    var state: FrameState = FrameState()
        private set
    var onChange: (() -> Unit)? = null

    /** reading down: the bars slide away until the reader scrolls up, nears the top, or the view changes */
    var barsAway: Boolean = false
        private set

    // the native-chrome class and the insets last set on the page; null when the page may have lost them (a fresh document)
    private var chromeOn: Boolean? = null
    private var insets: Triple<Int, Int, Int>? = null
    // after a window change the page relays out, and its scroll position jumps: that isn't reading down
    private var scrollIgnoredUntil = Long.MIN_VALUE

    /** a message the page posted through SealworksFrame.post (window.__nativePost) */
    fun receive(name: String, value: String) {
        when (name) {
            "state" -> {
                val s = FrameState.parse(value) ?: return
                if (s.view != state.view || s.sideOpen) barsAway = false
                state = s
                syncChrome()
                onChange?.invoke()
            }
            "scroll" -> {
                val o = try { JSONObject(value) } catch (e: JSONException) { return }
                val y = o.optDouble("y", Double.NaN)
                val dy = o.optDouble("dy", Double.NaN)
                if (y.isNaN() || dy.isNaN() || now() < scrollIgnoredUntil) return
                val away = when {
                    y >= TUCK_FROM && dy > 0 -> true
                    y < TUCK_FROM || dy < 0 -> false
                    else -> barsAway
                }
                if (away == barsAway) return
                barsAway = away
                onChange?.invoke()
            }
            // a fresh document: the class again from the next state, the insets again now
            "frame" -> if (value == "ready") { chromeOn = null; insets?.let { sendInsets(it) } }
            "log" -> log(value)
            else -> {} // panel, menus, …: drawn natively in later phases
        }
    }

    /** the window changed (turned, folded, resized): the page relays out, which reads as a scroll, so the bars come back */
    fun showBars() {
        scrollIgnoredUntil = now() + RELAYOUT_MS
        if (!barsAway) return
        barsAway = false
        onChange?.invoke()
    }

    /** the page's mode button for [id]: false (and nothing run) outside the editor or for an unknown mode */
    fun setMode(id: String): Boolean {
        if (state.view != "editor" || state.modes.none { it.id == id }) return false
        run("$NO_DIALOG document.querySelector(${JSONObject.quote("#mode-bar [data-mode-btn=\"$id\"]")})?.click(); void 0")
        return true
    }

    /** clicks the page's own control [id]; only the ones the native bars stand in for */
    fun press(id: String): Boolean {
        if (id !in PRESSABLE) return false
        run("$NO_DIALOG document.getElementById(${JSONObject.quote(id)})?.click(); void 0")
        return true
    }

    /** the top bar's back, like the system Back: an open web dialog closes first, then the editor goes to the Library */
    fun goHome(): Boolean {
        if (state.view != "editor") return false
        run("(function(){var d=[...document.querySelectorAll(\"dialog[open]\")].pop();if(d){if(d.dispatchEvent(new Event(\"cancel\",{cancelable:true})))d.close();return}window.__pdfe?.showHome()})(); void 0")
        return true
    }

    /** what the native bars cover, in CSS px (= dp): the page pads its content and layers by these (android-frame.js) */
    fun setInsets(top: Int, bottom: Int, bar: Int) {
        val now = Triple(top, bottom, bar)
        if (now == insets) return
        insets = now
        sendInsets(now)
    }

    private fun sendInsets(i: Triple<Int, Int, Int>) {
        val (top, bottom, bar) = i
        run("(function(s){s.setProperty('--native-top','${top}px');s.setProperty('--native-bottom','${bottom}px');s.setProperty('--native-bar','${bar}px')})(document.documentElement.style); void 0")
    }

    // while native draws the bars, the page hides its own and pads by the native ones (android-frame.js: html.native-chrome)
    private fun syncChrome() {
        val on = state.chromeShown
        if (on == chromeOn) return
        chromeOn = on
        run("document.documentElement.classList.toggle(\"native-chrome\", $on); void 0")
    }

    companion object {
        /** the page controls the native bars press */
        val PRESSABLE = setOf("btn-done", "btn-more", "btn-open", "bb-lib", "bb-verify", "bb-open")
        // the page's dialogs are modal: what the native bars press waits until none is open
        private const val NO_DIALOG = "if(!document.querySelector(\"dialog[open]\"))"
        private const val TUCK_FROM = 48.0
        private const val RELAYOUT_MS = 1000L
    }
}
