package com.falconoon.sealworks.frame

import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

/**
 * A page menu (openMenu) as overlays.js posts it, read when it opens. [anchor] is the native button that opened it
 * ("btn-done", "btn-more"), so it drops from there; null puts it at [x], [y] (CSS px from the WebView's origin).
 */
data class FrameMenu(val ref: String, val label: String, val items: List<PanelNode>, val x: Double, val y: Double, val anchor: String? = null) {
    companion object {
        fun parse(json: String): FrameMenu? {
            val o = try { JSONObject(json) } catch (e: JSONException) { return null }
            val ref = o.optString("ref").takeIf { it.isNotEmpty() } ?: return null
            return FrameMenu(ref, o.optString("label"), PanelNode.list(o.optJSONArray("items")), o.optDouble("x", 0.0), o.optDouble("y", 0.0))
        }
    }
}

/** the top-most mirrored page dialog: its title, its body and its footer as panel nodes */
data class FrameDialog(val id: String, val title: String, val body: List<PanelNode>, val foot: List<PanelNode>) {
    companion object {
        /** null for "null" (no mirrored dialog open), anything that isn't an object, or an empty id */
        fun parse(json: String): FrameDialog? {
            val o = try { JSONObject(json) } catch (e: JSONException) { return null }
            val id = o.optString("id").takeIf { it.isNotEmpty() } ?: return null
            return FrameDialog(id, o.optString("title"), PanelNode.list(o.optJSONArray("body")), PanelNode.list(o.optJSONArray("foot")))
        }
    }
}

/** one of the page's toasts; its actions are the page's own buttons */
data class FrameToast(val id: String, val text: String, val err: Boolean, val actions: List<Action>,
    /** how far the work it tells of is (0 to 1); null for a toast that only says something */
    val progress: Double? = null) {
    data class Action(val ref: String, val label: String)
    companion object {
        /** null for anything that isn't an array (the caller keeps what it had) */
        fun list(json: String): List<FrameToast>? {
            val a = try { JSONArray(json) } catch (e: JSONException) { return null }
            return a.objs().map { o ->
                FrameToast(o.optString("id"), o.optString("text"), o.optBoolean("err"),
                    o.optJSONArray("actions").objs().map { Action(it.optString("ref"), it.optString("label")) },
                    o.optDouble("progress").takeIf { it.isFinite() })
            }
        }
    }
}

/** what the page has up over its content, drawn natively from 2c */
data class FrameOverlays(val menu: FrameMenu? = null, val dialog: FrameDialog? = null, val toasts: List<FrameToast> = emptyList())
