package fr.lys.browser

import android.Manifest.permission
import android.content.pm.PackageManager
import android.webkit.GeolocationPermissions
import android.webkit.PermissionRequest

/** What sites ask for. Lys asks the user, then Android asks for the app if it has to. */
class Asks(private val app: MainActivity) {
    private class Ask(val needs: List<String>, val answer: (Boolean) -> Unit)

    private val waiting = HashMap<Int, Ask>()
    private var last = 0

    private fun add(page: Page, origin: String, names: List<String>, needs: List<String>, answer: (Boolean) -> Unit) {
        waiting[++last] = Ask(needs, answer)
        app.send("asks", "page" to page.number, "number" to last, "origin" to origin, "names" to names)
    }

    fun media(page: Page, request: PermissionRequest) {
        val known = mapOf(
            PermissionRequest.RESOURCE_VIDEO_CAPTURE to ("camera" to permission.CAMERA),
            PermissionRequest.RESOURCE_AUDIO_CAPTURE to ("microphone" to permission.RECORD_AUDIO),
            PermissionRequest.RESOURCE_MIDI_SYSEX to ("midi" to null),
        )
        val protected = PermissionRequest.RESOURCE_PROTECTED_MEDIA_ID
        val wanted = request.resources.toList()
        // Films and music that are sold online do not play without it.
        if (wanted == listOf(protected)) return request.grant(request.resources)
        val found = wanted.map { known[it] ?: return request.deny() }
        add(page, request.origin.toString(), found.map { it.first }, found.mapNotNull { it.second }) { yes ->
            if (yes) request.grant(request.resources) else request.deny()
        }
    }

    fun location(page: Page, origin: String, answer: GeolocationPermissions.Callback) {
        val needs = listOf(permission.ACCESS_FINE_LOCATION, permission.ACCESS_COARSE_LOCATION)
        // The answer is only for this time.
        add(page, origin, listOf("location"), needs) { yes -> answer.invoke(origin, yes, false) }
    }

    fun answer(number: Int, yes: Boolean) {
        val ask = waiting[number] ?: return
        val missing = ask.needs.filter { app.checkSelfPermission(it) != PackageManager.PERMISSION_GRANTED }
        if (yes && missing.isNotEmpty()) return app.requestPermissions(missing.toTypedArray(), FIRST + number)
        waiting.remove(number)
        ask.answer(yes)
    }

    fun answered(request: Int) {
        val ask = waiting.remove(request - FIRST) ?: return
        val has = { p: String -> app.checkSelfPermission(p) == PackageManager.PERMISSION_GRANTED }
        // One of the two kinds of location is enough.
        val isLocation = permission.ACCESS_COARSE_LOCATION in ask.needs
        ask.answer(if (isLocation) ask.needs.any(has) else ask.needs.all(has))
    }

    private companion object {
        const val FIRST = 1000
    }
}
