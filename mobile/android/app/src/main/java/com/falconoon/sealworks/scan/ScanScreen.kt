package com.falconoon.sealworks.scan

import android.app.Activity
import android.view.Surface
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.view.WindowCompat

/** What the scan flow's controls ask of ScanActivity. */
internal interface ScanActions {
    fun back()
    /* the camera */
    fun shutter()
    fun torch()
    fun auto(on: Boolean)
    fun pick()
    fun allow()
    fun reopen()
    /** the preview's surface, once it has the preview's size; null as it goes */
    fun surface(s: Surface?)
    fun done()
    /* the check */
    fun show(i: Int)
    fun use()
    fun more()
    fun retake()
    fun turn()
    fun look(look: ScanLook)
    fun delete(p: ScanPage)
    fun fixCorners()
    fun setCorners(q: List<P>)
    /* questions */
    fun discard()
    fun keep()
    fun messageSeen()
    /** 다시 해 보기: what couldn't be made, once more */
    fun again()
    /** 다시 찍기 after a photo that couldn't be used: the camera, ready for the same page */
    fun takeAgain()
}

/**
 * The scan flow, one step on the screen at a time: the camera (CameraScreen), 이대로 쓸까요? (CheckScreen), one page's
 * corners (CornerScreen); over them the few questions and messages. Edge to edge; every step lays itself out inside the
 * system bars and cutouts.
 */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
internal fun ScanScreen(m: ScanModel, t: ScanStrings, a: ScanActions) {
    val cs = MaterialTheme.colorScheme
    BarIcons(onBlack = m.step == ScanStep.Camera)
    BackHandler { a.back() }
    Box(Modifier.fillMaxSize().background(cs.surface).semantics { testTagsAsResourceId = true; paneTitle = t.title }) {
        when (m.step) {
            ScanStep.Camera -> CameraScreen(m, t, a)
            ScanStep.Check -> CheckScreen(m, t, a)
            ScanStep.Corners -> CornerScreen(m, t, a)
        }
    }
    m.message?.let { why ->
        // what to do next, and a button that does it
        val body = when (why) { ScanMessage.TooBig -> t.tooBig; ScanMessage.NotMade -> t.notMade; ScanMessage.Failed -> t.failed }
        val yes = when (why) { ScanMessage.TooBig -> t.pick; ScanMessage.NotMade -> t.again; ScanMessage.Failed -> t.retake }
        Question(title = null, body = body, yes = yes, yesTag = "scan-message-next", no = t.close, noTag = "scan-message-close",
            onYes = { a.messageSeen(); when (why) { ScanMessage.TooBig -> a.pick(); ScanMessage.NotMade -> a.again(); ScanMessage.Failed -> a.takeAgain() } }, onNo = { a.messageSeen() })
    }
    if (m.askDiscard) Question(t.discardQ, t.discardBody(m.pages.size), t.discard, "scan-discard", t.keep, "scan-keep", danger = true, onYes = { a.discard() }, onNo = { a.keep() })
}

/** the status and navigation bars' icons: light over the black camera, else as the theme has them (FrameTheme sets those too, before this) */
@Composable
private fun BarIcons(onBlack: Boolean) {
    val dark = isSystemInDarkTheme()
    val view = LocalView.current
    SideEffect {
        (view.context as? Activity)?.window?.let { w ->
            WindowCompat.getInsetsController(w, view).apply { isAppearanceLightStatusBars = !dark && !onBlack; isAppearanceLightNavigationBars = !dark && !onBlack }
        }
    }
}

@OptIn(ExperimentalComposeUiApi::class)
@Composable
internal fun Question(title: String?, body: String, yes: String, yesTag: String, no: String, noTag: String, danger: Boolean = false, onYes: () -> Unit, onNo: () -> Unit) {
    AlertDialog(onDismissRequest = onNo, modifier = Modifier.semantics { testTagsAsResourceId = true },
        title = title?.let { { Text(it) } }, text = { Text(body, style = MaterialTheme.typography.bodyLarge) },
        confirmButton = {
            TextButton(onClick = onYes, Modifier.heightIn(min = 48.dp).testTag(yesTag),
                colors = if (danger) ButtonDefaults.textButtonColors(contentColor = MaterialTheme.colorScheme.error) else ButtonDefaults.textButtonColors()) { Text(yes) }
        },
        dismissButton = { TextButton(onClick = onNo, Modifier.heightIn(min = 48.dp).testTag(noTag)) { Text(no) } })
}

/* ---------------- what the steps share: one question, one wide button, one quiet one ---------------- */

/** the step's question, large; said again when it becomes another */
@Composable
internal fun StepTitle(text: String, modifier: Modifier = Modifier) {
    Text(text, modifier.semantics { heading(); liveRegion = LiveRegionMode.Polite }.testTag("scan-title"),
        fontSize = 25.sp, lineHeight = 33.sp, fontWeight = FontWeight.Bold)
}

/** The step's button: what it does, across the bottom. [busy]: what it waits for, in its place, and no tap. Large text makes it taller, never cut. */
@Composable
internal fun WideButton(text: String, tag: String, busy: String? = null, enabled: Boolean = true, onClick: () -> Unit) {
    val cs = MaterialTheme.colorScheme
    Button(onClick = onClick, enabled = enabled && busy == null, shape = RoundedCornerShape(16.dp),
        contentPadding = PaddingValues(horizontal = 20.dp, vertical = 12.dp),
        // waiting isn't unavailable: it keeps its colour
        colors = if (busy != null) ButtonDefaults.buttonColors(disabledContainerColor = cs.primary, disabledContentColor = cs.onPrimary) else ButtonDefaults.buttonColors(),
        modifier = Modifier.widthIn(max = 560.dp).fillMaxWidth().heightIn(min = 56.dp).testTag(tag)) {
        if (busy != null) {
            CircularProgressIndicator(Modifier.size(20.dp), color = LocalContentColor.current, strokeWidth = 2.5.dp)
            Spacer(Modifier.width(12.dp))
        }
        Text(busy ?: text, if (busy != null) Modifier.semantics { liveRegion = LiveRegionMode.Polite } else Modifier,
            fontSize = 17.sp, lineHeight = 24.sp, fontWeight = FontWeight.SemiBold, textAlign = TextAlign.Center)
    }
}

@Composable
internal fun QuietButton(text: String, tag: String, enabled: Boolean = true, onClick: () -> Unit) {
    TextButton(onClick = onClick, enabled = enabled, shape = RoundedCornerShape(16.dp),
        modifier = Modifier.widthIn(max = 560.dp).fillMaxWidth().heightIn(min = 48.dp).testTag(tag)) {
        Text(text, fontSize = 16.sp, lineHeight = 22.sp, textAlign = TextAlign.Center)
    }
}

/**
 * A step over a picture: a [top] row, the [title], the [picture] in the room that is left and the [buttons] at the bottom;
 * in a wide or a low window the picture goes to the side, and the words scroll if they must, never the buttons.
 */
@Composable
internal fun StepLayout(top: @Composable () -> Unit, title: @Composable () -> Unit, picture: @Composable () -> Unit, buttons: @Composable () -> Unit) {
    BoxWithConstraints(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing)) {
        val side = maxWidth > maxHeight || (maxHeight < 440.dp && maxWidth >= 260.dp)
        val low = maxHeight < 320.dp
        val words = minOf(380.dp, maxWidth * 0.5f)
        val foot = PaddingValues(start = 20.dp, end = 20.dp, top = 8.dp, bottom = if (low) 4.dp else 12.dp)
        if (side) Row(Modifier.fillMaxSize()) {
            Box(Modifier.weight(1f).fillMaxHeight()) { picture() }
            Column(Modifier.width(words).fillMaxHeight()) {
                top()
                Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = if (low) 0.dp else 12.dp)) { title() }
                Column(Modifier.padding(foot), horizontalAlignment = Alignment.CenterHorizontally) { buttons() }
            }
        } else Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
            top()
            Column(Modifier.fillMaxWidth().padding(start = 24.dp, end = 24.dp, top = 8.dp, bottom = 12.dp)) { title() }
            Box(Modifier.weight(1f).fillMaxWidth()) { picture() }
            Column(Modifier.padding(foot), horizontalAlignment = Alignment.CenterHorizontally) { buttons() }
        }
    }
}
