package com.falconoon.sealworks.scan

import org.json.JSONException
import org.json.JSONObject
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.hypot
import kotlin.math.min

/** A point in pixels (y down). */
internal data class P(val x: Float, val y: Float) {
    operator fun plus(o: P) = P(x + o.x, y + o.y)
    operator fun times(k: Float) = P(x * k, y * k)
}

/** What ScanNative.nativeFindPaper answered: the upright photo's size and the paper's corners (null: none found). */
internal data class Found(val width: Int, val height: Int, val quad: List<P>?)

/**
 * The scan screen's geometry, pure so the unit tests reach it. A quad is four corners in the upright photo's pixels,
 * clockwise from the top-left (as sw-ocr's find_paper answers and flatten takes). The screen shows the photo turned by
 * `turns` quarter turns clockwise and fitted into the view; dragging a corner maps back through both.
 */
internal object ScanGeometry {
    /** corners this far in from the photo's edges when no paper was found */
    const val INSET = 0.06f
    /** a quad must keep at least this share of the photo */
    const val MIN_AREA = 0.01f

    /**
     * The screen's copy of the photo ([sw] × [sh], turned upright by ExifInterface) has the shape of the photo Rust read
     * ([w] × [h], turned upright by the image crate): the same way up and the same aspect, within the rounding of
     * subsampling. Two readers of EXIF that disagree would put the corners on the wrong picture.
     */
    fun sameShape(w: Int, h: Int, sw: Int, sh: Int): Boolean {
        if (w <= 0 || h <= 0 || sw <= 0 || sh <= 0) return false
        val a = w.toDouble() / h
        return abs(a - sw.toDouble() / sh) / a <= 0.02
    }

    /** the four corners clockwise from the top-left (the corner nearest the origin), y down */
    fun order(pts: List<P>): List<P> {
        require(pts.size == 4) { "four corners" }
        val cx = pts.sumOf { it.x.toDouble() } / 4
        val cy = pts.sumOf { it.y.toDouble() } / 4
        val round = pts.sortedBy { atan2(it.y - cy, it.x - cx) }
        val first = round.indices.minBy { round[it].x + round[it].y }
        return List(4) { round[(first + it) % 4] }
    }

    /** strictly convex and clockwise on screen (y down): every turn is the same way, none straight */
    fun convex(q: List<P>): Boolean {
        if (q.size != 4) return false
        for (i in 0 until 4) {
            val a = q[i]; val b = q[(i + 1) % 4]; val c = q[(i + 2) % 4]
            val z = (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x)
            if (z <= 0f) return false
        }
        return true
    }

    fun area(q: List<P>): Float {
        var s = 0f
        for (i in 0 until 4) { val a = q[i]; val b = q[(i + 1) % 4]; s += a.x * b.y - b.x * a.y }
        return abs(s) / 2f
    }

    /** the corners [INSET] in from the edges of a [w] × [h] photo */
    fun inset(w: Int, h: Int, f: Float = INSET): List<P> {
        val dx = w * f; val dy = h * f
        return listOf(P(dx, dy), P(w - dx, dy), P(w - dx, h - dy), P(dx, h - dy))
    }

    /**
     * [q] with corner [i] moved to [to], kept on the [w] × [h] photo; null when that would leave the quad not convex
     * (or folded over, or smaller than [MIN_AREA] of the photo): the corner then stays where it last was.
     */
    fun moveCorner(q: List<P>, i: Int, to: P, w: Int, h: Int): List<P>? {
        val p = P(to.x.coerceIn(0f, w.toFloat()), to.y.coerceIn(0f, h.toFloat()))
        val out = q.toMutableList().also { it[i] = p }
        if (!convex(out) || area(out) < MIN_AREA * w * h) return null
        return out
    }

    /** a [w] × [h] picture's size after [turns] quarter turns */
    fun turnedSize(w: Float, h: Float, turns: Int): Pair<Float, Float> = if (turns % 2 == 0) w to h else h to w

    /** a point of a [w] × [h] picture where it lands once the picture turns [turns] quarter turns clockwise */
    fun turn(p: P, w: Float, h: Float, turns: Int): P = when (((turns % 4) + 4) % 4) {
        1 -> P(h - p.y, p.x)
        2 -> P(w - p.x, h - p.y)
        3 -> P(p.y, w - p.x)
        else -> p
    }

    /** [turn] undone: a point of the turned picture back on the [w] × [h] one */
    fun unturn(p: P, w: Float, h: Float, turns: Int): P = when (((turns % 4) + 4) % 4) {
        1 -> P(p.y, h - p.x)
        2 -> P(w - p.x, h - p.y)
        3 -> P(w - p.y, p.x)
        else -> p
    }

    /** where corner [i] (0 top-left, clockwise) of an upright quad shows once the picture turns [turns] times clockwise */
    fun shownCorner(i: Int, turns: Int): Int = ((i + turns) % 4 + 4) % 4

    /** a picture fitted (whole, centred) into a view: view = picture × scale + (dx, dy) */
    data class Fit(val scale: Float, val dx: Float, val dy: Float) {
        fun toView(p: P) = P(p.x * scale + dx, p.y * scale + dy)
        fun toPicture(v: P) = P((v.x - dx) / scale, (v.y - dy) / scale)
    }

    fun fit(pw: Float, ph: Float, vw: Float, vh: Float): Fit {
        if (pw <= 0f || ph <= 0f || vw <= 0f || vh <= 0f) return Fit(1f, 0f, 0f)
        val s = min(vw / pw, vh / ph)
        return Fit(s, (vw - pw * s) / 2f, (vh - ph * s) / 2f)
    }

    /** a corner as a share of the photo (0..1) and back: what survives a different-sized copy of the same photo */
    fun normalize(p: P, w: Int, h: Int) = P(p.x / w, p.y / h)
    fun denormalize(p: P, w: Int, h: Int) = P(p.x * w, p.y * h)

    /** the quad as flatten takes it: x0, y0, … x3, y3, ordered clockwise from the top-left */
    fun flat(q: List<P>): FloatArray = flatTurned(q, 0)

    /**
     * The quad as flatten takes it for a page turned [turns] quarter turns clockwise: still clockwise, but starting from
     * the corner that shows top-left once turned. flatten maps its first corner to the page's top-left, so the page
     * comes out turned with no second pass over its pixels.
     */
    fun flatTurned(q: List<P>, turns: Int): FloatArray {
        val o = order(q)
        val first = ((4 - turns % 4) % 4 + 4) % 4
        return List(4) { o[(first + it) % 4] }.flatMap { listOf(it.x, it.y) }.toFloatArray()
    }

    /** [q] named from the corner that keeps it nearest to [prev]: which corner comes first flips between looks at a page turned by half a right angle */
    fun align(prev: List<P>, q: List<P>): List<P> {
        var best = q; var least = Float.MAX_VALUE
        for (k in 0 until 4) {
            var d = 0f
            for (i in 0 until 4) { val a = prev[i]; val b = q[(i + k) % 4]; d += (a.x - b.x) * (a.x - b.x) + (a.y - b.y) * (a.y - b.y) }
            if (d < least) { least = d; best = if (k == 0) q else List(4) { q[(it + k) % 4] } }
        }
        return best
    }

    /** the most any corner is off between [a] and [b] (shares of a frame [aspect] wide for its height), as a share of the frame's long side */
    fun farthest(a: List<P>, b: List<P>, aspect: Float): Float {
        val kx = min(1f, aspect); val ky = min(1f, 1f / aspect)
        return (0 until 4).maxOf { hypot((a[it].x - b[it].x) * kx, (a[it].y - b[it].y) * ky) }
    }

    /** a share (0..1) of a [w] × [h] frame, shown at [fit], in the view, and back */
    fun shareToView(p: P, w: Float, h: Float, fit: Fit): P = fit.toView(P(p.x * w, p.y * h))
    fun viewToShare(v: P, w: Float, h: Float, fit: Fit): P = fit.toPicture(v).let { P(it.x / w, it.y / h) }

    /** the photo's own corners and the live outline agree within this share of the long side */
    private const val AGREE = 0.12f

    /**
     * A photo's corners and whether the person should check them: what the full photo gave ([found]); the [live] outline
     * it was shot by (shares of the frame) when that found nothing; the inset when there is neither. Found somewhere
     * else than the live outline, one of the two is wrong.
     */
    fun corners(found: Found, live: List<P>?): Pair<List<P>, Boolean> {
        val w = found.width; val h = found.height
        val q = found.quad ?: return (live?.map { P((it.x * w).coerceIn(0f, w.toFloat()), (it.y * h).coerceIn(0f, h.toFloat())) }?.takeIf { convex(it) } ?: inset(w, h)) to true
        val doubt = live != null && farthest(live, align(live, q.map { normalize(it, w, h) }), w / h.toFloat()) > AGREE
        return q to doubt
    }

    /** nativeFindPaper's JSON: `{"width":W,"height":H,"quad":[[x,y]×4]|null}`; null for anything else */
    fun parseFound(json: String): Found? {
        val o = try { JSONObject(json) } catch (e: JSONException) { return null }
        val w = o.optInt("width", 0); val h = o.optInt("height", 0)
        if (w <= 0 || h <= 0) return null
        val a = o.optJSONArray("quad")
        val q = if (a == null || a.length() != 4) null else (0 until 4).map { i ->
            val c = a.optJSONArray(i) ?: return Found(w, h, null)
            P(c.optDouble(0, Double.NaN).toFloat(), c.optDouble(1, Double.NaN).toFloat())
        }
        val ok = q != null && q.all { it.x.isFinite() && it.y.isFinite() }
        return Found(w, h, if (ok) order(q!!.map { P(it.x.coerceIn(0f, w.toFloat()), it.y.coerceIn(0f, h.toFloat())) }).takeIf { convex(it) } else null)
    }
}
