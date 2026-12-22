package com.falconoon.sealworks.scan

import android.view.SurfaceHolder
import android.view.SurfaceView
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.FastOutSlowInEasing
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.MotionDurationScale
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.geometry.lerp
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.util.lerp
import androidx.compose.ui.viewinterop.AndroidView
import com.falconoon.sealworks.R
import kotlin.coroutines.coroutineContext
import kotlin.math.min
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest

/** the outline over the paper: the app's blue, readable on white paper and on a dark desk */
private val OUTLINE = Color(0xFF4F74FF)
private val GLASS = Color(0x26FFFFFF)

/** where the preview's frame and the pages' button are in the window: a page flies from one to the other (not state: read as it is drawn) */
private class Places { var frame = Rect.Zero; var pages = Rect.Zero }

/** "Remove animations" in the system's settings (Compose scales its own animations by the same number) */
private suspend fun animationsOff(): Boolean = coroutineContext[MotionDurationScale]?.scaleFactor == 0f

/**
 * The live camera (A1): always black with white controls, whatever the theme. The whole 4:3 frame is visible, so what
 * is outlined is what is taken; the controls sit under it, or beside it where that shows more of it, and on a cover
 * screen only the shutter, 완료 and closing stay. Without the camera, one question with a way on instead.
 */
@Composable
internal fun CameraScreen(m: ScanModel, t: ScanStrings, a: ScanActions) {
    MaterialTheme(colorScheme = darkColorScheme(primary = Color.White, onPrimary = Color.Black, surface = Color.Black, onSurface = Color.White)) {
        CompositionLocalProvider(LocalContentColor provides Color.White) {
            Box(Modifier.fillMaxSize().background(Color.Black)) {
                when (m.camera) {
                    CameraState.Refused -> Instead(m, t, a, t.refused, null, t.allow, "scan-allow", { a.allow() }, orPick = true)
                    CameraState.Trouble -> Instead(m, t, a, t.trouble, t.troubleBody, t.reopen, "scan-reopen", { a.reopen() }, orPick = true)
                    CameraState.None -> Instead(m, t, a, t.noCamera, t.noCameraBody, t.pick, "scan-pick", { a.pick() }, orPick = false)
                    CameraState.Opening, CameraState.Up -> Live(m, t, a)
                }
            }
        }
    }
}

/** No preview: why, what to do about it in one tap, and the photo picker as the other way. */
@Composable
private fun Instead(m: ScanModel, t: ScanStrings, a: ScanActions, title: String, body: String?, main: String, tag: String, onMain: () -> Unit, orPick: Boolean) {
    Column(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing), horizontalAlignment = Alignment.CenterHorizontally) {
        Row(Modifier.fillMaxWidth().padding(4.dp), verticalAlignment = Alignment.CenterVertically) {
            CloseButton(t, a)
            Spacer(Modifier.weight(1f))
            if (m.pages.isNotEmpty()) TextButton(onClick = { a.done() }, Modifier.heightIn(min = 48.dp).testTag("scan-done").semantics { contentDescription = t.donePages(m.pages.size) }) { Text(t.done) }
        }
        Column(Modifier.weight(1f).widthIn(max = 560.dp).fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 24.dp, vertical = 16.dp), verticalArrangement = Arrangement.Center) {
            StepTitle(title)
            if (body != null) Text(body, Modifier.padding(top = 12.dp), color = Color.White.copy(alpha = 0.72f), fontSize = 16.sp, lineHeight = 24.sp)
        }
        Column(Modifier.padding(start = 20.dp, end = 20.dp, bottom = 12.dp), horizontalAlignment = Alignment.CenterHorizontally) {
            WideButton(main, tag, busy = if (m.importing) t.importing else null, onClick = onMain)
            if (orPick) QuietButton(t.pick, "scan-pick", enabled = !m.importing) { a.pick() }
        }
    }
}

@Composable
private fun Live(m: ScanModel, t: ScanStrings, a: ScanActions) {
    val places = remember { Places() }
    DisposableEffect(Unit) { onDispose { m.flights.clear() } }
    BoxWithConstraints(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing)) {
        val l = ScanLayout.of(maxWidth.value, maxHeight.value, m.tall)
        SideEffect { m.torchShown = !l.small }
        // one layout for both arrangements: the preview's surface stays where it is in the tree, so turning the phone
        // doesn't close the camera
        Layout(contents = listOf(
            { Lead(m, t, a, l) },
            { Preview(m, t, a, places, sayHere = !l.column) },
            { if (l.column) Under(m, t, a, places) else Beside(m, t, a, places, l) },
        ), modifier = Modifier.fillMaxSize()) { (lead, preview, trail), c ->
            val w = c.maxWidth; val h = c.maxHeight
            val loose = c.copy(minWidth = 0, minHeight = 0)
            val before = lead.map { it.measure(loose) }
            val after = trail.map { it.measure(loose) }
            fun size(of: List<androidx.compose.ui.layout.Placeable>) = of.maxOfOrNull { if (l.column) it.height else it.width } ?: 0
            val s0 = size(before); val s1 = size(after)
            val room = if (l.column) loose.copy(maxHeight = (h - s0 - s1).coerceAtLeast(0)) else loose.copy(maxWidth = (w - s0 - s1).coerceAtLeast(0))
            val view = preview.map { it.measure(room) }
            layout(w, h) {
                before.forEach { it.place(0, 0) }
                view.forEach { if (l.column) it.place(0, s0) else it.place(s0, 0) }
                after.forEach { if (l.column) it.place(0, h - it.height) else it.place(w - it.width, 0) }
            }
        }
    }
    for (f in m.flights) key(f) { Flight(f, places) { m.flights.remove(f) } }
}

/* ---------------- the preview ---------------- */

@Composable
private fun Preview(m: ScanModel, t: ScanStrings, a: ScanActions, places: Places, sayHere: Boolean) {
    val z = m.preview
    val shape = z?.shape ?: (4f / 3f)
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        Box(Modifier.aspectRatio(if (m.tall) 1f / shape else shape).onGloballyPositioned { places.frame = it.boundsInRoot() }) {
            // a SurfaceView: the system turns the camera's buffers for the display by itself, whatever way it is held.
            // Its surface gets the preview's own size, and only then goes to the camera
            if (z != null) key(z) {
                AndroidView({ c ->
                    SurfaceView(c).apply {
                        keepScreenOn = true
                        importantForAccessibility = android.view.View.IMPORTANT_FOR_ACCESSIBILITY_NO
                        holder.setFixedSize(z.w, z.h)
                        holder.addCallback(object : SurfaceHolder.Callback {
                            override fun surfaceCreated(h: SurfaceHolder) {}
                            override fun surfaceChanged(h: SurfaceHolder, format: Int, w: Int, hh: Int) { if (w == z.w && hh == z.h) a.surface(h.surface) }
                            override fun surfaceDestroyed(h: SurfaceHolder) = a.surface(null)
                        })
                    }
                }, Modifier.fillMaxSize())
            }
            Outline(m)
            Blink(m)
        }
        if (sayHere) StateLine(m, t, Modifier.align(Alignment.BottomCenter).padding(8.dp), Color(0xB3000000))
    }
}

/** The paper's outline, gliding from look to look: redrawn a frame at a time (never recomposed), and only while it moves. */
@Composable
private fun Outline(m: ScanModel) {
    val smooth = remember { QuadSmoother() }
    val drawn = remember { mutableIntStateOf(0) }
    LaunchedEffect(Unit) {
        val still = animationsOff()
        var last = 0L
        snapshotFlow { m.outline }.collectLatest { q ->
            smooth.aim(q)
            do {
                val more = withFrameNanos { now ->
                    val ms = (now - last) / 1e6f
                    last = now
                    smooth.step(if (ms > 100f) 16f else ms, !still)
                }
                drawn.intValue++
            } while (more)
        }
    }
    val path = remember { Path() }
    Canvas(Modifier.fillMaxSize()) {
        drawn.intValue
        val q = smooth.quad ?: return@Canvas
        path.trace(q, size, Offset.Zero)
        drawPath(path, OUTLINE, alpha = 0.28f * smooth.alpha)
        drawPath(path, OUTLINE, alpha = smooth.alpha, style = Stroke(2.5.dp.toPx(), join = StrokeJoin.Round))
    }
}

/** [q], in shares of a frame [size] large at [at] */
private fun Path.trace(q: List<P>, size: Size, at: Offset) {
    rewind()
    q.forEachIndexed { i, p -> val x = at.x + p.x * size.width; val y = at.y + p.y * size.height; if (i == 0) moveTo(x, y) else lineTo(x, y) }
    close()
}

/** the frame goes dark for a blink as the photo is taken */
@Composable
private fun Blink(m: ScanModel) {
    val dark = remember { Animatable(0f) }
    val from = remember { m.blinks }
    LaunchedEffect(m.blinks) {
        if (m.blinks == from || animationsOff()) return@LaunchedEffect
        dark.snapTo(0.8f)
        dark.animateTo(0f, tween(260, easing = LinearEasing))
    }
    Canvas(Modifier.fillMaxSize()) { if (dark.value > 0f) drawRect(Color.Black, alpha = dark.value) }
}

/** The page that was just taken, cut out along its outline, flying from the preview into the pages' button. */
@Composable
private fun Flight(f: ScanFlight, places: Places, landed: () -> Unit) {
    val go = remember { Animatable(0f) }
    LaunchedEffect(Unit) {
        go.animateTo(1f, tween(460, easing = FastOutSlowInEasing))
        landed()
    }
    val path = remember { Path() }
    Canvas(Modifier.fillMaxSize()) {
        val from = places.frame; val to = places.pages
        if (from.isEmpty || to.isEmpty) return@Canvas
        val k = go.value
        path.trace(f.quad, from.size, from.topLeft)
        val page = path.getBounds()
        if (page.isEmpty) return@Canvas
        val end = min(to.width / page.width, to.height / page.height)
        val at = lerp(page.center, to.center, k)
        withTransform({
            translate(at.x - page.center.x, at.y - page.center.y)
            val s = lerp(1f, end, k)
            scale(s, s, page.center)
        }) {
            clipPath(path) {
                drawImage(f.picture, srcSize = IntSize(f.picture.width, f.picture.height), alpha = min(1f, (1f - k) * 6f),
                    dstOffset = IntOffset(from.left.roundToInt(), from.top.roundToInt()), dstSize = IntSize(from.width.roundToInt(), from.height.roundToInt()))
            }
        }
    }
}

/* ---------------- the controls ---------------- */

/** closing and the torch, over the preview or before it; a cover screen has them with the shutter, or not at all */
@Composable
private fun Lead(m: ScanModel, t: ScanStrings, a: ScanActions, l: ScanLayout) {
    when {
        l.column -> Row(Modifier.fillMaxWidth().padding(4.dp)) { CloseButton(t, a); Spacer(Modifier.weight(1f)); if (!l.small) Torch(m, t, a) }
        !l.small -> Column(Modifier.fillMaxHeight().padding(4.dp)) { CloseButton(t, a); Spacer(Modifier.weight(1f)); Torch(m, t, a) }
    }
}

@Composable
private fun CloseButton(t: ScanStrings, a: ScanActions) {
    IconButton(onClick = { a.back() }, Modifier.size(48.dp).testTag("scan-close")) { Icon(painterResource(R.drawable.ic_close), t.close) }
}

@Composable
private fun Torch(m: ScanModel, t: ScanStrings, a: ScanActions) {
    if (!m.hasTorch) return
    Box(Modifier.size(48.dp).clip(CircleShape).background(if (m.torch) Color.White else Color.Transparent)
        .toggleable(m.torch, role = Role.Switch) { a.torch() }.testTag("scan-torch").semantics { contentDescription = t.torch }, contentAlignment = Alignment.Center) {
        Icon(painterResource(if (m.torch) R.drawable.ic_scan_torch_on else R.drawable.ic_scan_torch), null, tint = if (m.torch) Color.Black else Color.White)
    }
}

/** under the preview: the line; pictures, the shutter and the pages; 자동 / 수동 */
@Composable
private fun Under(m: ScanModel, t: ScanStrings, a: ScanActions, places: Places) {
    Column(Modifier.fillMaxWidth().padding(bottom = 4.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        StateLine(m, t, Modifier.padding(horizontal = 16.dp, vertical = 12.dp), GLASS)
        Row(Modifier.widthIn(max = 480.dp).fillMaxWidth().padding(horizontal = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.weight(1f), contentAlignment = Alignment.Center) { PickButton(t, a) }
            Shutter(m, t, a)
            Box(Modifier.weight(1f), contentAlignment = Alignment.Center) { Pages(m, t, a, places, thumb = true) }
        }
        ByItself(m, t, a)
    }
}

/** beside the preview, the shutter in the middle where a thumb is */
@Composable
private fun Beside(m: ScanModel, t: ScanStrings, a: ScanActions, places: Places, l: ScanLayout) {
    Column(Modifier.fillMaxHeight().widthIn(min = 88.dp, max = 168.dp).padding(horizontal = 4.dp, vertical = if (l.small) 0.dp else 4.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Box(Modifier.weight(1f), contentAlignment = Alignment.Center) { if (l.small) CloseButton(t, a) else PickButton(t, a) }
        Shutter(m, t, a)
        Column(Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.SpaceEvenly) {
            Pages(m, t, a, places, thumb = false)
            if (!l.small) ByItself(m, t, a)
        }
    }
}

/**
 * The camera's one line. TalkBack hears it once it has settled for a moment, politely and only when it is another one:
 * the words on the screen can change faster than they can be said.
 */
@Composable
private fun StateLine(m: ScanModel, t: ScanStrings, modifier: Modifier, back: Color) {
    val words = if (m.importing) t.importing else t.line(m.line)
    var said by remember { mutableStateOf(words) }
    LaunchedEffect(words) { delay(600); said = words }
    Text(words, modifier.clip(RoundedCornerShape(24.dp)).background(back).padding(horizontal = 18.dp, vertical = 9.dp)
        .clearAndSetSemantics { testTag = "scan-line"; contentDescription = said; liveRegion = LiveRegionMode.Polite },
        color = Color.White, fontSize = 16.sp, lineHeight = 22.sp, fontWeight = FontWeight.Medium, textAlign = TextAlign.Center)
}

@Composable
private fun PickButton(t: ScanStrings, a: ScanActions) {
    IconButton(onClick = { a.pick() }, Modifier.size(56.dp).testTag("scan-pick")) { Icon(painterResource(R.drawable.ic_scan_photos), t.pick, Modifier.size(28.dp)) }
}

/** The shutter: always there, always shoots; its ring fills while the paper is held steady. */
@Composable
private fun Shutter(m: ScanModel, t: ScanStrings, a: ScanActions) {
    // looks come some fifteen times a second: the ring runs on between them, read only as it is drawn
    val ring = animateFloatAsState(m.ring, tween(130, easing = LinearEasing), label = "ring")
    Canvas(Modifier.size(80.dp).clip(CircleShape).clickable(role = Role.Button) { a.shutter() }.testTag("scan-shutter").semantics { contentDescription = t.shutter }) {
        val line = 5.dp.toPx()
        val r = size.minDimension / 2 - line / 2 - 1.dp.toPx()
        drawCircle(Color.White.copy(alpha = 0.45f), r, style = Stroke(line))
        drawCircle(Color.White, r - line / 2 - 4.dp.toPx())
        if (ring.value > 0f) drawArc(OUTLINE, -90f, 360f * ring.value, false, Offset(center.x - r, center.y - r), Size(2 * r, 2 * r), style = Stroke(line, cap = StrokeCap.Round))
    }
}

/** The pages taken: the last one small, how many, and 완료. One button; its place is there before the first page, for that page to fly to. */
@Composable
private fun Pages(m: ScanModel, t: ScanStrings, a: ScanActions, places: Places, thumb: Boolean) {
    val n = m.pages.size
    Box(Modifier.widthIn(min = 72.dp).heightIn(min = if (thumb) 96.dp else 48.dp).onGloballyPositioned { places.pages = it.boundsInRoot() }, contentAlignment = Alignment.Center) {
        if (n == 0) return@Box
        Column(Modifier.clip(RoundedCornerShape(16.dp)).clickable(role = Role.Button) { a.done() }
            .clearAndSetSemantics { testTag = "scan-done"; contentDescription = t.donePages(n); role = Role.Button; onClick { a.done(); true } }
            .heightIn(min = 48.dp).widthIn(min = 64.dp).padding(4.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
            if (thumb) Box(Modifier.padding(bottom = 6.dp)) {
                // a page still on its way isn't here yet
                val p = m.pages.getOrNull(n - 1 - m.flights.size)
                Box(Modifier.padding(6.dp).height(48.dp).aspectRatio(0.75f).clip(RoundedCornerShape(6.dp)).background(GLASS).border(1.5.dp, Color.White, RoundedCornerShape(6.dp))) {
                    p?.thumb?.let { Image(it, null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop) }
                }
                Count(n, Modifier.align(Alignment.TopEnd))
            }
            Row(Modifier.clip(RoundedCornerShape(50)).background(Color.White).padding(horizontal = 14.dp, vertical = 5.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(t.done, color = Color.Black, fontSize = 15.sp, lineHeight = 20.sp, fontWeight = FontWeight.Bold, maxLines = 1, softWrap = false)
                if (!thumb) Count(n, Modifier.padding(start = 6.dp))
            }
        }
    }
}

@Composable
private fun Count(n: Int, modifier: Modifier) {
    Text("$n", modifier.widthIn(min = 20.dp).clip(RoundedCornerShape(50)).background(OUTLINE).padding(horizontal = 6.dp, vertical = 1.dp),
        color = Color.White, fontSize = 12.sp, lineHeight = 17.sp, fontWeight = FontWeight.Bold, textAlign = TextAlign.Center, maxLines = 1)
}

/** 자동 / 수동 */
@Composable
private fun ByItself(m: ScanModel, t: ScanStrings, a: ScanActions) {
    Row(Modifier.selectableGroup().semantics { contentDescription = t.shooting }) {
        for (on in listOf(true, false)) {
            val now = m.auto == on
            Box(Modifier.heightIn(min = 48.dp).widthIn(min = 48.dp).selectable(now, role = Role.RadioButton) { a.auto(on) }.testTag(if (on) "scan-auto" else "scan-manual"),
                contentAlignment = Alignment.Center) {
                Text(if (on) t.auto else t.manual, Modifier.clip(RoundedCornerShape(50)).background(if (now) GLASS else Color.Transparent).padding(horizontal = 12.dp, vertical = 5.dp),
                    color = if (now) Color.White else Color.White.copy(alpha = 0.7f), fontSize = 14.sp, lineHeight = 20.sp,
                    fontWeight = if (now) FontWeight.Bold else FontWeight.Normal, maxLines = 1, softWrap = false)
            }
        }
    }
}
