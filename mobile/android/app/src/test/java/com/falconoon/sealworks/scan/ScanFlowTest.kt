package com.falconoon.sealworks.scan

import java.io.File
import java.nio.file.Files
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

/** The scan flow's own bookkeeping: its files, what it hands over (its steps are ScanModelTest's). */
class ScanFlowTest {
    private val cache: File = Files.createTempDirectory("scan-cache").toFile()
    @After fun cleanUp() { cache.deleteRecursively() }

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

    /* ---------------- files made while the flow goes ---------------- */

    @Test fun aFileThatFailsLeavesNothingOfItself() {
        val flow = ScanFiles.newFlow()
        assertThrows(IllegalStateException::class.java) { ScanFiles.make(cache, flow, "page") { it.writeBytes(byteArrayOf(1)); throw IllegalStateException("disk full") } }
        assertEquals(0, ScanFiles.dir(cache, flow).listFiles()!!.size)
        assertTrue(ScanFiles.make(cache, flow, "page") { it.apply { writeBytes(byteArrayOf(1)) } }.isFile)
    }

    @Test fun aFileFinishedAfterTheFlowWasDiscardedGoesToo() {
        val flow = ScanFiles.newFlow()
        ScanFiles.make(cache, flow, "shot") { f -> ScanFiles.discard(cache, flow); f.parentFile!!.mkdirs(); f.writeBytes(byteArrayOf(1)) }
        assertFalse(ScanFiles.dir(cache, flow).exists())
        ScanFiles.make(cache, flow, "shot") { it.writeBytes(byteArrayOf(1)) } // one that hadn't begun
        ScanFiles.writeState(cache, flow, "{}")
        assertFalse(ScanFiles.dir(cache, flow).exists())
    }

    /* ---------------- a scan closed by the system (the launcher's icon, a PDF opened meanwhile) ---------------- */

    @Test fun aScanCutShortIsKeptAndFoundAgain() {
        assertNull(ScanFiles.interrupted(cache))
        val flow = ScanFiles.newFlow()
        val shot = ScanFiles.fresh(cache, flow, "shot").apply { writeBytes(byteArrayOf(1)) }
        assertNull("nothing was saved for it", ScanFiles.interrupted(cache))
        val m = ScanModel().apply { add(ScanPage(shot)) }
        ScanFiles.writeState(cache, flow, m.save())
        assertEquals(flow, ScanFiles.interrupted(cache))
        assertEquals("not handed over, not swept", emptyList<String>(), ScanFiles.sweep(cache, keep = null))
        assertEquals(listOf(shot), ScanModel().apply { restore(ScanFiles.readState(cache, flow)!!, cache, flow) }.pages.map { it.photo })
        // its last page deleted: nothing to come back to
        ScanFiles.writeState(cache, flow, null); assertNull(ScanFiles.interrupted(cache))
        // finished: handed over, not opened again
        ScanFiles.writeState(cache, flow, m.save()); ScanFiles.writeDone(cache, flow, listOf(ScanFiles.Page(shot, 1, 1)))
        assertNull(ScanFiles.interrupted(cache)); assertEquals(listOf(flow), ScanFiles.sweep(cache, keep = null))
        // discarded: gone
        ScanFiles.discard(cache, flow); assertNull(ScanFiles.interrupted(cache))
    }

    @Test fun whatBroughtTheAppForwardDecidesWhetherTheScanOpensAgain() {
        val main = "android.intent.action.MAIN"; val view = "android.intent.action.VIEW"
        assertEquals(ScanCame.Launcher, ScanCame.of(main, handled = false, history = false))
        assertEquals("recreated: an old intent", ScanCame.Nothing, ScanCame.of(main, handled = true, history = false))
        assertEquals("from the recent apps", ScanCame.Nothing, ScanCame.of(main, handled = false, history = true))
        // SealworksFiles marks a file's intent as handled before this plugin sees it
        for (a in listOf(view, "android.intent.action.SEND", "android.intent.action.SEND_MULTIPLE")) assertEquals(ScanCame.File, ScanCame.of(a, handled = true, history = false))
        assertEquals(ScanCame.Nothing, ScanCame.of(null, handled = false, history = false))

        assertEquals("Home, then the icon: back in the scan", ScanReturn.Reopen, ScanReturn.of(cut = true, ScanCame.Launcher))
        assertEquals("closed, whoever did it", ScanReturn.Reopen, ScanReturn.of(cut = true, ScanCame.Nothing))
        assertEquals("a PDF opens, the scan waits", ScanReturn.Keep, ScanReturn.of(cut = true, ScanCame.File))
        assertEquals("the icon after that", ScanReturn.Reopen, ScanReturn.of(cut = false, ScanCame.Launcher))
        assertEquals("only coming back to the app", ScanReturn.Keep, ScanReturn.of(cut = false, ScanCame.Nothing))
    }

    /* ---------------- a photo is read only up to a size ---------------- */

    @Test fun aPhotoOverTheCapIsRefusedBeforeItIsRead() {
        val f = File(cache, "big.jpg").apply { writeBytes(ByteArray(1000)) }
        assertEquals(1000, ScanFiles.readCapped(f, 1000).size)
        val e = assertThrows(ScanFiles.TooBig::class.java) { ScanFiles.readCapped(f, 999) }
        assertTrue(e.message, e.message!!.startsWith("failed: ") && "too large" in e.message!!)
        assertEquals(64L * 1024 * 1024, ScanFiles.PHOTO_MAX)
    }

    @Test fun aPickedPictureIsCopiedOnlyUpToTheCap() {
        val f = File(cache, "picked.jpg")
        ScanFiles.copyCapped(ByteArray(200_000) { it.toByte() }.inputStream(), f, 200_000)
        assertEquals(200_000L, f.length())
        assertThrows(ScanFiles.TooBig::class.java) { ScanFiles.copyCapped(ByteArray(200_001).inputStream(), f, 200_000) }
        // what sw-ocr reads as it is; a HEIC photo ("....ftypheic") is written again first
        val b = { v: List<Int> -> ByteArray(v.size) { v[it].toByte() } }
        assertTrue(ScanImages.plain(b(listOf(0xFF, 0xD8, 0xFF, 0xE1)))); assertTrue(ScanImages.plain(b(listOf(0x89, 0x50, 0x4E, 0x47))))
        assertFalse(ScanImages.plain(b(listOf(0, 0, 0, 0x18)))); assertFalse(ScanImages.plain(ByteArray(0)))
    }

    @Test fun theLookAndTheModeAreRemembered() {
        ScanPrefs(cache).let { assertNull(it.look); assertTrue(it.auto); it.look = ScanLook.BW.code; it.auto = false }
        ScanPrefs(cache).let { assertEquals(3, it.look); assertFalse(it.auto) }
        File(cache, "scan.json").writeText("{broken")
        ScanPrefs(cache).let { assertNull(it.look); assertTrue(it.auto) }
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

    private fun manifest() = listOf(File("src/main/AndroidManifest.xml"), File("app/src/main/AndroidManifest.xml")).first { it.isFile }.readText()

    @Test fun theCameraIsAskedForButNotRequiredAndTheNetworkNever() {
        val m = manifest()
        assertTrue(Regex("""<uses-permission\s+android:name="android\.permission\.CAMERA"\s*/>""").containsMatchIn(m))
        // CAMERA alone would make the store hide the app from devices without one
        for (f in listOf("camera", "camera.any", "camera.flash", "camera.autofocus"))
            assertTrue(f, Regex("""<uses-feature\s+android:name="android\.hardware\.${Regex.escape(f)}"\s+android:required="false"\s*/>""").containsMatchIn(m))
        assertTrue(Regex("""<uses-permission\s+android:name="android\.permission\.INTERNET"\s+tools:node="remove"\s*/>""").containsMatchIn(m))
    }
}
