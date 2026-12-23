package com.falconoon.sealworks.scan

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The live scan's decisions, look by look, with no camera and no clock: when it shoots, what it says, the outline. */
class LiveTrackerTest {
    private val t = LiveTracker()
    private var now = 10_000L
    private var shots = 0
    private var view = LiveView(LiveLine.Search, 0f, null, false)

    /** a page around (cx, cy) in shares of a 3:4 frame; [w] and [h] its size */
    private fun page(cx: Float = 0.5f, cy: Float = 0.5f, w: Float = 0.6f, h: Float = 0.6f) =
        listOf(P(cx - w / 2, cy - h / 2), P(cx + w / 2, cy - h / 2), P(cx + w / 2, cy + h / 2), P(cx - w / 2, cy + h / 2))

    private fun look(q: List<P>?, dt: Long = 66, light: Float = 0.5f, settled: Boolean = true, canLight: Boolean = true): LiveView {
        now += dt
        view = t.see(now, light, q, 0.75f, settled, canLight)
        if (view.shoot) shots++
        return view
    }
    private fun looks(ms: Long, q: List<P>?, dt: Long = 66, light: Float = 0.5f, settled: Boolean = true, canLight: Boolean = true) {
        val end = now + ms
        while (now < end) look(q, dt, light, settled, canLight)
    }

    /* ---------------- shooting ---------------- */

    @Test fun aSteadyPageIsShotOnceAfter900Ms() {
        look(page())
        val from = now
        while (shots == 0 && now - from < 3000) {
            look(page())
            if (now - from < 900) assertEquals("not before 900 ms (${now - from})", 0, shots)
        }
        assertEquals(1, shots)
        assertTrue("at about 900 ms, was ${now - from}", now - from in 900..1000)
        looks(20_000, page())
        assertEquals("the same page isn't taken twice", 1, shots)
    }

    @Test fun theRingFillsWhileThePageIsSteady() {
        assertEquals(0f, look(page()).ring, 0f)
        var last = 0f
        while (shots == 0) { val r = look(page()).ring; assertTrue("$r after $last", r >= last && r <= 1f); last = r }
        assertEquals(1f, last, 0f)
        assertEquals("empty again after the shot", 0f, look(page()).ring, 0f)
    }

    @Test fun smallJitterIsSteady() {
        var i = 0
        while (shots == 0 && i < 40) look(page(0.5f + if (i++ % 2 == 0) 0.006f else -0.006f))
        assertEquals(1, shots)
    }

    @Test fun aPageThatKeepsDriftingIsNotShot() {
        // 4 % of the long side every 900 ms
        var y = 0.4f
        repeat(60) { look(page(cy = y, w = 0.5f, h = 0.5f)); y += 0.04f * 66 / 900 }
        assertEquals(0, shots)
    }

    @Test fun aMoveStartsTheWaitAgain() {
        looks(700, page())
        assertTrue(view.ring > 0.5f)
        assertTrue("the ring empties", look(page(cx = 0.55f)).ring < 0.2f)
        looks(700, page(cx = 0.55f))
        assertEquals(0, shots)
        looks(400, page(cx = 0.55f))
        assertEquals(1, shots)
    }

    @Test fun theLongSideIsTheMeasure() {
        // 1.9 % of the frame's height is steady; the same share of the width is less of the long side still
        look(page()); repeat(20) { i -> look(page(cx = 0.5f + if (i % 2 == 0) 0.024f else 0f)) }
        assertEquals("2.4 % of the width of a 3:4 frame is 1.8 % of its long side", 1, shots)
    }

    @Test fun oneMissedLookDoesNotStartAgain() {
        looks(500, page()); look(null); looks(450, page())
        assertEquals(1, shots)
    }

    @Test fun thePaperLostStartsAgain() {
        looks(700, page()); looks(400, null)
        assertEquals(0f, view.ring, 0f)
        assertNull("the outline goes with the paper", view.quad)
        looks(500, page())
        assertEquals(0, shots)
    }

    @Test fun focusAndExposureMustSettle() {
        looks(2000, page(), settled = false)
        assertEquals(0, shots)
        assertTrue("the ring waits just short of full", view.ring in 0.5f..0.95f)
        look(page())
        assertEquals(1, shots)
    }

    @Test fun aPageThatNeverGetsSharpIsLeftToTheShutter() {
        looks(6000, page(), settled = false)
        assertEquals(LiveLine.Manual, view.line)
    }

    @Test fun aPageCutByTheFramesEdgeIsNotShot() {
        looks(3000, listOf(P(0.1f, 0.0f), P(0.9f, 0.0f), P(0.9f, 0.8f), P(0.1f, 0.8f)))
        assertEquals(0, shots)
        assertNotNull("but it is outlined", view.quad)
        looks(3000, listOf(P(0.1f, 0.1f), P(1f, 0.1f), P(1f, 0.8f), P(0.1f, 0.8f)))
        assertEquals(0, shots)
    }

    @Test fun aSmallPageIsAskedCloser() {
        looks(3000, page(w = 0.4f, h = 0.4f)) // 16 %
        assertEquals(0, shots)
        assertEquals(LiveLine.Closer, view.line)
        looks(1200, page(w = 0.5f, h = 0.5f))
        assertEquals(1, shots)
    }

    @Test fun manualModeNeverShootsByItself() {
        t.auto = false
        looks(10_000, page())
        assertEquals(0, shots); assertEquals(0f, view.ring, 0f)
        assertEquals(LiveLine.Manual, view.line)
        t.auto = true
        looks(1200, page())
        assertEquals("back to auto", 1, shots)
    }

    /* ---------------- gaps between looks (a slow phone, a paused camera) ---------------- */

    @Test fun aSlowPhoneStillShootsAfterFiveLooks() {
        repeat(4) { look(page(), dt = 500) }
        assertEquals("900 ms went by, but only four looks", 0, shots)
        look(page(), dt = 500)
        assertEquals(1, shots)
    }

    @Test fun aSlowPhoneMayMissOne() {
        look(page(), dt = 500); look(page(), dt = 500); look(null, dt = 500); repeat(3) { look(page(), dt = 500) }
        assertEquals(1, shots)
    }

    @Test fun aHoleInTheLooksIsNotSteadiness() {
        repeat(4) { look(page()) }
        look(page(), dt = 30_000) // the screen was off
        assertEquals(0, shots)
        assertTrue(view.ring < 0.3f)
        assertTrue("nor eight seconds without a page", view.line != LiveLine.Manual)
    }

    /* ---------------- the next page ---------------- */

    @Test fun thePageRemovedAndAnotherPlacedIsShot() {
        looks(1200, page()); assertEquals(1, shots)
        looks(1500, null)
        looks(1200, page(cx = 0.48f))
        assertEquals(2, shots)
    }

    @Test fun aPageSwappedInTheSameSpotIsShot() {
        looks(1200, page()); assertEquals(1, shots)
        looks(400, null) // a hand over it, briefly
        looks(1200, page())
        assertEquals(2, shots)
    }

    @Test fun aPagePulledAwayFromTheStackIsShot() {
        looks(1200, page()); assertEquals(1, shots)
        repeat(3) { look(page(cx = 0.65f, w = 0.5f)) } // the outline jumps with the page pulled off
        looks(1200, page())
        assertEquals(2, shots)
    }

    @Test fun oneMissedOrOddLookDoesNotTakeThePageAgain() {
        looks(1200, page()); assertEquals(1, shots)
        looks(1000, page()); look(null); looks(3000, page())
        look(page(cx = 0.65f, w = 0.5f)); looks(3000, page())
        assertEquals(1, shots)
    }

    @Test fun aHandThatDriftsDoesNotTakeThePageAgain() {
        looks(1200, page()); assertEquals(1, shots)
        var x = 0.5f
        repeat(60) { x += 0.002f; look(page(cx = x)) } // 12 % of the width over four seconds, never a jump
        looks(3000, page(cx = x))
        assertEquals(1, shots)
    }

    @Test fun movingToAnotherPageBesideItIsShot() {
        looks(1200, page(w = 0.5f, h = 0.5f)); assertEquals(1, shots)
        var y = 0.5f
        repeat(36) { y -= 0.006f; look(page(cy = y, w = 0.5f, h = 0.5f)) } // 22 % of the long side
        looks(1200, page(cy = y, w = 0.5f, h = 0.5f))
        assertEquals(2, shots)
    }

    @Test fun theShutterCountsAsAShotOfThePageInView() {
        looks(400, page())
        t.shot(now)
        looks(5000, page())
        assertEquals("the page the shutter took isn't taken again", 0, shots)
        looks(500, null); looks(1200, page())
        assertEquals(1, shots)
    }

    @Test fun aPageFoundOnlyAfterTheShutterIsNotTakenAgain() {
        looks(1000, null)
        t.shot(now)
        looks(1000, null); looks(3000, page())
        assertEquals(0, shots)
    }

    @Test fun aFailedShotIsTriedAgain() {
        looks(1200, page()); assertEquals(1, shots)
        t.failed(now)
        assertEquals("it says so", LiveLine.Missed, look(page()).line)
        looks(1200, page())
        assertEquals(2, shots)
    }

    @Test fun aFailedShotIsSaidInManualModeTooAndThenTheShutterIsOffered() {
        t.auto = false; looks(500, page()); t.shot(now); looks(200, page()); t.failed(now)
        assertEquals(LiveLine.Missed, look(page()).line)
        looks(3500, page()); assertEquals(LiveLine.Manual, view.line)
    }

    @Test fun aCameraOpenedAgainStartsAfresh() {
        looks(1200, page()); assertEquals(1, shots)
        t.reset() // 다시 찍기: the same page, taken again
        assertEquals(LiveLine.Search, look(null).line)
        looks(1200, page())
        assertEquals(2, shots)
    }

    @Test fun backFromTheCheckTheSamePageIsNotTakenAgain() {
        looks(1200, page()); assertEquals(1, shots)
        now += 5000; t.back()
        looks(600, null) // the camera opens and hasn't found the paper yet
        looks(5000, page(cx = 0.55f))
        assertEquals(1, shots); assertEquals(LiveLine.Next, view.line)
        looks(400, null); looks(1200, page())
        assertEquals("another page put in its place", 2, shots)
    }

    @Test fun backFromTheCheckWithThePaperGoneOrMovedTheNextIsTaken() {
        looks(1200, page(w = 0.5f, h = 0.5f)); now += 5000; t.back()
        looks(1400, null); looks(1200, page(w = 0.5f, h = 0.5f)); assertEquals("gone", 2, shots)
        now += 5000; t.back()
        looks(1300, page(cy = 0.73f, w = 0.5f, h = 0.5f)); assertEquals("moved", 3, shots)
    }

    @Test fun aPageNotTakenYetIsTakenAfterTheCheck() {
        looks(1200, page()); looks(500, null); t.back()
        looks(1200, page()); assertEquals(2, shots)
    }

    /* ---------------- what it says ---------------- */

    @Test fun theLinesFollowOneAnother() {
        assertEquals(LiveLine.Search, look(null).line)
        looks(600, page())
        assertEquals(LiveLine.Hold, view.line)
        while (shots == 0) look(page())
        assertEquals("at once", LiveLine.Shot, view.line)
        looks(800, page()); assertEquals(LiveLine.Shot, view.line)
        looks(1000, page()); assertEquals(LiveLine.Next, view.line)
        looks(1000, null); assertEquals(LiveLine.Next, view.line)
        looks(700, page(cx = 0.45f)); assertEquals(LiveLine.Hold, view.line)
    }

    @Test fun theLineDoesNotFlicker() {
        looks(1000, null)
        look(page()); assertEquals(LiveLine.Search, view.line)
        look(null); look(null); assertEquals(LiveLine.Search, view.line)
    }

    @Test fun inTheDarkItOffersTheTorch() {
        looks(1000, null, light = 0.06f)
        assertEquals(LiveLine.Dark, view.line)
        looks(1000, null, light = 0.5f)
        assertEquals(LiveLine.Search, view.line)
        // the torch is on already, or there is none
        looks(1000, null, light = 0.06f, canLight = false)
        assertEquals(LiveLine.Search, view.line)
        // a page found in the dark is still taken
        looks(1200, page(), light = 0.06f)
        assertEquals(1, shots)
    }

    @Test fun eightSecondsWithoutAPageOfferTheShutter() {
        looks(7500, null); assertEquals(LiveLine.Search, view.line)
        looks(1200, null); assertEquals(LiveLine.Manual, view.line)
        looks(600, page()); assertEquals(LiveLine.Hold, view.line)
        looks(3000, null); assertTrue(view.line != LiveLine.Manual)
    }

    /* ---------------- corners that go round ---------------- */

    @Test fun cornersNamedFromAnotherCornerAreTheSamePage() {
        // a page turned about 45 degrees: which corner is nearest the origin flips between looks
        val q = listOf(P(0.5f, 0.2f), P(0.85f, 0.5f), P(0.5f, 0.8f), P(0.15f, 0.5f))
        var i = 0
        while (shots == 0 && i < 40) { look(q.drop(i % 2 * 3) + q.take(i % 2 * 3)); i++ }
        assertEquals(1, shots)
    }

    /* ---------------- the outline between looks ---------------- */

    @Test fun theOutlineGlidesToTheNewCorners() {
        val s = QuadSmoother()
        s.aim(page()); s.step(16f, true)
        assertEquals("the first one is where the page is", page(), s.quad)
        val to = page(cx = 0.55f)
        s.aim(to)
        var x = s.quad!![0].x
        repeat(20) { s.step(16f, true); assertTrue(s.quad!![0].x >= x && s.quad!![0].x <= to[0].x + 1e-4f); x = s.quad!![0].x }
        assertEquals(to[0].x, x, 0.003f)
        repeat(60) { s.step(16f, true) }
        assertFalse("at rest, nothing more to draw", s.step(16f, true))
    }

    @Test fun theOutlineFadesWhereThePageWasAndComesBackInPlace() {
        val s = QuadSmoother()
        s.aim(page()); repeat(20) { s.step(16f, true) }
        assertEquals(1f, s.alpha, 0f)
        s.aim(null); s.step(16f, true)
        assertTrue(s.alpha in 0.5f..0.99f); assertEquals(page(), s.quad)
        repeat(20) { s.step(16f, true) }
        assertEquals(0f, s.alpha, 0f); assertNull(s.quad)
        s.aim(page(cx = 0.4f)); s.step(16f, true)
        assertEquals("no flight from the old page", page(cx = 0.4f), s.quad)
    }

    @Test fun withoutAnimationsTheOutlineJumps() {
        val s = QuadSmoother()
        s.aim(page()); s.step(16f, false); assertEquals(1f, s.alpha, 0f)
        s.aim(page(cx = 0.55f)); s.step(16f, false); assertEquals(page(cx = 0.55f), s.quad)
        s.aim(null); assertFalse(s.step(16f, false)); assertEquals(0f, s.alpha, 0f)
    }

    @Test fun aFarPageIsNotSweptAcrossTheScreen() {
        val s = QuadSmoother()
        s.aim(page(cx = 0.35f, w = 0.4f)); s.step(16f, true)
        s.aim(page(cx = 0.75f, w = 0.4f)); s.step(16f, true)
        assertEquals(page(cx = 0.75f, w = 0.4f), s.quad)
    }

    /* ---------------- the frame on the screen ---------------- */

    @Test fun sharesOfTheFrameLandOnThePreview() {
        val box = ScanGeometry.fit(3f, 4f, 1080f, 2000f) // a 3:4 frame in a tall view: full width, bands above and below
        val a = ScanGeometry.shareToView(P(0f, 0f), 3f, 4f, box); val b = ScanGeometry.shareToView(P(1f, 1f), 3f, 4f, box)
        assertEquals(0f, a.x, 0.01f); assertEquals(280f, a.y, 0.01f)
        assertEquals(1080f, b.x, 0.01f); assertEquals(1720f, b.y, 0.01f)
        val p = P(0.31f, 0.77f)
        val back = ScanGeometry.viewToShare(ScanGeometry.shareToView(p, 3f, 4f, box), 3f, 4f, box)
        assertEquals(p.x, back.x, 1e-4f); assertEquals(p.y, back.y, 1e-4f)
    }

    @Test fun theLayoutThatShowsMoreOfThePreview() {
        // dp: a phone, the same turned, a Flip's cover screens, a Fold and a tablet open
        assertEquals(ScanLayout(column = true, small = false), ScanLayout.of(412f, 860f, true))
        assertEquals(ScanLayout(column = false, small = false), ScanLayout.of(860f, 390f, false))
        assertEquals(ScanLayout(column = false, small = true), ScanLayout.of(300f, 270f, true))
        assertEquals(ScanLayout(column = false, small = true), ScanLayout.of(512f, 260f, false))
        assertFalse(ScanLayout.of(376f, 360f, true).column)
        assertFalse(ScanLayout.of(673f, 800f, true).column)
        assertFalse(ScanLayout.of(1200f, 760f, false).column)
    }
}
