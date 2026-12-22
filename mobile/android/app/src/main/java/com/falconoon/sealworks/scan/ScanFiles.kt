package com.falconoon.sealworks.scan

import java.io.File
import java.io.InputStream
import java.util.UUID
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

/**
 * The scan flow's files, in cacheDir/scan/<flow>/, one folder per flow, shared with no other app: the photos taken or
 * picked (shot-*.jpg, kept until the flow ends so a page can still be changed), the flattened pages (page-*.jpg) and,
 * once the person is done, the list of pages in the order taken (pages.json).
 *
 * A flow's folder is its own: a flow being handed over never touches the next one's photo. It goes when the screen is
 * cancelled, when the page has read the pages (SealworksScanPlugin.release), or, for a flow cut short with no page list
 * (the process died and the screen never came back), when the plugin next loads. A flow with a page list that the page
 * never took is handed over then instead (as the "scanned" event).
 */
internal object ScanFiles {
    /** the most of a photo (or a page) read onto the heap, as the desktop app's scan bridge */
    const val PHOTO_MAX = 64L * 1024 * 1024
    private const val DONE = "pages.json"
    private val FLOW = Regex("^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$")

    /** a file too big to read: its message starts with "failed: " like the other scan errors */
    class TooBig(message: String) : RuntimeException(message)

    /** a page of a finished flow, as it is handed over */
    class Page(val file: File, val w: Int, val h: Int)

    fun root(cacheDir: File): File = File(cacheDir, "scan")

    fun newFlow(): String = UUID.randomUUID().toString()

    /** a flow id (a UUID, never a path) */
    fun validFlow(id: String?): Boolean = id != null && FLOW.matches(id)

    fun dir(cacheDir: File, flow: String): File {
        require(validFlow(flow)) { "not a scan flow: $flow" }
        return File(root(cacheDir), flow)
    }

    /** a new file name of [kind] ("shot" or "page") in the flow's folder, which is made if missing */
    fun fresh(cacheDir: File, flow: String, kind: String): File = File(dir(cacheDir, flow).apply { mkdirs() }, "$kind-${UUID.randomUUID()}.jpg")

    /** [f] if it is a JPEG directly in the flow's folder (a path coming back from saved state or a page list), else null */
    fun inside(cacheDir: File, flow: String, f: String?): File? {
        if (f.isNullOrEmpty() || !validFlow(flow)) return null
        val file = File(f)
        return file.takeIf { it.parentFile?.canonicalPath == dir(cacheDir, flow).canonicalPath && it.name.endsWith(".jpg") }
    }

    /** removes [f] if it is one of the flow's files */
    fun drop(cacheDir: File, flow: String, f: File?) {
        f?.let { inside(cacheDir, flow, it.path) }?.delete()
    }

    /** removes the flow's folder and everything in it; true when nothing of it is left */
    fun clear(cacheDir: File, flow: String): Boolean {
        if (!validFlow(flow)) return false
        val d = dir(cacheDir, flow)
        d.deleteRecursively()
        return !d.exists()
    }

    /** the person is done: the pages, in the order taken, written beside them (what a later launch hands over) */
    fun writeDone(cacheDir: File, flow: String, pages: List<Page>) {
        val a = JSONArray()
        for (p in pages) a.put(JSONObject().put("name", p.file.name).put("w", p.w).put("h", p.h))
        val d = dir(cacheDir, flow).apply { mkdirs() }
        val tmp = File(d, "$DONE.tmp")
        tmp.writeText(a.toString())
        if (!tmp.renameTo(File(d, DONE))) { tmp.delete(); throw RuntimeException("failed: the page list wasn't written") }
    }

    /** a finished flow's pages (those still on disk), or null when the flow isn't finished */
    fun readDone(cacheDir: File, flow: String): List<Page>? {
        if (!validFlow(flow)) return null
        val f = File(dir(cacheDir, flow), DONE)
        if (!f.isFile) return null
        return try {
            val a = JSONArray(f.readText())
            (0 until a.length()).mapNotNull { i ->
                val o = a.optJSONObject(i) ?: return@mapNotNull null
                val file = inside(cacheDir, flow, File(dir(cacheDir, flow), o.optString("name")).path)?.takeIf { it.isFile } ?: return@mapNotNull null
                Page(file, o.optInt("w"), o.optInt("h"))
            }
        } catch (e: JSONException) { emptyList() }
    }

    /**
     * When the plugin loads: removes every flow that is neither [keep] (the screen open in this process) nor finished,
     * and anything else in the folder (an earlier version's loose files); answers the finished flows, oldest first, for
     * handing over.
     */
    fun sweep(cacheDir: File, keep: String?): List<String> {
        val done = ArrayList<File>()
        for (f in root(cacheDir).listFiles().orEmpty()) {
            when {
                f.isDirectory && validFlow(f.name) && f.name == keep -> {}
                f.isDirectory && validFlow(f.name) && readDone(cacheDir, f.name) != null -> done.add(f)
                else -> f.deleteRecursively()
            }
        }
        return done.sortedBy { it.lastModified() }.map { it.name }
    }

    /** [from] into [to], given up once it is over [max] */
    fun copyCapped(from: InputStream, to: File, max: Long) {
        to.outputStream().use { out ->
            val buf = ByteArray(1 shl 16)
            var n = 0L
            while (true) {
                val k = from.read(buf)
                if (k < 0) break
                n += k
                if (n > max) throw TooBig("failed: the picture is too large (more than ${max shr 20} MB)")
                out.write(buf, 0, k)
            }
        }
    }

    /** [f]'s bytes, refused before reading when it is over [max] (a photo from an odd camera, a corrupt file) */
    fun readCapped(f: File, max: Long): ByteArray {
        val n = f.length()
        if (n > max) throw TooBig("failed: the photo is too large (${n shr 20} MB, more than ${max shr 20} MB)")
        return f.readBytes()
    }
}
