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

    private val barOn = "document.documentElement.classList.toggle(\"native-modebar\", true); void 0"
    private val barOff = "document.documentElement.classList.toggle(\"native-modebar\", false); void 0"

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
        f.receive("state", snap(view = "home"))
        assertEquals(listOf(barOn, barOff), ran)
    }

    @Test fun readyResetsTheBarClass() {
        val f = frame()
        f.receive("state", snap())
        f.receive("frame", "ready")
        f.receive("state", snap())
        assertEquals(listOf(barOn, barOn), ran)
    }

    @Test fun frameIsOffInRelease() {
        if (BuildConfig.BUILD_TYPE == "release") assertFalse(BuildConfig.NATIVE_FRAME)
    }
}
