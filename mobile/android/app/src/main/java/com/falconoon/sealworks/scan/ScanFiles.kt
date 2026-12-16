package com.falconoon.sealworks.scan

import java.io.File
import java.util.UUID

/**
 * The scan flow's files, all in cacheDir/scan/ (res/xml/file_paths.xml shares that folder, and only it, with the camera
 * app for the one photo it is writing): the photos the camera took (shot-*.jpg) and the flattened pages (page-*.jpg).
 * Nothing there outlives the flow: the plugin clears the folder once it has handed the pages to the page, the screen
 * clears it on a cancel, and a flow cut short (the process died) is cleared when the plugin next loads.
 */
internal object ScanFiles {
    fun dir(cacheDir: File): File = File(cacheDir, "scan")

    /** a new file name of [kind] ("shot" or "page") in the folder, which is made if missing */
    fun fresh(cacheDir: File, kind: String): File = File(dir(cacheDir).apply { mkdirs() }, "$kind-${UUID.randomUUID()}.jpg")

    /** [f] if it is a file directly in the scan folder (a path coming back from saved state or a result), else null */
    fun inside(cacheDir: File, f: String?): File? {
        if (f.isNullOrEmpty()) return null
        val file = File(f)
        val d = dir(cacheDir)
        return file.takeIf { it.parentFile?.canonicalPath == d.canonicalPath && it.name.endsWith(".jpg") }
    }

    /** removes the folder and everything in it; true when nothing is left */
    fun clear(cacheDir: File): Boolean {
        val d = dir(cacheDir)
        d.deleteRecursively()
        return !d.exists()
    }

    /** removes [f] if it is one of the flow's files */
    fun drop(cacheDir: File, f: File?) {
        f?.let { inside(cacheDir, it.path) }?.delete()
    }
}
