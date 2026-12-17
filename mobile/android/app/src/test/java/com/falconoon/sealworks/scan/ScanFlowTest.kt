package com.falconoon.sealworks.scan

import android.graphics.Bitmap
import java.io.File
import java.nio.file.Files
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

/** The scan flow's own bookkeeping: a flow brought back after the process died, its files, what it hands over. */
class ScanFlowTest {
    private val cache: File = Files.createTempDirectory("scan-cache").toFile()
    @After fun cleanUp() { cache.deleteRecursively() }

    /** a Bitmap for the model's bookkeeping (android.jar has only stubs; nothing here draws it) */
    private fun anyBitmap(): Bitmap {
        val f = Class.forName("sun.misc.Unsafe").getDeclaredField("theUnsafe").apply { isAccessible = true }
        val unsafe = f.get(null)
        return unsafe.javaClass.getMethod("allocateInstance", Class::class.java).invoke(unsafe, Bitmap::class.java) as Bitmap
    }
    private fun page(name: String) = ScanPage(File(cache, name), 1000, 1400)
    private fun shot(name: String) = ScanShot(File(cache, name), 4000, 3000, anyBitmap(), ByteArray(0), true)

    /* ---------------- a flow brought back after the process died ---------------- */

    @Test fun pagesComeBackAtOnceSoACancelledCameraKeepsThem() {
        // 3 pages taken, the camera up for the 4th, the process died; the camera answers "cancelled" on the way back
        val m = ScanModel()
        m.beginRestore(listOf(page("p1"), page("p2"), page("p3")))
        assertEquals("the pages count before any thumbnail is drawn", 3, m.count)
        var countSeen = -1
        m.cameraBack { countSeen = m.count }
        m.endRestore(null, emptyList(), 0)
        assertEquals("the cancel sees the 3 pages (and so doesn't throw them away)", 3, countSeen)
    }

    @Test fun aCameraResultWaitsForThePhotoBeingFixedToComeBack() {
        // a retake was up when the process died: the photo being fixed comes back from disk (decoded off the main thread)
        val m = ScanModel()
        m.beginRestore(emptyList())
        var handled = false
        var countSeen = -1
        var shotSeen: ScanShot? = null
        m.cameraBack { handled = true; countSeen = m.count; shotSeen = m.shot }
        assertFalse("the camera's answer waits for the restore", handled)
        val old = shot("old")
        m.endRestore(old, listOf(P(0f, 0f), P(10f, 0f), P(10f, 10f), P(0f, 10f)), 1)
        assertTrue(handled)
        // cancelled: the photo being fixed counts, so the flow stays; ok: the new photo replaces this one (and its file)
        assertEquals(1, countSeen)
        assertSame(old, shotSeen)
        assertEquals(1, m.turns)
        // once back, a camera answer is handled at once
        var again = false
        m.cameraBack { again = true }
        assertTrue(again)
    }

    @Test fun withoutARestoreACameraResultIsHandledAtOnce() {
        val m = ScanModel()
        var handled = false
        m.cameraBack { handled = true }
        assertTrue(handled)
    }

    @Test fun aThumbnailArrivesLater() {
        val p = page("p1")
        assertNull(p.thumb)
        // the strip redraws when it comes (Compose state); nothing else about the page changes
        p.thumb = null
        assertEquals(1000, p.w)
    }

    /* ---------------- each flow has its own folder ---------------- */

    @Test fun eachFlowHasItsOwnFolder() {
        val a = ScanFiles.newFlow()
        val b = ScanFiles.newFlow()
        assertTrue(ScanFiles.validFlow(a)); assertTrue(a != b)
        val pageA = ScanFiles.fresh(cache, a, "page").apply { writeBytes(byteArrayOf(1)) }
        val shotB = ScanFiles.fresh(cache, b, "shot").apply { writeBytes(byteArrayOf(2)) }
        assertEquals(File(File(cache, "scan"), a).canonicalPath, pageA.parentFile!!.canonicalPath)
        assertTrue(pageA.name.startsWith("page-") && pageA.name.endsWith(".jpg"))
        assertTrue(shotB.name.startsWith("shot-"))
        // flow A handed over and cleared while flow B (started right after Done) has its photo on disk
        assertTrue(ScanFiles.clear(cache, a))
        assertFalse(pageA.exists())
        assertTrue("the next flow's photo stays", shotB.exists())
        // a path coming back (saved state, a result) is taken only from its own flow's folder
        assertEquals(shotB, ScanFiles.inside(cache, b, shotB.path))
        assertNull(ScanFiles.inside(cache, a, shotB.path))
        assertNull(ScanFiles.inside(cache, b, File(ScanFiles.dir(cache, b), "../x.jpg").path))
        assertNull(ScanFiles.inside(cache, b, File(ScanFiles.dir(cache, b), "a.png").path))
        assertNull(ScanFiles.inside(cache, b, null)); assertNull(ScanFiles.inside(cache, b, ""))
        // drop removes one file of the flow and nothing else
        val outside = File(cache, "keep.jpg").apply { writeBytes(byteArrayOf(9)) }
        ScanFiles.drop(cache, b, outside)
        assertTrue(outside.exists())
        ScanFiles.drop(cache, b, shotB)
        assertFalse(shotB.exists())
        // a flow id is a UUID, never a path
        for (bad in listOf(null, "", "..", "../x", "a/b", "scan", "${a}x")) assertFalse(bad.toString(), ScanFiles.validFlow(bad))
        assertThrows(IllegalArgumentException::class.java) { ScanFiles.dir(cache, "../x") }
    }

    @Test fun aFinishedFlowStaysForTheNextLaunchAndTheRestIsSwept() {
        val done = ScanFiles.newFlow()
        val running = ScanFiles.newFlow()
        val abandoned = ScanFiles.newFlow()
        val p1 = ScanFiles.fresh(cache, done, "page").apply { writeBytes(byteArrayOf(1)) }
        val p2 = ScanFiles.fresh(cache, done, "page").apply { writeBytes(byteArrayOf(2)) }
        ScanFiles.writeDone(cache, done, listOf(ScanFiles.Page(p1, 1200, 1700), ScanFiles.Page(p2, 1700, 1200)))
        val r = ScanFiles.fresh(cache, running, "shot").apply { writeBytes(byteArrayOf(3)) }
        val x = ScanFiles.fresh(cache, abandoned, "page").apply { writeBytes(byteArrayOf(4)) }
        val loose = File(ScanFiles.root(cache), "shot-old.jpg").apply { writeBytes(byteArrayOf(5)) } // an earlier version's layout
        val offered = ScanFiles.sweep(cache, keep = running)
        assertEquals(listOf(done), offered)
        assertTrue(p1.exists() && p2.exists() && r.exists())
        assertFalse(x.exists()); assertFalse(ScanFiles.dir(cache, abandoned).exists()); assertFalse(loose.exists())
        // what a finished flow hands over, in the order taken
        val back = ScanFiles.readDone(cache, done)!!
        assertEquals(listOf(p1, p2), back.map { it.file })
        assertEquals(listOf(1200 to 1700, 1700 to 1200), back.map { it.w to it.h })
        assertNull(ScanFiles.readDone(cache, running))
        // a page list naming a file outside its folder is not taken
        File(ScanFiles.dir(cache, running), "pages.json").writeText("""[{"name":"../x.jpg","w":1,"h":1}]""")
        assertEquals(emptyList<ScanFiles.Page>(), ScanFiles.readDone(cache, running))
        // nothing there at all: nothing to offer, nothing breaks
        assertTrue(ScanFiles.clear(cache, done))
        assertEquals(emptyList<String>(), ScanFiles.sweep(Files.createTempDirectory("empty").toFile(), keep = null))
    }

    /* ---------------- a photo is read only up to a size ---------------- */

    @Test fun aPhotoOverTheCapIsRefusedBeforeItIsRead() {
        val f = File(cache, "big.jpg").apply { writeBytes(ByteArray(1000)) }
        assertEquals(1000, ScanFiles.readCapped(f, 1000).size)
        val e = assertThrows(ScanFiles.TooBig::class.java) { ScanFiles.readCapped(f, 999) }
        assertTrue(e.message, e.message!!.startsWith("failed: ") && "too large" in e.message!!)
        assertEquals(64L * 1024 * 1024, ScanFiles.PHOTO_MAX)
    }

    /* ---------------- the photo's orientation: ExifInterface (the screen) and Rust agree ---------------- */

    @Test fun theScreensCopyMustHaveThePhotosShape() {
        assertTrue(ScanGeometry.sameShape(4032, 3024, 2016, 1512)) // subsampled by 2
        assertTrue(ScanGeometry.sameShape(3024, 4032, 1512, 2016))
        assertTrue(ScanGeometry.sameShape(4033, 3025, 2016, 1512)) // rounding of an odd size
        assertTrue(ScanGeometry.sameShape(8160, 6120, 2040, 1530))
        assertFalse("turned a quarter one way and not the other", ScanGeometry.sameShape(4032, 3024, 1512, 2016))
        assertFalse(ScanGeometry.sameShape(4000, 3000, 2000, 2000))
        assertFalse(ScanGeometry.sameShape(0, 3000, 2000, 1500))
        // a square photo can't tell; that's fine (its corners don't distort)
        assertTrue(ScanGeometry.sameShape(3000, 3000, 1500, 1500))
    }

    /* ---------------- the manifest ---------------- */

    @Test fun noDependencyCanMergeTheCameraPermissionIn() {
        val m = listOf(File("src/main/AndroidManifest.xml"), File("app/src/main/AndroidManifest.xml")).first { it.isFile }.readText()
        assertTrue(Regex("""<uses-permission\s+android:name="android\.permission\.CAMERA"\s+tools:node="remove"\s*/>""").containsMatchIn(m))
        assertNotNull(Regex("""<uses-permission\s+android:name="android\.permission\.INTERNET"\s+tools:node="remove"\s*/>""").find(m))
    }
}
