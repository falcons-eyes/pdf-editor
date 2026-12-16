package com.falconoon.sealworks.plugins

import android.app.Activity
import android.content.Intent
import android.util.Base64
import android.util.Log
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
import java.util.Collections
import java.util.concurrent.Executors

/**
 * Scan with the camera (desktop.scanPages in mobile/src/android-desktop.js): [scanPages] opens the native scan flow
 * (ScanActivity: the system camera, the corners, 원본 / 문서, next page or done) and resolves `{ flow, pages: [{ w, h }] }`,
 * the flattened pages in the order taken (`{ pages: [] }` when the person cancels). The page then reads each page's
 * JPEG with [page], one call per page (so no answer carries more than one page: thirty colour pages in one answer
 * are well over a phone's heap), and [release]s the flow, which removes its folder. Pages are never removed before
 * the page has them.
 *
 * A flow the page didn't take (the app's process died while the flow was up, so the call that asked is gone, or the
 * page went away before releasing it) is handed over as the event `scanned` with the same `{ flow, pages }`, kept
 * until the page listens (retainUntilConsumed); a flow cut short with no page list is swept when the plugin loads.
 * Rejects with code "unavailable" when libsw_ocr_jni.so did not load (corner finding and flattening are Rust).
 */
@CapacitorPlugin(name = "SealworksScan")
class SealworksScanPlugin : Plugin() {
    private val io = Executors.newSingleThreadExecutor()
    /** a scan flow is open: a second request (a double tap) is answered as cancelled, as SealworksFiles' panels are */
    @Volatile private var open = false
    /** the flows handed to the page (resolved or sent as "scanned") and not released yet: each is handed over once */
    private val handed = Collections.synchronizedSet(HashSet<String>())

    override fun load() {
        val cache = context.cacheDir
        // what earlier runs left: flows cut short are swept; finished flows the page never took are handed over
        io.execute { for (flow in ScanFiles.sweep(cache, keep = ScanActivity.runningFlow)) offer(flow, null) }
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
        // answered after the app was recreated: the page that asked is gone (the pages go out as "scanned" instead)
        val live = call?.takeIf { it.callbackId != PluginCall.CALLBACK_ID_DANGLING }
        val flow = result.data?.getStringExtra(ScanActivity.EXTRA_FLOW)
        if (result.resultCode != Activity.RESULT_OK || !ScanFiles.validFlow(flow)) { live?.resolve(JSObject().put("pages", JSArray())); return }
        io.execute { offer(flow!!, live) }
    }

    /** hands a finished flow to the page: as [call]'s answer, or (no call) as the event "scanned"; on io */
    private fun offer(flow: String, call: PluginCall?) {
        val none = JSObject().put("pages", JSArray())
        try {
            if (!handed.add(flow)) { call?.resolve(none); return } // already on its way (the next launch's sweep and the late answer)
            val pages = ScanFiles.readDone(context.cacheDir, flow).orEmpty()
            if (pages.isEmpty()) { handed.remove(flow); ScanFiles.clear(context.cacheDir, flow); call?.resolve(none); return }
            val list = JSArray()
            for (p in pages) list.put(JSObject().put("w", p.w).put("h", p.h))
            val o = JSObject().put("flow", flow).put("pages", list)
            Log.i(ScanActivity.TAG, "handing over $flow, ${pages.size} pages${if (call == null) " (scanned event)" else ""}")
            if (call != null) call.resolve(o) else notifyListeners("scanned", o, true)
        } catch (e: Throwable) { // the call must always be answered; the pages stay for the next launch
            handed.remove(flow)
            call?.reject("failed: ${e.message ?: e.javaClass.simpleName}", "failed")
        }
    }

    /** { flow, index } -> { jpeg: base64 } of one page of a flow handed over */
    @PluginMethod
    fun page(call: PluginCall) {
        val flow = call.getString("flow")
        val i = call.getInt("index") ?: -1
        if (!ScanFiles.validFlow(flow)) { call.reject("EINVAL: not a scan flow", "EINVAL"); return }
        io.execute {
            try {
                val p = ScanFiles.readDone(context.cacheDir, flow!!)?.getOrNull(i) ?: run { call.reject("ENOENT: no page $i in $flow", "ENOENT"); return@execute }
                call.resolve(JSObject().put("jpeg", Base64.encodeToString(ScanFiles.readCapped(p.file, ScanFiles.PHOTO_MAX), Base64.NO_WRAP)))
            } catch (e: Throwable) { // OutOfMemoryError too; the page stays on disk
                call.reject("failed: ${e.message ?: e.javaClass.simpleName}", "failed")
            }
        }
    }

    /** { flow }: the page has the flow's pages; its folder goes */
    @PluginMethod
    fun release(call: PluginCall) {
        val flow = call.getString("flow")
        if (!ScanFiles.validFlow(flow)) { call.reject("EINVAL: not a scan flow", "EINVAL"); return }
        io.execute {
            ScanFiles.clear(context.cacheDir, flow!!)
            handed.remove(flow)
            call.resolve()
        }
    }

    /**
     * Debug builds only. { photos?: [names in filesDir/test-docs, or absolute paths inside filesDir], noCamera?: bool,
     * standIn?: name }: the next captures take these photos instead of opening the camera, one each (the emulator
     * test's way past the camera); noCamera makes the camera app look missing; once the photos have run out, standIn
     * sends the capture to the debug build's stand-in camera (src/debug ScanStandInCamera, a process of its own), which
     * writes that photo when told to take one. -> { queued, dir, running }
     */
    @PluginMethod
    fun testHook(call: PluginCall) {
        if (!BuildConfig.DEBUG) { call.reject("EPERM: not available in release builds", "EPERM"); return }
        val root = context.filesDir.canonicalFile
        val list = ArrayList<File>()
        val photo = { s: String -> (if (s.startsWith("/")) File(s) else File(File(context.filesDir, "test-docs"), s)).canonicalFile.takeIf { it.path.startsWith(root.path + "/") && it.isFile } }
        val a = call.getArray("photos")
        for (i in 0 until (a?.length() ?: 0)) {
            val s = a!!.getString(i)
            list.add(photo(s) ?: run { call.reject("ENOENT: no such photo: $s", "ENOENT"); return })
        }
        val standIn = call.getString("standIn")?.let { s -> photo(s) ?: run { call.reject("ENOENT: no such photo: $s", "ENOENT"); return } }
        ScanTest.set(list, call.getBoolean("noCamera", false) == true, standIn)
        call.resolve(JSObject().put("queued", ScanTest.queued).put("dir", ScanFiles.root(context.cacheDir).path).put("running", ScanActivity.runningFlow != null))
    }
}
