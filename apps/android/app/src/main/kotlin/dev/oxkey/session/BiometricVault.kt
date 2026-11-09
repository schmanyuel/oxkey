package dev.oxkey.session

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties
import android.util.Base64
import androidx.biometric.BiometricManager
import androidx.biometric.BiometricManager.Authenticators.BIOMETRIC_STRONG
import androidx.biometric.BiometricManager.Authenticators.DEVICE_CREDENTIAL
import androidx.biometric.BiometricPrompt
import androidx.core.content.ContextCompat
import androidx.core.content.edit
import androidx.fragment.app.FragmentActivity
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * The master password of a database, encrypted with an Android Keystore key that needs a strong
 * biometric for every use. The Android counterpart of the Mac app's Touch ID keychain item.
 * Only the password is kept, so this is offered for databases without a key file.
 */
class BiometricVault(private val context: Context) {
    /** The enrolled biometrics changed: the key is gone and the stored secrets were dropped. */
    class Invalidated(message: String = "Fingerprint changed. Enter your password.") : Exception(message)

    /** The user dismissed the prompt or it failed; nothing to tell the user. */
    class Cancelled : Exception()

    private val prefs = context.getSharedPreferences("oxkey-biometric", Context.MODE_PRIVATE)

    fun isAvailable(): Boolean =
        BiometricManager.from(context).canAuthenticate(BIOMETRIC_STRONG) == BiometricManager.BIOMETRIC_SUCCESS

    fun hasSecret(uriKey: String): Boolean = prefs.contains("$uriKey$DATA")

    fun forget(uriKey: String) = prefs.edit { remove("$uriKey$IV"); remove("$uriKey$DATA") }

    /** Drops the Keystore key and every stored secret. */
    fun invalidateAll() {
        prefs.edit { clear() }
        runCatching { keyStore().deleteEntry(ALIAS) }
    }

    internal fun putCiphertext(uriKey: String, iv: ByteArray, data: ByteArray) = prefs.edit {
        putString("$uriKey$IV", Base64.encodeToString(iv, Base64.NO_WRAP))
        putString("$uriKey$DATA", Base64.encodeToString(data, Base64.NO_WRAP))
    }

    fun storeSecret(uriKey: String, password: String, activity: FragmentActivity, onDone: (Result<Unit>) -> Unit) {
        fun encryptCipher() = Cipher.getInstance(TRANSFORMATION).apply { init(Cipher.ENCRYPT_MODE, key()) }
        val cipher = try {
            try {
                encryptCipher()
            } catch (e: KeyPermanentlyInvalidatedException) {
                // a new fingerprint was enrolled: the old key is dead, start over with a fresh one
                invalidateAll()
                encryptCipher()
            }
        } catch (e: Exception) {
            return onDone(Result.failure(e))
        }
        prompt(activity, cipher, "Unlock with fingerprint next time") { result ->
            onDone(result.mapCatching { done ->
                putCiphertext(uriKey, done.iv, done.doFinal(password.toByteArray(Charsets.UTF_8)))
            })
        }
    }

    fun readSecret(uriKey: String, activity: FragmentActivity, onDone: (Result<String>) -> Unit) {
        val iv = prefs.getString("$uriKey$IV", null)?.let { Base64.decode(it, Base64.NO_WRAP) }
        val data = prefs.getString("$uriKey$DATA", null)?.let { Base64.decode(it, Base64.NO_WRAP) }
        if (iv == null || data == null) return onDone(Result.failure(Cancelled()))
        val cipher = try {
            Cipher.getInstance(TRANSFORMATION).apply { init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(TAG_BITS, iv)) }
        } catch (e: KeyPermanentlyInvalidatedException) {
            invalidateAll()
            return onDone(Result.failure(Invalidated()))
        } catch (e: Exception) {
            return onDone(Result.failure(e))
        }
        prompt(activity, cipher, "Unlock Oxkey") { result ->
            onDone(
                result.mapCatching { cipher ->
                    try {
                        String(cipher.doFinal(data), Charsets.UTF_8)
                    } catch (e: Exception) {
                        // the stored secret cannot be opened any more; do not leave a dead button behind
                        forget(uriKey)
                        throw Invalidated("Fingerprint unlock failed. Enter your password.")
                    }
                },
            )
        }
    }

    /** The device has no screen lock (or no fingerprint), so [confirmDevice] has nothing to ask. */
    class NoScreenLock : Exception("Set a screen lock (PIN, pattern or fingerprint) to use this database for autofill.")

    /**
     * Asks the user for fingerprint, PIN, pattern or password of the device, for a database that opens with a key file
     * alone: the key file is then the only secret, and this is the check that the person holding the phone is its owner.
     * Fails closed: without a screen lock the result is [NoScreenLock], never a silent success.
     */
    fun confirmDevice(activity: FragmentActivity, title: String, onDone: (Result<Unit>) -> Unit) {
        val allowed = BIOMETRIC_STRONG or DEVICE_CREDENTIAL
        if (BiometricManager.from(context).canAuthenticate(allowed) != BiometricManager.BIOMETRIC_SUCCESS) {
            return onDone(Result.failure(NoScreenLock()))
        }
        val callback = object : BiometricPrompt.AuthenticationCallback() {
            override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) = onDone(Result.success(Unit))

            override fun onAuthenticationError(errorCode: Int, errString: CharSequence) = onDone(Result.failure(Cancelled()))
        }
        // no negative button: the system adds its own "cancel" when a device credential is allowed
        val info = BiometricPrompt.PromptInfo.Builder().setTitle(title).setAllowedAuthenticators(allowed).build()
        BiometricPrompt(activity, ContextCompat.getMainExecutor(context), callback).authenticate(info)
    }

    private fun prompt(activity: FragmentActivity, cipher: Cipher, title: String, onDone: (Result<Cipher>) -> Unit) {
        val callback = object : BiometricPrompt.AuthenticationCallback() {
            override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
                val unlocked = result.cryptoObject?.cipher
                onDone(if (unlocked != null) Result.success(unlocked) else Result.failure(Cancelled()))
            }

            override fun onAuthenticationError(errorCode: Int, errString: CharSequence) {
                onDone(Result.failure(Cancelled()))
            }
        }
        val info = BiometricPrompt.PromptInfo.Builder()
            .setTitle(title)
            .setNegativeButtonText("Use password")
            .setAllowedAuthenticators(BIOMETRIC_STRONG)
            .build()
        BiometricPrompt(activity, ContextCompat.getMainExecutor(context), callback)
            .authenticate(info, BiometricPrompt.CryptoObject(cipher))
    }

    private fun keyStore(): KeyStore = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }

    private fun key(): SecretKey {
        (keyStore().getKey(ALIAS, null) as? SecretKey)?.let { return it }
        val spec = KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .setUserAuthenticationRequired(true)
            .setInvalidatedByBiometricEnrollment(true)
            .apply {
                if (android.os.Build.VERSION.SDK_INT >= 30) {
                    setUserAuthenticationParameters(0, KeyProperties.AUTH_BIOMETRIC_STRONG)
                }
            }
            .build()
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
            .apply { init(spec) }
            .generateKey()
    }

    private companion object {
        const val ALIAS = "oxkey-unlock"
        const val TRANSFORMATION = "AES/GCM/NoPadding"
        const val TAG_BITS = 128
        const val IV = ".iv"
        const val DATA = ".data"
    }
}
