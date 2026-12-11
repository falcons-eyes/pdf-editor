package com.falconoon.sealworks.frame

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.layout.positionInParent
import androidx.compose.ui.res.painterResource
import com.falconoon.sealworks.R
import kotlinx.coroutines.delay
import kotlinx.coroutines.withTimeoutOrNull
import kotlin.math.hypot

/** the open dialog sheet's title, for controls the page posts without a label of their own (the pad) */
internal val LocalDialogTitle = compositionLocalOf { "" }

/** the pad's ink: the page's colour for it, or near-black (the pad is white in dark mode too, as the page's canvas is) */
internal fun padInk(color: String?): Color = cssColor(color) ?: Color(0xFF1A1A1A)

/**
 * The page sorter's columns in [width] (the sheet's content width): as many as leave each card (its share, 10dp gaps
 * between, less a hair) room for its page's [buttons] at 36dp or more, at least one. The Flip4's cover screen (212dp of
 * content) gets one, a 360dp phone (312dp) and a 411dp one (363dp) two.
 */
internal fun pageCols(width: Dp, buttons: Int): Int = maxOf(1, ((width + 9.dp) / (36.dp * buttons + 10.dp)).toInt())

/** a page card's buttons: 40dp, or the card's width shared among them where that is less */
internal fun pageButton(cardW: Dp, buttons: Int): Dp = if (buttons <= 0) 40.dp else minOf(40.dp, cardW / buttons)

/** a page dropped [at] a [card] lands before it: above its middle in one column, left of it with columns side by side */
internal fun dropBefore(cols: Int, at: Offset, card: Rect): Boolean = if (cols == 1) at.y < card.center.y else at.x < card.center.x

/**
 * The page's picture of the pad has caught up with the native strokes: no stroke is being drawn and the last one ended
 * a while ago (the page posts its picture several times during a stroke, and one taken just before the "up" can arrive
 * after it), or nothing has been drawn yet
 */
internal fun padCatchesUp(drawing: Boolean, now: Long, lastUp: Long): Boolean = !drawing && (lastUp == 0L || now - lastUp >= 120L)

/** a node, or one inside it, is the signature pad */
internal fun hasPad(nodes: List<PanelNode>?): Boolean = nodes?.any { it.t == "pad" || hasPad(it.items) } == true

/**
 * Drawing a signature (the spike's SignaturePad): the finger's points go to the page's hidden canvas as pointer events
 * (Frame.pad, overlays.js __shellPad), so the page smooths, keeps and saves the strokes as always. Waiting for a point's
 * round trip would make the line lag, so the strokes are painted natively with the page's strokePath formula (faster is
 * thinner) until the page's picture (the node's src) has caught up with them (padCatchesUp).
 */
@Composable
internal fun SignaturePad(frame: Frame, node: PanelNode) {
    val ref = node.ref ?: return
    val cssW = (node.num ?: 320.0).toFloat().coerceAtLeast(1f)
    val cssH = (node.max ?: 160.0).toFloat().coerceAtLeast(1f)
    val ink = padInk(node.color)
    val base = (node.step ?: 2.6).toFloat()
    val title = LocalDialogTitle.current
    val cs = MaterialTheme.colorScheme
    val density = LocalDensity.current
    // the strokes drawn natively since the page's picture last caught up: finished ones, then the one being drawn
    val live = remember { mutableStateListOf<List<PadPoint>>() }
    var drawing by remember { mutableStateOf(false) }
    var lastUp by remember { mutableStateOf(0L) }
    var size by remember { mutableStateOf(IntSize.Zero) }
    // the page's new picture arrived: once it has every stroke, the native ones have done their job
    LaunchedEffect(node.src) { if (padCatchesUp(drawing, android.os.SystemClock.uptimeMillis(), lastUp)) live.clear() }
    // ... and by 600ms after the last stroke the page has posted its picture of it (it posts within 300ms of a change)
    LaunchedEffect(lastUp) { if (lastUp != 0L) { delay(600); if (!drawing) live.clear() } }
    val shape = RoundedCornerShape(10.dp)
    Box(Modifier.fillMaxWidth().aspectRatio(cssW / cssH).clip(shape).background(Color.White)
        .border(1.dp, cs.outlineVariant, shape)
        .testTag("frame-pad").semantics { contentDescription = title }
        .onSizeChanged { size = it }
        .pointerInput(ref) {
            awaitEachGesture {
                val down = awaitFirstDown()
                down.consume()
                fun css(o: Offset) = Offset(o.x / size.width * cssW, o.y / size.height * cssH)
                var c = css(down.position)
                var pts = listOf(PadPoint(c.x, c.y, down.uptimeMillis))
                drawing = true
                live.add(pts)
                val k = live.lastIndex
                frame.pad(ref, "down", c.x, c.y)
                while (true) {
                    val ch = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                    if (!ch.pressed) { ch.consume(); break }
                    if (ch.positionChange() != Offset.Zero) {
                        c = css(ch.position)
                        pts = pts + PadPoint(c.x, c.y, ch.uptimeMillis)
                        if (k < live.size) live[k] = pts
                        frame.pad(ref, "move", c.x, c.y)
                    }
                    ch.consume()
                }
                frame.pad(ref, "up", c.x, c.y)
                drawing = false
                lastUp = android.os.SystemClock.uptimeMillis()
            }
        }) {
        // the page's dashed baseline, where a signature sits
        Canvas(Modifier.fillMaxSize()) {
            val k = this.size.width / cssW
            val y = this.size.height - 56f * k
            drawLine(Color(0xFFC9CFDB), Offset(24f * k, y), Offset(this.size.width - 24f * k, y), strokeWidth = 1f * k,
                pathEffect = PathEffect.dashPathEffect(floatArrayOf(4f * k, 3f * k)))
        }
        Thumb(node.src, Modifier.fillMaxSize())
        Canvas(Modifier.fillMaxSize()) {
            val k = this.size.width / cssW
            for (pts in live) {
            if (pts.size == 1) drawCircle(ink, base * k * 0.6f, Offset(pts[0].x * k, pts[0].y * k))
            for (i in 1 until pts.size) {
                val a = pts[i - 1]
                val b = pts[i]
                val v = hypot(b.x - a.x, b.y - a.y) / maxOf(1L, b.t - a.t).toFloat()
                val w = base * (1.35f - v * 0.35f).coerceIn(0.55f, 1.35f)
                val m0 = if (i > 1) Offset((pts[i - 2].x + a.x) / 2, (pts[i - 2].y + a.y) / 2) else Offset(a.x, a.y)
                val m1 = Offset((a.x + b.x) / 2, (a.y + b.y) / 2)
                val path = Path().apply { moveTo(m0.x * k, m0.y * k); quadraticTo(a.x * k, a.y * k, m1.x * k, m1.y * k) }
                drawPath(path, ink, style = Stroke(w * k, cap = StrokeCap.Round, join = StrokeJoin.Round))
            }
            }
        }
        // the page's hint, where the page puts it (over a blank pad: the page hides it once there are strokes)
        if (!node.hint.isNullOrEmpty() && live.isEmpty()) {
            val k = if (size.width > 0) size.width / cssW else 1f
            with(density) {
                Text(node.hint, color = Color(0xFF687083), style = MaterialTheme.typography.labelMedium,
                    modifier = Modifier.align(Alignment.BottomStart).padding(start = (24f * k).toDp(), bottom = (34f * k).toDp()))
            }
        }
    }
}

internal data class PadPoint(val x: Float, val y: Float, val t: Long)

/** set while a page card is lifted in 쪽 정리: the dialog sheet doesn't take the drag meanwhile */
internal val LocalSheetHold = compositionLocalOf<MutableState<Boolean>?> { null }

/**
 * 쪽 정리 (the spike's PageGrid): one card per page with the page's own thumbnail, its number and a dot for a page with
 * items, and its move / rotate / delete buttons, named by the page. A tap on a thumbnail is the page's (it goes to that
 * page); a long press then drag moves a page: the drop is the page's own drag and drop (Frame.pageDrop).
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun PageGrid(frame: Frame, items: List<PanelNode>) {
    val cs = MaterialTheme.colorScheme
    val hold = LocalSheetHold.current
    // drag state: which card, where the finger is (in the grid), and where it would land
    var dragFrom by remember { mutableStateOf<Int?>(null) }
    // the columns the cards were last laid out in (the drop's before/after reads them)
    var colsNow by remember { mutableIntStateOf(2) }
    var dragAt by remember { mutableStateOf(Offset.Zero) }
    val bounds = remember { mutableStateMapOf<Int, Rect>() }
    val target: Pair<Int, Boolean>? = dragFrom?.let { from ->
        bounds.entries.firstOrNull { (i, r) -> i != from && r.contains(dragAt) }?.let { (i, r) -> i to dropBefore(colsNow, dragAt, r) }
    }
    // the page draws its cards again (new refs) after every move: the gesture reads the latest
    val cur by rememberUpdatedState(items)
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val cols = pageCols(maxWidth, cur.maxOfOrNull { it.items?.size ?: 0 } ?: 4)
        SideEffect { colsNow = cols }
        // a hair under the exact share: rounded to pixels, two exact halves can overflow the row and wrap
        // one column: a card no wider than a phone's, so a page and its buttons fit the cover screen's sheet together
        val cardW = if (cols == 1) minOf(maxWidth - 1.dp, 180.dp) else (maxWidth - 10.dp * (cols - 1) - 1.dp) / cols
        FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp, Alignment.CenterHorizontally), verticalArrangement = Arrangement.spacedBy(12.dp),
            modifier = Modifier.pointerInput(Unit) {
                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = false)
                    val start = bounds.entries.firstOrNull { it.value.contains(down.position) }?.key ?: return@awaitEachGesture
                    // a long press picks the card up; lifting or moving first is a tap or a scroll, left to the others
                    val gaveUp = withTimeoutOrNull(viewConfiguration.longPressTimeoutMillis) {
                        while (true) {
                            val c = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: return@withTimeoutOrNull true
                            if (!c.pressed || (c.position - down.position).getDistance() > viewConfiguration.touchSlop) return@withTimeoutOrNull true
                        }
                        @Suppress("UNREACHABLE_CODE") false
                    }
                    if (gaveUp == true) return@awaitEachGesture
                    dragFrom = start
                    dragAt = down.position
                    hold?.value = true
                    try {
                        while (true) {
                            val c = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                            if (!c.pressed) { c.consume(); break }
                            dragAt = c.position
                            c.consume()
                        }
                        val t = bounds.entries.firstOrNull { (i, r) -> i != start && r.contains(dragAt) }
                        val list = cur
                        if (t != null && start < list.size && t.key < list.size) {
                            frame.pageDrop(list[start].ref ?: "", list[t.key].ref ?: "", dropBefore(colsNow, dragAt, t.value))
                        }
                    } finally {
                        dragFrom = null
                        hold?.value = false
                    }
                }
            }) {
            items.forEachIndexed { i, p ->
                val ar = (p.num ?: 0.707).toFloat().coerceIn(0.3f, 3f)
                val lifted = dragFrom == i
                val landing = target?.first == i
                Column(Modifier.width(cardW)
                    .onPlaced { c -> val o = c.positionInParent(); bounds[i] = Rect(o, Size(c.size.width.toFloat(), c.size.height.toFloat())) }
                    .then(if (lifted) Modifier.background(cs.primaryContainer.copy(alpha = 0.4f), RoundedCornerShape(12.dp)) else Modifier),
                    horizontalAlignment = Alignment.CenterHorizontally) {
                    Box(Modifier.fillMaxWidth().height(cardW * 1.2f), contentAlignment = Alignment.Center) {
                        Box(Modifier.aspectRatio(ar).fillMaxHeight().clip(RoundedCornerShape(6.dp)).background(Color.White)
                            .border(if (landing) 2.dp else 1.dp, if (landing) cs.primary else cs.outlineVariant, RoundedCornerShape(6.dp))
                            .clickable(onClickLabel = null) { p.ref?.let { frame.act(it, "click") } }
                            .semantics { p.alt?.let { contentDescription = it } }) {
                            Thumb(p.src, Modifier.fillMaxSize())
                            if (p.on == true) Box(Modifier.align(Alignment.TopEnd).padding(6.dp).size(10.dp).clip(CircleShape).background(cs.primary))
                        }
                        // where a dragged page would land
                        if (landing) {
                            // a bar on the side the page would land: top or bottom in one column, left or right otherwise
                            val before = target!!.second
                            if (cols == 1) Box(Modifier.align(if (before) Alignment.TopCenter else Alignment.BottomCenter).height(3.dp).fillMaxWidth().background(cs.primary))
                            else Box(Modifier.align(if (before) Alignment.CenterStart else Alignment.CenterEnd).width(3.dp).fillMaxHeight().background(cs.primary))
                        }
                    }
                    Text(p.label ?: "", style = MaterialTheme.typography.labelMedium, modifier = Modifier.padding(top = 4.dp))
                    Row {
                        for (b in p.items ?: emptyList()) {
                            val enabled = b.disabled != true && b.ref != null
                            IconButton(onClick = { b.ref?.let { frame.act(it, "click") } }, enabled = enabled, modifier = Modifier.size(pageButton(cardW, p.items?.size ?: 0))) {
                                Icon(painterResource(pageIcon(b.key)), b.label, Modifier.size(20.dp),
                                    tint = if (b.danger == true && enabled) cs.error else LocalContentColor.current)
                            }
                        }
                    }
                }
            }
        }
    }
}

/** a page card's button: its icon by the page's data-act */
internal fun pageIcon(key: String?): Int = when (key) {
    "up" -> R.drawable.ic_pg_up
    "down" -> R.drawable.ic_pg_down
    "rot" -> R.drawable.ic_pg_rot
    else -> R.drawable.ic_pg_del
}
