package fr.lys.browser

import android.annotation.SuppressLint
import android.content.pm.ActivityInfo
import android.content.res.ColorStateList
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.text.Editable
import android.text.InputType
import android.text.TextUtils
import android.text.TextWatcher
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.inputmethod.EditorInfo
import android.webkit.WebChromeClient
import android.webkit.WebView
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import java.util.concurrent.Executors
import org.json.JSONArray
import org.json.JSONObject

class Colors(o: JSONObject?, val isDark: Boolean) {
    private val read = { name: String, usual: String -> o?.optLong(name)?.toInt() ?: Color.parseColor(usual) }
    val base = read("base", "#211B1B")
    val field = read("field", "#2E2727")
    val raised = read("raised", "#3A3131")
    val ink = read("ink", "#F2EDED")
    val muted = read("muted", "#B5A9A9")
    val accent = read("accent", "#F0779A")
}

/** What is around the page: the address on top, the buttons at the bottom, and the panels that open over them. */
@SuppressLint("SetTextI18n")
class Look(private val app: MainActivity) {
    var colors = Colors(null, true)
        private set
    private val signs: Typeface = Typeface.createFromAsset(app.assets, "icons.ttf")

    /** Paints the parts again when the colors change. */
    private val painters = ArrayList<() -> Unit>()

    /** Texts that change with the language. */
    private val labels = ArrayList<() -> Unit>()

    val root = FrameLayout(app)
    private val column = column()
    private val pages = FrameLayout(app)
    private val shield = sign(SHIELD, "blocked_here") { app.command("allow") }
    private val count = words(11f)
    private val address = words(15f)
    private val reload = sign(RELOAD, "reload") { app.command("reload") }
    private val bar = Progress()
    private val back = sign(BACK, "go_back") { app.onBackPressed() }
    private val forward = sign(FORWARD, "go_forward") { app.command("forward") }
    private val fresh = sign(PLUS, "new_tab") { app.command("new") }
    private val tabs = words(13f)
    private val more = sign(MORE, "menu") { showMenu() }
    private lateinit var top: View
    private lateinit var bottom: View

    private val strip = row()
    private val asked = words(14f)
    private val yes = choice { app.command("yes") }
    private val no = choice { app.command("no") }

    private val finder = row()
    private val sought = field("find_placeholder", EditorInfo.IME_ACTION_SEARCH)
    private val found = words(13f)

    private val failure = column()
    private val why = words(20f)
    private val about = words(15f)
    private val again = choice { app.active?.reload() }

    private val scrim = View(app)
    private val side = FrameLayout(app)
    private val sheet = ScrollView(app)
    private val editor = column()
    private val typed = field("search_placeholder", EditorInfo.IME_ACTION_GO)
    private val matches = column()

    private var full: Pair<View, WebChromeClient.CustomViewCallback>? = null
    var shown: Page? = null
        private set
    private var isTyping = false

    // Small parts

    fun dp(n: Int) = (n * app.resources.displayMetrics.density + 0.5f).toInt()

    private fun column() = LinearLayout(app).apply { orientation = LinearLayout.VERTICAL }

    private fun row() = LinearLayout(app).apply {
        gravity = Gravity.CENTER_VERTICAL
        setPadding(dp(6), 0, dp(6), 0)
    }

    private fun words(size: Float) = TextView(app).apply {
        textSize = size
        isSingleLine = true
        ellipsize = TextUtils.TruncateAt.END
        painters.add { setTextColor(colors.ink) }
    }

    private fun shape(color: Int, corner: Int) = GradientDrawable().apply {
        setColor(color)
        cornerRadius = dp(corner).toFloat()
    }

    /** With a wave under the finger. */
    private fun pressed(color: Int, corner: Int) =
        RippleDrawable(ColorStateList.valueOf(colors.muted and 0x44FFFFFF), shape(color, corner), shape(-1, corner))

    private fun sign(glyph: String, name: String, press: () -> Unit) = TextView(app).apply {
        text = glyph
        textSize = 20f
        typeface = signs
        gravity = Gravity.CENTER
        minWidth = dp(44)
        minHeight = dp(44)
        setOnClickListener { press() }
        labels.add {
            contentDescription = app.text(name)
            tooltipText = app.text(name)
        }
        painters.add {
            setTextColor(colors.ink)
            background = pressed(Color.TRANSPARENT, 22)
        }
    }

    private fun choice(press: () -> Unit) = words(14f).apply {
        gravity = Gravity.CENTER
        setPadding(dp(14), 0, dp(14), 0)
        minHeight = dp(40)
        setOnClickListener { press() }
        painters.add { background = pressed(colors.raised, 12) }
    }

    private fun field(name: String, action: Int) = EditText(app).apply {
        textSize = 16f
        isSingleLine = true
        setPadding(dp(14), 0, dp(14), 0)
        inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI
        imeOptions = action or EditorInfo.IME_FLAG_NO_EXTRACT_UI or EditorInfo.IME_FLAG_NO_FULLSCREEN
        labels.add { hint = app.text(name) }
        painters.add {
            setTextColor(colors.ink)
            setHintTextColor(colors.muted)
            background = shape(colors.field, 14)
        }
    }

    private fun fill(weight: Float = 1f) = LinearLayout.LayoutParams(0, WRAP_CONTENT, weight)

    private fun whole(height: Int = WRAP_CONTENT) = LinearLayout.LayoutParams(MATCH_PARENT, height)

    private fun visible(v: View, on: Boolean) {
        v.visibility = if (on) View.VISIBLE else View.GONE
    }

    private fun typing(f: EditText, change: (String) -> Unit) = f.addTextChangedListener(object : TextWatcher {
        override fun beforeTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
        override fun onTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
        override fun afterTextChanged(s: Editable) = change(s.toString())
    })

    /** How much of the page has come. */
    private inner class Progress : View(app) {
        private val paint = Paint()
        var part = 0
            set(v) {
                field = v
                invalidate()
            }

        override fun onDraw(c: Canvas) {
            if (part !in 1..99) return
            paint.color = colors.accent
            val end = width * part / 100f
            if (layoutDirection == LAYOUT_DIRECTION_RTL) c.drawRect(width - end, 0f, width.toFloat(), height.toFloat(), paint)
            else c.drawRect(0f, 0f, end, height.toFloat(), paint)
        }
    }

    init {
        buildBars()
        buildPanels()
        root.addView(column)
        root.addView(scrim)
        root.addView(side, FrameLayout.LayoutParams(dp(320), MATCH_PARENT, Gravity.START))
        root.addView(sheet, FrameLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT, Gravity.BOTTOM))
        root.addView(editor)
        for (v in listOf(scrim, side, sheet, editor)) visible(v, false)
        painters.add {
            root.setBackgroundColor(colors.base)
            column.setBackgroundColor(colors.base)
            pages.setBackgroundColor(colors.base)
            side.setBackgroundColor(colors.base)
            editor.setBackgroundColor(colors.base)
            failure.setBackgroundColor(colors.base)
        }
        // What the window needs before it has colors and insets.
        app.window.decorView
        app.window.setDecorFitsSystemWindows(false)
        app.window.isNavigationBarContrastEnforced = false
        root.setOnApplyWindowInsetsListener { _, insets ->
            val kinds = WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout()
            val edges = insets.getInsets(kinds)
            val keyboard = insets.getInsets(WindowInsets.Type.ime()).bottom
            val low = maxOf(edges.bottom, keyboard)
            for (v in listOf(column, side, editor)) v.setPadding(edges.left, edges.top, edges.right, low)
            sheet.setPadding(edges.left, 0, edges.right, low)
            (sheet.layoutParams as FrameLayout.LayoutParams).topMargin = edges.top + dp(24)
            // The keyboard leaves little room.
            visible(bottom, keyboard == 0)
            WindowInsets.CONSUMED
        }
        paint()
    }

    private fun buildBars() {
        val line = row()
        val inside = row().apply { setPadding(dp(2), 0, dp(2), 0) }
        painters.add { inside.background = shape(colors.field, 14) }
        address.setPadding(dp(8), dp(12), dp(8), dp(12))
        address.setOnClickListener { writeAddress() }
        address.setOnLongClickListener {
            val url = app.state.optString("address")
            if (url.isNotEmpty()) app.copy(url)
            url.isNotEmpty()
        }
        shield.textSize = 17f
        shield.minWidth = dp(36)
        reload.textSize = 17f
        inside.addView(shield)
        inside.addView(count)
        inside.addView(address, fill())
        inside.addView(reload)
        line.setPadding(dp(8), dp(6), dp(8), dp(6))
        line.addView(inside, fill())
        top = line

        strip.addView(asked, fill())
        asked.isSingleLine = false
        asked.maxLines = 3
        asked.setPadding(dp(8), dp(6), dp(8), dp(6))
        strip.addView(no)
        strip.addView(View(app), dp(8), 1)
        strip.addView(yes)
        strip.setPadding(dp(8), dp(4), dp(8), dp(8))

        finder.setPadding(dp(8), dp(2), dp(4), dp(8))
        finder.addView(sought, LinearLayout.LayoutParams(0, dp(42), 1f))
        found.setPadding(dp(10), 0, dp(4), 0)
        finder.addView(found)
        finder.addView(sign(UP, "find_previous") { app.command("find_back") })
        finder.addView(sign(DOWN, "find_next") { app.command("find_next") })
        finder.addView(sign(CROSS, "close") { app.command("find_close") })
        typing(sought) { app.send("find", "text" to it) }
        sought.setOnEditorActionListener { _, _, _ ->
            app.command("find_next")
            app.hideKeyboard()
            true
        }

        val low = row()
        tabs.gravity = Gravity.CENTER
        tabs.typeface = Typeface.DEFAULT_BOLD
        painters.add {
            tabs.background = GradientDrawable().apply {
                setStroke(dp(2), this@Look.colors.ink)
                cornerRadius = dp(7).toFloat()
            }
        }
        val open = FrameLayout(app)
        open.addView(tabs, FrameLayout.LayoutParams(dp(26), dp(26), Gravity.CENTER))
        open.setOnClickListener { openSide() }
        labels.add { open.contentDescription = app.text("tabs") }
        painters.add { open.background = pressed(Color.TRANSPARENT, 22) }
        for (v in listOf(back, forward, fresh, open, more)) low.addView(v, LinearLayout.LayoutParams(0, dp(50), 1f))
        bottom = low

        column.addView(top, whole())
        column.addView(bar, whole(dp(2)))
        column.addView(strip, whole())
        column.addView(finder, whole())
        column.addView(pages, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
        column.addView(bottom, whole())
        visible(strip, false)
        visible(finder, false)
    }

    private fun buildPanels() {
        failure.gravity = Gravity.CENTER
        failure.setPadding(dp(32), 0, dp(32), dp(48))
        failure.isClickable = true
        for (v in listOf(why, about)) {
            v.isSingleLine = false
            v.gravity = Gravity.CENTER
            v.setPadding(0, 0, 0, dp(14))
        }
        painters.add { about.setTextColor(colors.muted) }
        failure.addView(why, whole())
        failure.addView(about, whole())
        failure.addView(again, WRAP_CONTENT, dp(44))

        scrim.setBackgroundColor(0x88000000.toInt())
        scrim.setOnClickListener { closeOne() }
        side.isClickable = true
        painters.add {
            val corner = dp(22).toFloat()
            sheet.background = GradientDrawable().apply {
                setColor(this@Look.colors.field)
                cornerRadii = floatArrayOf(corner, corner, corner, corner, 0f, 0f, 0f, 0f)
            }
        }

        editor.isClickable = true
        val line = row()
        line.setPadding(dp(8), dp(6), dp(4), dp(6))
        line.addView(typed, LinearLayout.LayoutParams(0, dp(46), 1f))
        line.addView(sign(CROSS, "cancel") { closeEditor() })
        editor.addView(line, whole())
        editor.addView(ScrollView(app).apply { addView(matches) }, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
        typing(typed) { if (isTyping) offer(it) }
        typed.setOnEditorActionListener { _, _, _ ->
            go(typed.text.toString())
            true
        }
    }

    // What changes

    fun label() = labels.forEach { it() }

    private fun paint() {
        painters.forEach { it() }
        val c = app.window.insetsController ?: return
        val light = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or
            WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
        c.setSystemBarsAppearance(if (colors.isDark) 0 else light, light)
    }

    fun refresh() {
        val s = app.state
        val new = Colors(s.getJSONObject("colors"), s.getBoolean("dark"))
        val isOther = listOf(Colors::base, Colors::accent, Colors::ink, Colors::field).any { it(new) != it(colors) }
        if (isOther || new.isDark != colors.isDark) {
            colors = new
            paint()
        }
        root.layoutDirection = if (s.getBoolean("rtl")) View.LAYOUT_DIRECTION_RTL else View.LAYOUT_DIRECTION_LTR
        back.text = if (s.getBoolean("rtl")) FORWARD else BACK
        forward.text = if (s.getBoolean("rtl")) BACK else FORWARD

        val isWeb = s.getBoolean("web")
        val own = if (s.isNull("own")) null else s.optString("own")
        val isPrivate = s.optBoolean("private")
        address.text = when {
            isWeb -> s.getString("shown")
            own == "home" || own == null -> app.text("search_placeholder")
            else -> s.optString("title")
        }
        address.setTextColor(if (isWeb) colors.ink else colors.muted)
        // The start of the address is what tells which site it is.
        address.textDirection = if (isWeb) View.TEXT_DIRECTION_LTR else View.TEXT_DIRECTION_LOCALE
        val isBlocking = s.optBoolean("blocking")
        val blocked = s.optInt("blocked")
        shield.text = if (isPrivate) HIDDEN else if (isWeb) SHIELD else SEARCH
        shield.isEnabled = isWeb
        shield.setTextColor(if (isWeb && isBlocking && blocked > 0) colors.accent else colors.muted)
        shield.contentDescription =
            app.text(if (isBlocking) "blocked_here" else "blocker_paused") + if (isBlocking) " : $blocked" else ""
        count.text = if (isBlocking) blocked.toString() else "\u2013"
        count.setTextColor(shield.currentTextColor)
        visible(count, isWeb)
        reload.text = if (s.optBoolean("loading")) CROSS else RELOAD
        visible(reload, isWeb)
        enable(back, s.optBoolean("back"))
        enable(forward, s.optBoolean("forward"))
        val n = s.getInt("tabs")
        tabs.text = if (n > 99) "\u221E" else n.toString()

        val ask = s.optJSONObject("strip")
        visible(strip, ask != null)
        if (ask != null) {
            asked.text = ask.getString("text")
            yes.text = ask.getString("yes")
            no.text = ask.getString("no")
        }
        val isFinding = !s.isNull("find") && s.has("find")
        if (isFinding && finder.visibility != View.VISIBLE) {
            visible(finder, true)
            sought.setText("")
            app.showKeyboard(sought)
        } else if (!isFinding && finder.visibility == View.VISIBLE) {
            visible(finder, false)
            app.hideKeyboard()
        }
        found.text = s.optString("find", "")
        refreshError()
    }

    private fun enable(v: View, on: Boolean) {
        v.isEnabled = on
        v.alpha = if (on) 1f else 0.35f
    }

    fun refreshProgress(page: Page) {
        if (page === shown) bar.part = page.progress
    }

    /** Only one page is seen at a time. */
    fun show(page: Page?) {
        shown = page
        pages.removeAllViews()
        val v = page?.view ?: return
        (v.parent as? ViewGroup)?.removeView(v)
        pages.addView(v, MATCH_PARENT, MATCH_PARENT)
        bar.part = if (page.own == null) page.progress else 0
        refreshError()
    }

    fun refreshError() {
        val page = shown
        val kind = page?.error
        // That of the engine is behind.
        page?.view?.visibility = if (kind == null) View.VISIBLE else View.INVISIBLE
        if (kind == null) return pages.removeView(failure)
        val site = android.net.Uri.parse(page.url).host.orEmpty()
        why.text = app.text(if (kind == "certificate") "connection_bad_certificate" else "error_$kind")
        about.text = if (kind == "certificate") site else app.text("error_${kind}_text").replace("{0}", site)
        again.text = app.text("error_again")
        if (failure.parent == null) pages.addView(failure, MATCH_PARENT, MATCH_PARENT)
    }

    fun resize() = root.requestApplyInsets()

    // The tabs, at the side

    fun placeSide(page: Page) {
        side.removeAllViews()
        page.view?.let { side.addView(it, MATCH_PARENT, MATCH_PARENT) }
    }

    private fun openSide() {
        app.hideKeyboard()
        side.layoutParams.width = minOf(dp(340), root.width * 88 / 100)
        visible(scrim, true)
        visible(side, true)
        val way = if (root.layoutDirection == View.LAYOUT_DIRECTION_RTL) 1f else -1f
        side.translationX = way * side.layoutParams.width
        side.animate().translationX(0f).setDuration(180).start()
    }

    private fun closeSide() {
        visible(side, false)
        visible(scrim, false)
        app.hideKeyboard()
    }

    /** What goes to a page closes the list of tabs. */
    fun sideSaid(key: String) {
        if (key in listOf("new", "show", "page", "settings", "reopen", "new_in", "duplicate")) closeSide()
    }

    fun focusSide() {
        (side.getChildAt(0) ?: return).let(app::showKeyboard)
    }

    // Menus, from the bottom

    private class Entry(val glyph: String, val name: String, val press: () -> Unit)

    private fun openSheet(title: String?, entries: List<Entry?>, quick: List<Entry> = emptyList()) {
        app.hideKeyboard()
        val list = column()
        list.setPadding(dp(8), dp(12), dp(8), dp(12))
        if (title != null) {
            list.addView(TextView(app).apply {
                text = title
                textSize = 13f
                maxLines = 3
                ellipsize = TextUtils.TruncateAt.END
                setTextColor(colors.muted)
                setPadding(dp(14), dp(4), dp(14), dp(10))
            })
        }
        if (quick.isNotEmpty()) {
            val line = row()
            for (e in quick) {
                line.addView(TextView(app).apply {
                    text = e.glyph
                    typeface = signs
                    textSize = 21f
                    gravity = Gravity.CENTER
                    contentDescription = e.name
                    tooltipText = e.name
                    setTextColor(if (e.glyph == STAR_FULL) colors.accent else colors.ink)
                    background = pressed(colors.field, 14)
                    setOnClickListener {
                        closeSheet()
                        e.press()
                    }
                }, LinearLayout.LayoutParams(0, dp(52), 1f))
            }
            list.addView(line, whole())
        }
        for (e in entries) {
            if (e == null) {
                val line = View(app).apply { setBackgroundColor(colors.raised) }
                list.addView(line, whole(dp(1)).apply { setMargins(dp(14), dp(6), dp(14), dp(6)) })
                continue
            }
            val line = row().apply {
                minimumHeight = dp(48)
                setPadding(dp(14), 0, dp(14), 0)
                background = pressed(colors.field, 14)
                contentDescription = e.name
                setOnClickListener {
                    closeSheet()
                    e.press()
                }
            }
            line.addView(TextView(app).apply {
                text = e.glyph
                typeface = signs
                textSize = 19f
                setTextColor(colors.ink)
                importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
            }, dp(38), WRAP_CONTENT)
            line.addView(TextView(app).apply {
                text = e.name
                textSize = 15f
                setTextColor(colors.ink)
            }, fill())
            list.addView(line, whole())
        }
        sheet.removeAllViews()
        sheet.addView(list)
        visible(scrim, true)
        visible(sheet, true)
        sheet.scrollTo(0, 0)
        sheet.translationY = dp(60).toFloat()
        sheet.alpha = 0f
        sheet.animate().translationY(0f).alpha(1f).setDuration(150).start()
    }

    private fun closeSheet() {
        visible(sheet, false)
        visible(scrim, false)
    }

    private fun showMenu() {
        val s = app.state
        val url = s.optString("address")
        val page = app.active
        val command = { glyph: String, text: String, name: String -> Entry(glyph, app.text(text)) { app.command(name) } }
        val quick = ArrayList<Entry>()
        val v = ArrayList<Entry?>()
        if (app.canBePrivate) v.add(Entry(HIDDEN, app.text("private_tab")) { app.send("private") })
        if (s.getBoolean("web") && page != null) {
            val isKept = s.optBoolean("star")
            val star = if (isKept) STAR_FULL else STAR
            quick.add(command(star, if (isKept) "remove_favorite" else "add_favorite", "favorite"))
            val isLater = s.optBoolean("later")
            quick.add(Entry(if (isLater) CHECK else BOOK, app.text(if (isLater) "read_later_remove" else "read_later")) {
                app.send(if (isLater) "unread" else "later")
            })
            quick.add(Entry(SHARE, app.text("share")) { app.share(url) })
            quick.add(command(SEARCH, "find", "find"))
            quick.add(Entry(SMALLER, app.text("zoom_out")) { page.zoom(-1) })
            quick.add(Entry(LARGER, app.text("zoom_in")) { page.zoom(1) })
            val isDesktop = page.isDesktop
            v.add(Entry(if (isDesktop) CHECK else DESKTOP, app.text("desktop_site")) { page.setDesktop(!isDesktop) })
            v.add(command(SHIELD, if (s.optBoolean("blocking")) "allow_site" else "block_site", "allow"))
            v.add(command(PAPER, "print", "print"))
        }
        if (v.isNotEmpty()) v.add(null)
        v.add(command(STAR, "favorites", "favorites"))
        v.add(command(BOOK, "reading", "reading"))
        v.add(command(PAST, "history", "history"))
        v.add(command(ARRIVED, "downloads", "downloads"))
        v.add(command(GEAR, "settings", "settings"))
        openSheet(null, v, quick)
    }

    /** What can be done with the link or the picture under the finger. */
    fun showLinkMenu(page: Page, v: WebView): Boolean {
        val hit = v.hitTestResult
        val isLink = hit.type == WebView.HitTestResult.SRC_ANCHOR_TYPE
        val isPicture = hit.type == WebView.HitTestResult.IMAGE_TYPE
        val isBoth = hit.type == WebView.HitTestResult.SRC_IMAGE_ANCHOR_TYPE
        if (!isLink && !isPicture && !isBoth) return false
        val open = { link: String, picture: String ->
            val entries = ArrayList<Entry?>()
            if (link.startsWith("http")) {
                entries.add(Entry(OPEN, app.text("open_in_new_tab")) {
                    app.send("menu", "name" to "open", "about" to link)
                })
                entries.add(Entry(LINK, app.text("copy_link")) { app.copy(link) })
                entries.add(Entry(SHARE, app.text("share")) { app.share(link) })
            }
            if (picture.isNotEmpty()) {
                if (entries.isNotEmpty()) entries.add(null)
                entries.add(Entry(ARRIVED, app.text("save_picture")) {
                    app.downloads.start(page, picture, v.settings.userAgentString, null, null)
                })
            }
            if (entries.isNotEmpty()) openSheet(link.ifEmpty { picture }.take(300), entries)
        }
        if (isBoth) {
            // The engine only gives the picture. The link comes in a message.
            val answer = Handler(Looper.getMainLooper()) {
                open(it.data.getString("url").orEmpty(), it.data.getString("src") ?: hit.extra.orEmpty())
                true
            }
            v.requestFocusNodeHref(answer.obtainMessage())
        } else if (isLink) open(hit.extra.orEmpty(), "") else open("", hit.extra.orEmpty())
        return true
    }

    // The address

    fun writeAddress() {
        closeSide()
        closeSheet()
        isTyping = false
        typed.setText(app.state.optString("address"))
        isTyping = true
        visible(editor, true)
        typed.selectAll()
        offer("")
        app.showKeyboard(typed)
    }

    private fun closeEditor() {
        isTyping = false
        visible(editor, false)
        app.hideKeyboard()
    }

    private fun go(text: String) {
        if (text.isBlank()) return
        closeEditor()
        app.send("typed", "text" to text)
    }

    private val asking = Executors.newSingleThreadExecutor()
    private val wait = Handler(Looper.getMainLooper())

    private fun offer(text: String) {
        val known = JSONArray(Core.matches(text))
        val list = (0 until known.length()).map { known.getJSONObject(it) }
        fillMatches(list, emptyList())
        wait.removeCallbacksAndMessages(null)
        if (text.isBlank()) return
        wait.postDelayed({
            asking.execute {
                val more = JSONArray(Core.suggest(text))
                val words = (0 until minOf(5, more.length())).map { more.getString(it) }
                app.runOnUiThread { if (isTyping && typed.text.toString() == text) fillMatches(list, words) }
            }
        }, 150)
    }

    private fun fillMatches(known: List<JSONObject>, suggested: List<String>) {
        matches.removeAllViews()
        val add = { glyph: String, title: String, below: String, press: () -> Unit ->
            val line = row().apply {
                minimumHeight = dp(52)
                setPadding(dp(16), dp(6), dp(16), dp(6))
                background = pressed(colors.base, 0)
                setOnClickListener { press() }
            }
            line.addView(TextView(app).apply {
                text = glyph
                typeface = signs
                textSize = 17f
                setTextColor(colors.muted)
            }, dp(34), WRAP_CONTENT)
            val texts = column()
            for ((text, size, color) in listOf(Triple(title, 15f, colors.ink), Triple(below, 12f, colors.muted))) {
                if (text.isEmpty()) continue
                texts.addView(TextView(app).apply {
                    this.text = text
                    textSize = size
                    isSingleLine = true
                    ellipsize = TextUtils.TruncateAt.END
                    setTextColor(color)
                })
            }
            line.addView(texts, fill())
            matches.addView(line, whole())
        }
        val (first, others) = known.partition { it.getString("kind") in listOf("answer", "page", "search") }
        val show = { m: JSONObject ->
            val url = m.getString("url")
            val title = m.getString("title")
            when (m.getString("kind")) {
                "answer" -> add(NUMBERS, title, "") { app.copy(title) }
                "search" -> add(SEARCH, title, "") { go(title) }
                "favorite" -> add(STAR, title, url) { go(url) }
                "history" -> add(PAST, title, url) { go(url) }
                else -> add(GLOBE, title, "") { go(url) }
            }
        }
        first.forEach { show(it) }
        for (words in suggested) add(SEARCH, words, "") { go(words) }
        others.forEach { show(it) }
    }

    // Pages that fill the screen

    fun fillScreen(view: View, callback: WebChromeClient.CustomViewCallback) {
        if (full != null) return callback.onCustomViewHidden()
        full = view to callback
        view.setBackgroundColor(Color.BLACK)
        root.addView(view, MATCH_PARENT, MATCH_PARENT)
        app.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_FULL_SENSOR
        app.window.insetsController?.let {
            it.systemBarsBehavior = WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            it.hide(WindowInsets.Type.systemBars())
        }
    }

    fun leaveFullScreen() {
        val (view, callback) = full ?: return
        full = null
        root.removeView(view)
        app.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
        app.window.insetsController?.show(WindowInsets.Type.systemBars())
        callback.onCustomViewHidden()
    }

    /** Closes what is over the page. Returns whether there was something. */
    fun closeOne(): Boolean {
        when {
            full != null -> leaveFullScreen()
            sheet.visibility == View.VISIBLE -> closeSheet()
            editor.visibility == View.VISIBLE -> closeEditor()
            side.visibility == View.VISIBLE -> closeSide()
            else -> return false
        }
        return true
    }

    fun closeAll() {
        while (closeOne()) Unit
    }

    private companion object {
        // Places of the signs in the font of the pages of Lys.
        const val BACK = "\uE72B"
        const val FORWARD = "\uE72A"
        const val RELOAD = "\uE72C"
        const val CROSS = "\uE711"
        const val PLUS = "\uE710"
        const val MORE = "\uE712"
        const val SEARCH = "\uE721"
        const val SHIELD = "\uEA18"
        const val HIDDEN = "\uED1A"
        const val STAR = "\uE734"
        const val STAR_FULL = "\uE735"
        const val BOOK = "\uE736"
        const val SHARE = "\uE72D"
        const val DESKTOP = "\uE7F4"
        const val CHECK = "\uE73E"
        const val LARGER = "\uE8A3"
        const val SMALLER = "\uE71F"
        const val PAPER = "\uE7C3"
        const val PAST = "\uE81C"
        const val ARRIVED = "\uE896"
        const val GEAR = "\uE713"
        const val OPEN = "\uE8A7"
        const val LINK = "\uE71B"
        const val GLOBE = "\uE774"
        const val NUMBERS = "\uE8EF"
        const val UP = "\uE70E"
        const val DOWN = "\uE70D"
    }
}
