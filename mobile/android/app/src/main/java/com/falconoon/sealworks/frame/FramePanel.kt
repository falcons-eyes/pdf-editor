package com.falconoon.sealworks.frame

import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

/**
 * One control or line of the page's open sheet, as panel.js read it from the DOM (web/native-frame/README.md). Every
 * action goes back to the hidden web element (`ref`, a data-nref) through Frame.act, so the page's own logic, undo and
 * validation still run. Keys the frame doesn't know are ignored; missing ones are null.
 */
data class PanelNode(
    val t: String,
    val ref: String? = null,
    val title: String? = null, val hint: String? = null, val text: String? = null,
    val label: String? = null, val value: String? = null, val unit: String? = null, val meta: String? = null,
    val min: Double? = null, val max: Double? = null, val step: Double? = null, val num: Double? = null,
    val on: Boolean? = null, val disabled: Boolean? = null, val danger: Boolean? = null, val primary: Boolean? = null,
    val sample: Boolean? = null, val cancel: Boolean? = null, val multi: Boolean? = null,
    val src: String? = null, val color: String? = null, val key: String? = null,
    /** the keyboard a field wants (panel.js: its inputmode, or an input type other than text) */
    val kb: String? = null,
    /** an asset tile's remove button: its ref and the page's label for it */
    val alt: String? = null, val altLabel: String? = null,
    val items: List<PanelNode>? = null,
    val options: List<PanelNode>? = null,
) {
    companion object {
        fun parse(o: JSONObject): PanelNode = PanelNode(
            t = o.optString("t"),
            ref = o.str("ref"), title = o.str("title"), hint = o.str("hint"), text = o.str("text"),
            label = o.str("label"), value = o.str("value"), unit = o.str("unit"), meta = o.str("meta"),
            min = o.dbl("min"), max = o.dbl("max"), step = o.dbl("step"), num = o.dbl("num"),
            on = o.bool("on"), disabled = o.bool("disabled"), danger = o.bool("danger"), primary = o.bool("primary"),
            sample = o.bool("sample"), cancel = o.bool("cancel"), multi = o.bool("multi"),
            src = o.str("src"), color = o.str("color"), key = o.str("key"), kb = o.str("kb"), alt = o.str("alt"), altLabel = o.str("altLabel"),
            items = o.optJSONArray("items")?.let(::list),
            options = o.optJSONArray("options")?.let(::list),
        )
        fun list(a: JSONArray?): List<PanelNode> = a.objs().map(::parse)
    }
}

/** The page's open sheet (panel.js's `panel` post): the editor's #ed-side or the Library's #home-side. */
data class FramePanel(
    val side: String = "ed-side",
    val open: Boolean = false,
    /** the sheet's own mode: "lib" (a mode's panel, resting) or "insp" (the selected item) */
    val mode: String = "lib",
    val title: String = "",
    val nodes: List<PanelNode> = emptyList(),
) {
    companion object {
        /** null for anything that isn't a JSON object */
        fun parse(json: String): FramePanel? {
            val o = try { JSONObject(json) } catch (e: JSONException) { return null }
            return FramePanel(o.optString("side", "ed-side"), o.optBoolean("open"), o.optString("mode", "lib"),
                o.optString("title"), PanelNode.list(o.optJSONArray("nodes")))
        }
    }
}

internal fun JSONArray?.objs(): List<JSONObject> = if (this == null) emptyList() else (0 until length()).mapNotNull { optJSONObject(it) }
private fun JSONObject.str(k: String): String? = if (has(k) && !isNull(k)) optString(k) else null
private fun JSONObject.dbl(k: String): Double? = if (has(k) && !isNull(k)) optDouble(k).takeIf { !it.isNaN() } else null
private fun JSONObject.bool(k: String): Boolean? = if (has(k) && !isNull(k)) optBoolean(k) else null
