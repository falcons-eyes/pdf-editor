package com.falconoon.sealworks.scan

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import android.provider.MediaStore
import android.util.Log
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.result.ActivityResultLauncher
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.core.content.FileProvider
import androidx.core.view.WindowCompat
import androidx.lifecycle.lifecycleScope
import com.falconoon.sealworks.BuildConfig
import com.falconoon.sealworks.frame.FrameTheme
import com.falconoon.sealworks.plugins.SealworksSystemPlugin
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** A flattened page in the strip. */
internal class ScanPage(val file: File, val w: Int, val h: Int, val thumb: ImageBitmap?)

/** The photo being fixed: the file the camera wrote, its upright size, a screen-sized upright copy and that copy as a JPEG (for the preview). */
internal class ScanShot(val file: File, val w: Int, val h: Int, val shown: Bitmap, val small: ByteArray, val found: Boolean)

internal enum class ScanMessage { NoCamera, Failed }

/** What the scan screen draws; changed on the main thread only. */
internal class ScanModel {
    val pages = mutableStateListOf<ScanPage>()
    var shot by mutableStateOf<ScanShot?>(null)
    /** the corners, in the upright photo's pixels (ScanGeometry) */
    var quad by mutableStateOf<List<P>>(emptyList())
    /** the picture's quarter turns clockwise; the page comes out turned the same way */
    var turns by mutableIntStateOf(0)
    /** 문서 (sw-ocr's clean_scan) rather than 원본; kept for the next page */
    var clean by mutableStateOf(false)
    /** a corner was moved on this photo (the "not found" note goes) */
    var touched by mutableStateOf(false)
    /** what the screen is busy with (its words), or null */
    var busy by mutableStateOf<String?>(null)
    var message by mutableStateOf<ScanMessage?>(null)
    var askDiscard by mutableStateOf(false)
    /** the pages the done button counts: the strip and the photo being fixed */
    val count: Int get() = pages.size + if (shot != null) 1 else 0
}

/**
 * Scan with the camera (docs/superpowers/specs/2026-12-16-scan-camera-design.md): the system camera takes a photo
 * (ACTION_IMAGE_CAPTURE into cacheDir/scan through the app's FileProvider; no camera permission, no camera code of
 * our own), sw-ocr finds the paper's corners, the person fixes them, picks 원본 or 문서, and takes the next page or is
 * done. Started by SealworksScanPlugin; answers RESULT_OK with the flattened pages' files ([EXTRA_PAGES], [EXTRA_W],
 * [EXTRA_H]) or RESULT_CANCELED. Handles its own configuration changes (turning, folding, dark mode), so only a
 * process death recreates it: then the files named in its saved state bring the flow back.
 */
class ScanActivity : ComponentActivity() {
    private val model = ScanModel()
    private lateinit var strings: ScanStrings
    private lateinit var camera: ActivityResultLauncher<Intent>
    /** the file the camera is writing now */
    private var pending: File? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        running = true
        strings = ScanStrings.of(SealworksSystemPlugin.lang(this))
        camera = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { r -> shot(r.resultCode == Activity.RESULT_OK) }
        // edge to edge like the frame (MainActivity.hostFrame): FrameTheme sets the bars' icons for light or dark
        WindowCompat.setDecorFitsSystemWindows(window, false)
        @Suppress("DEPRECATION") window.statusBarColor = Color.TRANSPARENT
        @Suppress("DEPRECATION") window.navigationBarColor = Color.TRANSPARENT
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            window.isNavigationBarContrastEnforced = false
            window.isStatusBarContrastEnforced = false
        }
        setContent {
            FrameTheme {
                ScanScreen(model, strings, object : ScanActions {
                    override fun close() = back()
                    override fun rotate() { model.turns = (model.turns + 1) % 4; log("turns ${model.turns}") }
                    override fun look(clean: Boolean) { model.clean = clean; log("clean $clean") }
                    override fun moved(i: Int) { model.touched = true; log("corner $i ${model.quad.joinToString(" ") { "${it.x.toInt()},${it.y.toInt()}" }}") }
                    override fun retake() = capture()
                    override fun next() = flatten { capture() }
                    override fun done() = flatten { finishWithPages() }
                    override fun delete(i: Int) {
                        val p = model.pages.getOrNull(i) ?: return
                        model.pages.removeAt(i)
                        ScanFiles.drop(cacheDir, p.file)
                        log("deleted page ${i + 1}, ${model.count} left")
                    }
                    override fun messageSeen() {
                        val m = model.message
                        model.message = null
                        // no camera and nothing taken: there is nothing to stay for
                        if (m == ScanMessage.NoCamera && model.count == 0) cancel()
                    }
                    override fun discard() { model.askDiscard = false; cancel() }
                    override fun keep() { model.askDiscard = false }
                })
            }
        }
        if (savedInstanceState == null) capture() else restore(savedInstanceState)
    }

    override fun onDestroy() {
        super.onDestroy()
        if (isFinishing) running = false
    }

    /** Back and the close button: nothing taken goes at once; pages taken are asked about first. */
    private fun back() {
        if (model.busy != null && model.count == 0) return
        if (model.count == 0) cancel() else model.askDiscard = true
    }

    /* ---------------- the camera ---------------- */

    private fun capture() {
        if (model.busy != null) return
        val f = ScanFiles.fresh(cacheDir, "shot")
        pending = f
        // debug builds: the emulator test hands over a photo instead of a camera (SealworksScanPlugin.testHook)
        if (BuildConfig.DEBUG) {
            if (ScanTest.noCamera) { noCamera(f); return }
            ScanTest.next()?.let { src ->
                log("test photo ${src.name}")
                src.copyTo(f, overwrite = true)
                shot(true)
                return
            }
        }
        val uri = FileProvider.getUriForFile(this, "$packageName.fileprovider", f)
        val i = Intent(MediaStore.ACTION_IMAGE_CAPTURE)
            .putExtra(MediaStore.EXTRA_OUTPUT, uri)
            .addFlags(Intent.FLAG_GRANT_WRITE_URI_PERMISSION or Intent.FLAG_GRANT_READ_URI_PERMISSION)
        i.clipData = ClipData.newRawUri("", uri)
        if (model.shot == null) model.busy = strings.opening
        try { camera.launch(i) } catch (e: ActivityNotFoundException) { noCamera(f) }
    }

    private fun noCamera(f: File) {
        f.delete()
        pending = null
        model.busy = null
        model.message = ScanMessage.NoCamera
        log("no camera app")
    }

    /** the camera is back: [ok] with a photo in [pending], or cancelled (the photo being fixed, if any, stays) */
    private fun shot(ok: Boolean) {
        val f = pending ?: return
        pending = null
        if (model.busy == strings.opening) model.busy = null
        if (!ok || !f.isFile || f.length() == 0L) {
            f.delete()
            log("camera cancelled")
            if (model.count == 0) cancel()
            return
        }
        model.busy = strings.finding
        lifecycleScope.launch {
            val loaded = withContext(Dispatchers.Default) {
                try {
                    val t0 = System.currentTimeMillis()
                    val found = ScanGeometry.parseFound(ScanNative.nativeFindPaper(f.readBytes())) ?: throw RuntimeException("failed: no size")
                    val shown = ScanImages.shown(f) ?: throw RuntimeException("failed: not a picture")
                    log("found ${found.width}x${found.height} quad=${found.quad?.joinToString(" ") { "${it.x.toInt()},${it.y.toInt()}" } ?: "none"} in ${System.currentTimeMillis() - t0} ms")
                    found to ScanShot(f, found.width, found.height, shown, ScanImages.jpeg(shown, 85), found.quad != null)
                } catch (e: Throwable) { // OutOfMemoryError too
                    log("find failed: ${e.message}")
                    null
                }
            }
            model.busy = null
            if (loaded == null) {
                f.delete()
                model.message = ScanMessage.Failed
                return@launch
            }
            val (found, s) = loaded
            model.shot?.let { ScanFiles.drop(cacheDir, it.file) } // a retake replaces the photo
            model.shot = s
            model.quad = found.quad ?: ScanGeometry.inset(found.width, found.height)
            model.turns = 0
            model.touched = false
        }
    }

    /* ---------------- flattening ---------------- */

    /** flattens the photo being fixed into a page of the strip, then runs [then] (at once when there is no photo) */
    private fun flatten(then: () -> Unit) {
        if (model.busy != null) return
        val s = model.shot ?: return then()
        val quad = ScanGeometry.flatTurned(model.quad, model.turns)
        val clean = model.clean
        val turns = model.turns
        model.busy = strings.flattening
        lifecycleScope.launch {
            val page = withContext(Dispatchers.Default) {
                try {
                    val t0 = System.currentTimeMillis()
                    val out = ScanNative.nativeFlatten(s.file.readBytes(), quad, clean, ScanNative.MAX_SIDE)
                    val f = ScanFiles.fresh(cacheDir, "page")
                    f.writeBytes(out)
                    val (w, h) = ScanImages.size(out)
                    log("page ${w}x${h} clean=$clean turns=$turns ${out.size} bytes in ${System.currentTimeMillis() - t0} ms")
                    ScanPage(f, w, h, ScanImages.thumb(f)?.asImageBitmap())
                } catch (e: Throwable) {
                    log("flatten failed: ${e.message}")
                    null
                }
            }
            model.busy = null
            if (page == null) { model.message = ScanMessage.Failed; return@launch }
            model.pages.add(page)
            ScanFiles.drop(cacheDir, s.file)
            model.shot = null
            model.quad = emptyList()
            model.turns = 0
            then()
        }
    }

    private fun finishWithPages() {
        val list = model.pages.toList()
        log("done, ${list.size} pages")
        setResult(Activity.RESULT_OK, Intent()
            .putExtra(EXTRA_PAGES, list.map { it.file.path }.toTypedArray())
            .putExtra(EXTRA_W, list.map { it.w }.toIntArray())
            .putExtra(EXTRA_H, list.map { it.h }.toIntArray()))
        finish()
    }

    private fun cancel() {
        log("cancelled")
        ScanFiles.clear(cacheDir)
        setResult(Activity.RESULT_CANCELED)
        finish()
    }

    /* ---------------- process death ---------------- */

    override fun onSaveInstanceState(out: Bundle) {
        super.onSaveInstanceState(out)
        out.putStringArray(EXTRA_PAGES, model.pages.map { it.file.path }.toTypedArray())
        out.putIntArray(EXTRA_W, model.pages.map { it.w }.toIntArray())
        out.putIntArray(EXTRA_H, model.pages.map { it.h }.toIntArray())
        model.shot?.let { s ->
            out.putString(SAVED_SHOT, s.file.path)
            out.putIntArray(SAVED_SHOT_SIZE, intArrayOf(s.w, s.h))
            out.putFloatArray(SAVED_QUAD, model.quad.flatMap { listOf(it.x, it.y) }.toFloatArray())
            out.putBoolean(SAVED_FOUND, s.found)
        }
        out.putInt(SAVED_TURNS, model.turns)
        out.putBoolean(SAVED_CLEAN, model.clean)
        pending?.let { out.putString(SAVED_PENDING, it.path) }
    }

    private fun restore(b: Bundle) {
        pending = ScanFiles.inside(cacheDir, b.getString(SAVED_PENDING))
        model.clean = b.getBoolean(SAVED_CLEAN)
        val paths = b.getStringArray(EXTRA_PAGES).orEmpty()
        val ws = b.getIntArray(EXTRA_W) ?: IntArray(0)
        val hs = b.getIntArray(EXTRA_H) ?: IntArray(0)
        val shotFile = ScanFiles.inside(cacheDir, b.getString(SAVED_SHOT))
        val size = b.getIntArray(SAVED_SHOT_SIZE)
        val q = b.getFloatArray(SAVED_QUAD)
        val turns = b.getInt(SAVED_TURNS)
        val found = b.getBoolean(SAVED_FOUND)
        lifecycleScope.launch {
            val (pages, shot) = withContext(Dispatchers.Default) {
                val pages = paths.indices.mapNotNull { i ->
                    val f = ScanFiles.inside(cacheDir, paths[i])?.takeIf { it.isFile } ?: return@mapNotNull null
                    ScanPage(f, ws.getOrElse(i) { 0 }, hs.getOrElse(i) { 0 }, ScanImages.thumb(f)?.asImageBitmap())
                }
                val shot = if (shotFile?.isFile == true && size != null && size.size == 2) try {
                    ScanImages.shown(shotFile)?.let { ScanShot(shotFile, size[0], size[1], it, ScanImages.jpeg(it, 85), found) }
                } catch (e: Throwable) { null } else null
                pages to shot
            }
            model.pages.addAll(pages)
            if (shot != null && q != null && q.size == 8) {
                model.shot = shot
                model.quad = List(4) { P(q[it * 2], q[it * 2 + 1]) }
                model.turns = turns
                model.touched = true
            }
            log("restored ${pages.size} pages${if (shot != null) " and a photo" else ""}")
        }
    }

    private fun log(s: String) = Log.i(TAG, s)

    companion object {
        const val EXTRA_PAGES = "sealworks.scan.pages"
        const val EXTRA_W = "sealworks.scan.w"
        const val EXTRA_H = "sealworks.scan.h"
        private const val SAVED_SHOT = "sealworks.scan.shot"
        private const val SAVED_SHOT_SIZE = "sealworks.scan.shotSize"
        private const val SAVED_QUAD = "sealworks.scan.quad"
        private const val SAVED_FOUND = "sealworks.scan.found"
        private const val SAVED_TURNS = "sealworks.scan.turns"
        private const val SAVED_CLEAN = "sealworks.scan.clean"
        private const val SAVED_PENDING = "sealworks.scan.pending"
        internal const val TAG = "SealworksScan"

        /** a scan flow is open in this process: its files are in use (the plugin doesn't sweep them on load) */
        @Volatile internal var running = false
    }
}

/**
 * Debug builds only: photos the emulator test hands over instead of the camera (SealworksScanPlugin.testHook), and a
 * switch that makes the camera look missing.
 */
internal object ScanTest {
    private val photos = java.util.Collections.synchronizedList(ArrayList<File>())
    @Volatile var noCamera = false

    fun set(list: List<File>, noCam: Boolean) {
        synchronized(photos) { photos.clear(); photos.addAll(list) }
        noCamera = noCam
    }

    fun next(): File? = if (!BuildConfig.DEBUG) null else synchronized(photos) { if (photos.isEmpty()) null else photos.removeAt(0) }

    val queued: Int get() = photos.size
}
