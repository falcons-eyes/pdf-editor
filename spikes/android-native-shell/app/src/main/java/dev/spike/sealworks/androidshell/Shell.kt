package dev.spike.sealworks.androidshell

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Color
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.provider.OpenableColumns
import android.util.Log
import android.webkit.ConsoleMessage
import android.webkit.JavascriptInterface
import android.webkit.JsResult
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import org.json.JSONArray
import org.json.JSONObject
import java.util.UUID

private const val TAG = "SealworksShell"

/**
 * The seam (Shell.swift on macOS): native controls call into the page with evaluateJavascript; the page reports its
 * state back through one JavaScript interface. Everything about documents stays in the web engine.
 */
class Shell(private val ctx: Context) {
    // the page: web/dev_server.py on the Mac, through `adb reverse tcp:4563 tcp:4563` (run.sh), as the Android app
    val origin = "http://localhost:${BuildPort.PORT}"
    val pageUrl = "$origin/?desktop=1&standalone=1&sandboxed=1&os=android&mobile=1"

    var state by mutableStateOf(PageState())
    var panel by mutableStateOf(PanelMirror())
    var menu by mutableStateOf<MenuMirror?>(null)
    var dialog by mutableStateOf<DialogMirror?>(null)
    var toasts by mutableStateOf<List<ToastMirror>>(emptyList())
    var loadError by mutableStateOf<String?>(null)
    /** the page asked for a folder (desktop.dialog.open kind "folder"): answered from a native list */
    var folderAsk by mutableStateOf<Int?>(null)
    /** the page's `<input type=file>`: the WebView's file chooser, answered by the activity's system picker */
    var onFileChooser: ((ValueCallback<Array<Uri>>, Array<String>, Boolean) -> Unit)? = null
    /** the top bar and floating controls are tucked away while the page scrolls down (see shell.js) */
    var barsAway by mutableStateOf(false)
    /** set when 완료 was pressed in the top bar: its menu drops from there, not from the hidden web button */
    var menuFromDone = false

    /** native → JS answers for __nativeAsk (the page's folder and file pickers) */
    var onPick: ((id: Int, options: JSONObject) -> Unit)? = null

    lateinit var webView: WebView
        private set
    private val main = Handler(Looper.getMainLooper())
    /** picked documents, served to the page at /__native/blob/<id> (shouldInterceptRequest) */
    private val blobs = HashMap<String, Uri>()

    private val scripts by lazy { listOf("shell.js", "core.js", "panel.js", "overlays.js").joinToString("\n;\n") { ctx.assets.open(it).bufferedReader().readText() } }

    @SuppressLint("SetJavaScriptEnabled")
    fun makeWebView(): WebView {
        if (::webView.isInitialized) return webView
        WebView.setWebContentsDebuggingEnabled(true)
        val wv = WebView(ctx)
        // MATCH_PARENT, not Compose's default WRAP_CONTENT: a wrap-content WebView lays the page out with 100vh = 0
        wv.layoutParams = android.view.ViewGroup.LayoutParams(android.view.ViewGroup.LayoutParams.MATCH_PARENT, android.view.ViewGroup.LayoutParams.MATCH_PARENT)
        wv.setBackgroundColor(Color.TRANSPARENT)
        wv.settings.apply {
            javaScriptEnabled = true
            domStorageEnabled = true
            allowFileAccess = false
            allowContentAccess = false
            mediaPlaybackRequiresUserGesture = true
            setSupportZoom(false)
            builtInZoomControls = false
        }
        wv.addJavascriptInterface(Bridge(), "SealworksShell")
        wv.webViewClient = object : WebViewClient() {
            override fun onPageFinished(view: WebView, url: String) {
                Log.i(TAG, "page finished: $url")
                view.evaluateJavascript(scripts, null)
                applyInsets(); barNow = -1; barsAway = false
            }
            override fun shouldInterceptRequest(view: WebView, req: WebResourceRequest): WebResourceResponse? {
                val p = req.url.path ?: return null
                if (!isPage(req.url) || !p.startsWith("/__native/blob/")) return null
                val uri = synchronized(blobs) { blobs[p.removePrefix("/__native/blob/")] } ?: return null
                return try {
                    WebResourceResponse("application/octet-stream", null, ctx.contentResolver.openInputStream(uri))
                } catch (e: Exception) { Log.w(TAG, "blob: $e"); null }
            }
            // nothing but the dev server's page is ever loaded in the frame (compared by parts, not as a string prefix)
            override fun shouldOverrideUrlLoading(view: WebView, req: WebResourceRequest): Boolean = !isPage(req.url)
            override fun onReceivedError(view: WebView, req: WebResourceRequest, err: android.webkit.WebResourceError) {
                if (req.isForMainFrame) loadError = "${err.description} (${req.url}) — run.sh가 dev server와 adb reverse를 켰는지 확인하세요"
            }
        }
        wv.webChromeClient = object : WebChromeClient() {
            override fun onConsoleMessage(m: ConsoleMessage): Boolean {
                if (m.messageLevel() == ConsoleMessage.MessageLevel.ERROR) Log.w(TAG, "console: ${m.message()} @${m.lineNumber()}")
                return true
            }
            override fun onShowFileChooser(view: WebView, cb: ValueCallback<Array<Uri>>, p: FileChooserParams): Boolean {
                val accept = p.acceptTypes.flatMap { it.split(',') }.map { it.trim() }.filter { it.isNotEmpty() }
                val mimes = accept.map { a -> when { a.contains('/') -> a; a == ".pdf" -> "application/pdf"; a == ".p12" || a == ".pfx" -> "application/x-pkcs12"
                    a == ".csv" -> "text/*"; a.startsWith(".") -> "*/*"; else -> "*/*" } }.distinct().ifEmpty { listOf("*/*") }
                Log.i(TAG, "file input: accept=${accept} → $mimes")
                val f = onFileChooser ?: return false
                f(cb, mimes.toTypedArray(), p.mode == FileChooserParams.MODE_OPEN_MULTIPLE); return true
            }
            // the page's confirm()/alert(): kept as the WebView's default dialogs for now
            override fun onJsConfirm(view: WebView, url: String, message: String, result: JsResult): Boolean = false
        }
        webView = wv
        wv.loadUrl(pageUrl)
        return wv
    }

    private fun isPage(u: Uri) = u.scheme == "http" && u.host == "localhost" && u.port == BuildPort.PORT && u.userInfo == null

    // MARK: native → page
    fun run(js: String, done: ((String?) -> Unit)? = null) {
        main.post { webView.evaluateJavascript(js, done?.let { ValueCallback<String> { v -> it(v) } }) }
    }
    fun press(selector: String) = run("document.querySelector(${q(selector)})?.click(); void 0")
    fun act(ref: String?, op: String, value: Any? = null) {
        if (ref == null) return
        val v = when (value) { null -> "null"; is String -> q(value); is Boolean, is Number -> value.toString(); else -> q(value.toString()) }
        run("window.__shellAct?.(${q(ref)}, ${q(op)}, $v); void 0")
    }

    fun setMode(mode: String) {
        if (state.view != "editor") return
        // the page's phone mode bar: a mode opens its panel at the peek height, the active mode again puts it away
        press("#mode-bar [data-mode-btn='$mode']")
    }
    fun goHome() = run("window.__pdfe.showHome(); void 0")
    fun back() = run("(window.__shimBack ? window.__shimBack() : window.__pdfe.handleBack())") { r ->
        if (r == "false") main.post { onExit?.invoke() }
    }
    var onExit: (() -> Unit)? = null
    fun undo() = press("#btn-undo")
    fun redo() = press("#btn-redo")
    fun zoomIn() = press("#btn-zoom-in")
    fun zoomOut() = press("#btn-zoom-out")
    fun zoomActual() = press("#zoom-val")
    fun fitWidth() = press("#btn-fit-w")
    fun showDoneMenu() { menuFromDone = true; press("#btn-done") }
    fun showMoreMenu() { menuFromDone = true; press("#btn-more") }
    fun openLibrarySheet() = press("#bb-lib")
    fun verify() = press("#bb-verify")
    fun closeSheet() = run("window.__pdfe.closeSheet(); void 0")
    fun openExample() = run("void window.__pdfe.loadExample('freelance')")
    fun setLanguage(id: String) = press("#lang-sw button[lang='$id']")
    fun showAbout() = press("#btn-about")

    fun menuAction(menuRef: String, itemRef: String?) {
        menu = null
        run("window.__shellMenu?.(${q(menuRef)}, ${itemRef?.let(::q) ?: "null"}); void 0")
    }
    fun holdToast(ref: String, hold: Boolean) = run("window.__shellToast?.(${q(ref)}, $hold); void 0")

    /** the top bar's 열기: the system document picker; the file reaches the page the way the Android app's "Open
     *  with" does (desktop.onOpenFile → the dev server's __shimOpenFile), staged in the dev server's temp home first */
    fun openPicked(uri: Uri) {
        val id = serve(uri)
        val name = displayName(uri)
        run("(async () => { const p = await window.__nativeStage(${q("/__native/blob/$id")}, ${q(name)}); window.__shimOpenFile?.(p); })(); void 0")
    }
    fun serve(uri: Uri): String { val id = UUID.randomUUID().toString(); synchronized(blobs) { blobs[id] = uri }; return id }
    fun displayName(uri: Uri): String = ctx.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
        if (c.moveToFirst()) c.getString(0) else null } ?: "document.pdf"

    fun answer(id: Int, json: String) = run("window.__nativeResolve($id, $json); void 0")

    // the WebView runs under the top bar and above the bottom bar: the page pads its content by these
    var insetTop = 0; var insetBottom = 0
    fun setInsets(top: Int, bottom: Int) {
        if (top == insetTop && bottom == insetBottom) return
        insetTop = top; insetBottom = bottom; applyInsets()
    }
    /** the height of the top bar as it shows now (the status bar while tucked away): the page's sticky sample bar follows it */
    private var barNow = -1
    fun setBar(px: Int) { if (px != barNow) { barNow = px; run("document.documentElement?.style.setProperty('--native-bar', '${px}px'); void 0") } }
    private var underCss = ""
    fun setUnder(css: String) { if (css != underCss) { underCss = css; applyInsets() } }
    private fun applyInsets() = run("(() => { const s = document.documentElement?.style; if (!s) return; s.setProperty('--native-top', '${insetTop}px'); s.setProperty('--native-bottom', '${insetBottom}px');" +
        (if (underCss.isNotEmpty()) " s.setProperty('--native-under', '$underCss');" else "") + " })(); void 0")

    inner class Bridge {
        @JavascriptInterface fun post(name: String, json: String) {
            main.post {
                try {
                    when (name) {
                        "state" -> { val s = PageState.parse(json); if (s.view != state.view || s.mode != state.mode) Log.i(TAG, "page: view=${s.view} mode=${s.mode} title=${s.title}"); state = s }
                        "panel" -> panel = PanelMirror.parse(json)
                        "menu" -> { val m = MenuMirror.parse(json); Log.i(TAG, "menu: ${m.items.mapNotNull { it.label }}"); menu = m }
                        "dialog" -> { val d = DialogMirror.parse(json); if (d?.id != dialog?.id) Log.i(TAG, "dialog: ${d?.id}"); dialog = d }
                        "toast" -> toasts = ToastMirror.list(json)
                        "log" -> Log.i(TAG, json)
                        "scroll" -> { val o = JSONObject(json); val y = o.optInt("y"); val dy = o.optInt("dy")
                            barsAway = when { y < 48 -> false; dy > 0 -> true; dy < 0 -> false; else -> barsAway } }
                        "fileinput" -> fileAccept = json to System.currentTimeMillis()
                        else -> Log.i(TAG, "post $name: ${json.take(200)}")
                    }
                } catch (e: Exception) { Log.w(TAG, "bridge $name: $e ${json.take(300)}") }
            }
        }
        @JavascriptInterface fun ask(name: String, id: Int, json: String) {
            main.post {
                when (name) {
                    "pick" -> onPick?.invoke(id, JSONObject(json)) ?: answer(id, "null")
                    else -> answer(id, "null")
                }
            }
        }
    }
    /** the `accept` of the page's `<input type=file>` that was just clicked (the WebView's file chooser gets it too) */
    var fileAccept: Pair<String, Long>? = null

    companion object {
        fun q(s: String): String = JSONArray().put(s).toString().let { it.substring(1, it.length - 1) }
    }
}

object BuildPort { const val PORT = 4563 }
