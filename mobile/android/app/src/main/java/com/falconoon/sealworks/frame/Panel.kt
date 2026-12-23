package com.falconoon.sealworks.frame

import android.graphics.BitmapFactory
import android.util.Base64
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExposedDropdownMenuAnchorType
import androidx.compose.material3.ExposedDropdownMenuBox
import androidx.compose.material3.ExposedDropdownMenuDefaults
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedCard
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Slider
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.falconoon.sealworks.R
import kotlin.math.roundToInt

/**
 * The page's open sheet as Material controls (panel.js's nodes, web/native-frame/README.md). Every control acts on the
 * hidden web element it stands for (Frame.act), so the page's own logic, undo and validation run; labels are the
 * page's. A `head` node starts a section.
 */
@Composable
internal fun PanelNodes(frame: Frame, nodes: List<PanelNode>, sheetTitle: String, modifier: Modifier = Modifier) {
    val groups = remember(nodes) {
        val out = mutableListOf<Pair<PanelNode?, MutableList<PanelNode>>>()
        for (n in nodes) {
            if (n.t == "head" || out.isEmpty()) out.add((if (n.t == "head") n else null) to mutableListOf())
            if (n.t != "head") out.last().second.add(n)
        }
        out
    }
    Column(modifier, verticalArrangement = Arrangement.spacedBy(4.dp)) {
        for ((head, items) in groups) {
            // the sheet's title row already shows the panel's first heading (and its hint)
            if (head != null && !(head === groups.first().first && sameTitle(head.title, sheetTitle))) {
                Row(Modifier.fillMaxWidth().padding(top = 14.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(head.title ?: "", style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.primary, modifier = Modifier.weight(1f))
                    head.hint?.let { Text(it, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant) }
                }
            }
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) { for (n in items) NodeView(frame, n) }
        }
    }
}

/** "서명 · 도장" and "서명·도장": the page spaces its section heads differently from its sheet titles */
internal fun sameTitle(a: String?, b: String?) = a != null && b != null && a.filterNot { it.isWhitespace() } == b.filterNot { it.isWhitespace() }

/** [Frame.act] on a node's ref; a node without one does nothing */
private fun Frame.on(ref: String?, op: String, value: Any? = null) { if (ref != null) act(ref, op, value) }

@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun NodeView(frame: Frame, node: PanelNode) {
    val cs = MaterialTheme.colorScheme
    when (node.t) {
        "sel" -> Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Thumb(node.src, Modifier.size(48.dp).clip(RoundedCornerShape(8.dp)).background(cs.surfaceContainerHighest))
            Column(Modifier.weight(1f)) {
                if (node.ref != null) CommitField(frame, node.ref, node.value ?: "", "", textStyle = MaterialTheme.typography.titleMedium)
                else Text(node.value ?: "", style = MaterialTheme.typography.titleMedium)
                if (!node.meta.isNullOrEmpty()) Text(node.meta, style = MaterialTheme.typography.bodySmall, color = cs.onSurfaceVariant)
            }
        }
        "fields" -> Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            for (row in (node.items ?: emptyList()).chunked(2)) Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for (f in row) CommitField(frame, f.ref, f.value ?: "", "", label = f.label, suffix = f.unit, numeric = true, kb = f.kb, modifier = Modifier.weight(1f))
                if (row.size == 1) Spacer(Modifier.weight(1f))
            }
        }
        "slider" -> SliderRow(frame, node)
        "swatches" -> Column {
            if (!node.label.isNullOrEmpty()) Text(node.label, style = MaterialTheme.typography.labelLarge, color = cs.onSurfaceVariant)
            Row(Modifier.horizontalScroll(rememberScrollState()).padding(top = 4.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for (s in node.items ?: emptyList()) FilterChip(
                    selected = s.on == true, enabled = s.disabled != true, onClick = { frame.on(s.ref, "click") },
                    label = { Text(s.label ?: "") },
                    leadingIcon = cssColor(s.color)?.let { c -> { Box(Modifier.size(14.dp).clip(CircleShape).background(c).border(1.dp, cs.outlineVariant, CircleShape)) } },
                )
            }
        }
        // the row is the one control TalkBack reads, as a switch with its state (3b); the switch itself takes no tap
        "toggle" -> if (node.alt != null) Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.weight(1f)) { NodeView(frame, node.copy(alt = null)) }
            TextButton(onClick = { frame.on(node.alt, "click") }, modifier = Modifier.padding(start = 4.dp).semantics { node.meta?.let { contentDescription = it } }) { Text(node.altLabel ?: "") }
        } else Row(Modifier.fillMaxWidth().toggleable(value = node.on == true, enabled = node.disabled != true, role = Role.Switch) { frame.on(node.ref, "check", it) }.padding(vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(node.label?.takeIf { it.isNotEmpty() } ?: node.text ?: "", style = MaterialTheme.typography.bodyLarge)
                if (!node.hint.isNullOrEmpty()) Text(node.hint, style = MaterialTheme.typography.bodySmall, color = cs.onSurfaceVariant)
            }
            Switch(checked = node.on == true, enabled = node.disabled != true, onCheckedChange = null)
        }
        "group" -> Column {
            Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).clickable { frame.on(node.ref, "open", node.on != true) }.padding(vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically) {
                Icon(painterResource(if (node.on == true) R.drawable.ic_expand_less else R.drawable.ic_expand_more), null, tint = cs.onSurfaceVariant)
                Spacer(Modifier.width(8.dp))
                Text(node.title ?: "", style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f))
                if (!node.hint.isNullOrEmpty()) Text(node.hint, style = MaterialTheme.typography.bodySmall, color = cs.onSurfaceVariant)
            }
            if (node.on == true) Column(Modifier.padding(start = 8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) { for (n in node.items ?: emptyList()) NodeView(frame, n) }
        }
        "dir" -> Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(painterResource(R.drawable.ic_folder), null, tint = cs.onSurfaceVariant)
            Spacer(Modifier.width(8.dp))
            Text(node.text ?: "", maxLines = 1, overflow = TextOverflow.MiddleEllipsis, modifier = Modifier.weight(1f))
            TextButton(onClick = { frame.on(node.ref, "click") }) { Text(node.label ?: "") }
        }
        "button" -> ActionButton(frame, node, Modifier.fillMaxWidth())
        "buttons" -> {
            val items = node.items ?: emptyList()
            if (node.key == "inline" || (items.size in 2..3 && items.all { (it.label ?: "").length <= 8 })) {
                // a narrow window (the Flip's cover screen) takes two a row (Design 6)
                val narrow = LocalConfiguration.current.screenWidthDp < 360
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp), maxItemsInEachRow = if (narrow) 2 else Int.MAX_VALUE) {
                    for (b in items) ActionButton(frame, b, Modifier.weight(1f, fill = true), compact = items.size >= 3 || narrow)
                }
            } else Column(verticalArrangement = Arrangement.spacedBy(8.dp)) { for (b in items) ActionButton(frame, b, Modifier.fillMaxWidth()) }
        }
        "assets" -> Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            for (row in (node.items ?: emptyList()).chunked(2)) Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                for (a in row) AssetTile(frame, a, Modifier.weight(1f))
                if (row.size == 1) Spacer(Modifier.weight(1f))
            }
        }
        "pad" -> SignaturePad(frame, node)
        "pages" -> PageGrid(frame, node.items ?: emptyList())
        // keyboard shortcuts aren't for a phone
        "keys", "spacer" -> Unit
        "input" -> CommitField(frame, node.ref, node.value ?: "", node.text ?: "", label = node.label?.takeIf { it.isNotEmpty() }, suffix = node.unit,
            multi = node.multi == true, kb = node.kb, modifier = Modifier.fillMaxWidth())
        "row" -> {
            val items = node.items ?: emptyList()
            Column {
                Text(node.label ?: "", style = MaterialTheme.typography.labelLarge, color = cs.onSurfaceVariant)
                Spacer(Modifier.height(4.dp))
                if (items.size > 1 && items.all { it.t == "button" }) FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) { for (b in items) ActionButton(frame, b) }
                else Column(verticalArrangement = Arrangement.spacedBy(6.dp)) { for (n in items) NodeView(frame, n) }
            }
        }
        "seg" -> {
            val items = node.items ?: emptyList()
            SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth()) {
                items.forEachIndexed { i, b ->
                    SegmentedButton(selected = b.on == true, onClick = { frame.on(b.ref, "click") }, enabled = b.disabled != true,
                        shape = SegmentedButtonDefaults.itemShape(i, items.size)) { Text(b.label ?: "", maxLines = 1) }
                }
            }
        }
        "chips" -> FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            for (b in node.items ?: emptyList()) FilterChip(selected = b.on == true, enabled = b.disabled != true, onClick = { frame.on(b.ref, "click") }, label = { Text(b.label ?: "") })
        }
        "image" -> Box(Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(cs.surfaceContainerHighest).padding(8.dp), contentAlignment = Alignment.Center) {
            Thumb(node.src, Modifier.heightIn(max = 200.dp).widthIn(max = ((node.num ?: 300.0).coerceAtMost(440.0)).dp))
        }
        "pre" -> Text(node.text ?: "", fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.bodySmall,
            modifier = Modifier.fillMaxWidth().heightIn(max = 320.dp).verticalScroll(rememberScrollState()))
        "list" -> Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            for (li in node.items ?: emptyList()) Column {
                Text(li.title ?: "", fontWeight = FontWeight.Medium, color = if (li.hint != null) cs.onSurfaceVariant else cs.onSurface)
                li.text?.let { Text(it, style = MaterialTheme.typography.bodySmall, fontStyle = FontStyle.Italic, color = cs.onSurfaceVariant) }
            }
        }
        "links" -> FlowRow(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            for (l in node.items ?: emptyList()) TextButton(onClick = { frame.on(l.ref, "click") }) { Text(l.label ?: "") }
        }
        "link" -> TextButton(onClick = { frame.on(node.ref, "click") }) { Text(node.label ?: "") }
        "subhead" -> Text(node.text ?: "", style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(top = 6.dp))
        "radio" -> Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp))
            .selectable(selected = node.on == true, enabled = node.disabled != true, role = Role.RadioButton) { frame.on(node.ref, "check", true) }.padding(vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically) {
            RadioButton(selected = node.on == true, enabled = node.disabled != true, onClick = null)
            Column(Modifier.weight(1f)) {
                Text(node.label ?: node.text ?: "")
                if (!node.hint.isNullOrEmpty()) Text(node.hint, style = MaterialTheme.typography.bodySmall, color = cs.onSurfaceVariant)
            }
        }
        "table" -> Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            for (tr in node.items ?: emptyList()) Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                for (c in tr.items ?: emptyList()) when (c.t) {
                    "input" -> CommitField(frame, c.ref, c.value ?: "", c.text ?: "", modifier = Modifier.weight(1f), dense = true, kb = c.kb)
                    "button" -> TextButton(onClick = { frame.on(c.ref, "click") }, enabled = c.disabled != true) { Text(c.label ?: "") }
                    else -> Text(c.text ?: "", style = MaterialTheme.typography.labelMedium, color = cs.onSurfaceVariant, modifier = Modifier.widthIn(min = 20.dp))
                }
            }
        }
        "select" -> SelectField(frame, node)
        "work" -> WorkView(node)
        "text" -> {
            val color = when (node.hint) { "err" -> cs.error; null -> cs.onSurface; else -> cs.onSurfaceVariant }
            Column {
                Text(node.text ?: "", style = if (node.hint != null) MaterialTheme.typography.bodySmall else MaterialTheme.typography.bodyMedium, color = color)
                node.items?.let { links -> FlowRow { for (l in links) TextButton(onClick = { frame.on(l.ref, "click") }) { Text(l.label ?: "") } } }
            }
        }
        else -> Text(node.text ?: node.label ?: node.title ?: "", style = MaterialTheme.typography.bodySmall, color = cs.onSurfaceVariant)
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SelectField(frame: Frame, node: PanelNode) {
    var open by remember { mutableStateOf(false) }
    val opts = node.options ?: emptyList()
    val cur = opts.firstOrNull { it.value == node.value }?.label ?: node.value ?: ""
    ExposedDropdownMenuBox(expanded = open, onExpandedChange = { open = it }) {
        OutlinedTextField(value = cur, onValueChange = {}, readOnly = true, label = node.label?.takeIf { it.isNotEmpty() }?.let { { Text(it) } },
            trailingIcon = { ExposedDropdownMenuDefaults.TrailingIcon(open) },
            modifier = Modifier.fillMaxWidth().menuAnchor(ExposedDropdownMenuAnchorType.PrimaryNotEditable))
        ExposedDropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            for (o in opts) DropdownMenuItem(text = { Text(o.label ?: "") }, onClick = { open = false; frame.on(node.ref, "commit", o.value ?: "") })
        }
    }
}

/**
 * The keyboard for a field (3b): the page's inputmode or input type ([kb], panel.js), else decimal for the frame's own
 * number fields ([numeric]: X, Y, W…), else text.
 */
internal fun keyboardFor(kb: String?, numeric: Boolean): KeyboardType = when (kb) {
    "numeric", "number" -> KeyboardType.Number
    "decimal" -> KeyboardType.Decimal
    "email" -> KeyboardType.Email
    "url" -> KeyboardType.Uri
    "tel" -> KeyboardType.Phone
    "password" -> KeyboardType.Password
    else -> if (numeric) KeyboardType.Decimal else KeyboardType.Text
}

/** true inside a dialog sheet: its fields send each keystroke to the page's */
val LocalInDialog = compositionLocalOf { false }

/**
 * A text field that hands its value to the page (its `change`) when it loses focus; the IME's done key puts the
 * keyboard away. In a dialog sheet every keystroke reaches the page's field (it checks as you type, 저장's name); the
 * done key only puts the keyboard away there too (the page submits on Enter from some fields only).
 */
@Composable
private fun CommitField(
    frame: Frame, ref: String?, value: String, prompt: String,
    modifier: Modifier = Modifier, label: String? = null, suffix: String? = null,
    multi: Boolean = false, numeric: Boolean = false, dense: Boolean = false, kb: String? = null,
    textStyle: TextStyle = LocalTextStyle.current,
) {
    val focus = LocalFocusManager.current
    // the page redraws its sheet after any act (another control here, a swatch), which gives this field a new ref:
    // what was typed stays, and the commit goes to the latest ref. A value is sent once (done, then the focus it lets
    // go, would send it twice before the page's new value comes back)
    val latestRef by rememberUpdatedState(ref)
    val latestValue by rememberUpdatedState(value)
    var text by remember { mutableStateOf(value) }
    var focused by remember { mutableStateOf(false) }
    var sent by remember { mutableStateOf<String?>(null) }
    val inDialog = LocalInDialog.current
    val commit = { if (text != latestValue && text != sent) { sent = text; frame.on(latestRef, "commit", text) } }
    LaunchedEffect(value) { sent = null; if (!focused) text = value }
    OutlinedTextField(
        value = text,
        onValueChange = { text = it; if (inDialog) { sent = it; frame.on(latestRef, "input", it) } },
        modifier = modifier.onFocusChanged { f ->
            if (focused && !f.isFocused) commit()
            focused = f.isFocused
        },
        textStyle = if (numeric) textStyle.copy(textAlign = TextAlign.End) else textStyle,
        label = label?.let { { Text(it) } },
        placeholder = prompt.takeIf { it.isNotEmpty() }?.let { { Text(it) } },
        suffix = suffix?.takeIf { it.isNotEmpty() }?.let { { Text(it) } },
        singleLine = !multi, minLines = if (multi) 2 else 1, maxLines = if (multi) 5 else 1,
        // a password (the 봉인 key's backup and import) shows as dots, and the keyboard neither suggests nor learns it
        visualTransformation = if (kb == "password") PasswordVisualTransformation() else VisualTransformation.None,
        keyboardOptions = KeyboardOptions(keyboardType = keyboardFor(kb, numeric), autoCorrectEnabled = kb != "password",
            imeAction = if (multi) ImeAction.Default else ImeAction.Done),
        // done commits the value and puts the keyboard away
        keyboardActions = KeyboardActions(onDone = { commit(); focus.clearFocus() }),
        shape = RoundedCornerShape(if (dense) 8.dp else 12.dp),
    )
}

@Composable
private fun SliderRow(frame: Frame, node: PanelNode) {
    var v by remember(node.ref) { mutableFloatStateOf((node.num ?: 0.0).toFloat()) }
    var editing by remember { mutableStateOf(false) }
    LaunchedEffect(node.num) { if (!editing) v = (node.num ?: 0.0).toFloat() }
    val min = (node.min ?: 0.0).toFloat(); val max = (node.max ?: 100.0).toFloat(); val step = (node.step ?: 1.0).toFloat()
    Column {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(node.label ?: "", style = MaterialTheme.typography.labelLarge, color = MaterialTheme.colorScheme.onSurfaceVariant, modifier = Modifier.weight(1f))
            Text(node.value ?: "", style = MaterialTheme.typography.labelLarge)
        }
        Slider(
            value = v, valueRange = min..max.coerceAtLeast(min),
            steps = if (step > 0 && (max - min) / step <= 60) ((max - min) / step).roundToInt() - 1 else 0,
            onValueChange = { nv ->
                if (!editing) { editing = true; frame.on(node.ref, "begin") }
                v = nv; frame.on(node.ref, "input", nv.roundToInt())
            },
            onValueChangeFinished = { editing = false; frame.on(node.ref, "commit", v.roundToInt()) },
        )
    }
}

/** One of the page's buttons, with its label only (Design 7: the page's words) */
@Composable
private fun ActionButton(frame: Frame, b: PanelNode, modifier: Modifier = Modifier, compact: Boolean = false) {
    val content: @Composable androidx.compose.foundation.layout.RowScope.() -> Unit = {
        Text(b.label ?: "", maxLines = if (compact) 1 else 2, softWrap = !compact, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Center)
    }
    // three to a row on a phone: the default 24dp padding would wrap a two-word label
    val pad = if (compact) PaddingValues(horizontal = 8.dp, vertical = 8.dp) else ButtonDefaults.ContentPadding
    val enabled = b.disabled != true
    val click = { frame.on(b.ref, "click") }
    when {
        b.primary == true -> Button(onClick = click, enabled = enabled, modifier = modifier, contentPadding = pad, content = content)
        b.on == true -> FilledTonalButton(onClick = click, enabled = enabled, modifier = modifier, contentPadding = pad, content = content)
        b.danger == true -> OutlinedButton(onClick = click, enabled = enabled, modifier = modifier, contentPadding = pad,
            colors = ButtonDefaults.outlinedButtonColors(contentColor = MaterialTheme.colorScheme.error),
            border = BorderStroke(1.dp, MaterialTheme.colorScheme.error.copy(alpha = 0.5f)), content = content)
        else -> OutlinedButton(onClick = click, enabled = enabled, modifier = modifier, contentPadding = pad, content = content)
    }
}

/** A saved signature or stamp: a tap places it (ref); the page's remove button (alt) is the x, with the page's label */
@Composable
private fun AssetTile(frame: Frame, a: PanelNode, modifier: Modifier) {
    val cs = MaterialTheme.colorScheme
    OutlinedCard(onClick = { frame.on(a.ref, "click") }, modifier = modifier) {
        Box(Modifier.fillMaxWidth().height(72.dp).background(cs.surfaceContainerHighest).padding(8.dp), contentAlignment = Alignment.Center) {
            Thumb(a.src, Modifier.fillMaxSize())
        }
        Row(Modifier.padding(start = 10.dp, end = 2.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(a.label ?: "", style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            if (!a.meta.isNullOrEmpty()) Text(a.meta, style = MaterialTheme.typography.labelSmall, color = cs.onSurfaceVariant,
                modifier = Modifier.clip(RoundedCornerShape(50)).background(cs.secondaryContainer).padding(horizontal = 6.dp, vertical = 1.dp))
            if (a.alt != null && a.altLabel != null) IconButton(onClick = { frame.on(a.alt, "click") }, modifier = Modifier.size(36.dp)) {
                Icon(painterResource(R.drawable.ic_close), a.altLabel, Modifier.size(18.dp))
            } else Spacer(Modifier.height(36.dp))
        }
    }
}

private val bitmapCache = object : android.util.LruCache<String, ImageBitmap>(64) {}

/** a PNG or JPEG data: URL (panel.js's thumbnails) as a bitmap; SVG and anything else: null */
internal fun decodeDataUrl(src: String?): ImageBitmap? {
    if (src == null || !src.startsWith("data:image/") || src.startsWith("data:image/svg")) return null
    bitmapCache.get(src)?.let { return it }
    val comma = src.indexOf(',').takeIf { it > 0 } ?: return null
    return try {
        val bytes = Base64.decode(src.substring(comma + 1), Base64.DEFAULT)
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.asImageBitmap()?.also { bitmapCache.put(src, it) }
    } catch (_: Exception) { null }
}

@Composable
internal fun Thumb(src: String?, modifier: Modifier = Modifier) {
    val img = remember(src) { decodeDataUrl(src) }
    if (img != null) Image(img, null, modifier, contentScale = ContentScale.Fit)
    else Box(modifier.clip(RoundedCornerShape(6.dp)).background(MaterialTheme.colorScheme.surfaceVariant))
}

/** a computed CSS colour ("rgb(…)" / "rgba(…)") as a Color; transparent or unreadable: null */
internal fun cssColor(s: String?): Color? {
    if (s == null) return null
    val nums = Regex("[0-9.]+").findAll(s).mapNotNull { it.value.toFloatOrNull() }.toList()
    if (nums.size < 3) return null
    if (nums.size >= 4 && nums[3] == 0f) return null
    return Color(nums[0] / 255f, nums[1] / 255f, nums[2] / 255f, if (nums.size >= 4) nums[3] else 1f)
}
