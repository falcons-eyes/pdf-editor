package com.falconoon.sealworks.frame

import com.falconoon.sealworks.BuildConfig
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class FrameTest {
    private val modes = """[{"id":"sign","label":"서명"},{"id":"cover","label":"가리기"},{"id":"pages","label":"페이지"},{"id":"check","label":"확인"}]"""
    private fun snap(view: String = "editor", compact: Boolean = true, mode: String = "sign") =
        """{"view":"$view","mode":"$mode","modes":$modes,"modeLabel":"모드","compact":$compact,"extra":1}"""

    private val ran = mutableListOf<String>()
    private val logged = mutableListOf<String>()
    private fun frame() = Frame(run = { ran += it }, log = { logged += it })

    private val barOn = "document.documentElement.classList.toggle(\"native-chrome\", true); void 0"
    private val barOff = "document.documentElement.classList.toggle(\"native-chrome\", false); void 0"

    @Test fun parsesTheCoreSnapshot() {
        val s = FrameState.parse(snap(mode = "cover"))!!
        assertEquals("editor", s.view)
        assertEquals("cover", s.mode)
        assertEquals(listOf("sign", "cover", "pages", "check"), s.modes.map { it.id })
        assertEquals("가리기", s.modes[1].label)
        assertEquals("모드", s.modeLabel)
        assertTrue(s.compact)
        assertTrue(s.modeBarShown)
    }

    @Test fun defaultsMissingKeys() {
        assertEquals(FrameState(), FrameState.parse("{}"))
    }

    @Test fun rejectsMalformed() {
        assertNull(FrameState.parse("nope"))
        assertNull(FrameState.parse("[1]"))
    }

    @Test fun keepsStateOnBadMessage() {
        val f = frame()
        var changes = 0
        f.onChange = { changes++ }
        f.receive("state", snap())
        val good = f.state
        f.receive("state", "{")
        assertEquals(good, f.state)
        assertEquals(1, changes)
    }

    @Test fun setModeClicksThePageButton() {
        val f = frame()
        f.receive("state", snap())
        assertTrue(f.setMode("pages"))
        assertEquals("document.querySelector(\"#mode-bar [data-mode-btn=\\\"pages\\\"]\")?.click(); void 0", ran.last())
    }

    @Test fun setModeRefusesUnknownIds() {
        val f = frame()
        f.receive("state", snap())
        val before = ran.size
        assertFalse(f.setMode("x\"]); alert(1); //"))
        assertEquals(before, ran.size)
        f.receive("state", snap(view = "home"))
        val atHome = ran.size
        assertFalse(f.setMode("sign"))
        assertEquals(atHome, ran.size)
    }

    @Test fun togglesTheBarClassOnChange() {
        val f = frame()
        f.receive("state", snap())
        assertEquals(listOf(barOn), ran)
        f.receive("state", snap(mode = "cover"))
        assertEquals(listOf(barOn), ran)
        f.receive("state", snap(view = "loading"))
        assertEquals(listOf(barOn, barOff), ran)
    }

    @Test fun readyResetsTheBarClass() {
        val f = frame()
        f.receive("state", snap())
        f.receive("frame", "ready")
        f.receive("state", snap())
        assertEquals(listOf(barOn, barOn), ran)
    }

    private val chrome = """"title":"계약서.pdf","subtitle":"3쪽","doneLabel":"완료","doneDisabled":true,"doneHidden":true,"openLabel":"열기","backLabel":"뒤로","moreLabel":"더 보기","libLabel":"서명·도장","libOpen":true,"verifyLabel":"봉인 확인","verifyShown":true,"sideOpen":true"""
    private fun state(view: String, sideOpen: Boolean = false) =
        """{"view":"$view","mode":"sign","modes":$modes,"compact":false,"sideOpen":$sideOpen}"""

    @Test fun parsesTheChromeKeys() {
        val s = FrameState.parse("""{"view":"editor",$chrome}""")!!
        assertEquals("계약서.pdf", s.title)
        assertEquals("3쪽", s.subtitle)
        assertEquals("완료", s.doneLabel)
        assertTrue(s.doneDisabled)
        assertTrue(s.doneHidden)
        assertEquals("열기", s.openLabel)
        assertEquals("뒤로", s.backLabel)
        assertEquals("더 보기", s.moreLabel)
        assertEquals("서명·도장", s.libLabel)
        assertTrue(s.libOpen)
        assertEquals("봉인 확인", s.verifyLabel)
        assertTrue(s.verifyShown)
        assertTrue(s.sideOpen)
        val d = FrameState.parse("""{"view":"editor"}""")!!
        assertEquals("", d.title)
        assertEquals("", d.doneLabel)
        assertFalse(d.doneDisabled)
        assertFalse(d.verifyShown)
        assertFalse(d.sideOpen)
    }

    @Test fun chromeShowsInTheEditorAndTheLibrary() {
        assertTrue(FrameState.parse(state("editor"))!!.chromeShown)
        assertTrue(FrameState.parse(state("home"))!!.chromeShown)
        assertFalse(FrameState.parse(state("loading"))!!.chromeShown)
        assertTrue(FrameState.parse(snap(compact = false))!!.modeBarShown)
        assertFalse(FrameState.parse(state("home"))!!.modeBarShown)
    }

    @Test fun chromeClassFollowsTheView() {
        val f = frame()
        f.receive("state", state("home"))
        assertEquals(listOf(barOn), ran)
        f.receive("state", state("home"))
        assertEquals(listOf(barOn), ran)
        f.receive("state", state("loading"))
        assertEquals(listOf(barOn, barOff), ran)
        f.receive("state", state("home"))
        f.receive("frame", "ready")
        f.receive("state", state("home"))
        assertEquals(listOf(barOn, barOff, barOn, barOn), ran)
    }

    @Test fun pressRunsOnlyKnownIds() {
        val f = frame()
        assertTrue(f.press("btn-done"))
        assertEquals("document.getElementById(\"btn-done\")?.click(); void 0", ran.last())
        val before = ran.size
        assertFalse(f.press("btn-done\"); alert(1); (\""))
        assertFalse(f.press("bb-unknown"))
        assertEquals(before, ran.size)
    }

    @Test fun goHomeOnlyFromTheEditor() {
        val f = frame()
        f.receive("state", state("editor"))
        assertTrue(f.goHome())
        assertEquals("window.__pdfe?.showHome(); void 0", ran.last())
        f.receive("state", state("home"))
        val before = ran.size
        assertFalse(f.goHome())
        assertEquals(before, ran.size)
    }

    @Test fun insetsAreSentOnceAndAgainAfterReady() {
        val f = frame()
        f.setInsets(80, 0, 80)
        assertEquals(1, ran.size)
        val js = ran.last()
        for (k in listOf("--native-top", "'80px'", "--native-bottom", "'0px'", "--native-bar")) assertTrue(js, js.contains(k))
        f.setInsets(80, 0, 80)
        assertEquals(1, ran.size)
        f.setInsets(24, 0, 24)
        assertEquals(2, ran.size)
        f.receive("frame", "ready")
        f.setInsets(24, 0, 24)
        assertEquals(3, ran.size)
    }

    @Test fun scrollTucksTheBarsAwayAndViewChangesBringThemBack() {
        val f = frame()
        var changes = 0
        f.onChange = { changes++ }
        f.receive("state", state("home"))
        val c0 = changes
        f.receive("scroll", """{"y":400,"dy":30}""")
        assertTrue(f.barsAway)
        f.receive("scroll", """{"y":20,"dy":-30}""")
        assertFalse(f.barsAway)
        f.receive("scroll", """{"y":400,"dy":30}""")
        f.receive("state", state("editor"))
        assertFalse(f.barsAway)
        f.receive("scroll", """{"y":400,"dy":30}""")
        assertTrue(f.barsAway)
        f.receive("state", state("editor", sideOpen = true))
        assertFalse(f.barsAway)
        assertTrue(changes >= c0 + 6)
        f.receive("scroll", """{"y":400,"dy":30}""")
        val c1 = changes
        f.receive("scroll", "nope")
        f.receive("scroll", """{"dy":"x"}""")
        assertEquals(c1, changes)
    }

    @Test fun showBarsBringsThemBackOnce() {
        val f = frame()
        var changes = 0
        f.onChange = { changes++ }
        f.receive("state", state("editor"))
        f.receive("scroll", """{"y":400,"dy":30}""")
        assertTrue(f.barsAway)
        val c0 = changes
        f.showBars()
        assertFalse(f.barsAway)
        assertEquals(c0 + 1, changes)
        f.showBars()
        assertEquals(c0 + 1, changes)
    }

    @Test fun showBarsIgnoresTheRelayoutsScrollForASecond() {
        var t = 10_000L
        val f = Frame(run = { ran += it }, log = { logged += it }, now = { t })
        f.receive("state", state("editor"))
        f.showBars()
        t += 500
        f.receive("scroll", """{"y":1570,"dy":1570}""")
        assertFalse(f.barsAway)
        t += 600
        f.receive("scroll", """{"y":1600,"dy":30}""")
        assertTrue(f.barsAway)
    }

    @Test fun frameIsOffInRelease() {
        if (BuildConfig.BUILD_TYPE == "release") assertFalse(BuildConfig.NATIVE_FRAME)
    }
}
