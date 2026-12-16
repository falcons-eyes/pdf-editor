package com.falconoon.sealworks.scan

import android.app.Activity
import android.net.Uri
import android.os.Bundle
import android.provider.MediaStore
import android.util.Log
import android.view.Gravity
import android.widget.Button
import android.widget.LinearLayout
import java.io.File

/**
 * Debug builds only (src/debug): stands in for the system camera app in the emulator test. It takes the same
 * ACTION_IMAGE_CAPTURE intent ScanActivity sends the camera (EXTRA_OUTPUT, the grant flags) and, on "take", writes the
 * test's photo ([EXTRA_PHOTO], a file of the app's own) through the output URI; Back or "cancel" answers cancelled.
 * It runs in a process of its own (":camera", debug manifest), so the app's process can die while it is up.
 */
class ScanStandInCamera : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        @Suppress("DEPRECATION") val out = intent.getParcelableExtra<Uri>(MediaStore.EXTRA_OUTPUT)
        val photo = intent.getStringExtra(EXTRA_PHOTO)?.let(::File)
        Log.i(ScanActivity.TAG, "stand-in camera up, flags 0x${Integer.toHexString(intent.flags)}")
        val col = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; gravity = Gravity.CENTER }
        col.addView(Button(this).apply {
            text = "Take (stand-in camera)"; contentDescription = "scan-standin-take"
            setOnClickListener { take(out, photo) }
        })
        col.addView(Button(this).apply {
            text = "Cancel (stand-in camera)"; contentDescription = "scan-standin-cancel"
            setOnClickListener { setResult(RESULT_CANCELED); finish() }
        })
        setContentView(col)
    }

    private fun take(out: Uri?, photo: File?) {
        try {
            requireNotNull(out) { "no EXTRA_OUTPUT" }
            requireNotNull(photo) { "no photo" }
            contentResolver.openOutputStream(out, "wt")!!.use { o -> photo.inputStream().use { it.copyTo(o) } }
            Log.i(ScanActivity.TAG, "stand-in camera took ${photo.name}")
            setResult(RESULT_OK)
        } catch (e: Exception) {
            Log.i(ScanActivity.TAG, "stand-in camera failed: ${e.message}")
            setResult(RESULT_CANCELED)
        }
        finish()
    }

    companion object {
        const val EXTRA_PHOTO = "sealworks.test.photo"
    }
}
