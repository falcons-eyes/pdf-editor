package com.falconoon.sealworks.frame

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import com.falconoon.sealworks.BuildConfig
import com.falconoon.sealworks.textZoomFor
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
        assertTrue(ran.last(), ran.last().endsWith("document.querySelector(\"#mode-bar [data-mode-btn=\\\"pages\\\"]\")?.click(); void 0"))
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
    private fun state(view: String, sideOpen: Boolean = false, compact: Boolean = true) =
        """{"view":"$view","mode":"sign","modes":$modes,"compact":$compact,"sideOpen":$sideOpen}"""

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
        assertTrue(FrameState.parse(snap(compact = true))!!.modeBarShown)
        assertFalse(FrameState.parse(state("home"))!!.modeBarShown)
    }

    // the phone's steps (easy flow) fill the screen: none of the frame's bars, whatever is open under them
    @Test fun noChromeOverThePagesOwnSteps() {
        val s = FrameState.parse(state("flow"))!!
        assertFalse(s.chromeShown)
        assertFalse(s.modeBarShown)
        assertFalse(s.libBarShown)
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

    // sign here mode (core.js: kiosk = html.ks-on): the page's full screen, with none of the frame's bars over it
    private fun kioskState(view: String = "editor", kiosk: Boolean = true, compact: Boolean = true) =
        """{"view":"$view","mode":"sign","modes":$modes,"compact":$compact,"doneLabel":"완료","kiosk":$kiosk}"""

    @Test fun parsesSignHereMode() {
        assertTrue(FrameState.parse(kioskState())!!.kiosk)
        assertFalse(FrameState.parse(kioskState(kiosk = false))!!.kiosk)
        assertFalse(FrameState.parse(state("editor"))!!.kiosk)
        // anything but a boolean is not sign here mode (optBoolean reads "true" as true, as for every other key)
        assertFalse(FrameState.parse("""{"view":"editor","compact":true,"kiosk":1}""")!!.kiosk)
    }

    @Test fun signHereModeDrawsNoneOfTheFrame() {
        for (compact in listOf(true, false)) {
            val s = FrameState.parse(kioskState(compact = compact))!!
            assertFalse(s.chromeShown)
            assertFalse(s.modeBarShown)
            assertFalse(s.libBarShown)
        }
        // started from the Library (a saved form): no Library bar either
        val home = FrameState.parse(kioskState(view = "home"))!!
        assertFalse(home.chromeShown)
        assertFalse(home.libBarShown)
        assertTrue(FrameState.parse(state("home"))!!.libBarShown)
        assertTrue(FrameState.parse(state("home", compact = false))!!.libBarShown)
    }

    @Test fun signHereModeTakesTheBarClassAwayAndEndingItBringsItBack() {
        val f = frame()
        f.receive("state", kioskState(kiosk = false))
        f.receive("state", kioskState())
        f.receive("state", kioskState(kiosk = false))
        assertEquals(listOf(barOn, barOff, barOn), ran)
    }

    @Test fun signHereModePressesNothingOfThePage() {
        val f = frame()
        f.receive("state", kioskState())
        val before = ran.size
        // 완료 would open the save sheet, a mode would change the editor under the person signing, back would leave
        for (id in Frame.PRESSABLE) assertFalse(id, f.press(id))
        assertFalse(f.setMode("cover"))
        assertFalse(f.goHome())
        assertEquals(before, ran.size)
        // once staff end it, the bars work again
        f.receive("state", kioskState(kiosk = false))
        assertTrue(f.press("btn-done"))
        assertTrue(f.setMode("cover"))
        assertTrue(f.goHome())
    }

    @Test fun pressRunsOnlyKnownIds() {
        val f = frame()
        assertTrue(f.press("btn-done"))
        assertTrue(ran.last(), ran.last().endsWith("document.getElementById(\"btn-done\")?.click(); void 0"))
        val before = ran.size
        assertFalse(f.press("btn-done\"); alert(1); (\""))
        assertFalse(f.press("bb-unknown"))
        assertEquals(before, ran.size)
    }

    @Test fun goHomeOnlyFromTheEditor() {
        val f = frame()
        f.receive("state", state("editor"))
        assertTrue(f.goHome())
        assertTrue(ran.last(), ran.last().contains("window.__pdfe?.showHome()"))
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
        assertEquals(3, ran.size)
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

    // the page's wide layout (880px and up) keeps its own toolbar and panels: native draws nothing there yet
    @Test fun chromeStaysThePagesInItsWideLayout() {
        val wide = FrameState.parse(state("editor", compact = false))!!
        assertFalse(wide.chromeShown)
        assertFalse(wide.modeBarShown)
        assertFalse(FrameState.parse(state("home", compact = false))!!.chromeShown)
        val f = frame()
        f.receive("state", state("editor", compact = false))
        assertEquals(listOf(barOff), ran)
    }

    // a web dialog is modal: the native bars don't reach past it to the page behind
    @Test fun pressesAndModesWaitWhileAWebDialogIsOpen() {
        val f = frame()
        f.receive("state", state("editor"))
        ran.clear()
        f.press("btn-done")
        f.setMode("cover")
        assertEquals(2, ran.size)
        for (js in ran) assertTrue(js, js.startsWith("if(!document.querySelector(\"dialog[open]\"))"))
    }

    // the top bar's back does what the system Back does: an open web dialog closes first
    @Test fun goHomeClosesAnOpenWebDialogFirst() {
        val f = frame()
        f.receive("state", state("editor"))
        assertTrue(f.goHome())
        val js = ran.last()
        for (k in listOf("dialog[open]", "\"cancel\"", ".close()", "showHome()")) assertTrue(js, js.contains(k))
        assertTrue(js, js.indexOf(".close()") < js.indexOf("showHome()"))
    }

    // a fresh document gets the insets again without waiting for the window to change
    @Test fun insetsAreReplayedForAFreshDocument() {
        val f = frame()
        f.setInsets(80, 0, 80)
        f.receive("frame", "ready")
        assertEquals(2, ran.size)
        assertEquals(ran[0], ran[1])
        f.setInsets(80, 0, 80)
        assertEquals(2, ran.size)
    }

    // what the frame reports covers the system bars even while it draws nothing
    @Test fun coveredInsetsWithAndWithoutTheBars() {
        assertEquals(Triple(80, 0, 80), coveredInsets(chrome = true, topShown = true, bottomBar = true, statusDp = 24, navDp = 48))
        assertEquals(Triple(80, 0, 24), coveredInsets(chrome = true, topShown = false, bottomBar = true, statusDp = 24, navDp = 48))
        assertEquals(Triple(80, 48, 80), coveredInsets(chrome = true, topShown = true, bottomBar = false, statusDp = 24, navDp = 48))
        assertEquals(Triple(24, 48, 24), coveredInsets(chrome = false, topShown = false, bottomBar = true, statusDp = 24, navDp = 48))
    }

    // 2.0 ships the frame: every build type has it unless Gradle gets -PsealworksFrame=false (kept for one release)
    @Test fun frameIsOnInEveryBuildUnlessSwitchedOff() {
        assertEquals(System.getProperty("sealworksFrame") != "false", BuildConfig.NATIVE_FRAME)
    }

    // phase 2b: the sheet, the selection bar and the floating controls

    @Test fun parsesTheFloatingKeys() {
        val s = FrameState.parse("""{"undoLabel":"실행 취소","redoLabel":"다시 실행","canUndo":true,"canRedo":true,"zoom":"100%","zoomIn":"확대","zoomOut":"축소",
            "pill":"2 / 6","sideTitle":"가리기","closeLabel":"닫기",
            "selBar":[{"id":"sb-dup","label":"복제","disabled":false,"danger":false},{"label":"no id"},{"id":"sb-del","label":"삭제","disabled":true,"danger":true}]}""")!!
        assertEquals("실행 취소", s.undoLabel); assertEquals("다시 실행", s.redoLabel)
        assertTrue(s.canUndo); assertTrue(s.canRedo)
        assertEquals("100%", s.zoom); assertEquals("확대", s.zoomIn); assertEquals("축소", s.zoomOut)
        assertEquals("2 / 6", s.pill); assertEquals("가리기", s.sideTitle); assertEquals("닫기", s.closeLabel)
        assertEquals(listOf(FrameState.Button("sb-dup", "복제", false, false), FrameState.Button("sb-del", "삭제", true, true)), s.selBar)
        val d = FrameState.parse("{}")!!
        assertEquals("", d.undoLabel); assertFalse(d.canUndo); assertEquals(emptyList<FrameState.Button>(), d.selBar)
    }

    @Test fun parsesAPanel() {
        val p = FramePanel.parse("""{"side":"home-side","open":true,"mode":"lib","title":"서명·도장","nodes":[
            {"t":"head","title":"서명·도장","hint":"2개"},
            {"t":"seg","items":[{"t":"button","ref":"3","label":"A","on":true},{"t":"button","ref":"4","label":"B"}]},
            {"t":"assets","items":[{"t":"asset","ref":"5","label":"sig","alt":"6","altLabel":"보관함에서 빼기","src":null}]}]}""")!!
        assertEquals("home-side", p.side); assertTrue(p.open); assertEquals("lib", p.mode); assertEquals("서명·도장", p.title)
        assertEquals(listOf("head", "seg", "assets"), p.nodes.map { it.t })
        assertEquals("2개", p.nodes[0].hint)
        assertEquals(listOf("3", "4"), p.nodes[1].items!!.map { it.ref })
        assertEquals(true, p.nodes[1].items!![0].on); assertNull(p.nodes[1].items!![1].on)
        val a = p.nodes[2].items!![0]
        assertEquals("6", a.alt); assertEquals("보관함에서 빼기", a.altLabel); assertNull(a.src)
        assertNull(FramePanel.parse("[]"))
        assertNull(FramePanel.parse("nope"))
    }

    @Test fun anOpenPanelBringsTheBarsBack() {
        val f = frame()
        var changes = 0
        f.receive("state", snap(view = "home"))
        f.onChange = { changes++ }
        f.receive("scroll", """{"y":400,"dy":30}""")
        assertTrue(f.barsAway)
        changes = 0
        f.receive("panel", """{"side":"home-side","open":true,"nodes":[]}""")
        assertFalse(f.barsAway)
        assertTrue(f.panel.open)
        assertTrue(changes >= 1)
        f.receive("panel", """{"side":"home-side","open":false,"nodes":[]}""")
        f.receive("scroll", """{"y":400,"dy":30}""")
        assertTrue(f.barsAway)
        f.receive("panel", """{"side":"home-side","open":false,"nodes":[]}""")
        assertTrue(f.barsAway)
    }

    @Test fun webLayerFollowsTheLayerPost() {
        val f = frame()
        var changes = 0
        f.onChange = { changes++ }
        f.receive("layer", """{"dialog":true,"menu":false}""")
        assertTrue(f.webLayer)
        // a page menu is native from 2c: it doesn't make the sheet step aside
        f.receive("layer", """{"dialog":false,"menu":true}""")
        assertFalse(f.webLayer)
        f.receive("layer", """{"dialog":false,"menu":false}""")
        assertFalse(f.webLayer)
        f.receive("layer", "x")
        assertFalse(f.webLayer)
        assertEquals(2, changes)
    }

    @Test fun actRunsOnlyRefsAndKnownOps() {
        val f = frame()
        assertTrue(f.act("12", "click"))
        assertTrue(ran.last(), ran.last() == "window.__frameAct?.(\"12\", \"click\", null); void 0")
        assertTrue(f.act("7", "commit", "a\"b"))
        assertTrue(ran.last(), ran.last().contains("\"commit\", \"a\\\"b\")"))
        assertTrue(f.act("7", "check", true))
        assertTrue(ran.last(), ran.last().contains("\"check\", true)"))
        assertTrue(f.act("7", "input", 2.5))
        assertTrue(ran.last(), ran.last().contains("\"input\", 2.5)"))
        val n = ran.size
        assertFalse(f.act("1;alert(1)", "click"))
        assertFalse(f.act("7", "eval"))
        assertFalse(f.act("7", "input", listOf(1)))
        assertFalse(f.act("", "click"))
        assertEquals(n, ran.size)
    }

    @Test fun closeSheetOnlyWhileOpen() {
        val f = frame()
        assertFalse(f.closeSheet())
        assertTrue(ran.isEmpty())
        f.receive("panel", """{"side":"ed-side","open":true,"nodes":[]}""")
        assertTrue(f.closeSheet())
        assertEquals("window.__pdfe?.closeSheet(); void 0", ran.last())
    }

    @Test fun sheetInsetIsSentOnceAndAgainAfterReady() {
        val f = frame()
        f.setSheetInset(300)
        assertEquals(1, ran.size)
        assertTrue(ran.last().contains("--native-sheet") && ran.last().contains("'300px'"))
        f.setSheetInset(300)
        assertEquals(1, ran.size)
        f.receive("frame", "ready")
        assertTrue(ran.any { it !== ran[0] && it.contains("--native-sheet") && it.contains("'300px'") })
    }

    @Test fun floatInsetIsSentOnceAndAgainAfterReady() {
        val f = frame()
        f.setFloatInset(60)
        assertEquals(1, ran.size)
        assertTrue(ran.last().contains("--native-float") && ran.last().contains("'60px'"))
        f.setFloatInset(60)
        assertEquals(1, ran.size)
        f.receive("frame", "ready")
        assertTrue(ran.any { it !== ran[0] && it.contains("--native-float") && it.contains("'60px'") })
    }

    @Test fun aCommitRunsEvenWithAWebDialogOpen() {
        // a field typed into before a dialog opened over the sheet still reaches the page; a press waits for the dialog
        val f = frame()
        f.act("7", "commit", "50")
        assertTrue(ran.last(), ran.last().startsWith("window.__frameAct?.(\"7\", \"commit\", \"50\")"))
        f.act("7", "click")
        // the adapter decides: a control in a dialog only while that dialog is open, others only while none is
        assertEquals("window.__frameAct?.(\"7\", \"click\", null); void 0", ran.last())
    }

    @Test fun backOnADialogSheetIsThePagesBack() {
        val f = frame()
        assertFalse(f.backDialog("dlg-about"))
        f.receive("dialog", """{"id":"dlg-about","title":"About","body":[],"foot":[]}""")
        val before = ran.size
        assertTrue(f.backDialog("dlg-about"))
        assertEquals("window.__frameBack?.(\"dlg-about\"); void 0", ran.last())
        assertFalse(f.backDialog("dlg-save"))
        assertEquals(before + 1, ran.size)
    }

    @Test fun aSnackbarSpeaks() {
        assertEquals(androidx.compose.ui.semantics.LiveRegionMode.Assertive, toastLiveRegion(true))
        assertEquals(androidx.compose.ui.semantics.LiveRegionMode.Polite, toastLiveRegion(false))
    }

    @Test fun pressAllowsTheFloatingControls() {
        val f = frame()
        for (id in listOf("btn-undo", "btn-redo", "btn-zoom-in", "btn-zoom-out", "btn-fit-w", "sb-adjust", "sb-dup", "sb-move", "sb-gan", "sb-del")) {
            assertTrue(id, f.press(id))
            assertTrue(ran.last(), ran.last().endsWith("document.getElementById(\"$id\")?.click(); void 0"))
        }
        assertFalse(f.press("sb-other"))
    }
    // ---- 2c: menus, dialogs and toasts ----
    private var t = 0L
    private fun clocked() = Frame(run = { ran += it }, log = { logged += it }, now = { t })
    private val menuJson = """{"ref":"12","label":"완료","items":[{"t":"item","ref":"13","label":"저장"}],"x":10,"y":20}"""
    private val aboutJson = """{"id":"dlg-about","title":"정보","body":[{"t":"text","text":"v2"}],"foot":[{"t":"button","ref":"5","label":"닫기","primary":true}]}"""

    @Test fun menuPostOpensAMenuAndPickRunsShellMenu() {
        val f = clocked()
        var changed = 0
        f.onChange = { changed++ }
        f.receive("menu", menuJson)
        assertEquals(1, changed)
        val m = f.overlays.menu!!
        assertEquals("저장", m.items[0].label)
        assertNull(m.anchor)
        assertEquals(10.0, m.x, 0.0)
        assertTrue(f.pickMenu("13"))
        assertTrue(ran.last(), ran.last().contains("window.__shellMenu?.(\"12\", \"13\")"))
        assertNull(f.overlays.menu)
        assertFalse(f.pickMenu(null))
    }

    @Test fun aMenuRightAfterDoneHangsFromDone() {
        val f = clocked()
        t = 0; f.press("btn-done")
        t = 500; f.receive("menu", menuJson)
        assertEquals("btn-done", f.overlays.menu!!.anchor)
        f.pickMenu(null)
        t = 0; f.press("btn-more")
        t = 1600; f.receive("menu", menuJson)
        assertNull(f.overlays.menu!!.anchor)
    }

    @Test fun dismissingAMenuRunsShellMenuWithNull() {
        val f = clocked()
        f.receive("menu", menuJson)
        assertTrue(f.pickMenu(null))
        assertTrue(ran.last(), ran.last().contains("window.__shellMenu?.(\"12\", null)"))
        f.receive("menu", menuJson)
        assertFalse(f.pickMenu("1a"))
        assertTrue(f.overlays.menu != null)
    }

    @Test fun thePageClosingItsMenuClosesTheNativeOne() {
        val f = clocked()
        f.receive("menu", menuJson)
        var changed = 0
        f.onChange = { changed++ }
        f.receive("layer", """{"dialog":false,"menu":false}""")
        assertNull(f.overlays.menu)
        assertTrue(changed >= 1)
        changed = 0
        f.receive("layer", """{"dialog":false,"menu":true}""")
        assertNull(f.overlays.menu)
        assertEquals(0, changed)
    }

    @Test fun aMenuDoesNotMakeTheSheetStepAside() {
        val f = clocked()
        f.receive("layer", """{"dialog":false,"menu":true}""")
        assertFalse(f.webLayer)
        f.receive("layer", """{"dialog":true,"menu":false}""")
        assertTrue(f.webLayer)
    }

    @Test fun dialogPostsOpenAndCloseTheDialog() {
        val f = clocked()
        f.receive("dialog", aboutJson)
        val d = f.overlays.dialog!!
        assertEquals("dlg-about", d.id)
        assertEquals("정보", d.title)
        assertEquals("v2", d.body[0].text)
        assertEquals(true, d.foot[0].primary)
        f.receive("dialog", "null")
        assertNull(f.overlays.dialog)
        assertNull(FrameDialog.parse("""{"id":"","title":"x"}"""))
        assertNull(FrameDialog.parse("[1]"))
    }

    @Test fun cancellingADialogAsksThePageAndKeepsItUntilThePageCloses() {
        val f = clocked()
        f.receive("dialog", aboutJson)
        assertTrue(f.cancelDialog("dlg-about"))
        assertTrue(ran.last(), ran.last().contains("document.getElementById(\"dlg-about\")") && ran.last().contains("\"cancel\""))
        assertTrue(f.overlays.dialog != null)
        val n = ran.size
        assertFalse(f.cancelDialog("dlg-save"))
        assertEquals(n, ran.size)
    }

    @Test fun toastPostsListTheToasts() {
        val f = clocked()
        f.receive("toast", """[{"id":"7","text":"저장했습니다","err":false,"actions":[{"ref":"8","label":"열기"}]}]""")
        assertEquals(1, f.overlays.toasts.size)
        assertEquals(FrameToast.Action("8", "열기"), f.overlays.toasts[0].actions[0])
        assertFalse(f.overlays.toasts[0].err)
        f.receive("toast", "oops")
        assertEquals(1, f.overlays.toasts.size)
        f.receive("toast", "[]")
        assertTrue(f.overlays.toasts.isEmpty())
    }

    @Test fun holdingAToastRunsShellToast() {
        val f = clocked()
        assertTrue(f.holdToast("7", true))
        assertTrue(ran.last(), ran.last().contains("window.__shellToast?.(\"7\", true)"))
        assertFalse(f.holdToast("x", true))
    }

    @Test fun aControlInsideAnOpenDialogIsPressed() {
        val f = clocked()
        // the adapter's __frameAct lets a control in an open dialog through (desktop/test/workflows-native-frame.mjs)
        f.act("5", "click")
        assertEquals("window.__frameAct?.(\"5\", \"click\", null); void 0", ran.last())
        f.press("btn-done")
        assertTrue(ran.last(), ran.last().startsWith("if(!document.querySelector(\"dialog[open]\")) document"))
    }

    @Test fun aFreshDocumentDropsTheOverlays() {
        val f = clocked()
        f.receive("menu", menuJson)
        f.receive("dialog", aboutJson)
        f.receive("toast", """[{"id":"7","text":"x"}]""")
        f.receive("frame", "ready")
        assertEquals(FrameOverlays(), f.overlays)
    }

    // Motion (Design 9): which way a panel moves when the sheet's content changes. A mode's panel is titled with the
    // mode's label (the page's syncSheetTitle), which is how the frame knows the mode without the state's own post
    private val modeLabels = listOf("sign" to "Sign & stamp", "cover" to "Cover", "pages" to "Pages", "check" to "Check").map { FrameState.Mode(it.first, it.second) }
    private fun lib(mode: String) = PanelKey("ed-side", "lib", modeLabels.first { it.id == mode }.label)

    @Test fun aPanelThatStaysPutDoesNotMove() {
        val k = lib("sign")
        assertEquals(PanelMotion.None, panelMotion(k, k, modeLabels))
        assertEquals(PanelMotion.None, panelMotion(null, k, modeLabels))
        assertEquals(PanelKey("ed-side", "lib", "sign"), FramePanel("ed-side", true, "lib", "sign").key())
    }

    @Test fun modePanelsSlideTheWayOfTheModeBar() {
        assertEquals(PanelMotion.Forward, panelMotion(lib("sign"), lib("pages"), modeLabels))
        assertEquals(PanelMotion.Backward, panelMotion(lib("check"), lib("cover"), modeLabels))
        // the title is matched as the sheet shows it: spaces aside
        assertEquals(PanelMotion.Forward, panelMotion(PanelKey("ed-side", "lib", "Sign &  stamp"), lib("cover"), modeLabels))
    }

    @Test fun theSelectionRisesAndSinks() {
        val sel = PanelKey("ed-side", "insp", "Text")
        assertEquals(PanelMotion.Up, panelMotion(lib("sign"), sel, modeLabels))
        assertEquals(PanelMotion.Down, panelMotion(sel, lib("sign"), modeLabels))
    }

    @Test fun anythingElseFadesThrough() {
        val a = PanelKey("ed-side", "insp", "Text"); val b = PanelKey("ed-side", "insp", "Signature")
        assertEquals(PanelMotion.Fade, panelMotion(a, b, modeLabels))
        assertEquals(PanelMotion.Fade, panelMotion(lib("sign"), PanelKey("home-side", "lib", "Library"), modeLabels))
        assertEquals(PanelMotion.Fade, panelMotion(lib("sign"), PanelKey("ed-side", "lib", "other"), modeLabels))
        assertEquals(PanelMotion.Fade, panelMotion(lib("sign"), lib("pages"), emptyList()))
    }

    @Test fun numbersRollTheWayTheyChange() {
        assertEquals(1, countDirection("100%", "125%"))
        assertEquals(-1, countDirection("3 / 10", "2 / 10"))
        assertEquals(0, countDirection("100%", "100%"))
        assertEquals(0, countDirection("", "5"))
        assertEquals(0, countDirection("맞춤", "100%"))
    }

    @Test fun aLeavingToastKeepsItsPlace() {
        fun t(id: String) = FrameToast(id, id, false, emptyList())
        val (a, b, c, d) = listOf(t("a"), t("b"), t("c"), t("d"))
        val shown = listOf(a, b, c).map { ShownToast(it, false) }
        val one = mergeLeaving(shown, listOf(a, c))
        assertEquals(listOf(ShownToast(a, false), ShownToast(b, true), ShownToast(c, false)), one)
        val two = mergeLeaving(one, listOf(a, c, d))
        assertEquals(listOf(ShownToast(a, false), ShownToast(b, true), ShownToast(c, false), ShownToast(d, false)), two)
        assertEquals(listOf(a, b, c).map { ShownToast(it, false) }, mergeLeaving(one, listOf(a, b, c)))
        assertEquals(listOf(a, b, c).map { ShownToast(it, true) }, mergeLeaving(shown, emptyList()))
        // a toast that stays takes the page's newest values
        val a2 = a.copy(text = "a again")
        assertEquals(ShownToast(a2, false), mergeLeaving(shown, listOf(a2, b, c))[0])
    }

    @Test fun `work under way says how far it is`() {
        val t = FrameToast.list("""[{"id":"1","text":"읽는 중","err":false,"progress":0.4,"actions":[]},{"id":"2","text":"저장했습니다","err":false,"actions":[]}]""")!!
        assertEquals(listOf(0.4, null), t.map { it.progress })
        val d = FrameDialog.parse("""{"id":"dlg-find","title":"","body":[{"t":"work","text":"4쪽 가운데 2쪽","hint":"약 20초 남음","num":0.3}],"foot":[]}""")!!
        assertEquals(PanelNode(t = "work", text = "4쪽 가운데 2쪽", hint = "약 20초 남음", num = 0.3), d.body.single())
    }

    @Test fun aBackSwipeShrinksTheSheet() {
        assertEquals(1f to 1f, predictiveBackScale(0f, 960f, 1200f, 96f, 48f))
        val (x1, y1) = predictiveBackScale(1f, 960f, 1200f, 96f, 48f)
        assertEquals(0.9f, x1, 1e-5f); assertEquals(0.96f, y1, 1e-5f)
        val (xh, yh) = predictiveBackScale(0.5f, 960f, 1200f, 96f, 48f)
        assertEquals(0.95f, xh, 1e-5f); assertEquals(0.98f, yh, 1e-5f)
        assertEquals(predictiveBackScale(1f, 960f, 1200f, 96f, 48f), predictiveBackScale(2f, 960f, 1200f, 96f, 48f))
        assertEquals(1f, predictiveBackScale(1f, 0f, 1200f, 96f, 48f).first)
    }

    @Test fun keyboardForMapsThePagesInputmodeAndType() {
        assertEquals(KeyboardType.Number, keyboardFor("numeric", numeric = false))
        assertEquals(KeyboardType.Number, keyboardFor("number", numeric = false))
        assertEquals(KeyboardType.Decimal, keyboardFor("decimal", numeric = false))
        assertEquals(KeyboardType.Email, keyboardFor("email", numeric = false))
        assertEquals(KeyboardType.Uri, keyboardFor("url", numeric = false))
        assertEquals(KeyboardType.Phone, keyboardFor("tel", numeric = false))
        assertEquals(KeyboardType.Decimal, keyboardFor(null, numeric = true))
        assertEquals(KeyboardType.Text, keyboardFor(null, numeric = false))
        assertEquals(KeyboardType.Text, keyboardFor("search", numeric = false))
        // a password field gets the password keyboard: no suggestions, nothing learned
        assertEquals(KeyboardType.Password, keyboardFor("password", numeric = false))
    }

    @Test fun textZoomFollowsTheFontScale() {
        assertEquals(100, textZoomFor(1.0f))
        assertEquals(85, textZoomFor(0.85f))
        assertEquals(130, textZoomFor(1.3f))
        assertEquals(200, textZoomFor(2.0f))
    }

    // 3c: the open document comes back after Android dropped the app
    @Test fun stateParsesDoc() {
        assertEquals("r1", FrameState.parse("""{"view":"editor","doc":"r1"}""")!!.doc)
        assertNull(FrameState.parse("""{"view":"home","doc":null}""")!!.doc)
        assertNull(FrameState.parse("""{"view":"home"}""")!!.doc)
    }

    private fun opens(script: String) = script.contains("__shellOpen(")

    @Test fun restoreOpensTheDocumentOnTheFirstLibraryState() {
        val f = frame()
        f.restoreOnHome("r1", "pages")
        f.receive("state", snap(view = "home"))
        assertTrue(ran.any { it.contains("""__shellOpen("r1","pages")""") })
        assertTrue(logged.contains("restore r1"))
    }

    @Test fun restoreRunsOnce() {
        val f = frame()
        f.restoreOnHome("r1", "pages")
        f.receive("state", snap(view = "home"))
        f.receive("state", snap(view = "home", mode = "cover"))
        assertEquals(1, ran.count(::opens))
    }

    @Test fun restoreIsDroppedWhenTheEditorOpensFirst() {
        val f = frame()
        f.restoreOnHome("r1", "pages")
        f.receive("state", snap(view = "editor"))
        f.receive("state", snap(view = "home"))
        assertEquals(0, ran.count(::opens))
    }

    /** a file sent (or picked) after the process died is on its way: the page's first Library state must not restore */
    @Test fun restoreIsDroppedWhenAFileIsOnItsWay() {
        val f = frame()
        f.restoreOnHome("r1", "pages")
        f.dropRestore()
        f.receive("state", snap(view = "home"))
        assertEquals(0, ran.count(::opens))
    }

    /** 2d: a point on the native pad goes to the page's canvas as a pointer event (overlays.js __shellPad) */
    @Test fun padSendsPointsToThePage() {
        frame().pad("r7", "move", 10.5f, 20f)
        assertTrue(ran.toString(), ran.any { it.contains("__shellPad(\"r7\",\"move\",10.5,20") })
    }

    /** the pad draws with the page's ink; without one, near-black (the pad is white in dark mode too) */
    @Test fun padInkFollowsThePage() {
        assertEquals(Color(20, 40, 160), padInk("rgb(20, 40, 160)"))
        assertEquals(Color(0xFF1A1A1A), padInk(null))
        assertEquals(Color(0xFF1A1A1A), padInk("rgba(0, 0, 0, 0)"))
    }

    /** 2d: a page card dropped on another is the page's own drag and drop (overlays.js __shellPageDrop) */
    @Test fun pageDropRunsThePageDrop() {
        frame().pageDrop("a", "b", true)
        assertTrue(ran.toString(), ran.any { it.contains("__shellPageDrop(\"a\",\"b\",true)") })
    }

    /** 2d review: the page's picture arrives several times during a stroke; the native stroke stays until well after the "up" */
    @Test fun padKeepsItsStrokesUntilThePageCatchesUp() {
        assertFalse(padCatchesUp(drawing = true, now = 5_000, lastUp = 1_000))
        assertFalse(padCatchesUp(drawing = false, now = 1_050, lastUp = 1_000))
        assertTrue(padCatchesUp(drawing = false, now = 1_200, lastUp = 1_000))
        // no stroke yet: the page's picture is all there is
        assertTrue(padCatchesUp(drawing = false, now = 10, lastUp = 0))
    }

    @Test
    fun pageCardsHoldTheirButtons() {
        // the widths the sheet's content gets (the window less 24dp each side): the Flip4's cover screen 212dp (one
        // column), a 360dp phone 312dp and a 411dp phone 363dp (two). A card is its column's share (10dp gaps, less
        // a hair) and holds its page's four buttons at no less than 36dp each, 40dp where there is room.
        assertEquals(1, pageCols(212.dp, 4))
        assertEquals(2, pageCols(312.dp, 4))
        assertEquals(2, pageCols(363.dp, 4))
        assertEquals(40.dp, pageButton(176.dp, 4))
        assertEquals(37.5.dp, pageButton(150.dp, 4))
        for (w in 150..1200) {
            val c = pageCols(w.dp, 4)
            val card = if (c == 1) minOf(w - 1f, 180f) else (w - 10f * (c - 1) - 1f) / c
            assertTrue("$w dp: $c columns of $card dp", c >= 1 && (c == 1 || card >= 144f))
        }
    }

    @Test
    fun aOneColumnDropReadsTheCardsTopAndBottom() {
        val card = Rect(0f, 0f, 100f, 200f)
        // one column: the cards are stacked, so above a card's middle lands before it, below lands after
        assertTrue(dropBefore(1, Offset(90f, 50f), card))
        assertFalse(dropBefore(1, Offset(10f, 150f), card))
        // columns side by side: the left half lands before, the right half after
        assertTrue(dropBefore(2, Offset(10f, 150f), card))
        assertFalse(dropBefore(2, Offset(90f, 50f), card))
    }
}
