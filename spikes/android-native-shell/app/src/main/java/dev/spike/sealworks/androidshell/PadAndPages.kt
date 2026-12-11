package dev.spike.sealworks.androidshell

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.layout.onPlaced
import androidx.compose.ui.layout.positionInParent
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import kotlin.math.hypot

/**
 * Drawing a signature (PadAndPages.swift's SignaturePad): the finger's points go to the page's hidden canvas as pointer
 * events (`__shellPad`), so the page smooths, keeps and saves the strokes as always. Waiting for a point's round trip
 * would make the line lag, so the stroke being drawn is painted natively with the page's own strokePath formula
 * (faster → thinner); when the finger lifts, the page's picture replaces it.
 */
@Composable
fun SignaturePad(shell: Shell, node: PanelNode) {
    val cssW = (node.num ?: 320.0).toFloat(); val cssH = (node.max ?: 160.0).toFloat()
    val ink = cssColor(node.color) ?: MaterialTheme.colorScheme.onSurface
    val base = (node.step ?: 2.6).toFloat()
    data class P(val x: Float, val y: Float, val t: Long)
    val live = remember { mutableStateListOf<P>() }
    var size by remember { mutableStateOf(IntSize.Zero) }
    // the page's new picture arrived: the native stroke has done its job
    LaunchedEffect(node.src) { live.clear() }
    val cs = MaterialTheme.colorScheme
    Box(Modifier.fillMaxWidth().aspectRatio(cssW / cssH).clip(RoundedCornerShape(14.dp)).background(Color.White)
        .border(1.dp, cs.outlineVariant, RoundedCornerShape(14.dp))
        .onSizeChanged { size = it }
        .pointerInput(node.ref) {
            awaitEachGesture {
                val down = awaitFirstDown()
                down.consume()
                fun css(o: Offset) = Offset(o.x / size.width * cssW, o.y / size.height * cssH)
                live.clear()
                var c = css(down.position); live.add(P(c.x, c.y, down.uptimeMillis))
                shell.run("window.__shellPad?.(${Shell.q(node.ref ?: "")}, 'down', ${c.x}, ${c.y}); void 0")
                while (true) {
                    val ev = awaitPointerEvent()
                    val ch = ev.changes.firstOrNull { it.id == down.id } ?: break
                    if (!ch.pressed) { shell.run("window.__shellPad?.(${Shell.q(node.ref ?: "")}, 'up', ${c.x}, ${c.y}); void 0"); ch.consume(); break }
                    if (ch.positionChange() != Offset.Zero) {
                        c = css(ch.position); live.add(P(c.x, c.y, ch.uptimeMillis))
                        shell.run("window.__shellPad?.(${Shell.q(node.ref ?: "")}, 'move', ${c.x}, ${c.y}); void 0")
                        ch.consume()
                    }
                }
            }
        }) {
        Thumb(node.src, Modifier.fillMaxSize())
        Canvas(Modifier.fillMaxSize()) {
            val k = size.width / cssW
            val pts = live.toList()
            if (pts.size == 1) drawCircle(ink, base * k * 0.6f, Offset(pts[0].x * k, pts[0].y * k))
            for (i in 1 until pts.size) {
                val a = pts[i - 1]; val b = pts[i]
                val v = hypot(b.x - a.x, b.y - a.y) / maxOf(1L, b.t - a.t).toFloat()
                val w = base * (1.35f - v * 0.35f).coerceIn(0.55f, 1.35f)
                val m0 = if (i > 1) Offset((pts[i - 2].x + a.x) / 2, (pts[i - 2].y + a.y) / 2) else Offset(a.x, a.y)
                val m1 = Offset((a.x + b.x) / 2, (a.y + b.y) / 2)
                val path = Path().apply { moveTo(m0.x * k, m0.y * k); quadraticTo(a.x * k, a.y * k, m1.x * k, m1.y * k) }
                drawPath(path, ink, style = Stroke(w * k, cap = StrokeCap.Round, join = StrokeJoin.Round))
            }
        }
        if (!node.hint.isNullOrEmpty() && live.isEmpty()) Text(node.hint, color = Color(0xFF8A8A92), textAlign = TextAlign.Center,
            style = MaterialTheme.typography.bodyMedium, modifier = Modifier.align(Alignment.Center).padding(16.dp))
    }
}

/**
 * 쪽 정리 (PadAndPages.swift's PageGrid): one card per page with the page's own thumbnail and its move / rotate / delete
 * buttons. A long press then drag moves a page: the drop becomes the page's own drag and drop (`__shellPageDrop`).
 */
@Composable
fun PageGrid(shell: Shell, items: List<PanelNode>) {
    val cs = MaterialTheme.colorScheme
    // drag state: which card, where the finger is (in the grid), and where it would land
    var dragFrom by remember { mutableStateOf<Int?>(null) }
    var dragAt by remember { mutableStateOf(Offset.Zero) }
    val bounds = remember { mutableStateMapOf<Int, androidx.compose.ui.geometry.Rect>() }
    val target: Pair<Int, Boolean>? = dragFrom?.let { from ->
        bounds.entries.firstOrNull { (i, r) -> i != from && r.contains(dragAt) }?.let { (i, r) -> i to (dragAt.x < r.center.x) }
    }
    // the page re-renders its cards (new refs) after every move: the gesture, keyed on the count, reads the latest
    val cur by rememberUpdatedState(items)
    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val cols = maxOf(2, (maxWidth / 150.dp).toInt())
        // a hair under the exact share: rounded to pixels, two exact halves can overflow the row and wrap
        val cardW = (maxWidth - 10.dp * (cols - 1) - 1.dp) / cols
        FlowRow(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(12.dp),
            modifier = Modifier.pointerInput(items.size) {
                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = false)
                    val start = bounds.entries.firstOrNull { it.value.contains(down.position) }?.key ?: return@awaitEachGesture
                    // a long press picks the card up
                    val gaveUp = withTimeoutOrNull(viewConfiguration.longPressTimeoutMillis) {
                        while (true) { val c = awaitPointerEvent().changes.first(); if (!c.pressed || (c.position - down.position).getDistance() > viewConfiguration.touchSlop) return@withTimeoutOrNull true }
                        @Suppress("UNREACHABLE_CODE") false
                    }
                    if (gaveUp == true) return@awaitEachGesture
                    dragFrom = start; dragAt = down.position
                    while (true) {
                        val e = awaitPointerEvent(); val c = e.changes.first()
                        if (!c.pressed) break
                        dragAt = c.position; c.consume()
                    }
                    val t = bounds.entries.firstOrNull { (i, r) -> i != start && r.contains(dragAt) }
                    if (t != null) {
                        val before = dragAt.x < t.value.center.x
                        shell.run("window.__shellPageDrop?.(${Shell.q(cur[start].ref ?: "")}, ${Shell.q(cur[t.key].ref ?: "")}, $before)")
                    }
                    dragFrom = null
                }
            }) {
            items.forEachIndexed { i, p ->
                val ar = (p.num ?: 0.707).toFloat().coerceIn(0.3f, 3f)
                Column(Modifier.width(cardW)
                    .androidxOnPlaced { r -> bounds[i] = r }
                    .then(if (dragFrom == i) Modifier.background(cs.primaryContainer.copy(alpha = 0.4f), RoundedCornerShape(12.dp)) else Modifier),
                    horizontalAlignment = Alignment.CenterHorizontally) {
                    Box(Modifier.fillMaxWidth().height(cardW * 1.2f), contentAlignment = Alignment.Center) {
                        Box(Modifier.aspectRatio(ar).fillMaxHeight().clip(RoundedCornerShape(6.dp)).background(Color.White)
                            .border(if (target?.first == i) 2.dp else 1.dp, if (target?.first == i) cs.primary else cs.outlineVariant, RoundedCornerShape(6.dp))
                            .clickable { shell.act(p.ref, "click") }) {
                            Thumb(p.src, Modifier.fillMaxSize())
                            if (p.on == true) Box(Modifier.align(Alignment.TopEnd).padding(6.dp).size(10.dp).clip(CircleShape).background(cs.primary))
                        }
                        // where a dragged page would land
                        if (target?.first == i) Box(Modifier.align(if (target.second) Alignment.CenterStart else Alignment.CenterEnd).width(3.dp).fillMaxHeight().background(cs.primary))
                    }
                    Text(p.label ?: "", style = MaterialTheme.typography.labelMedium, modifier = Modifier.padding(top = 4.dp))
                    Row {
                        for (b in p.items ?: emptyList()) IconButton(onClick = { shell.act(b.ref, "click") }, enabled = b.disabled != true, modifier = Modifier.size(36.dp)) {
                            Icon(when (b.key) { "up" -> Icons.Outlined.ArrowUpward; "down" -> Icons.Outlined.ArrowDownward; "rot" -> Icons.Outlined.RotateRight; "del" -> Icons.Outlined.Delete; else -> Icons.Outlined.MoreHoriz },
                                b.label, Modifier.size(18.dp), tint = if (b.danger == true && b.disabled != true) cs.error else LocalContentColor.current)
                        }
                    }
                }
            }
        }
    }
}

/** the card's bounds in the grid's coordinates (FlowRow children are placed relative to it) */
private fun Modifier.androidxOnPlaced(f: (androidx.compose.ui.geometry.Rect) -> Unit) =
    this.then(Modifier.onPlaced { c -> val p = c.positionInParent(); f(androidx.compose.ui.geometry.Rect(p, androidx.compose.ui.geometry.Size(c.size.width.toFloat(), c.size.height.toFloat()))) })
