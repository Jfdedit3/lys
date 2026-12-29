package fr.lys.browser

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageInstaller
import android.os.Build
import java.io.IOException
import kotlin.concurrent.thread

/** Installs a new version of Lys. Android refuses a file that does not have the signature of this one. */
class Updates(private val app: MainActivity) {
    private var isBusy = false

    private val answers = object : BroadcastReceiver() {
        override fun onReceive(context: Context, answer: Intent) {
            when (answer.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
                PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                    @Suppress("DEPRECATION")
                    val ask = answer.getParcelableExtra<Intent>(Intent.EXTRA_INTENT) ?: return
                    app.startActivity(ask)
                }
                PackageInstaller.STATUS_SUCCESS, PackageInstaller.STATUS_FAILURE_ABORTED -> isBusy = false
                else -> {
                    isBusy = false
                    app.say(app.text("update_failed"))
                }
            }
        }
    }

    init {
        val filter = IntentFilter(ANSWER)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            app.registerReceiver(answers, filter, Context.RECEIVER_NOT_EXPORTED)
        } else {
            // Only Lys has this permission.
            app.registerReceiver(answers, filter, "${app.packageName}.INSTALL", null)
        }
    }

    fun install(url: String, version: String) {
        if (isBusy) return
        isBusy = true
        app.say("${app.text("downloads")} : Lys $version")
        thread {
            val done = try {
                Core.download(url)?.let(::write) != null
            } catch (e: IOException) {
                false
            }
            if (!done) {
                app.runOnUiThread {
                    isBusy = false
                    app.say(app.text("update_failed"))
                }
            }
        }
    }

    private fun write(bytes: ByteArray) {
        val installer = app.packageManager.packageInstaller
        val about = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL)
        about.setAppPackageName(app.packageName)
        val session = installer.openSession(installer.createSession(about))
        session.use { s ->
            s.openWrite("lys", 0, bytes.size.toLong()).use {
                it.write(bytes)
                s.fsync(it)
            }
            val intent = Intent(ANSWER).setPackage(app.packageName)
            val mutable = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0
            s.commit(PendingIntent.getBroadcast(app, 0, intent, PendingIntent.FLAG_UPDATE_CURRENT or mutable).intentSender)
        }
    }

    fun close() = app.unregisterReceiver(answers)

    private companion object {
        const val ANSWER = "fr.lys.browser.INSTALLED"
    }
}
