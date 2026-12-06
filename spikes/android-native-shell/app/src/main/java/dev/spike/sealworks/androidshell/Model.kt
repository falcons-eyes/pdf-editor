package dev.spike.sealworks.androidshell

import org.json.JSONArray
import org.json.JSONObject

/** What the native frame needs to know about the page (shell.js posts it whenever it changes). */
data class PageState(
    val view: String = "loading",
    val title: String = "Sealworks",
    val subtitle: String = "",
    val mode: String = "sign",
    val modes: List<Pair<String, String>> = emptyList(),
    val doneLabel: String = "완료",
    val doneDisabled: Boolean = true,
    val doneHidden: Boolean = true,
    val openLabel: String = "열기",
    val homeLabel: String = "보관함",
    val backLabel: String = "보관함",
    val moreLabel: String = "",
    val undoLabel: String = "실행 취소",
    val redoLabel: String = "다시 실행",
    val canUndo: Boolean = false,
    val canRedo: Boolean = false,
    val zoom: String = "",
    val zoomIn: String = "",
    val zoomOut: String = "",
    val pill: String = "",
    val selBar: List<SelButton> = emptyList(),
    val libLabel: String = "",
    val libOpen: Boolean = false,
    val verifyLabel: String = "",
    val verifyShown: Boolean = false,
    val stPage: String = "",
    val stItems: String = "",
    val langs: List<Lang> = emptyList(),
    val aboutLabel: String = "",
    val privateLabel: String = "",
) {
    data class SelButton(val id: String, val label: String, val danger: Boolean)
    data class Lang(val id: String, val label: String, val on: Boolean)

    companion object {
        fun parse(s: String): PageState {
            val o = JSONObject(s)
            return PageState(
                view = o.optString("view", "home"), title = o.optString("title"), subtitle = o.optString("subtitle"),
                mode = o.optString("mode", "sign"),
                modes = o.optJSONArray("modes").objs().map { it.optString("id") to it.optString("label") },
                doneLabel = o.optString("doneLabel"), doneDisabled = o.optBoolean("doneDisabled"), doneHidden = o.optBoolean("doneHidden"),
                openLabel = o.optString("openLabel"), homeLabel = o.optString("homeLabel"), backLabel = o.optString("backLabel"),
                moreLabel = o.optString("moreLabel"),
                undoLabel = o.optString("undoLabel"), redoLabel = o.optString("redoLabel"),
                canUndo = o.optBoolean("canUndo"), canRedo = o.optBoolean("canRedo"),
                zoom = o.optString("zoom"), zoomIn = o.optString("zoomIn"), zoomOut = o.optString("zoomOut"),
                pill = o.optString("pill"),
                selBar = o.optJSONArray("selBar").objs().map { SelButton(it.optString("id"), it.optString("label"), it.optBoolean("danger")) },
                libLabel = o.optString("libLabel"), libOpen = o.optBoolean("libOpen"),
                verifyLabel = o.optString("verifyLabel"), verifyShown = o.optBoolean("verifyShown"),
                stPage = o.optString("stPage"), stItems = o.optString("stItems"),
                langs = o.optJSONArray("langs").objs().map { Lang(it.optString("id"), it.optString("label"), it.optBoolean("on")) },
                aboutLabel = o.optString("aboutLabel"), privateLabel = o.optString("privateLabel"),
            )
        }
    }
}

/**
 * One control or line of the page's side panel or a dialog, as panel.js read it from the DOM (PanelNode on macOS).
 * Every action goes back to the hidden web element (`ref`), so the page's own logic, undo and validation still run.
 */
data class PanelNode(
    val t: String,
    val ref: String? = null,
    val title: String? = null, val hint: String? = null, val text: String? = null,
    val label: String? = null, val value: String? = null, val unit: String? = null, val meta: String? = null,
    val min: Double? = null, val max: Double? = null, val step: Double? = null, val num: Double? = null,
    val on: Boolean? = null, val disabled: Boolean? = null, val danger: Boolean? = null, val primary: Boolean? = null,
    val sample: Boolean? = null, val cancel: Boolean? = null, val multi: Boolean? = null,
    val src: String? = null, val color: String? = null, val key: String? = null, val alt: String? = null,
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
            src = o.str("src"), color = o.str("color"), key = o.str("key"), alt = o.str("alt"),
            items = o.optJSONArray("items")?.let { a -> a.objs().map(::parse) },
            options = o.optJSONArray("options")?.let { a -> a.objs().map(::parse) },
        )
        fun list(a: JSONArray?): List<PanelNode> = a.objs().map(::parse)
    }
}

/** The open side panel (the editor's or the Library's bottom sheet on a phone). */
data class PanelMirror(val side: String = "ed-side", val open: Boolean = false, val mode: String = "lib", val title: String = "", val nodes: List<PanelNode> = emptyList()) {
    companion object {
        fun parse(s: String): PanelMirror { val o = JSONObject(s)
            return PanelMirror(o.optString("side"), o.optBoolean("open"), o.optString("mode", "lib"), o.optString("title"), PanelNode.list(o.optJSONArray("nodes"))) }
    }
}

/** A page menu (`openMenu`), read when it opens; picking an item clicks the hidden one. */
data class MenuMirror(val ref: String, val label: String, val items: List<PanelNode>, val x: Double, val y: Double, val serial: Long) {
    companion object {
        private var n = 0L
        fun parse(s: String): MenuMirror { val o = JSONObject(s)
            return MenuMirror(o.optString("ref"), o.optString("label"), PanelNode.list(o.optJSONArray("items")), o.optDouble("x"), o.optDouble("y"), ++n) }
    }
}

/** A page toast (`toast()`); the page still owns its timer and actions. */
data class ToastMirror(val id: String, val text: String, val err: Boolean, val actions: List<Pair<String, String>>) {
    companion object {
        fun list(s: String): List<ToastMirror> = JSONArray(s).objs().map { o ->
            ToastMirror(o.optString("id"), o.optString("text"), o.optBoolean("err"),
                o.optJSONArray("actions").objs().map { it.optString("ref") to it.optString("label") })
        }
    }
}

/** A page dialog drawn as a native sheet. */
data class DialogMirror(val id: String, val title: String, val body: List<PanelNode>, val foot: List<PanelNode>) {
    companion object {
        fun parse(s: String): DialogMirror? {
            if (s == "null") return null
            val o = JSONObject(s)
            return DialogMirror(o.optString("id"), o.optString("title"), PanelNode.list(o.optJSONArray("body")), PanelNode.list(o.optJSONArray("foot")))
        }
    }
}

fun JSONArray?.objs(): List<JSONObject> = if (this == null) emptyList() else (0 until length()).mapNotNull { optJSONObject(it) }
private fun JSONObject.str(k: String): String? = if (has(k) && !isNull(k)) optString(k) else null
private fun JSONObject.dbl(k: String): Double? = if (has(k) && !isNull(k)) optDouble(k).takeIf { !it.isNaN() } else null
private fun JSONObject.bool(k: String): Boolean? = if (has(k) && !isNull(k)) optBoolean(k) else null
