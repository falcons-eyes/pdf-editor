package com.falconoon.sealworks.frame

import org.json.JSONException
import org.json.JSONObject

/**
 * What the native frame reads from the page: the chrome's part of the shared state snapshot
 * (web/native-frame/core.js, posted as "state"). Labels are the page's own (t()), so ko/en
 * switching needs nothing here.
 */
data class FrameState(
    val view: String = "loading",
    val mode: String = "sign",
    val modes: List<Mode> = emptyList(),
    val modeLabel: String = "",
    val compact: Boolean = false,
    val title: String = "",
    val subtitle: String = "",
    val doneLabel: String = "",
    val doneDisabled: Boolean = false,
    val doneHidden: Boolean = false,
    val openLabel: String = "",
    val backLabel: String = "",
    val moreLabel: String = "",
    val libLabel: String = "",
    val libOpen: Boolean = false,
    val verifyLabel: String = "",
    val verifyShown: Boolean = false,
    val sideOpen: Boolean = false,
    // the floating controls (2b): undo/redo, zoom, the page number, the selection bar, and the sheet's own words
    val undoLabel: String = "",
    val redoLabel: String = "",
    val canUndo: Boolean = false,
    val canRedo: Boolean = false,
    val zoom: String = "",
    val zoomIn: String = "",
    val zoomOut: String = "",
    val pill: String = "",
    val sideTitle: String = "",
    val closeLabel: String = "",
    /** the sheet handle's words for TalkBack (3b): a tap opens the sheet all the way, or brings it back to rest */
    val expandLabel: String = "",
    val shrinkLabel: String = "",
    val selBar: List<Button> = emptyList(),
    /** the open document's Library record, in the editor only (3c): kept when Android drops the app, to bring it back */
    val doc: String? = null,
    /**
     * sign here mode (html.ks-on, the page's #kiosk): the page takes the whole screen for the person signing, so the
     * frame draws none of its own (no bars, rail, sheet, floating controls or toasts) and presses none of the page's
     * controls; only staff, with the page's own exit (and its PIN), leave it
     */
    val kiosk: Boolean = false,
) {
    data class Mode(val id: String, val label: String)
    /** one of the selected item's quick actions (#sel-bar); native presses it by id */
    data class Button(val id: String, val label: String, val disabled: Boolean, val danger: Boolean)

    /**
     * the native bars show in the editor and the Library while the page is in its phone layout (compact); the page's
     * own are hidden meanwhile (html.native-chrome). Its wide layout (880px and up) keeps its own toolbar and panels
     */
    val chromeShown: Boolean get() = (view == "editor" || view == "home") && compact && !kiosk

    /** the Library's bottom bar: at home, whatever the layout, but not in sign here mode */
    val libBarShown: Boolean get() = view == "home" && !kiosk

    /** the editor's modes: a bar or, in windows 600dp and wider, a rail (FrameScreen decides from the window) */
    val modeBarShown: Boolean get() = chromeShown && view == "editor" && modes.isNotEmpty()

    companion object {
        /** null for anything that isn't a JSON object; a missing key keeps its default */
        fun parse(json: String): FrameState? {
            val o = try { JSONObject(json) } catch (e: JSONException) { return null }
            val d = FrameState()
            val list = o.optJSONArray("modes")
            val modes = if (list == null) d.modes else (0 until list.length()).mapNotNull { i ->
                list.optJSONObject(i)?.let { m -> m.optString("id").takeIf { it.isNotEmpty() }?.let { Mode(it, m.optString("label")) } }
            }
            return FrameState(
                view = o.optString("view", d.view),
                mode = o.optString("mode", d.mode),
                modes = modes,
                modeLabel = o.optString("modeLabel", d.modeLabel),
                compact = o.optBoolean("compact", d.compact),
                title = o.optString("title", d.title),
                subtitle = o.optString("subtitle", d.subtitle),
                doneLabel = o.optString("doneLabel", d.doneLabel),
                doneDisabled = o.optBoolean("doneDisabled", d.doneDisabled),
                doneHidden = o.optBoolean("doneHidden", d.doneHidden),
                openLabel = o.optString("openLabel", d.openLabel),
                backLabel = o.optString("backLabel", d.backLabel),
                moreLabel = o.optString("moreLabel", d.moreLabel),
                libLabel = o.optString("libLabel", d.libLabel),
                libOpen = o.optBoolean("libOpen", d.libOpen),
                verifyLabel = o.optString("verifyLabel", d.verifyLabel),
                verifyShown = o.optBoolean("verifyShown", d.verifyShown),
                sideOpen = o.optBoolean("sideOpen", d.sideOpen),
                undoLabel = o.optString("undoLabel", d.undoLabel),
                redoLabel = o.optString("redoLabel", d.redoLabel),
                canUndo = o.optBoolean("canUndo", d.canUndo),
                canRedo = o.optBoolean("canRedo", d.canRedo),
                zoom = o.optString("zoom", d.zoom),
                zoomIn = o.optString("zoomIn", d.zoomIn),
                zoomOut = o.optString("zoomOut", d.zoomOut),
                pill = o.optString("pill", d.pill),
                sideTitle = o.optString("sideTitle", d.sideTitle),
                closeLabel = o.optString("closeLabel", d.closeLabel),
                expandLabel = o.optString("expandLabel", d.expandLabel),
                shrinkLabel = o.optString("shrinkLabel", d.shrinkLabel),
                selBar = o.optJSONArray("selBar").objs().mapNotNull { b ->
                    b.optString("id").takeIf { it.isNotEmpty() }?.let { Button(it, b.optString("label"), b.optBoolean("disabled"), b.optBoolean("danger")) }
                },
                doc = if (o.isNull("doc")) null else o.optString("doc").ifEmpty { null },
                kiosk = o.optBoolean("kiosk", d.kiosk),
            )
        }
    }
}
