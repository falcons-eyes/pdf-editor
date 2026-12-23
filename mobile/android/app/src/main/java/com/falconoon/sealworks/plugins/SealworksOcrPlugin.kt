package com.falconoon.sealworks.plugins

import android.util.Base64
import com.getcapacitor.JSObject
import com.getcapacitor.Plugin
import com.getcapacitor.PluginCall
import com.getcapacitor.PluginMethod
import com.getcapacitor.annotation.CapacitorPlugin
import java.io.File
import java.io.FileOutputStream
import java.util.concurrent.Executors

/**
 * The text of a scanned page for find and cover (desktop.ocrPage in mobile/src/android-desktop.js): a PNG in,
 * `{ engine, width, height, text, boxes }` out (pixels, a box per char), read with PaddleOCR by
 * libsw_ocr_jni.so (rust/crates/sw-ocr-jni). Nothing leaves the device.
 *
 * The model files ship in the APK's assets (ocr-models/, stored uncompressed) and are copied to
 * noBackupFilesDir/ocr-models, which the Rust side reads and checks against its pinned SHA-256s: again after the
 * app is installed or updated (a stamp holds the install time), and once more if the engine says a copied file
 * is wrong. Reads run one at a time on this plugin's own thread. Rejections carry the bridge's code: "unavailable" (the library
 * did not load), "models" (a model file is missing or wrong) or "failed" (this page could not be read).
 */
@CapacitorPlugin(name = "SealworksOcr")
class SealworksOcrPlugin : Plugin() {
    private val io = Executors.newSingleThreadExecutor()
    @Volatile private var ready = false

    private class OcrError(val code: String, msg: String) : Exception("$code: $msg")

    companion object {
        private val MODEL_FILES = listOf("det.onnx", "det.yml", "rec.onnx", "rec.yml")
        private val CODES = setOf("unavailable", "models", "failed")
        private val loadError: Throwable? = try { System.loadLibrary("sw_ocr_jni"); null } catch (e: Throwable) { e }

        @JvmStatic external fun nativeInit(modelsDir: String)
        @JvmStatic external fun nativeReadPage(png: ByteArray, words: Array<String>): String
        @JvmStatic external fun nativeProgress(): Long
    }

    private fun prepare(force: Boolean = false) {
        if (ready && !force) return
        loadError?.let { throw OcrError("unavailable", "the OCR library did not load: ${it.message}") }
        val dir = File(context.noBackupFilesDir, "ocr-models")
        dir.mkdirs()
        // the app's install or update time: a new APK may carry new models of the same size
        val installed = context.packageManager.getPackageInfo(context.packageName, 0).lastUpdateTime.toString()
        val stamp = File(dir, ".stamp")
        val fresh = force || !stamp.isFile || stamp.readText() != installed
        for (name in MODEL_FILES) {
            val out = File(dir, name)
            val size = try { context.assets.openFd("ocr-models/$name").use { it.length } } catch (e: Exception) { -1L }
            if (size < 0) throw OcrError("models", "$name is not in the app")
            if (fresh || !out.isFile || out.length() != size) {
                val tmp = File(dir, "$name.part")
                context.assets.open("ocr-models/$name").use { i -> FileOutputStream(tmp).use { i.copyTo(it) } }
                if (!tmp.renameTo(out)) throw OcrError("models", "could not place $name")
            }
        }
        stamp.writeText(installed)
        nativeInit(dir.absolutePath)
        ready = true
    }

    private fun read(png: ByteArray, words: Array<String>): String = try {
        nativeReadPage(png, words)
    } catch (e: RuntimeException) {
        // a copied file went bad: copy them all again and read once more
        if (e.message?.startsWith("models:") != true) throw e
        prepare(force = true)
        nativeReadPage(png, words)
    }

    /** How far the page being read is ({ read, found }, in lines), asked while [readPage] works on its own thread. */
    @PluginMethod
    fun progress(call: PluginCall) {
        val v = if (ready) nativeProgress() else 0L
        call.resolve(JSObject().put("read", (v and 0xffffffffL).toInt()).put("found", (v ushr 32).toInt()))
    }

    @PluginMethod
    fun readPage(call: PluginCall) {
        io.execute {
            try {
                prepare()
                val png = Base64.decode(call.getString("png") ?: "", Base64.DEFAULT)
                val list = call.getArray("words")
                val words = (0 until (list?.length() ?: 0)).mapNotNull { list?.optString(it) }.take(30).toTypedArray()
                call.resolve(JSObject(read(png, words)))
            } catch (e: OcrError) {
                call.reject(e.message, e.code)
            } catch (e: Throwable) { // OutOfMemoryError too: the call must always be answered
                val m = e.message ?: "failed: ${e.javaClass.simpleName}"
                val code = m.substringBefore(":").takeIf { it in CODES } ?: "failed"
                call.reject(if (m.startsWith("$code:")) m else "$code: $m", code)
            }
        }
    }
}
