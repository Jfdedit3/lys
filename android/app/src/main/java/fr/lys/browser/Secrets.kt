package fr.lys.browser

import android.app.KeyguardManager
import android.hardware.biometrics.BiometricManager.Authenticators
import android.hardware.biometrics.BiometricPrompt
import android.os.CancellationSignal
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.io.File
import java.security.GeneralSecurityException
import java.security.KeyStore
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/** The key of the saved passwords, and the finger or the face of the user. */
class Secrets(private val app: MainActivity) {
    val hasLock get() = app.getSystemService(KeyguardManager::class.java).isDeviceSecure

    /** The chip of the phone keeps a key that nobody can read, and that one protects ours, which is in a file. */
    fun key(): ByteArray? {
        val file = File(app.filesDir, "key")
        try {
            val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
            val chip = store.getKey(NAME, null) as SecretKey? ?: make()
            val cipher = Cipher.getInstance("AES/GCM/NoPadding")
            if (file.isFile) {
                val all = file.readBytes()
                cipher.init(Cipher.DECRYPT_MODE, chip, GCMParameterSpec(128, all, 0, NONCE))
                return cipher.doFinal(all, NONCE, all.size - NONCE)
            }
            val key = ByteArray(32).also { SecureRandom().nextBytes(it) }
            cipher.init(Cipher.ENCRYPT_MODE, chip)
            file.writeBytes(cipher.iv + cipher.doFinal(key))
            return key
        } catch (e: GeneralSecurityException) {
            // Without it, passwords are neither saved nor read.
            return null
        } catch (e: java.io.IOException) {
            return null
        }
    }

    private fun make(): SecretKey {
        val uses = KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
        val about = KeyGenParameterSpec.Builder(NAME, uses).setKeySize(256)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build()
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply { init(about) }
            .generateKey()
    }

    /** Answers with nothing when the phone has no lock. */
    fun verify(title: String, answer: (Boolean?) -> Unit) {
        if (!hasLock) return answer(null)
        BiometricPrompt.Builder(app).setTitle(title)
            .setAllowedAuthenticators(Authenticators.BIOMETRIC_WEAK or Authenticators.DEVICE_CREDENTIAL).build()
            .authenticate(CancellationSignal(), app.mainExecutor, object : BiometricPrompt.AuthenticationCallback() {
                override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) = answer(true)

                override fun onAuthenticationError(code: Int, why: CharSequence) = answer(false)
            })
    }

    private companion object {
        const val NAME = "passwords"
        const val NONCE = 12
    }
}
