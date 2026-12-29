package fr.lys.browser

import java.io.ByteArrayOutputStream
import java.net.HttpURLConnection
import java.net.URL

/** The part of Lys in Rust, in `android/src/lib.rs`. The first functions belong to the thread of the interface. */
object Core {
    init {
        System.loadLibrary("lys")
    }

    @JvmStatic external fun key(key: ByteArray)
    @JvmStatic external fun start(about: String): String
    @JvmStatic external fun send(event: String): String
    @JvmStatic external fun icon(page: Int, png: ByteArray): String
    @JvmStatic external fun page(name: String): String?
    @JvmStatic external fun strings(): String
    @JvmStatic external fun matches(typed: String): String

    // From any thread
    @JvmStatic external fun suggest(typed: String): String
    @JvmStatic external fun check(url: String, site: String, accept: String): String?
    @JvmStatic external fun look(url: String): String?
    @JvmStatic external fun hide(url: String, names: String): String?
    @JvmStatic external fun clean(url: String): String?
    @JvmStatic external fun port(): String
    @JvmStatic external fun insecure(url: String)

    /** Gets what the library has finished on its own threads. */
    @Volatile var listener: ((String) -> Unit)? = null

    @JvmStatic
    fun tell(event: String) {
        listener?.invoke(event)
    }

    private const val LARGEST = 200 shl 20

    /** Called by the library, from its own threads. */
    @JvmStatic
    fun download(url: String): ByteArray? {
        val c = URL(url).openConnection() as? HttpURLConnection ?: return null
        c.connectTimeout = 20_000
        c.readTimeout = 60_000
        c.setRequestProperty("User-Agent", "Lys")
        try {
            if (c.responseCode != 200) return null
            val out = ByteArrayOutputStream()
            val part = ByteArray(1 shl 16)
            c.inputStream.use {
                while (true) {
                    val n = it.read(part)
                    if (n < 0) return out.toByteArray()
                    out.write(part, 0, n)
                    if (out.size() > LARGEST) return null
                }
            }
        } finally {
            c.disconnect()
        }
    }
}
