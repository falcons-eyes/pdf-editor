package com.falconoon.sealworks.scan

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ImageBitmap
import java.io.File
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

/** What a flattened page was made from: when any of it changes, the page is flattened again. */
internal data class FlatKey(val quad: List<P>, val turns: Int, val look: ScanLook)

internal class ScanFlat(val file: File, val w: Int, val h: Int, val key: FlatKey)

/** One page: its photo (kept until the flow ends, so everything can still be changed) and what became of it so far. */
internal class ScanPage(val photo: File) {
    /** the outline the photo was shot by, in shares of the frame; null for the shutter with no paper in view, and for picked pictures */
    var live: List<P>? = null
    /** the upright photo's size; 0 until its corners were looked for */
    var w = 0
    var h = 0
    /** the corners in the upright photo's pixels (ScanGeometry); null until looked for */
    var quad by mutableStateOf<List<P>?>(null)
    /** the corners should be checked by the person, and weren't yet */
    var doubtful by mutableStateOf(false)
    /** quarter turns clockwise; the page comes out turned the same way */
    var turns by mutableIntStateOf(0)
    /** the page flattened last; its key says whether that still holds */
    var flat by mutableStateOf<ScanFlat?>(null)
    /** set as it was when a change couldn't be made (FlatKey of what it is set to now): left alone until something changes */
    var stuck by mutableStateOf<FlatKey?>(null)
    /** that change, for trying it again */
    var wanted: FlatKey? = null
    /** a small picture: of the photo at first, then of the flattened page */
    var thumb by mutableStateOf<ImageBitmap?>(null)

    fun key(look: ScanLook): FlatKey? = quad?.let { FlatKey(it, turns, look) }
}

internal enum class ScanStep { Camera, Check, Corners }

/** What the camera screen can show: [Opening] and [Up] the preview, the others a question with a way on. */
internal enum class CameraState { Opening, Up, Refused, Trouble, None }

/** [NotMade]: a page couldn't be flattened; it is still there, as it was */
internal enum class ScanMessage { Failed, TooBig, NotMade }

/** Photos on their way into the flow (one shot, or what was picked at once), and the page they take the place of ([of], 다시 찍기). */
internal class ScanComing(val of: ScanPage?, val picked: Boolean)

/** The next piece of background work. */
internal sealed interface ScanJob {
    val page: ScanPage
    class Find(override val page: ScanPage) : ScanJob
    class Flatten(override val page: ScanPage, val key: FlatKey) : ScanJob
}

/** What 이대로 쓰기 came to: the flow can finish, the work isn't done yet, or a page wants a look first (it is in view now). */
internal enum class ScanNext { Finish, Wait, Look }

/** What Back came to: handled, ask before the pages are thrown away, or leave (nothing taken). */
internal enum class ScanBack { Stay, Ask, Leave }

/** A page on its way from the preview to the button that holds the pages: its picture and its corners in shares of that picture. */
internal class ScanFlight(val picture: ImageBitmap, val quad: List<P>)

/**
 * The scan flow: its steps (the camera, the check, one page's corners), its pages and what is left to do for them. What
 * the screens draw is Compose state; changed on the main thread only. The files are ScanActivity's: a file no longer
 * needed is handed to [dropped].
 */
internal class ScanModel {
    var step by mutableStateOf(ScanStep.Camera)
        private set
    val pages = mutableStateListOf<ScanPage>()
    /** the page in view in the check */
    var at by mutableIntStateOf(0)
    /** the page the next photo takes the place of (다시 찍기) */
    var replacing by mutableStateOf<ScanPage?>(null)
        private set
    /** how every page looks */
    var look by mutableStateOf(ScanLook.COLOR)
    /** 이대로 쓰기 was tapped and waits for the work */
    var finishing by mutableStateOf(false)
        private set
    var message by mutableStateOf<ScanMessage?>(null)
    var askDiscard by mutableStateOf(false)
    var dropped: (File) -> Unit = {}
    /** the person chose the page in view: a doubtful one found later doesn't take its place */
    private var moved = false

    /* ---------------- the camera screen ---------------- */

    var camera by mutableStateOf(CameraState.Opening)
    /** the preview's size as its surface is made, and whether its frames stand upright (3:4); null until the camera is known */
    var preview by mutableStateOf<Sz?>(null)
    var tall by mutableStateOf(true)
    var hasTorch by mutableStateOf(false)
    var torch by mutableStateOf(false)
    /** the torch's button is on the screen (a cover screen has no room for it), so the line may speak of it */
    var torchShown = true
    var auto by mutableStateOf(true)
    var line by mutableStateOf(LiveLine.Search)
    var ring by mutableFloatStateOf(0f)
    var outline by mutableStateOf<List<P>?>(null)
    /** counts the shots: each blinks the preview */
    var blinks by mutableIntStateOf(0)
    val flights = mutableStateListOf<ScanFlight>()

    val current: ScanPage? get() = pages.getOrNull(at)

    /** the volume keys are the shutter's, also while the camera opens (elsewhere they are the volume) */
    val volumeKeys: Boolean get() = step == ScanStep.Camera && (camera == CameraState.Up || camera == CameraState.Opening)

    /* ---------------- pages ---------------- */

    private val coming = mutableStateListOf<ScanComing>()
    /** photos are still being taken, written or copied in */
    val waiting: Boolean get() = coming.isNotEmpty()
    /** pictures are being copied in from the picker: nothing is shot by itself meanwhile */
    val importing: Boolean get() = coming.any { it.picked }
    /** the page being taken again has its new photo on the way: one is enough */
    val retaken: Boolean get() = replacing != null && coming.any { it.of === replacing }

    /** photos were asked for: what they replace is settled now, whatever screen is up when they come */
    fun expect(picked: Boolean = false): ScanComing = ScanComing(replacing, picked).also { coming.add(it) }

    /** what [c] stood for is here ([got] may be empty), and [why] some of it isn't */
    fun arrived(c: ScanComing, got: List<ScanPage>, why: ScanMessage? = null) {
        if (!coming.remove(c)) return
        got.forEachIndexed { i, p -> add(p, if (i == 0) c.of else null) }
        if (why != null) { finishing = false; message = why }
    }

    /** a photo was taken or picked: the last page, or in the place of [old], the one taken again (the check then goes on) */
    fun add(p: ScanPage, old: ScanPage? = replacing) {
        val i = if (old == null) -1 else pages.indexOf(old)
        if (old === replacing) replacing = null
        if (i < 0) { pages.add(p); return }
        drop(old!!)
        pages[i] = p
        at = i; moved = true
        step = ScanStep.Check
    }

    fun delete(p: ScanPage) {
        val i = pages.indexOf(p)
        if (i < 0) return
        pages.removeAt(i)
        drop(p)
        if (replacing === p) replacing = null
        if (i < at || at >= pages.size) at = (at - 1).coerceAtLeast(0)
        if (step == ScanStep.Corners) step = ScanStep.Check
        if (pages.isEmpty()) { step = ScanStep.Camera; finishing = false }
    }

    private fun drop(p: ScanPage) { dropped(p.photo); p.flat?.let { dropped(it.file) } }

    /** [p] is flattened as it is now set */
    fun ready(p: ScanPage): Boolean = p.flat != null && p.flat?.key == p.key(look)

    /** [p] is being made, or will be */
    fun working(p: ScanPage): Boolean = !ready(p) && (p.quad == null || p.stuck != p.key(look))

    /* ---------------- the work behind the screens: one job at a time, the page in view first, then in order ---------------- */

    fun nextJob(): ScanJob? {
        val seen = if (step == ScanStep.Camera) null else current
        for (p in listOfNotNull(seen) + pages) {
            val key = p.key(look) ?: return ScanJob.Find(p)
            if (p.flat?.key != key && p.stuck != key) return ScanJob.Flatten(p, key)
        }
        return null
    }

    fun found(p: ScanPage, f: Found) {
        val i = pages.indexOf(p)
        if (i < 0) return
        val (quad, doubt) = ScanGeometry.corners(f, p.live)
        p.w = f.width; p.h = f.height
        p.quad = quad; p.doubtful = doubt
        if (!doubt) return
        // it is asked about now: 이대로 쓰기 no longer waits, and a check just opened shows it first
        if (finishing || (step == ScanStep.Check && !moved)) { finishing = false; at = i; moved = true }
    }

    fun flattened(p: ScanPage, flat: ScanFlat) {
        // deleted, or changed again, while it was being made
        if (p !in pages || flat.key != p.key(look)) { dropped(flat.file); return }
        p.flat?.let { dropped(it.file) }
        p.flat = flat
    }

    /**
     * [job] couldn't be done. A photo that can't be read goes, with [why]. A page that couldn't be flattened (a full
     * disk, no memory) stays as it was, and isn't tried again until something changes or [again].
     */
    fun failed(job: ScanJob, why: ScanMessage) {
        val p = job.page
        if (p !in pages) return
        when (job) {
            is ScanJob.Find -> { delete(p); message = why }
            is ScanJob.Flatten -> {
                if (job.key != p.key(look)) return // changed meanwhile: that is tried on its own
                p.wanted = job.key
                p.flat?.let { p.quad = it.key.quad; p.turns = it.key.turns }
                p.stuck = p.key(look)
                message = ScanMessage.NotMade
            }
        }
        finishing = false
    }

    /** what couldn't be made is tried once more, for every page it failed on */
    fun again() {
        message = null
        for (p in pages) if (p.stuck != null) { p.wanted?.let { p.quad = it.quad; p.turns = it.turns }; free(p) }
    }

    private fun free(p: ScanPage) { p.stuck = null; p.wanted = null }

    /* ---------------- the steps ---------------- */

    /** 완료: the check, on the first page whose corners are in doubt, or the first page */
    fun done() {
        if (pages.isEmpty()) return
        val doubt = pages.indexOfFirst { it.doubtful }
        replacing = null
        at = doubt.coerceAtLeast(0); moved = doubt >= 0
        step = ScanStep.Check
    }

    /** the person moved to page [i] */
    fun show(i: Int) { if (i in pages.indices) { at = i; moved = true } }

    fun more() { step = ScanStep.Camera; replacing = null; finishing = false }
    fun retake() { replacing = current ?: return; step = ScanStep.Camera; finishing = false }
    fun fixCorners() { if (current?.quad != null) { step = ScanStep.Corners; moved = true } }
    fun setCorners(q: List<P>) { current?.let { it.quad = q; it.doubtful = false; free(it) }; step = ScanStep.Check }
    fun turn() { current?.let { it.turns = (it.turns + 1) % 4; free(it) } }
    fun chooseLook(l: ScanLook) { look = l; pages.forEach(::free) }

    /**
     * 이대로 쓰기, and again when the work it waited for is done: the page in view is accepted as it is, a page still in
     * doubt is shown, and only then, with every page flattened, can the flow finish.
     */
    fun use(): ScanNext {
        if (!finishing) current?.doubtful = false
        finishing = false
        val doubt = pages.indexOfFirst { it.doubtful }
        if (doubt >= 0) { at = doubt; moved = true; return ScanNext.Look }
        // a page never made can't be left out: tried again. One that has its page is used as it is shown
        for (p in pages) if (p.flat == null) free(p)
        if (waiting || nextJob() != null) { finishing = true; return ScanNext.Wait }
        return ScanNext.Finish
    }

    fun back(): ScanBack {
        when {
            finishing -> finishing = false
            step == ScanStep.Corners -> step = ScanStep.Check
            step == ScanStep.Check -> more()
            replacing != null -> { replacing = null; step = ScanStep.Check }
            pages.isEmpty() -> return ScanBack.Leave
            else -> return ScanBack.Ask
        }
        return ScanBack.Stay
    }

    /* ---------------- process death ---------------- */

    /** the flow as saved state: the pages by their files' names, with everything set for them */
    fun save(): String {
        val list = JSONArray()
        for (p in pages) {
            val o = JSONObject().put("photo", p.photo.name).put("w", p.w).put("h", p.h).put("turns", p.turns).put("doubt", p.doubtful)
            p.live?.let { o.put("live", quadJson(it)) }
            p.quad?.let { o.put("quad", quadJson(it)) }
            // in another look than the one chosen (not made yet, or it couldn't be) it is still worth keeping
            p.flat?.takeIf { it.key == p.key(it.key.look) }?.let { o.put("flat", it.file.name).put("fw", it.w).put("fh", it.h).put("flook", it.key.look.code) }
            list.put(o)
        }
        return JSONObject().put("pages", list).put("at", at).put("step", step.name).put("replacing", pages.indexOf(replacing)).put("look", look.code).toString()
    }

    /** [saved] back into this (new) model: pages whose photo is still in the flow's folder; anything odd is left out */
    fun restore(saved: String, cacheDir: File, flow: String) {
        val o = try { JSONObject(saved) } catch (e: JSONException) { return }
        look = ScanLook.of(o.optInt("look", -1))
        val inFlow = { name: String -> if (name.isEmpty()) null else ScanFiles.inside(cacheDir, flow, File(ScanFiles.dir(cacheDir, flow), name).path)?.takeIf { it.isFile } }
        val list = o.optJSONArray("pages") ?: JSONArray()
        val back = (0 until list.length()).map { i ->
            val s = list.optJSONObject(i) ?: return@map null
            ScanPage(inFlow(s.optString("photo")) ?: return@map null).apply {
                live = quadOf(s.optJSONArray("live"))
                w = s.optInt("w"); h = s.optInt("h"); turns = s.optInt("turns"); doubtful = s.optBoolean("doubt")
                quad = quadOf(s.optJSONArray("quad"))?.takeIf { w > 0 && h > 0 }
                val f = inFlow(s.optString("flat")); val k = key(ScanLook.of(s.optInt("flook", look.code)))
                if (f != null && k != null) flat = ScanFlat(f, s.optInt("fw"), s.optInt("fh"), k)
            }
        }
        pages.addAll(back.filterNotNull())
        val saw = back.getOrNull(o.optInt("at"))
        at = pages.indexOf(saw).coerceAtLeast(0)
        replacing = back.getOrNull(o.optInt("replacing", -1))
        val was = ScanStep.entries.firstOrNull { it.name == o.optString("step") } ?: ScanStep.Camera
        step = if (pages.isEmpty()) ScanStep.Camera else if (was == ScanStep.Corners && saw?.quad == null) ScanStep.Check else was
        moved = true
    }

    private fun quadJson(q: List<P>) = JSONArray().apply { for (p in q) put(p.x.toDouble()).put(p.y.toDouble()) }
    private fun quadOf(a: JSONArray?): List<P>? =
        if (a == null || a.length() != 8) null
        else List(4) { P(a.optDouble(it * 2).toFloat(), a.optDouble(it * 2 + 1).toFloat()) }.takeIf { q -> q.all { it.x.isFinite() && it.y.isFinite() } }
}
