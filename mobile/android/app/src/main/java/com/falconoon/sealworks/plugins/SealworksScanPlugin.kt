package com.falconoon.sealworks.plugins

import android.app.Activity
import android.content.Intent
import android.util.Base64
import androidx.activity.result.ActivityResult
import com.falconoon.sealworks.BuildConfig
import com.falconoon.sealworks.scan.ScanActivity
import com.falconoon.sealworks.scan.ScanFiles
import com.falconoon.sealworks.scan.ScanNative
import com.falconoon.sealworks.scan.ScanTest
import com.getcapacitor.JSArray
import com.getcapacitor.JSObject
import com.getcapacitor.Plugin
import com.getcapacitor.PluginCall
import com.getcapacitor.PluginMethod
import com.getcapacitor.annotation.ActivityCallback
import com.getcapacitor.annotation.CapacitorPlugin
import java.io.File
import java.util.concurrent.Executors

/**
 * Scan with the camera (desktop.scanPages in mobile/src/android-desktop.js): [scanPages] opens the native scan flow
 * (ScanActivity: the system camera, the corners, 원본 / 문서, next page or done) and resolves
 * `{ pages: [{ jpeg: base64, w, h }] }`, flattened JPEGs in the order taken; `{ pages: [] }` when the person cancels.
 * Rejects with code "unavailable" when libsw_ocr_jni.so did not load (corner finding and flattening are Rust).
 * The pages' files are removed once they are read; a flow cut short by the process dying is swept on the next load.
 */
@CapacitorPlugin(name = "SealworksScan")
class SealworksScanPlugin : Plugin() {
    private val io = Executors.newSingleThreadExecutor()
    /** a scan flow is open: a second request (a double tap) is answered as cancelled, as SealworksFiles' panels are */
    @Volatile private var open = false

    override fun load() {
        // what a flow cut short left (the process died while it was up, and nobody came back to it)
        if (!ScanActivity.running) io.execute { ScanFiles.clear(context.cacheDir) }
    }

    @PluginMethod
    fun scanPages(call: PluginCall) {
        ScanNative.loadError?.let { call.reject("unavailable: the scan library did not load: ${it.message}", "unavailable"); return }
        if (open) { call.resolve(JSObject().put("pages", JSArray())); return }
        open = true
        try { startActivityForResult(call, Intent(context, ScanActivity::class.java), "onScanned") }
        catch (e: Exception) { open = false; call.reject("failed: ${e.message}", "failed") }
    }

    @ActivityCallback
    fun onScanned(call: PluginCall?, result: ActivityResult) {
        open = false
        val cache = context.cacheDir
        // answered after the app was recreated: the page that asked is gone, and so are the pages
        if (call == null || call.callbackId == PluginCall.CALLBACK_ID_DANGLING) { io.execute { ScanFiles.clear(cache) }; return }
        val data = result.data
        val paths = if (result.resultCode == Activity.RESULT_OK) data?.getStringArrayExtra(ScanActivity.EXTRA_PAGES).orEmpty() else emptyArray()
        val ws = data?.getIntArrayExtra(ScanActivity.EXTRA_W) ?: IntArray(0)
        val hs = data?.getIntArrayExtra(ScanActivity.EXTRA_H) ?: IntArray(0)
        io.execute {
            try {
                val pages = JSArray()
                for ((i, p) in paths.withIndex()) {
                    val f = ScanFiles.inside(cache, p)?.takeIf { it.isFile } ?: continue
                    pages.put(JSObject()
                        .put("jpeg", Base64.encodeToString(f.readBytes(), Base64.NO_WRAP))
                        .put("w", ws.getOrElse(i) { 0 })
                        .put("h", hs.getOrElse(i) { 0 }))
                }
                call.resolve(JSObject().put("pages", pages))
            } catch (e: Throwable) { // OutOfMemoryError too: the call must always be answered
                call.reject("failed: ${e.message ?: e.javaClass.simpleName}", "failed")
            } finally {
                ScanFiles.clear(cache)
            }
        }
    }

    /**
     * Debug builds only. { photos?: [names in filesDir/test-docs, or absolute paths inside filesDir], noCamera?: bool }:
     * the next captures take these photos instead of opening the camera, one each (the emulator test's way past the
     * camera); noCamera makes the camera app look missing. -> { queued, dir, running }
     */
    @PluginMethod
    fun testHook(call: PluginCall) {
        if (!BuildConfig.DEBUG) { call.reject("EPERM: not available in release builds", "EPERM"); return }
        val root = context.filesDir.canonicalFile
        val list = ArrayList<File>()
        val a = call.getArray("photos")
        for (i in 0 until (a?.length() ?: 0)) {
            val s = a!!.getString(i)
            val f = (if (s.startsWith("/")) File(s) else File(File(context.filesDir, "test-docs"), s)).canonicalFile
            if (!f.path.startsWith(root.path + "/") || !f.isFile) { call.reject("ENOENT: no such photo: $s", "ENOENT"); return }
            list.add(f)
        }
        ScanTest.set(list, call.getBoolean("noCamera", false) == true)
        call.resolve(JSObject().put("queued", ScanTest.queued).put("dir", ScanFiles.dir(context.cacheDir).path).put("running", ScanActivity.running))
    }
}
