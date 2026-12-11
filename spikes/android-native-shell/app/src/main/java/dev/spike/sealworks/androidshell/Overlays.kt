package dev.spike.sealworks.androidshell

import android.util.Log
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.dp

/** A page menu's items as Material menu items (Overlays.swift's NSMenu): separators, group heads, checks, red items. */
@Composable
fun MirroredMenu(shell: Shell, m: MenuMirror, expanded: Boolean, offset: DpOffset = DpOffset.Zero) {
    val cs = MaterialTheme.colorScheme
    DropdownMenu(expanded = expanded, onDismissRequest = { shell.menuAction(m.ref, null) }, offset = offset) {
        for (n in m.items) when (n.t) {
            "sep" -> HorizontalDivider(Modifier.padding(vertical = 4.dp))
            "head" -> Text(n.title ?: "", style = MaterialTheme.typography.labelMedium, color = cs.primary, modifier = Modifier.padding(horizontal = 12.dp, vertical = 6.dp))
            else -> {
                val danger = n.danger == true
                DropdownMenuItem(
                    text = { Text(n.label ?: "", color = if (danger) cs.error else MaterialTheme.colorScheme.onSurface) },
                    enabled = n.disabled != true,
                    onClick = { shell.menuAction(m.ref, n.ref) },
                    leadingIcon = (menuIcon(n.label ?: ""))?.let { ic -> { Icon(ic, null, tint = if (danger) cs.error else cs.onSurfaceVariant) } },
                    trailingIcon = if (n.on == true) ({ Icon(Icons.Outlined.Check, null) }) else null,
                )
            }
        }
    }
}

/** the page's menu items carry no icons of their own; the frame picks one from the words, or none */
fun menuIcon(label: String): ImageVector? = listOf(
    "정보" to Icons.Outlined.Info, "About" to Icons.Outlined.Info, // before "Seal": "Sealworks 정보"
    "서명" to Icons.Outlined.Draw, "Signature" to Icons.Outlined.Draw, "제출용" to Icons.Outlined.Badge, "copy for" to Icons.Outlined.Badge,
    "파일로 저장" to Icons.Outlined.SaveAlt, "Save" to Icons.Outlined.SaveAlt, "내보내기" to Icons.Outlined.SaveAlt, "Export" to Icons.Outlined.SaveAlt,
    "서식" to Icons.Outlined.Description, "template" to Icons.Outlined.Description, "여러 개" to Icons.Outlined.DynamicFeed, "many" to Icons.Outlined.DynamicFeed,
    "봉인" to Icons.Outlined.Verified, "Seal" to Icons.Outlined.Verified, "인쇄" to Icons.Outlined.Print, "Print" to Icons.Outlined.Print,
    "공유" to Icons.Outlined.Share, "Share" to Icons.Outlined.Share, "복제" to Icons.Outlined.ContentCopy, "Duplicate" to Icons.Outlined.ContentCopy,
    "옮기기" to Icons.Outlined.DriveFileMove, "Move" to Icons.Outlined.DriveFileMove, "돌리기" to Icons.Outlined.RotateRight, "Rotate" to Icons.Outlined.RotateRight,
    "지우기" to Icons.Outlined.Delete, "삭제" to Icons.Outlined.Delete, "Delete" to Icons.Outlined.Delete, "Remove" to Icons.Outlined.Delete,
    "이름" to Icons.Outlined.DriveFileRenameOutline, "Rename" to Icons.Outlined.DriveFileRenameOutline, "열기" to Icons.Outlined.FileOpen, "Open" to Icons.Outlined.FileOpen,
    "정보" to Icons.Outlined.Info, "About" to Icons.Outlined.Info, "언어" to Icons.Outlined.Language, "English" to Icons.Outlined.Language,
    "예제" to Icons.Outlined.AutoStories, "Example" to Icons.Outlined.AutoStories,
).firstOrNull { label.contains(it.first) }?.second

/**
 * A page dialog as a Material bottom sheet (Overlays.swift's DialogSheet): the body as nodes, the page's footer as
 * the sheet's bottom row, its spacer kept (what comes before it sits on the left). Text typed here reaches the page's
 * field one keystroke at a time, so its own checks still run; the page closing the dialog closes the sheet.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun DialogSheet(shell: Shell, d: DialogMirror) {
    val state = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val cs = MaterialTheme.colorScheme
    val primary = d.foot.firstOrNull { it.t == "button" && it.primary == true }
    ModalBottomSheet(
        onDismissRequest = { shell.cancelDialog() },
        sheetState = state,
        containerColor = cs.surfaceContainerLow,
    ) {
        CompositionLocalProvider(LocalDialogSubmit provides { primary?.let { shell.act(it.ref, "click") } }) {
            Column(Modifier.fillMaxWidth().padding(horizontal = 20.dp)) {
                Text(d.title, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.SemiBold, modifier = Modifier.padding(bottom = 12.dp))
                Column(Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    PanelNodes(shell, d.body)
                    Spacer(Modifier.height(4.dp))
                }
                HorizontalDivider(Modifier.padding(top = 8.dp), color = cs.outlineVariant)
                FlowRow(Modifier.fillMaxWidth().padding(vertical = 12.dp).navigationBarsPadding(), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End),
                    verticalArrangement = Arrangement.spacedBy(8.dp), itemVerticalAlignment = Alignment.CenterVertically) {
                    for (b in d.foot) when (b.t) {
                        "spacer" -> Spacer(Modifier.weight(1f))
                        "button" -> {
                            val en = b.disabled != true
                            when {
                                b.primary == true -> Button(onClick = { shell.act(b.ref, "click") }, enabled = en) { Text(b.label ?: "") }
                                b.danger == true -> TextButton(onClick = { shell.act(b.ref, "click") }, enabled = en, colors = ButtonDefaults.textButtonColors(contentColor = cs.error)) { Text(b.label ?: "") }
                                else -> TextButton(onClick = { shell.act(b.ref, "click") }, enabled = en) { Text(b.label ?: "") }
                            }
                        }
                        else -> NodeView(shell, b)
                    }
                }
            }
        }
    }
}

/**
 * The page's toasts as Material snackbars (Overlays.swift's glass banners). The page still decides when each one
 * goes; its buttons run its own actions; a finger resting on the snackbar holds its timer, as the pointer does on the web.
 */
@Composable
fun Toasts(shell: Shell, toasts: List<ToastMirror>, modifier: Modifier = Modifier) {
    val cs = MaterialTheme.colorScheme
    Column(modifier.widthIn(max = 560.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        for (t in toasts) key(t.id) {
            Snackbar(
                containerColor = if (t.err) cs.errorContainer else cs.inverseSurface,
                contentColor = if (t.err) cs.onErrorContainer else cs.inverseOnSurface,
                action = if (t.actions.isEmpty()) null else ({
                    Row {
                        for ((ref, label) in t.actions) TextButton(onClick = { shell.run("document.querySelector('[data-nref=\"$ref\"]')?.click(); void 0") },
                            colors = ButtonDefaults.textButtonColors(contentColor = if (t.err) cs.error else cs.inversePrimary)) { Text(label) }
                    }
                }),
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Icon(if (t.err) Icons.Outlined.ErrorOutline else if (Regex("저장했|Saved|만들었|Created|복사|Copied").containsMatchIn(t.text)) Icons.Outlined.CheckCircle else Icons.Outlined.Info,
                        null, Modifier.size(20.dp))
                    Spacer(Modifier.width(10.dp))
                    Text(t.text)
                }
            }
        }
    }
}

fun Shell.cancelDialog() {
    val id = dialog?.id ?: return
    Log.i("SealworksShell", "dialog: dismissed $id")
    dialog = null
    run("document.getElementById(${Shell.q(id)})?.close(); void 0") // only this one: the one under it stays
}
