package com.falconoon.sealworks.scan

import java.io.File
import java.nio.file.Files
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

/** The scan flow's steps and its pages' background work, with no screen, no camera and no Rust. */
class ScanModelTest {
    private val cache: File = Files.createTempDirectory("scan-model").toFile()
    private val flow = ScanFiles.newFlow()
    @After fun cleanUp() { cache.deleteRecursively() }

    private val m = ScanModel()
    private val quad = listOf(P(100f, 100f), P(900f, 100f), P(900f, 1300f), P(100f, 1300f))
    private fun file(kind: String) = ScanFiles.fresh(cache, flow, kind).apply { writeBytes(byteArrayOf(1)) }
    private fun shot() = ScanPage(file("shot")).also { m.add(it) }
    /** the background work as ScanActivity runs it, one step; false when there is nothing to do */
    private fun step(found: List<P>? = quad): Boolean {
        when (val j = m.nextJob() ?: return false) {
            is ScanJob.Find -> m.found(j.page, Found(1000, 1400, found))
            is ScanJob.Flatten -> m.flattened(j.page, ScanFlat(file("page"), 800, 1200, j.key))
        }
        return true
    }
    private fun work(found: List<P>? = quad) { while (step(found)) Unit }

    /* ---------------- the work behind the camera ---------------- */

    @Test fun pagesAreFoundAndFlattenedInOrder() {
        val a = shot(); val b = shot()
        assertSame(a, (m.nextJob() as ScanJob.Find).page); step()
        assertSame(a, (m.nextJob() as ScanJob.Flatten).page); step()
        assertSame(b, (m.nextJob() as ScanJob.Find).page)
        work()
        assertNull(m.nextJob())
        assertTrue(m.ready(a) && m.ready(b))
        assertEquals("컬러 문서 comes first", ScanLook.COLOR, a.flat!!.key.look)
    }

    @Test fun thePageInViewGoesFirst() {
        shot(); shot(); val c = shot()
        m.done(); m.at = 2
        assertSame(c, m.nextJob()!!.page)
    }

    @Test fun anotherLookFlattensEveryPageAgain() {
        val a = shot(); val b = shot(); work()
        val old = a.flat!!.file
        m.look = ScanLook.BW
        assertFalse(m.ready(a) || m.ready(b))
        assertNotNull("the old picture stays on screen meanwhile", a.flat)
        val gone = ArrayList<File>(); m.dropped = { gone.add(it) }
        work()
        assertTrue(m.ready(a) && m.ready(b))
        assertEquals(ScanLook.BW, b.flat!!.key.look)
        assertTrue("and its file goes after", old in gone)
        // back to a look: only what changed is done again
        m.look = ScanLook.BW; assertNull(m.nextJob())
    }

    @Test fun aChangeWhileFlatteningIsNotLost() {
        val a = shot(); step()
        val job = m.nextJob() as ScanJob.Flatten
        a.turns = 1 // turned while the page was being flattened
        val f = file("page")
        val gone = ArrayList<File>(); m.dropped = { gone.add(it) }
        m.flattened(a, ScanFlat(f, 800, 1200, job.key))
        assertFalse(m.ready(a))
        work()
        assertEquals(1, a.flat!!.key.turns)
        assertTrue(f in gone)
    }

    @Test fun aPageDeletedMeanwhileLeavesNoFile() {
        val a = shot(); step()
        val job = m.nextJob() as ScanJob.Flatten
        val gone = ArrayList<File>(); m.dropped = { gone.add(it) }
        m.delete(a)
        assertTrue(a.photo in gone)
        val f = file("page")
        m.flattened(a, ScanFlat(f, 800, 1200, job.key))
        assertTrue(f in gone)
        assertNull(m.nextJob())
    }

    @Test fun aPhotoThatCantBeReadGoesWithAMessage() {
        val a = shot(); val b = shot()
        m.done()
        m.failed(m.nextJob()!!, ScanMessage.Failed)
        assertEquals(listOf(b), m.pages.toList()); assertEquals(ScanMessage.Failed, m.message); assertFalse(a in m.pages)
        m.failed(m.nextJob()!!, ScanMessage.TooBig)
        assertEquals("nothing left to check", ScanStep.Camera, m.step)
    }

    /* ---------------- a page that can't be flattened (disk full, out of memory) is never lost ---------------- */

    /** the next job fails */
    private fun fail() = m.nextJob()!!.also { m.failed(it, ScanMessage.Failed) }

    @Test fun aGoodPageStaysWhenItsChangeFails() {
        val a = shot(); val b = shot(); work(); m.done()
        val gone = ArrayList<File>(); m.dropped = { gone.add(it) }
        val was = a.flat
        m.turn(); assertEquals(ScanNext.Wait, m.use())
        fail()
        assertEquals(listOf(a, b), m.pages.toList()); assertTrue(gone.isEmpty())
        assertSame(was, a.flat); assertEquals("as it was", 0, a.turns); assertTrue(m.ready(a))
        assertEquals(ScanMessage.NotMade, m.message); assertFalse(m.finishing)
        assertNull("not tried again by itself", m.nextJob())
        // 다시 해 보기 makes the same change again
        m.again(); work()
        assertEquals(1, a.flat!!.key.turns); assertNull(m.message)
    }

    @Test fun cornersThatFailGoBackAndCanBeSetAgain() {
        val a = shot(); work(); m.done(); m.fixCorners()
        val other = quad.map { P(it.x + 10, it.y) }
        m.setCorners(other); fail()
        assertEquals(quad, a.quad); assertNull(m.nextJob())
        m.fixCorners(); m.setCorners(other)
        assertNotNull("set again by hand: tried again", m.nextJob()); work()
        assertEquals(other, a.flat!!.key.quad)
    }

    @Test fun aLookThatFailsOnOnePageGoesOnWithTheOthers() {
        val a = shot(); val b = shot(); work(); m.done()
        m.chooseLook(ScanLook.BW); fail()
        assertSame(b, m.nextJob()!!.page); work()
        assertEquals(ScanLook.COLOR, a.flat!!.key.look); assertEquals(ScanLook.BW, b.flat!!.key.look)
        assertFalse("nothing is being made", m.working(a))
        // the same after a process death: the page it has is kept
        val back = ScanModel().apply { restore(m.save(), cache, flow) }
        assertEquals(ScanLook.COLOR, back.pages[0].flat!!.key.look)
        // 이대로 쓰기 takes what is shown; the same look chosen again tries again
        assertEquals(ScanNext.Finish, m.use())
        m.chooseLook(ScanLook.BW); work()
        assertEquals(ScanLook.BW, a.flat!!.key.look)
    }

    @Test fun aNewPhotoThatCantBeFlattenedStaysAndHoldsTheFinish() {
        val a = shot(); m.done(); step(); fail()
        assertEquals(listOf(a), m.pages.toList()); assertNull(m.nextJob()); assertFalse(m.working(a))
        assertEquals("tried again, never left out", ScanNext.Wait, m.use())
        assertSame(a, m.nextJob()!!.page); work()
        assertEquals(ScanNext.Finish, m.use())
    }

    @Test fun aFailureOfWhatWasChangedMeanwhileIsNothing() {
        val a = shot(); work(); m.done(); m.turn()
        val job = m.nextJob()!!
        m.turn(); m.failed(job, ScanMessage.Failed)
        assertNull(m.message); assertEquals(2, a.turns); work(); assertEquals(2, a.flat!!.key.turns)
    }

    /* ---------------- photos on their way: being written, or copied in from the picker ---------------- */

    @Test fun usingWaitsForPicturesStillBeingCopied() {
        shot(); work(); val c = m.expect(picked = true); assertTrue(m.importing)
        m.done(); assertEquals(ScanNext.Wait, m.use()); assertNull(m.nextJob()); assertTrue(m.finishing); assertTrue(m.waiting)
        val p = ScanPage(file("shot")); m.arrived(c, listOf(p))
        assertFalse(m.waiting || m.importing); assertEquals(2, m.pages.size); assertTrue("it goes on", m.finishing)
        work(); assertEquals(ScanNext.Finish, m.use())
    }

    @Test fun picturesThatDontComeStopTheWait() {
        shot(); work(); val c = m.expect(picked = true); m.done(); m.use()
        m.arrived(c, emptyList(), ScanMessage.TooBig)
        assertFalse(m.waiting || m.finishing); assertEquals(ScanMessage.TooBig, m.message)
    }

    @Test fun aRetakeReplacesItsPageHoweverLateItComes() {
        for (leave in listOf<() -> Unit>({ m.back() }, { m.done() })) {
            while (m.pages.isNotEmpty()) m.delete(m.pages[0])
            val a = shot(); val b = shot(); work(); m.done(); m.show(0); m.retake()
            val c = m.expect()
            assertTrue("one shot for one page", m.retaken)
            leave() // before the file is written
            val n = ScanPage(file("shot")); m.arrived(c, listOf(n))
            assertEquals(listOf(n, b), m.pages.toList()); assertFalse(a in m.pages)
        }
    }

    @Test fun aLatePhotoDoesntTakeThePlaceOfAPageChosenAfterIt() {
        val a = shot(); work(); val c = m.expect() // a photo for the end
        m.done(); m.retake()
        val n = ScanPage(file("shot")); m.arrived(c, listOf(n))
        assertEquals(listOf(a, n), m.pages.toList()); assertSame(a, m.replacing)
    }

    @Test fun theVolumeKeysAreTheShutterOnTheCameraScreen() {
        m.camera = CameraState.Opening; assertTrue("not the volume while it opens", m.volumeKeys)
        m.camera = CameraState.Up; assertTrue(m.volumeKeys)
        m.camera = CameraState.Refused; assertFalse(m.volumeKeys)
        m.camera = CameraState.Up; shot(); m.done(); assertFalse(m.volumeKeys)
    }

    /* ---------------- 이대로 쓸까요? ---------------- */

    @Test fun usingWaitsForTheWork() {
        shot(); shot(); m.done()
        assertEquals(ScanNext.Wait, m.use())
        assertTrue(m.finishing)
        work()
        assertEquals(ScanNext.Finish, m.use())
    }

    @Test fun aDoubtfulPageOpensFirst() {
        shot(); step(); step(); shot(); step(null); step(); shot(); work()
        m.done()
        assertEquals(ScanStep.Check, m.step); assertEquals(1, m.at)
        assertTrue(m.pages[1].doubtful)
    }

    @Test fun aPageFoundDoubtfulOnceTheCheckIsOpenComesForward() {
        val a = shot(); val b = shot(); m.done()
        assertEquals(0, m.at)
        m.found(a, Found(1000, 1400, quad)); m.found(b, Found(1000, 1400, null))
        assertEquals(1, m.at)
        // but not once the person has moved among the pages
        val c = ScanPage(file("shot")); m.add(c); m.show(0)
        m.found(c, Found(1000, 1400, null))
        assertEquals(0, m.at)
    }

    @Test fun usingADoubtfulPageAsItIsGoesToTheNextOne() {
        shot(); shot(); shot()
        while (step(null)) Unit
        m.done(); assertEquals(0, m.at)
        assertEquals(ScanNext.Look, m.use()); assertEquals(1, m.at)
        assertFalse(m.pages[0].doubtful)
        // corners set by hand settle a page too
        m.fixCorners(); assertEquals(ScanStep.Corners, m.step)
        m.setCorners(quad); assertEquals(ScanStep.Check, m.step); assertFalse(m.pages[1].doubtful)
        assertEquals("the last one is still open", ScanNext.Look, m.use()); assertEquals(2, m.at)
        assertEquals("its corners are flattened first", ScanNext.Wait, m.use())
        work()
        assertEquals(ScanNext.Finish, m.use())
    }

    @Test fun aDoubtfulPageFoundWhileWaitingStopsTheFinish() {
        shot(); val b = shot(); m.done()
        assertEquals(ScanNext.Wait, m.use())
        step(); step() // the first is fine
        m.found(b, Found(1000, 1400, null)); work()
        assertFalse(m.finishing); assertEquals(1, m.at); assertTrue(b.doubtful)
    }

    @Test fun theLiveOutlineHelpsWhenThePhotosCornersAreMissing() {
        val live = listOf(P(0.1f, 0.1f), P(0.9f, 0.1f), P(0.9f, 0.9f), P(0.1f, 0.9f))
        // found where the live outline was: sure
        val near = live.map { P(it.x * 1000, it.y * 1400) }
        assertEquals(near to false, ScanGeometry.corners(Found(1000, 1400, near), live))
        // not found in the photo: the live outline, to be checked
        val (q, doubt) = ScanGeometry.corners(Found(1000, 1400, null), live)
        assertEquals(100f, q[0].x, 0.01f); assertEquals(140f, q[0].y, 0.01f); assertTrue(doubt)
        // found somewhere else entirely: the photo's own, to be checked
        assertEquals(quad to false, ScanGeometry.corners(Found(1000, 1400, quad), null))
        assertTrue(ScanGeometry.corners(Found(1000, 1400, listOf(P(500f, 700f), P(900f, 700f), P(900f, 1300f), P(500f, 1300f))), live).second)
        // neither: inset, to be checked
        assertEquals(ScanGeometry.inset(1000, 1400) to true, ScanGeometry.corners(Found(1000, 1400, null), null))
    }

    /* ---------------- the steps ---------------- */

    @Test fun backGoesOneStepAndKeepsWhatWasDone() {
        assertEquals("nothing taken: the flow ends", ScanBack.Leave, m.back())
        shot(); work()
        assertEquals("pages would be lost: asked", ScanBack.Ask, m.back())
        m.done(); m.fixCorners()
        assertEquals(ScanBack.Stay, m.back()); assertEquals(ScanStep.Check, m.step)
        assertEquals(ScanBack.Stay, m.back()); assertEquals(ScanStep.Camera, m.step); assertEquals(1, m.pages.size)
    }

    @Test fun backWhileFinishingOnlyStopsFinishing() {
        shot(); m.done(); m.use(); assertTrue(m.finishing)
        assertEquals(ScanBack.Stay, m.back()); assertFalse(m.finishing); assertEquals(ScanStep.Check, m.step)
    }

    @Test fun aRetakeReplacesItsPageAndComesBack() {
        val a = shot(); val b = shot(); val c = shot(); work()
        m.done(); m.show(1); m.retake()
        assertEquals(ScanStep.Camera, m.step); assertSame(b, m.replacing)
        assertEquals("the old page is still there", 3, m.pages.size)
        val gone = ArrayList<File>(); m.dropped = { gone.add(it) }
        val n = shot()
        assertEquals(listOf(a, n, c), m.pages.toList())
        assertTrue(b.photo in gone && b.flat!!.file in gone)
        assertEquals(ScanStep.Check, m.step); assertEquals(1, m.at); assertNull(m.replacing)
    }

    @Test fun aRetakeGivenUpKeepsThePage() {
        val a = shot(); work(); m.done(); m.retake()
        assertEquals(ScanBack.Stay, m.back())
        assertEquals(ScanStep.Check, m.step); assertNull(m.replacing); assertEquals(listOf(a), m.pages.toList())
    }

    @Test fun onePageMoreIsAddedAtTheEnd() {
        shot(); shot(); work(); m.done(); m.more()
        assertEquals(ScanStep.Camera, m.step)
        val c = shot()
        assertSame(c, m.pages[2]); assertEquals("the camera stays for the next page", ScanStep.Camera, m.step)
    }

    @Test fun deletingTheLastPageGoesBackToTheCamera() {
        val a = shot(); val b = shot(); work(); m.done(); m.show(1)
        m.delete(b); assertEquals(0, m.at); assertEquals(ScanStep.Check, m.step)
        m.delete(a); assertEquals(ScanStep.Camera, m.step); assertEquals(ScanBack.Leave, m.back())
    }

    @Test fun doneWithNothingTakenDoesNothing() { m.done(); assertEquals(ScanStep.Camera, m.step) }

    /* ---------------- back after a process death ---------------- */

    @Test fun pagesComeBackWithTheirCornersTurnsAndLook() {
        val a = shot(); val b = shot(); work()
        a.turns = 3; m.look = ScanLook.GRAY; work()
        b.turns = 1 // changed, not flattened yet
        val c = shot(); c.live = quad.map { P(it.x / 1000, it.y / 1400) } // not even looked at yet
        m.done(); m.show(1); m.retake()
        val back = ScanModel().apply { restore(m.save(), cache, flow) }
        assertEquals(listOf(a.photo, b.photo, c.photo), back.pages.map { it.photo })
        assertEquals(listOf(3, 1, 0), back.pages.map { it.turns })
        assertEquals(quad, back.pages[0].quad); assertEquals(1000, back.pages[0].w); assertEquals(1400, back.pages[0].h)
        assertEquals(ScanLook.GRAY, back.look)
        assertTrue("flattened already", back.ready(back.pages[0])); assertFalse(back.ready(back.pages[1]))
        assertNull(back.pages[2].quad); assertEquals(4, back.pages[2].live!!.size)
        assertEquals(ScanStep.Camera, back.step); assertSame(back.pages[1], back.replacing); assertEquals(1, back.at)
    }

    @Test fun whatIsMissingOrOddIsLeftOut() {
        val a = shot(); val b = shot(); work(); m.done(); m.show(1); m.fixCorners()
        val saved = m.save()
        b.photo.delete(); a.flat!!.file.delete()
        val back = ScanModel().apply { restore(saved, cache, flow) }
        assertEquals(listOf(a.photo), back.pages.map { it.photo })
        assertNull("flattened again", back.pages[0].flat); assertEquals(0, back.at)
        assertEquals("the page whose corners were open is gone", ScanStep.Check, back.step)
        // another flow's files are not taken, and garbage is nothing
        assertEquals(0, ScanModel().apply { restore(saved, cache, ScanFiles.newFlow()) }.pages.size)
        val none = ScanModel().apply { restore("not json", cache, flow) }
        assertEquals(0, none.pages.size); assertEquals(ScanStep.Camera, none.step)
    }

    @Test fun aRestoredDoubtStaysADoubt() {
        shot(); work(null); m.done()
        assertTrue(ScanModel().apply { restore(m.save(), cache, flow) }.pages[0].doubtful)
    }

    /* ---------------- the camera's sizes and its turn ---------------- */

    private fun s(vararg v: Pair<Int, Int>) = v.map { Sz(it.first, it.second) }

    @Test fun picksFourByThreeSizes() {
        val p = CameraSizes.pick(
            preview = s(1920 to 1080, 1440 to 1080, 1600 to 1200, 640 to 480),
            looks = s(1920 to 1080, 1440 to 1080, 1280 to 960, 640 to 480),
            jpeg = s(8160 to 6120, 4080 to 3060, 4000 to 2252, 4000 to 3000, 1280 to 960))!!
        assertEquals(CameraSizes(Sz(1440, 1080), Sz(1280, 960), Sz(4080, 3060)), p)
    }

    @Test fun withoutFourByThreeAllThreeShareAShape() {
        val p = CameraSizes.pick(s(1920 to 1080, 1280 to 720), s(1280 to 720, 720 to 480), s(3840 to 2160, 1920 to 1080))!!
        assertEquals(CameraSizes(Sz(1280, 720), Sz(1280, 720), Sz(3840, 2160)), p)
        assertNull(CameraSizes.pick(emptyList(), emptyList(), emptyList()))
    }

    @Test fun onlyHugePhotosTakesTheSmallest() {
        assertEquals(Sz(8000, 6000), CameraSizes.pick(s(640 to 480), s(640 to 480), s(8000 to 6000, 12000 to 9000))!!.jpeg)
    }

    @Test fun aSessionThatFailsIsTriedWithSmallerSizes() {
        val all = s(1920 to 1080, 1440 to 1080, 1280 to 960, 640 to 480)
        assertEquals(CameraSizes(Sz(1280, 960), Sz(640, 480), Sz(4000, 3000)), CameraSizes.pick(all, all, s(4000 to 3000, 1280 to 960), less = true))
    }

    @Test fun aLensToldToFocusIsWaitedFor() {
        assertFalse(CameraFocus.done(null)); assertFalse(CameraFocus.done(0)); assertFalse("scanning", CameraFocus.done(3))
        assertTrue("locked", CameraFocus.done(4)); assertTrue("it couldn't: as sharp as it gets", CameraFocus.done(5))
    }

    @Test fun theFrameIsTurnedUprightForTheDisplay() {
        // a back camera mounted at 90 degrees: portrait, turned left, upside down, turned right
        assertEquals(listOf(1, 0, 3, 2), listOf(0, 90, 180, 270).map { CameraSizes.turns(90, it) })
        assertEquals(3, CameraSizes.turns(270, 0))
    }

    /* ---------------- the permission ---------------- */

    @Test fun theSettingsOpenOnlyWhenTheSystemWontAsk() {
        // refused for good: answered at once, with no dialog
        assertTrue(CameraAsk.toSettings(rationaleBefore = false, rationaleAfter = false, ms = 40))
        // the person has just refused, for the first or the last time, or put the question away
        assertFalse(CameraAsk.toSettings(false, true, 2000))
        assertFalse(CameraAsk.toSettings(true, false, 2000))
        assertFalse(CameraAsk.toSettings(false, false, 2500))
    }
}
