package com.falconoon.sealworks.scan

import android.hardware.camera2.CaptureResult
import kotlin.math.exp
import kotlin.math.max
import kotlin.math.min

/** The one line the camera screen says. */
internal enum class LiveLine { Search, Closer, Hold, Shot, Next, Dark, Manual, Missed }

/** What one look at a frame came to: the line, the shutter's ring (0..1), the paper's outline (shares of the frame), and whether to shoot now. */
internal class LiveView(val line: LiveLine, val ring: Float, val quad: List<P>?, val shoot: Boolean)

/**
 * The live scan's decisions (docs/superpowers/specs/2026-12-22-easy-flow-design.md, A1), pure: it is fed one look at a
 * preview frame after another, each with its time, and says what to show and when to shoot. Looks come as fast as the
 * phone manages (tens to hundreds of milliseconds apart), so everything counts time and looks, never looks alone.
 *
 * A page is shot once every corner kept within [STEADY] of the frame's long side over [WAIT] ms and [LOOKS] looks. After
 * a shot nothing is shot until that page went away, jumped (pulled off a stack) or ended up far from where it was: a hand
 * that slowly drifts keeps the same page, and one odd look changes nothing.
 */
internal class LiveTracker(auto: Boolean = true) {
    /** 자동; off, only the shutter shoots */
    var auto: Boolean = auto
        set(v) { field = v; run.clear(); fullAt = NEVER }

    private class Seen(val at: Long, val quad: List<P>)

    /** the looks at a page that held still, oldest first */
    private val run = ArrayList<Seen>()
    /** since when the run is long enough (and only focus or exposure is waited for) */
    private var fullAt = NEVER
    private var lastAt = NEVER
    /** the page now: its last corners and when they were seen; null once it is lost */
    private var page: List<P>? = null
    private var pageAt = NEVER
    private var misses = 0

    /** a shot may be taken: false from a shot until its page is gone or changed */
    private var armed = true
    private var taken = false
    /** the page that was shot; null when the shutter was pressed with none in view */
    private var shotQuad: List<P>? = null
    private var shotUntil = NEVER
    private var missedUntil = NEVER
    /** back from the check with a page shot before: the camera needs a moment to find the paper, so it isn't gone yet */
    private var returning = false
    /** the last corners before a jump, and how many looks in a row have been away from them */
    private var before: List<P>? = null
    private var changed = 0

    /** since when there was nothing to shoot */
    private var idleFrom = NEVER
    private var dark = false
    private var line = LiveLine.Search
    private var next = LiveLine.Search
    private var nextFrom = NEVER

    /**
     * One look: the frame's mean brightness [light], the paper's corners in [seen] (shares of the upright frame, whose
     * width over height is [aspect]) or null, whether focus and exposure are [settled], and whether there is a torch
     * that is off ([canLight]).
     */
    fun see(at: Long, light: Float, seen: List<P>?, aspect: Float, settled: Boolean, canLight: Boolean): LiveView {
        // the first look, or the first after a pause: nothing was watched meanwhile
        if (lastAt == NEVER || at - lastAt > HOLE) { run.clear(); fullAt = NEVER; idleFrom = at }
        if (returning && lastAt == NEVER) pageAt = at
        lastAt = at
        val far = { a: List<P>, b: List<P> -> ScanGeometry.farthest(a, b, aspect) }

        if (seen == null) {
            misses++
            if (misses >= 2 && at - pageAt >= if (returning) GONE else LOST) {
                page = null; before = null; changed = 0
                run.clear(); fullAt = NEVER
                if (shotQuad != null || returning) arm()
            }
        } else {
            val q = page?.let { ScanGeometry.align(it, seen) } ?: seen
            misses = 0; returning = false
            if (!armed) {
                val shot = shotQuad
                if (shot == null) shotQuad = q // the shutter was pressed before the paper was found: this is what it took
                else {
                    val b = before
                    if ((b != null && far(b, ScanGeometry.align(b, q)) > JUMP) || far(shot, ScanGeometry.align(shot, q)) > MOVED) {
                        if (++changed >= 2) arm()
                    } else changed = 0
                }
            }
            if (changed == 0) before = q
            page = q; pageAt = at
        }

        val q = page
        val cut = q != null && q.any { it.x < EDGE || it.y < EDGE || it.x > 1 - EDGE || it.y > 1 - EDGE }
        val small = q != null && ScanGeometry.area(q) < SMALL
        val good = q != null && !cut && !small
        if (!good || !armed || !auto) { run.clear(); fullAt = NEVER }
        else if (seen != null) {
            // the longest stretch of looks, up to this one, that agree with it
            val off = run.indexOfLast { far(it.quad, ScanGeometry.align(it.quad, q)) > STEADY }
            if (off >= 0) { run.subList(0, off + 1).clear(); fullAt = NEVER }
            run.add(Seen(at, q))
            while (run.size > LOOKS && at - run[1].at >= WAIT) run.removeAt(0)
        }
        val span = if (run.isEmpty()) 0L else run.last().at - run[0].at
        val full = span >= WAIT && run.size >= LOOKS
        if (full && fullAt == NEVER) fullAt = at
        val ring = min(1f, min(span / WAIT.toFloat(), run.size / LOOKS.toFloat())).let { if (run.size < 2) 0f else if (settled) it else min(it, 0.92f) }
        if (good || (!armed && q != null)) idleFrom = at

        if (full && settled && seen != null) {
            shot(at)
            return LiveView(line, 1f, q, true)
        }

        dark = light < if (dark) DARK + 0.04f else DARK
        val say = when {
            at < shotUntil -> LiveLine.Shot
            at < missedUntil -> LiveLine.Missed
            !armed && q != null -> LiveLine.Next
            good -> if (!auto || (fullAt != NEVER && at - fullAt >= BLUR)) LiveLine.Manual else LiveLine.Hold
            q == null && dark && canLight -> LiveLine.Dark
            small && !cut -> LiveLine.Closer
            at - idleFrom >= IDLE -> LiveLine.Manual
            taken -> LiveLine.Next
            else -> LiveLine.Search
        }
        // a line stays until another has held for a moment, so one odd look doesn't flicker it
        if (say != next) { next = say; nextFrom = at }
        if (say != line && (line == LiveLine.Shot || at - nextFrom >= HOLD_LINE)) line = say
        return LiveView(line, ring, q, false)
    }

    /** a photo is being taken now, by the shutter or by itself */
    fun shot(at: Long) {
        armed = false; taken = true
        shotQuad = page; before = page; changed = 0
        shotUntil = at + SAID; missedUntil = NEVER
        line = LiveLine.Shot; next = LiveLine.Shot; nextFrom = at
        run.clear(); fullAt = NEVER
        idleFrom = at
    }

    /** the camera is to take the page in view, whatever was shot before (다시 찍기) */
    fun reset() { arm(); taken = false; back() }

    /** the camera screen opened again: nothing seen before counts, but the page shot last is still not taken twice */
    fun back() {
        page = null; pageAt = NEVER; misses = 0; before = null; changed = 0; run.clear(); fullAt = NEVER
        lastAt = NEVER; shotUntil = NEVER; missedUntil = NEVER; dark = false
        line = LiveLine.Search; next = LiveLine.Search; nextFrom = NEVER
        returning = !armed
    }

    /** the photo didn't come: that is said for a moment, and the page in view may be shot again */
    fun failed(at: Long) {
        arm(); shotUntil = NEVER; missedUntil = at + TOLD
        line = LiveLine.Missed; next = LiveLine.Missed; nextFrom = at
    }

    private fun arm() { armed = true; returning = false; shotQuad = null; before = null; changed = 0; run.clear(); fullAt = NEVER }

    companion object {
        private const val NEVER = Long.MIN_VALUE / 4
        /** how far a corner may be from where it was, as a share of the frame's long side, and how long it must keep to that */
        const val STEADY = 0.02f
        const val WAIT = 900L
        const val LOOKS = 5
        /** the least of the frame a page must fill, and how near the frame's edge means cut off */
        const val SMALL = 0.2f
        const val EDGE = 0.012f
        /** how long the paper must be missing (two looks at least) to be gone */
        const val LOST = 250L
        /** the same as the camera opens again: it finds nothing until it is sharp */
        const val GONE = 1000L
        /** another page: its corners this far from the last look's, or this far from where the shot page was */
        const val JUMP = 0.08f
        const val MOVED = 0.2f
        /** the mean brightness of a frame too dark to find paper in */
        const val DARK = 0.12f
        /** no page for this long: the shutter is offered */
        const val IDLE = 8000L
        /** a page held still this long without focus or exposure settling: the same */
        const val BLUR = 3000L
        /** looks further apart than this were interrupted */
        const val HOLE = 2000L
        /** how long 찍었어요 stays, and how long another line must hold before it is shown */
        const val SAID = 1200L
        /** how long a photo that didn't come is spoken of */
        const val TOLD = 2500L
        const val HOLD_LINE = 250L
    }
}

/**
 * The outline between looks: its corners glide to where the last look saw them, it fades in with a page and out where
 * the page was. Stepped once a frame while [step] says there is more to draw.
 */
internal class QuadSmoother {
    private val shown = FloatArray(8)
    private var target: List<P>? = null
    /** the page is there (or fading): [shown] holds its corners */
    private var has = false
    var alpha = 0f
        private set
    val quad: List<P>? get() = if (has) List(4) { P(shown[it * 2], shown[it * 2 + 1]) } else null

    fun aim(q: List<P>?) {
        val now = quad
        if (q == null || now == null) { target = q; if (q != null) put(q); return }
        val to = ScanGeometry.align(now, q)
        target = to
        // another page elsewhere: not swept across the screen
        if (ScanGeometry.farthest(now, to, 1f) > FAR) put(to)
    }

    /** [ms] later; [animate] false (animations removed in the system's settings) lands at once. True while anything moves. */
    fun step(ms: Float, animate: Boolean): Boolean {
        val t = target
        val fade = if (animate) ms / FADE else 1f
        alpha = if (t != null) min(1f, alpha + fade) else max(0f, alpha - fade)
        if (t == null) { if (alpha == 0f) has = false; return has }
        val k = if (animate) 1f - exp(-ms / GLIDE) else 1f
        var most = 0f
        for (i in 0 until 8) {
            val to = if (i % 2 == 0) t[i / 2].x else t[i / 2].y
            val d = to - shown[i]
            most = max(most, kotlin.math.abs(d))
            shown[i] = if (kotlin.math.abs(d) < REST) to else shown[i] + d * k
        }
        return alpha < 1f || most >= REST
    }

    private fun put(q: List<P>) { for (i in 0 until 4) { shown[i * 2] = q[i].x; shown[i * 2 + 1] = q[i].y }; has = true }

    private companion object {
        const val GLIDE = 70f
        const val FADE = 160f
        const val FAR = 0.3f
        const val REST = 0.0005f
    }
}

/** A size in pixels (android.util.Size, but there for the unit tests too). */
internal data class Sz(val w: Int, val h: Int) {
    val area: Long get() = w.toLong() * h
    val shape: Float get() = w / h.toFloat()
}

/** The camera's three outputs: the preview, the frames looked at and the photo, all of one shape so an outline fits all three. */
internal data class CameraSizes(val preview: Sz, val looks: Sz, val jpeg: Sz) {
    companion object {
        private const val PHOTO_MOST = 12_600_000L

        /** 4:3 where the camera has it (its whole sensor), else the shape of its largest photo; null when it lacks one of the three. [less]: a smaller preview and looks, for a camera that refused the first choice */
        fun pick(preview: List<Sz>, looks: List<Sz>, jpeg: List<Sz>, less: Boolean = false): CameraSizes? {
            val shapes = listOf(4f / 3f) + jpeg.sortedByDescending { it.area }.map { it.shape }.distinct()
            for (s in shapes) {
                val like = { z: Sz -> kotlin.math.abs(z.shape - s) / s < 0.012f }
                val p = most(preview.filter(like), if (less) 1280L * 960 else 1440L * 1080) ?: continue
                val l = most(looks.filter(like), if (less) 640L * 480 else 1280L * 960) ?: continue
                val j = most(jpeg.filter(like), PHOTO_MOST) ?: continue
                return CameraSizes(p, l, j)
            }
            return null
        }

        /** the largest of at most [area] pixels, or the smallest there is */
        private fun most(from: List<Sz>, area: Long): Sz? = from.filter { it.area <= area }.maxByOrNull { it.area } ?: from.minByOrNull { it.area }

        /** quarter turns clockwise that make a back camera's frame upright: its sensor is mounted at [sensor] degrees, the display is turned [display] degrees */
        fun turns(sensor: Int, display: Int): Int = ((sensor - display + 360) % 360) / 90
    }
}

/** A lens that focuses only when it is told to (CONTROL_AF_MODE_AUTO alone). */
internal object CameraFocus {
    /** it has done what it was told: sharp, or not able to be */
    fun done(af: Int?): Boolean = af == CaptureResult.CONTROL_AF_STATE_FOCUSED_LOCKED || af == CaptureResult.CONTROL_AF_STATE_NOT_FOCUSED_LOCKED
}

/** How the camera screen is laid out in a window (dp, the system bars taken off): the arrangement that shows more of the preview. */
internal data class ScanLayout(
    /** the controls under the preview; else beside it */
    val column: Boolean,
    /** a cover screen: only the preview, the shutter, 완료 and closing */
    val small: Boolean,
) {
    companion object {
        /** what the controls take under and over the preview, and beside it */
        private const val UNDER = 270f
        private const val BESIDE = 176f
        private const val BESIDE_SMALL = 96f

        /** [tall]: the frame is upright 3:4, else 4:3 */
        fun of(w: Float, h: Float, tall: Boolean): ScanLayout {
            val small = min(w, h) < 320f
            val fw = if (tall) 3f else 4f; val fh = if (tall) 4f else 3f
            val under = ScanGeometry.fit(fw, fh, w, max(1f, h - UNDER)).scale
            val beside = ScanGeometry.fit(fw, fh, max(1f, w - if (small) BESIDE_SMALL else BESIDE), h).scale
            return ScanLayout(under >= beside, small)
        }
    }
}

/** Asking for the camera. */
internal object CameraAsk {
    /**
     * The person tapped 카메라 허용하기 and the answer was no after [ms]: true when the system no longer asks (it answers
     * at once, with no dialog), so only the app's settings can allow it. A refusal just given is left alone.
     */
    fun toSettings(rationaleBefore: Boolean, rationaleAfter: Boolean, ms: Long): Boolean = !rationaleBefore && !rationaleAfter && ms < 500
}
