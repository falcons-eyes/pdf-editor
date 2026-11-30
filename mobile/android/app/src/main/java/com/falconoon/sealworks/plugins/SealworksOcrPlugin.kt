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
 * The model files ship in the APK's assets (ocr-models/, stored uncompressed) and are copied once to
 * noBackupFilesDir/ocr-models, which the Rust side reads and checks against its pinned SHA-256s. Reads run
 * one at a time on this plugin's own thread. Rejections carry the bridge's code: "unavailable" (the library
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
    }

    private fun prepare() {
        if (ready) return
        loadError?.let { throw OcrError("unavailable", "the OCR library did not load: ${it.message}") }
        val dir = File(context.noBackupFilesDir, "ocr-models")
        dir.mkdirs()
        for (name in MODEL_FILES) {
            val out = File(dir, name)
            val size = try { context.assets.openFd("ocr-models/$name").use { it.length } } catch (e: Exception) { -1L }
            if (size < 0) throw OcrError("models", "$name is not in the app")
            if (!out.isFile || out.length() != size) {
                val tmp = File(dir, "$name.part")
                context.assets.open("ocr-models/$name").use { i -> FileOutputStream(tmp).use { i.copyTo(it) } }
                if (!tmp.renameTo(out)) throw OcrError("models", "could not place $name")
            }
        }
        nativeInit(dir.absolutePath)
        ready = true
    }

    @PluginMethod
    fun readPage(call: PluginCall) {
        io.execute {
            try {
                prepare()
                val png = Base64.decode(call.getString("png") ?: "", Base64.DEFAULT)
                val list = call.getArray("words")
                val words = (0 until (list?.length() ?: 0)).mapNotNull { list?.optString(it) }.take(30).toTypedArray()
                call.resolve(JSObject(nativeReadPage(png, words)))
            } catch (e: OcrError) {
                call.reject(e.message, e.code)
            } catch (e: Exception) {
                val m = e.message ?: "failed: ${e.javaClass.simpleName}"
                val code = m.substringBefore(":").takeIf { it in CODES } ?: "failed"
                call.reject(if (m.startsWith("$code:")) m else "$code: $m", code)
            }
        }
    }
}
