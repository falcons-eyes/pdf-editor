package com.falconoon.sealworks.frame

import org.json.JSONException
import org.json.JSONObject

/**
 * What the native frame reads from the page: the part of the shared state snapshot
 * (web/native-frame/core.js, posted as "state") that phase 1's mode bar needs. Labels are the
 * page's own (t()), so ko/en switching needs nothing here.
 */
data class FrameState(
    val view: String = "loading",
    val mode: String = "sign",
    val modes: List<Mode> = emptyList(),
    val modeLabel: String = "",
    val compact: Boolean = false,
) {
    data class Mode(val id: String, val label: String)

    /** the page's phone layout in the editor: the native mode bar takes the place of #mode-bar */
    val modeBarShown: Boolean get() = view == "editor" && compact && modes.isNotEmpty()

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
            )
        }
    }
}
