package com.falconoon.sealworks.frame

import androidx.compose.foundation.layout.Box
import androidx.compose.material3.MaterialTheme
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.assertCountEquals
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.SemanticsMatcher
import androidx.compose.ui.test.assert
import androidx.compose.ui.test.assertContentDescriptionEquals
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.hasContentDescription
import androidx.compose.ui.test.isHeading
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performSemanticsAction
import androidx.compose.ui.platform.testTag
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

/** TalkBack's view of the frame's own controls (3b): the sheet's handle, dimmed undo/redo, titles and dialog panes. */
@RunWith(AndroidJUnit4::class)
class FrameA11yTest {
    @get:Rule val rule = createComposeRule()

    private val expandL = "펼치기"
    private val shrinkL = "줄이기"
    private val closeL = "닫기"
    private var expands = 0
    private var shrinks = 0
    private var closes = 0

    private fun handle(expanded: Boolean, canShrink: Boolean, canExpand: Boolean = true) = rule.setContent {
        MaterialTheme {
            SheetHandle(expanded, canShrink, expandL, shrinkL, closeL,
                onExpand = { expands++ }, onShrink = { shrinks++ }, onClose = { closes++ }, canExpand = canExpand)
        }
    }
    private fun node() = rule.onNodeWithTag("frame-sheet-handle")
    private fun label(action: androidx.compose.ui.semantics.SemanticsPropertyKey<androidx.compose.ui.semantics.AccessibilityAction<() -> Boolean>>) =
        node().fetchSemanticsNode().config.getOrNull(action)?.label

    @Test fun handleAtRestOffersExpandAndClose() {
        handle(expanded = false, canShrink = true)
        assertEquals(expandL, label(SemanticsActions.Expand))
        assertEquals(closeL, label(SemanticsActions.Dismiss))
        node().assert(SemanticsMatcher.keyNotDefined(SemanticsActions.Collapse))
        node().performSemanticsAction(SemanticsActions.Expand)
        node().performSemanticsAction(SemanticsActions.Dismiss)
        rule.runOnIdle { assertEquals(1, expands); assertEquals(1, closes); assertEquals(0, shrinks) }
    }

    @Test fun handleOpenOffersShrink() {
        handle(expanded = true, canShrink = true)
        assertEquals(shrinkL, label(SemanticsActions.Collapse))
        node().assertContentDescriptionEquals(shrinkL)
        node().performSemanticsAction(SemanticsActions.Collapse)
        rule.runOnIdle { assertEquals(1, shrinks); assertEquals(0, expands) }
    }

    @Test fun handleOpenWithoutRestHasNoShrink() {
        handle(expanded = true, canShrink = false)
        node().assert(SemanticsMatcher.keyNotDefined(SemanticsActions.Collapse))
        assertEquals(closeL, label(SemanticsActions.Dismiss))
    }

    @Test fun handleWithNothingToExpandOnlyCloses() {
        // a panel no taller than its rest: no expand to offer, no tap, still a way to close
        handle(expanded = false, canShrink = true, canExpand = false)
        node().assert(SemanticsMatcher.keyNotDefined(SemanticsActions.Expand))
        node().assert(SemanticsMatcher.keyNotDefined(SemanticsActions.Collapse))
        node().assert(SemanticsMatcher.keyNotDefined(SemanticsActions.OnClick))
        assertEquals(closeL, label(SemanticsActions.Dismiss))
    }

    @Test fun handleClickExpandsAtRest() {
        handle(expanded = false, canShrink = true)
        node().performClick()
        rule.runOnIdle { assertEquals(1, expands) }
    }

    @Test fun dimmedRedoIsDisabled() {
        var undos = 0; var redos = 0
        rule.setContent { MaterialTheme { HistoryButtons(canUndo = true, canRedo = false, undoLabel = "실행 취소", redoLabel = "다시 실행",
            onUndo = { undos++ }, onRedo = { redos++ }) } }
        rule.onNode(hasContentDescription("다시 실행"), useUnmergedTree = false).assertIsNotEnabled()
        rule.onNodeWithContentDescription("실행 취소").assertIsEnabled()
        rule.onNode(hasContentDescription("다시 실행")).performClick()
        rule.onNodeWithContentDescription("실행 취소").performClick()
        rule.runOnIdle { assertEquals(0, redos); assertEquals(1, undos) }
    }

    @Test fun panelTitleIsHeading() {
        rule.setContent { MaterialTheme { PanelTitle("서명", MaterialTheme.typography.titleMedium) } }
        rule.onNodeWithText("서명").assert(isHeading())
    }

    @Test fun dialogPaneHasTitle() {
        rule.setContent { MaterialTheme { Box(Modifier.testTag("pane").dialogPane("저장")) } }
        rule.onNodeWithTag("pane").assert(SemanticsMatcher.expectValue(SemanticsProperties.PaneTitle, "저장"))
    }

    // a toggle or radio row is one control for TalkBack: the row, with the switch's or radio's role and state (3b)
    @Test fun toggleRowIsOneSwitch() {
        val ran = mutableListOf<String>()
        rule.setContent { MaterialTheme { PanelNodes(Frame(run = { ran += it }, log = {}),
            listOf(PanelNode(t = "toggle", ref = "7", label = "Open after saving", on = true)), "저장") } }
        rule.onAllNodes(SemanticsMatcher.keyIsDefined(SemanticsProperties.ToggleableState)).assertCountEquals(1)
        rule.onNode(SemanticsMatcher.keyIsDefined(SemanticsProperties.ToggleableState))
            .assert(SemanticsMatcher.expectValue(SemanticsProperties.Role, Role.Switch))
            .assert(hasText("Open after saving"))
            .assertIsOn()
            .performClick()
        rule.runOnIdle { assertEquals(1, ran.size) }
    }

    @Test fun radioRowIsOneRadio() {
        rule.setContent { MaterialTheme { PanelNodes(Frame(run = {}, log = {}),
            listOf(PanelNode(t = "radio", ref = "8", label = "PDF", on = true)), "저장") } }
        rule.onAllNodes(SemanticsMatcher.keyIsDefined(SemanticsProperties.Selected)).assertCountEquals(1)
        rule.onNode(SemanticsMatcher.keyIsDefined(SemanticsProperties.Selected))
            .assert(SemanticsMatcher.expectValue(SemanticsProperties.Role, Role.RadioButton))
            .assert(hasText("PDF"))
            .assertIsSelected()
    }

    // the page's password fields (봉인 key backup and import) are masked: TalkBack and the screen show dots
    @Test fun passwordInputIsMasked() {
        rule.setContent { MaterialTheme { PanelNodes(Frame(run = {}, log = {}),
            listOf(PanelNode(t = "input", ref = "9", value = "hunter2", label = "Password", kb = "password")), "봉인") } }
        rule.onAllNodes(SemanticsMatcher.keyIsDefined(SemanticsProperties.Password)).assertCountEquals(1)
        // what TalkBack reads and the screen shows (EditableText) is masked; InputText keeps the raw value, as Compose does
        rule.onNode(SemanticsMatcher.keyIsDefined(SemanticsProperties.Password))
            .assert(SemanticsMatcher("shows no password") { n -> n.config.getOrNull(SemanticsProperties.EditableText)?.text?.contains("hunter2") == false })
    }
}
