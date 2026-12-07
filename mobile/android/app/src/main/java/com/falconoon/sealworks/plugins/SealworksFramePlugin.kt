package com.falconoon.sealworks.plugins

import com.falconoon.sealworks.MainActivity
import com.getcapacitor.Plugin
import com.getcapacitor.PluginCall
import com.getcapacitor.PluginMethod
import com.getcapacitor.annotation.CapacitorPlugin

/**
 * Page → native for the native frame: the shared mirror scripts' window.__nativePost(name, value)
 * (mobile/src/android-frame.js). Registered only when BuildConfig.NATIVE_FRAME is on; Capacitor
 * already limits plugin calls to the app's own origin.
 */
@CapacitorPlugin(name = "SealworksFrame")
class SealworksFramePlugin : Plugin() {
    @PluginMethod
    fun post(call: PluginCall) {
        val name = call.getString("name")
        if (name.isNullOrEmpty()) { call.reject("EINVAL: no message name", "EINVAL"); return }
        val value = call.getString("value") ?: ""
        val act = activity as? MainActivity
        act?.runOnUiThread { act.frame?.receive(name, value) }
        call.resolve()
    }
}
