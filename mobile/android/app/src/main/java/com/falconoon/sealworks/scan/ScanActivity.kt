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

/** A flattened page in the strip; its thumbnail may come later (a flow brought back after a process death). */
internal class ScanPage(val file: File, val w: Int, val h: Int, thumb: ImageBitmap? = null) {
    var thumb by mutableStateOf(thumb)
}

/** The photo being fixed: the file the camera wrote, its upright size, a screen-sized upright copy and that copy as a JPEG (for the preview). */
internal class ScanShot(val file: File, val w: Int, val h: Int, val shown: Bitmap, val small: ByteArray, val found: Boolean)

internal enum class ScanMessage { NoCamera, Failed, TooBig }

/** What the scan screen draws; changed on the main thread only. */
internal class ScanModel {
    val pages = mutableStateListOf<ScanPage>()
    var shot by mutableStateOf<ScanShot?>(null)
    /** the corners, in the upright photo's pixels (ScanGeometry) */
    var quad by mutableStateOf<List<P>>(emptyList())
    /** the picture's quarter turns clockwise; the page comes out turned the same way */
    var turns by mutableIntStateOf(0)
    /** how the page looks (sw-ocr's page looks); kept for the next page */
    var look by mutableStateOf(ScanLook.ORIGINAL)
    /** a corner was moved on this photo (the "not found" note goes) */
    var touched by mutableStateOf(false)
    /** what the screen is busy with (its words), or null */
    var busy by mutableStateOf<String?>(null)
    var message by mutableStateOf<ScanMessage?>(null)
    var askDiscard by mutableStateOf(false)
    /** the pages the done button counts: the strip and the photo being fixed */
    val count: Int get() = pages.size + if (shot != null) 1 else 0

    /** the flow is coming back after a process death and the photo being fixed is still being read from disk */
    var restoring = false
        private set
    private var held: (() -> Unit)? = null

    /**
     * After a process death: the strip's pages at once (their thumbnails come later), so the count is right before
     * anything else happens; the photo being fixed follows with [endRestore].
     */
    fun beginRestore(restored: List<ScanPage>) {
        pages.addAll(restored)
        restoring = true
    }

    /**
     * The camera is back: [handle] runs now, or once the flow is back whole. The camera's answer reaches a recreated
     * screen before the photo being fixed is read back: a retake must replace that photo (not be replaced by it), and a
     * cancel must count it (and not throw the flow away).
     */
    fun cameraBack(handle: () -> Unit) {
        if (restoring) held = handle else handle()
    }

    /** the photo being fixed is back ([s] null: there was none, or it couldn't be read); a held camera answer runs now */
    fun endRestore(s: ScanShot?, q: List<P>, t: Int) {
        if (s != null && q.size == 4) {
            shot = s
            quad = q
            turns = t
            touched = true
        }
        restoring = false
        held?.let { held = null; it() }
    }
}

/**
 * Scan with the camera (docs/superpowers/specs/2026-12-16-scan-camera-design.md): the system camera takes a photo
 * (ACTION_IMAGE_CAPTURE into the flow's folder, cacheDir/scan/<flow>/, through the app's FileProvider, write-only for
 * that capture; no camera permission, no camera code of our own), sw-ocr finds the paper's corners, the person fixes
 * them, picks 원본 or 문서, and takes the next page or is done. Started by SealworksScanPlugin; answers RESULT_OK with
 * the flow ([EXTRA_FLOW]: its folder holds the flattened pages and their list, ScanFiles.writeDone) or RESULT_CANCELED
 * (the folder is gone). Handles its own configuration changes (turning, folding, dark mode), so only a process death
 * recreates it: then the files named in its saved state bring the flow back, and the camera's answer waits for them.
 */
class ScanActivity : ComponentActivity() {
    private val model = ScanModel()
    private lateinit var strings: ScanStrings
    private lateinit var camera: ActivityResultLauncher<Intent>
    /** the file the camera is writing now */
    private var pending: File? = null
    /** this flow's id: its files are in cacheDir/scan/<flow>/ */
    private lateinit var flow: String

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        flow = savedInstanceState?.getString(SAVED_FLOW)?.takeIf(ScanFiles::validFlow) ?: ScanFiles.newFlow()
        runningFlow = flow
        strings = ScanStrings.of(SealworksSystemPlugin.lang(this))
        camera = registerForActivityResult(ActivityResultContracts.StartActivityForResult()) { r ->
            val ok = r.resultCode == Activity.RESULT_OK
            model.cameraBack { shot(ok) }
        }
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
                    override fun look(look: ScanLook) { model.look = look; log("look $look") }
                    override fun moved(i: Int) { model.touched = true; log("corner $i ${model.quad.joinToString(" ") { "${it.x.toInt()},${it.y.toInt()}" }}") }
                    override fun retake() = capture()
                    override fun next() = flatten { capture() }
                    override fun done() = flatten { finishWithPages() }
                    override fun delete(i: Int) {
                        val p = model.pages.getOrNull(i) ?: return
                        model.pages.removeAt(i)
                        ScanFiles.drop(cacheDir, flow, p.file)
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
        if (isFinishing && runningFlow == flow) runningFlow = null
    }

    /** Back and the close button: nothing taken goes at once; pages taken are asked about first. */
    private fun back() {
        if (model.busy != null && model.count == 0) return
        if (model.count == 0) cancel() else model.askDiscard = true
    }

    /* ---------------- the camera ---------------- */

    private fun capture() {
        if (model.busy != null) return
        val f = ScanFiles.fresh(cacheDir, flow, "shot")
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
        val uri = uriOf(f)
        // the camera app writes the photo; it has no need to read it (and the grant is taken back when it answers)
        val i = Intent(MediaStore.ACTION_IMAGE_CAPTURE)
            .putExtra(MediaStore.EXTRA_OUTPUT, uri)
            .addFlags(Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
        i.clipData = ClipData.newRawUri("", uri)
        // debug builds: the emulator test's stand-in camera (src/debug, a process of its own) instead of the system's
        if (BuildConfig.DEBUG) ScanTest.standIn?.let { i.setClassName(this, STAND_IN).putExtra("sealworks.test.photo", it.path) }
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

    private fun uriOf(f: File) = FileProvider.getUriForFile(this, "$packageName.fileprovider", f)

    /** the camera is back: [ok] with a photo in [pending], or cancelled (the photo being fixed, if any, stays) */
    private fun shot(ok: Boolean) {
        val f = pending ?: return
        pending = null
        // whatever the camera app was granted on the photo's file ends with its answer
        try { revokeUriPermission(uriOf(f), Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION) }
        catch (e: Exception) { log("revoke: ${e.message}") }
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
                    val found = ScanGeometry.parseFound(ScanNative.nativeFindPaper(ScanFiles.readCapped(f, ScanFiles.PHOTO_MAX))) ?: throw RuntimeException("failed: no size")
                    val shown = ScanImages.shown(f) ?: throw RuntimeException("failed: not a picture")
                    // the screen's copy is turned upright by ExifInterface, Rust's by the image crate: they must agree
                    if (!ScanGeometry.sameShape(found.width, found.height, shown.width, shown.height)) {
                        shown.recycle()
                        throw RuntimeException("failed: the photo's orientation is unclear (${found.width}x${found.height} read, ${shown.width}x${shown.height} shown)")
                    }
                    log("found ${found.width}x${found.height} quad=${found.quad?.joinToString(" ") { "${it.x.toInt()},${it.y.toInt()}" } ?: "none"} in ${System.currentTimeMillis() - t0} ms")
                    Result.success(found to ScanShot(f, found.width, found.height, shown, ScanImages.jpeg(shown, 85), found.quad != null))
                } catch (e: Throwable) { // OutOfMemoryError too
                    log("find failed: ${e.message}")
                    Result.failure(e)
                }
            }
            model.busy = null
            val (found, s) = loaded.getOrElse { e ->
                f.delete()
                model.message = if (e is ScanFiles.TooBig) ScanMessage.TooBig else ScanMessage.Failed
                return@launch
            }
            model.shot?.let { ScanFiles.drop(cacheDir, flow, it.file) } // a retake replaces the photo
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
        val look = model.look
        val turns = model.turns
        model.busy = strings.flattening
        lifecycleScope.launch {
            val page = withContext(Dispatchers.Default) {
                try {
                    val t0 = System.currentTimeMillis()
                    val out = ScanNative.nativeFlattenLook(ScanFiles.readCapped(s.file, ScanFiles.PHOTO_MAX), quad, look.code, 0, 0, ScanNative.MAX_SIDE)
                    val f = ScanFiles.fresh(cacheDir, flow, "page")
                    f.writeBytes(out)
                    val (w, h) = ScanImages.size(out)
                    log("page ${w}x${h} look=$look turns=$turns ${out.size} bytes in ${System.currentTimeMillis() - t0} ms")
                    ScanPage(f, w, h, ScanImages.thumb(f)?.asImageBitmap())
                } catch (e: Throwable) {
                    log("flatten failed: ${e.message}")
                    null
                }
            }
            model.busy = null
            if (page == null) { model.message = ScanMessage.Failed; return@launch }
            model.pages.add(page)
            ScanFiles.drop(cacheDir, flow, s.file)
            model.shot = null
            model.quad = emptyList()
            model.turns = 0
            then()
        }
    }

    private fun finishWithPages() {
        val list = model.pages.toList()
        // the page list beside the pages: the plugin hands them over from it, now or (the page gone) at the next launch
        try { ScanFiles.writeDone(cacheDir, flow, list.map { ScanFiles.Page(it.file, it.w, it.h) }) }
        catch (e: Exception) { log("done failed: ${e.message}"); model.message = ScanMessage.Failed; return }
        log("done, ${list.size} pages")
        setResult(Activity.RESULT_OK, Intent().putExtra(EXTRA_FLOW, flow))
        finish()
    }

    private fun cancel() {
        log("cancelled")
        ScanFiles.clear(cacheDir, flow)
        setResult(Activity.RESULT_CANCELED)
        finish()
    }

    /* ---------------- process death ---------------- */

    override fun onSaveInstanceState(out: Bundle) {
        super.onSaveInstanceState(out)
        out.putString(SAVED_FLOW, flow)
        out.putStringArray(SAVED_PAGES, model.pages.map { it.file.path }.toTypedArray())
        out.putIntArray(SAVED_W, model.pages.map { it.w }.toIntArray())
        out.putIntArray(SAVED_H, model.pages.map { it.h }.toIntArray())
        model.shot?.let { s ->
            out.putString(SAVED_SHOT, s.file.path)
            out.putIntArray(SAVED_SHOT_SIZE, intArrayOf(s.w, s.h))
            out.putFloatArray(SAVED_QUAD, model.quad.flatMap { listOf(it.x, it.y) }.toFloatArray())
            out.putBoolean(SAVED_FOUND, s.found)
        }
        out.putInt(SAVED_TURNS, model.turns)
        out.putInt(SAVED_LOOK, model.look.code)
        pending?.let { out.putString(SAVED_PENDING, it.path) }
    }

    /**
     * The flow after a process death. The camera's answer (if it was up) reaches the screen right after this, before
     * anything read off the main thread is back: the pages go into the strip now (their thumbnails follow), and the
     * answer waits (ScanModel.cameraBack) until the photo being fixed is back too.
     */
    private fun restore(b: Bundle) {
        pending = ScanFiles.inside(cacheDir, flow, b.getString(SAVED_PENDING))
        model.look = ScanLook.restore(if (b.containsKey(SAVED_LOOK)) b.getInt(SAVED_LOOK) else null, b.getBoolean(SAVED_CLEAN))
        val paths = b.getStringArray(SAVED_PAGES).orEmpty()
        val ws = b.getIntArray(SAVED_W) ?: IntArray(0)
        val hs = b.getIntArray(SAVED_H) ?: IntArray(0)
        val pages = paths.indices.mapNotNull { i ->
            val f = ScanFiles.inside(cacheDir, flow, paths[i])?.takeIf { it.isFile } ?: return@mapNotNull null
            ScanPage(f, ws.getOrElse(i) { 0 }, hs.getOrElse(i) { 0 })
        }
        model.beginRestore(pages)
        val shotFile = ScanFiles.inside(cacheDir, flow, b.getString(SAVED_SHOT))?.takeIf { it.isFile }
        val size = b.getIntArray(SAVED_SHOT_SIZE)?.takeIf { it.size == 2 }
        val q = b.getFloatArray(SAVED_QUAD)?.takeIf { it.size == 8 }
        val turns = b.getInt(SAVED_TURNS)
        val found = b.getBoolean(SAVED_FOUND)
        if (shotFile != null) model.busy = strings.finding
        lifecycleScope.launch {
            val shot = if (shotFile != null && size != null && q != null) withContext(Dispatchers.Default) {
                try {
                    ScanImages.shown(shotFile)?.let { b ->
                        if (ScanGeometry.sameShape(size[0], size[1], b.width, b.height)) ScanShot(shotFile, size[0], size[1], b, ScanImages.jpeg(b, 85), found)
                        else { b.recycle(); null }
                    }
                } catch (e: Throwable) { null }
            } else null
            if (shot == null) ScanFiles.drop(cacheDir, flow, shotFile)
            if (model.busy == strings.finding) model.busy = null
            log("restored ${pages.size} pages${if (shot != null) " and a photo" else ""}")
            model.endRestore(shot, q?.let { List(4) { i -> P(it[i * 2], it[i * 2 + 1]) } }.orEmpty(), turns)
            // the strip's thumbnails, last
            val thumbs = withContext(Dispatchers.Default) { pages.map { p -> try { ScanImages.thumb(p.file)?.asImageBitmap() } catch (e: Throwable) { null } } }
            pages.forEachIndexed { i, p -> p.thumb = thumbs[i] }
        }
    }

    private fun log(s: String) = Log.i(TAG, s)

    companion object {
        /** the result: the flow whose folder holds the pages and their list */
        const val EXTRA_FLOW = "sealworks.scan.flow"
        private const val SAVED_FLOW = "sealworks.scan.flow"
        private const val SAVED_PAGES = "sealworks.scan.pages"
        private const val SAVED_W = "sealworks.scan.w"
        private const val SAVED_H = "sealworks.scan.h"
        private const val SAVED_SHOT = "sealworks.scan.shot"
        private const val SAVED_SHOT_SIZE = "sealworks.scan.shotSize"
        private const val SAVED_QUAD = "sealworks.scan.quad"
        private const val SAVED_FOUND = "sealworks.scan.found"
        private const val SAVED_TURNS = "sealworks.scan.turns"
        private const val SAVED_LOOK = "sealworks.scan.look"
        private const val SAVED_CLEAN = "sealworks.scan.clean" // read only, by older saves
        private const val SAVED_PENDING = "sealworks.scan.pending"
        internal const val TAG = "SealworksScan"
        /** debug builds: src/debug's stand-in camera */
        private const val STAND_IN = "com.falconoon.sealworks.scan.ScanStandInCamera"

        /** the scan flow open in this process (its files are in use: the plugin doesn't sweep them on load), or null */
        @Volatile internal var runningFlow: String? = null
    }
}

/**
 * Debug builds only: photos the emulator test hands over instead of the camera (SealworksScanPlugin.testHook), a
 * switch that makes the camera look missing, and the stand-in camera's photo.
 */
internal object ScanTest {
    private val photos = java.util.Collections.synchronizedList(ArrayList<File>())
    @Volatile var noCamera = false
    /** the photo the stand-in camera (src/debug ScanStandInCamera) writes when the photos above have run out */
    @Volatile var standIn: File? = null

    fun set(list: List<File>, noCam: Boolean, standInPhoto: File? = null) {
        synchronized(photos) { photos.clear(); photos.addAll(list) }
        noCamera = noCam
        standIn = standInPhoto
    }

    fun next(): File? = if (!BuildConfig.DEBUG) null else synchronized(photos) { if (photos.isEmpty()) null else photos.removeAt(0) }

    val queued: Int get() = photos.size
}
