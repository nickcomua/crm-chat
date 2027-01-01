package app.crmchat.android

import android.content.Context
import android.util.Base64
import java.math.BigInteger
import java.nio.ByteBuffer
import java.security.KeyFactory
import java.security.KeyPairGenerator
import java.security.SecureRandom
import java.security.interfaces.ECPrivateKey
import java.security.interfaces.ECPublicKey
import java.security.spec.ECGenParameterSpec
import java.security.spec.ECPoint
import java.security.spec.ECPublicKeySpec
import java.security.spec.PKCS8EncodedKeySpec
import java.security.spec.X509EncodedKeySpec
import javax.crypto.Cipher
import javax.crypto.KeyAgreement
import javax.crypto.Mac
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec
import org.unifiedpush.android.connector.data.PublicKeySet
import org.unifiedpush.android.connector.keys.DefaultKeyManager
import org.unifiedpush.android.connector.keys.KeyManager

/**
 * The Web Push keys of each registration, kept by the app, so that it can
 * decrypt the older `aesgcm` pushes (Telegram's and Meta's) as well as
 * `aes128gcm` (RFC 8291), which is all the connector's own key manager reads.
 *
 * An `aesgcm` push keeps its salt and the sender's key in the HTTP headers
 * `Encryption` and `Crypto-Key`. A distributor that passes them on (the
 * Sunup fork, github.com/nickcomua/sunup) puts them before the body as the
 * UnifiedPush gateways do:
 *
 * ```
 * aesgcm
 * Encryption: salt=...
 * Crypto-Key: dh=...
 * <body>
 * ```
 *
 * A registration made before the app kept its own keys still has the
 * connector's: until it registers again (Pushes.sync, when the app goes to
 * the background), its pushes go to the connector's manager.
 *
 * The keys are in the app's private storage, beside the accounts' sessions.
 */
class PushKeys(context: Context) : KeyManager {
  private val app = context.applicationContext
  private val store = app.getSharedPreferences(STORE, Context.MODE_PRIVATE)
  private val old = DefaultKeyManager(app)

  override fun exists(instance: String): Boolean = keys(instance) != null

  override fun generate(instance: String) {
    val generator = KeyPairGenerator.getInstance("EC")
    generator.initialize(ECGenParameterSpec("secp256r1"))
    val pair = generator.generateKeyPair()
    val auth = ByteArray(16).also { SecureRandom().nextBytes(it) }
    store.edit()
      .putString("$instance/private", encode(pair.private.encoded))
      .putString("$instance/public", encode(pair.public.encoded))
      .putString("$instance/auth", encode(auth))
      .commit()
  }

  override fun getPublicKeySet(instance: String): PublicKeySet? {
    val keys = keys(instance) ?: return old.getPublicKeySet(instance)
    return PublicKeySet(encode(uncompressed(keys.public)), encode(keys.auth))
  }

  override fun decrypt(instance: String, sealed: ByteArray): ByteArray? {
    val keys = keys(instance) ?: return old.decrypt(instance, sealed)
    return if (Aesgcm.isFramed(sealed)) {
      Aesgcm.decrypt(sealed, keys.private, uncompressed(keys.public), keys.auth)
    } else {
      Aesgcm.decrypt128(sealed, keys.private, uncompressed(keys.public), keys.auth)
    }
  }

  override fun delete(instance: String) {
    store.edit()
      .remove("$instance/private")
      .remove("$instance/public")
      .remove("$instance/auth")
      .commit()
    old.delete(instance)
  }

  private class Keys(val private: ECPrivateKey, val public: ECPublicKey, val auth: ByteArray)

  private fun keys(instance: String): Keys? {
    val private = store.getString("$instance/private", null) ?: return null
    val public = store.getString("$instance/public", null) ?: return null
    val auth = store.getString("$instance/auth", null) ?: return null
    return try {
      val factory = KeyFactory.getInstance("EC")
      Keys(
        factory.generatePrivate(PKCS8EncodedKeySpec(decode(private))) as ECPrivateKey,
        factory.generatePublic(X509EncodedKeySpec(decode(public))) as ECPublicKey,
        decode(auth),
      )
    } catch (error: Exception) {
      null
    }
  }

  companion object {
    private const val STORE = "crm-chat-push-keys"
    private const val FLAGS = Base64.URL_SAFE or Base64.NO_WRAP or Base64.NO_PADDING

    private fun encode(bytes: ByteArray): String = Base64.encodeToString(bytes, FLAGS)
    private fun decode(text: String): ByteArray = Base64.decode(text, FLAGS)

    /** The key as Web Push sends it: 0x04, then x and y, 32 bytes each. */
    fun uncompressed(key: ECPublicKey): ByteArray =
      byteArrayOf(4) + fixed(key.w.affineX) + fixed(key.w.affineY)

    private fun fixed(value: BigInteger): ByteArray {
      val bytes = value.toByteArray()
      return when {
        bytes.size == 32 -> bytes
        bytes.size > 32 -> bytes.copyOfRange(bytes.size - 32, bytes.size)
        else -> ByteArray(32 - bytes.size) + bytes
      }
    }
  }
}

/**
 * Decrypts Web Push messages: `aesgcm` (draft-ietf-webpush-encryption-04
 * with draft-ietf-httpbis-encryption-encoding-03), framed with its headers
 * as [PushKeys] describes, and `aes128gcm` (RFC 8291). Plain JVM, so it can
 * be checked off the phone.
 */
object Aesgcm {
  private val HEADER = "aesgcm\n".toByteArray(Charsets.US_ASCII)
  /** The record size when `Encryption` names none. */
  private const val DEFAULT_RECORD = 4096
  private const val TAG = 16

  fun isFramed(sealed: ByteArray): Boolean =
    sealed.size > HEADER.size && sealed.copyOfRange(0, HEADER.size).contentEquals(HEADER)

  /**
   * The plain text of [sealed], for the key pair whose private half is
   * [private] and public half [public] (65 bytes, uncompressed), with the
   * registration's [auth] secret. Throws when it does not decrypt.
   */
  fun decrypt(sealed: ByteArray, private: ECPrivateKey, public: ByteArray, auth: ByteArray): ByteArray {
    var at = HEADER.size
    val headers = HashMap<String, String>()
    repeat(2) {
      val end = (at until sealed.size).firstOrNull { sealed[it] == '\n'.code.toByte() }
        ?: throw IllegalArgumentException("aesgcm: a header line is missing")
      val line = String(sealed, at, end - at, Charsets.UTF_8)
      val colon = line.indexOf(':')
      require(colon > 0) { "aesgcm: a header line has no name" }
      headers[line.substring(0, colon).trim().lowercase()] = line.substring(colon + 1).trim()
      at = end + 1
    }
    val body = sealed.copyOfRange(at, sealed.size)
    val encryption = params(headers["encryption"] ?: throw IllegalArgumentException("aesgcm: no Encryption"))
    val cryptoKey = params(headers["crypto-key"] ?: throw IllegalArgumentException("aesgcm: no Crypto-Key"))
    val salt = base64(encryption["salt"] ?: throw IllegalArgumentException("aesgcm: no salt"))
    val senderKey = base64(cryptoKey["dh"] ?: throw IllegalArgumentException("aesgcm: no dh"))
    val recordSize = encryption["rs"]?.toIntOrNull() ?: DEFAULT_RECORD
    require(salt.size == 16) { "aesgcm: the salt is not 16 bytes" }
    require(senderKey.size == 65 && senderKey[0] == 4.toByte()) { "aesgcm: dh is not a P-256 point" }

    val shared = KeyAgreement.getInstance("ECDH").run {
      init(private)
      doPhase(point(senderKey, private), true)
      generateSecret()
    }
    val ikm = expand(extract(auth, shared), "Content-Encoding: auth\u0000".toByteArray(Charsets.US_ASCII), 32)
    val context = "P-256\u0000".toByteArray(Charsets.US_ASCII) +
      length(public) + public + length(senderKey) + senderKey
    val prk = extract(salt, ikm)
    val key = expand(prk, "Content-Encoding: aesgcm\u0000".toByteArray(Charsets.US_ASCII) + context, 16)
    val nonce = expand(prk, "Content-Encoding: nonce\u0000".toByteArray(Charsets.US_ASCII) + context, 12)

    // Records of `rs` bytes of padded text, each followed by its tag; the
    // last may be shorter. Each starts with a two-byte padding length.
    val record = recordSize + TAG
    val out = java.io.ByteArrayOutputStream()
    var start = 0
    var index = 0L
    while (start < body.size) {
      val end = minOf(start + record, body.size)
      val cipher = Cipher.getInstance("AES/GCM/NoPadding")
      cipher.init(Cipher.DECRYPT_MODE, SecretKeySpec(key, "AES"), GCMParameterSpec(TAG * 8, recordNonce(nonce, index)))
      val padded = cipher.doFinal(body, start, end - start)
      require(padded.size >= 2) { "aesgcm: a record is too short" }
      val padding = ((padded[0].toInt() and 0xff) shl 8) or (padded[1].toInt() and 0xff)
      require(2 + padding <= padded.size) { "aesgcm: the padding is longer than the record" }
      out.write(padded, 2 + padding, padded.size - 2 - padding)
      start = end
      index++
    }
    return out.toByteArray()
  }

  /**
   * The plain text of an `aes128gcm` push (RFC 8291 over RFC 8188): the
   * salt, record size and sender's key come in the body's own header.
   * Throws when it does not decrypt.
   */
  fun decrypt128(sealed: ByteArray, private: ECPrivateKey, public: ByteArray, auth: ByteArray): ByteArray {
    require(sealed.size > 21) { "aes128gcm: no header" }
    val salt = sealed.copyOfRange(0, 16)
    val recordSize = ByteBuffer.wrap(sealed, 16, 4).int
    val idLength = sealed[20].toInt() and 0xff
    require(idLength == 65 && sealed.size > 21 + idLength) { "aes128gcm: the key id is not a P-256 point" }
    val senderKey = sealed.copyOfRange(21, 21 + idLength)
    require(senderKey[0] == 4.toByte()) { "aes128gcm: the key id is not a P-256 point" }
    require(recordSize > TAG + 1) { "aes128gcm: the record size is too small" }

    val shared = KeyAgreement.getInstance("ECDH").run {
      init(private)
      doPhase(point(senderKey, private), true)
      generateSecret()
    }
    val ikm = expand(
      extract(auth, shared),
      "WebPush: info\u0000".toByteArray(Charsets.US_ASCII) + public + senderKey,
      32,
    )
    val prk = extract(salt, ikm)
    val key = expand(prk, "Content-Encoding: aes128gcm\u0000".toByteArray(Charsets.US_ASCII), 16)
    val nonce = expand(prk, "Content-Encoding: nonce\u0000".toByteArray(Charsets.US_ASCII), 12)

    // Records of `rs` bytes with their tags; each plain record is the data,
    // a delimiter (2 for the last, 1 before) and zeros.
    val body = sealed.copyOfRange(21 + idLength, sealed.size)
    val out = java.io.ByteArrayOutputStream()
    var start = 0
    var index = 0L
    while (start < body.size) {
      val end = minOf(start + recordSize, body.size)
      val cipher = Cipher.getInstance("AES/GCM/NoPadding")
      cipher.init(Cipher.DECRYPT_MODE, SecretKeySpec(key, "AES"), GCMParameterSpec(TAG * 8, recordNonce(nonce, index)))
      val padded = cipher.doFinal(body, start, end - start)
      var last = padded.size - 1
      while (last >= 0 && padded[last] == 0.toByte()) last--
      require(last >= 0) { "aes128gcm: a record has no delimiter" }
      val delimiter = padded[last].toInt()
      val final = end == body.size
      require(delimiter == (if (final) 2 else 1)) { "aes128gcm: a record ends wrongly" }
      out.write(padded, 0, last)
      start = end
      index++
    }
    return out.toByteArray()
  }

  /** `name=value` pairs of a header, `;` or `,` between them. */
  private fun params(header: String): Map<String, String> =
    header.split(';', ',')
      .mapNotNull { part ->
        val equals = part.indexOf('=')
        if (equals <= 0) null else part.substring(0, equals).trim().lowercase() to
          part.substring(equals + 1).trim().trim('"')
      }
      .toMap()

  private fun base64(text: String): ByteArray =
    java.util.Base64.getUrlDecoder().decode(text.trimEnd('=').replace('+', '-').replace('/', '_'))

  private fun length(key: ByteArray): ByteArray = byteArrayOf((key.size shr 8).toByte(), key.size.toByte())

  private fun point(key: ByteArray, like: ECPrivateKey): ECPublicKey {
    val x = BigInteger(1, key.copyOfRange(1, 33))
    val y = BigInteger(1, key.copyOfRange(33, 65))
    return KeyFactory.getInstance("EC").generatePublic(ECPublicKeySpec(ECPoint(x, y), like.params)) as ECPublicKey
  }

  private fun extract(salt: ByteArray, ikm: ByteArray): ByteArray = hmac(salt, ikm)

  /** HKDF-Expand for at most 32 bytes: one HMAC block. */
  private fun expand(prk: ByteArray, info: ByteArray, length: Int): ByteArray =
    hmac(prk, info + byteArrayOf(1)).copyOf(length)

  private fun hmac(key: ByteArray, data: ByteArray): ByteArray =
    Mac.getInstance("HmacSHA256").run {
      init(SecretKeySpec(key, "HmacSHA256"))
      doFinal(data)
    }

  /** The record's nonce: the base nonce with the record's index xored into its last 6 bytes. */
  private fun recordNonce(nonce: ByteArray, index: Long): ByteArray {
    val out = nonce.copyOf()
    val counter = ByteBuffer.allocate(8).putLong(index).array()
    for (i in 0 until 6) {
      out[6 + i] = (out[6 + i].toInt() xor counter[2 + i].toInt()).toByte()
    }
    return out
  }
}
