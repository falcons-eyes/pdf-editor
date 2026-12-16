package com.falconoon.sealworks.scan

import java.io.File
import java.nio.file.Files
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ScanLogicTest {
    private val square = listOf(P(0f, 0f), P(10f, 0f), P(10f, 10f), P(0f, 10f))
    private fun near(a: P, b: P, eps: Float = 1e-3f) = assertTrue("$a != $b", kotlin.math.abs(a.x - b.x) < eps && kotlin.math.abs(a.y - b.y) < eps)

    /* ---------------- corners: order and the convexity guard ---------------- */

    @Test fun ordersCornersClockwiseFromTopLeft() {
        val q = listOf(P(400f, 380f), P(20f, 30f), P(30f, 390f), P(410f, 10f)) // BR, TL, BL, TR
        assertEquals(listOf(P(20f, 30f), P(410f, 10f), P(400f, 380f), P(30f, 390f)), ScanGeometry.order(q))
        // already ordered stays; any rotation of the list comes back the same
        assertEquals(square, ScanGeometry.order(square))
        for (k in 1..3) assertEquals(square, ScanGeometry.order(square.drop(k) + square.take(k)))
        // counter-clockwise input comes out clockwise
        assertEquals(square, ScanGeometry.order(square.reversed()))
    }

    @Test fun ordersATiltedPage() {
        // a page turned about 30 degrees: the top-left corner is the one nearest the origin
        val q = listOf(P(100f, 50f), P(273f, 150f), P(173f, 323f), P(0f, 223f))
        val o = ScanGeometry.order(q.shuffled(java.util.Random(7)))
        assertEquals(P(100f, 50f), o[0])
        assertTrue(ScanGeometry.convex(o))
    }

    @Test fun convexMeansClockwiseAndNoTurnBack() {
        assertTrue(ScanGeometry.convex(square))
        assertFalse("counter-clockwise (folded over)", ScanGeometry.convex(square.reversed()))
        assertFalse("a dent", ScanGeometry.convex(listOf(P(0f, 0f), P(10f, 0f), P(4f, 4f), P(0f, 10f))))
        assertFalse("crossed (a bow tie)", ScanGeometry.convex(listOf(P(0f, 0f), P(10f, 0f), P(0f, 10f), P(10f, 10f))))
        assertFalse("three in a line", ScanGeometry.convex(listOf(P(0f, 0f), P(5f, 0f), P(10f, 0f), P(5f, 10f))))
        assertFalse(ScanGeometry.convex(square.take(3)))
    }

    @Test fun aCornerMovesOnlyWhileTheQuadStaysConvex() {
        val q = ScanGeometry.inset(1000, 1000)
        val moved = ScanGeometry.moveCorner(q, 0, P(100f, 120f), 1000, 1000)
        assertNotNull(moved); assertEquals(P(100f, 120f), moved!![0]); assertEquals(q.drop(1), moved.drop(1))
        // past the opposite corner: concave or folded, refused
        assertNull(ScanGeometry.moveCorner(q, 0, P(990f, 990f), 1000, 1000))
        // across the diagonal between its neighbours: a dent, refused
        assertNull(ScanGeometry.moveCorner(q, 0, P(600f, 600f), 1000, 1000))
        // onto its neighbour: refused (no area at that corner)
        assertNull(ScanGeometry.moveCorner(q, 0, q[1], 1000, 1000))
    }

    @Test fun aCornerStaysOnThePhoto() {
        val q = ScanGeometry.inset(800, 600)
        val m = ScanGeometry.moveCorner(q, 2, P(5000f, 9000f), 800, 600)!!
        assertEquals(P(800f, 600f), m[2])
        assertEquals(P(0f, 0f), ScanGeometry.moveCorner(q, 0, P(-40f, -3f), 800, 600)!![0])
    }

    @Test fun aTinyQuadIsRefused() {
        val q = listOf(P(0f, 0f), P(20f, 0f), P(20f, 20f), P(0f, 20f))
        // 400 px² of a 1000 × 1000 photo is under 1%
        assertNull(ScanGeometry.moveCorner(q, 2, P(21f, 21f), 1000, 1000))
    }

    @Test fun insetIsSixPercentInFromEachEdge() {
        val q = ScanGeometry.inset(1000, 2000)
        assertEquals(listOf(P(60f, 120f), P(940f, 120f), P(940f, 1880f), P(60f, 1880f)), q)
        assertTrue(ScanGeometry.convex(q))
    }

    /* ---------------- normalized ↔ pixels, the fit ---------------- */

    @Test fun normalizedAndPixelsRoundTrip() {
        val p = P(1234f, 567f)
        val n = ScanGeometry.normalize(p, 4032, 3024)
        near(P(1234f / 4032f, 567f / 3024f), n, 1e-6f)
        near(p, ScanGeometry.denormalize(n, 4032, 3024))
        // the same share of a smaller copy (the screen's 2016 × 1512)
        near(P(617f, 283.5f), ScanGeometry.denormalize(n, 2016, 1512))
    }

    @Test fun fitCentresThePictureWhole() {
        val f = ScanGeometry.fit(2000f, 1000f, 400f, 400f) // wide picture in a square view: bands above and below
        assertEquals(0.2f, f.scale, 1e-6f); assertEquals(0f, f.dx, 1e-6f); assertEquals(100f, f.dy, 1e-6f)
        near(P(0f, 100f), f.toView(P(0f, 0f)))
        near(P(400f, 300f), f.toView(P(2000f, 1000f)))
        val tall = ScanGeometry.fit(1000f, 2000f, 400f, 400f)
        assertEquals(100f, tall.dx, 1e-6f); assertEquals(0f, tall.dy, 1e-6f)
        for (p in listOf(P(0f, 0f), P(1234f, 567f), P(2000f, 1000f))) near(p, f.toPicture(f.toView(p)))
        assertEquals(ScanGeometry.Fit(1f, 0f, 0f), ScanGeometry.fit(0f, 10f, 100f, 100f))
    }

    /* ---------------- turning ---------------- */

    @Test fun turningMovesPointsAndCorners() {
        val w = 400f; val h = 300f
        // a quarter turn clockwise: the top-left lands top-right, the picture is h × w
        near(P(300f, 0f), ScanGeometry.turn(P(0f, 0f), w, h, 1))
        near(P(0f, 0f), ScanGeometry.turn(P(0f, 300f), w, h, 1))
        near(P(400f, 300f), ScanGeometry.turn(P(0f, 0f), w, h, 2))
        near(P(0f, 400f), ScanGeometry.turn(P(0f, 0f), w, h, 3))
        assertEquals(300f to 400f, ScanGeometry.turnedSize(w, h, 1))
        assertEquals(400f to 300f, ScanGeometry.turnedSize(w, h, 2))
        // back and forth, every turn (and turns past four)
        val p = P(37f, 211f)
        for (t in -1..6) near(p, ScanGeometry.unturn(ScanGeometry.turn(p, w, h, t), w, h, t))
        // four quarter turns are none
        var q = p; var size = w to h
        repeat(4) { q = ScanGeometry.turn(q, size.first, size.second, 1); size = size.second to size.first }
        near(p, q)
    }

    @Test fun aTurnedQuadStaysConvexAndItsCornersMoveRound() {
        val w = 400; val h = 300
        val q = listOf(P(30f, 20f), P(370f, 40f), P(360f, 280f), P(20f, 270f))
        for (t in 0..3) {
            val turned = q.map { ScanGeometry.turn(it, w.toFloat(), h.toFloat(), t) }
            // drawn in the same order it is still clockwise and convex
            assertTrue("turns $t", ScanGeometry.convex(turned))
            // and corner i is the one that shows at shownCorner(i, t)
            val shown = ScanGeometry.order(turned)
            for (i in 0..3) assertEquals("turns $t corner $i", turned[i], shown[ScanGeometry.shownCorner(i, t)])
        }
    }

    /* ---------------- what Rust answers ---------------- */

    @Test fun parsesFindPaper() {
        val f = ScanGeometry.parseFound("""{"width":4032,"height":3024,"quad":[[3900,2900],[100,80],[120,2950],[3950,60]]}""")!!
        assertEquals(4032, f.width); assertEquals(3024, f.height)
        assertEquals(listOf(P(100f, 80f), P(3950f, 60f), P(3900f, 2900f), P(120f, 2950f)), f.quad)
        assertNull(ScanGeometry.parseFound("""{"width":10,"height":10,"quad":null}""")!!.quad)
        // a corner off the photo is pulled onto it
        assertEquals(P(0f, 0f), ScanGeometry.parseFound("""{"width":100,"height":100,"quad":[[-5,-5],[90,0],[90,90],[0,90]]}""")!!.quad!![0])
        // three corners, a bow tie, garbage: no quad (corners inset then), but the size stands
        assertNull(ScanGeometry.parseFound("""{"width":10,"height":10,"quad":[[0,0],[9,0],[9,9]]}""")!!.quad)
        assertNull(ScanGeometry.parseFound("""{"width":10,"height":10,"quad":[[0,0],[9,9],[9,0],[0,9],[1,1]]}""")!!.quad)
        assertNull(ScanGeometry.parseFound("""{"width":10,"height":10,"quad":[[0,0],["x",0],[9,9],[0,9]]}""")!!.quad)
        assertNull(ScanGeometry.parseFound("not json"))
        assertNull(ScanGeometry.parseFound("""{"width":0,"height":10,"quad":null}"""))
    }

    @Test fun flatIsOrderedXyPairs() {
        assertArrayEquals(floatArrayOf(0f, 0f, 10f, 0f, 10f, 10f, 0f, 10f), ScanGeometry.flat(square.reversed()), 0f)
    }

    @Test fun aTurnedPageStartsFromTheCornerThatShowsTopLeft() {
        val w = 400f; val h = 300f
        val q = listOf(P(30f, 20f), P(370f, 40f), P(360f, 280f), P(20f, 270f))
        // a quarter turn clockwise: the bottom-left corner shows top-left, and the order stays clockwise
        assertArrayEquals(floatArrayOf(20f, 270f, 30f, 20f, 370f, 40f, 360f, 280f), ScanGeometry.flatTurned(q, 1), 0f)
        assertArrayEquals(floatArrayOf(360f, 280f, 20f, 270f, 30f, 20f, 370f, 40f), ScanGeometry.flatTurned(q, 2), 0f)
        assertArrayEquals(ScanGeometry.flat(q), ScanGeometry.flatTurned(q, 4), 0f)
        for (t in 0..3) {
            val f = ScanGeometry.flatTurned(q.shuffled(java.util.Random(t.toLong())), t)
            val corners = List(4) { P(f[it * 2], f[it * 2 + 1]) }
            // turned the way the screen shows it, these are the shown quad's corners from its top-left, clockwise
            val shown = corners.map { ScanGeometry.turn(it, w, h, t) }
            assertEquals("turns $t", ScanGeometry.order(shown), shown)
        }
    }

    /* ---------------- temp files ---------------- */

    @Test fun tempFilesStayInTheScanFolderAndAreCleared() {
        val cache = Files.createTempDirectory("scan-cache").toFile()
        try {
            val shot = ScanFiles.fresh(cache, "shot"); shot.writeBytes(byteArrayOf(1, 2, 3))
            val page = ScanFiles.fresh(cache, "page"); page.writeBytes(byteArrayOf(4))
            assertEquals(File(cache, "scan").canonicalPath, shot.parentFile!!.canonicalPath)
            assertTrue(shot.name.startsWith("shot-") && shot.name.endsWith(".jpg"))
            assertTrue(page.name.startsWith("page-"))
            // a path coming back (saved state, a result) is only taken when it is one of the flow's own files
            assertEquals(shot, ScanFiles.inside(cache, shot.path))
            assertNull(ScanFiles.inside(cache, File(cache, "other.jpg").path))
            assertNull(ScanFiles.inside(cache, File(ScanFiles.dir(cache), "../x.jpg").path))
            assertNull(ScanFiles.inside(cache, File(ScanFiles.dir(cache), "a.png").path))
            assertNull(ScanFiles.inside(cache, null)); assertNull(ScanFiles.inside(cache, ""))
            // drop removes one file of the flow and nothing else
            val outside = File(cache, "keep.jpg").apply { writeBytes(byteArrayOf(9)) }
            ScanFiles.drop(cache, shot); ScanFiles.drop(cache, outside)
            assertFalse(shot.exists()); assertTrue(page.exists()); assertTrue(outside.exists())
            // clear: the folder goes, the rest of the cache stays; clearing twice is fine
            assertTrue(ScanFiles.clear(cache)); assertTrue(ScanFiles.clear(cache))
            assertFalse(ScanFiles.dir(cache).exists()); assertTrue(outside.exists())
        } finally { cache.deleteRecursively() }
    }

    /* ---------------- words ---------------- */

    @Test fun wordsInBothLanguages() {
        val ko = ScanStrings.of("ko"); val en = ScanStrings.of("en")
        assertEquals("완료 · 3쪽", ko.done(3))
        assertEquals("Done · 1 page", en.done(1)); assertEquals("Done · 3 pages", en.done(3))
        assertEquals("다시 찍기", ko.retake); assertEquals("다음 쪽 찍기", ko.next)
        assertEquals("원본", ko.original); assertEquals("문서", ko.document)
        assertEquals("2쪽 지우기", ko.deletePage(2)); assertEquals("Delete page 2", en.deletePage(2))
        assertEquals(4, ko.corners.size); assertEquals(4, en.corners.size)
        // anything but ko is English
        assertEquals(en.title, ScanStrings.of("fr").title)
        // every word is there in both (no empty labels for TalkBack)
        for (s in listOf(ko, en)) for (v in listOf(s.title, s.hint, s.notFound, s.close, s.rotate, s.original, s.document, s.look, s.preview, s.previewOpen,
            s.retake, s.next, s.opening, s.finding, s.flattening, s.nothingNow, s.pages, s.noCamera, s.noCameraBody, s.unavailable, s.failed,
            s.ok, s.discardQ, s.discard, s.keep, s.moveLeft, s.moveRight, s.moveUp, s.moveDown) + s.corners) assertTrue(v.isNotBlank())
    }

    /* ---------------- subsampling for the screen ---------------- */

    @Test fun bigPhotosAreSubsampledForTheScreen() {
        assertEquals(1, ScanImages.sampleFor(2000, 1500, 2048))
        assertEquals(2, ScanImages.sampleFor(4032, 3024, 2048)) // 12 MP -> 2016
        assertEquals(4, ScanImages.sampleFor(8160, 6120, 2048)) // 50 MP -> 2040
        assertEquals(16, ScanImages.sampleFor(3000, 17000, 2048)) // a long strip: 17000 / 8 is still over
        for ((w, h) in listOf(4000 to 3000, 8160 to 6120, 12000 to 9000)) assertTrue(maxOf(w, h) / ScanImages.sampleFor(w, h, 2048) <= 2048)
    }
}
