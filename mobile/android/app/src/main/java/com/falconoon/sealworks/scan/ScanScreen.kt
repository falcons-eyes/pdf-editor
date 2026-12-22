package com.falconoon.sealworks.scan

import android.graphics.BitmapFactory
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitTouchSlopOrCancellation
import androidx.compose.foundation.gestures.drag
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExtendedFloatingActionButton
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.FloatingActionButton
import androidx.compose.material3.FloatingActionButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableIntState
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import com.falconoon.sealworks.R
import kotlin.math.hypot
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

/** What the scan screen's controls ask of ScanActivity. */
internal interface ScanActions {
    fun close()
    fun rotate()
    fun look(look: ScanLook)
    /** corner [i] (of the upright quad) was let go after a drag or moved by TalkBack */
    fun moved(i: Int)
    fun retake()
    fun next()
    fun done()
    fun delete(i: Int)
    fun messageSeen()
    fun discard()
    fun keep()
}

/**
 * The scan screen, in the native frame's look (FrameTheme, its top bar and its 72dp bottom bar): the photo with the
 * paper's outline and four corner handles (a loupe while one is dragged), 원본 / 문서 with a preview of the flattened
 * page, the pages taken so far, 다시 찍기 and 다음 쪽 찍기, and 완료 · N쪽. Edge to edge; in a wide, low window
 * (landscape) the controls move to a side column.
 */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalComposeUiApi::class)
@Composable
internal fun ScanScreen(m: ScanModel, t: ScanStrings, a: ScanActions) {
    val cs = MaterialTheme.colorScheme
    val conf = LocalConfiguration.current
    val narrow = conf.screenWidthDp < 360
    BackHandler { a.close() }
    CompositionLocalProvider(LocalDragging provides remember { mutableIntStateOf(-1) }) { ScanBody(m, t, a, narrow) }
    when (m.message) {
        ScanMessage.NoCamera -> AlertDialog(onDismissRequest = { a.messageSeen() }, modifier = Modifier.semantics { testTagsAsResourceId = true },
            confirmButton = { TextButton(onClick = { a.messageSeen() }, Modifier.testTag("scan-message-ok")) { Text(t.ok) } },
            title = { Text(t.noCamera) }, text = { Text(t.noCameraBody) })
        ScanMessage.Failed -> AlertDialog(onDismissRequest = { a.messageSeen() }, modifier = Modifier.semantics { testTagsAsResourceId = true },
            confirmButton = { TextButton(onClick = { a.messageSeen() }, Modifier.testTag("scan-message-ok")) { Text(t.ok) } },
            text = { Text(t.failed) })
        ScanMessage.TooBig -> AlertDialog(onDismissRequest = { a.messageSeen() }, modifier = Modifier.semantics { testTagsAsResourceId = true },
            confirmButton = { TextButton(onClick = { a.messageSeen() }, Modifier.testTag("scan-message-ok")) { Text(t.ok) } },
            text = { Text(t.tooBig) })
        null -> {}
    }
    if (m.askDiscard) AlertDialog(onDismissRequest = { a.keep() }, modifier = Modifier.semantics { testTagsAsResourceId = true },
        title = { Text(t.discardQ) }, text = { Text(t.discardBody(m.count)) },
        confirmButton = { TextButton(onClick = { a.discard() }, Modifier.testTag("scan-discard"),
            colors = ButtonDefaults.textButtonColors(contentColor = cs.error)) { Text(t.discard) } },
        dismissButton = { TextButton(onClick = { a.keep() }, Modifier.testTag("scan-keep")) { Text(t.keep) } })
}

/** The screen itself: the top bar, the photo and the controls below it (or beside it), and the busy scrim over all. */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
private fun ScanBody(m: ScanModel, t: ScanStrings, a: ScanActions, narrow: Boolean) {
    val cs = MaterialTheme.colorScheme
    Box(Modifier.fillMaxSize().background(cs.surfaceContainer).semantics { testTagsAsResourceId = true; paneTitle = t.title }) {
        Column(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal))) {
            ScanTopBar(m, t, a)
            BoxWithConstraints(Modifier.weight(1f).fillMaxWidth()) {
                val side = maxWidth > maxHeight && maxWidth >= 560.dp
                val sideW = minOf(340.dp, maxWidth * 0.42f)
                if (side) Row(Modifier.fillMaxSize()) {
                    PhotoArea(m, t, a, Modifier.weight(1f).fillMaxHeight())
                    Column(Modifier.width(sideW).fillMaxHeight().navigationBarsPadding(),
                        verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        LookRow(m, t, a)
                        Strip(m, t, a)
                        Spacer(Modifier.weight(1f))
                        Actions(m, t, a, narrow = true, inBar = false)
                    }
                } else if (maxHeight < 480.dp) Column(Modifier.fillMaxSize()) {
                    PhotoArea(m, t, a, Modifier.weight(1f).fillMaxWidth())
                    Surface(color = cs.surfaceContainer) { CompactBar(m, t, a) }
                } else Column(Modifier.fillMaxSize()) {
                    PhotoArea(m, t, a, Modifier.weight(1f).fillMaxWidth())
                    LookRow(m, t, a)
                    Strip(m, t, a)
                    Surface(color = cs.surfaceContainer) { Actions(m, t, a, narrow = narrow, inBar = true) }
                }
            }
        }
        // busy (finding, flattening, the camera opening): a scrim that takes every touch, and its words for TalkBack
        AnimatedVisibility(m.busy != null, enter = fadeIn(), exit = fadeOut()) {
            // the last words stay while the scrim fades out
            val words = remember { arrayOf("") }
            m.busy?.let { words[0] = it }
            Box(Modifier.fillMaxSize().background(cs.scrim.copy(alpha = 0.32f)).testTag("scan-busy")
                .pointerInput(Unit) { awaitPointerEventScope { while (true) awaitPointerEvent().changes.forEach { it.consume() } } },
                contentAlignment = Alignment.Center) {
                Surface(shape = RoundedCornerShape(16.dp), color = cs.surfaceContainerHigh, tonalElevation = 3.dp) {
                    Row(Modifier.padding(horizontal = 24.dp, vertical = 20.dp).semantics { liveRegion = LiveRegionMode.Polite },
                        verticalAlignment = Alignment.CenterVertically) {
                        CircularProgressIndicator(Modifier.size(24.dp), strokeWidth = 3.dp)
                        Spacer(Modifier.width(16.dp))
                        Text(words[0], style = MaterialTheme.typography.bodyLarge)
                    }
                }
            }
        }
    }
}

/** The frame's top bar: close, "스캔" with what to do, rotate and 완료 · N쪽. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun ScanTopBar(m: ScanModel, t: ScanStrings, a: ScanActions) {
    val cs = MaterialTheme.colorScheme
    val idle = m.busy == null
    TopAppBar(
        expandedHeight = 56.dp,
        windowInsets = WindowInsets.statusBars,
        colors = TopAppBarDefaults.topAppBarColors(containerColor = cs.surfaceContainer),
        navigationIcon = { IconButton(onClick = { a.close() }, Modifier.testTag("scan-close")) { Icon(painterResource(R.drawable.ic_close), t.close) } },
        title = {
            val roomy = LocalDensity.current.fontScale < 1.3f && LocalConfiguration.current.screenWidthDp >= 360
            Column {
                Text(t.title, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.titleMedium)
                if (roomy) Text(if (m.shot != null) t.hint else t.nothingNow, maxLines = 1, overflow = TextOverflow.Ellipsis,
                    style = MaterialTheme.typography.bodySmall, color = cs.onSurfaceVariant)
            }
        },
        actions = {
            IconButton(onClick = { a.rotate() }, enabled = idle && m.shot != null, modifier = Modifier.testTag("scan-rotate")) {
                Icon(painterResource(R.drawable.ic_pg_rot), t.rotate)
            }
            Button(onClick = { a.done() }, enabled = idle && m.count > 0, modifier = Modifier.padding(end = 8.dp).testTag("scan-done")) {
                Text(t.done(m.count), maxLines = 1)
            }
        },
    )
}

/** 원본 / 문서, and beside it the page as it will come out (flattened from the screen's copy, so it is quick). */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun LookRow(m: ScanModel, t: ScanStrings, a: ScanActions) {
    val cs = MaterialTheme.colorScheme
    val shot = m.shot ?: return
    var preview by remember(shot) { mutableStateOf<ImageBitmap?>(null) }
    val dragging = LocalDragging.current
    // again once the corners, the turn or the look settle (not on every step of a drag)
    LaunchedEffect(shot, m.quad, m.turns, m.look, dragging.value) {
        if (dragging.value >= 0 || m.quad.size != 4) return@LaunchedEffect
        delay(120)
        val kx = shot.shown.width / shot.w.toFloat(); val ky = shot.shown.height / shot.h.toFloat()
        val q = ScanGeometry.flatTurned(m.quad.map { P(it.x * kx, it.y * ky) }, m.turns)
        val look = m.look
        preview = withContext(Dispatchers.Default) {
            try {
                val jpeg = ScanNative.nativeFlattenLook(shot.small, q, look.code, 0, 0, PREVIEW_SIDE)
                BitmapFactory.decodeByteArray(jpeg, 0, jpeg.size, BitmapFactory.Options().apply { inSampleSize = 2 })?.asImageBitmap()
            } catch (e: Throwable) { null }
        } ?: preview
    }
    Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        LookToggle(m, t, a, Modifier.weight(1f))
        Spacer(Modifier.width(12.dp))
        val p = preview
        var big by remember { mutableStateOf(false) }
        // the 72dp preview is a 48dp+ button: a tap shows it large, to judge 문서 before taking the page
        Box(Modifier.height(72.dp).aspectRatio(if (p != null) p.width / p.height.toFloat() else 0.71f)
            .clip(RoundedCornerShape(6.dp)).background(Color.White).border(1.dp, cs.outlineVariant, RoundedCornerShape(6.dp))
            .clickable(enabled = p != null, onClickLabel = t.previewOpen) { big = true }
            .testTag("scan-preview").semantics { contentDescription = t.preview }) {
            if (p != null) Image(p, null, Modifier.fillMaxSize(), contentScale = ContentScale.Fit)
            else CircularProgressIndicator(Modifier.size(20.dp).align(Alignment.Center), strokeWidth = 2.dp)
        }
        if (big && p != null) Dialog(onDismissRequest = { big = false }, properties = DialogProperties(usePlatformDefaultWidth = false)) {
            Box(Modifier.fillMaxSize().clickable(onClickLabel = t.close) { big = false }.padding(24.dp).semantics { testTagsAsResourceId = true }
                .testTag("scan-preview-big"), contentAlignment = Alignment.Center) {
                Image(p, t.preview, Modifier.clip(RoundedCornerShape(8.dp)).background(Color.White), contentScale = ContentScale.Fit)
            }
        }
    }
}

/** 원본 / 컬러 / 회색조 / 흑백 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun LookToggle(m: ScanModel, t: ScanStrings, a: ScanActions, modifier: Modifier) {
    SingleChoiceSegmentedButtonRow(modifier.semantics { contentDescription = t.look }) {
        val looks = listOf(
            Triple(ScanLook.ORIGINAL, "scan-look-original", t.original),
            Triple(ScanLook.COLOR, "scan-look-color", t.color),
            Triple(ScanLook.GRAY, "scan-look-gray", t.gray),
            Triple(ScanLook.BW, "scan-look-document", t.bw),
        )
        looks.forEachIndexed { i, (look, tag, label) ->
            SegmentedButton(selected = m.look == look, onClick = { a.look(look) }, shape = SegmentedButtonDefaults.itemShape(i, looks.size),
                enabled = m.shot != null, modifier = Modifier.testTag(tag)) { Text(label, maxLines = 1) }
        }
    }
}

/**
 * A low window (a Flip's cover screen, a phone turned with little height left): the photo keeps the room, and one bar
 * holds 원본 / 컬러 / 회색조 / 흑백, 다시 찍기 and 다음 쪽 찍기 (icons). The strip and the preview wait for a taller window; 완료 still counts.
 */
@Composable
private fun CompactBar(m: ScanModel, t: ScanStrings, a: ScanActions) {
    val idle = m.busy == null
    Row(Modifier.fillMaxWidth().navigationBarsPadding().heightIn(min = 64.dp).padding(horizontal = 12.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        if (m.shot != null) LookToggle(m, t, a, Modifier.weight(1f)) else Spacer(Modifier.weight(1f))
        FilledTonalIconButton(onClick = { a.retake() }, enabled = idle && m.shot != null, modifier = Modifier.size(48.dp).testTag("scan-retake")) {
            Icon(painterResource(R.drawable.ic_scan_retake), t.retake)
        }
        FloatingActionButton(onClick = { if (idle) a.next() }, Modifier.size(56.dp).testTag("scan-next"),
            elevation = FloatingActionButtonDefaults.bottomAppBarFabElevation()) {
            Icon(painterResource(R.drawable.ic_scan_camera), t.next)
        }
    }
}

/** The pages taken so far, each with its delete button. */
@Composable
private fun Strip(m: ScanModel, t: ScanStrings, a: ScanActions) {
    if (m.pages.isEmpty()) return
    val cs = MaterialTheme.colorScheme
    val list = rememberLazyListState()
    LaunchedEffect(m.pages.size) { if (m.pages.isNotEmpty()) list.animateScrollToItem(m.pages.size - 1) }
    LazyRow(Modifier.fillMaxWidth().semantics { contentDescription = t.pages }.testTag("scan-strip"), state = list,
        contentPadding = PaddingValues(horizontal = 12.dp), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        itemsIndexed(m.pages, key = { _, p -> p.file.path }) { i, p ->
            val n = i + 1
            val ar = if (p.w > 0 && p.h > 0) p.w / p.h.toFloat() else 0.71f
            // the thumbnail with its number; the 48dp delete button sits on its top end
            Box(Modifier.height(88.dp).width(72.dp * ar + 24.dp)) {
                Box(Modifier.align(Alignment.BottomStart).padding(bottom = 4.dp).height(72.dp).aspectRatio(ar)
                    .clip(RoundedCornerShape(6.dp)).background(Color.White).border(1.dp, cs.outlineVariant, RoundedCornerShape(6.dp))
                    .testTag("scan-page-$n").semantics { contentDescription = t.page(n) }) {
                    p.thumb?.let { Image(it, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) }
                    Text("$n", Modifier.align(Alignment.BottomStart).padding(4.dp).clip(RoundedCornerShape(50))
                        .background(cs.inverseSurface.copy(alpha = 0.8f)).padding(horizontal = 6.dp),
                        color = cs.inverseOnSurface, style = MaterialTheme.typography.labelSmall)
                }
                IconButton(onClick = { a.delete(i) }, Modifier.align(Alignment.TopEnd).size(48.dp).testTag("scan-delete-$n")) {
                    Box(Modifier.size(28.dp).clip(CircleShape).background(cs.surfaceContainerHighest).border(1.dp, cs.outlineVariant, CircleShape),
                        contentAlignment = Alignment.Center) {
                        Icon(painterResource(R.drawable.ic_close), t.deletePage(n), Modifier.size(18.dp))
                    }
                }
            }
        }
    }
}

/** 다시 찍기 and 다음 쪽 찍기: the frame's 72dp bottom bar, or the side column's foot. */
@Composable
private fun Actions(m: ScanModel, t: ScanStrings, a: ScanActions, narrow: Boolean, inBar: Boolean) {
    val idle = m.busy == null
    Row(Modifier.fillMaxWidth().then(if (inBar) Modifier.navigationBarsPadding() else Modifier).heightIn(min = 72.dp)
        .padding(horizontal = 12.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        val canRetake = idle && m.shot != null
        if (narrow) FilledTonalIconButton(onClick = { a.retake() }, enabled = canRetake, modifier = Modifier.testTag("scan-retake")) {
            Icon(painterResource(R.drawable.ic_scan_retake), t.retake)
        } else FilledTonalButton(onClick = { a.retake() }, enabled = canRetake, modifier = Modifier.testTag("scan-retake")) {
            Icon(painterResource(R.drawable.ic_scan_retake), null, Modifier.size(18.dp)); Spacer(Modifier.width(8.dp))
            Text(t.retake, maxLines = 1)
        }
        Spacer(Modifier.weight(1f))
        // the content-slot form: the icon-and-text form leaves the label out of the accessibility tree
        ExtendedFloatingActionButton(onClick = { if (idle) a.next() }, Modifier.testTag("scan-next"),
            elevation = FloatingActionButtonDefaults.bottomAppBarFabElevation()) {
            Icon(painterResource(R.drawable.ic_scan_camera), null)
            Spacer(Modifier.width(12.dp))
            Text(t.next, maxLines = 1, softWrap = false)
        }
    }
}

/** the corner being dragged (its index in the upright quad), or -1 */
private val LocalDragging = staticCompositionLocalOf<MutableIntState> { error("ScanScreen provides it") }

/**
 * The photo, turned and fitted, with the paper's outline (the rest dimmed), the four corner handles (48dp each, TalkBack
 * can move them a step at a time) and, while one is dragged, a loupe in the opposite top corner. A corner stays where
 * it last was when a move would fold the outline or make it concave.
 */
@Composable
private fun PhotoArea(m: ScanModel, t: ScanStrings, a: ScanActions, modifier: Modifier) {
    val cs = MaterialTheme.colorScheme
    val density = LocalDensity.current
    val shot = m.shot
    var area by remember { mutableStateOf(IntSize.Zero) }
    val dragging = LocalDragging.current
    // what the gesture reads as it runs: the mapping for the current size and turn (set as the photo is laid out)
    val map = remember { PhotoMap() }
    // a finger down near a corner takes it, and the corner follows the finger exactly (no jump, no lag by the touch slop)
    val gestures = Modifier.pointerInput(shot) {
        if (shot == null) return@pointerInput
        awaitEachGesture {
            val down = awaitFirstDown(requireUnconsumed = false)
            val q = m.quad
            if (q.size != 4) return@awaitEachGesture
            val views = q.map(map.toView)
            val i = views.indices.minBy { hypot(views[it].x - down.position.x, views[it].y - down.position.y) }
            if (hypot(views[i].x - down.position.x, views[i].y - down.position.y) > REACH.toPx()) return@awaitEachGesture
            val grab = Offset(views[i].x - down.position.x, views[i].y - down.position.y)
            val move = { at: Offset -> ScanGeometry.moveCorner(m.quad, i, map.toPhoto(P(at.x + grab.x, at.y + grab.y)), shot.w, shot.h)?.let { m.quad = it }; Unit }
            val first = awaitTouchSlopOrCancellation(down.id) { c, _ -> c.consume() } ?: return@awaitEachGesture
            dragging.value = i
            try {
                move(first.position)
                drag(first.id) { c -> c.consume(); move(c.position) }
            } finally {
                dragging.value = -1
                a.moved(i)
            }
        }
    }
    Box(modifier.clipToBounds().onSizeChanged { area = it }.testTag("scan-photo").then(gestures)) {
        if (shot == null) {
            if (m.busy == null) Text(t.nothingNow, Modifier.align(Alignment.Center).padding(24.dp), textAlign = TextAlign.Center,
                style = MaterialTheme.typography.bodyLarge, color = cs.onSurfaceVariant)
            return@Box
        }
        val turns = m.turns
        val img = remember(shot, turns) { ScanImages.turned(shot.shown, turns).asImageBitmap() }
        val bw = shot.shown.width.toFloat(); val bh = shot.shown.height.toFloat()
        val kx = bw / shot.w; val ky = bh / shot.h
        val pad = with(density) { 28.dp.toPx() }
        val fit0 = ScanGeometry.fit(img.width.toFloat(), img.height.toFloat(), area.width - 2 * pad, area.height - 2 * pad)
        val fit = fit0.copy(dx = fit0.dx + pad, dy = fit0.dy + pad)
        val toView = { p: P -> fit.toView(ScanGeometry.turn(P(p.x * kx, p.y * ky), bw, bh, turns)) }
        val toPhoto = { v: P -> ScanGeometry.unturn(fit.toPicture(v), bw, bh, turns).let { P(it.x / kx, it.y / ky) } }
        map.toView = toView; map.toPhoto = toPhoto
        if (m.quad.size != 4) return@Box
        val shownQuad = m.quad.map(toView)

        Canvas(Modifier.fillMaxSize()) {
            val dst = Rect(fit.dx, fit.dy, fit.dx + img.width * fit.scale, fit.dy + img.height * fit.scale)
            drawPhoto(img, dst)
            val outline = Path().apply {
                moveTo(shownQuad[0].x, shownQuad[0].y); for (i in 1..3) lineTo(shownQuad[i].x, shownQuad[i].y); close()
            }
            // the photo outside the paper, dimmed
            drawPath(Path().apply { fillType = PathFillType.EvenOdd; addRect(dst); addPath(outline) }, Color.Black.copy(alpha = 0.38f))
            drawPath(outline, cs.primary, style = Stroke(2.dp.toPx()))
            for ((i, p) in shownQuad.withIndex()) {
                val r = if (dragging.value == i) 14.dp.toPx() else 11.dp.toPx()
                drawCircle(cs.surface, r, Offset(p.x, p.y))
                drawCircle(cs.primary, r, Offset(p.x, p.y), style = Stroke(3.dp.toPx()))
            }
            val d = dragging.value
            if (d in 0..3) {
                val c = Offset(shownQuad[d].x, shownQuad[d].y)
                val lr = 56.dp.toPx(); val margin = 12.dp.toPx()
                // the loupe sits in the top corner away from the finger
                val left = !(c.x < size.width / 2 && c.y < size.height / 2 + lr)
                val center = Offset(if (left) margin + lr else size.width - margin - lr, margin + lr)
                drawLoupe(img, dst, outline, c, center, lr, cs.primary, cs.surface)
            }
        }
        if (!m.touched && !shot.found) Surface(Modifier.align(Alignment.TopCenter).padding(12.dp), shape = RoundedCornerShape(50),
            color = cs.inverseSurface.copy(alpha = 0.9f)) {
            Text(t.notFound, Modifier.padding(horizontal = 14.dp, vertical = 6.dp).semantics { liveRegion = LiveRegionMode.Polite },
                color = cs.inverseOnSurface, style = MaterialTheme.typography.bodySmall, textAlign = TextAlign.Center)
        }
        val half = with(density) { 24.dp.toPx() }
        val step = minOf(img.width, img.height) * fit.scale * 0.02f
        for (i in 0 until 4) {
            val v = shownQuad[i]
            val shown = ScanGeometry.shownCorner(i, turns)
            val nudge = { dx: Float, dy: Float ->
                val now = map.toView(m.quad[i])
                ScanGeometry.moveCorner(m.quad, i, map.toPhoto(P(now.x + dx * step, now.y + dy * step)), shot.w, shot.h)
                    ?.let { m.quad = it; a.moved(i) }
                true
            }
            Box(Modifier.offset { IntOffset((v.x - half).roundToInt(), (v.y - half).roundToInt()) }.size(48.dp)
                .testTag("scan-corner-$shown")
                .semantics {
                    contentDescription = t.corners[shown]
                    customActions = listOf(
                        CustomAccessibilityAction(t.moveLeft) { nudge(-1f, 0f) },
                        CustomAccessibilityAction(t.moveRight) { nudge(1f, 0f) },
                        CustomAccessibilityAction(t.moveUp) { nudge(0f, -1f) },
                        CustomAccessibilityAction(t.moveDown) { nudge(0f, 1f) },
                    )
                }
                )
        }
    }
}

/** the photo's mapping between the upright photo's pixels and the view, for the gesture (not state: nothing redraws on it) */
private class PhotoMap {
    var toView: (P) -> P = { it }
    var toPhoto: (P) -> P = { it }
}

private fun DrawScope.drawPhoto(img: ImageBitmap, dst: Rect) {
    drawImage(img, srcOffset = IntOffset.Zero, srcSize = IntSize(img.width, img.height),
        dstOffset = IntOffset(dst.left.roundToInt(), dst.top.roundToInt()), dstSize = IntSize(dst.width.roundToInt(), dst.height.roundToInt()))
}

/** the photo around [at], magnified [ZOOM] times in a circle of radius [r] at [center], with the outline and a crosshair */
private fun DrawScope.drawLoupe(img: ImageBitmap, dst: Rect, outline: Path, at: Offset, center: Offset, r: Float, ring: Color, back: Color) {
    val circle = Path().apply { addOval(Rect(center, r)) }
    clipPath(circle) {
        drawRect(back, Offset(center.x - r, center.y - r), Size(2 * r, 2 * r))
        withTransform({
            translate(center.x - at.x * ZOOM, center.y - at.y * ZOOM)
            scale(ZOOM, ZOOM, Offset.Zero)
        }) {
            drawPhoto(img, dst)
            drawPath(outline, ring, style = Stroke(2.dp.toPx() / ZOOM))
        }
    }
    drawCircle(ring, r, center, style = Stroke(2.dp.toPx()))
    val cross = 8.dp.toPx()
    drawLine(ring, Offset(center.x - cross, center.y), Offset(center.x + cross, center.y), 1.5.dp.toPx())
    drawLine(ring, Offset(center.x, center.y - cross), Offset(center.x, center.y + cross), 1.5.dp.toPx())
}

private const val ZOOM = 3f
/** how far from a corner a finger still takes it */
private val REACH = 36.dp
/**
 * the preview is flattened at the page's own size (from the screen's copy, so it is quick) and shown at half: 문서's
 * cleaning is tuned to a page that size, and a smaller one loses its text to it
 */
private const val PREVIEW_SIDE = ScanNative.MAX_SIDE
