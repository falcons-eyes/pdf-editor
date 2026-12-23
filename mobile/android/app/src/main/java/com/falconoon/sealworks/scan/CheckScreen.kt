package com.falconoon.sealworks.scan

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.falconoon.sealworks.R
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private enum class FixSheet { Fix, Look }

/**
 * 이대로 쓸까요? (A2): the page as it will come out, large, and one button that uses them all. 고치기 opens everything
 * that can be changed in a sheet. A page whose corners are in doubt asks for those instead.
 */
@Composable
internal fun CheckScreen(m: ScanModel, t: ScanStrings, a: ScanActions) {
    val page = m.current ?: return
    var sheet by remember { mutableStateOf<FixSheet?>(null) }
    var deleting by remember { mutableStateOf<ScanPage?>(null) }
    val idle = !m.finishing
    StepLayout(
        top = {
            Row(Modifier.fillMaxWidth().padding(4.dp), verticalAlignment = Alignment.CenterVertically) {
                IconButton(onClick = { a.back() }, Modifier.size(48.dp).testTag("scan-back")) { Icon(painterResource(R.drawable.ic_back), t.back) }
                Spacer(Modifier.weight(1f))
                TextButton(onClick = { a.more() }, enabled = idle, modifier = Modifier.heightIn(min = 48.dp).testTag("scan-more")) { Text(t.more, fontSize = 15.sp) }
            }
        },
        title = { StepTitle(if (page.doubtful) t.doubtful else t.checkQ) },
        picture = { PagesPager(m, t, a, idle) },
        buttons = {
            val busy = if (m.finishing) t.working else null
            if (page.doubtful) {
                WideButton(t.fixCorners, "scan-fix-corners") { a.fixCorners() }
                QuietButton(t.use, "scan-use") { a.use() }
            } else {
                WideButton(t.use, "scan-use", busy) { a.use() }
                QuietButton(t.fix, "scan-fix", enabled = idle) { sheet = FixSheet.Fix }
            }
        },
    )
    sheet?.let { which ->
        Sheet(onGone = { sheet = null }) { close ->
            when (which) {
                FixSheet.Fix -> {
                    SheetRow(R.drawable.ic_scan_corners, t.fixCorners, "scan-fix-corners", enabled = page.quad != null) { close { a.fixCorners() } }
                    SheetRow(R.drawable.ic_scan_look, t.changeLook, "scan-change-look", now = t.look(m.look)) { sheet = FixSheet.Look }
                    SheetRow(R.drawable.ic_pg_rot, t.rotate, "scan-turn") { close { a.turn() } }
                    SheetRow(R.drawable.ic_scan_retake, t.retake, "scan-retake") { close { a.retake() } }
                    SheetRow(R.drawable.ic_pg_del, t.delete, "scan-delete", danger = true) { close { deleting = page } }
                }
                FixSheet.Look -> {
                    Text(t.changeLook, Modifier.padding(horizontal = 24.dp).semantics { heading() }, fontSize = 20.sp, lineHeight = 28.sp, fontWeight = FontWeight.Bold)
                    Text(t.lookBody, Modifier.padding(start = 24.dp, end = 24.dp, top = 2.dp, bottom = 8.dp), color = MaterialTheme.colorScheme.onSurfaceVariant, fontSize = 15.sp, lineHeight = 21.sp)
                    Column(Modifier.selectableGroup()) {
                        for (l in ScanLook.entries) LookRow(t.look(l), "scan-look-${l.name.lowercase()}", m.look == l) { close { a.look(l) } }
                    }
                }
            }
        }
    }
    deleting?.let { p ->
        Question(t.deleteQ, t.deleteBody, t.delete, "scan-delete-yes", t.close, "scan-delete-no", danger = true,
            onYes = { deleting = null; a.delete(p) }, onNo = { deleting = null })
    }
}

/** The pages, swiped between; which one, under them ("2 / 3"). */
@Composable
private fun PagesPager(m: ScanModel, t: ScanStrings, a: ScanActions, idle: Boolean) {
    val n = m.pages.size
    val pager = rememberPagerState(m.at) { m.pages.size }
    val at by rememberUpdatedState(m.at)
    // the model leads (a page in doubt comes forward, one is deleted), and a swipe tells it
    LaunchedEffect(m.at, n) { if (m.at < n && pager.currentPage != m.at) pager.animateScrollToPage(m.at) }
    LaunchedEffect(pager) { snapshotFlow { pager.settledPage }.drop(1).collect { if (it != at) a.show(it) } }
    Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
        HorizontalPager(pager, Modifier.weight(1f).fillMaxWidth().testTag("scan-pages"), userScrollEnabled = idle, key = { m.pages.getOrNull(it)?.photo?.path ?: it }) { i ->
            m.pages.getOrNull(i)?.let { PagePicture(m, it, t.page(i + 1, n)) }
        }
        if (n > 1) Text("${m.at + 1} / $n", Modifier.padding(vertical = 8.dp).clearAndSetSemantics { contentDescription = t.page(m.at + 1, n) }.testTag("scan-count"),
            color = MaterialTheme.colorScheme.onSurfaceVariant, fontSize = 15.sp, lineHeight = 20.sp)
    }
}

/** One page as it comes out; while it is being made (again), the picture before it with a small spinner. */
@Composable
private fun PagePicture(m: ScanModel, p: ScanPage, name: String) {
    val cs = MaterialTheme.colorScheme
    var picture by remember(p) { mutableStateOf<ImageBitmap?>(null) }
    val flat = p.flat
    LaunchedEffect(flat) {
        if (flat != null) withContext(Dispatchers.IO) { try { ScanImages.shown(flat.file, ScanNative.MAX_SIDE)?.asImageBitmap() } catch (e: Throwable) { null } }?.let { picture = it }
    }
    val img = picture ?: p.thumb
    Box(Modifier.fillMaxSize().padding(horizontal = 24.dp, vertical = 8.dp).semantics { contentDescription = name }, contentAlignment = Alignment.Center) {
        if (img != null) Image(img, null, Modifier.aspectRatio(img.width / img.height.toFloat()).clip(RoundedCornerShape(8.dp)).background(Color.White)
            .border(1.dp, cs.outlineVariant, RoundedCornerShape(8.dp)), contentScale = ContentScale.Fit)
        if (m.working(p)) Surface(shape = RoundedCornerShape(50), color = cs.surfaceContainerHigh, shadowElevation = 3.dp, modifier = Modifier.testTag("scan-working")) {
            CircularProgressIndicator(Modifier.padding(12.dp).size(24.dp), strokeWidth = 3.dp)
        }
    }
}

/* ---------------- the sheet ---------------- */

/** A bottom sheet; [content] gets what closes it and then does something (the sheet slides away first). */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalComposeUiApi::class)
@Composable
private fun Sheet(onGone: () -> Unit, content: @Composable (close: (() -> Unit) -> Unit) -> Unit) {
    val state = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val scope = rememberCoroutineScope()
    var closing by remember { mutableStateOf(false) }
    ModalBottomSheet(onDismissRequest = onGone, sheetState = state) {
        Column(Modifier.fillMaxWidth().semantics { testTagsAsResourceId = true }.verticalScroll(rememberScrollState()).padding(bottom = 16.dp)) {
            content { then ->
                if (!closing) { // a second tap while it slides away does nothing
                    closing = true
                    scope.launch { try { state.hide() } finally { onGone(); then() } }
                }
            }
        }
    }
}

@Composable
private fun SheetRow(icon: Int, text: String, tag: String, now: String? = null, enabled: Boolean = true, danger: Boolean = false, onClick: () -> Unit) {
    val cs = MaterialTheme.colorScheme
    val ink = (if (danger) cs.error else cs.onSurface).copy(alpha = if (enabled) 1f else 0.38f)
    Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable(enabled = enabled, role = Role.Button, onClick = onClick).testTag(tag).padding(horizontal = 24.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically) {
        Icon(painterResource(icon), null, tint = ink)
        Spacer(Modifier.width(18.dp))
        Text(text, Modifier.weight(1f), color = ink, fontSize = 17.sp, lineHeight = 24.sp)
        if (now != null) Text(now, Modifier.padding(start = 12.dp), color = cs.onSurfaceVariant, fontSize = 15.sp, lineHeight = 21.sp, textAlign = TextAlign.End)
    }
}

@Composable
private fun LookRow(text: String, tag: String, now: Boolean, onClick: () -> Unit) {
    val cs = MaterialTheme.colorScheme
    Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).selectable(now, role = Role.RadioButton, onClick = onClick).testTag(tag).padding(horizontal = 24.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically) {
        Text(text, Modifier.weight(1f), color = if (now) cs.primary else cs.onSurface, fontSize = 17.sp, lineHeight = 24.sp, fontWeight = if (now) FontWeight.Bold else FontWeight.Normal)
        if (now) Icon(painterResource(R.drawable.ic_check), null, tint = cs.primary)
    }
}
