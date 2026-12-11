package com.falconoon.sealworks.plugins

import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ResolveInfo
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.activity.OnBackPressedCallback
import androidx.appcompat.app.AlertDialog
import androidx.core.content.FileProvider
import com.falconoon.sealworks.BuildConfig
import com.falconoon.sealworks.MainActivity
import com.getcapacitor.JSObject
import com.getcapacitor.Plugin
import com.getcapacitor.PluginCall
import com.getcapacitor.PluginMethod
import com.getcapacitor.annotation.CapacitorPlugin
import java.io.File
import java.util.Locale

/**
 * App-level bits of the Android `desktop` shim: version info, the remembered language (also used
 * for native strings: chooser titles, confirmations), https links in the browser, native
 * confirmations, and the system back button (event "back"; the shim answers, and calls
 * [exitApp] when the page didn't use it), and the default PDF app: who opens PDFs now ([defaultPdfApp]),
 * another app's info page ([openAppDetails]) and a store PDF handed to the system ([viewStoreFile]).
 */
@CapacitorPlugin(name = "SealworksSystem")
class SealworksSystemPlugin : Plugin() {
    private var backCallback: OnBackPressedCallback? = null

    override fun load() {
        val act = activity ?: return
        val cb = object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() {
                if (hasListeners("back")) notifyListeners("back", JSObject())
                else moveToBack()
            }
        }
        act.runOnUiThread { act.onBackPressedDispatcher.addCallback(act, cb) }
        backCallback = cb
    }

    /**
     * Event "resume" on every activity resume. A translucent activity on top (the system's PDF chooser) only pauses
     * this one, and the WebView then sends the page neither focus nor visibilitychange; the shim turns this into
     * the window "focus" the page checks again on (the default PDF app after the chooser).
     */
    override fun handleOnResume() {
        super.handleOnResume()
        notifyListeners("resume", JSObject())
    }

    private fun moveToBack() { activity?.runOnUiThread { activity?.moveTaskToBack(true) } }

    @PluginMethod
    fun info(call: PluginCall) {
        call.resolve(JSObject()
            .put("version", BuildConfig.VERSION_NAME)
            .put("versionCode", BuildConfig.VERSION_CODE)
            .put("debug", BuildConfig.DEBUG)
            .put("sdk", Build.VERSION.SDK_INT)
            .put("lang", lang(context))
            // the page hides its own mode bar only when a native frame is really drawing one
            .put("nativeFrame", (activity as? MainActivity)?.frame != null))
    }

    @PluginMethod
    fun setLanguage(call: PluginCall) {
        val l = call.getString("lang")
        if (l != "ko" && l != "en") { call.reject("EINVAL: unsupported language: $l", "EINVAL"); return }
        prefs(context).edit().putString(KEY_LANG, l).apply()
        call.resolve()
    }

    @PluginMethod
    fun openExternal(call: PluginCall) {
        val url = call.getString("url") ?: ""
        val uri = Uri.parse(url)
        if (uri.scheme?.lowercase() != "https" || uri.host.isNullOrEmpty()) { call.reject("EINVAL: only https links open outside the app", "EINVAL"); return }
        val act = activity ?: run { call.reject("EIO: no activity", "EIO"); return }
        act.runOnUiThread {
            try {
                act.startActivity(Intent(Intent.ACTION_VIEW, uri).addCategory(Intent.CATEGORY_BROWSABLE).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                call.resolve()
            } catch (e: ActivityNotFoundException) { call.reject("EIO: no browser", "EIO") }
        }
    }

    /** Native confirmation: { title, message, ok, cancel } -> { ok }. Passes by itself in the debug test mode. */
    @PluginMethod
    fun confirm(call: PluginCall) {
        if (TestMode.enabled) { call.resolve(JSObject().put("ok", true)); return }
        val act = activity ?: run { call.reject("EIO: no activity", "EIO"); return }
        val ko = lang(context) == "ko"
        act.runOnUiThread {
            var answered = false
            val answer = { ok: Boolean -> if (!answered) { answered = true; call.resolve(JSObject().put("ok", ok)) } }
            AlertDialog.Builder(act)
                .setTitle(call.getString("title") ?: "")
                .setMessage(call.getString("message") ?: "")
                .setPositiveButton(call.getString("ok") ?: if (ko) "확인" else "OK") { _, _ -> answer(true) }
                .setNegativeButton(call.getString("cancel") ?: if (ko) "취소" else "Cancel") { _, _ -> answer(false) }
                .setOnDismissListener { answer(false) }
                .show()
        }
    }

    /** What the system back button does when the page has nothing to close: leave the app (task to back). */
    @PluginMethod
    fun exitApp(call: PluginCall) { moveToBack(); call.resolve() }

    /* ---------------- the default PDF app (desktop.defaultApp, kind "android") ---------------- */

    /** The reserved sample's FileProvider URI (the file needn't exist: the check only resolves an intent on it). */
    private fun sampleUri(): Uri = FileProvider.getUriForFile(context, "${context.packageName}.fileprovider",
        File(File(context.filesDir, "store"), SealworksFilesPlugin.DEFAULT_APP_SAMPLE))

    @Suppress("DEPRECATION")
    private fun resolveDefault(pm: PackageManager, intent: Intent): ResolveInfo? =
        if (Build.VERSION.SDK_INT >= 33) pm.resolveActivity(intent, PackageManager.ResolveInfoFlags.of(PackageManager.MATCH_DEFAULT_ONLY.toLong()))
        else pm.resolveActivity(intent, PackageManager.MATCH_DEFAULT_ONLY)

    /**
     * Who opens a PDF now: ACTION_VIEW on a content:// PDF (the sample's own URI), MATCH_DEFAULT_ONLY.
     * { state: "yes" } this app; { state: "no" } the system's chooser (no default set);
     * { state: "no", pkg, name } another app is the default (name from PackageManager);
     * { state: "unknown" } when it can't be told. Never rejects.
     */
    @PluginMethod
    fun defaultPdfApp(call: PluginCall) {
        val out = JSObject()
        try {
            val pm = context.packageManager
            val ai = resolveDefault(pm, Intent(Intent.ACTION_VIEW).setDataAndType(sampleUri(), "application/pdf"))?.activityInfo
            when {
                ai == null -> out.put("state", "no")
                ai.packageName == context.packageName -> out.put("state", "yes")
                ai.packageName == "android" || ai.packageName == "com.android.intentresolver" || ai.name == "com.android.internal.app.ResolverActivity" -> out.put("state", "no")
                else -> {
                    val name = runCatching { ai.applicationInfo.loadLabel(pm).toString() }.getOrNull()?.trim()
                    out.put("state", "no").put("pkg", ai.packageName).put("name", if (name.isNullOrEmpty()) ai.packageName else name)
                }
            }
        } catch (e: Exception) { out.put("state", "unknown") }
        call.resolve(out)
    }

    /** { pkg }: that app's info page (ACTION_APPLICATION_DETAILS_SETTINGS), where its defaults are cleared. */
    @PluginMethod
    fun openAppDetails(call: PluginCall) {
        val pkg = call.getString("pkg") ?: ""
        if (!PKG_NAME.matches(pkg)) { call.reject("EINVAL: a package name is required", "EINVAL"); return }
        val act = activity ?: run { call.reject("EIO: no activity", "EIO"); return }
        act.runOnUiThread {
            try {
                act.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", pkg, null)))
                call.resolve()
            } catch (e: ActivityNotFoundException) { call.reject("EIO: no app info page", "EIO") }
        }
    }

    /**
     * { store: "<name>.pdf" }: a PDF directly in the app's store (files/store/<name>, no folders) to whatever opens
     * PDFs: ACTION_VIEW through the app's FileProvider, read-only grant, no package and no createChooser, so with no
     * default set the system shows its own chooser (with 한 번만 / 항상).
     */
    @PluginMethod
    fun viewStoreFile(call: PluginCall) {
        val name = call.getString("store") ?: ""
        if (name.isEmpty() || name == "." || name == ".." || name.any { it == '/' || it == '\\' || it == '\u0000' } || !name.lowercase().endsWith(".pdf")) {
            call.reject("EINVAL: only a PDF directly in the app's store: $name", "EINVAL"); return
        }
        val f = File(File(context.filesDir, "store"), name)
        if (!f.isFile) { call.reject("ENOENT: no such file: $name", "ENOENT"); return }
        val uri = try { FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", f) }
                  catch (e: IllegalArgumentException) { call.reject("EINVAL: ${e.message}", "EINVAL"); return }
        val view = Intent(Intent.ACTION_VIEW).setDataAndType(uri, "application/pdf").addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        val act = activity ?: run { call.reject("EIO: no activity", "EIO"); return }
        act.runOnUiThread {
            try { act.startActivity(view); call.resolve() }
            catch (e: ActivityNotFoundException) { call.reject("EIO: no app opens PDFs", "EIO") }
        }
    }

    override fun handleOnDestroy() { backCallback?.remove() }

    companion object {
        private const val KEY_LANG = "lang"
        private val PKG_NAME = Regex("^[A-Za-z][A-Za-z0-9_]*(\\.[A-Za-z][A-Za-z0-9_]*)+$")
        private fun prefs(c: Context) = c.getSharedPreferences("sealworks", Context.MODE_PRIVATE)
        /** the page's last setLanguage(), else the system language (ko* -> ko, else en) */
        fun lang(c: Context): String =
            prefs(c).getString(KEY_LANG, null) ?: if (Locale.getDefault().language.lowercase().startsWith("ko")) "ko" else "en"
    }
}
