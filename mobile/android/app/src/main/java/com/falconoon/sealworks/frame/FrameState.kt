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
) {
    data class Mode(val id: String, val label: String)

    /**
     * the native bars show in the editor and the Library while the page is in its phone layout (compact); the page's
     * own are hidden meanwhile (html.native-chrome). Its wide layout (880px and up) keeps its own toolbar and panels
     */
    val chromeShown: Boolean get() = (view == "editor" || view == "home") && compact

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
            )
        }
    }
}
