package com.falconoon.sealworks.scan

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.ImageFormat
import android.hardware.camera2.CameraAccessException
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CaptureFailure
import android.hardware.camera2.CaptureRequest
import android.hardware.camera2.CaptureResult
import android.hardware.camera2.TotalCaptureResult
import android.media.Image
import android.media.ImageReader
import android.os.Handler
import android.os.HandlerThread
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import android.view.Surface
import android.view.SurfaceHolder
import java.util.concurrent.Executors

/**
 * The scan flow's camera: Camera2 straight from the framework (no CameraX, nothing downloaded), the main back camera
 * with three outputs of one shape: the preview's surface, small YUV frames for ScanNative.nativeSee and a JPEG. It runs
 * while it is wanted ([want], between the screen's resume and pause) and has a surface ([surface]); either going closes
 * the camera at once. Everything here happens on a thread of its own ("scan-camera"), the looks on another; [listener]
 * is called on the main thread.
 *
 * [display] gives the display's rotation in degrees; it is asked for every frame, since a phone turned upside down
 * changes it with no configuration change.
 */
internal class ScanCamera(context: Context, private val display: () -> Int, private val listener: Listener) {
    interface Listener {
        /** the camera that will be used: the sizes of its outputs, its sensor's mounting in degrees, whether it has a torch */
        fun known(sizes: CameraSizes, sensor: Int, torch: Boolean)
        /** there is no back camera here */
        fun none()
        /** the preview is running */
        fun up()
        /** nativeSee's answer for one frame ([turns] made it upright), and whether focus and exposure had settled */
        fun looked(look: FloatArray, turns: Int, settled: Boolean)
        /** the camera is taking the photo now */
        fun shutter()
        fun photo(jpeg: ByteArray)
        fun photoFailed()
        /** in use by another app, taken away, or broken: closed until [retry] or the next [want] */
        fun trouble(why: String)
    }

    private class Setup(val id: String, val sizes: CameraSizes, val sensor: Int, val torch: Boolean, val focus: Int?, val focuses: Boolean) {
        /** the lens focuses only when it is told to: before each photo */
        val told get() = focus == CaptureRequest.CONTROL_AF_MODE_AUTO
    }

    private val manager = context.getSystemService(Context.CAMERA_SERVICE) as CameraManager
    private val main = Handler(Looper.getMainLooper())
    private val thread = HandlerThread("scan-camera").apply { start() }
    private val handler = Handler(thread.looper)
    /** one look at a time; a reader is closed here too, so never under a look still reading its image */
    private val looking = Executors.newSingleThreadExecutor { Thread(it, "scan-look") }

    /* on the camera's thread only */
    private var wanted = false
    private var surface: Surface? = null
    private var setup: Setup? = null
    private var opening = false
    private var device: CameraDevice? = null
    private var session: CameraCaptureSession? = null
    private var frames: ImageReader? = null
    private var photos: ImageReader? = null
    private var torch = false
    /** a photo was asked for: waiting for focus until this time, then taken */
    private var shootBy = 0L
    private var shooting = false
    /** the lens was told to focus for that photo, and holds until it is let go */
    private var focusing = false
    /** the camera refused the usual sizes once: a smaller preview and looks from then on */
    private var less = false
    private var lookedAt = 0L
    private var ready = false

    @Volatile private var settled = false
    @Volatile private var busy = false

    fun want(on: Boolean) { handler.post { wanted = on; if (on) { know(); open() } else close() } }
    /** the preview's surface, at the preview's size; null as it goes away */
    fun surface(s: Surface?) { handler.post { if (s !== surface) { close(); surface = s; if (wanted && s != null) know(); open() } } }
    fun torch(on: Boolean) { handler.post { torch = on; preview() } }
    fun retry() { handler.post { close(); know(); open() } }

    /** takes a photo: at once when the picture is sharp, else as soon as it is, but within [FOCUS] ms */
    fun shoot() {
        handler.post {
            if (session == null) { tell { photoFailed() }; return@post }
            if (shooting || shootBy != 0L) return@post
            val told = setup?.told == true
            if (settled && !told) { take(); return@post }
            val wait = if (told) FOCUS_TOLD else FOCUS
            shootBy = SystemClock.elapsedRealtime() + wait
            if (told) focus(CaptureRequest.CONTROL_AF_TRIGGER_START)
            // by the clock too: a preview that stopped says nothing more, and the photo then fails in its own time
            handler.postDelayed(unsharp, wait)
        }
    }

    private val unsharp = Runnable { if (shootBy != 0L) take() }

    /** tells a lens that doesn't focus by itself to do so, or to let go again */
    private fun focus(trigger: Int) {
        val d = device ?: return; val c = session ?: return; val to = surface ?: return
        focusing = trigger == CaptureRequest.CONTROL_AF_TRIGGER_START
        try { c.capture(d.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW).apply { common(); set(CaptureRequest.CONTROL_AF_TRIGGER, trigger); addTarget(to) }.build(), results, handler) }
        catch (e: Exception) { Log.i(ScanActivity.TAG, "focus: ${e.message}") } // taken as it is, by the clock
    }

    /** for good */
    fun release() {
        handler.post { wanted = false; close(); looking.shutdown(); thread.quitSafely() }
    }

    private fun tell(what: Listener.() -> Unit) { main.post { listener.what() } }

    /* ---------------- which camera ---------------- */

    /** asked again each time: a foldable's back camera can be mounted differently for each of its screens */
    private fun know() {
        setup = try { find() } catch (e: Exception) { Log.i(ScanActivity.TAG, "camera list: ${e.message}"); fail("list"); return }
        val s = setup
        if (s == null) tell { none() } else tell { known(s.sizes, s.sensor, s.torch) }
    }

    private fun find(): Setup? {
        // the main back camera is the first one listed; a camera on a cable or a Chromebook's stand will do without one
        for (facing in listOf(CameraCharacteristics.LENS_FACING_BACK, CameraCharacteristics.LENS_FACING_EXTERNAL)) for (id in manager.cameraIdList) {
            val c = manager.getCameraCharacteristics(id)
            if (c.get(CameraCharacteristics.LENS_FACING) != facing) continue
            val can = c.get(CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES) ?: continue
            if (CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES_BACKWARD_COMPATIBLE !in can) continue // a depth sensor
            val map = c.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP) ?: continue
            val of = { a: Array<android.util.Size>? -> a.orEmpty().map { Sz(it.width, it.height) } }
            val sizes = CameraSizes.pick(of(map.getOutputSizes(SurfaceHolder::class.java)), of(map.getOutputSizes(ImageFormat.YUV_420_888)),
                of(map.getOutputSizes(ImageFormat.JPEG)), less) ?: continue
            val modes = c.get(CameraCharacteristics.CONTROL_AF_AVAILABLE_MODES) ?: IntArray(0)
            val focus = listOf(CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_PICTURE, CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_VIDEO,
                CaptureRequest.CONTROL_AF_MODE_AUTO).firstOrNull { it in modes }
            return Setup(id, sizes, c.get(CameraCharacteristics.SENSOR_ORIENTATION) ?: 90, c.get(CameraCharacteristics.FLASH_INFO_AVAILABLE) == true,
                focus, focus == CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_PICTURE || focus == CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_VIDEO)
        }
        return null
    }

    /* ---------------- opening and closing ---------------- */

    @SuppressLint("MissingPermission") // ScanActivity wants the camera only once it is allowed; taken back meanwhile, it throws
    private fun open() {
        val s = setup
        if (!wanted || surface == null || s == null || device != null || opening) return
        opening = true
        try {
            manager.openCamera(s.id, object : CameraDevice.StateCallback() {
                private var got = false
                override fun onOpened(d: CameraDevice) {
                    got = true
                    opening = false
                    device = d
                    if (!wanted || surface == null) close() else start(d, s)
                }
                override fun onDisconnected(d: CameraDevice) = lost(d, got, "taken by another app")
                override fun onError(d: CameraDevice, error: Int) = lost(d, got, "error $error")
            }, handler)
        } catch (e: Exception) { // CameraAccessException, SecurityException, IllegalArgumentException (it was unplugged)
            opening = false
            fail("open: ${e.message}")
        }
    }

    /** [d] went before it was [got], or while in use; a word about one closed already (opening it again takes it from itself) is nothing */
    private fun lost(d: CameraDevice, got: Boolean, why: String) {
        if (!got) { opening = false; d.close(); fail(why) }
        else if (device === d) fail(why)
        else d.close()
    }

    private fun fail(why: String) {
        val told = wanted
        close()
        if (told) tell { trouble(why) }
    }

    private fun start(d: CameraDevice, s: Setup) {
        val to = surface ?: return
        // three at once: the one a look reads, the newest, and one more for acquireLatestImage
        val f = ImageReader.newInstance(s.sizes.looks.w, s.sizes.looks.h, ImageFormat.YUV_420_888, 3).also { frames = it }
        val p = ImageReader.newInstance(s.sizes.jpeg.w, s.sizes.jpeg.h, ImageFormat.JPEG, 2).also { photos = it }
        f.setOnImageAvailableListener({ r -> frame(r, s) }, handler)
        p.setOnImageAvailableListener({ r -> photo(r) }, handler)
        try {
            @Suppress("DEPRECATION") // the replacement needs API 28; this does the same
            d.createCaptureSession(listOf(to, f.surface, p.surface), object : CameraCaptureSession.StateCallback() {
                override fun onConfigured(c: CameraCaptureSession) {
                    if (device !== d) return // closed meanwhile
                    session = c
                    preview()
                }
                override fun onConfigureFailed(c: CameraCaptureSession) { if (device === d) refused("the session wasn't configured") }
            }, handler)
        } catch (e: Exception) { refused("session: ${e.message}") }
    }

    /** the three outputs weren't taken together: once more with smaller ones, before it counts as trouble */
    private fun refused(why: String) {
        val had = setup?.sizes
        if (less) return fail(why)
        less = true
        Log.i(ScanActivity.TAG, "$why; trying smaller sizes")
        close(); know()
        val now = setup?.sizes ?: return // know() has said so
        if (now == had) return fail(why)
        // another preview size gets another surface, and that one opens the camera
        if (now.preview != had?.preview) surface = null else open()
    }

    private fun close() {
        focusing = false
        handler.removeCallbacks(unsharp)
        if (shooting || shootBy != 0L) { shooting = false; shootBy = 0; handler.removeCallbacks(late); tell { photoFailed() } }
        settled = false; ready = false
        session = null
        try { device?.close() } catch (e: Exception) { Log.i(ScanActivity.TAG, "camera close: ${e.message}") } // its session goes with it
        device = null
        photos?.close(); photos = null
        frames?.let { r -> r.setOnImageAvailableListener(null, null); looking.execute { r.close() } }
        frames = null
    }

    /* ---------------- the preview, and what focus and exposure do ---------------- */

    private fun CaptureRequest.Builder.common() {
        val s = setup ?: return
        set(CaptureRequest.CONTROL_MODE, CaptureRequest.CONTROL_MODE_AUTO)
        s.focus?.let { set(CaptureRequest.CONTROL_AF_MODE, it) }
        set(CaptureRequest.CONTROL_AE_MODE, CaptureRequest.CONTROL_AE_MODE_ON)
        if (s.torch) set(CaptureRequest.FLASH_MODE, if (torch) CaptureRequest.FLASH_MODE_TORCH else CaptureRequest.FLASH_MODE_OFF)
    }

    private fun preview() {
        val d = device ?: return; val c = session ?: return; val to = surface ?: return; val f = frames ?: return
        try {
            val r = d.createCaptureRequest(CameraDevice.TEMPLATE_PREVIEW).apply { common(); addTarget(to); addTarget(f.surface) }.build()
            c.setRepeatingRequest(r, results, handler)
        } catch (e: Exception) { fail("preview: ${e.message}") }
    }

    private val results = object : CameraCaptureSession.CaptureCallback() {
        override fun onCaptureCompleted(c: CameraCaptureSession, request: CaptureRequest, result: TotalCaptureResult) {
            if (c !== session) return
            if (!ready) { ready = true; tell { up() } }
            val af = result.get(CaptureResult.CONTROL_AF_STATE)
            val ae = result.get(CaptureResult.CONTROL_AE_STATE)
            // a lens that doesn't focus by itself (or says nothing) is as sharp as it gets
            val sharp = setup?.focuses != true || af == null || af == CaptureResult.CONTROL_AF_STATE_PASSIVE_FOCUSED || af == CaptureResult.CONTROL_AF_STATE_FOCUSED_LOCKED
            val exposed = ae == null || ae == CaptureResult.CONTROL_AE_STATE_CONVERGED || ae == CaptureResult.CONTROL_AE_STATE_LOCKED ||
                ae == CaptureResult.CONTROL_AE_STATE_FLASH_REQUIRED
            settled = sharp && exposed
            if (shootBy != 0L && ((if (focusing) CameraFocus.done(af) else settled) || SystemClock.elapsedRealtime() >= shootBy)) take()
        }
    }

    /* ---------------- looks ---------------- */

    /** a preview frame: looked at if no look is running and the last one started a moment ago, else dropped at once (a reader left full would hold the preview up) */
    private fun frame(r: ImageReader, s: Setup) {
        if (r !== frames) return
        val img = try { r.acquireLatestImage() } catch (e: IllegalStateException) { null } ?: return
        val now = SystemClock.elapsedRealtime()
        if (busy || now - lookedAt < EVERY) { img.close(); return }
        busy = true; lookedAt = now
        looking.execute {
            try {
                val turns = CameraSizes.turns(s.sensor, display())
                val sharp = settled
                val look = img.use { see(it, turns) }
                tell { looked(look, turns, sharp) }
            } catch (e: Throwable) { Log.i(ScanActivity.TAG, "look: ${e.message}") }
            busy = false
        }
    }

    private fun see(i: Image, turns: Int): FloatArray {
        val (y, u, v) = i.planes
        return ScanNative.nativeSee(y.buffer, u.buffer, v.buffer, i.width, i.height, y.rowStride, u.rowStride, u.pixelStride, turns)
    }

    /* ---------------- the photo ---------------- */

    private val late = Runnable { missed("no photo came") }

    private fun take() {
        shootBy = 0
        handler.removeCallbacks(unsharp)
        val d = device ?: return missed("closed"); val c = session ?: return missed("closed"); val p = photos ?: return missed("closed"); val s = setup ?: return missed("closed")
        shooting = true
        try {
            val r = d.createCaptureRequest(CameraDevice.TEMPLATE_STILL_CAPTURE).apply {
                common()
                addTarget(p.surface)
                set(CaptureRequest.JPEG_ORIENTATION, CameraSizes.turns(s.sensor, display()) * 90)
                set(CaptureRequest.JPEG_QUALITY, 93.toByte())
            }.build()
            c.capture(r, object : CameraCaptureSession.CaptureCallback() {
                override fun onCaptureStarted(c: CameraCaptureSession, request: CaptureRequest, timestamp: Long, frame: Long) = tell { shutter() }
                override fun onCaptureFailed(c: CameraCaptureSession, request: CaptureRequest, f: CaptureFailure) { if (c === session) missed("capture failed ${f.reason}") }
            }, handler)
            handler.postDelayed(late, LATE)
        } catch (e: Exception) { missed("capture: ${e.message}") }
    }

    private fun photo(r: ImageReader) {
        if (r !== photos) return
        val bytes = try {
            r.acquireNextImage()?.use { i -> i.planes[0].buffer.let { b -> ByteArray(b.remaining()).also { b.get(it) } } }
        } catch (e: Throwable) { Log.i(ScanActivity.TAG, "photo: ${e.message}"); null }
        if (!shooting) return // too late: it was given up
        if (bytes == null) return missed("the photo couldn't be read")
        handler.removeCallbacks(late)
        shooting = false
        if (focusing) focus(CaptureRequest.CONTROL_AF_TRIGGER_CANCEL)
        tell { photo(bytes) }
    }

    private fun missed(why: String) {
        Log.i(ScanActivity.TAG, "photo failed: $why")
        handler.removeCallbacks(late)
        shooting = false; shootBy = 0
        if (focusing) focus(CaptureRequest.CONTROL_AF_TRIGGER_CANCEL)
        tell { photoFailed() }
    }

    private companion object {
        /** at most this often is a frame looked at (ms) */
        const val EVERY = 60L
        /** how long the shutter waits for a sharp picture (ms) */
        const val FOCUS = 700L
        /** and for a lens that runs through its whole range when told to */
        const val FOCUS_TOLD = 1500L
        /** a photo that hasn't come by now won't (ms) */
        const val LATE = 6000L
    }
}
