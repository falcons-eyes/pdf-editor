package dev.spike.sealworks.androidshell

import android.graphics.BitmapFactory
import android.util.Base64
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.DriveFileMove
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt

/** Set inside a mirrored dialog: text fields hand every keystroke to the page, as in its own form (macOS: dialogSubmit). */
val LocalDialogSubmit = compositionLocalOf<(() -> Unit)?> { null }

/** The page's side panel as Material sections: a `head` node starts a section (Panel.swift's InspectorView). */
@Composable
fun PanelNodes(shell: Shell, nodes: List<PanelNode>, modifier: Modifier = Modifier, sheetTitle: String? = null) {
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
            // the sheet already shows the panel's first heading as its own title
            if (head != null && !(head === groups.first().first && sameTitle(head.title, sheetTitle))) {
                Row(Modifier.fillMaxWidth().padding(top = 14.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text(head.title ?: "", style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.primary, modifier = Modifier.weight(1f))
                    head.hint?.let { Text(it, style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant) }
                }
            }
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) { for (n in items) NodeView(shell, n) }
        }
    }
}

/** "서명 · 도장" and "서명·도장": the page spaces its section heads differently from its sheet titles */
fun sameTitle(a: String?, b: String?) = a != null && b != null && a.filterNot { it.isWhitespace() } == b.filterNot { it.isWhitespace() }

@OptIn(ExperimentalMaterial3Api::class, androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
@Composable
fun NodeView(shell: Shell, node: PanelNode) {
    val cs = MaterialTheme.colorScheme
    when (node.t) {
        "sel" -> Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Thumb(node.src, Modifier.size(48.dp).clip(RoundedCornerShape(8.dp)).background(cs.surfaceContainerHighest))
            Column(Modifier.weight(1f)) {
                if (node.ref != null) CommitField(shell, node.ref, node.value ?: "", "", textStyle = MaterialTheme.typography.titleMedium)
                else Text(node.value ?: "", style = MaterialTheme.typography.titleMedium)
                if (!node.meta.isNullOrEmpty()) Text(node.meta, style = MaterialTheme.typography.bodySmall, color = cs.onSurfaceVariant)
            }
        }
        "fields" -> {
            val items = node.items ?: emptyList()
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                for (row in items.chunked(2)) Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    for (f in row) CommitField(shell, f.ref, f.value ?: "", "", label = f.label, suffix = f.unit, numeric = true, modifier = Modifier.weight(1f))
                    if (row.size == 1) Spacer(Modifier.weight(1f))
                }
            }
        }
        "slider" -> SliderRow(shell, node)
        "swatches" -> Column {
            if (!node.label.isNullOrEmpty()) Text(node.label, style = MaterialTheme.typography.labelLarge, color = cs.onSurfaceVariant)
            Row(Modifier.horizontalScroll(rememberScrollState()).padding(top = 4.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                for (s in node.items ?: emptyList()) FilterChip(
                    selected = s.on == true, enabled = s.disabled != true, onClick = { shell.act(s.ref, "click") },
                    label = { Text(s.label ?: "") },
                    leadingIcon = cssColor(s.color)?.let { c -> { Box(Modifier.size(14.dp).clip(CircleShape).background(c).border(1.dp, cs.outlineVariant, CircleShape)) } },
                )
            }
        }
        "toggle" -> Row(Modifier.fillMaxWidth().clickable(enabled = node.disabled != true) { shell.act(node.ref, "check", !(node.on == true)) }.padding(vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(node.label?.takeIf { it.isNotEmpty() } ?: node.text ?: "", style = MaterialTheme.typography.bodyLarge)
                if (!node.hint.isNullOrEmpty()) Text(node.hint, style = MaterialTheme.typography.bodySmall, color = cs.onSurfaceVariant)
            }
            Switch(checked = node.on == true, enabled = node.disabled != true, onCheckedChange = { shell.act(node.ref, "check", it) })
        }
        "group" -> Column {
            Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).clickable { shell.act(node.ref, "open", !(node.on == true)) }.padding(vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically) {
                Icon(if (node.on == true) Icons.Outlined.ExpandLess else Icons.Outlined.ExpandMore, null, tint = cs.onSurfaceVariant)
                Spacer(Modifier.width(8.dp))
                Text(node.title ?: "", style = MaterialTheme.typography.bodyLarge, modifier = Modifier.weight(1f))
                if (!node.hint.isNullOrEmpty()) Text(node.hint, style = MaterialTheme.typography.bodySmall, color = cs.onSurfaceVariant)
            }
            if (node.on == true) Column(Modifier.padding(start = 8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) { for (n in node.items ?: emptyList()) NodeView(shell, n) }
        }
        "dir" -> Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Outlined.Folder, null, tint = cs.onSurfaceVariant)
            Spacer(Modifier.width(8.dp))
            Text(node.text ?: "", maxLines = 1, overflow = TextOverflow.MiddleEllipsis, modifier = Modifier.weight(1f))
            TextButton(onClick = { shell.act(node.ref, "click") }) { Text(node.label ?: "") }
        }
        "button" -> ActionButton(shell, node, Modifier.fillMaxWidth())
        "buttons" -> {
            val items = node.items ?: emptyList()
            if (node.key == "inline" || (items.size in 2..3 && items.all { (it.label ?: "").length <= 8 })) {
                // a narrow window (the cover screen) takes two a row: three labels don't fit in 260dp
                val narrow = androidx.compose.ui.platform.LocalConfiguration.current.screenWidthDp < 360
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp), maxItemsInEachRow = if (narrow) 2 else Int.MAX_VALUE) {
                    for (b in items) ActionButton(shell, b, Modifier.weight(1f, fill = true), compact = items.size >= 3 || narrow)
                }
            } else Column(verticalArrangement = Arrangement.spacedBy(8.dp)) { for (b in items) ActionButton(shell, b, Modifier.fillMaxWidth()) }
        }
        "assets" -> {
            val items = node.items ?: emptyList()
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                for (row in items.chunked(2)) Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    for (a in row) AssetTile(shell, a, Modifier.weight(1f))
                    if (row.size == 1) Spacer(Modifier.weight(1f))
                }
            }
        }
        "keys" -> Unit // keyboard shortcuts: not on a phone
        "input" -> CommitField(shell, node.ref, node.value ?: "", node.text ?: "", label = node.label?.takeIf { it.isNotEmpty() }, suffix = node.unit, multi = node.multi == true, modifier = Modifier.fillMaxWidth())
        "row" -> {
            val items = node.items ?: emptyList()
            Column {
                Text(node.label ?: "", style = MaterialTheme.typography.labelLarge, color = cs.onSurfaceVariant)
                Spacer(Modifier.height(4.dp))
                if (items.size > 1 && items.all { it.t == "button" }) FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) { for (b in items) ActionButton(shell, b) }
                else Column(verticalArrangement = Arrangement.spacedBy(6.dp)) { for (n in items) NodeView(shell, n) }
            }
        }
        "pad" -> SignaturePad(shell, node)
        "pages" -> PageGrid(shell, node.items ?: emptyList())
        "seg" -> {
            val items = node.items ?: emptyList()
            SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth()) {
                items.forEachIndexed { i, b ->
                    SegmentedButton(selected = b.on == true, onClick = { shell.act(b.ref, "click") }, enabled = b.disabled != true,
                        shape = SegmentedButtonDefaults.itemShape(i, items.size)) { Text(b.label ?: "", maxLines = 1) }
                }
            }
        }
        "chips" -> FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            for (b in node.items ?: emptyList()) FilterChip(selected = b.on == true, enabled = b.disabled != true, onClick = { shell.act(b.ref, "click") }, label = { Text(b.label ?: "") })
        }
        "image" -> Box(Modifier.fillMaxWidth().clip(RoundedCornerShape(12.dp)).background(cs.surfaceContainerHighest).padding(8.dp), contentAlignment = Alignment.Center) {
            Thumb(node.src, Modifier.heightIn(max = 200.dp).widthIn(max = ((node.num ?: 300.0).coerceAtMost(440.0)).dp))
        }
        "pre" -> Text(node.text ?: "", fontFamily = FontFamily.Monospace, style = MaterialTheme.typography.bodySmall,
            modifier = Modifier.fillMaxWidth().heightIn(max = 320.dp).verticalScroll(rememberScrollState()))
        "list" -> Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            for (li in node.items ?: emptyList()) Column(Modifier.then(if (li.hint != null) Modifier.background(Color.Transparent) else Modifier)) {
                Text(li.title ?: "", fontWeight = FontWeight.Medium, color = if (li.hint != null) cs.onSurfaceVariant else cs.onSurface)
                li.text?.let { Text(it, style = MaterialTheme.typography.bodySmall, fontStyle = FontStyle.Italic, color = cs.onSurfaceVariant) }
            }
        }
        "links" -> FlowRow(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            for (l in node.items ?: emptyList()) TextButton(onClick = { shell.act(l.ref, "click") }) { Text(l.label ?: "") }
        }
        "link" -> TextButton(onClick = { shell.act(node.ref, "click") }) { Text(node.label ?: "") }
        "subhead" -> Text(node.text ?: "", style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(top = 6.dp))
        "radio" -> Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).clickable(enabled = node.disabled != true) { shell.act(node.ref, "check", true) }.padding(vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically) {
            RadioButton(selected = node.on == true, enabled = node.disabled != true, onClick = { shell.act(node.ref, "check", true) })
            Column(Modifier.weight(1f)) {
                Text(node.label ?: node.text ?: "")
                if (!node.hint.isNullOrEmpty()) Text(node.hint, style = MaterialTheme.typography.bodySmall, color = cs.onSurfaceVariant)
            }
        }
        "spacer" -> Unit
        "table" -> Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            for (tr in node.items ?: emptyList()) Row(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalAlignment = Alignment.CenterVertically) {
                for (c in tr.items ?: emptyList()) when (c.t) {
                    "input" -> CommitField(shell, c.ref, c.value ?: "", c.text ?: "", modifier = Modifier.weight(1f), dense = true)
                    "button" -> IconButton(onClick = { shell.act(c.ref, "click") }, enabled = c.disabled != true) {
                        Icon(if ((c.label ?: "").let { it.contains("추가") || it.contains("Add") }) Icons.Outlined.AddCircleOutline else Icons.Outlined.RemoveCircleOutline, c.label)
                    }
                    else -> Text(c.text ?: "", style = MaterialTheme.typography.labelMedium, color = cs.onSurfaceVariant, modifier = Modifier.widthIn(min = 20.dp))
                }
            }
        }
        "select" -> SelectField(shell, node)
        "text" -> {
            val color = when (node.hint) { "err" -> cs.error; null -> cs.onSurface; else -> cs.onSurfaceVariant }
            Column {
                Text(node.text ?: "", style = if (node.hint != null) MaterialTheme.typography.bodySmall else MaterialTheme.typography.bodyMedium, color = color)
                node.items?.let { links -> FlowRow { for (l in links) TextButton(onClick = { shell.act(l.ref, "click") }) { Text(l.label ?: "") } } }
            }
        }
        else -> Text(node.text ?: node.label ?: node.title ?: "", style = MaterialTheme.typography.bodySmall, color = cs.onSurfaceVariant)
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun SelectField(shell: Shell, node: PanelNode) {
    var open by remember { mutableStateOf(false) }
    val opts = node.options ?: emptyList()
    val cur = opts.firstOrNull { it.value == node.value }?.label ?: node.value ?: ""
    ExposedDropdownMenuBox(expanded = open, onExpandedChange = { open = it }) {
        OutlinedTextField(value = cur, onValueChange = {}, readOnly = true, label = node.label?.takeIf { it.isNotEmpty() }?.let { { Text(it) } },
            trailingIcon = { ExposedDropdownMenuDefaults.TrailingIcon(open) },
            modifier = Modifier.fillMaxWidth().menuAnchor(ExposedDropdownMenuAnchorType.PrimaryNotEditable))
        ExposedDropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            for (o in opts) DropdownMenuItem(text = { Text(o.label ?: "") }, onClick = { open = false; shell.act(node.ref, "commit", o.value ?: "") })
        }
    }
}

/** A text field that hands its value to the page when done (the page's `change`), or every keystroke inside a dialog. */
@Composable
fun CommitField(
    shell: Shell, ref: String?, value: String, prompt: String,
    modifier: Modifier = Modifier, label: String? = null, suffix: String? = null,
    multi: Boolean = false, numeric: Boolean = false, dense: Boolean = false,
    textStyle: androidx.compose.ui.text.TextStyle = LocalTextStyle.current,
) {
    val submit = LocalDialogSubmit.current
    val focus = androidx.compose.ui.platform.LocalFocusManager.current
    var text by remember(ref) { mutableStateOf(value) }
    var focused by remember { mutableStateOf(false) }
    LaunchedEffect(value) { if (!focused) text = value }
    OutlinedTextField(
        value = text,
        onValueChange = { v -> text = v; if (submit != null && v != value) shell.act(ref, "input", v) },
        modifier = modifier.onFocusChanged { f ->
            if (focused && !f.isFocused && submit == null && text != value) shell.act(ref, "commit", text)
            focused = f.isFocused
        },
        textStyle = if (numeric) textStyle.copy(textAlign = TextAlign.End) else textStyle,
        label = label?.let { { Text(it) } },
        placeholder = prompt.takeIf { it.isNotEmpty() }?.let { { Text(it) } },
        suffix = suffix?.takeIf { it.isNotEmpty() }?.let { { Text(it) } },
        singleLine = !multi, minLines = if (multi) 2 else 1, maxLines = if (multi) 5 else 1,
        keyboardOptions = KeyboardOptions(keyboardType = if (numeric) androidx.compose.ui.text.input.KeyboardType.Decimal else androidx.compose.ui.text.input.KeyboardType.Text,
            imeAction = if (multi) ImeAction.Default else ImeAction.Done),
        // Done puts the keyboard away; losing focus is what commits the value (once)
        keyboardActions = KeyboardActions(onDone = { if (submit != null) submit(); focus.clearFocus() }),
        shape = RoundedCornerShape(if (dense) 8.dp else 12.dp),
    )
}

@Composable
private fun SliderRow(shell: Shell, node: PanelNode) {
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
            value = v, valueRange = min..max,
            steps = if (step > 0 && (max - min) / step <= 60) ((max - min) / step).roundToInt() - 1 else 0,
            onValueChange = { nv ->
                if (!editing) { editing = true; shell.act(node.ref, "begin") }
                v = nv; shell.act(node.ref, "input", nv.roundToInt().toString())
            },
            onValueChangeFinished = { editing = false; shell.act(node.ref, "commit", v.roundToInt().toString()) },
        )
    }
}

@Composable
fun ActionButton(shell: Shell, b: PanelNode, modifier: Modifier = Modifier, compact: Boolean = false) {
    val icon = actionIcon(b)
    val content: @Composable RowScope.() -> Unit = {
        if (icon != null) { Icon(icon, null, Modifier.size(18.dp)); Spacer(Modifier.width(if (compact) 6.dp else 8.dp)) }
        Text(b.label ?: "", maxLines = if (compact) 1 else 2, softWrap = !compact, textAlign = TextAlign.Center)
    }
    // three to a row on a phone: the default 24dp padding would wrap "직접 서명" onto two lines
    val pad = if (compact) PaddingValues(horizontal = 8.dp, vertical = 8.dp) else ButtonDefaults.ContentPadding
    val enabled = b.disabled != true
    when {
        b.primary == true -> Button(onClick = { shell.act(b.ref, "click") }, enabled = enabled, modifier = modifier, contentPadding = pad, content = content)
        b.on == true -> FilledTonalButton(onClick = { shell.act(b.ref, "click") }, enabled = enabled, modifier = modifier, contentPadding = pad, content = content)
        b.danger == true -> OutlinedButton(onClick = { shell.act(b.ref, "click") }, enabled = enabled, modifier = modifier, contentPadding = pad,
            colors = ButtonDefaults.outlinedButtonColors(contentColor = MaterialTheme.colorScheme.error),
            border = BorderStroke(1.dp, MaterialTheme.colorScheme.error.copy(alpha = 0.5f)), content = content)
        else -> OutlinedButton(onClick = { shell.act(b.ref, "click") }, enabled = enabled, modifier = modifier, contentPadding = pad, content = content)
    }
}

/** The page's buttons carry SVG icons; the frame picks the nearest Material icon from the button's id or label. */
fun actionIcon(b: PanelNode): ImageVector? {
    val key = (b.key ?: "") + " " + (b.label ?: "")
    val map = listOf(
        "pg-add-pdf" to Icons.Outlined.NoteAdd, "pg-add-img" to Icons.Outlined.AddPhotoAlternate,
        "mp-cover-box" to Icons.Outlined.Rectangle, "mp-find" to Icons.Outlined.FindInPage, "mp-kit" to Icons.Outlined.Badge,
        "mp-pages-open" to Icons.Outlined.GridView, "mp-pages-add-pdf" to Icons.Outlined.NoteAdd, "mp-pages-add-img" to Icons.Outlined.AddPhotoAlternate,
        "mp-presend" to Icons.Outlined.GppGood, "mp-hidden" to Icons.Outlined.Visibility, "mp-verify" to Icons.Outlined.Verified,
        "mp-slot-sign" to Icons.Outlined.Draw, "mp-slot-check" to Icons.Outlined.CheckBox, "mp-slot-photo" to Icons.Outlined.PhotoCamera, "mp-kiosk" to Icons.Outlined.Groups,
        "f-ganin" to Icons.Outlined.Approval, "복제" to Icons.Outlined.ContentCopy, "Duplicate" to Icons.Outlined.ContentCopy,
        "가운데" to Icons.Outlined.CenterFocusStrong, "Center" to Icons.Outlined.CenterFocusStrong, "모든 쪽" to Icons.Outlined.Layers, "every page" to Icons.Outlined.Layers,
        "옮기기" to Icons.AutoMirrored.Outlined.DriveFileMove, "Move" to Icons.AutoMirrored.Outlined.DriveFileMove, "간인" to Icons.Outlined.Approval,
        "지우기" to Icons.Outlined.Delete, "삭제" to Icons.Outlined.Delete, "Remove" to Icons.Outlined.Delete, "Delete" to Icons.Outlined.Delete,
        "이미지" to Icons.Outlined.Image, "Image" to Icons.Outlined.Image, "직접 서명" to Icons.Outlined.Draw, "Draw" to Icons.Outlined.Draw,
        "글자" to Icons.Outlined.TextFields, "Text" to Icons.Outlined.TextFields,
    )
    return map.firstOrNull { key.contains(it.first) }?.second
}

@Composable
private fun AssetTile(shell: Shell, a: PanelNode, modifier: Modifier) {
    var menu by remember { mutableStateOf(false) }
    val cs = MaterialTheme.colorScheme
    Box(modifier) {
        OutlinedCard(onClick = { shell.act(a.ref, "click") }, modifier = Modifier.fillMaxWidth()) {
            Box(Modifier.fillMaxWidth().height(72.dp).background(cs.surfaceContainerHighest).padding(8.dp), contentAlignment = Alignment.Center) {
                Thumb(a.src, Modifier.fillMaxSize())
            }
            Row(Modifier.padding(start = 10.dp, end = 2.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(a.label ?: "", style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
                if (!a.meta.isNullOrEmpty()) Text(a.meta, style = MaterialTheme.typography.labelSmall, color = cs.onSurfaceVariant,
                    modifier = Modifier.clip(RoundedCornerShape(50)).background(cs.secondaryContainer).padding(horizontal = 6.dp, vertical = 1.dp))
                if (a.alt != null) IconButton(onClick = { menu = true }, modifier = Modifier.size(36.dp)) { Icon(Icons.Outlined.MoreVert, null, Modifier.size(18.dp)) }
                else Spacer(Modifier.height(36.dp))
            }
        }
        DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
            DropdownMenuItem(text = { Text("문서에 놓기") }, leadingIcon = { Icon(Icons.Outlined.AddBox, null) }, onClick = { menu = false; shell.act(a.ref, "click") })
            DropdownMenuItem(text = { Text("보관함에서 빼기", color = cs.error) }, leadingIcon = { Icon(Icons.Outlined.Delete, null, tint = cs.error) }, onClick = { menu = false; shell.act(a.alt, "click") })
        }
    }
}

private val bitmapCache = object : android.util.LruCache<String, ImageBitmap>(64) {}

fun decodeDataUrl(src: String?): ImageBitmap? {
    if (src == null || !src.startsWith("data:image/") || src.startsWith("data:image/svg")) return null
    bitmapCache.get(src)?.let { return it }
    val comma = src.indexOf(',').takeIf { it > 0 } ?: return null
    return try {
        val bytes = Base64.decode(src.substring(comma + 1), Base64.DEFAULT)
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.asImageBitmap()?.also { bitmapCache.put(src, it) }
    } catch (_: Exception) { null }
}

@Composable
fun Thumb(src: String?, modifier: Modifier = Modifier) {
    val img = remember(src) { decodeDataUrl(src) }
    if (img != null) Image(img, null, modifier, contentScale = ContentScale.Fit)
    else Box(modifier.clip(RoundedCornerShape(6.dp)).background(MaterialTheme.colorScheme.surfaceVariant))
}

fun cssColor(s: String?): Color? {
    if (s == null) return null
    val nums = Regex("[0-9.]+").findAll(s).mapNotNull { it.value.toFloatOrNull() }.toList()
    if (nums.size < 3) return null
    if (nums.size >= 4 && nums[3] == 0f) return null
    return Color(nums[0] / 255f, nums[1] / 255f, nums[2] / 255f, if (nums.size >= 4) nums[3] else 1f)
}
