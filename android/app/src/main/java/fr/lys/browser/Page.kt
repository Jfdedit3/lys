package fr.lys.browser

import android.annotation.SuppressLint
import android.graphics.Bitmap
import android.net.Uri
import android.net.http.SslError
import android.os.Bundle
import android.os.Message
import android.os.SystemClock
import android.view.View
import android.webkit.CookieManager
import android.webkit.GeolocationPermissions
import android.webkit.HttpAuthHandler
import android.webkit.JavascriptInterface
import android.webkit.PermissionRequest
import android.webkit.RenderProcessGoneDetail
import android.webkit.SslErrorHandler
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.webkit.ScriptHandler
import androidx.webkit.WebSettingsCompat
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import org.json.JSONArray

/** What the settings say about every page. */
class Rules(val gpc: Boolean, val float: Boolean, val cookies: Boolean, val script: String)

/**
 * A tab, or a page of Lys such as the settings. The two never share a web view: only that of a page of Lys can talk with
 * Lys, and it opens nothing else.
 */
class Page(private val app: MainActivity, val number: Int, val isPrivate: Boolean, val profile: String) {
    var view: WebView? = null
        private set

    /** Name of the page of Lys that it shows, or nothing for a site. */
    var own: String? = null
        private set

    /** The page of Lys that was there before the site. */
    private var from: String? = null
    var url = ""
        private set

    /** Why the page could not open. */
    var error: String? = null
        private set
    var isDesktop = false
        private set
    var progress = 0
        private set

    /** Read by the threads of the network. */
    @Volatile private var top = ""
    private val blocked = AtomicInteger()
    private val scripts = LinkedHashMap<String, ScriptHandler>()
    private var privacy: ScriptHandler? = null
    private var added = ""
    private var cleaned = "" to 0L

    /** The address that the user asked for, when Lys tries the same with encryption. */
    private var plain: String? = null

    val canGoBack get() = own == null && (view?.canGoBack() == true || from != null)

    // Opening

    fun open(address: String, name: String?) {
        if (name != null) {
            if (view == null || own == null) replace(ownView())
            own = name
            from = null
            url = address
            error = null
            val html = Core.page(name) ?: return
            view?.loadDataWithBaseURL(HOME, html, "text/html", "utf-8", null)
            return
        }
        if (view == null || own != null) {
            from = own
            own = null
            replace(siteView())
        }
        load(address)
    }

    private fun load(asked: String) {
        val address = Core.clean(asked) ?: asked
        plain = asked.takeIf { it.startsWith("http://") && address.startsWith("https://") }
        url = address
        val extra = if (app.rules.gpc) mapOf("Sec-GPC" to "1") else emptyMap()
        view?.loadUrl(address, extra)
    }

    /** Takes a page back as it was, with where it had been. */
    fun restore(kept: Bundle, address: String) {
        replace(siteView())
        from = kept.getString("from")
        url = address
        if (view?.restoreState(kept) == null) load(address)
    }

    fun keep(): Bundle? {
        val kept = Bundle()
        if (own != null || view?.saveState(kept) == null) return null
        kept.putString("from", from)
        return kept
    }

    /** For a page that a site opens. The engine gives it its address. */
    fun openEmpty(): WebView = siteView().also(::replace)

    private fun replace(new: WebView) {
        val old = view
        view = new
        app.placed(this)
        old?.let(::destroy)
    }

    private fun destroy(v: WebView) {
        (v.parent as? android.view.ViewGroup)?.removeView(v)
        scripts.clear()
        privacy = null
        v.destroy()
    }

    fun close() {
        view?.let(::destroy)
        view = null
    }

    // What the buttons do

    fun back() {
        val v = view ?: return
        val name = from
        if (v.canGoBack()) v.goBack()
        else if (own == null && name != null) {
            open("lys://$name/", name)
            app.send("address", "page" to number, "url" to "lys://$name/")
            tellLoading(false)
        }
    }

    fun forward() {
        view?.goForward()
    }

    fun reload(fresh: Boolean = false) {
        val isInsecure = error == "insecure"
        error = null
        val name = own
        val v = view
        when {
            name != null -> open(url, name)
            isInsecure -> {
                val address = plain ?: url
                Core.insecure(address)
                load(address)
            }
            v == null -> open(url, null)
            v.url.isNullOrEmpty() -> load(url)
            else -> {
                if (fresh) v.clearCache(false)
                v.reload()
            }
        }
        app.refreshError()
    }

    fun setDesktop(on: Boolean) {
        val s = view?.settings ?: return
        isDesktop = on
        s.userAgentString = userAgent(s)
        reload()
    }

    /** What the user chose for the site. */
    fun settle(zoom: Int, isDark: Boolean) {
        val s = view?.settings ?: return
        if (own != null) return
        s.textZoom = zoom
        if (WebViewFeature.isFeatureSupported(WebViewFeature.ALGORITHMIC_DARKENING)) {
            WebSettingsCompat.setAlgorithmicDarkeningAllowed(s, isDark)
        }
    }

    /** Runs a script in the site, and gives its value back when it has a name. */
    fun run(code: String, name: String?) {
        if (own != null) return
        view?.evaluateJavascript(code) { value ->
            val text = JSONArray("[$value]").opt(0)
            if (name != null) app.send("result", "page" to number, "name" to name, "value" to (text as? String).orEmpty())
        }
    }

    fun tell(values: String) {
        if (own != null) view?.evaluateJavascript("window.chrome?.webview?.receive?.($values)", null)
    }

    private fun tellLoading(on: Boolean) {
        val v = view ?: return
        app.send("loading", "page" to number, "loading" to on, "back" to canGoBack, "forward" to v.canGoForward())
    }

    // Pages of Lys

    @SuppressLint("SetJavaScriptEnabled")
    private fun ownView(): WebView {
        val v = WebView(app)
        v.settings.javaScriptEnabled = true
        v.settings.allowFileAccess = false
        v.settings.allowContentAccess = false
        v.settings.textZoom = 100
        v.setBackgroundColor(app.colors.base)
        v.overScrollMode = View.OVER_SCROLL_NEVER
        v.addJavascriptInterface(Post(), "lysPost")
        v.webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest) = true

            override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
                // The page itself, which comes from the library.
                if (request.url.scheme == "data") return null
                val path = request.url.path.orEmpty()
                val file = when {
                    request.url.host != Uri.parse(HOME).host -> null
                    path == "/icons.woff2" -> app.pageIcons()
                    path == "/home.jpg" -> app.homePicture()
                    path.startsWith("/translate/") && number == TRANSLATOR ->
                        app.translation(path.removePrefix("/translate/"))
                    else -> app.siteIcon(path.removePrefix("/icon/"))
                }
                val kind = when {
                    path.endsWith(".png") -> "image/png"
                    path.endsWith(".jpg") -> "image/jpeg"
                    path.endsWith(".woff2") -> "font/woff2"
                    else -> "application/octet-stream"
                }
                return file?.let { WebResourceResponse(kind, null, it) } ?: nothing(404)
            }

            override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
                if (view === this@Page.view) {
                    val name = own
                    close()
                    if (name != null) app.runOnUiThread { open(url, name) }
                }
                return true
            }
        }
        v.webChromeClient = object : WebChromeClient() {
            override fun onShowFileChooser(
                view: WebView,
                answer: ValueCallback<Array<Uri>>,
                params: FileChooserParams,
            ) = app.chooseFiles(answer, params)
        }
        return v
    }

    inner class Post {
        @JavascriptInterface
        fun post(text: String) {
            app.runOnUiThread {
                val name = own
                if (name != null && view != null) app.said(this@Page, name, text)
            }
        }
    }

    // Sites

    private fun userAgent(s: WebSettings): String {
        // Many sites refuse to sign in from a web view inside an app, which this one is not.
        val usual = WebSettings.getDefaultUserAgent(app).replace("; wv", "").replace(Regex(" Version/\\S+"), "")
        if (!isDesktop) return usual
        s.useWideViewPort = true
        return usual.replace(Regex("\\(Linux; Android[^)]*\\)"), "(X11; Linux x86_64)").replace(" Mobile", "")
    }

    @SuppressLint("SetJavaScriptEnabled")
    private fun siteView(): WebView {
        val v = WebView(app)
        // Before anything else is asked of it.
        if (profile.isNotEmpty()) WebViewCompat.setProfile(v, profile)
        val s = v.settings
        s.javaScriptEnabled = true
        s.domStorageEnabled = true
        s.setSupportMultipleWindows(true)
        s.javaScriptCanOpenWindowsAutomatically = false
        s.builtInZoomControls = true
        s.displayZoomControls = false
        s.useWideViewPort = true
        s.loadWithOverviewMode = true
        s.allowFileAccess = false
        s.allowContentAccess = false
        s.userAgentString = userAgent(s)
        v.webViewClient = Client()
        v.webChromeClient = Chrome()
        v.setDownloadListener { url, agent, disposition, kind, _ ->
            app.downloads.start(this, url, agent, disposition, kind)
        }
        v.setFindListener { at, count, isDone ->
            if (isDone) app.send("found", "at" to at + 1, "count" to count)
        }
        v.setOnLongClickListener { app.showLinkMenu(this, v) }
        if (WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)) {
            WebViewCompat.addWebMessageListener(v, Core.port(), setOf("*")) { _, message, origin, isMain, reply ->
                val text = message.data.orEmpty()
                when {
                    text.startsWith("nav-names") -> {
                        val css = Core.hide("$origin/", text.removePrefix("nav-names"))
                        if (css != null) reply.postMessage("lys-hide$css")
                    }
                    // Frames talk to the page around them, which talks to Lys.
                    text.startsWith("nav-") -> if (isMain && text.substringBefore('{') !in SILENT) {
                        app.send("site", "page" to number, "text" to text)
                    }
                    !isMain -> app.downloads.receive(this, text)
                    text.startsWith("lys-wide") -> app.look.isWide = text.endsWith("1")
                    text == "lys-float" -> app.float()
                    Voices.isFor(text) -> app.voices.receive(text) { reply.postMessage(it) }
                    else -> app.downloads.receive(this, text)
                }
            }
        }
        follow(v)
        return v
    }

    fun cookies(): CookieManager =
        if (profile.isEmpty()) CookieManager.getInstance() else app.profile(profile).cookieManager

    /** Follows the settings. */
    fun follow(v: WebView? = view) {
        if (v == null || v === view && own != null) return
        cookies().setAcceptThirdPartyCookies(v, app.rules.cookies)
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) return
        if (privacy != null && added === app.rules.script) return
        privacy?.remove()
        added = app.rules.script
        privacy = WebViewCompat.addDocumentStartJavaScript(v, added, setOf("*"))
    }

    /** The scripts of the blocker follow settings that have changed. */
    fun forgetScripts() {
        scripts.values.forEach { it.remove() }
        scripts.clear()
        follow()
    }

    /** Adds what the lists have for a site, before its page starts. The script checks the site by itself. */
    private fun prepare(address: String) {
        val (number, script) = Core.look(address)?.split(' ', limit = 2) ?: return
        val done = CountDownLatch(1)
        app.runOnUiThread {
            val v = view
            val isNew = v != null && own == null && number !in scripts
            if (isNew && WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
                scripts[number] = WebViewCompat.addDocumentStartJavaScript(v!!, script, setOf("*"))
                if (scripts.size > 40) scripts.remove(scripts.keys.first())?.remove()
            }
            done.countDown()
        }
        // The page waits for it, but not forever.
        done.await(1, TimeUnit.SECONDS)
    }

    private fun answer(address: String, accept: String): WebResourceResponse? {
        if (accept.startsWith("text/html")) prepare(address)
        val found = Core.check(address, top, accept) ?: return null
        if (blocked.getAndIncrement() == 0) {
            // Many come at once.
            app.root.postDelayed({
                app.send("blocked", "page" to number, "count" to blocked.getAndSet(0))
            }, 200)
        }
        if (found.isEmpty()) return nothing(403)
        val (kind, content) = found.split(';', limit = 2)
        val bytes = android.util.Base64.decode(content, android.util.Base64.DEFAULT)
        val open = mapOf("Access-Control-Allow-Origin" to "*")
        return WebResourceResponse(kind, "utf-8", 200, "OK", open, ByteArrayInputStream(bytes))
    }

    private fun fail(why: String, address: String) {
        val kind = if (plain != null && address.startsWith("https://") && why != "offline") "insecure" else why
        error = kind
        url = address
        app.send("failed", "page" to number, "url" to address)
        app.refreshError()
    }

    private inner class Client : WebViewClient() {
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
            val address = request.url.toString()
            val scheme = request.url.scheme?.lowercase()
            if (scheme != "http" && scheme != "https") {
                if (address == "about:blank") return false
                // Nothing leaves Lys without a touch.
                if (request.hasGesture()) app.openOutside(this@Page, address)
                return true
            }
            if (!request.isForMainFrame || request.method != "GET") return false
            val clean = Core.clean(address) ?: return false
            val now = SystemClock.elapsedRealtime()
            // A site that adds its trackers again gets its way.
            if (cleaned.first == clean && now - cleaned.second < 20_000) return false
            cleaned = clean to now
            load(clean)
            return true
        }

        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
            val address = request.url.toString()
            if (request.isForMainFrame) {
                top = address
                prepare(address)
                return null
            }
            return answer(address, request.requestHeaders["Accept"].orEmpty())
        }

        override fun onPageStarted(view: WebView, address: String, favicon: Bitmap?) {
            if (error != null) {
                error = null
                app.refreshError()
            }
            tellLoading(true)
        }

        override fun doUpdateVisitedHistory(view: WebView, address: String, isReload: Boolean) {
            if (address == "about:blank" || isReload && address == url) return
            url = address
            app.send("address", "page" to number, "url" to address)
            if (error != null) return app.send("failed", "page" to number, "url" to address)
            view.title?.takeIf { it.isNotEmpty() && !address.endsWith(it) }?.let {
                app.send("title", "page" to number, "title" to it)
            }
            tellLoading(view.progress < 100)
        }

        override fun onPageFinished(view: WebView, address: String) = tellLoading(false)

        override fun onReceivedError(view: WebView, request: WebResourceRequest, e: WebResourceError) {
            if (!request.isForMainFrame) return
            val kind = when (e.errorCode) {
                ERROR_HOST_LOOKUP -> if (app.isOnline()) "unknown" else "offline"
                ERROR_TIMEOUT -> "slow"
                // The user stopped it, or it became a download.
                ERROR_UNKNOWN -> if (app.isOnline()) return else "offline"
                else -> if (app.isOnline()) "refused" else "offline"
            }
            fail(kind, request.url.toString())
        }

        override fun onReceivedSslError(view: WebView, handler: SslErrorHandler, e: SslError) {
            handler.cancel()
            if (e.url == top || e.url == view.url) fail("certificate", e.url)
        }

        override fun onReceivedHttpAuthRequest(view: WebView, handler: HttpAuthHandler, host: String, realm: String) =
            app.askName(host, handler)

        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
            if (view === this@Page.view) {
                close()
                app.send("crashed", "page" to number)
            }
            return true
        }
    }

    private inner class Chrome : WebChromeClient() {
        override fun onProgressChanged(view: WebView, percent: Int) {
            progress = percent
            app.refreshProgress(this@Page)
        }

        override fun onReceivedTitle(view: WebView, title: String?) {
            if (!title.isNullOrEmpty() && error == null) app.send("title", "page" to number, "title" to title)
        }

        override fun onReceivedIcon(view: WebView, icon: Bitmap) {
            val out = ByteArrayOutputStream()
            icon.compress(Bitmap.CompressFormat.PNG, 100, out)
            app.run(Core.icon(number, out.toByteArray()))
        }

        override fun onCreateWindow(view: WebView, isDialog: Boolean, byUser: Boolean, result: Message): Boolean {
            // Nothing opens without a touch.
            if (!byUser) return false
            val page = app.newPage(this@Page)
            (result.obj as WebView.WebViewTransport).webView = page.openEmpty()
            result.sendToTarget()
            app.send("popup", "page" to page.number, "behind" to false)
            return true
        }

        override fun onCloseWindow(window: WebView) = app.send("closed", "page" to number)

        override fun onShowCustomView(view: View, callback: CustomViewCallback) = app.fillScreen(view, callback)

        override fun onHideCustomView() = app.leaveFullScreen()

        override fun onPermissionRequest(request: PermissionRequest) = app.asks.media(this@Page, request)

        override fun onGeolocationPermissionsShowPrompt(origin: String, answer: GeolocationPermissions.Callback) =
            app.asks.location(this@Page, origin, answer)

        override fun onShowFileChooser(view: WebView, answer: ValueCallback<Array<Uri>>, params: FileChooserParams) =
            app.chooseFiles(answer, params)
    }

    companion object {
        /** An address that nothing can have, for the pages of Lys. */
        const val HOME = "https://lys.invalid/"
        const val PRIVATE = "private"
        /** The page that translates. */
        const val TRANSLATOR = -2

        /** What the scripts say that Lys has no use for here. */
        private val SILENT = setOf("nav-input", "nav-player", "nav-media0", "nav-media1", "nav-media2", "nav-media3")

        fun nothing(status: Int) = WebResourceResponse(
            "text/plain",
            "utf-8",
            status,
            if (status == 404) "Not Found" else "Blocked",
            emptyMap(),
            ByteArrayInputStream(ByteArray(0)),
        )
    }
}
