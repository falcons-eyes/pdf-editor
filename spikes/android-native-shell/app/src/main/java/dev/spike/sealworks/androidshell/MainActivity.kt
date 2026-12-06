package dev.spike.sealworks.androidshell

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.util.Log
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalContext
import org.json.JSONArray
import org.json.JSONObject

class MainActivity : ComponentActivity() {
    private lateinit var shell: Shell
    private var pendingPick: Int? = null
    private var pendingKind: String = "pdf"

    // 열기: the system document picker (ACTION_OPEN_DOCUMENT); the frame reads the file through the content resolver
    private val openDoc = registerForActivityResult(ActivityResultContracts.OpenDocument()) { uri: Uri? ->
        if (uri != null) shell.openPicked(uri)
    }
    // the page's own pickers (desktop.dialog.open: PDF에서 쪽 추가, 인증서, …) through the same system picker
    private val pickDocs = registerForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris: List<Uri> ->
        val id = pendingPick ?: return@registerForActivityResult
        pendingPick = null
        if (uris.isEmpty()) { shell.answer(id, "null"); return@registerForActivityResult }
        val a = JSONArray()
        for (u in uris) a.put(JSONObject().put("url", "/__native/blob/" + shell.serve(u)).put("name", shell.displayName(u)))
        Log.i("SealworksShell", "pick: $pendingKind → ${uris.size} file(s)")
        shell.answer(id, a.toString())
    }

    // the page's <input type=file> (인증서, CSV, 사진 …)
    private var chooserCb: android.webkit.ValueCallback<Array<Uri>>? = null
    private val chooseOne = registerForActivityResult(ActivityResultContracts.OpenDocument()) { u: Uri? -> chooserCb?.onReceiveValue(u?.let { arrayOf(it) }); chooserCb = null }
    private val chooseMany = registerForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { us: List<Uri> -> chooserCb?.onReceiveValue(if (us.isEmpty()) null else us.toTypedArray()); chooserCb = null }

    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        shell = Shell(applicationContext)
        shell.onExit = { finish() }
        shell.onPick = { id, o -> pick(id, o) }
        shell.onFileChooser = { cb, mimes, multi -> chooserCb?.onReceiveValue(null); chooserCb = cb; if (multi) chooseMany.launch(mimes) else chooseOne.launch(mimes) }
        handleDebug(intent)
        setContent {
            SpikeTheme {
                BackHandler { shell.back() }
                ShellScreen(shell, onOpen = { openDoc.launch(arrayOf("application/pdf")) })
            }
        }
    }

    private fun pick(id: Int, o: JSONObject) {
        val kind = o.optString("kind", "pdf")
        pendingKind = kind
        if (kind == "folder") {
            // a folder can't be handed to the dev server's temp home; the spike offers its folders natively instead
            shell.folderAsk = id
            return
        }
        pendingPick = id
        val types = when (kind) {
            "image", "img" -> arrayOf("image/*")
            "pdf" -> arrayOf("application/pdf")
            else -> arrayOf("*/*")
        }
        pickDocs.launch(types)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        handleDebug(intent)
    }

    /** spike-only test hook (macOS: SPIKE_EVAL): `adb shell am start -n …/.MainActivity --es eval "js"` runs JS in the page */
    private fun handleDebug(i: Intent?) {
        val js = i?.getStringExtra("eval") ?: return
        Log.i("SealworksShell", "eval: ${js.take(120)}")
        if (::shell.isInitialized) shell.run(js) { r -> Log.i("SealworksShell", "eval → ${r?.take(400)}") }
    }
}

@Composable
fun SpikeTheme(content: @Composable () -> Unit) {
    val ctx = LocalContext.current
    MaterialTheme(colorScheme = if (isSystemInDarkTheme()) dynamicDarkColorScheme(ctx) else dynamicLightColorScheme(ctx), content = content)
}
