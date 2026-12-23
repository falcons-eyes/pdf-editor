package com.falconoon.sealworks.scan

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Color
import android.media.MediaActionSound
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.SystemClock
import android.provider.Settings
import android.util.Log
import android.view.Display
import android.view.HapticFeedbackConstants
import android.view.KeyEvent
import android.view.Surface
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.ui.graphics.asImageBitmap
import androidx.core.view.WindowCompat
import androidx.lifecycle.lifecycleScope
import com.falconoon.sealworks.BuildConfig
import com.falconoon.sealworks.frame.FrameTheme
import com.falconoon.sealworks.plugins.SealworksSystemPlugin
import java.io.File
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * Scan with the camera (docs/superpowers/specs/2026-12-22-easy-flow-design.md, part A): our own camera screen (ScanCamera)
 * finds the paper live and takes the photo by itself, page after page; behind it, in order, sw-ocr finds the corners in
 * each full photo and flattens it; 완료 opens the check, where every page can still be changed, and 이대로 쓰기 hands
 * the pages over. What happens when is ScanModel's and LiveTracker's (pure); this holds the camera, the files, the
 * permission and the background work to them.
 *
 * Started by SealworksScanPlugin; answers RESULT_OK with the flow ([EXTRA_FLOW]: its folder holds the flattened pages and
 * their list, ScanFiles.writeDone) or RESULT_CANCELED (the folder is gone). Handles its own configuration changes
 * (turning, folding, dark mode), so only a process death recreates it: then its state (ScanModel.save) and the files in
 * the flow's folder bring the pages back. The state is written there whenever the screen isn't in front, since the
 * system also closes it for good while its pages still matter: MainActivity is singleTask, so the launcher's icon or a
 * PDF from another app clears everything above it. The plugin then opens the same flow again (ScanReturn), with
 * [EXTRA_FLOW] in the intent.
 */
class ScanActivity : ComponentActivity() {
    private val model = ScanModel()
    private lateinit var strings: ScanStrings
    /** this flow's id: its files are in cacheDir/scan/<flow>/ */
    private lateinit var flow: String
    private lateinit var prefs: ScanPrefs

    private lateinit var camera: ScanCamera
    private val live = LiveTracker()
    /** the camera's sensor, as mounted (degrees) */
    private var sensor = 90
    /** a photo was asked for and hasn't come (or failed) yet, and the outline it was asked for by */
    private var shooting = false
    private var shotBy: List<P>? = null
    /** that photo, to the model: it knows which page it takes the place of */
    private var shot: ScanComing? = null
    /** the person is done with the flow (used or thrown away): no state is kept */
    private var ended = false
    private var inFront = false
    /** 완료 was tapped meanwhile */
    private var doneAfter = false
    private var sound: MediaActionSound? = null

    /** photos are written, and pictures copied in, one after another: pages come in the order taken */
    private val writing: CoroutineDispatcher = Dispatchers.IO.limitedParallelism(1)
    private var working = false

    /* the permission's question: whether the system would explain it before, and when it was asked by the button */
    private var rationale = false
    private var askedAt = 0L
    private val permission = registerForActivityResult(ActivityResultContracts.RequestPermission()) { ok -> asked(ok) }
    private val picker = registerForActivityResult(ActivityResultContracts.PickMultipleVisualMedia(PICK_MOST)) { picked(it) }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        flow = (savedInstanceState?.getString(SAVED_FLOW) ?: intent.getStringExtra(EXTRA_FLOW))?.takeIf(ScanFiles::validFlow) ?: ScanFiles.newFlow()
        runningFlow = flow
        owner = this
        val state = ScanFiles.readState(cacheDir, flow) ?: savedInstanceState?.getString(SAVED)
        val back = savedInstanceState != null || state != null
        strings = ScanStrings.of(SealworksSystemPlugin.lang(this))
        prefs = ScanPrefs(noBackupFilesDir)
        model.look = ScanLook.of(prefs.look)
        model.auto = prefs.auto; live.auto = prefs.auto
        model.dropped = { f -> lifecycleScope.launch(writing) { ScanFiles.drop(cacheDir, flow, f) } }
        camera = ScanCamera(applicationContext, ::rotation, heard)
        // edge to edge like the frame (MainActivity.hostFrame): ScanScreen sets the bars' icons for each step
        WindowCompat.setDecorFitsSystemWindows(window, false)
        @Suppress("DEPRECATION") window.statusBarColor = Color.TRANSPARENT
        @Suppress("DEPRECATION") window.navigationBarColor = Color.TRANSPARENT
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            window.isNavigationBarContrastEnforced = false
            window.isStatusBarContrastEnforced = false
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && MediaActionSound.mustPlayShutterSound())
            sound = MediaActionSound().apply { load(MediaActionSound.SHUTTER_CLICK) } // where the law wants to hear it
        state?.let { model.restore(it, cacheDir, flow); log("restored ${model.pages.size} pages"); thumbs() }
        setContent { FrameTheme { ScanScreen(model, strings, actions) } }
        when {
            BuildConfig.DEBUG && ScanTest.noCamera -> model.camera = CameraState.None
            BuildConfig.DEBUG && ScanTest.active -> {
                model.camera = CameraState.Up
                if (!back) lifecycleScope.launch { delay(600); if (model.auto) shoot(byItself = true) }
            }
            allowed() -> {}
            savedInstanceState == null -> ask(byButton = false)
            else -> model.camera = CameraState.Refused // asked before the process died; the button asks again
        }
        work()
    }

    override fun onResume() {
        super.onResume()
        inFront = true
        if (testing) return
        if (allowed()) {
            // allowed in the settings meanwhile, or in trouble before: open it again
            if (model.camera != CameraState.Up) model.camera = CameraState.Opening
            camera.want(true)
        }
    }

    override fun onPause() {
        super.onPause()
        camera.want(false)
        shut()
        model.ring = 0f; model.outline = null
        inFront = false
        keep()
    }

    /** this screen still has the flow; false once it was opened again in another one (this one is being cleared away) */
    private val mine get() = owner === this

    /** the flow's state beside its files, while the screen may be closed at any moment */
    private fun keep() {
        if (inFront || ended || !mine) return
        try { ScanFiles.writeState(cacheDir, flow, if (model.pages.isEmpty()) null else model.save()) }
        catch (e: Exception) { log("state not written: ${e.message}") } // the one before stays, and the saved instance state
    }

    /** the camera closes with its surface or the screen: no shutter until it is up again */
    private fun shut() { if (!testing && model.camera == CameraState.Up) model.camera = CameraState.Opening }

    override fun onDestroy() {
        super.onDestroy()
        camera.release()
        sound?.release()
        if (mine) { owner = null; if (isFinishing) runningFlow = null }
    }

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        model.tall = CameraSizes.turns(sensor, rotation()) % 2 == 1
    }

    /** debug builds: the emulator test drives the flow with photos of its own (ScanTest) */
    private val testing get() = BuildConfig.DEBUG && (ScanTest.active || ScanTest.noCamera)

    /* ---------------- what the screens ask ---------------- */

    private val actions = object : ScanActions {
        override fun back() = this@ScanActivity.back()
        override fun shutter() = shoot(byItself = false)
        override fun torch() { model.torch = !model.torch; camera.torch(model.torch) }
        override fun auto(on: Boolean) { model.auto = on; live.auto = on; prefs.auto = on; log("auto $on") }
        override fun pick() {
            try { picker.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) }
            catch (e: Exception) { log("picker: ${e.message}"); model.message = ScanMessage.Failed }
        }
        override fun allow() = ask(byButton = true)
        override fun reopen() { model.camera = CameraState.Opening; camera.retry() }
        override fun surface(s: Surface?) { if (s == null) shut(); camera.surface(s) }
        override fun done() { if (shooting) doneAfter = true else { model.done(); opened(); work() } }
        override fun use() = this@ScanActivity.use()
        override fun more() { model.more(); opened() }
        override fun retake() { model.retake(); opened(); live.reset() }
        override fun fixCorners() = model.fixCorners()
        override fun setCorners(q: List<P>) { model.setCorners(q); log("corners ${q.joinToString(" ") { "${it.x.toInt()},${it.y.toInt()}" }}"); work() }
        override fun turn() { model.turn(); log("turns ${model.current?.turns}"); work() }
        override fun look(look: ScanLook) { model.chooseLook(look); prefs.look = look.code; log("look $look"); work() }
        override fun delete(p: ScanPage) { model.delete(p); log("deleted, ${model.pages.size} left"); opened(); work() }
        override fun show(i: Int) { model.show(i); work() }
        override fun discard() { model.askDiscard = false; cancel() }
        override fun keep() { model.askDiscard = false }
        override fun messageSeen() { model.message = null }
        override fun again() { model.again(); work() }
        override fun takeAgain() { if (model.step != ScanStep.Camera) model.more(); opened(); live.reset() }
    }

    private fun back() {
        when (model.back()) {
            ScanBack.Stay -> opened()
            ScanBack.Ask -> model.askDiscard = true
            ScanBack.Leave -> cancel()
        }
    }

    private fun shutterKey(code: Int) = (code == KeyEvent.KEYCODE_VOLUME_UP || code == KeyEvent.KEYCODE_VOLUME_DOWN) && model.volumeKeys

    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
        if (!shutterKey(keyCode)) return super.onKeyDown(keyCode, event)
        if (event.repeatCount == 0 && !model.askDiscard && model.message == null) shoot(byItself = false)
        return true
    }
    override fun onKeyUp(keyCode: Int, event: KeyEvent): Boolean = shutterKey(keyCode) || super.onKeyUp(keyCode, event)

    /* ---------------- the camera and its permission ---------------- */

    private fun allowed() = checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED

    /** the display's rotation in degrees (any thread) */
    private fun rotation(): Int {
        val d: Display? = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) display else @Suppress("DEPRECATION") windowManager.defaultDisplay
        return when (d?.rotation) { Surface.ROTATION_90 -> 90; Surface.ROTATION_180 -> 180; Surface.ROTATION_270 -> 270; else -> 0 }
    }

    private fun ask(byButton: Boolean) {
        rationale = shouldShowRequestPermissionRationale(Manifest.permission.CAMERA)
        askedAt = if (byButton) SystemClock.elapsedRealtime() else 0L
        permission.launch(Manifest.permission.CAMERA)
    }

    private fun asked(ok: Boolean) {
        log("camera ${if (ok) "allowed" else "refused"}")
        if (ok) { model.camera = CameraState.Opening; camera.want(true); return }
        model.camera = CameraState.Refused
        val again = shouldShowRequestPermissionRationale(Manifest.permission.CAMERA)
        if (askedAt != 0L && CameraAsk.toSettings(rationale, again, SystemClock.elapsedRealtime() - askedAt))
            try { startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null))) }
            catch (e: Exception) { log("settings: ${e.message}") }
    }

    /** the camera screen (or another step) opened: what the last one saw doesn't count any more, but the page shot last isn't taken again by itself */
    private fun opened() {
        live.back()
        model.ring = 0f; model.outline = null; model.line = LiveLine.Search
    }

    private val heard = object : ScanCamera.Listener {
        override fun known(sizes: CameraSizes, sensor: Int, torch: Boolean) {
            this@ScanActivity.sensor = sensor
            model.preview = sizes.preview
            model.hasTorch = torch
            model.tall = CameraSizes.turns(sensor, rotation()) % 2 == 1
        }
        override fun none() { log("no camera"); model.camera = CameraState.None }
        override fun up() { log("camera up ${model.preview}"); model.camera = CameraState.Up }
        override fun trouble(why: String) { log("camera trouble: $why"); if (allowed()) model.camera = CameraState.Trouble else model.camera = CameraState.Refused }

        override fun looked(look: FloatArray, turns: Int, settled: Boolean) {
            if (model.step != ScanStep.Camera || model.camera != CameraState.Up) return
            val z = model.preview ?: return
            val tall = turns % 2 == 1
            if (model.tall != tall) model.tall = tall
            val quad = if (look.size >= 9) List(4) { P(look[1 + it * 2], look[2 + it * 2]) } else null
            // while a question is up nothing is shot behind it
            if (model.askDiscard || model.message != null || model.importing) return
            val v = live.see(SystemClock.elapsedRealtime(), look[0], quad, if (tall) 1f / z.shape else z.shape, settled, model.hasTorch && !model.torch && model.torchShown)
            model.line = v.line; model.ring = v.ring; model.outline = v.quad
            if (v.shoot) shoot(byItself = true)
        }

        override fun shutter() = blink()
        override fun photo(jpeg: ByteArray) = took { it.writeBytes(jpeg) }
        override fun photoFailed() {
            if (!shooting) return
            shooting = false
            shot?.let { model.arrived(it, emptyList()) }
            // said on the camera screen, where it can be taken again: 완료 doesn't go on without it
            live.failed(SystemClock.elapsedRealtime())
            model.line = LiveLine.Missed; model.ring = 0f
            doneAfter = false
        }
    }

    private fun blink() {
        model.blinks++
        window.decorView.performHapticFeedback(if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) HapticFeedbackConstants.CONFIRM else HapticFeedbackConstants.VIRTUAL_KEY)
        sound?.play(MediaActionSound.SHUTTER_CLICK)
    }

    private fun shoot(byItself: Boolean) {
        if (shooting || model.retaken || model.step != ScanStep.Camera || model.camera != CameraState.Up) return
        shooting = true
        if (!byItself) live.shot(SystemClock.elapsedRealtime())
        shotBy = model.outline
        log(if (byItself) "shot by itself" else "shot by the shutter")
        if (testing) { // the test's next photo, in place of the camera's
            val src = ScanTest.next() ?: run { shooting = false; log("no test photo left"); return }
            shot = model.expect()
            model.line = LiveLine.Shot
            blink()
            took { src.copyTo(it, overwrite = true) }
        } else { shot = model.expect(); camera.shoot() }
    }

    /** the photo is here: written into the flow, flown to the pages, and the camera is ready for the next */
    private fun took(write: (File) -> Unit) {
        shooting = false
        val by = shotBy; val coming = shot ?: return
        lifecycleScope.launch {
            val (page, small) = withContext(writing) {
                try { ScanFiles.make(cacheDir, flow, "shot") { f -> write(f); ScanPage(f) to ScanImages.thumb(f, FLIGHT_SIDE)?.asImageBitmap() } }
                catch (e: Throwable) { log("photo not written: ${e.message}"); null to null }
            }
            if (!mine) return@launch
            if (page == null) { live.failed(SystemClock.elapsedRealtime()); model.arrived(coming, emptyList(), ScanMessage.Failed); doneAfter = false; work(); return@launch }
            page.live = by
            page.thumb = small
            val was = model.step
            model.arrived(coming, listOf(page))
            log("page ${model.pages.size} taken")
            if (model.step != was) opened()
            else if (model.step == ScanStep.Camera && small != null) model.flights.add(ScanFlight(small, by ?: WHOLE))
            if (doneAfter) { doneAfter = false; model.done(); opened() }
            work()
        }
    }

    /** pictures from the system's photo picker: the same pages, with no live outline; then the check */
    private fun picked(from: List<Uri>) {
        if (from.isEmpty()) return
        val coming = model.expect(picked = true)
        model.ring = 0f; model.outline = null // nothing is looked at meanwhile
        val some = if (coming.of != null) from.take(1) else from
        lifecycleScope.launch {
            var why: ScanMessage? = null
            val got = withContext(writing) {
                some.mapNotNull { uri ->
                    try {
                        ScanFiles.make(cacheDir, flow, "shot") { f ->
                            contentResolver.openInputStream(uri)!!.use { ScanFiles.copyCapped(it, f, ScanFiles.PHOTO_MAX) }
                            if (!ScanImages.makePlain(f)) throw RuntimeException("failed: not a picture")
                            ScanPage(f) to ScanImages.thumb(f)?.asImageBitmap()
                        }
                    } catch (e: Throwable) { // OutOfMemoryError too
                        log("picture not taken: ${e.message}")
                        why = if (e is ScanFiles.TooBig) ScanMessage.TooBig else ScanMessage.Failed
                        null
                    }
                }
            }
            if (!mine) return@launch
            log("picked ${got.size} of ${some.size}")
            val first = model.pages.size
            for ((p, t) in got) p.thumb = t
            model.arrived(coming, got.map { it.first }, why)
            if (got.isNotEmpty() && model.step == ScanStep.Camera) { model.done(); if (first > 0) model.show(first) }
            opened()
            work()
        }
    }

    /* ---------------- the work behind the screens ---------------- */

    /** does the model's next job, and the next, until there is none; then what waited for them */
    private fun work() {
        keep()
        if (working || isFinishing || !mine) return
        val job = model.nextJob() ?: run { if (model.finishing && !model.waiting) use(); return }
        working = true
        lifecycleScope.launch {
            val done = withContext(Dispatchers.Default) {
                try { Result.success(when (job) { is ScanJob.Find -> find(job.page.photo); is ScanJob.Flatten -> flatten(job.page, job.key) }) }
                catch (e: Throwable) { log("page failed: ${e.message}"); Result.failure(e) } // OutOfMemoryError too
            }
            if (!mine) return@launch
            val p = job.page
            done.fold({ r ->
                when (r) {
                    is Found -> { model.found(p, r); log("found ${r.width}x${r.height} quad=${r.quad?.joinToString(" ") { "${it.x.toInt()},${it.y.toInt()}" } ?: "none"}${if (p.doubtful) " doubtful" else ""}") }
                    is Flat -> { model.flattened(p, r.flat); r.thumb?.let { p.thumb = it } }
                }
            }, { e -> model.failed(job, if (e is ScanFiles.TooBig) ScanMessage.TooBig else ScanMessage.Failed) })
            working = false
            work()
        }
    }

    private class Flat(val flat: ScanFlat, val thumb: androidx.compose.ui.graphics.ImageBitmap?)

    private fun find(photo: File): Found {
        val t0 = SystemClock.elapsedRealtime()
        val found = ScanGeometry.parseFound(ScanNative.nativeFindPaper(ScanFiles.readCapped(photo, ScanFiles.PHOTO_MAX))) ?: throw RuntimeException("failed: no size")
        // the corners' screen turns the photo upright by ExifInterface, Rust by the image crate: they must agree
        val (w, h) = ScanImages.uprightSize(photo)
        if (!ScanGeometry.sameShape(found.width, found.height, w, h))
            throw RuntimeException("failed: the photo's orientation is unclear (${found.width}x${found.height} read, ${w}x$h shown)")
        log("looked for corners in ${SystemClock.elapsedRealtime() - t0} ms")
        return found
    }

    private fun flatten(p: ScanPage, key: FlatKey): Flat {
        val t0 = SystemClock.elapsedRealtime()
        val out = ScanNative.nativeFlattenLook(ScanFiles.readCapped(p.photo, ScanFiles.PHOTO_MAX), ScanGeometry.flatTurned(key.quad, key.turns), key.look.code, 0, 0, ScanNative.MAX_SIDE)
        return ScanFiles.make(cacheDir, flow, "page") { f ->
            f.writeBytes(out)
            val (w, h) = ScanImages.size(out)
            log("page ${w}x$h look=${key.look} turns=${key.turns} ${out.size} bytes in ${SystemClock.elapsedRealtime() - t0} ms")
            Flat(ScanFlat(f, w, h, key), ScanImages.thumb(f)?.asImageBitmap())
        }
    }

    private fun use() {
        when (model.use()) {
            ScanNext.Finish -> finishWithPages()
            ScanNext.Wait -> work()
            ScanNext.Look -> {}
        }
    }

    private fun finishWithPages() {
        val list = model.pages.mapNotNull { it.flat }
        // the page list beside the pages: the plugin hands them over from it, now or (the page gone) at the next launch
        try { ScanFiles.writeDone(cacheDir, flow, list.map { ScanFiles.Page(it.file, it.w, it.h) }) }
        catch (e: Exception) { log("done failed: ${e.message}"); model.message = ScanMessage.NotMade; return }
        for (p in model.pages) ScanFiles.drop(cacheDir, flow, p.photo) // nothing changes any more
        ended = true
        log("done, ${list.size} pages")
        setResult(Activity.RESULT_OK, Intent().putExtra(EXTRA_FLOW, flow))
        finish()
    }

    private fun cancel() {
        log("cancelled")
        ended = true
        ScanFiles.discard(cacheDir, flow) // also what is still being written
        setResult(Activity.RESULT_CANCELED)
        finish()
    }

    /* ---------------- process death ---------------- */

    override fun onSaveInstanceState(out: Bundle) {
        super.onSaveInstanceState(out)
        out.putString(SAVED_FLOW, flow)
        out.putString(SAVED, model.save())
    }

    /** the small pictures of pages that came back */
    private fun thumbs() {
        lifecycleScope.launch {
            for (p in model.pages.toList()) {
                val t = withContext(Dispatchers.Default) { try { ScanImages.thumb(p.flat?.file ?: p.photo)?.asImageBitmap() } catch (e: Throwable) { null } }
                if (p.thumb == null) p.thumb = t
            }
        }
    }

    private fun log(s: String) = Log.i(TAG, s)

    companion object {
        /** the result: the flow whose folder holds the pages and their list; in the intent: the flow to go on with */
        const val EXTRA_FLOW = "sealworks.scan.flow"
        private const val SAVED_FLOW = "sealworks.scan.flow"
        private const val SAVED = "sealworks.scan.model"
        internal const val TAG = "SealworksScan"
        /** the most pictures picked at once */
        private const val PICK_MOST = 30
        /** the long side of the picture that flies to the pages */
        private const val FLIGHT_SIDE = 720
        private val WHOLE = listOf(P(0f, 0f), P(1f, 0f), P(1f, 1f), P(0f, 1f))

        /** the scan flow open in this process (its files are in use: the plugin doesn't sweep them on load), or null */
        @Volatile internal var runningFlow: String? = null
        /** the screen that has it; one being cleared away may still be alive when the flow is opened again */
        private var owner: ScanActivity? = null
    }
}

/**
 * Debug builds only: photos the emulator test hands over instead of the camera (SealworksScanPlugin.testHook): the first
 * is taken by itself as the camera opens, the next ones by the shutter. With [noCamera] the device has none.
 */
internal object ScanTest {
    private val photos = java.util.Collections.synchronizedList(ArrayList<File>())
    @Volatile var noCamera = false
    /** photos were handed over: the camera isn't opened, also once they have run out */
    @Volatile var active = false
        private set

    fun set(list: List<File>, noCam: Boolean) {
        synchronized(photos) { photos.clear(); photos.addAll(list) }
        noCamera = noCam
        active = list.isNotEmpty()
    }

    fun next(): File? = if (!BuildConfig.DEBUG) null else synchronized(photos) { if (photos.isEmpty()) null else photos.removeAt(0) }

    val queued: Int get() = photos.size
}
