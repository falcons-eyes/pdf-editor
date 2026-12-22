package com.falconoon.sealworks.scan

import java.io.File
import org.json.JSONException
import org.json.JSONObject

/**
 * What the scan flow remembers from one scan to the next: the pages' look and 자동 / 수동. A small file in [dir]
 * (noBackupFilesDir), not a shared preference: only the app's language is ever backed up (PRIVACY.md).
 */
internal class ScanPrefs(dir: File) {
    private val file = File(dir, "scan.json")
    private val o = try { JSONObject(file.readText()) } catch (e: java.io.IOException) { JSONObject() } catch (e: JSONException) { JSONObject() }

    var look: Int?
        get() = if (o.has("look")) o.optInt("look") else null
        set(v) = put("look", v)
    var auto: Boolean
        get() = o.optBoolean("auto", true)
        set(v) = put("auto", v)

    private fun put(k: String, v: Any?) {
        o.put(k, v)
        try { file.writeText(o.toString()) } catch (e: java.io.IOException) { } // then it is only not remembered
    }
}
