package fr.lys.browser

import android.app.Activity
import android.app.AlertDialog
import android.app.role.RoleManager
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.content.res.Configuration
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.print.PrintAttributes
import android.print.PrintManager
import android.text.InputType
import android.view.View
import android.view.WindowInsets
import android.view.inputmethod.InputMethodManager
import android.webkit.CookieManager
import android.webkit.HttpAuthHandler
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.webkit.WebStorage
import android.webkit.WebView
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.Toast
import androidx.webkit.Profile
import androidx.webkit.ProfileStore
import androidx.webkit.ServiceWorkerClientCompat
import androidx.webkit.ServiceWorkerControllerCompat
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import java.io.File
import java.io.InputStream
import java.util.Locale
import org.json.JSONArray
import org.json.JSONObject

/** Tells the library what happens, and follows its orders. */
class MainActivity : Activity() {
    lateinit var root: FrameLayout
        private set
    lateinit var downloads: Downloads
        private set
    lateinit var asks: Asks
        private set
    lateinit var look: Look
        private set
    val colors get() = look.colors
    var rules = Rules(gpc = false, forceDark = false)
        private set

    private val pages = HashMap<Int, Page>()

    /** What pages that left the memory need to come back. */
    private val kept = HashMap<Int, Pair<String, Bundle>>()
    private var nextPage = FIRST_OF_SITES
    private var texts = JSONObject()
    private val orders = ArrayDeque<JSONObject>()
    private var isFollowing = false
    private val later = Handler(Looper.getMainLooper())
    private var files: ValueCallback<Array<Uri>>? = null
    private val folder by lazy { File(filesDir, "Lys") }

    var state = JSONObject()
        private set
    val active get() = pages[state.optInt("page")]
    val canBePrivate by lazy { WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE) }

    // The life of the app

    override fun onCreate(saved: Bundle?) {
        super.onCreate(saved)
        if (File(folder, "erase").exists()) clearSites()
        forgetPrivate()
        downloads = Downloads(this)
        asks = Asks(this)
        look = Look(this)
        root = look.root
        setContentView(root)
        val engine = WebViewCompat.getCurrentWebViewPackage(this)?.versionName.orEmpty()
        val about = JSONObject()
        about.put("folder", filesDir.path)
        about.put("locale", Locale.getDefault().toLanguageTag())
        about.put("dark", isNight(resources.configuration))
        about.put("engine", engine)
        about.put("system", "Android ${Build.VERSION.RELEASE}, ${Build.MANUFACTURER} ${Build.MODEL}")
        // A tab that was opened by another app is not opened again when Android brings Lys back.
        about.put("url", if (saved == null) addressOf(intent) else "")
        filterWorkers()
        run(Core.start(about.toString()))
        downloads.resume()
        if ((engine.substringBefore('.').toIntOrNull() ?: 0) < OLDEST_ENGINE) {
            AlertDialog.Builder(this).setMessage(text("engine_old")).setPositiveButton(text("close"), null).show()
        }
    }

    override fun onNewIntent(new: Intent) {
        super.onNewIntent(new)
        val url = addressOf(new)
        if (url.isNotEmpty()) {
            look.closeAll()
            send("outside", "url" to url)
        }
    }

    /** The address in a link, or in a text that another app shares. */
    private fun addressOf(i: Intent): String {
        val text = if (i.action == Intent.ACTION_SEND) i.getStringExtra(Intent.EXTRA_TEXT) else i.dataString
        return Regex("https?://\\S+", RegexOption.IGNORE_CASE).find(text.orEmpty())?.value.orEmpty()
    }

    override fun onStop() {
        super.onStop()
        send("save")
        CookieManager.getInstance().flush()
    }

    override fun onDestroy() {
        super.onDestroy()
        later.removeCallbacksAndMessages(null)
        pages.values.forEach { it.close() }
        pages.clear()
    }

    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        @Suppress("DEPRECATION")
        if (level == TRIM_MEMORY_RUNNING_CRITICAL || level >= TRIM_MEMORY_MODERATE) send("narrow")
    }

    override fun onConfigurationChanged(new: Configuration) {
        super.onConfigurationChanged(new)
        send("dark", "dark" to isNight(new))
        look.resize()
    }

    private fun isNight(c: Configuration) =
        c.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES

    @Deprecated("The new way does not know about the panels")
    @Suppress("DEPRECATION")
    override fun onBackPressed() {
        val page = active
        when {
            look.closeOne() -> {}
            !state.isNull("find") -> command("find_close")
            page?.canGoBack == true -> page.back()
            // What a site has opened, and the pages of Lys except the first one.
            page != null && (page.number >= FIRST_OF_SITES || page.own !in listOf(null, "home")) -> command("close")
            else -> moveTaskToBack(true)
        }
    }

    // Between the library and the app

    fun send(what: String, vararg values: Pair<String, Any?>) {
        val event = JSONObject().put("is", what)
        for ((name, value) in values) event.put(name, if (value is List<*>) JSONArray(value) else value)
        run(Core.send(event.toString()))
    }

    fun command(name: String) = send("command", "name" to name)

    fun said(page: Page, name: String, text: String) {
        if (page.number == SIDE) look.sideSaid(JSONObject(text).optString("key"))
        send("said", "page" to page.number, "name" to name, "text" to text)
    }

    /** Follows orders. Those that come from an order wait for the end of the first ones. */
    fun run(list: String) {
        val v = JSONArray(list)
        for (i in 0 until v.length()) orders.add(v.getJSONObject(i))
        if (isFollowing) return
        isFollowing = true
        try {
            while (true) follow(orders.removeFirstOrNull() ?: break)
        } finally {
            isFollowing = false
        }
    }

    private fun follow(o: JSONObject) {
        val number = o.optInt("page")
        val page = pages[number]
        val name = if (o.isNull("own")) null else o.optString("own")
        when (o.getString("do")) {
            "create" -> {
                val new = Page(this, number, o.optBoolean("private") && canBePrivate)
                pages[number] = new
                val (url, bundle) = kept.remove(number) ?: ("" to null)
                if (bundle != null && name == null && url == o.getString("url")) new.restore(bundle, url)
                else new.open(o.getString("url"), name)
            }
            "load" -> page?.open(o.getString("url"), name)
            "drop" -> drop(number)
            "rest" -> {
                page?.keep()?.let { kept[number] = page.url to it }
                drop(number)
            }
            "show" -> look.show(page)
            "back" -> page?.back()
            "forward" -> page?.forward()
            "reload" -> page?.reload()
            "reload_fresh" -> page?.reload(fresh = true)
            "stop" -> page?.view?.stopLoading()
            "print" -> page?.view?.let(::print)
            "zoom" -> page?.zoom(o.getInt("by"))
            "find" -> page?.view?.let {
                when (val words = o.get("words")) {
                    is Boolean -> it.findNext(words)
                    "" -> it.clearMatches()
                    else -> it.findAllAsync(words.toString())
                }
            }
            "tell" -> page?.tell(o.getJSONObject("values").toString())
            "answer" -> asks.answer(o.getInt("number"), o.getBoolean("yes"))
            "state" -> {
                state = o.getJSONObject("state")
                look.refresh()
            }
            "strings" -> {
                texts = JSONObject(Core.strings())
                look.label()
            }
            "later" -> later.postDelayed({ send(o.getString("event")) }, o.getLong("wait"))
            "follow" -> {
                rules = Rules(o.getBoolean("gpc"), o.getBoolean("force_dark"))
                pages.values.forEach { it.follow() }
            }
            "forget_scripts" -> page?.forgetScripts()
            "clear_sites" -> if (o.getBoolean("all")) clearSites() else clearSites(o.getJSONArray("origins"))
            "clear_cache" -> (pages[SIDE]?.view ?: WebView(this)).clearCache(true)
            "download" -> downloads.start(page, o.getString("url"), null, null, null)
            "cancel_download" -> downloads.cancel(o.getInt("number"))
            "open_file" -> downloads.open(o.getString("path"))
            "open_downloads" -> downloads.openList()
            "copy" -> copy(o.getString("text"))
            "write_address" -> look.writeAddress()
            "focus_side" -> look.focusSide()
            "save_file" -> {
                val v = o.getJSONObject("value")
                downloads.save(v.getString("name"), v.getString("type"), v.getString("text").toByteArray())
            }
            "make_default" -> askDefault()
            "restart" -> {
                startActivity(Intent.makeRestartActivityTask(componentName))
                Runtime.getRuntime().exit(0)
            }
        }
    }

    fun text(name: String): String = texts.optString(name, name)

    // Pages

    fun newPage(isPrivate: Boolean): Page {
        val page = Page(this, nextPage++, isPrivate)
        pages[page.number] = page
        return page
    }

    /** The web view of a page is new. */
    fun placed(page: Page) {
        if (page.number == SIDE) look.placeSide(page) else if (page === look.shown) look.show(page)
    }

    fun refreshError() = look.refreshError()

    fun refreshProgress(page: Page) = look.refreshProgress(page)

    private fun drop(number: Int) {
        val page = pages.remove(number) ?: return
        page.close()
        if (page.isPrivate && pages.values.none { it.isPrivate }) {
            // The last one takes everything with it.
            val profile = privateProfile()
            profile.cookieManager.removeAllCookies(null)
            profile.webStorage.deleteAllData()
            profile.geolocationPermissions.clearAll()
        }
    }

    fun privateProfile(): Profile = ProfileStore.getInstance().getOrCreateProfile(Page.PRIVATE)

    /** What private tabs left if Android stopped Lys. It can only go before it is used. */
    private fun forgetPrivate() {
        if (!canBePrivate) return
        try {
            ProfileStore.getInstance().deleteProfile(Page.PRIVATE)
        } catch (e: IllegalStateException) {
            privateProfile().cookieManager.removeAllCookies(null)
            privateProfile().webStorage.deleteAllData()
        }
    }

    /** What sites do on their own, without a page. */
    private fun filterWorkers() {
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.SERVICE_WORKER_BASIC_USAGE)) return
        ServiceWorkerControllerCompat.getInstance().setServiceWorkerClient(object : ServiceWorkerClientCompat() {
            override fun shouldInterceptRequest(request: android.webkit.WebResourceRequest):
                android.webkit.WebResourceResponse? {
                val headers = request.requestHeaders
                val site = headers["Referer"] ?: headers["Origin"] ?: return null
                val found = Core.check(request.url.toString(), site, headers["Accept"].orEmpty())
                return if (found == null) null else Page.nothing(403)
            }
        })
    }

    private fun clearSites() {
        CookieManager.getInstance().removeAllCookies(null)
        CookieManager.getInstance().flush()
        WebStorage.getInstance().deleteAllData()
    }

    /** Only what some sites have left. The names of cookies are known, but not where they were made. */
    private fun clearSites(origins: JSONArray) {
        val cookies = CookieManager.getInstance()
        for (i in 0 until origins.length()) {
            val origin = origins.getString(i)
            WebStorage.getInstance().deleteOrigin(origin)
            val host = Uri.parse(origin).host ?: continue
            val names = cookies.getCookie(origin).orEmpty().split(';').map { it.substringBefore('=').trim() }
            val parts = host.split('.')
            val domains = (0..maxOf(0, parts.size - 2)).map { parts.drop(it).joinToString(".") }
            for (name in names.filter { it.isNotEmpty() }) {
                val over = "$name=; Max-Age=0; Path=/; Secure"
                cookies.setCookie(origin, over)
                domains.forEach { cookies.setCookie(origin, "$over; Domain=$it") }
            }
        }
        cookies.flush()
    }

    // What pages of Lys show

    fun pageIcons(): InputStream = assets.open("icons.ttf")

    fun siteIcon(name: String): InputStream? {
        if (!Regex("[0-9a-f]+\\.png").matches(name)) return null
        return File(folder, "icons/$name").takeIf { it.isFile }?.inputStream()
    }

    // The rest of the phone

    fun isOnline(): Boolean {
        val m = getSystemService(ConnectivityManager::class.java)
        return m.getNetworkCapabilities(m.activeNetwork)
            ?.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET) == true
    }

    fun say(text: String) = Toast.makeText(this, text, Toast.LENGTH_SHORT).show()

    fun copy(text: String) {
        getSystemService(ClipboardManager::class.java).setPrimaryClip(ClipData.newPlainText("", text))
        // Newer versions of Android say it by themselves.
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) say(text("copied"))
    }

    fun share(url: String) {
        val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, url)
        startActivity(Intent.createChooser(send, null))
    }

    /** A link that is not for a browser, such as a phone number. The user decides. */
    fun openOutside(page: Page, address: String) {
        val intent = try {
            Intent.parseUri(address, Intent.URI_INTENT_SCHEME)
        } catch (e: java.net.URISyntaxException) {
            return
        }
        // A site can only ask for what is open to the web, in no app in particular.
        intent.addCategory(Intent.CATEGORY_BROWSABLE)
        intent.component = null
        intent.selector = null
        intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        val scheme = intent.scheme?.lowercase()
        if (scheme in listOf("file", "content", "javascript", "data", "lys")) return
        val other = intent.getStringExtra("browser_fallback_url")?.takeIf { it.startsWith("https://") }
        intent.replaceExtras(null as Bundle?)
        val fail = { if (other != null) page.view?.loadUrl(other) ?: Unit else say(text("open_failed")) }
        AlertDialog.Builder(this).setMessage(text("other_app")).setNegativeButton(text("cancel"), null)
            .setPositiveButton(text("open")) { _, _ ->
                try {
                    startActivity(intent)
                } catch (e: ActivityNotFoundException) {
                    fail()
                } catch (e: SecurityException) {
                    fail()
                }
            }.show()
    }

    private fun print(v: WebView) {
        val name = v.title.orEmpty().ifEmpty { "Lys" }
        getSystemService(PrintManager::class.java)
            .print(name, v.createPrintDocumentAdapter(name), PrintAttributes.Builder().build())
    }

    private fun askDefault() {
        val roles = getSystemService(RoleManager::class.java)
        if (roles.isRoleAvailable(RoleManager.ROLE_BROWSER) && !roles.isRoleHeld(RoleManager.ROLE_BROWSER)) {
            startActivityForResult(roles.createRequestRoleIntent(RoleManager.ROLE_BROWSER), ASK_ROLE)
        } else {
            startActivity(Intent(android.provider.Settings.ACTION_MANAGE_DEFAULT_APPS_SETTINGS))
        }
    }

    fun askName(host: String, handler: HttpAuthHandler) {
        val space = look.dp(20)
        val name = EditText(this).apply { hint = text("user_name"); isSingleLine = true }
        val password = EditText(this).apply {
            hint = text("password")
            inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD
        }
        val fields = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setPadding(space, look.dp(8), space, 0)
            addView(name)
            addView(password)
        }
        AlertDialog.Builder(this).setMessage(text("site_sign_in").replace("{0}", host)).setView(fields)
            .setPositiveButton(text("open")) { _, _ -> handler.proceed(name.text.toString(), password.text.toString()) }
            .setNegativeButton(text("cancel")) { _, _ -> handler.cancel() }
            .setOnCancelListener { handler.cancel() }.show()
    }

    fun chooseFiles(answer: ValueCallback<Array<Uri>>, params: WebChromeClient.FileChooserParams): Boolean {
        files?.onReceiveValue(null)
        files = answer
        val intent = params.createIntent()
        if (params.mode == WebChromeClient.FileChooserParams.MODE_OPEN_MULTIPLE) {
            intent.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
        }
        return try {
            startActivityForResult(intent, ASK_FILES)
            true
        } catch (e: ActivityNotFoundException) {
            files = null
            false
        }
    }

    @Deprecated("The new way needs a library")
    override fun onActivityResult(request: Int, result: Int, data: Intent?) {
        if (request != ASK_FILES) return
        val many = data?.clipData?.takeIf { result == RESULT_OK }
        files?.onReceiveValue(
            if (many != null) Array(many.itemCount) { many.getItemAt(it).uri }
            else WebChromeClient.FileChooserParams.parseResult(result, data)
        )
        files = null
    }

    override fun onRequestPermissionsResult(request: Int, names: Array<String>, results: IntArray) =
        asks.answered(request)

    fun fillScreen(view: View, callback: WebChromeClient.CustomViewCallback) = look.fillScreen(view, callback)

    fun leaveFullScreen() = look.leaveFullScreen()

    fun showLinkMenu(page: Page, v: WebView): Boolean = look.showLinkMenu(page, v)

    fun hideKeyboard() {
        root.windowInsetsController?.hide(WindowInsets.Type.ime())
    }

    fun showKeyboard(v: View) {
        v.requestFocus()
        v.post { getSystemService(InputMethodManager::class.java).showSoftInput(v, 0) }
    }

    companion object {
        /** The page with the tabs. */
        const val SIDE = -1

        /** Numbers of the pages that sites open. The library gives small ones to the others. */
        const val FIRST_OF_SITES = 1_000_000_000

        /** The pages of Lys need its colors. */
        private const val OLDEST_ENGINE = 123
        private const val ASK_FILES = 1
        private const val ASK_ROLE = 2
    }
}
