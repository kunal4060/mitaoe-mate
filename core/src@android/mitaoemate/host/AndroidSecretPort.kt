package mitaoemate.host

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties
import java.security.KeyStore
import javax.crypto.BadPaddingException
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import mitaoemate.core.SecretError
import mitaoemate.core.SecretPort
import mitaoemate.core.SecretOpen
import mitaoemate.observability.Log

/**
 * Pure Android Keystore AES-GCM sealing and opening for Rust (`SecretPort`). Keys are stored under
 * `"mitaoemate.<alias>"` (preserving existing keys such as `"mitaoemate.account.password"` and
 * `"mitaoemate.erp"`). Output format is the 12-byte IV followed by the GCM ciphertext + tag.
 * Performs zero file I/O and zero Base64 encoding; Rust owns persistence and wire formatting.
 * Failures log only exception class names, never secrets or ciphertext.
 */
object AndroidSecretPort : SecretPort {
    private const val STORE = "AndroidKeyStore"
    private const val CIPHER = "AES/GCM/NoPadding"
    private const val IV = 12
    private const val MAX_CAUSE_DEPTH = 16
    private val keyLock = Any()
    private var cachedStore: KeyStore? = null

    /**
     * Aliases are fixed tokens ("account.password", "cookies", "gmail"):
     * anything else is a caller bug, and minting a Keystore key under an
     * arbitrary derived string is how a future caller turns into a key
     * oracle. Refused as Unavailable, so sealed data is kept, not dropped.
     */
    private fun usableAlias(alias: String): Boolean =
        alias.length in 1..64 && !alias.startsWith('.') && !alias.endsWith('.') &&
            ".." !in alias && alias.all { (it.isLetterOrDigit() && it.code < 128) || it in "._-" }

    override fun seal(alias: String, plain: ByteArray): ByteArray {
        if (!usableAlias(alias)) throw SecretError.Unavailable("bad alias")
        return try {
            val cipher = Cipher.getInstance(CIPHER).apply {
                init(Cipher.ENCRYPT_MODE, key(alias, create = true) ?: error("no key"))
            }
            // open() splits at exactly IV bytes: a provider returning a
            // different IV length would write a blob nothing can reopen,
            // so refuse instead of persisting unreadable sealed data.
            val iv = cipher.iv
            check(iv != null && iv.size == IV) { "unexpected IV length" }
            iv + cipher.doFinal(plain)
        } catch (e: Exception) {
            Log.warn("secrets", "secret not sealed: ${e::class.simpleName}")
            throw SecretError.Unavailable(e::class.simpleName ?: "Exception")
        }
    }

    override fun open(alias: String, sealed: ByteArray): SecretOpen {
        if (!usableAlias(alias)) return SecretOpen.Unavailable("bad alias")
        if (sealed.size <= IV) return SecretOpen.WrongKey
        return try {
            // No key, no minting (as on iOS): opening a foreign/restored
            // blob used to create a fresh key first, so the alias existed
            // from then on and a later seal silently used a key no other
            // install's data was sealed under.
            val existing = key(alias, create = false) ?: return SecretOpen.WrongKey
            val plain = Cipher.getInstance(CIPHER).run {
                init(Cipher.DECRYPT_MODE, existing, GCMParameterSpec(128, sealed, 0, IV))
                doFinal(sealed, IV, sealed.size - IV)
            }
            SecretOpen.Opened(plain)
        } catch (e: Exception) {
            // Another key's ciphertext (restore or reinstall) never opens; some Keystores wrap
            // BadPaddingException / KeyPermanentlyInvalidatedException inside ProviderException.
            if (generateSequence<Throwable>(e) { it.cause }.take(MAX_CAUSE_DEPTH).any { it is BadPaddingException || it is KeyPermanentlyInvalidatedException }) {
                SecretOpen.WrongKey
            } else {
                val reason = e::class.simpleName ?: "Exception"
                Log.warn("secrets", "secret not opened: $reason")
                SecretOpen.Unavailable(reason)
            }
        }
    }

    /** The alias's key, minting it only when [create]; null when there is none and [create] is false. */
    private fun key(alias: String, create: Boolean): SecretKey? = synchronized(keyLock) {
        val keyAlias = "mitaoemate.$alias"
        val store = cachedStore ?: KeyStore.getInstance(STORE).apply { load(null) }.also { cachedStore = it }
        (store.getKey(keyAlias, null) as? SecretKey)?.let { return it }
        // The alias is taken by something that is not a secret key (another
        // key type under the same name): minting would silently overwrite
        // that entry, so refuse — seal reports Unavailable, open WrongKey.
        if (!create || store.containsAlias(keyAlias)) return null
        val spec = KeyGenParameterSpec.Builder(keyAlias, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            // Explicit 256-bit: without it the provider default (128) decided.
            // Existing keys keep their size; only newly minted ones change.
            .setKeySize(256)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .build()
        KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, STORE).apply { init(spec) }.generateKey()
    }
}
