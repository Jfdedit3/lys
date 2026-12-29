package fr.lys.browser

import android.app.DownloadManager
import android.content.ActivityNotFoundException
import android.content.ContentUris
import android.content.ContentValues
import android.content.Intent
import android.net.Uri
import android.os.Environment
import android.provider.MediaStore
import android.util.Base64
import android.webkit.URLUtil
import java.util.UUID
import org.json.JSONArray
import org.json.JSONException

/** Files that sites give. Android downloads them, even when Lys is closed. */
class Downloads(private val app: MainActivity) {
    private val manager = app.getSystemService(DownloadManager::class.java)
    private val active = HashMap<Long, String>()
    private var isWatching = false

    /** Files made by a page, which it sends by itself: what Lys asked for, and their name. */
    private val made = HashMap<String, String>()

    /** What pages call the files that they are about to give. */
    private val names = HashMap<String, String>()

    /** Far from the numbers of Android. */
    private var nextMade = 2_000_000_000

    /** Goes on with those that were not over. */
    fun resume() {
        val states = DownloadManager.STATUS_RUNNING or DownloadManager.STATUS_PENDING or DownloadManager.STATUS_PAUSED
        manager.query(DownloadManager.Query().setFilterByStatus(states))?.use { c ->
            while (c.moveToNext()) active[c.getLong(c.getColumnIndexOrThrow(DownloadManager.COLUMN_ID))] = ""
        }
        watch()
    }

    fun start(page: Page?, url: String, agent: String?, disposition: String?, kind: String?) {
        val name = names.remove(url) ?: URLUtil.guessFileName(url, disposition, kind)
        if (url.startsWith("data:")) return saveData(url, name)
        if (url.startsWith("blob:")) return ask(page, url, name)
        if (!URLUtil.isNetworkUrl(url)) return
        try {
            val r = DownloadManager.Request(Uri.parse(url))
            r.setTitle(name)
            if (!kind.isNullOrEmpty()) r.setMimeType(kind)
            r.setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, name)
            r.setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED)
            page?.cookies()?.getCookie(url)?.let { r.addRequestHeader("Cookie", it) }
            agent?.let { r.addRequestHeader("User-Agent", it) }
            active[manager.enqueue(r)] = url
        } catch (e: RuntimeException) {
            return app.say(app.text("save_failed"))
        }
        app.say("${app.text("downloads")} : $name")
        watch()
    }

    fun cancel(number: Int) {
        val id = active.keys.find { it.toInt() == number } ?: return
        manager.remove(id)
        active.remove(id)
        app.send("download", "number" to number, "state" to "stopped", "path" to "dm:$id/", "url" to "")
    }

    private fun watch() {
        if (isWatching || active.isEmpty()) return
        isWatching = true
        app.root.postDelayed(::look, 500)
    }

    private fun look() {
        isWatching = false
        val gone = active.keys.toMutableSet()
        manager.query(DownloadManager.Query().setFilterById(*active.keys.toLongArray()))?.use { c ->
            val number = { name: String -> c.getLong(c.getColumnIndexOrThrow(name)) }
            while (c.moveToNext()) {
                val id = number(DownloadManager.COLUMN_ID)
                val state = when (number(DownloadManager.COLUMN_STATUS).toInt()) {
                    DownloadManager.STATUS_SUCCESSFUL -> "done"
                    DownloadManager.STATUS_FAILED -> "stopped"
                    else -> "running"
                }
                val name = c.getString(c.getColumnIndexOrThrow(DownloadManager.COLUMN_TITLE)).orEmpty()
                val url = active[id].orEmpty().ifEmpty { c.getString(c.getColumnIndexOrThrow(DownloadManager.COLUMN_URI)) }
                app.send(
                    "download", "number" to id.toInt(), "state" to state, "url" to url, "path" to "dm:$id/$name",
                    "received" to number(DownloadManager.COLUMN_BYTES_DOWNLOADED_SO_FAR),
                    "total" to number(DownloadManager.COLUMN_TOTAL_SIZE_BYTES),
                )
                if (state == "running") gone.remove(id) else active.remove(id)
            }
        }
        // Taken out from the notification.
        gone.filter { it in active }.forEach { cancel(it.toInt()) }
        watch()
    }

    // Files that a page has made

    private fun ask(page: Page?, url: String, name: String) {
        val key = UUID.randomUUID().toString()
        made[key] = name
        val port = Core.port()
        val quoted = org.json.JSONObject.quote(url)
        page?.view?.evaluateJavascript(
            "(async()=>{const b=await(await fetch($quoted)).blob(),r=new FileReader;" +
                "r.onload=()=>window['$port'].postMessage('$key'+r.result);r.readAsDataURL(b)})().catch(e=>console.error(e))",
            null,
        )
    }

    fun receive(@Suppress("UNUSED_PARAMETER") page: Page, text: String) {
        if (text.startsWith("lys-name")) {
            // A site can send anything.
            val said = try {
                JSONArray(text.removePrefix("lys-name"))
            } catch (e: JSONException) {
                return
            }
            // It becomes a file, which must not choose its folder.
            val name = said.optString(1).replace(Regex("[\\p{Cntrl}\\\\/:*?\"<>|]"), "_").trim(' ', '.').take(120)
            if (names.size > 20) names.clear()
            if (name.isNotEmpty()) names[said.optString(0)] = name
            return
        }
        if (text.length < KEY) return
        val name = made.remove(text.take(KEY)) ?: return
        saveData(text.drop(KEY), name)
    }

    private fun saveData(url: String, name: String) {
        val (head, content) = url.removePrefix("data:").split(',', limit = 2).takeIf { it.size == 2 } ?: return
        val bytes = try {
            if (head.endsWith(";base64")) Base64.decode(content, Base64.DEFAULT) else Uri.decode(content).toByteArray()
        } catch (e: IllegalArgumentException) {
            return app.say(app.text("save_failed"))
        }
        save(name, head.substringBefore(';').ifEmpty { "text/plain" }, bytes)
    }

    fun save(name: String, kind: String, bytes: ByteArray) {
        val about = ContentValues()
        about.put(MediaStore.Downloads.DISPLAY_NAME, name)
        about.put(MediaStore.Downloads.MIME_TYPE, kind)
        val uri = try {
            val made = app.contentResolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, about)
            made?.also { u -> app.contentResolver.openOutputStream(u)!!.use { it.write(bytes) } }
        } catch (e: Exception) {
            null
        } ?: return app.say(app.text("save_failed"))
        app.say(app.text("saved_in_downloads"))
        app.send(
            "download", "number" to nextMade++, "state" to "done", "url" to "", "path" to "ms:${ContentUris.parseId(uri)}/$name",
            "received" to bytes.size, "total" to bytes.size,
        )
    }

    /** `dm:` is a number of the downloads of Android, and `ms:` one of its files. */
    fun open(path: String) {
        val id = path.drop(3).substringBefore('/').toLongOrNull() ?: return
        val uri =
            if (path.startsWith("dm:")) manager.getUriForDownloadedFile(id)
            else ContentUris.withAppendedId(MediaStore.Downloads.EXTERNAL_CONTENT_URI, id)
        val kind = uri?.let(app.contentResolver::getType)
        val view = Intent(Intent.ACTION_VIEW).setDataAndType(uri, kind).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        try {
            if (uri == null) throw ActivityNotFoundException()
            app.startActivity(view)
        } catch (e: ActivityNotFoundException) {
            app.say(app.text("open_failed"))
        }
    }

    fun openList() {
        try {
            app.startActivity(Intent(DownloadManager.ACTION_VIEW_DOWNLOADS))
        } catch (e: ActivityNotFoundException) {
            app.say(app.text("open_failed"))
        }
    }

    private companion object {
        const val KEY = 36
    }
}
