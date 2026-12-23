package com.falconoon.sealworks.scan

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

    /* ---------------- page looks ---------------- */

    @Test fun aSavedLookComesBack() { for (l in ScanLook.entries) assertEquals(l, ScanLook.of(l.code)) }
    @Test fun nothingSavedIsAColourDocument() { assertEquals(ScanLook.COLOR, ScanLook.of(null)); assertEquals(ScanLook.COLOR, ScanLook.of(9)) }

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

    /* ---------------- words ---------------- */

    @Test fun wordsInBothLanguages() {
        val ko = ScanStrings.of("ko"); val en = ScanStrings.of("en")
        // the spec's own words (2026-12-22-easy-flow-design.md, A)
        assertEquals(listOf("종이를 비춰 주세요", "조금 더 가까이 비춰 주세요", "그대로 잠깐만요", "찍었어요", "다음 쪽을 비춰 주세요", "어두워요. 손전등을 켜 보세요.", "셔터를 눌러 직접 찍어 주세요", "찍지 못했어요. 다시 찍어 주세요."),
            LiveLine.entries.map { ko.line(it) })
        assertEquals("카메라를 켜면 종이를 바로 찾아 드려요", ko.refused); assertEquals("카메라 허용하기", ko.allow); assertEquals("사진에서 고르기", ko.pick)
        assertEquals("이대로 쓸까요?", ko.checkQ); assertEquals("이대로 쓰기", ko.use); assertEquals("고치기", ko.fix); assertEquals("한 장 더 찍기", ko.more)
        assertEquals("모서리를 확인해 주세요", ko.doubtful); assertEquals("모서리 맞추기", ko.fixCorners); assertEquals("이대로 맞추기", ko.setCorners)
        assertEquals(listOf("원본", "컬러 문서", "회색조", "흑백"), ScanLook.entries.map { ko.look(it) })
        assertEquals(listOf("색 바꾸기", "돌리기", "다시 찍기", "이 쪽 지우기"), listOf(ko.changeLook, ko.rotate, ko.retake, ko.delete))
        assertEquals(listOf("닫기", "손전등", "자동", "수동", "완료"), listOf(ko.close, ko.torch, ko.auto, ko.manual, ko.done))
        assertEquals("완료, 3쪽", ko.donePages(3)); assertEquals("Done, 1 page", en.donePages(1)); assertEquals("Done, 3 pages", en.donePages(3))
        assertEquals(4, ko.corners.size); assertEquals(4, en.corners.size)
        // anything but ko is English
        assertEquals(en.title, ScanStrings.of("fr").title)
        // every word is there in both, and no English word was left in Korean (no empty labels for TalkBack)
        val words = ScanStrings::class.java.methods.filter { it.parameterCount == 0 && it.returnType == String::class.java && it.name.startsWith("get") }
        assertTrue(words.size > 40)
        for (w in words) {
            val k = w.invoke(ko) as String; val e = w.invoke(en) as String
            assertTrue(w.name, k.isNotBlank() && e.isNotBlank() && k != e)
            assertTrue("${w.name}: $e", e.none { it in '가'..'힣' })
        }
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
