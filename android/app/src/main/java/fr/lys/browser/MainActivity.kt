package fr.lys.browser

import android.app.Activity
import android.app.AlertDialog
import android.app.PictureInPictureParams
import android.app.role.RoleManager
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.content.pm.ShortcutInfo
import android.content.pm.ShortcutManager
import android.content.res.Configuration
import android.graphics.Bitmap
import android.graphics.ImageDecoder
import android.graphics.Rect
import android.graphics.drawable.Icon
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.PersistableBundle
import android.print.PrintAttributes
import android.print.PrintManager
import android.text.InputType
import android.util.Rational
import android.view.PixelCopy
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
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import java.io.InputStream
import java.text.SimpleDateFormat
import java.util.Date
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
    lateinit var voices: Voices
        private set
    private lateinit var secrets: Secrets
    private lateinit var updates: Updates
    val colors get() = look.colors
    var rules = Rules(gpc = false, float = false, cookies = false, script = "")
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

    /** What a file is chosen for. */
    private var picking = ""

    /** Another screen that belongs to Lys is over it, such as the choice of a file. */
    private var isAsking = false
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
        voices = Voices(this)
        secrets = Secrets(this)
        updates = Updates(this)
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
        about.put("lock", secrets.hasLock)
        filterWorkers()
        secrets.key()?.let(Core::key)
        Core.listener = { event -> runOnUiThread { if (!isDestroyed) run(Core.send(event)) } }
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
        if (!isAsking) send("hidden")
        CookieManager.getInstance().flush()
    }

    override fun onStart() {
        super.onStart()
        isAsking = false
    }

    /** A film that fills the screen goes on in a small window. */
    override fun onUserLeaveHint() {
        super.onUserLeaveHint()
        if (rules.float && look.isFull && !isAsking) float()
    }

    fun float() {
        if (!look.isFull) return
        val v = look.root
        val ratio = Rational(v.width.coerceAtLeast(1), v.height.coerceAtLeast(1))
        // Android refuses what is too long.
        val shape = if (ratio.toFloat() in 0.42f..2.38f) ratio else Rational(16, 9)
        try {
            enterPictureInPictureMode(PictureInPictureParams.Builder().setAspectRatio(shape).build())
        } catch (e: IllegalStateException) {
            say(text("no_video"))
        }
    }

    override fun onDestroy() {
        super.onDestroy()
        Core.listener = null
        voices.close()
        updates.close()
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
            page != null && (page.number >= FIRST_OF_SITES || page.own !in listOf(null, "home")) -> send("leave")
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
                val isPrivate = o.optBoolean("private") && canBePrivate
                val profile = if (isPrivate) Page.PRIVATE else if (canBePrivate) o.optString("profile") else ""
                val new = Page(this, number, isPrivate, profile)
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
            "zoom" -> send("zoom", "by" to o.getInt("by"))
            "settle" -> page?.settle(o.getInt("zoom"), o.optBoolean("dark"))
            "script" -> page?.run(o.getString("code"), o.optString("answer").ifEmpty { null })
            "say" -> say(o.getString("text"))
            "accounts" -> look.showAccounts(number, o.getString("title"), o.getJSONArray("list"))
            "qr" -> look.showCode(o.getInt("side"), o.getString("dark"), o.getString("title"))
            "verify" -> {
                val what = o.getString("what")
                isAsking = true
                secrets.verify(o.getString("title")) { ok ->
                    isAsking = false
                    send("verified", "what" to what, "ok" to (ok ?: JSONObject.NULL))
                }
            }
            "pick" -> pick(o.getString("what"), o.getString("kind"))
            "install" -> updates.install(o.getString("url"), o.getString("version"))
            "check_later" -> checkLater()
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
                rules = Rules(o.getBoolean("gpc"), o.getBoolean("float"), o.getBoolean("cookies"), o.getString("script"))
                pages.values.forEach { it.follow() }
            }
            "forget_scripts" -> page?.forgetScripts()
            "clear_sites" -> if (o.getBoolean("all")) clearSites() else clearSites(o.getJSONArray("origins"))
            "clear_cache" -> (pages[SIDE]?.view ?: WebView(this)).clearCache(true)
            "download" -> downloads.start(page, o.getString("url"), null, null, null)
            "cancel_download" -> downloads.cancel(o.getInt("number"))
            "open_file" -> downloads.open(o.getString("path"))
            "open_downloads" -> downloads.openList()
            "copy" -> copy(o.getString("text"), o.optBoolean("secret"))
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

    /** For what a page opens, which goes on with its accounts. */
    fun newPage(from: Page): Page {
        val page = Page(this, nextPage++, from.isPrivate, from.profile)
        pages[page.number] = page
        return page
    }

    /** The web view of a page is new. */
    fun placed(page: Page) {
        if (page.number == Page.TRANSLATOR) look.placeAside(page)
        else if (page.number == SIDE) look.placeSide(page) else if (page === look.shown) look.show(page)
    }

    fun refreshError() = look.refreshError()

    fun refreshProgress(page: Page) = look.refreshProgress(page)

    private fun drop(number: Int) {
        val page = pages.remove(number) ?: return
        page.close()
        if (page.isPrivate && pages.values.none { it.isPrivate }) {
            // The last one takes everything with it.
            empty(profile(Page.PRIVATE))
        }
    }

    /** Cookies and accounts of their own. */
    fun profile(name: String): Profile = ProfileStore.getInstance().getOrCreateProfile(name)

    private fun profiles(): List<Profile> =
        if (canBePrivate) ProfileStore.getInstance().allProfileNames.map(::profile) else emptyList()

    private fun empty(p: Profile) {
        p.cookieManager.removeAllCookies(null)
        p.webStorage.deleteAllData()
        p.geolocationPermissions.clearAll()
    }

    /** What private tabs left if Android stopped Lys. It can only go before it is used. */
    private fun forgetPrivate() {
        if (!canBePrivate) return
        try {
            ProfileStore.getInstance().deleteProfile(Page.PRIVATE)
        } catch (e: IllegalStateException) {
            empty(profile(Page.PRIVATE))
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
        profiles().forEach(::empty)
    }

    /** Only what some sites have left. The names of cookies are known, but not where they were made. */
    private fun clearSites(origins: JSONArray) {
        clearSites(origins, CookieManager.getInstance(), WebStorage.getInstance())
        profiles().forEach { clearSites(origins, it.cookieManager, it.webStorage) }
    }

    private fun clearSites(origins: JSONArray, cookies: CookieManager, storage: WebStorage) {
        for (i in 0 until origins.length()) {
            val origin = origins.getString(i)
            storage.deleteOrigin(origin)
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

    fun homePicture(): InputStream? = File(folder, "home.jpg").takeIf { it.isFile }?.inputStream()

    /** Files of the engine that translates. */
    fun translation(name: String): InputStream? {
        if (!Regex("[\\w-]+(/[\\w-]+)?").matches(name)) return null
        return File(folder, "translate/$name").takeIf { it.isFile }?.inputStream()
    }

    // The rest of the phone

    fun isOnline(): Boolean {
        val m = getSystemService(ConnectivityManager::class.java)
        return m.getNetworkCapabilities(m.activeNetwork)
            ?.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET) == true
    }

    fun say(text: String) = Toast.makeText(this, text, Toast.LENGTH_SHORT).show()

    fun copy(text: String, isSecret: Boolean = false) {
        val clip = ClipData.newPlainText("", text)
        // The phone does not show it, nor keep it with the rest.
        if (isSecret) {
            clip.description.extras = PersistableBundle().apply { putBoolean("android.content.extra.IS_SENSITIVE", true) }
        }
        getSystemService(ClipboardManager::class.java).setPrimaryClip(clip)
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

    /** Puts a site beside the apps of the phone. */
    fun installSite() {
        val url = state.optString("address")
        val shortcuts = getSystemService(ShortcutManager::class.java)
        if (url.isEmpty() || !shortcuts.isRequestPinShortcutSupported) return say(text("install_failed"))
        val name = state.optString("title").ifEmpty { state.optString("site") }
        val picture = active?.view?.favicon
        val icon =
            if (picture != null && picture.width >= 48) Icon.createWithBitmap(picture)
            else Icon.createWithResource(this, R.mipmap.icon)
        val open = Intent(Intent.ACTION_VIEW, Uri.parse(url), this, MainActivity::class.java)
        val about = ShortcutInfo.Builder(this, url).setShortLabel(name.take(40)).setIcon(icon).setIntent(open).build()
        shortcuts.requestPinShortcut(about, null)
    }

    /** Saves what the page shows. */
    fun shoot() {
        val v = active?.view?.takeIf { it.width > 0 && it.height > 0 } ?: return
        val at = IntArray(2).also(v::getLocationInWindow)
        val picture = Bitmap.createBitmap(v.width, v.height, Bitmap.Config.ARGB_8888)
        val place = Rect(at[0], at[1], at[0] + v.width, at[1] + v.height)
        PixelCopy.request(window, place, picture, { result ->
            if (result != PixelCopy.SUCCESS) return@request say(text("shoot_failed"))
            val out = ByteArrayOutputStream()
            picture.compress(Bitmap.CompressFormat.PNG, 100, out)
            val time = SimpleDateFormat("yyyy-MM-dd HHmmss", Locale.ROOT).format(Date())
            downloads.save("Lys $time.png", "image/png", out.toByteArray())
        }, later)
    }

    /** Once a day, and not while the first page opens. */
    private fun checkLater() {
        val saved = getSharedPreferences("lys", MODE_PRIVATE)
        val now = System.currentTimeMillis()
        if (now - saved.getLong("checked", 0) < 86_400_000) return
        later.postDelayed({
            saved.edit().putLong("checked", now).apply()
            send("check_update")
        }, 15_000)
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
            isAsking = true
            startActivityForResult(intent, ASK_FILES)
            true
        } catch (e: ActivityNotFoundException) {
            files = null
            false
        }
    }

    private fun pick(what: String, kind: String) {
        picking = what
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).setType(kind).addCategory(Intent.CATEGORY_OPENABLE)
        // Some apps do not know what kind of text a list of passwords is.
        if (what == "passwords") intent.setType("*/*")
        try {
            isAsking = true
            startActivityForResult(intent, ASK_PICK)
        } catch (e: ActivityNotFoundException) {
            say(text("open_failed"))
        }
    }

    private fun picked(uri: Uri) {
        if (picking == "passwords") {
            val bytes = try {
                contentResolver.openInputStream(uri)?.use { it.readBytes() }?.takeIf { it.size < 20_000_000 }
            } catch (e: IOException) {
                null
            }
            return send("file", "what" to "passwords", "text" to bytes?.toString(Charsets.UTF_8).orEmpty())
        }
        val ok = try {
            val picture = ImageDecoder.decodeBitmap(ImageDecoder.createSource(contentResolver, uri)) { d, about, _ ->
                val most = maxOf(about.size.width, about.size.height)
                if (most > 2048) d.setTargetSize(about.size.width * 2048 / most, about.size.height * 2048 / most)
                d.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
            }
            File(folder, "home.jpg").outputStream().use { picture.compress(Bitmap.CompressFormat.JPEG, 88, it) }
        } catch (e: IOException) {
            false
        }
        send("file", "what" to "picture", "ok" to ok)
    }

    @Deprecated("The new way needs a library")
    override fun onActivityResult(request: Int, result: Int, data: Intent?) {
        if (request == ASK_PICK) data?.data?.takeIf { result == RESULT_OK }?.let(::picked)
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
        private const val ASK_PICK = 3
    }
}
