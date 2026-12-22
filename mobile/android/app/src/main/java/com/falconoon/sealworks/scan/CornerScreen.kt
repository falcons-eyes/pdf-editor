package com.falconoon.sealworks.scan

import android.graphics.Bitmap
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitTouchSlopOrCancellation
import androidx.compose.foundation.gestures.drag
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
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
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import com.falconoon.sealworks.R
import kotlin.math.hypot
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** 모서리 맞추기: one page's photo with its four corners to drag, and 이대로 맞추기. Back leaves the corners as they were. */
@Composable
internal fun CornerScreen(m: ScanModel, t: ScanStrings, a: ScanActions) {
    val page = m.current ?: return
    var quad by remember(page) { mutableStateOf(page.quad.orEmpty()) }
    var photo by remember(page) { mutableStateOf<Bitmap?>(null) }
    LaunchedEffect(page) {
        photo = withContext(Dispatchers.Default) { try { ScanImages.shown(page.photo) } catch (e: Throwable) { null } }
        if (photo == null) a.back() // it can't be shown (no memory, the file gone): the check is still there
    }
    StepLayout(
        top = {
            Row(Modifier.fillMaxWidth().padding(4.dp)) {
                IconButton(onClick = { a.back() }, Modifier.size(48.dp).testTag("scan-back")) { Icon(painterResource(R.drawable.ic_back), t.backToCheck) }
            }
        },
        title = { StepTitle(t.cornersQ) },
        picture = {
            val b = photo
            if (b == null || quad.size != 4) Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator(Modifier.size(28.dp), strokeWidth = 3.dp) }
            else PhotoArea(b, page.w, page.h, page.turns, { quad }, { quad = it }, t, Modifier.fillMaxSize())
        },
        buttons = { WideButton(t.setCorners, "scan-set-corners", enabled = photo != null) { a.setCorners(quad) } },
    )
}

/**
 * The photo ([w] × [h] upright, [shown] its copy for the screen), turned and fitted, with the paper's outline (the rest
 * dimmed), the four corner handles (48dp each, TalkBack can move them a step at a time) and, while one is dragged, a
 * loupe in the opposite top corner. A corner stays where it last was when a move would fold the outline or make it concave.
 */
@Composable
private fun PhotoArea(shown: Bitmap, w: Int, h: Int, turns: Int, now: () -> List<P>, set: (List<P>) -> Unit, t: ScanStrings, modifier: Modifier) {
    val cs = MaterialTheme.colorScheme
    val density = LocalDensity.current
    var area by remember { mutableStateOf(IntSize.Zero) }
    /** the corner being dragged (its index in the upright quad), or -1 */
    val dragging = remember { mutableIntStateOf(-1) }
    // what the gesture reads as it runs: the mapping for the current size and turn (set as the photo is laid out)
    val map = remember { PhotoMap() }
    // a finger down near a corner takes it, and the corner follows the finger exactly (no jump, no lag by the touch slop)
    val gestures = Modifier.pointerInput(shown) {
        awaitEachGesture {
            val down = awaitFirstDown(requireUnconsumed = false)
            val views = now().map(map.toView)
            val i = views.indices.minBy { hypot(views[it].x - down.position.x, views[it].y - down.position.y) }
            if (hypot(views[i].x - down.position.x, views[i].y - down.position.y) > REACH.toPx()) return@awaitEachGesture
            val grab = Offset(views[i].x - down.position.x, views[i].y - down.position.y)
            val move = { at: Offset -> ScanGeometry.moveCorner(now(), i, map.toPhoto(P(at.x + grab.x, at.y + grab.y)), w, h)?.let(set); Unit }
            val first = awaitTouchSlopOrCancellation(down.id) { c, _ -> c.consume() } ?: return@awaitEachGesture
            dragging.intValue = i
            try {
                move(first.position)
                drag(first.id) { c -> c.consume(); move(c.position) }
            } finally { dragging.intValue = -1 }
        }
    }
    Box(modifier.clipToBounds().onSizeChanged { area = it }.testTag("scan-photo").then(gestures)) {
        val img = remember(shown, turns) { ScanImages.turned(shown, turns).asImageBitmap() }
        val bw = shown.width.toFloat(); val bh = shown.height.toFloat()
        val kx = bw / w; val ky = bh / h
        val pad = with(density) { 28.dp.toPx() }
        val fit0 = ScanGeometry.fit(img.width.toFloat(), img.height.toFloat(), area.width - 2 * pad, area.height - 2 * pad)
        val fit = fit0.copy(dx = fit0.dx + pad, dy = fit0.dy + pad)
        val toView = { p: P -> fit.toView(ScanGeometry.turn(P(p.x * kx, p.y * ky), bw, bh, turns)) }
        val toPhoto = { v: P -> ScanGeometry.unturn(fit.toPicture(v), bw, bh, turns).let { P(it.x / kx, it.y / ky) } }
        map.toView = toView; map.toPhoto = toPhoto
        val shownQuad = now().map(toView)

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
                val r = if (dragging.intValue == i) 14.dp.toPx() else 11.dp.toPx()
                drawCircle(cs.surface, r, Offset(p.x, p.y))
                drawCircle(cs.primary, r, Offset(p.x, p.y), style = Stroke(3.dp.toPx()))
            }
            val d = dragging.intValue
            if (d in 0..3) {
                val c = Offset(shownQuad[d].x, shownQuad[d].y)
                val lr = 56.dp.toPx(); val margin = 12.dp.toPx()
                // the loupe sits in the top corner away from the finger
                val left = !(c.x < size.width / 2 && c.y < size.height / 2 + lr)
                val center = Offset(if (left) margin + lr else size.width - margin - lr, margin + lr)
                drawLoupe(img, dst, outline, c, center, lr, cs.primary, cs.surface)
            }
        }
        val half = with(density) { 24.dp.toPx() }
        val step = minOf(img.width, img.height) * fit.scale * 0.02f
        for (i in 0 until 4) {
            val v = shownQuad[i]
            val place = ScanGeometry.shownCorner(i, turns)
            val nudge = { dx: Float, dy: Float ->
                val at = map.toView(now()[i])
                ScanGeometry.moveCorner(now(), i, map.toPhoto(P(at.x + dx * step, at.y + dy * step)), w, h)?.let(set)
                true
            }
            Box(Modifier.offset { IntOffset((v.x - half).roundToInt(), (v.y - half).roundToInt()) }.size(48.dp)
                .testTag("scan-corner-$place")
                .semantics {
                    contentDescription = t.corners[place]
                    customActions = listOf(
                        CustomAccessibilityAction(t.moveLeft) { nudge(-1f, 0f) },
                        CustomAccessibilityAction(t.moveRight) { nudge(1f, 0f) },
                        CustomAccessibilityAction(t.moveUp) { nudge(0f, -1f) },
                        CustomAccessibilityAction(t.moveDown) { nudge(0f, 1f) },
                    )
                })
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
