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
import androidx.compose.ui.unit.dp
import kotlin.math.hypot

/** the open dialog sheet's title, for controls the page posts without a label of their own (the pad) */
internal val LocalDialogTitle = compositionLocalOf { "" }

/** the pad's ink: the page's colour for it, or near-black (the pad is white in dark mode too, as the page's canvas is) */
internal fun padInk(color: String?): Color = cssColor(color) ?: Color(0xFF1A1A1A)

/** a node, or one inside it, is the signature pad */
internal fun hasPad(nodes: List<PanelNode>?): Boolean = nodes?.any { it.t == "pad" || hasPad(it.items) } == true

/**
 * Drawing a signature (the spike's SignaturePad): the finger's points go to the page's hidden canvas as pointer events
 * (Frame.pad, overlays.js __shellPad), so the page smooths, keeps and saves the strokes as always. Waiting for a point's
 * round trip would make the line lag, so the stroke being drawn is painted natively with the page's strokePath formula
 * (faster is thinner); the page's picture (the node's src) replaces it when it arrives.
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
    val live = remember { mutableStateListOf<PadPoint>() }
    var size by remember { mutableStateOf(IntSize.Zero) }
    // the page's new picture arrived: the native stroke has done its job
    LaunchedEffect(node.src) { live.clear() }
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
                live.clear()
                var c = css(down.position)
                live.add(PadPoint(c.x, c.y, down.uptimeMillis))
                frame.pad(ref, "down", c.x, c.y)
                while (true) {
                    val ch = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                    if (!ch.pressed) { ch.consume(); break }
                    if (ch.positionChange() != Offset.Zero) {
                        c = css(ch.position)
                        live.add(PadPoint(c.x, c.y, ch.uptimeMillis))
                        frame.pad(ref, "move", c.x, c.y)
                    }
                    ch.consume()
                }
                frame.pad(ref, "up", c.x, c.y)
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
            val pts = live.toList()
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
