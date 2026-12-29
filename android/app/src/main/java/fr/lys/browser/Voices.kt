package fr.lys.browser

import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject

/** The voices of the phone, for the reading mode. */
class Voices(private val app: MainActivity) {
    private var speech: TextToSpeech? = null
    private var isReady = false
    private var answer: ((String) -> Unit)? = null

    fun receive(text: String, reply: (String) -> Unit) {
        answer = reply
        when {
            text == "lys-voices" -> start()
            text == "lys-quiet" -> speech?.stop()
            isReady -> say(text.removePrefix("lys-say"))
        }
    }

    private fun start() {
        if (isReady) return list()
        if (speech != null) return
        speech = TextToSpeech(app) { status ->
            isReady = status == TextToSpeech.SUCCESS
            speech?.setOnUtteranceProgressListener(object : UtteranceProgressListener() {
                override fun onStart(id: String) {}

                override fun onDone(id: String) = app.runOnUiThread { answer?.invoke("lys-said$id") }

                @Deprecated("The other one also calls it")
                override fun onError(id: String) = onDone(id)
            })
            app.runOnUiThread(::list)
        }
    }

    private fun list() {
        val all = JSONArray()
        val voices = if (isReady) speech?.voices.orEmpty() else emptySet()
        val usual = speech?.defaultVoice?.name
        for (v in voices.filter { !it.isNetworkConnectionRequired }.sortedBy { if (it.name == usual) "" else it.name }) {
            val o = JSONObject().put("name", v.name).put("lang", v.locale.toLanguageTag()).put("localService", true)
            all.put(o)
        }
        answer?.invoke("lys-voices$all")
    }

    private fun say(text: String) {
        // A site can send anything.
        val o = try {
            JSONObject(text)
        } catch (e: JSONException) {
            return
        }
        val s = speech ?: return
        s.voice = s.voices?.find { it.name == o.optString("voice") } ?: s.defaultVoice ?: return
        s.setSpeechRate(o.optDouble("rate", 1.0).toFloat().coerceIn(0.5f, 2f))
        val words = o.optString("text").take(TextToSpeech.getMaxSpeechInputLength() - 1)
        s.speak(words, TextToSpeech.QUEUE_FLUSH, null, o.optInt("number").toString())
    }

    fun close() {
        speech?.shutdown()
        speech = null
    }

    companion object {
        fun isFor(text: String) = text == "lys-voices" || text == "lys-quiet" || text.startsWith("lys-say")
    }
}
