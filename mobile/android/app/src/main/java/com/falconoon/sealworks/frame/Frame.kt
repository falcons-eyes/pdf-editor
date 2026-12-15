package com.falconoon.sealworks.frame

import org.json.JSONException
import org.json.JSONObject
import kotlin.math.roundToInt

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

    /** the page's open sheet as panel.js mirrors it (drawn natively from 2b) */
    var panel: FramePanel = FramePanel()
        private set

    /** a page dialog is open: the native sheet and floating controls step aside (a menu is native, drawn above them) */
    var webLayer: Boolean = false
        private set

    /** the page's open menu, top-most mirrored dialog and toasts (overlays.js), drawn natively from 2c */
    var overlays: FrameOverlays = FrameOverlays()
        private set
    // when the native 완료 or ⋮ last pressed the page's: the menu it opens drops from that button
    private var menuFrom: Pair<String, Long>? = null

    // the native-chrome class and the insets last set on the page; null when the page may have lost them (a fresh document)
    private var chromeOn: Boolean? = null
    private var insets: Triple<Int, Int, Int>? = null
    private var sheetInset: Int? = null
    private var floatInset: Int? = null
    // after a window change the page relays out, and its scroll position jumps: that isn't reading down
    private var scrollIgnoredUntil = Long.MIN_VALUE

    // a document to bring back (3c): Android dropped the app with it open; the page starts at the Library
    private var restore: Pair<String, String>? = null

    /**
     * Opens [doc] in [mode] once the page first shows the Library. If the editor comes first (a PDF sent to the app
     * opened), the restore is dropped: what the user just asked for wins.
     */
    fun restoreOnHome(doc: String, mode: String) {
        restore = doc to mode
    }

    /**
     * A point of a stroke on the native signature pad, in the page canvas's CSS pixels (phase down, move or up): the
     * page's canvas gets it as a pointer event (overlays.js __shellPad), so it smooths, keeps and saves the strokes.
     */
    fun pad(ref: String, phase: String, x: Float, y: Float) {
        val r = { v: Float -> (v * 100).roundToInt() / 100f }
        run("window.__shellPad && window.__shellPad(${JSONObject.quote(ref)},${JSONObject.quote(phase)},${r(x)},${r(y)}); void 0")
    }

    /** 쪽 정리: a page card dropped on another, before or after it, as the page's own drag and drop (__shellPageDrop) */
    fun pageDrop(from: String, to: String, before: Boolean) {
        run("window.__shellPageDrop && window.__shellPageDrop(${JSONObject.quote(from)},${JSONObject.quote(to)},$before); void 0")
    }

    /** A file sent to the app (or picked in a panel answered late) is on its way: it wins, the document isn't restored. */
    fun dropRestore() {
        restore = null
    }

    private fun restoreIfDue() {
        val (doc, mode) = restore ?: return
        when (state.view) {
            "home" -> {
                restore = null
                log("restore $doc")
                run("window.__shellOpen && window.__shellOpen(${JSONObject.quote(doc)},${JSONObject.quote(mode)}); void 0")
            }
            "editor" -> restore = null
        }
    }

    /** a message the page posted through SealworksFrame.post (window.__nativePost) */
    fun receive(name: String, value: String) {
        when (name) {
            "state" -> {
                val s = FrameState.parse(value) ?: return
                if (s.view != state.view || s.sideOpen) barsAway = false
                state = s
                syncChrome()
                restoreIfDue()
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
            "panel" -> {
                val p = FramePanel.parse(value) ?: return
                if (p.open && !panel.open) barsAway = false
                panel = p
                onChange?.invoke()
            }
            "layer" -> {
                val o = try { JSONObject(value) } catch (e: JSONException) { return }
                val on = o.optBoolean("dialog")
                // the page's menu is gone (picked, Escape, a view change): the native one goes with it
                val menuGone = !o.optBoolean("menu") && overlays.menu != null
                if (on == webLayer && !menuGone) return
                webLayer = on
                if (menuGone) overlays = overlays.copy(menu = null)
                onChange?.invoke()
            }
            "menu" -> {
                val m = FrameMenu.parse(value) ?: return
                val from = menuFrom?.takeIf { now() - it.second <= MENU_FROM_MS }?.first
                menuFrom = null
                overlays = overlays.copy(menu = m.copy(anchor = from))
                onChange?.invoke()
            }
            "dialog" -> {
                val d = FrameDialog.parse(value)
                if (d == overlays.dialog) return
                overlays = overlays.copy(dialog = d)
                onChange?.invoke()
            }
            "toast" -> {
                val t = FrameToast.list(value) ?: return
                if (t == overlays.toasts) return
                overlays = overlays.copy(toasts = t)
                onChange?.invoke()
            }
            // a fresh document: the class again from the next state, the insets again now; nothing of the old one is up
            "frame" -> if (value == "ready") {
                chromeOn = null; insets?.let { sendInsets(it) }; sheetInset?.let { sendSheetInset(it) }; floatInset?.let { sendFloatInset(it) }
                if (overlays != FrameOverlays()) { overlays = FrameOverlays(); onChange?.invoke() }
            }
            "log" -> log(value)
            else -> {} // fileinput: the page's pickers stay its own (SealworksFiles)
        }
    }

    /** the window changed (turned, folded, resized): the page relays out, which reads as a scroll, so the bars come back */
    fun showBars() {
        scrollIgnoredUntil = now() + RELAYOUT_MS
        if (!barsAway) return
        barsAway = false
        onChange?.invoke()
    }

    /**
     * the page's mode button for [id]: false (and nothing run) outside the editor, for an unknown mode, or in sign here
     * mode (a tap that lands as the bars go would change the editor's mode under the person signing)
     */
    fun setMode(id: String): Boolean {
        if (state.view != "editor" || state.kiosk || state.modes.none { it.id == id }) return false
        run("$NO_DIALOG document.querySelector(${JSONObject.quote("#mode-bar [data-mode-btn=\"$id\"]")})?.click(); void 0")
        return true
    }

    /**
     * clicks the page's own control [id]; only the ones the native bars stand in for, and none in sign here mode: the
     * page's controls stay clickable from script under its full screen (완료 would open the save sheet, a way out
     * without the staff PIN)
     */
    fun press(id: String): Boolean {
        if (id !in PRESSABLE || state.kiosk) return false
        if (id == "btn-done" || id == "btn-more") menuFrom = id to now()
        run("$NO_DIALOG document.getElementById(${JSONObject.quote(id)})?.click(); void 0")
        return true
    }

    /** picks [itemRef] in the open menu, or dismisses it (null): the page's own item runs (overlays.js __shellMenu) */
    fun pickMenu(itemRef: String?): Boolean {
        val m = overlays.menu ?: return false
        if (itemRef != null && !REF.matches(itemRef)) return false
        overlays = overlays.copy(menu = null)
        run("window.__shellMenu?.(${JSONObject.quote(m.ref)}, ${itemRef?.let { JSONObject.quote(it) } ?: "null"}); void 0")
        onChange?.invoke()
        return true
    }

    /**
     * asks the page to close the open dialog [id] the way Escape does: a cancelable `cancel`, then close() unless the
     * page refused (여러 개 while it runs). The native sheet stays until the page posts that the dialog is gone
     */
    fun cancelDialog(id: String): Boolean {
        if (overlays.dialog?.id != id) return false
        run("(d=>{if(!d?.open)return;const e=new Event(\"cancel\",{cancelable:true});d.dispatchEvent(e);if(!e.defaultPrevented)d.close()})(document.getElementById(${JSONObject.quote(id)})); void 0")
        return true
    }

    /** Back on dialog [id]'s sheet: the page's Back (a menu in the dialog first, the sealer's views) */
    fun backDialog(id: String): Boolean {
        if (overlays.dialog?.id != id) return false
        run("window.__frameBack?.(${JSONObject.quote(id)}); void 0")
        return true
    }

    /** a finger rests on toast [ref] (or lets go): the page holds its timer, as under its own pointer */
    fun holdToast(ref: String, hold: Boolean): Boolean {
        if (!REF.matches(ref)) return false
        run("window.__shellToast?.(${JSONObject.quote(ref)}, $hold); void 0")
        return true
    }

    /**
     * the page's control [ref] (a data-nref panel.js gave it), through __shellAct: [op] is one of [ACTS], [value] null,
     * a boolean, a number or a string. Anything else runs nothing
     */
    fun act(ref: String, op: String, value: Any? = null): Boolean {
        if (!REF.matches(ref) || op !in ACTS) return false
        val v = when (value) {
            null -> "null"
            is Boolean -> value.toString()
            is Number -> value.toString().takeIf { NUM.matches(it) } ?: return false
            is String -> JSONObject.quote(value)
            else -> return false
        }
        // the adapter (android-frame.js) decides: a control in a dialog acts while that dialog is open, others while none is
        run("window.__frameAct?.(${JSONObject.quote(ref)}, ${JSONObject.quote(op)}, $v); void 0")
        return true
    }

    /** closes the page's sheet (the native one follows the page's) */
    fun closeSheet(): Boolean {
        if (!panel.open) return false
        run("window.__pdfe?.closeSheet(); void 0")
        return true
    }

    /** the height the native sheet covers over the page, in CSS px (= dp): the page pads its pages and toasts by it */
    fun setSheetInset(dp: Int) {
        if (dp == sheetInset) return
        sheetInset = dp
        sendSheetInset(dp)
    }

    private fun sendSheetInset(dp: Int) = run("document.documentElement.style.setProperty('--native-sheet','${dp}px'); void 0")

    /** the height of what floats above the sheet (the selection bar, undo/redo, zoom), in dp: the page's toasts clear it */
    fun setFloatInset(dp: Int) {
        if (dp == floatInset) return
        floatInset = dp
        sendFloatInset(dp)
    }

    private fun sendFloatInset(dp: Int) = run("document.documentElement.style.setProperty('--native-float','${dp}px'); void 0")

    /** the top bar's back, like the system Back: an open web dialog closes first, then the editor goes to the Library */
    fun goHome(): Boolean {
        if (state.view != "editor" || state.kiosk) return false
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
        val PRESSABLE = setOf("btn-done", "btn-more", "btn-open", "bb-lib", "bb-verify", "bb-open",
            "btn-undo", "btn-redo", "btn-zoom-in", "btn-zoom-out", "btn-fit-w",
            "sb-adjust", "sb-dup", "sb-move", "sb-gan", "sb-del")
        /** what __shellAct does with a panel control (web/native-frame/panel.js) */
        val ACTS = setOf("click", "begin", "input", "commit", "check", "open")
        private val REF = Regex("^[0-9]+$")
        private val NUM = Regex("^-?[0-9]+(\\.[0-9]+)?([eE][-+]?[0-9]+)?$")
        // the page's dialogs are modal: what the native bars press waits until none is open
        private const val NO_DIALOG = "if(!document.querySelector(\"dialog[open]\"))"
        private const val TUCK_FROM = 48.0
        private const val RELAYOUT_MS = 1000L
        /** a menu posted this soon after the native 완료 or ⋮ pressed the page's drops from that button */
        const val MENU_FROM_MS = 1000L
    }
}
